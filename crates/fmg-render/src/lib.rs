//! fmg-render: wgpu-based layered map renderer (Phase 3).
//!
//! Offscreen-first: renders to a texture at graph dimensions and exports
//! PNG. Windowed presentation arrives with Phase 4.

use image::RgbaImage;
use log::warn;
use wgpu::util::DeviceExt;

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

const SHADER: &str = r#"
struct VsOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) color: vec4<f32>,
};

@group(0) @binding(0)
var<uniform> dims: vec2<f32>;

@vertex
fn vs(@location(0) pos: vec2<f32>, @location(1) color: vec4<f32>) -> VsOut {
    var out: VsOut;
    out.pos = vec4<f32>(
        pos.x / dims.x * 2.0 - 1.0,
        1.0 - pos.y / dims.y * 2.0,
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
/// An offscreen GPU renderer producing RGBA8 frames.
pub struct Renderer {
    device: wgpu::Device,
    queue: wgpu::Queue,
    width: u32,
    height: u32,
    flat_pipeline: wgpu::RenderPipeline,
    dims_buffer: wgpu::Buffer,
    bind_group: wgpu::BindGroup,
}

impl Renderer {
    /// Create an offscreen renderer without a window surface.
    pub fn new_offscreen(width: u32, height: u32) -> Self {
        let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor::default());
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            compatible_surface: None,
            force_fallback_adapter: false,
        }))
        .expect("no suitable GPU adapter for fmg-render");
        let (device, queue) = pollster::block_on(adapter.request_device(
            &wgpu::DeviceDescriptor {
                label: Some("fmg-render device"),
                required_features: wgpu::Features::empty(),
                required_limits: wgpu::Limits::default(),
                memory_hints: wgpu::MemoryHints::default(),
            },
            None,
        ))
        .expect("failed to create render device");

        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("flat-color"),
            source: wgpu::ShaderSource::Wgsl(SHADER.into()),
        });

        let dims_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("dims"),
            contents: bytemuck::bytes_of(&[width as f32, height as f32]),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });
        let bind_group_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("dims bgl"),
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
            label: Some("dims bg"),
            layout: &bind_group_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: dims_buffer.as_entire_binding(),
            }],
        });

        let flat_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("flat fill/stroke"),
            layout: Some(
                &device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                    label: Some("flat pl"),
                    bind_group_layouts: &[&bind_group_layout],
                    push_constant_ranges: &[],
                }),
            ),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs"),
                buffers: &[wgpu::VertexBufferLayout {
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
                }],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: wgpu::TextureFormat::Rgba8UnormSrgb,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview: None,
            cache: None,
        });

        Self {
            device,
            queue,
            width,
            height,
            flat_pipeline,
            dims_buffer,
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

        // Build merged vertex/index buffers in paint order. Colors are
        // converted sRGB->linear to survive the UnormSrgb target.
        let lin = |byte: u8| -> f32 {
            let c = f32::from(byte) / 255.0;
            if c <= 0.040_45 {
                c / 12.92
            } else {
                ((c + 0.055) / 1.055).powf(2.4)
            }
        };
        let to_linear = |color: [u8; 4]| -> [f32; 4] {
            [
                lin(color[0]),
                lin(color[1]),
                lin(color[2]),
                f32::from(color[3]) / 255.0,
            ]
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
                    // Text glyphs require a font atlas; skipped in GPU pass.
                    DrawOp::Text { .. } => continue,
                };
                if points.len() < 3 && stroke_width.is_none() {
                    continue;
                }

                let color_lin = to_linear(color);
                let mut buffers: VertexBuffers<Vertex, u32> = VertexBuffers::new();
                let mut path_builder = lyon_tessellation::path::Path::builder();
                path_builder.begin(lyon_tessellation::math::point(
                    points[0].x as f32,
                    points[0].y as f32,
                ));
                for p in &points[1..] {
                    path_builder.line_to(lyon_tessellation::math::point(p.x as f32, p.y as f32));
                }
                // `close` is equivalent to `end(true)`: never do both.
                if stroke_width.is_none() {
                    path_builder.close();
                } else {
                    path_builder.end(false);
                }
                let path = path_builder.build();

                let tessellated = match stroke_width {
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
                };
                if !tessellated {
                    warn!("tessellation failed; op skipped");
                    continue;
                }

                let base = vertices.len() as u32;
                vertices.extend(buffers.vertices.iter().copied());
                for index in &buffers.indices {
                    indices.push(base + *index);
                }
            }
        }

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
            format: wgpu::TextureFormat::Rgba8UnormSrgb,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let view = target.create_view(&wgpu::TextureViewDescriptor::default());

        self.queue.write_buffer(
            &self.dims_buffer,
            0,
            bytemuck::bytes_of(&[self.width as f32, self.height as f32]),
        );

        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor { label: None });
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("scene pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            if !indices.is_empty() {
                pass.set_pipeline(&self.flat_pipeline);
                pass.set_bind_group(0, &self.bind_group, &[]);
                pass.set_vertex_buffer(0, vertex_buffer.slice(..));
                pass.set_index_buffer(index_buffer.slice(..), wgpu::IndexFormat::Uint32);
                pass.draw_indexed(0..indices.len() as u32, 0, 0..1);
            }
        }
        self.queue.submit(Some(encoder.finish()));

        self.readback_rgba8(&target)
    }

    /// Render a solid clear color and return the frame as RGBA8 pixels
    /// (row-major, no padding). Proof of the offscreen readback pipeline.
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
            format: wgpu::TextureFormat::Rgba8UnormSrgb,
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
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear({
                            // Target is UnormSrgb: clear color takes LINEAR
                            // values, so convert the sRGB input bytes first.
                            let to_lin = |byte: u8| -> f64 {
                                let c = f64::from(byte) / 255.0;
                                if c <= 0.040_45 {
                                    c / 12.92
                                } else {
                                    ((c + 0.055) / 1.055).powf(2.4)
                                }
                            };
                            wgpu::Color {
                                r: to_lin(rgba[0]),
                                g: to_lin(rgba[1]),
                                b: to_lin(rgba[2]),
                                a: f64::from(rgba[3]) / 255.0,
                            }
                        }),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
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
        let stride = (unpadded + 255) & !255; // COPY_BUFFER_ALIGNMENT padding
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
        // wgpu 24: poll is synchronous and completes pending map callbacks.
        let _ = self.device.poll(wgpu::Maintain::Wait);
        let data: Vec<u8> = slice
            .get_mapped_range()
            .chunks_exact(stride as usize)
            .take(self.height as usize)
            .flat_map(|row| row[..unpadded as usize].to_vec())
            .collect();

        RgbaImage::from_raw(self.width, self.height, data).expect("readback size mismatch")
    }
}
