#![recursion_limit = "256"]

//! fmg-render: wgpu-based layered map renderer.
//!
//! Provides offscreen PNG export ([`Renderer`]) and interactive retained
//! rendering via [`MapCallback`] for egui-wgpu integration.

use std::sync::{Arc, RwLock};

use eframe::egui_wgpu::wgpu;
use eframe::egui_wgpu::wgpu::util::DeviceExt;
use image::RgbaImage;

pub mod layers;
pub mod scene;
pub mod terrain;

use bytemuck::{Pod, Zeroable};
use delaunator::Point;
pub use scene::{DrawOp, Layer, Scene};
pub use terrain::height_color;

/// Interleaved position+color vertex fed to the flat-color pipeline.
#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
struct Vertex {
    /// Map-space position.
    position: [f32; 2],
    /// Linear-space RGBA color (converted from sRGB bytes).
    color: [f32; 4],
}

/// Camera uniform matching the WGSL `Uniforms` struct layout.
///
/// The WGSL struct pads `pan` to offset 24 (vec2 alignment), giving a
/// total size of 32 bytes (multiple of 16 for uniform buffer alignment).
#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
struct CameraUniform {
    map_size: [f32; 2],
    viewport: [f32; 2],
    scale: f32,
    _pad: f32,
    pan: [f32; 2],
}

const SHADER: &str = r#"
struct Uniforms {
    map_size: vec2<f32>,
    viewport: vec2<f32>,
    scale: f32,
    pan: vec2<f32>,
};

struct VsOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) color: vec4<f32>,
};

@group(0) @binding(0)
var<uniform> uniforms: Uniforms;

@vertex
fn vs(@location(0) pos: vec2<f32>, @location(1) color: vec4<f32>) -> VsOut {
    var out: VsOut;
    let map_center = uniforms.map_size * 0.5;
    let vp_center = uniforms.viewport * 0.5;
    let screen = (pos - map_center + uniforms.pan) * uniforms.scale + vp_center;
    out.pos = vec4<f32>(
        screen.x / uniforms.viewport.x * 2.0 - 1.0,
        1.0 - screen.y / uniforms.viewport.y * 2.0,
        0.0,
        1.0,
    );
    out.color = color;
    return out;
}

@fragment
fn fs(out: VsOut) -> @location(0) vec4<f32> {
    return out.color;
}
"#;

/// Offscreen GPU renderer producing RGBA8 frames (for PNG export).
pub struct Renderer {
    device: wgpu::Device,
    queue: wgpu::Queue,
    width: u32,
    height: u32,
    pipeline: wgpu::RenderPipeline,
    camera_buffer: wgpu::Buffer,
    bind_group: wgpu::BindGroup,
}

impl Renderer {
    /// Create a renderer using an existing wgpu device and queue.
    ///
    /// Use this when rendering inside an eframe application to share the
    /// same GPU context and avoid device-mismatch readback issues.
    pub fn new_with_device(
        device: wgpu::Device,
        queue: wgpu::Queue,
        width: u32,
        height: u32,
    ) -> Self {
        let (pipeline, camera_buffer, bind_group) =
            create_pipeline_and_bindings(&device, width, height, wgpu::TextureFormat::Rgba8Unorm);
        Self {
            device,
            queue,
            width,
            height,
            pipeline,
            camera_buffer,
            bind_group,
        }
    }

    /// Create an offscreen renderer without a window surface.
    pub fn new_offscreen(width: u32, height: u32) -> Self {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            compatible_surface: None,
            force_fallback_adapter: false,
            apply_limit_buckets: false,
        }))
        .expect("no suitable GPU adapter for fmg-render");
        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("fmg-render device"),
            required_features: wgpu::Features::empty(),
            required_limits: wgpu::Limits::default(),
            experimental_features: Default::default(),
            memory_hints: wgpu::MemoryHints::default(),
            trace: Default::default(),
        }))
        .expect("failed to create render device");

        let (pipeline, camera_buffer, bind_group) =
            create_pipeline_and_bindings(&device, width, height, wgpu::TextureFormat::Rgba8Unorm);
        Self {
            device,
            queue,
            width,
            height,
            pipeline,
            camera_buffer,
            bind_group,
        }
    }

    /// Frame dimensions.
    #[must_use]
    pub fn size(&self) -> (u32, u32) {
        (self.width, self.height)
    }

    /// Tessellate and render a [`Scene`], returning the frame as RGBA8.
    ///
    /// Ops are drawn in insertion order (painter's algorithm) with no depth
    /// test; alpha blending is enabled for translucent strokes.
    pub fn render_scene(&self, scene: &Scene) -> RgbaImage {
        use lyon_tessellation::{
            BuffersBuilder, FillOptions, FillTessellator, FillVertex, StrokeOptions,
            StrokeTessellator, StrokeVertex, VertexBuffers,
        };

        let mut vertices: Vec<Vertex> = Vec::new();
        let mut indices: Vec<u32> = Vec::new();

        let mut fill_tess = FillTessellator::new();
        let mut stroke_tess = StrokeTessellator::new();

        for layer in &scene.layers {
            for op in &layer.ops {
                let (points, color, stroke_width): (&[Point], [u8; 4], Option<f32>) = match op {
                    DrawOp::Fill { points, color } => (points, *color, None),
                    DrawOp::Stroke {
                        points,
                        width,
                        color,
                    } => (points, *color, Some(*width)),
                    DrawOp::Text { .. } => continue,
                };
                if points.len() < 3 && stroke_width.is_none() {
                    continue;
                }
                if points.iter().any(|p| !p.x.is_finite() || !p.y.is_finite()) {
                    continue;
                }

                let color_lin = [
                    f32::from(color[0]) / 255.0,
                    f32::from(color[1]) / 255.0,
                    f32::from(color[2]) / 255.0,
                    f32::from(color[3]) / 255.0,
                ];
                let mut buffers: VertexBuffers<Vertex, u32> = VertexBuffers::new();
                let points = points.to_owned();

                let tessellated = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    let mut path_builder = lyon_tessellation::path::Path::builder();
                    path_builder.begin(lyon_tessellation::math::point(
                        points[0].x as f32,
                        points[0].y as f32,
                    ));
                    for p in &points[1..] {
                        path_builder
                            .line_to(lyon_tessellation::math::point(p.x as f32, p.y as f32));
                    }
                    if stroke_width.is_none() {
                        path_builder.close();
                    } else {
                        path_builder.end(false);
                    }
                    let path = path_builder.build();

                    match stroke_width {
                        None => fill_tess
                            .tessellate_path(
                                &path,
                                &FillOptions::default(),
                                &mut BuffersBuilder::new(&mut buffers, |v: FillVertex| Vertex {
                                    position: [v.position().x, v.position().y],
                                    color: color_lin,
                                }),
                            )
                            .is_ok(),
                        Some(width) => stroke_tess
                            .tessellate_path(
                                &path,
                                &StrokeOptions::default().with_line_width(width),
                                &mut BuffersBuilder::new(&mut buffers, |v: StrokeVertex| Vertex {
                                    position: [v.position().x, v.position().y],
                                    color: color_lin,
                                }),
                            )
                            .is_ok(),
                    }
                }))
                .unwrap_or(false);

                if !tessellated {
                    continue;
                }

                let base = vertices.len() as u32;
                vertices.extend(buffers.vertices.iter().copied());
                for index in &buffers.indices {
                    indices.push(base + *index);
                }
            }
        }

        log::debug!(
            "tessellation done: {} vertices, {} indices",
            vertices.len(),
            indices.len()
        );

        let vertex_buffer = self
            .device
            .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("scene vertices"),
                contents: bytemuck::cast_slice(&vertices),
                usage: wgpu::BufferUsages::VERTEX,
            });
        let index_buffer = self
            .device
            .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("scene indices"),
                contents: bytemuck::cast_slice(&indices),
                usage: wgpu::BufferUsages::INDEX,
            });

        let target = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("frame"),
            size: wgpu::Extent3d {
                width: self.width,
                height: self.height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let view = target.create_view(&wgpu::TextureViewDescriptor::default());

        let uniform = CameraUniform {
            map_size: [self.width as f32, self.height as f32],
            viewport: [self.width as f32, self.height as f32],
            scale: 1.0,
            _pad: 0.0,
            pan: [0.0, 0.0],
        };
        self.queue.write_buffer(
            &self.camera_buffer,
            0,
            bytemuck::bytes_of(&uniform),
        );

        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor { label: None });
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("scene pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            if !indices.is_empty() {
                pass.set_pipeline(&self.pipeline);
                pass.set_bind_group(0, &self.bind_group, &[]);
                pass.set_vertex_buffer(0, vertex_buffer.slice(..));
                pass.set_index_buffer(index_buffer.slice(..), wgpu::IndexFormat::Uint32);
                pass.draw_indexed(0..indices.len() as u32, 0, 0..1);
            }
        }
        self.queue.submit(Some(encoder.finish()));

        self.readback_rgba8(&target)
    }

    /// Render a solid clear color and return the frame as RGBA8 pixels.
    pub fn render_clear(&self, rgba: [u8; 4]) -> RgbaImage {
        let target = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("frame"),
            size: wgpu::Extent3d {
                width: self.width,
                height: self.height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let view = target.create_view(&wgpu::TextureViewDescriptor::default());

        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor { label: None });
        {
            let _pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("clear pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color {
                            r: f64::from(rgba[0]) / 255.0,
                            g: f64::from(rgba[1]) / 255.0,
                            b: f64::from(rgba[2]) / 255.0,
                            a: f64::from(rgba[3]) / 255.0,
                        }),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
        }
        self.queue.submit(Some(encoder.finish()));

        self.readback_rgba8(&target)
    }

    /// Encode an RGBA8 frame as PNG bytes.
    #[must_use]
    pub fn encode_png(frame: &RgbaImage) -> Vec<u8> {
        let mut buf = std::io::Cursor::new(Vec::new());
        frame
            .write_to(&mut buf, image::ImageFormat::Png)
            .expect("PNG encoding cannot fail for in-memory data");
        buf.into_inner()
    }

    /// Copy an RGBA8 texture into a tightly-packed CPU buffer.
    fn readback_rgba8(&self, texture: &wgpu::Texture) -> RgbaImage {
        let bytes_per_pixel = 4_u32;
        let unpadded = self.width * bytes_per_pixel;
        let stride = (unpadded + 255) & !255;
        let buffer_size = stride * self.height;

        let buffer = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("readback"),
            size: u64::from(buffer_size),
            usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor { label: None });
        encoder.copy_texture_to_buffer(
            texture.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &buffer,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(stride),
                    rows_per_image: Some(self.height),
                },
            },
            wgpu::Extent3d {
                width: self.width,
                height: self.height,
                depth_or_array_layers: 1,
            },
        );
        self.queue.submit(Some(encoder.finish()));

        let slice = buffer.slice(..);
        slice.map_async(wgpu::MapMode::Read, |_| {});
        let _ = self.device.poll(wgpu::PollType::wait_indefinitely());
        let data: Vec<u8> = slice
            .get_mapped_range()
            .expect("readback map failed")
            .chunks_exact(stride as usize)
            .take(self.height as usize)
            .flat_map(|row| row[..unpadded as usize].to_vec())
            .collect();

        RgbaImage::from_raw(self.width, self.height, data).expect("readback size mismatch")
    }
}

/// Create the shared render pipeline, camera uniform buffer, and bind group.
fn create_pipeline_and_bindings(
    device: &wgpu::Device,
    width: u32,
    height: u32,
    format: wgpu::TextureFormat,
) -> (wgpu::RenderPipeline, wgpu::Buffer, wgpu::BindGroup) {
    let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("flat-color"),
        source: wgpu::ShaderSource::Wgsl(SHADER.into()),
    });

    let camera_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("camera"),
        contents: bytemuck::bytes_of(&CameraUniform {
            map_size: [width as f32, height as f32],
            viewport: [width as f32, height as f32],
            scale: 1.0,
            _pad: 0.0,
            pan: [0.0, 0.0],
        }),
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
    });

    let bind_group_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("camera bgl"),
        entries: &[wgpu::BindGroupLayoutEntry {
            binding: 0,
            visibility: wgpu::ShaderStages::VERTEX,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Uniform,
                has_dynamic_offset: false,
                min_binding_size: None,
            },
            count: None,
        }],
    });

    let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("camera bg"),
        layout: &bind_group_layout,
        entries: &[wgpu::BindGroupEntry {
            binding: 0,
            resource: camera_buffer.as_entire_binding(),
        }],
    });

    let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("flat fill/stroke"),
        layout: Some(
            &device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("flat pl"),
                bind_group_layouts: &[Some(&bind_group_layout)],
                immediate_size: 0,
            }),
        ),
        vertex: wgpu::VertexState {
            module: &shader,
            entry_point: Some("vs"),
            buffers: &[Some(wgpu::VertexBufferLayout {
                array_stride: std::mem::size_of::<Vertex>() as u64,
                step_mode: wgpu::VertexStepMode::Vertex,
                attributes: &[
                    wgpu::VertexAttribute {
                        format: wgpu::VertexFormat::Float32x2,
                        offset: 0,
                        shader_location: 0,
                    },
                    wgpu::VertexAttribute {
                        format: wgpu::VertexFormat::Float32x4,
                        offset: 8,
                        shader_location: 1,
                    },
                ],
            })],
            compilation_options: Default::default(),
        },
        fragment: Some(wgpu::FragmentState {
            module: &shader,
            entry_point: Some("fs"),
            compilation_options: Default::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format,
                blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        primitive: wgpu::PrimitiveState::default(),
        depth_stencil: None,
        multisample: wgpu::MultisampleState::default(),
        multiview_mask: None,
        cache: None,
    });

    (pipeline, camera_buffer, bind_group)
}

// ---------------------------------------------------------------------------
// Retained GPU renderer for interactive display
// ---------------------------------------------------------------------------

/// Persistent GPU vertex/index buffers for one scene layer.
pub struct GpuBatch {
    vertex_buffer: wgpu::Buffer,
    index_buffer: wgpu::Buffer,
    index_count: u32,
}

impl GpuBatch {
    /// Tessellate a layer's ops with lyon and upload to GPU.
    fn new(device: &wgpu::Device, ops: &[DrawOp]) -> Self {
        use lyon_tessellation::{
            BuffersBuilder, FillOptions, FillTessellator, FillVertex, StrokeOptions,
            StrokeTessellator, StrokeVertex, VertexBuffers,
        };

        let mut vertices: Vec<Vertex> = Vec::new();
        let mut indices: Vec<u32> = Vec::new();
        let mut fill_tess = FillTessellator::new();
        let mut stroke_tess = StrokeTessellator::new();

        for op in ops {
            let (points, color, stroke_width): (&[Point], [u8; 4], Option<f32>) = match op {
                DrawOp::Fill { points, color } => (points, *color, None),
                DrawOp::Stroke {
                    points,
                    width,
                    color,
                } => (points, *color, Some(*width)),
                DrawOp::Text { .. } => continue,
            };
            if points.len() < 3 && stroke_width.is_none() {
                continue;
            }
            if points.iter().any(|p| !p.x.is_finite() || !p.y.is_finite()) {
                continue;
            }

            let color_lin = [
                f32::from(color[0]) / 255.0,
                f32::from(color[1]) / 255.0,
                f32::from(color[2]) / 255.0,
                f32::from(color[3]) / 255.0,
            ];
            let mut buffers: VertexBuffers<Vertex, u32> = VertexBuffers::new();
            let points = points.to_owned();

            let tessellated = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                let mut path_builder = lyon_tessellation::path::Path::builder();
                path_builder.begin(lyon_tessellation::math::point(
                    points[0].x as f32,
                    points[0].y as f32,
                ));
                for p in &points[1..] {
                    path_builder
                        .line_to(lyon_tessellation::math::point(p.x as f32, p.y as f32));
                }
                if stroke_width.is_none() {
                    path_builder.close();
                } else {
                    path_builder.end(false);
                }
                let path = path_builder.build();

                match stroke_width {
                    None => fill_tess
                        .tessellate_path(
                            &path,
                            &FillOptions::default(),
                            &mut BuffersBuilder::new(&mut buffers, |v: FillVertex| Vertex {
                                position: [v.position().x, v.position().y],
                                color: color_lin,
                            }),
                        )
                        .is_ok(),
                    Some(w) => stroke_tess
                        .tessellate_path(
                            &path,
                            &StrokeOptions::default().with_line_width(w),
                            &mut BuffersBuilder::new(&mut buffers, |v: StrokeVertex| Vertex {
                                position: [v.position().x, v.position().y],
                                color: color_lin,
                            }),
                        )
                        .is_ok(),
                }
            }))
            .unwrap_or(false);

            if !tessellated {
                continue;
            }

            let base = vertices.len() as u32;
            vertices.extend(buffers.vertices.iter().copied());
            for index in &buffers.indices {
                indices.push(base + *index);
            }
        }

        let vertex_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("batch vertices"),
            contents: bytemuck::cast_slice(&vertices),
            usage: wgpu::BufferUsages::VERTEX,
        });
        let index_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("batch indices"),
            contents: bytemuck::cast_slice(&indices),
            usage: wgpu::BufferUsages::INDEX,
        });

        Self {
            vertex_buffer,
            index_buffer,
            index_count: indices.len() as u32,
        }
    }
}

/// All scene layers as persistent GPU batches.
pub struct GpuScene {
    batches: Vec<GpuBatch>,
    scene_version: u64,
}

impl GpuScene {
    /// Tessellate the full scene and upload all layers to GPU.
    /// Every layer in the scene is rendered (filter before calling).
    pub fn new(device: &wgpu::Device, scene: &Scene) -> Self {
        let batches = scene
            .layers
            .iter()
            .map(|layer| {
                let batch = GpuBatch::new(device, &layer.ops);
                log::info!(
                    "layer '{}': {} ops, {} indices",
                    layer.name,
                    layer.ops.len(),
                    batch.index_count,
                );
                batch
            })
            .collect();
        Self {
            batches,
            scene_version: 0,
        }
    }

    /// Rebuild all batches from a new scene.
    pub fn rebuild(&mut self, device: &wgpu::Device, scene: &Scene) {
        self.batches = scene
            .layers
            .iter()
            .map(|layer| {
                let batch = GpuBatch::new(device, &layer.ops);
                log::info!(
                    "rebuild '{}': {} ops, {} indices",
                    layer.name,
                    layer.ops.len(),
                    batch.index_count,
                );
                batch
            })
            .collect();
        self.scene_version = self.scene_version.wrapping_add(1);
    }
}

/// Shared camera state between the UI and the GPU callback.
pub struct CameraState {
    pub pan: [f32; 2],
    pub zoom: f32,
}

impl Default for CameraState {
    fn default() -> Self {
        Self {
            pan: [0.0, 0.0],
            zoom: 1.0,
        }
    }
}

/// egui-wgpu paint callback that draws the retained map geometry.
pub struct MapCallback {
    pipeline: wgpu::RenderPipeline,
    bind_group: wgpu::BindGroup,
    camera_buffer: wgpu::Buffer,
    scene: Arc<RwLock<GpuScene>>,
    camera: Arc<RwLock<CameraState>>,
    map_width: f32,
    map_height: f32,
    viewport: [f32; 2],
}

impl MapCallback {
    /// Create a new map callback.
    ///
    /// `format` must match the egui render pass format
    /// (`RenderState::target_format`).
    /// `viewport` is the callback rect size in screen pixels.
    pub fn new(
        device: &wgpu::Device,
        format: wgpu::TextureFormat,
        scene: Arc<RwLock<GpuScene>>,
        camera: Arc<RwLock<CameraState>>,
        map_width: u32,
        map_height: u32,
        viewport: [f32; 2],
    ) -> Self {
        let (pipeline, camera_buffer, bind_group) =
            create_pipeline_and_bindings(device, map_width, map_height, format);
        Self {
            pipeline,
            bind_group,
            camera_buffer,
            scene,
            camera,
            map_width: map_width as f32,
            map_height: map_height as f32,
            viewport,
        }
    }
}

impl eframe::egui_wgpu::CallbackTrait for MapCallback {
    fn prepare(
        &self,
        _device: &wgpu::Device,
        queue: &wgpu::Queue,
        _screen_descriptor: &eframe::egui_wgpu::ScreenDescriptor,
        _egui_encoder: &mut wgpu::CommandEncoder,
        _callback_resources: &mut eframe::egui_wgpu::CallbackResources,
    ) -> Vec<wgpu::CommandBuffer> {
        let cam = self.camera.read().expect("camera lock poisoned");
        let base_scale = (self.viewport[0] / self.map_width)
            .min(self.viewport[1] / self.map_height);
        let effective_scale = base_scale * cam.zoom;

        let uniform = CameraUniform {
            map_size: [self.map_width, self.map_height],
            viewport: self.viewport,
            scale: effective_scale,
            _pad: 0.0,
            pan: cam.pan,
        };
        queue.write_buffer(&self.camera_buffer, 0, bytemuck::bytes_of(&uniform));
        Vec::new()
    }

    fn paint(
        &self,
        _info: eframe::egui::PaintCallbackInfo,
        render_pass: &mut wgpu::RenderPass<'static>,
        _callback_resources: &eframe::egui_wgpu::CallbackResources,
    ) {
        let scene = self.scene.read().expect("scene lock poisoned");
        render_pass.set_pipeline(&self.pipeline);
        render_pass.set_bind_group(0, &self.bind_group, &[]);
        for batch in &scene.batches {
            if batch.index_count == 0 {
                continue;
            }
            render_pass.set_vertex_buffer(0, batch.vertex_buffer.slice(..));
            render_pass.set_index_buffer(batch.index_buffer.slice(..), wgpu::IndexFormat::Uint32);
            render_pass.draw_indexed(0..batch.index_count, 0, 0..1);
        }
    }
}
