//! Real wgpu GPU renderer executing GPUI.Calx's `packages/gpx_renderer_wgpu/shaders/gpx.wgsl`.
//! Runs over Metal on macOS, Vulkan on Linux, and DX12/Vulkan on Windows.

use crate::CrossError;
use bytemuck::{Pod, Zeroable};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Instant;

const GPX_WGSL_SOURCE: &str = include_str!("../../../packages/gpx_renderer_wgpu/shaders/gpx.wgsl");

pub const PRIM_SHADOW: u8 = 0;
pub const PRIM_QUAD: u8 = 1;
pub const PRIM_UNDERLINE: u8 = 2;
pub const PRIM_MONO: u8 = 3;
pub const PRIM_POLY: u8 = 4;
pub const PRIM_SURFACE: u8 = 5;
pub const PRIM_PATH: u8 = 6;
pub const PRIM_INSET_SHADOW: u8 = 7;

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct GlobalsUniform {
    viewport: [f32; 2],
    pad: [f32; 2],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct RawPathInput {
    bx: f32,
    by: f32,
    bw: f32,
    bh: f32,
    mx: f32,
    my: f32,
    mw: f32,
    mh: f32,
    bg_kind: u32,
    bg_angle: f32,
    c0r: f32,
    c0g: f32,
    c0b: f32,
    c0a: f32,
    stop0: f32,
    c1r: f32,
    c1g: f32,
    c1b: f32,
    c1a: f32,
    stop1: f32,
    vstart: u32,
    vcount: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct GPathGpu {
    bx: f32,
    by: f32,
    bw: f32,
    bh: f32,
    mx: f32,
    my: f32,
    mw: f32,
    mh: f32,
    bg_kind: u32,
    bg_angle: f32,
    c0r: f32,
    c0g: f32,
    c0b: f32,
    c0a: f32,
    stop0: f32,
    c1r: f32,
    c1g: f32,
    c1b: f32,
    c1a: f32,
    stop1: f32,
    tx: f32,
    ty: f32,
    rw: f32,
    rh: f32,
    dx: f32,
    dy: f32,
    pad0: f32,
    pad1: f32,
}

const _: () = assert!(std::mem::size_of::<GlobalsUniform>() == 16);
const _: () = assert!(std::mem::size_of::<RawPathInput>() == 88);
const _: () = assert!(std::mem::size_of::<GPathGpu>() == 112);

#[derive(Debug, Clone, uniffi::Record)]
pub struct WgpuGpuInfo {
    pub backend_name: String,
    pub device_name: String,
    pub driver_info: String,
    pub is_hardware: bool,
    pub supports_surfaces: bool,
    pub supports_paths: bool,
    pub supports_inset_shadows: bool,
    pub supports_patterns: bool,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct WgpuBatchIn {
    pub kind: u8,
    pub start: u32,
    pub count: u32,
    pub tex_index: u32,
    pub surface_id: u64,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct WgpuFrameInput {
    pub width: u32,
    pub height: u32,
    pub clear_r: f32,
    pub clear_g: f32,
    pub clear_b: f32,
    pub clear_a: f32,
    pub shadows: Vec<u8>,
    pub quads: Vec<u8>,
    pub underlines: Vec<u8>,
    pub monos: Vec<u8>,
    pub polys: Vec<u8>,
    pub surfaces: Vec<u8>,
    pub paths: Vec<u8>,
    pub path_vertices: Vec<u8>,
    pub insets: Vec<u8>,
    pub batches: Vec<WgpuBatchIn>,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct WgpuRenderedFrame {
    pub encode_ms: f64,
    pub submit_ms: f64,
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
}

struct AtlasTexEntry {
    width: u32,
    height: u32,
    texture: wgpu::Texture,
    bind_group: wgpu::BindGroup,
}

struct SurfaceTexEntry {
    generation: u64,
    width: u32,
    height: u32,
    _texture: wgpu::Texture,
    bind_group: wgpu::BindGroup,
}

struct PooledStorageSlot {
    label: &'static str,
    binding: u32,
    min_size: u64,
    capacity: u64,
    buffer: wgpu::Buffer,
    bind_group: wgpu::BindGroup,
}

impl PooledStorageSlot {
    fn new(
        device: &wgpu::Device,
        layout: &wgpu::BindGroupLayout,
        globals_buf: &wgpu::Buffer,
        label: &'static str,
        binding: u32,
        min_size: u64,
    ) -> Self {
        let cap = min_size.max(64).next_multiple_of(16);
        let buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some(label),
            size: cap,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let bind_group = make_storage_bg(device, layout, globals_buf, binding, &buffer);
        Self {
            label,
            binding,
            min_size,
            capacity: cap,
            buffer,
            bind_group,
        }
    }

    fn upload(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        layout: &wgpu::BindGroupLayout,
        globals_buf: &wgpu::Buffer,
        bytes: &[u8],
    ) {
        let needed = (bytes.len() as u64).max(self.min_size).next_multiple_of(16);
        if needed > self.capacity {
            let new_cap = (needed.next_power_of_two()).max(needed).next_multiple_of(16);
            self.buffer = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(self.label),
                size: new_cap,
                usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            self.bind_group = make_storage_bg(device, layout, globals_buf, self.binding, &self.buffer);
            self.capacity = new_cap;
        }
        if !bytes.is_empty() {
            queue.write_buffer(&self.buffer, 0, bytes);
        }
    }
}

struct PooledRawBuffer {
    label: &'static str,
    min_size: u64,
    capacity: u64,
    buffer: wgpu::Buffer,
}

impl PooledRawBuffer {
    fn new(device: &wgpu::Device, label: &'static str, min_size: u64) -> Self {
        let cap = min_size.max(64).next_multiple_of(16);
        let buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some(label),
            size: cap,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        Self {
            label,
            min_size,
            capacity: cap,
            buffer,
        }
    }

    fn upload(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, bytes: &[u8]) -> bool {
        let needed = (bytes.len() as u64).max(self.min_size).next_multiple_of(16);
        let reallocated = if needed > self.capacity {
            let new_cap = needed.next_power_of_two().max(needed).next_multiple_of(16);
            self.buffer = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(self.label),
                size: new_cap,
                usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            self.capacity = new_cap;
            true
        } else {
            false
        };
        if !bytes.is_empty() {
            queue.write_buffer(&self.buffer, 0, bytes);
        }
        reallocated
    }
}

struct PooledCovTarget {
    width: u32,
    height: u32,
    _texture: wgpu::Texture,
    view: wgpu::TextureView,
    tex_bg: wgpu::BindGroup,
}

struct PooledOffscreenTarget {
    width: u32,
    height: u32,
    padded_row: u32,
    texture: wgpu::Texture,
    view: wgpu::TextureView,
    staging: wgpu::Buffer,
}

struct GpuPool {
    globals_buf: wgpu::Buffer,
    cov_globals_buf: wgpu::Buffer,
    shadows: PooledStorageSlot,
    quads: PooledStorageSlot,
    underlines: PooledStorageSlot,
    monos: PooledStorageSlot,
    polys: PooledStorageSlot,
    surfaces: PooledStorageSlot,
    insets: PooledStorageSlot,
    paths: PooledRawBuffer,
    path_verts: PooledRawBuffer,
    path_cov_bg: wgpu::BindGroup,
    path_comp_bg: wgpu::BindGroup,
    cov_target: Option<PooledCovTarget>,
    offscreen_target: Option<PooledOffscreenTarget>,
}

struct WgpuState {
    mono_pages: HashMap<u32, AtlasTexEntry>,
    poly_pages: HashMap<u32, AtlasTexEntry>,
    surfaces: HashMap<u64, SurfaceTexEntry>,
    pool: GpuPool,
}

pub(crate) struct Layouts {
    shadow_layout: wgpu::BindGroupLayout,
    quad_layout: wgpu::BindGroupLayout,
    underline_layout: wgpu::BindGroupLayout,
    mono_layout: wgpu::BindGroupLayout,
    poly_layout: wgpu::BindGroupLayout,
    surface_layout: wgpu::BindGroupLayout,
    inset_layout: wgpu::BindGroupLayout,
    path_cov_layout: wgpu::BindGroupLayout,
    path_comp_layout: wgpu::BindGroupLayout,
    tex_group_layout: wgpu::BindGroupLayout,
    path_cov_tex_layout: wgpu::BindGroupLayout,
}

pub(crate) struct Pipelines {
    _target_format: wgpu::TextureFormat,
    shadow_pipe: wgpu::RenderPipeline,
    quad_pipe: wgpu::RenderPipeline,
    underline_pipe: wgpu::RenderPipeline,
    mono_pipe: wgpu::RenderPipeline,
    poly_pipe: wgpu::RenderPipeline,
    surface_pipe: wgpu::RenderPipeline,
    inset_pipe: wgpu::RenderPipeline,
    path_cov_pipe: Option<wgpu::RenderPipeline>,
    path_comp_pipe: wgpu::RenderPipeline,
}

pub(crate) struct WgpuCore {
    pub(crate) adapter: wgpu::Adapter,
    pub(crate) device: wgpu::Device,
    pub(crate) queue: wgpu::Queue,
    pub(crate) info: WgpuGpuInfo,
    pub(crate) max_tex_dim: u32,
    pub(crate) supports_msaa4_r16f: bool,
    pub(crate) device_generation: u64,
    sampler: wgpu::Sampler,
    fallback_mono_bg: wgpu::BindGroup,
    fallback_poly_bg: wgpu::BindGroup,
    pub(crate) layouts: Layouts,
    pub(crate) pipes: Arc<Pipelines>,
    state: WgpuState,
}

#[derive(uniffi::Object)]
pub struct WgpuEngine {
    pub(crate) instance: wgpu::Instance,
    pub(crate) core: Mutex<WgpuCore>,
}

fn backends_from_choice(choice: u8) -> wgpu::Backends {
    match choice {
        1 => wgpu::Backends::VULKAN,
        2 => wgpu::Backends::METAL,
        3 => wgpu::Backends::DX12,
        4 => wgpu::Backends::GL,
        _ => wgpu::Backends::PRIMARY | wgpu::Backends::GL,
    }
}

fn backend_label(b: wgpu::Backend) -> String {
    match b {
        wgpu::Backend::Vulkan => "vulkan".to_string(),
        wgpu::Backend::Metal => "metal".to_string(),
        wgpu::Backend::Dx12 => "dx12".to_string(),
        wgpu::Backend::Gl => "gl".to_string(),
        wgpu::Backend::BrowserWebGpu => "webgpu".to_string(),
        _ => "empty".to_string(),
    }
}

fn premul_blend() -> wgpu::BlendState {
    wgpu::BlendState {
        color: wgpu::BlendComponent {
            src_factor: wgpu::BlendFactor::One,
            dst_factor: wgpu::BlendFactor::OneMinusSrcAlpha,
            operation: wgpu::BlendOperation::Add,
        },
        alpha: wgpu::BlendComponent {
            src_factor: wgpu::BlendFactor::One,
            dst_factor: wgpu::BlendFactor::OneMinusSrcAlpha,
            operation: wgpu::BlendOperation::Add,
        },
    }
}

fn make_storage_bgl(device: &wgpu::Device, label: &str, storage_binding: u32) -> wgpu::BindGroupLayout {
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some(label),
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
                binding: storage_binding,
                visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Storage { read_only: true },
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            },
        ],
    })
}

fn build_layouts(device: &wgpu::Device) -> Layouts {
    let shadow_layout = make_storage_bgl(device, "gpx_shadow_g0", 1);
    let quad_layout = make_storage_bgl(device, "gpx_quad_g0", 2);
    let underline_layout = make_storage_bgl(device, "gpx_underline_g0", 3);
    let mono_layout = make_storage_bgl(device, "gpx_mono_g0", 4);
    let poly_layout = make_storage_bgl(device, "gpx_poly_g0", 5);
    let surface_layout = make_storage_bgl(device, "gpx_surface_g0", 6);
    let inset_layout = make_storage_bgl(device, "gpx_inset_g0", 8);

    let path_cov_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("gpx_path_cov_g0"),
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
                binding: 7,
                visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Storage { read_only: true },
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 9,
                visibility: wgpu::ShaderStages::VERTEX,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Storage { read_only: true },
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            },
        ],
    });

    let path_comp_layout = make_storage_bgl(device, "gpx_path_comp_g0", 7);

    let tex_group_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("gpx_tex_g1"),
        entries: &[
            wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: true },
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                },
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 1,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                count: None,
            },
        ],
    });

    let path_cov_tex_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("gpx_path_cov_g1"),
        entries: &[wgpu::BindGroupLayoutEntry {
            binding: 2,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Float { filterable: false },
                view_dimension: wgpu::TextureViewDimension::D2,
                multisampled: true,
            },
            count: None,
        }],
    });

    Layouts {
        shadow_layout,
        quad_layout,
        underline_layout,
        mono_layout,
        poly_layout,
        surface_layout,
        inset_layout,
        path_cov_layout,
        path_comp_layout,
        tex_group_layout,
        path_cov_tex_layout,
    }
}

fn make_main_pipeline(
    device: &wgpu::Device,
    shader: &wgpu::ShaderModule,
    label: &str,
    vs_entry: &str,
    fs_entry: &str,
    layouts: &[&wgpu::BindGroupLayout],
    target_format: wgpu::TextureFormat,
) -> wgpu::RenderPipeline {
    let pipe_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some(label),
        bind_group_layouts: layouts,
        push_constant_ranges: &[],
    });
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some(label),
        layout: Some(&pipe_layout),
        vertex: wgpu::VertexState {
            module: shader,
            entry_point: Some(vs_entry),
            buffers: &[],
            compilation_options: wgpu::PipelineCompilationOptions::default(),
        },
        fragment: Some(wgpu::FragmentState {
            module: shader,
            entry_point: Some(fs_entry),
            targets: &[Some(wgpu::ColorTargetState {
                format: target_format,
                blend: Some(premul_blend()),
                write_mask: wgpu::ColorWrites::ALL,
            })],
            compilation_options: wgpu::PipelineCompilationOptions::default(),
        }),
        primitive: wgpu::PrimitiveState {
            topology: wgpu::PrimitiveTopology::TriangleStrip,
            ..Default::default()
        },
        depth_stencil: None,
        multisample: wgpu::MultisampleState::default(),
        multiview: None,
        cache: None,
    })
}

pub(crate) fn build_pipelines(
    device: &wgpu::Device,
    layouts: &Layouts,
    target_format: wgpu::TextureFormat,
    supports_msaa4_r16f: bool,
) -> Pipelines {
    let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("gpx.wgsl"),
        source: wgpu::ShaderSource::Wgsl(GPX_WGSL_SOURCE.into()),
    });

    let shadow_pipe = make_main_pipeline(device, &shader, "shadow", "vs_shadow", "fs_shadow", &[&layouts.shadow_layout], target_format);
    let quad_pipe = make_main_pipeline(device, &shader, "quad", "vs_quad", "fs_quad", &[&layouts.quad_layout], target_format);
    let underline_pipe = make_main_pipeline(device, &shader, "underline", "vs_underline", "fs_underline", &[&layouts.underline_layout], target_format);
    let mono_pipe = make_main_pipeline(device, &shader, "mono", "vs_mono", "fs_mono", &[&layouts.mono_layout, &layouts.tex_group_layout], target_format);
    let poly_pipe = make_main_pipeline(device, &shader, "poly", "vs_poly", "fs_poly", &[&layouts.poly_layout, &layouts.tex_group_layout], target_format);
    let surface_pipe = make_main_pipeline(device, &shader, "surface", "vs_surface", "fs_surface", &[&layouts.surface_layout, &layouts.tex_group_layout], target_format);
    let inset_pipe = make_main_pipeline(device, &shader, "inset_shadow", "vs_inset_shadow", "fs_inset_shadow", &[&layouts.inset_layout], target_format);
    let path_comp_pipe = make_main_pipeline(device, &shader, "path_comp", "vs_path", "fs_path", &[&layouts.path_comp_layout, &layouts.path_cov_tex_layout], target_format);

    let path_cov_pipe = if supports_msaa4_r16f {
        let path_cov_pipe_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("path_cov_layout"),
            bind_group_layouts: &[&layouts.path_cov_layout],
            push_constant_ranges: &[],
        });
        Some(device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("path_cov"),
            layout: Some(&path_cov_pipe_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_path_cov"),
                buffers: &[],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_path_cov"),
                targets: &[Some(wgpu::ColorTargetState {
                    format: wgpu::TextureFormat::R16Float,
                    blend: Some(wgpu::BlendState {
                        color: wgpu::BlendComponent {
                            src_factor: wgpu::BlendFactor::One,
                            dst_factor: wgpu::BlendFactor::One,
                            operation: wgpu::BlendOperation::Add,
                        },
                        alpha: wgpu::BlendComponent {
                            src_factor: wgpu::BlendFactor::One,
                            dst_factor: wgpu::BlendFactor::One,
                            operation: wgpu::BlendOperation::Add,
                        },
                    }),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                ..Default::default()
            },
            depth_stencil: None,
            multisample: wgpu::MultisampleState {
                count: 4,
                mask: !0,
                alpha_to_coverage_enabled: false,
            },
            multiview: None,
            cache: None,
        }))
    } else {
        None
    };

    Pipelines {
        _target_format: target_format,
        shadow_pipe,
        quad_pipe,
        underline_pipe,
        mono_pipe,
        poly_pipe,
        surface_pipe,
        inset_pipe,
        path_cov_pipe,
        path_comp_pipe,
    }
}

fn make_storage_bg(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    globals_buf: &wgpu::Buffer,
    storage_binding: u32,
    storage_buf: &wgpu::Buffer,
) -> wgpu::BindGroup {
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: None,
        layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: globals_buf.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: storage_binding,
                resource: storage_buf.as_entire_binding(),
            },
        ],
    })
}

fn make_path_cov_bg(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    cov_globals_buf: &wgpu::Buffer,
    path_buf: &wgpu::Buffer,
    pvert_buf: &wgpu::Buffer,
) -> wgpu::BindGroup {
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("gpx_path_cov_bg"),
        layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: cov_globals_buf.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 7,
                resource: path_buf.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 9,
                resource: pvert_buf.as_entire_binding(),
            },
        ],
    })
}

fn make_tex_bg(device: &wgpu::Device, layout: &wgpu::BindGroupLayout, texture: &wgpu::Texture, sampler: &wgpu::Sampler) -> wgpu::BindGroup {
    let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: None,
        layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(&view),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::Sampler(sampler),
            },
        ],
    })
}

fn build_packed_paths(
    raw_bytes: &[u8],
    viewport_w: u32,
    viewport_h: u32,
    max_dim: u32,
) -> (Vec<GPathGpu>, Vec<(u32, u32, u32, u32, u32, u32)>, u32, u32) {
    let stride = std::mem::size_of::<RawPathInput>();
    let count = raw_bytes.len() / stride;
    if count == 0 {
        return (Vec::new(), Vec::new(), 1, 1);
    }
    let cap_dim = max_dim.max(256).min(8192);
    let mut out = Vec::with_capacity(count);
    let mut draws = Vec::with_capacity(count);
    let mut cur_x: u32 = 0;
    let mut cur_y: u32 = 0;
    let mut shelf_h: u32 = 0;

    for i in 0..count {
        // Alignment-safe read from arbitrary Vec<u8> byte slice.
        let p: RawPathInput = bytemuck::pod_read_unaligned(&raw_bytes[i * stride..(i + 1) * stride]);
        let dx0 = p.bx.floor().max(p.mx.floor()).max(0.0);
        let dy0 = p.by.floor().max(p.my.floor()).max(0.0);
        let dx1 = (p.bx + p.bw).ceil().min((p.mx + p.mw).ceil()).min(viewport_w as f32);
        let dy1 = (p.by + p.bh).ceil().min((p.my + p.mh).ceil()).min(viewport_h as f32);
        let rw = (dx1 - dx0).max(0.0) as u32;
        let rh = (dy1 - dy0).max(0.0) as u32;

        let (tx, ty, placed_w, placed_h) = if rw == 0 || rh == 0 || rw > cap_dim || rh > cap_dim {
            (0u32, 0u32, 0u32, 0u32)
        } else {
            if cur_x + rw > cap_dim {
                cur_x = 0;
                cur_y += shelf_h;
                shelf_h = 0;
            }
            if cur_y + rh > cap_dim {
                (0u32, 0u32, 0u32, 0u32)
            } else {
                let x = cur_x;
                let y = cur_y;
                cur_x += rw;
                shelf_h = shelf_h.max(rh);
                (x, y, rw, rh)
            }
        };

        if placed_w > 0 && placed_h > 0 && p.vcount > 0 {
            draws.push((i as u32, p.vstart, p.vcount, tx, ty, (placed_w << 16) | (placed_h & 0xFFFF)));
        }

        out.push(GPathGpu {
            bx: p.bx,
            by: p.by,
            bw: p.bw,
            bh: p.bh,
            mx: p.mx,
            my: p.my,
            mw: p.mw,
            mh: p.mh,
            bg_kind: p.bg_kind,
            bg_angle: p.bg_angle,
            c0r: p.c0r,
            c0g: p.c0g,
            c0b: p.c0b,
            c0a: p.c0a,
            stop0: p.stop0,
            c1r: p.c1r,
            c1g: p.c1g,
            c1b: p.c1b,
            c1a: p.c1a,
            stop1: p.stop1,
            tx: tx as f32,
            ty: ty as f32,
            rw: placed_w as f32,
            rh: placed_h as f32,
            dx: dx0,
            dy: dy0,
            pad0: 0.0,
            pad1: 0.0,
        });
    }

    let cov_w = cur_x.max(if cur_y > 0 { cap_dim } else { 1 }).min(cap_dim).max(1);
    let cov_h = (cur_y + shelf_h).min(cap_dim).max(1);
    (out, draws, cov_w, cov_h)
}

impl WgpuCore {
    fn from_adapter(adapter: wgpu::Adapter, device_generation: u64) -> Result<Self, CrossError> {
        let ainfo = adapter.get_info();
        let limits = wgpu::Limits::downlevel_defaults().using_resolution(adapter.limits());
        let max_tex_dim = limits.max_texture_dimension_2d;
        let r16_features = adapter.get_texture_format_features(wgpu::TextureFormat::R16Float);
        let supports_msaa4_r16f = r16_features
            .flags
            .contains(wgpu::TextureFormatFeatureFlags::MULTISAMPLE_X4)
            && r16_features
                .allowed_usages
                .contains(wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING);

        let (device, queue) = pollster::block_on(adapter.request_device(
            &wgpu::DeviceDescriptor {
                label: Some("GPUI.Calx wgpu device"),
                required_features: wgpu::Features::empty(),
                required_limits: limits,
                memory_hints: wgpu::MemoryHints::Performance,
            },
            None,
        ))
        .map_err(|e| CrossError::DeviceError {
            msg: format!("{e}"),
        })?;

        let layouts = build_layouts(&device);
        let pipes = Arc::new(build_pipelines(&device, &layouts, wgpu::TextureFormat::Rgba8Unorm, supports_msaa4_r16f));

        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("gpx_atlas_sampler"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });

        let dummy_mono = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("gpx_dummy_mono"),
            size: wgpu::Extent3d { width: 1, height: 1, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::R8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let dummy_poly = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("gpx_dummy_poly"),
            size: wgpu::Extent3d { width: 1, height: 1, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let fallback_mono_bg = make_tex_bg(&device, &layouts.tex_group_layout, &dummy_mono, &sampler);
        let fallback_poly_bg = make_tex_bg(&device, &layouts.tex_group_layout, &dummy_poly, &sampler);

        let globals_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("gpx_globals"),
            size: 16,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let cov_globals_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("gpx_cov_globals"),
            size: 16,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        let shadows = PooledStorageSlot::new(&device, &layouts.shadow_layout, &globals_buf, "shadows", 1, 72);
        let quads = PooledStorageSlot::new(&device, &layouts.quad_layout, &globals_buf, "quads", 2, 136);
        let underlines = PooledStorageSlot::new(&device, &layouts.underline_layout, &globals_buf, "underlines", 3, 64);
        let monos = PooledStorageSlot::new(&device, &layouts.mono_layout, &globals_buf, "monos", 4, 88);
        let polys = PooledStorageSlot::new(&device, &layouts.poly_layout, &globals_buf, "polys", 5, 96);
        let surfaces = PooledStorageSlot::new(&device, &layouts.surface_layout, &globals_buf, "surfaces", 6, 80);
        let insets = PooledStorageSlot::new(&device, &layouts.inset_layout, &globals_buf, "insets", 8, 104);
        let paths = PooledRawBuffer::new(&device, "paths", 112);
        let path_verts = PooledRawBuffer::new(&device, "path_verts", 16);
        let path_cov_bg = make_path_cov_bg(&device, &layouts.path_cov_layout, &cov_globals_buf, &paths.buffer, &path_verts.buffer);
        let path_comp_bg = make_storage_bg(&device, &layouts.path_comp_layout, &globals_buf, 7, &paths.buffer);

        let pool = GpuPool {
            globals_buf,
            cov_globals_buf,
            shadows,
            quads,
            underlines,
            monos,
            polys,
            surfaces,
            insets,
            paths,
            path_verts,
            path_cov_bg,
            path_comp_bg,
            cov_target: None,
            offscreen_target: None,
        };

        let is_hw = matches!(
            ainfo.device_type,
            wgpu::DeviceType::IntegratedGpu | wgpu::DeviceType::DiscreteGpu | wgpu::DeviceType::VirtualGpu
        );
        let info = WgpuGpuInfo {
            backend_name: format!("wgpu:{}", backend_label(ainfo.backend)),
            device_name: ainfo.name.clone(),
            driver_info: ainfo.driver_info.clone(),
            is_hardware: is_hw,
            supports_surfaces: true,
            supports_paths: supports_msaa4_r16f,
            supports_inset_shadows: true,
            supports_patterns: true,
        };

        Ok(Self {
            adapter,
            device,
            queue,
            info,
            max_tex_dim,
            supports_msaa4_r16f,
            device_generation,
            sampler,
            fallback_mono_bg,
            fallback_poly_bg,
            layouts,
            pipes,
            state: WgpuState {
                mono_pages: HashMap::new(),
                poly_pages: HashMap::new(),
                surfaces: HashMap::new(),
                pool,
            },
        })
    }

    pub(crate) fn encode_into_view(
        &mut self,
        encoder: &mut wgpu::CommandEncoder,
        target_view: &wgpu::TextureView,
        pipes: &Pipelines,
        frame: &WgpuFrameInput,
    ) {
        let w = frame.width.max(1);
        let h = frame.height.max(1);
        let device = &self.device;
        let queue = &self.queue;
        let layouts = &self.layouts;

        let globals = GlobalsUniform {
            viewport: [w as f32, h as f32],
            pad: [0.0, 0.0],
        };
        let pool = &mut self.state.pool;
        queue.write_buffer(&pool.globals_buf, 0, bytemuck::bytes_of(&globals));

        // Safe disjoint field borrows of `pool` (zero unsafe).
        pool.shadows.upload(device, queue, &layouts.shadow_layout, &pool.globals_buf, &frame.shadows);
        pool.quads.upload(device, queue, &layouts.quad_layout, &pool.globals_buf, &frame.quads);
        pool.underlines.upload(device, queue, &layouts.underline_layout, &pool.globals_buf, &frame.underlines);
        pool.monos.upload(device, queue, &layouts.mono_layout, &pool.globals_buf, &frame.monos);
        pool.polys.upload(device, queue, &layouts.poly_layout, &pool.globals_buf, &frame.polys);
        pool.surfaces.upload(device, queue, &layouts.surface_layout, &pool.globals_buf, &frame.surfaces);
        pool.insets.upload(device, queue, &layouts.inset_layout, &pool.globals_buf, &frame.insets);

        // Pass 1: 4x MSAA R16Float Loop-Blinn path coverage pre-pass when paths are present and supported.
        let (gpu_paths, path_draws, cov_w, cov_h) = build_packed_paths(&frame.paths, w, h, self.max_tex_dim);
        let has_paths = !gpu_paths.is_empty()
            && !path_draws.is_empty()
            && !frame.path_vertices.is_empty()
            && pipes.path_cov_pipe.is_some();

        if has_paths {
            let path_bytes = bytemuck::cast_slice(&gpu_paths);
            let paths_grown = pool.paths.upload(device, queue, path_bytes);
            let verts_grown = pool.path_verts.upload(device, queue, &frame.path_vertices);
            if paths_grown || verts_grown {
                pool.path_cov_bg = make_path_cov_bg(
                    device,
                    &layouts.path_cov_layout,
                    &pool.cov_globals_buf,
                    &pool.paths.buffer,
                    &pool.path_verts.buffer,
                );
            }
            if paths_grown {
                pool.path_comp_bg = make_storage_bg(
                    device,
                    &layouts.path_comp_layout,
                    &pool.globals_buf,
                    7,
                    &pool.paths.buffer,
                );
            }

            let cov_globals = GlobalsUniform {
                viewport: [cov_w as f32, cov_h as f32],
                pad: [0.0, 0.0],
            };
            queue.write_buffer(&pool.cov_globals_buf, 0, bytemuck::bytes_of(&cov_globals));

            let need_new_cov = match &pool.cov_target {
                Some(ct) => ct.width != cov_w || ct.height != cov_h,
                None => true,
            };
            if need_new_cov {
                let cov_tex = device.create_texture(&wgpu::TextureDescriptor {
                    label: Some("gpx_path_coverage_msaa4"),
                    size: wgpu::Extent3d {
                        width: cov_w,
                        height: cov_h,
                        depth_or_array_layers: 1,
                    },
                    mip_level_count: 1,
                    sample_count: 4,
                    dimension: wgpu::TextureDimension::D2,
                    format: wgpu::TextureFormat::R16Float,
                    usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
                    view_formats: &[],
                });
                let cov_view = cov_tex.create_view(&wgpu::TextureViewDescriptor::default());
                let tex_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some("gpx_path_cov_tex_bg"),
                    layout: &layouts.path_cov_tex_layout,
                    entries: &[wgpu::BindGroupEntry {
                        binding: 2,
                        resource: wgpu::BindingResource::TextureView(&cov_view),
                    }],
                });
                pool.cov_target = Some(PooledCovTarget {
                    width: cov_w,
                    height: cov_h,
                    _texture: cov_tex,
                    view: cov_view,
                    tex_bg,
                });
            }

            if let (Some(cov_pipe), Some(cov_target)) = (&pipes.path_cov_pipe, &pool.cov_target) {
                let mut rpass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("gpx_path_cov_pass"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: &cov_target.view,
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
                rpass.set_pipeline(cov_pipe);
                rpass.set_bind_group(0, &pool.path_cov_bg, &[]);
                for &(pidx, vstart, vcount, tx, ty, wh_packed) in &path_draws {
                    let rw = wh_packed >> 16;
                    let rh = wh_packed & 0xFFFF;
                    rpass.set_scissor_rect(tx, ty, rw, rh);
                    rpass.draw(vstart..(vstart + vcount), pidx..(pidx + 1));
                }
            }
        }

        // Pass 2: Main Z-ordered composite pass across all 8 primitive kinds.
        let mut rpass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("gpx_main_pass"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: target_view,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color {
                        r: (frame.clear_r * frame.clear_a) as f64,
                        g: (frame.clear_g * frame.clear_a) as f64,
                        b: (frame.clear_b * frame.clear_a) as f64,
                        a: frame.clear_a as f64,
                    }),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
        });

        for b in &frame.batches {
            if b.count == 0 {
                continue;
            }
            let inst_range = b.start..(b.start + b.count);
            match b.kind {
                PRIM_SHADOW => {
                    rpass.set_pipeline(&pipes.shadow_pipe);
                    rpass.set_bind_group(0, &self.state.pool.shadows.bind_group, &[]);
                    rpass.draw(0..4, inst_range);
                }
                PRIM_QUAD => {
                    rpass.set_pipeline(&pipes.quad_pipe);
                    rpass.set_bind_group(0, &self.state.pool.quads.bind_group, &[]);
                    rpass.draw(0..22, inst_range);
                }
                PRIM_UNDERLINE => {
                    rpass.set_pipeline(&pipes.underline_pipe);
                    rpass.set_bind_group(0, &self.state.pool.underlines.bind_group, &[]);
                    rpass.draw(0..4, inst_range);
                }
                PRIM_MONO => {
                    rpass.set_pipeline(&pipes.mono_pipe);
                    rpass.set_bind_group(0, &self.state.pool.monos.bind_group, &[]);
                    let bg = self
                        .state
                        .mono_pages
                        .get(&b.tex_index)
                        .map(|e| &e.bind_group)
                        .unwrap_or(&self.fallback_mono_bg);
                    rpass.set_bind_group(1, bg, &[]);
                    rpass.draw(0..4, inst_range);
                }
                PRIM_POLY => {
                    rpass.set_pipeline(&pipes.poly_pipe);
                    rpass.set_bind_group(0, &self.state.pool.polys.bind_group, &[]);
                    let bg = self
                        .state
                        .poly_pages
                        .get(&b.tex_index)
                        .map(|e| &e.bind_group)
                        .unwrap_or(&self.fallback_poly_bg);
                    rpass.set_bind_group(1, bg, &[]);
                    rpass.draw(0..4, inst_range);
                }
                PRIM_SURFACE => {
                    if let Some(surf) = self.state.surfaces.get(&b.surface_id) {
                        rpass.set_pipeline(&pipes.surface_pipe);
                        rpass.set_bind_group(0, &self.state.pool.surfaces.bind_group, &[]);
                        rpass.set_bind_group(1, &surf.bind_group, &[]);
                        rpass.draw(0..4, inst_range);
                    }
                }
                PRIM_PATH => {
                    if has_paths {
                        if let Some(cov_target) = &self.state.pool.cov_target {
                            rpass.set_pipeline(&pipes.path_comp_pipe);
                            rpass.set_bind_group(0, &self.state.pool.path_comp_bg, &[]);
                            rpass.set_bind_group(1, &cov_target.tex_bg, &[]);
                            rpass.draw(0..4, inst_range);
                        }
                    }
                }
                PRIM_INSET_SHADOW => {
                    rpass.set_pipeline(&pipes.inset_pipe);
                    rpass.set_bind_group(0, &self.state.pool.insets.bind_group, &[]);
                    rpass.draw(0..4, inst_range);
                }
                _ => {}
            }
        }
    }
}

impl WgpuEngine {
    /// Ensures the shared `WgpuEngine` device is compatible with `surface`. On multi-GPU hosts where the initial
    /// headless adapter cannot present to `surface`, retargets this SAME engine in-place and increments
    /// `device_generation` so callers automatically re-upload atlases and surfaces to the new device.
    pub(crate) fn ensure_surface_compatible(
        &self,
        surface: &wgpu::Surface<'_>,
    ) -> Result<wgpu::SurfaceCapabilities, CrossError> {
        let mut core = self.core.lock().unwrap();
        if !core.adapter.is_surface_supported(surface) {
            let adapter = pollster::block_on(self.instance.request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::HighPerformance,
                compatible_surface: Some(surface),
                force_fallback_adapter: false,
            }))
            .or_else(|| {
                pollster::block_on(self.instance.request_adapter(&wgpu::RequestAdapterOptions {
                    power_preference: wgpu::PowerPreference::LowPower,
                    compatible_surface: Some(surface),
                    force_fallback_adapter: true,
                }))
            })
            .ok_or_else(|| CrossError::NoAdapter {
                msg: "No wgpu adapter compatible with the target window surface".to_string(),
            })?;
            let next_gen = core.device_generation.saturating_add(1);
            *core = WgpuCore::from_adapter(adapter, next_gen)?;
        }
        Ok(surface.get_capabilities(&core.adapter))
    }

    pub(crate) fn configure_surface(&self, surface: &wgpu::Surface<'_>, cfg: &wgpu::SurfaceConfiguration) {
        let core = self.core.lock().unwrap();
        surface.configure(&core.device, cfg);
    }

    pub(crate) fn build_surface_pipelines(&self, target_format: wgpu::TextureFormat) -> Pipelines {
        let core = self.core.lock().unwrap();
        build_pipelines(&core.device, &core.layouts, target_format, core.supports_msaa4_r16f)
    }

    pub(crate) fn render_into_surface_view(
        &self,
        target_view: &wgpu::TextureView,
        pipes: &Pipelines,
        frame: &WgpuFrameInput,
    ) {
        let mut core = self.core.lock().unwrap();
        let mut encoder = core.device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("gpx_winit_frame"),
        });
        core.encode_into_view(&mut encoder, target_view, pipes, frame);
        core.queue.submit(std::iter::once(encoder.finish()));
    }
}

#[uniffi::export]
impl WgpuEngine {
    #[uniffi::constructor]
    pub fn new(backend_choice: u8) -> Result<Self, CrossError> {
        let backends = backends_from_choice(backend_choice);
        let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor {
            backends,
            ..Default::default()
        });
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            compatible_surface: None,
            force_fallback_adapter: false,
        }))
        .or_else(|| {
            pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::LowPower,
                compatible_surface: None,
                force_fallback_adapter: true,
            }))
        })
        .ok_or_else(|| CrossError::NoAdapter {
            msg: "No compatible wgpu adapter found on this host".to_string(),
        })?;

        let core = WgpuCore::from_adapter(adapter, 1)?;
        Ok(Self {
            instance,
            core: Mutex::new(core),
        })
    }

    pub fn info(&self) -> WgpuGpuInfo {
        self.core.lock().unwrap().info.clone()
    }

    /// Monotonic generation incremented whenever the underlying wgpu device is retargeted (e.g., multi-GPU surface switch).
    pub fn device_generation(&self) -> u64 {
        self.core.lock().unwrap().device_generation
    }

    /// Uploads a sub-tile rect (or full page) into a monochrome (`kind=0`, R8) or polychrome (`kind=1`, RGBA8) atlas texture.
    pub fn upload_atlas_tile(
        &self,
        kind: u8,
        page_index: u32,
        page_w: u32,
        page_h: u32,
        x: u32,
        y: u32,
        w: u32,
        h: u32,
        pixels: Vec<u8>,
    ) {
        if page_w == 0 || page_h == 0 || w == 0 || h == 0 {
            return;
        }
        let mut core_guard = self.core.lock().unwrap();
        let core = &mut *core_guard;
        if page_w > core.max_tex_dim || page_h > core.max_tex_dim {
            return;
        }
        let format = if kind == 0 {
            wgpu::TextureFormat::R8Unorm
        } else {
            wgpu::TextureFormat::Rgba8Unorm
        };
        let bpp: u32 = if kind == 0 { 1 } else { 4 };
        let map = if kind == 0 {
            &mut core.state.mono_pages
        } else {
            &mut core.state.poly_pages
        };

        let needs_create = match map.get(&page_index) {
            Some(e) => e.width != page_w || e.height != page_h,
            None => true,
        };
        if needs_create {
            let texture = core.device.create_texture(&wgpu::TextureDescriptor {
                label: Some("gpx_atlas_page"),
                size: wgpu::Extent3d {
                    width: page_w,
                    height: page_h,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
            });
            let zeros = vec![0u8; (page_w as usize) * (page_h as usize) * (bpp as usize)];
            core.queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture: &texture,
                    mip_level: 0,
                    origin: wgpu::Origin3d::ZERO,
                    aspect: wgpu::TextureAspect::All,
                },
                &zeros,
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(page_w * bpp),
                    rows_per_image: Some(page_h),
                },
                wgpu::Extent3d {
                    width: page_w,
                    height: page_h,
                    depth_or_array_layers: 1,
                },
            );
            let bind_group = make_tex_bg(&core.device, &core.layouts.tex_group_layout, &texture, &core.sampler);
            map.insert(
                page_index,
                AtlasTexEntry {
                    width: page_w,
                    height: page_h,
                    texture,
                    bind_group,
                },
            );
        }

        let entry = map.get(&page_index).unwrap();
        if x.checked_add(w).map_or(true, |end| end > entry.width)
            || y.checked_add(h).map_or(true, |end| end > entry.height)
        {
            return;
        }
        let expected = (w as usize) * (h as usize) * (bpp as usize);
        if pixels.len() < expected {
            return;
        }
        let premul_buf: Vec<u8>;
        let upload_slice: &[u8] = if kind != 0 {
            let mut premul = Vec::with_capacity(expected);
            for chunk in pixels[..expected].chunks_exact(4) {
                let a = chunk[3] as u32;
                premul.push(((chunk[0] as u32 * a + 127) / 255) as u8);
                premul.push(((chunk[1] as u32 * a + 127) / 255) as u8);
                premul.push(((chunk[2] as u32 * a + 127) / 255) as u8);
                premul.push(chunk[3]);
            }
            premul_buf = premul;
            &premul_buf
        } else {
            &pixels[..expected]
        };

        core.queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &entry.texture,
                mip_level: 0,
                origin: wgpu::Origin3d { x, y, z: 0 },
                aspect: wgpu::TextureAspect::All,
            },
            upload_slice,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(w * bpp),
                rows_per_image: Some(h),
            },
            wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
        );
    }

    pub fn remove_atlas_page(&self, kind: u8, page_index: u32) {
        let mut core = self.core.lock().unwrap();
        if kind == 0 {
            core.state.mono_pages.remove(&page_index);
        } else {
            core.state.poly_pages.remove(&page_index);
        }
    }

    pub fn clear_atlases(&self) {
        let mut core = self.core.lock().unwrap();
        core.state.mono_pages.clear();
        core.state.poly_pages.clear();
    }

    pub fn upload_surface(&self, surface_id: u64, generation: u64, width: u32, height: u32, rgba: Vec<u8>) {
        if width == 0 || height == 0 {
            return;
        }
        let expected = (width as usize) * (height as usize) * 4;
        if rgba.len() < expected {
            return;
        }
        let mut core_guard = self.core.lock().unwrap();
        let core = &mut *core_guard;
        if width > core.max_tex_dim || height > core.max_tex_dim {
            return;
        }
        if let Some(existing) = core.state.surfaces.get(&surface_id) {
            if existing.generation == generation && existing.width == width && existing.height == height {
                return;
            }
        }
        let texture = core.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("gpx_surface"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        core.queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            &rgba[..expected],
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(width * 4),
                rows_per_image: Some(height),
            },
            wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
        );
        let bind_group = make_tex_bg(&core.device, &core.layouts.tex_group_layout, &texture, &core.sampler);
        core.state.surfaces.insert(
            surface_id,
            SurfaceTexEntry {
                generation,
                width,
                height,
                _texture: texture,
                bind_group,
            },
        );
    }

    pub fn remove_surface(&self, surface_id: u64) {
        let mut core = self.core.lock().unwrap();
        core.state.surfaces.remove(&surface_id);
    }

    /// Encodes all 8 primitive kinds in exact Z-order via wgpu, submits to GPU, and reads back straight-alpha RGBA8 pixels.
    pub fn render_offscreen(&self, frame: WgpuFrameInput) -> Result<WgpuRenderedFrame, CrossError> {
        let w = frame.width.max(1);
        let h = frame.height.max(1);
        let mut core_guard = self.core.lock().unwrap();
        let core = &mut *core_guard;

        let padded_row = (w * 4).next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
        let needs_target = match &core.state.pool.offscreen_target {
            Some(t) => t.width != w || t.height != h,
            None => true,
        };
        if needs_target {
            let texture = core.device.create_texture(&wgpu::TextureDescriptor {
                label: Some("gpx_offscreen_target"),
                size: wgpu::Extent3d {
                    width: w,
                    height: h,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba8Unorm,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
                view_formats: &[],
            });
            let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
            let readback_size = (padded_row as u64) * (h as u64);
            let staging = core.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("gpx_readback_staging"),
                size: readback_size,
                usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
                mapped_at_creation: false,
            });
            core.state.pool.offscreen_target = Some(PooledOffscreenTarget {
                width: w,
                height: h,
                padded_row,
                texture,
                view,
                staging,
            });
        }
        let off = core.state.pool.offscreen_target.take().unwrap();

        let t0 = Instant::now();
        let mut encoder = core.device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("gpx_frame_encoder"),
        });
        let offscreen_pipes = core.pipes.clone();
        core.encode_into_view(&mut encoder, &off.view, &offscreen_pipes, &frame);

        encoder.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo {
                texture: &off.texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::TexelCopyBufferInfo {
                buffer: &off.staging,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(off.padded_row),
                    rows_per_image: Some(h),
                },
            },
            wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
        );
        let cmd_buf = encoder.finish();
        let encode_ms = t0.elapsed().as_secs_f64() * 1000.0;

        let t1 = Instant::now();
        core.queue.submit(std::iter::once(cmd_buf));

        let map_result = {
            let slice = off.staging.slice(..);
            let (tx, rx) = std::sync::mpsc::channel();
            slice.map_async(wgpu::MapMode::Read, move |res| {
                let _ = tx.send(res);
            });
            core.device.poll(wgpu::Maintain::Wait);
            rx.recv()
                .map_err(|e| CrossError::RenderError {
                    msg: format!("readback channel error: {e}"),
                })
                .and_then(|r| {
                    r.map_err(|e| CrossError::RenderError {
                        msg: format!("staging buffer map failed: {e}"),
                    })
                })
        };
        let submit_ms = t1.elapsed().as_secs_f64() * 1000.0;
        if let Err(e) = map_result {
            core.state.pool.offscreen_target = Some(off);
            return Err(e);
        }

        let mapped = off.staging.slice(..).get_mapped_range();
        let row_bytes = (w * 4) as usize;
        let mut pixels = Vec::with_capacity(row_bytes * (h as usize));
        for row in 0..h {
            let start = (row * off.padded_row) as usize;
            let row_slice = &mapped[start..start + row_bytes];
            if row_slice.chunks_exact(4).all(|px| px[3] == 255) {
                pixels.extend_from_slice(row_slice);
                continue;
            }
            for px in row_slice.chunks_exact(4) {
                let a = px[3];
                if a == 255 {
                    pixels.extend_from_slice(px);
                } else if a == 0 {
                    pixels.extend_from_slice(&[0, 0, 0, 0]);
                } else {
                    let a32 = a as u32;
                    let half = a32 / 2;
                    pixels.push(((px[0] as u32 * 255 + half) / a32).min(255) as u8);
                    pixels.push(((px[1] as u32 * 255 + half) / a32).min(255) as u8);
                    pixels.push(((px[2] as u32 * 255 + half) / a32).min(255) as u8);
                    pixels.push(a);
                }
            }
        }
        drop(mapped);
        off.staging.unmap();
        core.state.pool.offscreen_target = Some(off);

        Ok(WgpuRenderedFrame {
            encode_ms,
            submit_ms,
            width: w,
            height: h,
            pixels,
        })
    }
}
