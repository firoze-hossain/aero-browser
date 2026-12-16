//! GPU (`wgpu`) and CPU (`no_std + alloc`) compositor backends.

use alloc::vec;
use alloc::vec::Vec;

use crate::compositor::RetainedCompositor;

/// Active graphics backend kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BackendKind {
    Wgpu,
    SoftwareCpu,
}

/// Unified compositor backend interface implemented by `WgpuCompositor` and `SoftwareCompositor`.
pub trait GfxCompositor {
    fn kind(&self) -> BackendKind;
    fn resize(&mut self, width: u32, height: u32);
    fn viewport_size(&self) -> (u32, u32);
    fn composite_to_xrgb(&mut self, scene: &RetainedCompositor, out: &mut [u32]);
    fn present_yuv420(&mut self, frame: &crate::video::Yuv420Frame, out: &mut [u32]) {
        crate::video::yuv420_to_xrgb_cpu(frame, out);
    }
}

/// `no_std + alloc` software CPU compositor fallback for headless & NovaOS targets.
#[derive(Debug, Clone)]
pub struct SoftwareCompositor {
    width: u32,
    height: u32,
    scratch: Vec<u32>,
}

impl SoftwareCompositor {
    pub fn new(width: u32, height: u32) -> Self {
        let len = (width as usize).saturating_mul(height as usize);
        Self {
            width,
            height,
            scratch: vec![0xFF_FF_FF_FF; len],
        }
    }
}

impl GfxCompositor for SoftwareCompositor {
    fn kind(&self) -> BackendKind {
        BackendKind::SoftwareCpu
    }

    fn resize(&mut self, width: u32, height: u32) {
        self.width = width;
        self.height = height;
        let len = (width as usize).saturating_mul(height as usize);
        if self.scratch.len() != len {
            self.scratch.resize(len, 0xFF_FF_FF_FF);
        }
    }

    fn viewport_size(&self) -> (u32, u32) {
        (self.width, self.height)
    }

    fn composite_to_xrgb(&mut self, scene: &RetainedCompositor, out: &mut [u32]) {
        scene.composite_to_surface(out, self.width as usize, self.height as usize);
    }
}

/// WGSL shader used by `WgpuCompositor` to composite retained GPU layer textures
/// with 4x4 transform matrices and per-layer opacity.
pub const LAYER_COMPOSITE_WGSL: &str = r#"
struct LayerUniform {
    mvp: mat4x4<f32>,
    opacity_pad: vec4<f32>,
};

@group(0) @binding(0) var<uniform> layer: LayerUniform;
@group(0) @binding(1) var layer_tex: texture_2d<f32>;
@group(0) @binding(2) var layer_samp: sampler;

struct VsOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs_main(@builtin(vertex_index) vid: u32) -> VsOut {
    var corners = array<vec2<f32>, 6>(
        vec2<f32>(0.0, 0.0),
        vec2<f32>(1.0, 0.0),
        vec2<f32>(0.0, 1.0),
        vec2<f32>(1.0, 0.0),
        vec2<f32>(1.0, 1.0),
        vec2<f32>(0.0, 1.0),
    );
    let c = corners[vid];
    var out: VsOut;
    out.pos = layer.mvp * vec4<f32>(c, 0.0, 1.0);
    out.uv = c;
    return out;
}

@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    let texel = textureSample(layer_tex, layer_samp, in.uv);
    var alpha = texel.a * layer.opacity_pad.x;
    let radius = layer.opacity_pad.y;
    if radius > 0.0 && layer.opacity_pad.z > 0.0 && layer.opacity_pad.w > 0.0 {
        let half_size = vec2<f32>(layer.opacity_pad.z * 0.5, layer.opacity_pad.w * 0.5);
        let p = (in.uv - vec2<f32>(0.5, 0.5)) * vec2<f32>(layer.opacity_pad.z, layer.opacity_pad.w);
        let q = abs(p) - (half_size - vec2<f32>(radius, radius));
        let dist = length(max(q, vec2<f32>(0.0, 0.0))) + min(max(q.x, q.y), 0.0) - radius;
        let aa = 1.0 - smoothstep(-0.75, 0.75, dist);
        alpha = alpha * aa;
    }
    return vec4<f32>(texel.rgb, alpha);
}
"#;

/// Hardware-accelerated `wgpu` compositor (Vulkan / Metal / D3D12).
#[cfg(feature = "gpu")]
pub struct WgpuCompositor {
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
    pub pipeline: wgpu::RenderPipeline,
    pub yuv_pipeline: crate::video::WgpuYuvVideoPipeline,
    bgl: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    format: wgpu::TextureFormat,
    width: u32,
    height: u32,
}

#[cfg(feature = "gpu")]
impl WgpuCompositor {
    /// Initializes a `wgpu` device, queue, and layer-compositing render pipeline.
    pub fn new_headless(width: u32, height: u32, format: wgpu::TextureFormat) -> Option<Self> {
        let instance = wgpu::Instance::default();
        let adapter = pollster_block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            compatible_surface: None,
            force_fallback_adapter: false,
        }))?;
        let (device, queue) = pollster_block_on(adapter.request_device(
            &wgpu::DeviceDescriptor {
                label: Some("aero-gfx-device"),
                required_features: wgpu::Features::empty(),
                required_limits: wgpu::Limits::default(),
                memory_hints: wgpu::MemoryHints::Performance,
            },
            None,
        ))
        .ok()?;

        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("aero-gfx-layer-shader"),
            source: wgpu::ShaderSource::Wgsl(LAYER_COMPOSITE_WGSL.into()),
        });
        let bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("aero-gfx-bgl"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("aero-gfx-pipeline-layout"),
            bind_group_layouts: &[&bgl],
            push_constant_ranges: &[],
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("aero-gfx-pipeline"),
            layout: Some(&layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_main"),
                buffers: &[],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_main"),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview: None,
            cache: None,
        });

        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("aero-gfx-sampler"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });

        let yuv_pipeline = crate::video::WgpuYuvVideoPipeline::new(&device);
        Some(Self {
            device,
            queue,
            pipeline,
            yuv_pipeline,
            bgl,
            sampler,
            format,
            width,
            height,
        })
    }
}

#[cfg(feature = "gpu")]
impl GfxCompositor for WgpuCompositor {
    fn kind(&self) -> BackendKind {
        BackendKind::Wgpu
    }

    fn resize(&mut self, width: u32, height: u32) {
        self.width = width;
        self.height = height;
    }

    fn viewport_size(&self) -> (u32, u32) {
        (self.width, self.height)
    }

    fn composite_to_xrgb(&mut self, scene: &RetainedCompositor, out: &mut [u32]) {
        let w = self.width.max(1);
        let h = self.height.max(1);
        let needed = (w as usize).saturating_mul(h as usize);
        if out.len() < needed {
            return;
        }
        let target_tex = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("aero-gfx-target"),
            size: wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: self.format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let target_view = target_tex.create_view(&wgpu::TextureViewDescriptor::default());

        let mut layer_resources = Vec::new();
        for layer in &scene.layers {
            if layer.opacity <= 0.001 || layer.width == 0 || layer.height == 0 {
                continue;
            }
            let lw = layer.width;
            let lh = layer.height;
            if layer.pixels.len() < (lw as usize) * (lh as usize) {
                continue;
            }
            let mut bgra = Vec::with_capacity((lw as usize) * (lh as usize) * 4);
            for &xrgb in &layer.pixels[..(lw as usize) * (lh as usize)] {
                bgra.push((xrgb & 0xFF) as u8);
                bgra.push(((xrgb >> 8) & 0xFF) as u8);
                bgra.push(((xrgb >> 16) & 0xFF) as u8);
                bgra.push(0xFF);
            }
            let ltex = self.device.create_texture(&wgpu::TextureDescriptor {
                label: Some("aero-gfx-layer-tex"),
                size: wgpu::Extent3d {
                    width: lw,
                    height: lh,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Bgra8Unorm,
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
            });
            self.queue.write_texture(
                ltex.as_image_copy(),
                &bgra,
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(lw * 4),
                    rows_per_image: Some(lh),
                },
                wgpu::Extent3d {
                    width: lw,
                    height: lh,
                    depth_or_array_layers: 1,
                },
            );
            let lview = ltex.create_view(&wgpu::TextureViewDescriptor::default());

            // Map unit quad [0, 1] x [0, 1] -> layer rect in NDC [-1, 1] with Y-down viewport
            let (tx, ty) = layer.transform.translation();
            let px0 = layer.x + tx - layer.scroll_x;
            let py0 = layer.y + ty - layer.scroll_y;
            let sx = (2.0 * lw as f32) / (w as f32);
            let sy = (-2.0 * lh as f32) / (h as f32);
            let ndc_x = (2.0 * px0) / (w as f32) - 1.0;
            let ndc_y = 1.0 - (2.0 * py0) / (h as f32);
            let mvp: [[f32; 4]; 4] = [
                [sx, 0.0, 0.0, 0.0],
                [0.0, sy, 0.0, 0.0],
                [0.0, 0.0, 1.0, 0.0],
                [ndc_x, ndc_y, 0.0, 1.0],
            ];
            let mut ubytes = [0u8; 80];
            for (c, col) in mvp.iter().enumerate() {
                for (r, &val) in col.iter().enumerate() {
                    let off = (c * 4 + r) * 4;
                    ubytes[off..off + 4].copy_from_slice(&val.to_le_bytes());
                }
            }
            ubytes[64..68].copy_from_slice(&layer.opacity.to_le_bytes());

            let ubuf = self.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("aero-gfx-uniform"),
                size: ubytes.len() as u64,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            self.queue.write_buffer(&ubuf, 0, &ubytes);
            let bg = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("aero-gfx-bg"),
                layout: &self.bgl,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: ubuf.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::TextureView(&lview),
                    },
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: wgpu::BindingResource::Sampler(&self.sampler),
                    },
                ],
            });
            layer_resources.push(bg);
        }

        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("aero-gfx-encoder"),
            });
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("aero-gfx-pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &target_view,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::WHITE),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                occlusion_query_set: None,
                timestamp_writes: None,
            });
            pass.set_pipeline(&self.pipeline);
            for bg in &layer_resources {
                pass.set_bind_group(0, bg, &[]);
                pass.draw(0..6, 0..1);
            }
        }

        let unpadded_bpr = w * 4;
        let align = wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
        let padded_bpr = unpadded_bpr.div_ceil(align) * align;
        let read_size = (padded_bpr as u64) * (h as u64);
        let staging = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("aero-gfx-staging"),
            size: read_size,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        encoder.copy_texture_to_buffer(
            target_tex.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &staging,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(padded_bpr),
                    rows_per_image: Some(h),
                },
            },
            wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
        );
        self.queue.submit(Some(encoder.finish()));

        let slice = staging.slice(..);
        let ready = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let ok = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let ready_c = ready.clone();
        let ok_c = ok.clone();
        slice.map_async(wgpu::MapMode::Read, move |res| {
            ok_c.store(res.is_ok(), std::sync::atomic::Ordering::Release);
            ready_c.store(true, std::sync::atomic::Ordering::Release);
        });
        while !ready.load(std::sync::atomic::Ordering::Acquire) {
            self.device.poll(wgpu::Maintain::Poll);
        }
        if ok.load(std::sync::atomic::Ordering::Acquire) {
            let mapped = slice.get_mapped_range();
            let is_rgba = matches!(
                self.format,
                wgpu::TextureFormat::Rgba8Unorm | wgpu::TextureFormat::Rgba8UnormSrgb
            );
            for row in 0..h as usize {
                let src_row = &mapped[row * (padded_bpr as usize)..][..unpadded_bpr as usize];
                let dst_row = &mut out[row * (w as usize)..][..(w as usize)];
                for col in 0..w as usize {
                    let p = &src_row[col * 4..col * 4 + 4];
                    let (r, g, b) = if is_rgba {
                        (p[0], p[1], p[2])
                    } else {
                        (p[2], p[1], p[0])
                    };
                    dst_row[col] = ((r as u32) << 16) | ((g as u32) << 8) | (b as u32);
                }
            }
            drop(mapped);
            staging.unmap();
        } else {
            scene.composite_to_surface(out, w as usize, h as usize);
        }
    }
}

#[cfg(feature = "gpu")]
fn pollster_block_on<F: core::future::Future>(fut: F) -> F::Output {
    use core::pin::Pin;
    use core::task::{Context, Poll, RawWaker, RawWakerVTable, Waker};
    fn no_op(_: *const ()) {}
    fn clone_waker(p: *const ()) -> RawWaker {
        RawWaker::new(p, &VTABLE)
    }
    static VTABLE: RawWakerVTable = RawWakerVTable::new(clone_waker, no_op, no_op, no_op);
    let waker = unsafe { Waker::from_raw(RawWaker::new(core::ptr::null(), &VTABLE)) };
    let mut cx = Context::from_waker(&waker);
    let mut pinned = core::pin::pin!(fut);
    loop {
        if let Poll::Ready(val) = Pin::as_mut(&mut pinned).poll(&mut cx) {
            return val;
        }
        std::thread::yield_now();
    }
}

/// Instantiates the hardware `wgpu` compositor when `gpu` is enabled and an adapter is available,
/// falling back cleanly to `SoftwareCompositor` on headless/software targets.
#[cfg(feature = "std")]
pub fn create_compositor(width: u32, height: u32) -> alloc::boxed::Box<dyn GfxCompositor> {
    #[cfg(feature = "gpu")]
    if let Some(gpu) = WgpuCompositor::new_headless(width, height, wgpu::TextureFormat::Bgra8Unorm)
    {
        return alloc::boxed::Box::new(gpu);
    }
    alloc::boxed::Box::new(SoftwareCompositor::new(width, height))
}
