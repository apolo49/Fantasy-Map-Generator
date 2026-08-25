//! fmg-render: wgpu-based layered map renderer (Phase 3).
//!
//! Offscreen-first: renders to a texture at graph dimensions and exports
//! PNG. Windowed presentation arrives with Phase 4.

use image::RgbaImage;

/// An offscreen GPU renderer producing RGBA8 frames.
pub struct Renderer {
    device: wgpu::Device,
    queue: wgpu::Queue,
    width: u32,
    height: u32,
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

        Self {
            device,
            queue,
            width,
            height,
        }
    }

    /// Frame dimensions.
    #[must_use]
    pub fn size(&self) -> (u32, u32) {
        (self.width, self.height)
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
