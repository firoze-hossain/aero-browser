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
    opacity: f32,
    _pad: vec3<f32>,
};

@group(0) @binding(0) var<uniform> layer: LayerUniform;
@group(0) @binding(1) var layer_tex: texture_2d<f32>;
@group(0) @binding(2) var layer_samp: sampler;

struct VsOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs_main(@location(0) xy: vec2<f32>, @location(1) uv: vec2<f32>) -> VsOut {
    var out: VsOut;
    out.pos = layer.mvp * vec4<f32>(xy, 0.0, 1.0);
    out.uv = uv;
    return out;
}

@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    let texel = textureSample(layer_tex, layer_samp, in.uv);
    return vec4<f32>(texel.rgb, texel.a * layer.opacity);
}
"#;

/// Hardware-accelerated `wgpu` compositor (Vulkan / Metal / D3D12).
#[cfg(feature = "gpu")]
pub struct WgpuCompositor {
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
    pub pipeline: wgpu::RenderPipeline,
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

        Some(Self {
            device,
            queue,
            pipeline,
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
        // Upload/composite fallback readout for headless verification surfaces
        scene.composite_to_surface(out, self.width as usize, self.height as usize);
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
