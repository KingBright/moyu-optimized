use bytemuck::{Pod, Zeroable};
use moyu_art::{
    ATLAS_SIZE, CELL_H, CELL_W, MAX_FISH, PackedSprite, Sprite, SpriteAtlas, build_noise_texture,
    build_wave_texture, cell_origin,
};
use moyu_core::{
    BODY_HALF, BODY_LEFT, BODY_LENGTH, BODY_NOSE, BODY_SEGMENTS, BODY_WIDTH, BedFit, DESIGN_H,
    DESIGN_W, DisplayMode, QualityPreset, design_to_screen, fit_bed,
};
use moyu_scene::{Layer, LookEnv, SceneFrame};
use std::collections::HashMap;
use std::f32::consts::FRAC_PI_2;
use wgpu::util::DeviceExt;

const SHADER_SRC: &str = include_str!("shaders.wgsl");
const SHADOW_MIP_COUNT: u32 = 4; // LOD 0..=3 covers max shader LOD 2.0
const SPRITE_SLOT_STRIDE: u64 = 256; // aligned to min_uniform_buffer_offset_alignment
const DROP_SLOT_STRIDE: u64 = 512; // >= 400 bytes, aligned to 256
const MAX_DROP_BATCHES: usize = 4; // 96 drops max per frame
const RIPPLE_SLEEP_SECS: f32 = 7.5; // 0.975^675 < 1e-7 -> visually flat

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct SpriteVertex {
    pub pos: [f32; 2],
    pub uv: [f32; 2],
    pub color: [f32; 4],
    pub fog: [f32; 4],
    pub light: [f32; 4],
}

impl SpriteVertex {
    const ATTRS: [wgpu::VertexAttribute; 5] = wgpu::vertex_attr_array![
        0 => Float32x2,
        1 => Float32x2,
        2 => Float32x4,
        3 => Float32x4,
        4 => Float32x4,
    ];

    fn layout() -> wgpu::VertexBufferLayout<'static> {
        wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<SpriteVertex>() as wgpu::BufferAddress,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &Self::ATTRS,
        }
    }
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct DropUniforms {
    drops: [[f32; 4]; 24],
    params: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct SimUniforms {
    bed_u: [f32; 4],
    bed_v: [f32; 4],
    params: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct CausticUniforms {
    bed_u: [f32; 4],
    bed_v: [f32; 4],
    params: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct CloudUniforms {
    view_wind: [f32; 4],
    params: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct BedUniforms {
    bed_u: [f32; 4],
    bed_v: [f32; 4],
    shift_texel: [f32; 4],
    caustic_tint_k: [f32; 4],
    extra: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct SpriteUniforms {
    view_mode: [f32; 4],
    light_k: [f32; 4],
    misc: [f32; 4],
    plant_look: [f32; 4],
    plant_air: [f32; 4],
    plant_tint: [f32; 4],
    plant_sky: [f32; 4],
    _pad: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct SurfaceUniforms {
    bed_u: [f32; 4],
    bed_v: [f32; 4],
    view_sim: [f32; 4],
    sun_time: [f32; 4],
    amps: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct FinalUniforms {
    bed_u: [f32; 4],
    bed_v: [f32; 4],
    moon_disc: [f32; 4],
    view_time_refract: [f32; 4],
    p1: [f32; 4],
    p2: [f32; 4],
    p3: [f32; 4],
    p4: [f32; 4],
    glint_color: [f32; 4],
    sky: [f32; 4],
    tint: [f32; 4],
    sun: [f32; 4],
    pond_tint: [f32; 4],
    deep: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct FloaterUniforms {
    view_time_snow: [f32; 4],
    p1: [f32; 4],
    p2: [f32; 4],
    p3: [f32; 4],
    tint: [f32; 4],
    sky: [f32; 4],
}

#[derive(Debug, Clone, Copy, Default)]
pub struct RenderStats {
    pub ripples_active: bool,
    pub caustics_active: bool,
    pub cloud_updated: bool,
    pub shadow_active: bool,
    pub total_vertices: usize,
    pub total_indices: usize,
    pub draw_calls: usize,
}

struct MipTexture {
    texture: wgpu::Texture,
    full_view: wgpu::TextureView,
    mip_views: Vec<wgpu::TextureView>,
    width: u32,
    height: u32,
    mip_count: u32,
}

struct RenderTarget {
    #[allow(dead_code)]
    texture: wgpu::Texture,
    view: wgpu::TextureView,
    width: u32,
    height: u32,
}

#[derive(Default)]
struct LayerSlice {
    first_index: u32,
    index_count: u32,
}

#[derive(Default)]
struct CpuGeometry {
    verts: Vec<SpriteVertex>,
    indices: Vec<u32>,
    layers: [Vec<SpriteVertex>; 9],
    layer_ix: [Vec<u32>; 9],
    slices: [LayerSlice; 9],
}

impl CpuGeometry {
    fn clear(&mut self) {
        self.verts.clear();
        self.indices.clear();
        for l in 0..9 {
            self.layers[l].clear();
            self.layer_ix[l].clear();
            self.slices[l] = LayerSlice::default();
        }
    }

    fn finalize(&mut self) {
        self.verts.clear();
        self.indices.clear();
        for l in 0..9 {
            let base_v = self.verts.len() as u32;
            let first_i = self.indices.len() as u32;
            self.verts.extend_from_slice(&self.layers[l]);
            for &ix in &self.layer_ix[l] {
                self.indices.push(base_v + ix);
            }
            self.slices[l] = LayerSlice {
                first_index: first_i,
                index_count: self.layer_ix[l].len() as u32,
            };
        }
    }
}

/// Prefer non-sRGB swapchain format so shader values match WebGL2 display-space 1:1.
pub fn preferred_surface_format(formats: &[wgpu::TextureFormat]) -> wgpu::TextureFormat {
    for &f in formats {
        if matches!(f, wgpu::TextureFormat::Bgra8Unorm | wgpu::TextureFormat::Rgba8Unorm) {
            return f;
        }
    }
    formats.first().copied().unwrap_or(wgpu::TextureFormat::Rgba8Unorm)
}

/// Preferred GPU backends: honors `WGPU_BACKEND` env; on Windows prefers DX12 (native DWM Flip Model + 26% faster 4K) with Vulkan fallback; never loads legacy OpenGL/WGL.
pub fn preferred_backends() -> wgpu::Backends {
    if let Some(env_b) = wgpu::Backends::from_env() {
        return env_b;
    }
    #[cfg(target_os = "windows")]
    {
        wgpu::Backends::DX12
    }
    #[cfg(not(target_os = "windows"))]
    {
        wgpu::Backends::PRIMARY
    }
}

/// Create a headless LowPower wgpu Device & Queue (used for offscreen tests, benchmarks, or headless tooling).
pub fn create_headless_device() -> Result<(wgpu::Instance, wgpu::Adapter, wgpu::Device, wgpu::Queue), String> {
    let backends = preferred_backends();
    let mut instance = wgpu::Instance::new(&wgpu::InstanceDescriptor {
        backends,
        ..Default::default()
    });
    let adapter = match pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::LowPower,
        compatible_surface: None,
        force_fallback_adapter: false,
    })) {
        Some(a) => a,
        None => {
            instance = wgpu::Instance::new(&wgpu::InstanceDescriptor {
                backends: wgpu::Backends::PRIMARY,
                ..Default::default()
            });
            pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::LowPower,
                compatible_surface: None,
                force_fallback_adapter: false,
            }))
            .ok_or_else(|| "no suitable GPU adapter found".to_string())?
        }
    };

    let (device, queue) = pollster::block_on(adapter.request_device(
        &wgpu::DeviceDescriptor {
            label: Some("moyu-headless-device"),
            required_features: wgpu::Features::empty(),
            required_limits: wgpu::Limits::downlevel_webgl2_defaults().using_resolution(adapter.limits()),
            memory_hints: wgpu::MemoryHints::MemoryUsage,
        },
        None,
    ))
    .map_err(|e| format!("request_device failed: {e}"))?;

    Ok((instance, adapter, device, queue))
}

fn calc_mip_count(w: u32, h: u32) -> u32 {
    (w.max(h) as f32).log2().floor() as u32 + 1
}

pub struct PondRenderer {
    surface_format: wgpu::TextureFormat,

    // Samplers
    samp_clamp: wgpu::Sampler,
    samp_repeat: wgpu::Sampler,
    samp_trilinear: wgpu::Sampler,

    // Bind group layouts
    bgl_mip: wgpu::BindGroupLayout,
    bgl_drop: wgpu::BindGroupLayout,
    bgl_sim: wgpu::BindGroupLayout,
    bgl_caustic: wgpu::BindGroupLayout,
    bgl_cloud: wgpu::BindGroupLayout,
    bgl_bed: wgpu::BindGroupLayout,
    bgl_sprite: wgpu::BindGroupLayout,
    bgl_surface: wgpu::BindGroupLayout,
    bgl_final: wgpu::BindGroupLayout,
    bgl_floater: wgpu::BindGroupLayout,

    // Pipelines
    pipe_mip_rgba: wgpu::RenderPipeline,
    pipe_mip_r8: wgpu::RenderPipeline,
    pipe_drop: wgpu::RenderPipeline,
    pipe_sim: wgpu::RenderPipeline,
    pipe_caustic: wgpu::RenderPipeline,
    pipe_cloud: wgpu::RenderPipeline,
    pipe_bed: wgpu::RenderPipeline,
    pipe_sprite_shadow_r8: wgpu::RenderPipeline,
    pipe_sprite_under: wgpu::RenderPipeline, // renders to Rgba8Unorm scene FBO
    pipe_sprite_final: wgpu::RenderPipeline, // renders to surface_format
    pipe_sprite_glow: wgpu::RenderPipeline,  // additive blend on surface_format
    pipe_surface: wgpu::RenderPipeline,
    pipe_final: wgpu::RenderPipeline,
    pipe_floater: wgpu::RenderPipeline,
    pipe_overlay: wgpu::RenderPipeline,

    // Retained vector UI overlay (uploaded only when dirty)
    ui_overlay_tex: Option<RenderTarget>,
    ui_overlay_bg: Option<wgpu::BindGroup>,
    ui_overlay_active: bool,

    // Static textures
    noise_tex: RenderTarget,
    wave_tex: RenderTarget,
    zero_r8: RenderTarget,
    one_r8: RenderTarget,
    zero_rg16f: RenderTarget,

    // Atlas & seasonal bed/mask
    atlas: MipTexture,
    atlas_rects: HashMap<String, PackedSprite>,
    atlas_dirty: bool,
    bed: MipTexture,
    float_mask: MipTexture,
    bed_source_w: u32,
    bed_source_h: u32,

    // Dynamic targets
    scene_rt: RenderTarget,
    shadow_rt: MipTexture,
    caustic_rt: RenderTarget,
    surface_rt: RenderTarget,
    cloud_rt: Option<RenderTarget>,
    sim_rt: [RenderTarget; 2],
    sim_idx: usize,
    sim_acc: f32,

    // Zero-loss power-saving state
    ripple_awake_secs: f32,
    ripple_cleared: bool,
    last_cloud_time: f32,
    last_cloud_cover: f32,
    cloud_valid: bool,

    // Uniform buffers
    ub_drop: wgpu::Buffer,
    ub_sim: wgpu::Buffer,
    ub_caustic: wgpu::Buffer,
    ub_cloud: wgpu::Buffer,
    ub_bed: wgpu::Buffer,
    ub_sprite: wgpu::Buffer,
    ub_surface: wgpu::Buffer,
    ub_final: wgpu::Buffer,
    ub_floater: wgpu::Buffer,

    // Persistent unified vertex/index buffers
    vbo: wgpu::Buffer,
    vbo_cap: usize,
    ibo: wgpu::Buffer,
    ibo_cap: usize,
    geom: CpuGeometry,

    // Cached bind groups for current size/textures (0 per-frame allocations!)
    bg_drop: [wgpu::BindGroup; 2],
    bg_sim: [wgpu::BindGroup; 2],
    bg_caustic: wgpu::BindGroup,
    bg_cloud: wgpu::BindGroup,
    bg_surface_live: [wgpu::BindGroup; 2],
    bg_surface_sleep: wgpu::BindGroup,
    bg_shadow_mips: Vec<wgpu::BindGroup>,
    cached_pass_key: Option<(u8, bool, bool)>,
    bg_sprite_cached: Option<wgpu::BindGroup>,
    bg_bed_cached: Option<wgpu::BindGroup>,
    bg_final_cached: Option<wgpu::BindGroup>,
    bg_floater_cached: Option<wgpu::BindGroup>,

    // Viewport state
    logical_w: f32,
    logical_h: f32,
    phys_w: u32,
    phys_h: u32,
    dpr: f32,
    quality: QualityPreset,
    display_mode: DisplayMode,
    bed_fit: BedFit,

    pub last_stats: RenderStats,
}

impl PondRenderer {
    pub fn new(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        surface_format: wgpu::TextureFormat,
        atlas_cpu: &SpriteAtlas,
        bed_rgba: &[u8],
        bed_w: u32,
        bed_h: u32,
        float_mask_rgba: &[u8],
        mask_w: u32,
        mask_h: u32,
        logical_w: f32,
        logical_h: f32,
        dpr: f32,
        quality: QualityPreset,
        display_mode: DisplayMode,
    ) -> Self {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("moyu-shaders"),
            source: wgpu::ShaderSource::Wgsl(SHADER_SRC.into()),
        });

        let samp_clamp = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("samp-clamp"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::FilterMode::Nearest,
            ..Default::default()
        });
        let samp_repeat = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("samp-repeat"),
            address_mode_u: wgpu::AddressMode::Repeat,
            address_mode_v: wgpu::AddressMode::Repeat,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::FilterMode::Nearest,
            ..Default::default()
        });
        let samp_trilinear = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("samp-trilinear"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });

        let tex_entry = |binding: u32, vis: wgpu::ShaderStages| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: vis,
            ty: wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Float { filterable: true },
                view_dimension: wgpu::TextureViewDimension::D2,
                multisampled: false,
            },
            count: None,
        };
        let samp_entry = |binding: u32, vis: wgpu::ShaderStages| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: vis,
            ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
            count: None,
        };
        let ub_entry = |binding: u32, vis: wgpu::ShaderStages, dyn_off: bool| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: vis,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Uniform,
                has_dynamic_offset: dyn_off,
                min_binding_size: None,
            },
            count: None,
        };

        let vf = wgpu::ShaderStages::VERTEX_FRAGMENT;
        let f = wgpu::ShaderStages::FRAGMENT;

        let bgl_mip = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("bgl-mip"),
            entries: &[tex_entry(0, f), samp_entry(1, f)],
        });
        let bgl_drop = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("bgl-drop"),
            entries: &[ub_entry(0, f, true), tex_entry(1, f), samp_entry(2, f)],
        });
        let bgl_sim = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("bgl-sim"),
            entries: &[ub_entry(0, f, false), tex_entry(1, f), tex_entry(2, f), samp_entry(3, f)],
        });
        let bgl_caustic = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("bgl-caustic"),
            entries: &[
                ub_entry(0, f, false),
                tex_entry(1, f),
                tex_entry(2, f),
                samp_entry(3, f),
                samp_entry(4, f),
            ],
        });
        let bgl_cloud = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("bgl-cloud"),
            entries: &[ub_entry(0, f, false), tex_entry(1, f), samp_entry(2, f)],
        });
        let bgl_bed = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("bgl-bed"),
            entries: &[
                ub_entry(0, f, false),
                tex_entry(1, f),
                tex_entry(2, f),
                tex_entry(3, f),
                tex_entry(4, f),
                tex_entry(5, f),
                samp_entry(6, f),
                samp_entry(7, f),
            ],
        });
        let bgl_sprite = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("bgl-sprite"),
            entries: &[
                ub_entry(0, vf, true),
                tex_entry(1, f),
                tex_entry(2, f),
                tex_entry(3, f),
                tex_entry(4, wgpu::ShaderStages::VERTEX),
                samp_entry(5, f),
                samp_entry(6, vf),
            ],
        });
        let bgl_surface = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("bgl-surface"),
            entries: &[
                ub_entry(0, f, false),
                tex_entry(1, f),
                tex_entry(2, f),
                tex_entry(3, f),
                samp_entry(4, f),
                samp_entry(5, f),
            ],
        });
        let bgl_final = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("bgl-final"),
            entries: &[
                ub_entry(0, f, false),
                tex_entry(1, f),
                tex_entry(2, f),
                tex_entry(3, f),
                tex_entry(4, f),
                tex_entry(5, f),
                tex_entry(6, f),
                samp_entry(7, f),
                samp_entry(8, f),
                samp_entry(9, f),
            ],
        });
        let bgl_floater = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("bgl-floater"),
            entries: &[
                ub_entry(0, vf, false),
                tex_entry(1, f),
                tex_entry(2, wgpu::ShaderStages::VERTEX),
                tex_entry(3, f),
                tex_entry(4, f),
                tex_entry(5, f),
                samp_entry(6, f),
                samp_entry(7, vf),
                samp_entry(8, f),
            ],
        });

        let make_quad_pipe = |label: &str,
                              bgl: &wgpu::BindGroupLayout,
                              fs_entry: &str,
                              format: wgpu::TextureFormat| {
            let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some(label),
                bind_group_layouts: &[bgl],
                push_constant_ranges: &[],
            });
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
                layout: Some(&layout),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some("vs_quad"),
                    buffers: &[],
                    compilation_options: Default::default(),
                },
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some(fs_entry),
                    targets: &[Some(wgpu::ColorTargetState {
                        format,
                        blend: None,
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                    compilation_options: Default::default(),
                }),
                primitive: wgpu::PrimitiveState::default(),
                depth_stencil: None,
                multisample: wgpu::MultisampleState::default(),
                multiview: None,
                cache: None,
            })
        };

        let premul_blend = wgpu::BlendState {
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
        };
        let additive_blend = wgpu::BlendState {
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
        };

        let make_mesh_pipe = |label: &str,
                              bgl: &wgpu::BindGroupLayout,
                              vs_entry: &str,
                              fs_entry: &str,
                              format: wgpu::TextureFormat,
                              blend: wgpu::BlendState| {
            let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some(label),
                bind_group_layouts: &[bgl],
                push_constant_ranges: &[],
            });
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
                layout: Some(&layout),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some(vs_entry),
                    buffers: &[SpriteVertex::layout()],
                    compilation_options: Default::default(),
                },
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some(fs_entry),
                    targets: &[Some(wgpu::ColorTargetState {
                        format,
                        blend: Some(blend),
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                    compilation_options: Default::default(),
                }),
                primitive: wgpu::PrimitiveState::default(),
                depth_stencil: None,
                multisample: wgpu::MultisampleState::default(),
                multiview: None,
                cache: None,
            })
        };

        let pipe_mip_rgba = make_quad_pipe("pipe-mip-rgba", &bgl_mip, "fs_downsample", wgpu::TextureFormat::Rgba8Unorm);
        let pipe_mip_r8 = make_quad_pipe("pipe-mip-r8", &bgl_mip, "fs_downsample", wgpu::TextureFormat::R8Unorm);
        let pipe_drop = make_quad_pipe("pipe-drop", &bgl_drop, "fs_drop", wgpu::TextureFormat::Rg16Float);
        let pipe_sim = make_quad_pipe("pipe-sim", &bgl_sim, "fs_sim", wgpu::TextureFormat::Rg16Float);
        let pipe_caustic = make_quad_pipe("pipe-caustic", &bgl_caustic, "fs_caustic", wgpu::TextureFormat::R8Unorm);
        let pipe_cloud = make_quad_pipe("pipe-cloud", &bgl_cloud, "fs_cloud", wgpu::TextureFormat::R8Unorm);
        let pipe_bed = make_quad_pipe("pipe-bed", &bgl_bed, "fs_bed", wgpu::TextureFormat::Rgba8Unorm);
        let pipe_surface = make_quad_pipe("pipe-surface", &bgl_surface, "fs_surface", wgpu::TextureFormat::Rgba8Unorm);
        let pipe_final = make_quad_pipe("pipe-final", &bgl_final, "fs_final", surface_format);

        let pipe_sprite_shadow_r8 = make_mesh_pipe(
            "pipe-shadow-r8",
            &bgl_sprite,
            "vs_sprite",
            "fs_sprite_shadow_r8",
            wgpu::TextureFormat::R8Unorm,
            premul_blend,
        );
        let pipe_sprite_under = make_mesh_pipe(
            "pipe-sprite-under",
            &bgl_sprite,
            "vs_sprite",
            "fs_sprite",
            wgpu::TextureFormat::Rgba8Unorm,
            premul_blend,
        );
        let pipe_sprite_final = make_mesh_pipe(
            "pipe-sprite-final",
            &bgl_sprite,
            "vs_sprite",
            "fs_sprite",
            surface_format,
            premul_blend,
        );
        let pipe_sprite_glow = make_mesh_pipe(
            "pipe-sprite-glow",
            &bgl_sprite,
            "vs_sprite",
            "fs_sprite",
            surface_format,
            additive_blend,
        );
        let pipe_floater = make_mesh_pipe(
            "pipe-floater",
            &bgl_floater,
            "vs_float",
            "fs_float",
            surface_format,
            premul_blend,
        );
        let pipe_overlay = {
            let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("pipe-overlay"),
                bind_group_layouts: &[&bgl_mip],
                push_constant_ranges: &[],
            });
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("pipe-overlay"),
                layout: Some(&layout),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some("vs_quad"),
                    buffers: &[],
                    compilation_options: Default::default(),
                },
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some("fs_overlay"),
                    targets: &[Some(wgpu::ColorTargetState {
                        format: surface_format,
                        blend: Some(premul_blend),
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                    compilation_options: Default::default(),
                }),
                primitive: wgpu::PrimitiveState::default(),
                depth_stencil: None,
                multisample: wgpu::MultisampleState::default(),
                multiview: None,
                cache: None,
            })
        };

        // Static procedural noise & wave textures
        let noise_bytes = build_noise_texture(256, 1337);
        let wave_bytes = build_wave_texture(256, 7331);
        let noise_tex = Self::create_data_tex(device, queue, "noise", 256, 256, wgpu::TextureFormat::Rgba8Unorm, &noise_bytes, 4);
        let wave_tex = Self::create_data_tex(device, queue, "wave", 256, 256, wgpu::TextureFormat::Rgba8Unorm, &wave_bytes, 4);
        let zero_r8 = Self::create_data_tex(device, queue, "zero-r8", 1, 1, wgpu::TextureFormat::R8Unorm, &[0u8], 1);
        let one_r8 = Self::create_data_tex(device, queue, "one-r8", 1, 1, wgpu::TextureFormat::R8Unorm, &[255u8], 1);
        let zero_rg16f = Self::create_data_tex(device, queue, "zero-rg16f", 1, 1, wgpu::TextureFormat::Rg16Float, &[0u8; 4], 4);

        // Atlas, bed, floatMask mipmapped textures
        let atlas = Self::create_mip_tex(device, "atlas", ATLAS_SIZE, ATLAS_SIZE, wgpu::TextureFormat::Rgba8Unorm, calc_mip_count(ATLAS_SIZE, ATLAS_SIZE));
        queue.write_texture(
            atlas.texture.as_image_copy(),
            &atlas_cpu.data,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(ATLAS_SIZE * 4),
                rows_per_image: Some(ATLAS_SIZE),
            },
            wgpu::Extent3d { width: ATLAS_SIZE, height: ATLAS_SIZE, depth_or_array_layers: 1 },
        );

        let max_dim = device.limits().max_texture_dimension_2d;
        let bed = Self::upload_bed_mip(device, queue, "bed", bed_rgba, bed_w, bed_h, max_dim);
        let float_mask = Self::upload_bed_mip(device, queue, "float-mask", float_mask_rgba, mask_w, mask_h, max_dim);

        // Generate initial mips for atlas, bed, float_mask in a single submission
        let mut init_enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("moyu-init-mips"),
        });
        Self::generate_mips_enc(device, &mut init_enc, &bgl_mip, &pipe_mip_rgba, &samp_clamp, &atlas);
        Self::generate_mips_enc(device, &mut init_enc, &bgl_mip, &pipe_mip_rgba, &samp_clamp, &bed);
        Self::generate_mips_enc(device, &mut init_enc, &bgl_mip, &pipe_mip_rgba, &samp_clamp, &float_mask);
        queue.submit(Some(init_enc.finish()));

        // Uniform buffers
        let make_ub = |label: &str, size: u64| {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(label),
                size,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            })
        };
        let ub_drop = make_ub("ub-drop", DROP_SLOT_STRIDE * MAX_DROP_BATCHES as u64);
        let ub_sim = make_ub("ub-sim", std::mem::size_of::<SimUniforms>() as u64);
        let ub_caustic = make_ub("ub-caustic", std::mem::size_of::<CausticUniforms>() as u64);
        let ub_cloud = make_ub("ub-cloud", std::mem::size_of::<CloudUniforms>() as u64);
        let ub_bed = make_ub("ub-bed", std::mem::size_of::<BedUniforms>() as u64);
        let ub_sprite = make_ub("ub-sprite", SPRITE_SLOT_STRIDE * 8);
        let ub_surface = make_ub("ub-surface", std::mem::size_of::<SurfaceUniforms>() as u64);
        let ub_final = make_ub("ub-final", std::mem::size_of::<FinalUniforms>() as u64);
        let ub_floater = make_ub("ub-floater", std::mem::size_of::<FloaterUniforms>() as u64);

        let vbo_cap = 8192usize;
        let ibo_cap = 16384usize;
        let vbo = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("moyu-vbo"),
            size: (vbo_cap * std::mem::size_of::<SpriteVertex>()) as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let ibo = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("moyu-ibo"),
            size: (ibo_cap * std::mem::size_of::<u32>()) as u64,
            usage: wgpu::BufferUsages::INDEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        let (phys_w, phys_h) = Self::compute_phys_size(logical_w, logical_h, dpr, quality);
        let (scene_rt, shadow_rt, caustic_rt, surface_rt, sim_rt) =
            Self::alloc_targets(device, logical_w, logical_h, phys_w, phys_h);

        let (bg_drop, bg_sim, bg_caustic, bg_cloud, bg_surface_live, bg_surface_sleep) =
            Self::build_static_bind_groups(
                device,
                &bgl_drop,
                &bgl_sim,
                &bgl_caustic,
                &bgl_cloud,
                &bgl_surface,
                &ub_drop,
                &ub_sim,
                &ub_caustic,
                &ub_cloud,
                &ub_surface,
                &sim_rt,
                &zero_rg16f,
                &float_mask,
                &noise_tex,
                &wave_tex,
                &samp_clamp,
                &samp_repeat,
            );
        let bg_shadow_mips = Self::build_mip_bind_groups(device, &bgl_mip, &samp_clamp, &shadow_rt);

        let bed_fit = fit_bed(bed_w as f64, bed_h as f64, logical_w as f64, logical_h as f64, true, display_mode);

        Self {
            surface_format,
            samp_clamp,
            samp_repeat,
            samp_trilinear,
            bgl_mip,
            bgl_drop,
            bgl_sim,
            bgl_caustic,
            bgl_cloud,
            bgl_bed,
            bgl_sprite,
            bgl_surface,
            bgl_final,
            bgl_floater,
            pipe_mip_rgba,
            pipe_mip_r8,
            pipe_drop,
            pipe_sim,
            pipe_caustic,
            pipe_cloud,
            pipe_bed,
            pipe_sprite_shadow_r8,
            pipe_sprite_under,
            pipe_sprite_final,
            pipe_sprite_glow,
            pipe_surface,
            pipe_final,
            pipe_floater,
            pipe_overlay,
            ui_overlay_tex: None,
            ui_overlay_bg: None,
            ui_overlay_active: false,
            noise_tex,
            wave_tex,
            zero_r8,
            one_r8,
            zero_rg16f,
            atlas,
            atlas_rects: atlas_cpu.rects.clone(),
            atlas_dirty: false,
            bed,
            float_mask,
            bed_source_w: bed_w,
            bed_source_h: bed_h,
            scene_rt,
            shadow_rt,
            caustic_rt,
            surface_rt,
            cloud_rt: None,
            sim_rt,
            sim_idx: 0,
            sim_acc: 0.0,
            ripple_awake_secs: 0.0,
            ripple_cleared: true,
            last_cloud_time: -100.0,
            last_cloud_cover: -1.0,
            cloud_valid: false,
            ub_drop,
            ub_sim,
            ub_caustic,
            ub_cloud,
            ub_bed,
            ub_sprite,
            ub_surface,
            ub_final,
            ub_floater,
            vbo,
            vbo_cap,
            ibo,
            ibo_cap,
            geom: CpuGeometry::default(),
            bg_drop,
            bg_sim,
            bg_caustic,
            bg_cloud,
            bg_surface_live,
            bg_surface_sleep,
            bg_shadow_mips,
            cached_pass_key: None,
            bg_sprite_cached: None,
            bg_bed_cached: None,
            bg_final_cached: None,
            bg_floater_cached: None,
            logical_w,
            logical_h,
            phys_w,
            phys_h,
            dpr,
            quality,
            display_mode,
            bed_fit,
            last_stats: RenderStats::default(),
        }
    }

    pub fn bed_fit(&self) -> BedFit {
        self.bed_fit
    }

    pub fn phys_size(&self) -> (u32, u32) {
        (self.phys_w, self.phys_h)
    }

    pub fn surface_format(&self) -> wgpu::TextureFormat {
        self.surface_format
    }

    fn compute_phys_size(logical_w: f32, logical_h: f32, dpr: f32, quality: QualityPreset) -> (u32, u32) {
        // Keep full sharpness; only cap extreme pixel counts (>3.6M on Eco/Ultra)
        let eff_dpr = match quality {
            QualityPreset::High => dpr.max(1.0),
            QualityPreset::Eco | QualityPreset::Ultra => dpr.clamp(1.0, 1.5),
        };
        let px = logical_w * logical_h * eff_dpr * eff_dpr;
        let cap = 8_294_400.0f32; // up to 4K native
        let k = if px > cap { (cap / px).sqrt() } else { 1.0 };
        let w = (logical_w * eff_dpr * k).round().max(1.0) as u32;
        let h = (logical_h * eff_dpr * k).round().max(1.0) as u32;
        (w, h)
    }

    fn create_data_tex(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        label: &str,
        width: u32,
        height: u32,
        format: wgpu::TextureFormat,
        data: &[u8],
        bpp: u32,
    ) -> RenderTarget {
        let texture = device.create_texture_with_data(
            queue,
            &wgpu::TextureDescriptor {
                label: Some(label),
                size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
            },
            wgpu::util::TextureDataOrder::LayerMajor,
            data,
        );
        let _ = bpp;
        let view = texture.create_view(&Default::default());
        RenderTarget { texture, view, width, height }
    }

    fn create_rt(
        device: &wgpu::Device,
        label: &str,
        width: u32,
        height: u32,
        format: wgpu::TextureFormat,
    ) -> RenderTarget {
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some(label),
            size: wgpu::Extent3d { width: width.max(1), height: height.max(1), depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let view = texture.create_view(&Default::default());
        RenderTarget { texture, view, width: width.max(1), height: height.max(1) }
    }

    fn create_mip_tex(
        device: &wgpu::Device,
        label: &str,
        width: u32,
        height: u32,
        format: wgpu::TextureFormat,
        mip_count: u32,
    ) -> MipTexture {
        let w = width.max(1);
        let h = height.max(1);
        let max_mips = calc_mip_count(w, h);
        let mc = mip_count.clamp(1, max_mips);
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some(label),
            size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
            mip_level_count: mc,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::TEXTURE_BINDING
                | wgpu::TextureUsages::RENDER_ATTACHMENT
                | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let full_view = texture.create_view(&Default::default());
        let mip_views = (0..mc)
            .map(|level| {
                texture.create_view(&wgpu::TextureViewDescriptor {
                    base_mip_level: level,
                    mip_level_count: Some(1),
                    ..Default::default()
                })
            })
            .collect();
        MipTexture { texture, full_view, mip_views, width: w, height: h, mip_count: mc }
    }

    fn upload_bed_mip(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        label: &str,
        rgba: &[u8],
        w: u32,
        h: u32,
        max_dim: u32,
    ) -> MipTexture {
        // Only downscale if device hardware texture limit is smaller than the 4K painting
        let (tw, th, owned);
        let bytes: &[u8] = if w <= max_dim && h <= max_dim {
            tw = w;
            th = h;
            rgba
        } else {
            let k = max_dim as f32 / w.max(h) as f32;
            tw = (w as f32 * k).round().max(1.0) as u32;
            th = (h as f32 * k).round().max(1.0) as u32;
            let img = image::RgbaImage::from_raw(w, h, rgba.to_vec())
                .expect("valid rgba buffer for bed resize");
            let resized = image::imageops::resize(&img, tw, th, image::imageops::FilterType::Triangle);
            owned = resized.into_raw();
            &owned
        };
        let tex = Self::create_mip_tex(device, label, tw, th, wgpu::TextureFormat::Rgba8Unorm, calc_mip_count(tw, th));
        queue.write_texture(
            tex.texture.as_image_copy(),
            bytes,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(tw * 4),
                rows_per_image: Some(th),
            },
            wgpu::Extent3d { width: tw, height: th, depth_or_array_layers: 1 },
        );
        tex
    }

    fn build_mip_bind_groups(
        device: &wgpu::Device,
        bgl_mip: &wgpu::BindGroupLayout,
        samp: &wgpu::Sampler,
        tex: &MipTexture,
    ) -> Vec<wgpu::BindGroup> {
        (1..tex.mip_count as usize)
            .map(|level| {
                device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some("bg-mip-cached"),
                    layout: bgl_mip,
                    entries: &[
                        wgpu::BindGroupEntry {
                            binding: 0,
                            resource: wgpu::BindingResource::TextureView(&tex.mip_views[level - 1]),
                        },
                        wgpu::BindGroupEntry {
                            binding: 1,
                            resource: wgpu::BindingResource::Sampler(samp),
                        },
                    ],
                })
            })
            .collect()
    }

    fn generate_mips_cached(
        encoder: &mut wgpu::CommandEncoder,
        pipe_mip: &wgpu::RenderPipeline,
        tex: &MipTexture,
        bgs: &[wgpu::BindGroup],
        max_levels: usize,
    ) {
        let count = max_levels.min(bgs.len());
        for i in 0..count {
            let level = i + 1;
            let mut rpass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("pass-mip"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &tex.mip_views[level],
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                ..Default::default()
            });
            rpass.set_pipeline(pipe_mip);
            rpass.set_bind_group(0, &bgs[i], &[]);
            rpass.draw(0..3, 0..1);
        }
    }

    fn generate_mips_enc(
        device: &wgpu::Device,
        encoder: &mut wgpu::CommandEncoder,
        bgl_mip: &wgpu::BindGroupLayout,
        pipe_mip: &wgpu::RenderPipeline,
        samp: &wgpu::Sampler,
        tex: &MipTexture,
    ) {
        for level in 1..tex.mip_count as usize {
            let bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("bg-mip"),
                layout: bgl_mip,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: wgpu::BindingResource::TextureView(&tex.mip_views[level - 1]),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::Sampler(samp),
                    },
                ],
            });
            let mut rpass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("pass-mip"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &tex.mip_views[level],
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                ..Default::default()
            });
            rpass.set_pipeline(pipe_mip);
            rpass.set_bind_group(0, &bg, &[]);
            rpass.draw(0..3, 0..1);
        }
    }

    fn alloc_targets(
        device: &wgpu::Device,
        logical_w: f32,
        logical_h: f32,
        phys_w: u32,
        phys_h: u32,
    ) -> (RenderTarget, MipTexture, RenderTarget, RenderTarget, [RenderTarget; 2]) {
        // Lossless high-quality effect target ratios matching gl.js high preset
        let ew = (logical_w * 0.5).ceil().max(1.0) as u32;
        let eh = (logical_h * 0.5).ceil().max(1.0) as u32;
        let sim_w = ((logical_w / 3.0).ceil() as u32).clamp(1, 640);
        let sim_h = ((logical_h / 3.0).ceil() as u32).clamp(1, 640);

        let scene_rt = Self::create_rt(device, "rt-scene", phys_w, phys_h, wgpu::TextureFormat::Rgba8Unorm);
        let shadow_rt = Self::create_mip_tex(device, "rt-shadow", ew, eh, wgpu::TextureFormat::R8Unorm, SHADOW_MIP_COUNT);
        let caustic_rt = Self::create_rt(device, "rt-caustic", ew, eh, wgpu::TextureFormat::R8Unorm);
        let surface_rt = Self::create_rt(device, "rt-surface", ew, eh, wgpu::TextureFormat::Rgba8Unorm);
        let sim_a = Self::create_rt(device, "rt-sim-a", sim_w, sim_h, wgpu::TextureFormat::Rg16Float);
        let sim_b = Self::create_rt(device, "rt-sim-b", sim_w, sim_h, wgpu::TextureFormat::Rg16Float);
        (scene_rt, shadow_rt, caustic_rt, surface_rt, [sim_a, sim_b])
    }

    #[allow(clippy::too_many_arguments)]
    fn build_static_bind_groups(
        device: &wgpu::Device,
        bgl_drop: &wgpu::BindGroupLayout,
        bgl_sim: &wgpu::BindGroupLayout,
        bgl_caustic: &wgpu::BindGroupLayout,
        bgl_cloud: &wgpu::BindGroupLayout,
        bgl_surface: &wgpu::BindGroupLayout,
        ub_drop: &wgpu::Buffer,
        ub_sim: &wgpu::Buffer,
        ub_caustic: &wgpu::Buffer,
        ub_cloud: &wgpu::Buffer,
        ub_surface: &wgpu::Buffer,
        sim_rt: &[RenderTarget; 2],
        zero_rg16f: &RenderTarget,
        float_mask: &MipTexture,
        noise_tex: &RenderTarget,
        wave_tex: &RenderTarget,
        samp_clamp: &wgpu::Sampler,
        samp_repeat: &wgpu::Sampler,
    ) -> (
        [wgpu::BindGroup; 2],
        [wgpu::BindGroup; 2],
        wgpu::BindGroup,
        wgpu::BindGroup,
        [wgpu::BindGroup; 2],
        wgpu::BindGroup,
    ) {
        let drop_size = std::num::NonZeroU64::new(std::mem::size_of::<DropUniforms>() as u64);
        let make_drop = |i: usize| {
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("bg-drop"),
                layout: bgl_drop,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                            buffer: ub_drop,
                            offset: 0,
                            size: drop_size,
                        }),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::TextureView(&sim_rt[i].view),
                    },
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: wgpu::BindingResource::Sampler(samp_clamp),
                    },
                ],
            })
        };
        let make_sim = |i: usize| {
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("bg-sim"),
                layout: bgl_sim,
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: ub_sim.as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&sim_rt[i].view) },
                    wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(&float_mask.full_view) },
                    wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::Sampler(samp_clamp) },
                ],
            })
        };
        let bg_caustic = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("bg-caustic"),
            layout: bgl_caustic,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: ub_caustic.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&noise_tex.view) },
                wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(&float_mask.full_view) },
                wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::Sampler(samp_repeat) },
                wgpu::BindGroupEntry { binding: 4, resource: wgpu::BindingResource::Sampler(samp_clamp) },
            ],
        });
        let bg_cloud = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("bg-cloud"),
            layout: bgl_cloud,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: ub_cloud.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&noise_tex.view) },
                wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::Sampler(samp_repeat) },
            ],
        });
        let make_surf = |height_view: &wgpu::TextureView| {
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("bg-surface"),
                layout: bgl_surface,
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: ub_surface.as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(height_view) },
                    wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(&wave_tex.view) },
                    wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::TextureView(&noise_tex.view) },
                    wgpu::BindGroupEntry { binding: 4, resource: wgpu::BindingResource::Sampler(samp_clamp) },
                    wgpu::BindGroupEntry { binding: 5, resource: wgpu::BindingResource::Sampler(samp_repeat) },
                ],
            })
        };
        (
            [make_drop(0), make_drop(1)],
            [make_sim(0), make_sim(1)],
            bg_caustic,
            bg_cloud,
            [make_surf(&sim_rt[0].view), make_surf(&sim_rt[1].view)],
            make_surf(&zero_rg16f.view),
        )
    }

    fn rebuild_static_bind_groups(&mut self, device: &wgpu::Device) {
        let (bg_drop, bg_sim, bg_caustic, bg_cloud, bg_surface_live, bg_surface_sleep) =
            Self::build_static_bind_groups(
                device,
                &self.bgl_drop,
                &self.bgl_sim,
                &self.bgl_caustic,
                &self.bgl_cloud,
                &self.bgl_surface,
                &self.ub_drop,
                &self.ub_sim,
                &self.ub_caustic,
                &self.ub_cloud,
                &self.ub_surface,
                &self.sim_rt,
                &self.zero_rg16f,
                &self.float_mask,
                &self.noise_tex,
                &self.wave_tex,
                &self.samp_clamp,
                &self.samp_repeat,
            );
        self.bg_drop = bg_drop;
        self.bg_sim = bg_sim;
        self.bg_caustic = bg_caustic;
        self.bg_cloud = bg_cloud;
        self.bg_surface_live = bg_surface_live;
        self.bg_surface_sleep = bg_surface_sleep;
        self.bg_shadow_mips = Self::build_mip_bind_groups(device, &self.bgl_mip, &self.samp_clamp, &self.shadow_rt);
        self.cached_pass_key = None;
        self.bg_sprite_cached = None;
        self.bg_bed_cached = None;
        self.bg_final_cached = None;
        self.bg_floater_cached = None;
    }

    pub fn resize(
        &mut self,
        device: &wgpu::Device,
        logical_w: f32,
        logical_h: f32,
        dpr: f32,
        quality: QualityPreset,
        display_mode: DisplayMode,
    ) {
        let lw = logical_w.max(1.0);
        let lh = logical_h.max(1.0);
        if (self.logical_w - lw).abs() < 0.5
            && (self.logical_h - lh).abs() < 0.5
            && (self.dpr - dpr).abs() < 0.01
            && self.quality == quality
            && self.display_mode == display_mode
        {
            return;
        }
        self.logical_w = lw;
        self.logical_h = lh;
        self.dpr = dpr;
        self.quality = quality;
        self.display_mode = display_mode;
        let (pw, ph) = Self::compute_phys_size(lw, lh, dpr, quality);
        self.phys_w = pw;
        self.phys_h = ph;
        let (scene_rt, shadow_rt, caustic_rt, surface_rt, sim_rt) =
            Self::alloc_targets(device, lw, lh, pw, ph);
        self.scene_rt = scene_rt;
        self.shadow_rt = shadow_rt;
        self.caustic_rt = caustic_rt;
        self.surface_rt = surface_rt;
        self.sim_rt = sim_rt;
        self.cloud_rt = None;
        self.cloud_valid = false;
        self.sim_idx = 0;
        self.sim_acc = 0.0;
        self.ripple_awake_secs = 0.0;
        self.ripple_cleared = false;
        self.bed_fit = fit_bed(
            self.bed_source_w as f64,
            self.bed_source_h as f64,
            lw as f64,
            lh as f64,
            true,
            display_mode,
        );
        self.rebuild_static_bind_groups(device);
    }

    /// Replace seasonal background & float mask, dropping previous season's GPU textures immediately.
    pub fn set_background(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        bed_rgba: &[u8],
        bed_w: u32,
        bed_h: u32,
        float_mask_rgba: &[u8],
        mask_w: u32,
        mask_h: u32,
    ) {
        let max_dim = device.limits().max_texture_dimension_2d;
        self.bed = Self::upload_bed_mip(device, queue, "bed", bed_rgba, bed_w, bed_h, max_dim);
        self.float_mask = Self::upload_bed_mip(device, queue, "float-mask", float_mask_rgba, mask_w, mask_h, max_dim);
        self.bed_source_w = bed_w;
        self.bed_source_h = bed_h;
        self.bed_fit = fit_bed(
            bed_w as f64,
            bed_h as f64,
            self.logical_w as f64,
            self.logical_h as f64,
            true,
            self.display_mode,
        );
        let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("moyu-season-mips"),
        });
        Self::generate_mips_enc(device, &mut enc, &self.bgl_mip, &self.pipe_mip_rgba, &self.samp_clamp, &self.bed);
        Self::generate_mips_enc(device, &mut enc, &self.bgl_mip, &self.pipe_mip_rgba, &self.samp_clamp, &self.float_mask);
        queue.submit(Some(enc.finish()));
        self.ripple_awake_secs = 0.0;
        self.ripple_cleared = false;
        self.rebuild_static_bind_groups(device);
    }

    /// Upload retained premultiplied-RGBA vector UI overlay (call only when UI is dirty).
    pub fn set_ui_overlay(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        width: u32,
        height: u32,
        premul_rgba: &[u8],
    ) {
        if width == 0 || height == 0 || premul_rgba.len() != (width * height * 4) as usize {
            self.ui_overlay_active = false;
            return;
        }
        let need_alloc = match &self.ui_overlay_tex {
            Some(rt) => rt.width != width || rt.height != height,
            None => true,
        };
        if need_alloc {
            let texture = device.create_texture(&wgpu::TextureDescriptor {
                label: Some("moyu-ui-overlay"),
                size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba8Unorm,
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
            });
            let view = texture.create_view(&Default::default());
            let bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("bg-ui-overlay"),
                layout: &self.bgl_mip,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: wgpu::BindingResource::TextureView(&view),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::Sampler(&self.samp_clamp),
                    },
                ],
            });
            self.ui_overlay_tex = Some(RenderTarget { texture, view, width, height });
            self.ui_overlay_bg = Some(bg);
        }
        if let Some(rt) = &self.ui_overlay_tex {
            queue.write_texture(
                rt.texture.as_image_copy(),
                premul_rgba,
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(width * 4),
                    rows_per_image: Some(height),
                },
                wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
            );
            self.ui_overlay_active = true;
        }
    }

    pub fn clear_ui_overlay(&mut self) {
        self.ui_overlay_active = false;
    }

    /// Upload a single fish cell into the GPU sprite atlas (marks mipmap dirty for next frame).
    pub fn upload_fish_cell(&mut self, queue: &wgpu::Queue, cell: usize, sprite: &Sprite) {
        if cell >= MAX_FISH {
            return;
        }
        let (ox, oy) = cell_origin(cell);
        let mut cell_buf = vec![0u8; (CELL_W * CELL_H * 4) as usize];
        let cw = sprite.width.min(CELL_W);
        let ch = sprite.height.min(CELL_H);
        let row_bytes = (cw * 4) as usize;
        for row in 0..ch {
            let di = (row * CELL_W * 4) as usize;
            let si = (row * sprite.width * 4) as usize;
            cell_buf[di..di + row_bytes].copy_from_slice(&sprite.data[si..si + row_bytes]);
        }
        queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &self.atlas.texture,
                mip_level: 0,
                origin: wgpu::Origin3d { x: ox, y: oy, z: 0 },
                aspect: wgpu::TextureAspect::All,
            },
            &cell_buf,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(CELL_W * 4),
                rows_per_image: Some(CELL_H),
            },
            wgpu::Extent3d { width: CELL_W, height: CELL_H, depth_or_array_layers: 1 },
        );
        self.atlas_dirty = true;
    }

    /// Upload the full CPU SpriteAtlas (e.g. after re-packing or fish batch rebuild).
    pub fn upload_full_atlas(&mut self, queue: &wgpu::Queue, atlas_cpu: &SpriteAtlas) {
        queue.write_texture(
            self.atlas.texture.as_image_copy(),
            &atlas_cpu.data,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(ATLAS_SIZE * 4),
                rows_per_image: Some(ATLAS_SIZE),
            },
            wgpu::Extent3d { width: ATLAS_SIZE, height: ATLAS_SIZE, depth_or_array_layers: 1 },
        );
        self.atlas_rects = atlas_cpu.rects.clone();
        self.atlas_dirty = true;
    }

    fn build_geometry(&mut self, frame: &SceneFrame) {
        self.geom.clear();

        // 1. Floaters
        let lw = self.logical_w as f64;
        let lh = self.logical_h as f64;
        let bed = self.bed_fit;
        let [x0, y0] = design_to_screen(&bed, 0.0, 0.0, lw, lh);
        let [x1, y1] = design_to_screen(&bed, 1.0, 0.0, lw, lh);
        let k_scale = (x1 - x0).hypot(y1 - y0) as f32;
        let turn = bed.turn as f32 * FRAC_PI_2;
        let dw = DESIGN_W as f32;
        let dh = DESIGN_H as f32;
        const M: f32 = 1.08;
        const CORNERS: [[f32; 2]; 4] = [[-M, -M], [M, -M], [M, M], [-M, M]];

        let fl_idx = Layer::Floaters as usize;
        for f in &frame.floaters {
            let [sx64, sy64] = design_to_screen(&bed, f.ix as f64, f.iy as f64, lw, lh);
            let sx = sx64 as f32;
            let sy = sy64 as f32;
            let (sr, cr) = f.rot.sin_cos();
            let (sa, ca) = (f.rot + f.angle + turn).sin_cos();
            let pr = f.irx.max(f.iry) * k_scale + 3.0;
            let probe = [sx / self.logical_w, 1.0 - sy / self.logical_h, pr / self.logical_w, pr / self.logical_h];
            let base = self.geom.layers[fl_idx].len() as u32;
            for &[lx, ly] in &CORNERS {
                let ex = lx * f.irx;
                let ey = ly * f.iry;
                self.geom.layers[fl_idx].push(SpriteVertex {
                    pos: [
                        sx + f.dx + (ex * ca - ey * sa) * k_scale,
                        sy + f.dy + (ex * sa + ey * ca) * k_scale,
                    ],
                    uv: [(f.ix + ex * cr - ey * sr) / dw, (f.iy + ex * sr + ey * cr) / dh],
                    color: [lx, ly, f.push, f.snow_k],
                    fog: probe,
                    light: [f.wet_kind, f.pool, f.seed, 0.0],
                });
            }
            self.geom.layer_ix[fl_idx].extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
        }

        // 2. Sprites
        for sp in &frame.sprites {
            let Some(def) = self.atlas_rects.get(&sp.sprite) else {
                continue;
            };
            let li = sp.layer as usize;
            let w = def.w as f32 / def.ppu * sp.sx;
            let h = def.h as f32 / def.ppu * sp.sy;
            let ox = -def.px * w;
            let oy = -def.py * h;
            let (s, c) = sp.angle.sin_cos();
            let base = self.geom.layers[li].len() as u32;
            let uvs = [
                [def.u0, def.v0],
                [def.u1, def.v0],
                [def.u1, def.v1],
                [def.u0, def.v1],
            ];
            let locals = [[ox, oy], [ox + w, oy], [ox + w, oy + h], [ox, oy + h]];
            for i in 0..4 {
                let [a, b] = locals[i];
                self.geom.layers[li].push(SpriteVertex {
                    pos: [sp.x + a * c - b * s, sp.y + a * s + b * c],
                    uv: uvs[i],
                    color: sp.color,
                    fog: sp.fog,
                    light: [0.0; 4],
                });
            }
            self.geom.layer_ix[li].extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
        }

        // 3. Plants (8x6 bent grid)
        for pl in &frame.plants {
            let Some(def) = self.atlas_rects.get(&pl.sprite) else {
                continue;
            };
            let li = pl.layer as usize;
            const COLS: usize = 8;
            const ROWS: usize = 6;
            let w = def.w as f32 / def.ppu * pl.sx;
            let h = def.h as f32 / def.ppu * pl.sy;
            let (sa, ca) = pl.angle.sin_cos();
            let base = self.geom.layers[li].len() as u32;
            let py_den = def.py.max(1.0 - def.py).max(1e-4);
            let gloss = if pl.leaf { -1.0 } else { -2.0 };
            for j in 0..=ROWS {
                let v = j as f32 / ROWS as f32;
                let ly = (v - def.py) / py_den;
                for i in 0..=COLS {
                    let u = i as f32 / COLS as f32;
                    let lx = (u - 0.5) * 2.0;
                    let mut px = (u - def.px) * w;
                    let mut py = (v - def.py) * h;
                    if pl.leaf {
                        py += pl.bend * lx * lx * (1.0 - 0.35 * ly * ly);
                        px += pl.bend * lx * ly * 0.35;
                    } else {
                        let up = (-ly).max(0.0);
                        px += pl.bend * up * up;
                    }
                    self.geom.layers[li].push(SpriteVertex {
                        pos: [pl.x + px * ca - py * sa, pl.y + px * sa + py * ca],
                        uv: [def.u0 + u * (def.u1 - def.u0), def.v0 + v * (def.v1 - def.v0)],
                        color: pl.color,
                        fog: pl.fog,
                        light: [lx, ly, pl.unit, gloss],
                    });
                }
            }
            for j in 0..ROWS as u32 {
                for i in 0..COLS as u32 {
                    let a = base + j * (COLS as u32 + 1) + i;
                    let row_next = a + COLS as u32 + 1;
                    self.geom.layer_ix[li].extend_from_slice(&[a, a + 1, row_next + 1, a, row_next + 1, row_next]);
                }
            }
        }

        // 4. Fish spine strips
        let af = ATLAS_SIZE as f32;
        let du = CELL_W as f32 / af;
        let body_half = BODY_HALF as f32;
        let body_nose = BODY_NOSE as f32;
        let body_left = BODY_LEFT as f32;
        let body_width = BODY_WIDTH as f32;
        let seg_units = (BODY_LENGTH / BODY_SEGMENTS as f64) as f32;
        for fc in &frame.fish {
            if fc.cell >= MAX_FISH {
                continue;
            }
            let li = fc.layer as usize;
            let (ox, oy) = cell_origin(fc.cell);
            let hh = body_half * fc.s * fc.k;
            let u0 = ox as f32 / af;
            let v0 = oy as f32 / af;
            let v1 = (oy + CELL_H) as f32 / af;
            let first = self.geom.layers[li].len() as u32;
            let n = BODY_SEGMENTS as i32;
            for j in -1..=(n + 1) {
                let i = j.clamp(0, n) as usize;
                let mut px = fc.pose[i][0] as f32;
                let mut py = fc.pose[i][1] as f32;
                let nx = fc.pose[i][2] as f32;
                let ny = fc.pose[i][3] as f32;
                if j == -1 || j == n + 1 {
                    let sgn = if j < 0 { 1.0 } else { -1.0 };
                    px += ny * 2.0 * fc.s * sgn;
                    py -= nx * 2.0 * fc.s * sgn;
                }
                let lx = if j == -1 {
                    36.0
                } else if j == n + 1 {
                    -60.0
                } else {
                    body_nose - i as f32 * seg_units
                };
                let u = u0 + (lx - body_left) / body_width * du;
                let gx = fc.cx + (px - fc.cx) * fc.k + fc.dx;
                let gy = fc.cy + (py - fc.cy) * fc.k + fc.dy;
                let (wn, m, gs) = match &fc.light {
                    Some(l) if j >= 0 && j <= n => (l.widths[i], l.metal, l.gloss),
                    Some(l) => (0.0, l.metal, l.gloss),
                    None => (0.0, 0.0, 0.0),
                };
                self.geom.layers[li].push(SpriteVertex {
                    pos: [gx - nx * hh, gy - ny * hh],
                    uv: [u, v0],
                    color: fc.color,
                    fog: fc.fog,
                    light: [-1.0, wn, m, gs],
                });
                self.geom.layers[li].push(SpriteVertex {
                    pos: [gx + nx * hh, gy + ny * hh],
                    uv: [u, v1],
                    color: fc.color,
                    fog: fc.fog,
                    light: [1.0, wn, m, gs],
                });
            }
            for j in 0..(BODY_SEGMENTS as u32 + 2) {
                let a = first + j * 2;
                self.geom.layer_ix[li].extend_from_slice(&[a, a + 1, a + 2, a + 1, a + 3, a + 2]);
            }
        }

        self.geom.finalize();
    }

    fn upload_geometry(&mut self, device: &wgpu::Device, queue: &wgpu::Queue) {
        if self.geom.verts.len() > self.vbo_cap {
            self.vbo_cap = self.geom.verts.len().next_power_of_two().max(8192);
            self.vbo = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("moyu-vbo"),
                size: (self.vbo_cap * std::mem::size_of::<SpriteVertex>()) as u64,
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
        }
        if self.geom.indices.len() > self.ibo_cap {
            self.ibo_cap = self.geom.indices.len().next_power_of_two().max(16384);
            self.ibo = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("moyu-ibo"),
                size: (self.ibo_cap * std::mem::size_of::<u32>()) as u64,
                usage: wgpu::BufferUsages::INDEX | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
        }
        if !self.geom.verts.is_empty() {
            queue.write_buffer(&self.vbo, 0, bytemuck::cast_slice(&self.geom.verts));
        }
        if !self.geom.indices.is_empty() {
            queue.write_buffer(&self.ibo, 0, bytemuck::cast_slice(&self.geom.indices));
        }
    }

    /// Encode the complete pond render frame into `encoder`, outputting to `target_view`.
    /// Callers (e.g. egui UI overlay) can continue drawing into `target_view` in the same command buffer!
    pub fn render(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        target_view: &wgpu::TextureView,
        time: f32,
        dt: f32,
        env: &LookEnv,
        frame: &SceneFrame,
    ) {
        let mut stats = RenderStats::default();

        // 0. Regenerate atlas mipmaps only if fish sprites changed
        if self.atlas_dirty {
            Self::generate_mips_enc(device, encoder, &self.bgl_mip, &self.pipe_mip_rgba, &self.samp_clamp, &self.atlas);
            self.atlas_dirty = false;
        }

        // Build & upload unified vertex/index buffer once
        self.build_geometry(frame);
        self.upload_geometry(device, queue);
        stats.total_vertices = self.geom.verts.len();
        stats.total_indices = self.geom.indices.len();

        let w = self.logical_w;
        let h = self.logical_h;
        let aspect = w / h;
        let bu = [self.bed_fit.u[0] as f32, self.bed_fit.u[1] as f32, self.bed_fit.u[2] as f32, 0.0];
        let bv = [self.bed_fit.v[0] as f32, self.bed_fit.v[1] as f32, self.bed_fit.v[2] as f32, 0.0];

        // 1. Ripples with zero-loss auto-sleep
        let drop_count = frame.drops.len().min(MAX_DROP_BATCHES * 24);
        if drop_count > 0 {
            self.ripple_awake_secs = RIPPLE_SLEEP_SECS;
        }
        if !self.ripple_cleared {
            for rt in &self.sim_rt {
                let _rp = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("pass-sim-clear"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: &rt.view,
                        resolve_target: None,
                        ops: wgpu::Operations {
                            load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                            store: wgpu::StoreOp::Store,
                        },
                    })],
                    depth_stencil_attachment: None,
                    ..Default::default()
                });
            }
            self.ripple_cleared = true;
        }

        if self.ripple_awake_secs > 0.0 {
            stats.ripples_active = true;
            // Batch upload drop uniform slots
            let min_r = 2.6 * h / self.sim_rt[0].height as f32;
            let mut batch_idx = 0usize;
            for chunk in frame.drops[..drop_count].chunks(24) {
                let mut u = DropUniforms {
                    drops: [[0.0; 4]; 24],
                    params: [chunk.len() as f32, aspect, 0.0, 0.0],
                };
                for (i, d) in chunk.iter().enumerate() {
                    let r = d.r.max(min_r);
                    u.drops[i] = [
                        d.x / w,
                        1.0 - d.y / h,
                        r / h,
                        d.strength * (d.r / r + 0.25).min(1.0),
                    ];
                }
                queue.write_buffer(&self.ub_drop, batch_idx as u64 * DROP_SLOT_STRIDE, bytemuck::bytes_of(&u));
                batch_idx += 1;
            }
            for b in 0..batch_idx {
                let src = self.sim_idx;
                let dst = 1 - src;
                let mut rp = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("pass-drop"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: &self.sim_rt[dst].view,
                        resolve_target: None,
                        ops: wgpu::Operations {
                            load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                            store: wgpu::StoreOp::Store,
                        },
                    })],
                    depth_stencil_attachment: None,
                    ..Default::default()
                });
                rp.set_pipeline(&self.pipe_drop);
                rp.set_bind_group(0, &self.bg_drop[src], &[(b as u64 * DROP_SLOT_STRIDE) as u32]);
                rp.draw(0..3, 0..1);
                stats.draw_calls += 1;
                self.sim_idx = dst;
            }

            // Wave equation steps (90Hz fixed step, capped at 4)
            let sim_u = SimUniforms {
                bed_u: bu,
                bed_v: bv,
                params: [1.0 / self.sim_rt[0].width as f32, 1.0 / self.sim_rt[0].height as f32, 0.975, aspect],
            };
            queue.write_buffer(&self.ub_sim, 0, bytemuck::bytes_of(&sim_u));
            self.sim_acc = (self.sim_acc + dt * 90.0).min(4.0);
            while self.sim_acc >= 1.0 {
                self.sim_acc -= 1.0;
                let src = self.sim_idx;
                let dst = 1 - src;
                let mut rp = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("pass-sim"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: &self.sim_rt[dst].view,
                        resolve_target: None,
                        ops: wgpu::Operations {
                            load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                            store: wgpu::StoreOp::Store,
                        },
                    })],
                    depth_stencil_attachment: None,
                    ..Default::default()
                });
                rp.set_pipeline(&self.pipe_sim);
                rp.set_bind_group(0, &self.bg_sim[src], &[]);
                rp.draw(0..3, 0..1);
                stats.draw_calls += 1;
                self.sim_idx = dst;
            }

            self.ripple_awake_secs -= dt;
            if self.ripple_awake_secs <= 0.0 {
                self.ripple_awake_secs = 0.0;
                self.ripple_cleared = false;
            }
        }

        // 2. Caustics (skipped if env.caustic <= 0.001)
        let caustic_active = env.caustic > 0.001;
        if caustic_active {
            stats.caustics_active = true;
            let cu = CausticUniforms {
                bed_u: bu,
                bed_v: bv,
                params: [w, h, time, env.caustic_cell],
            };
            queue.write_buffer(&self.ub_caustic, 0, bytemuck::bytes_of(&cu));
            let mut rp = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("pass-caustic"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &self.caustic_rt.view,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                ..Default::default()
            });
            rp.set_pipeline(&self.pipe_caustic);
            rp.set_bind_group(0, &self.bg_caustic, &[]);
            rp.draw(0..3, 0..1);
            stats.draw_calls += 1;
        }

        // 3. Cloud shadows (constant 1x1 when cover <= 0 or >= 1; 12Hz refresh when 0 < cover < 1)
        let cover = env.cloud_cover;
        let cloud_mode: u8 = if cover > 0.0005 && cover < 0.9995 {
            if self.cloud_rt.is_none() {
                let cw = (w / 8.0).ceil().max(1.0) as u32;
                let ch = (h / 8.0).ceil().max(1.0) as u32;
                self.cloud_rt = Some(Self::create_rt(device, "rt-cloud", cw, ch, wgpu::TextureFormat::R8Unorm));
                self.cloud_valid = false;
                self.cached_pass_key = None;
            }
            let need_update = !self.cloud_valid
                || (time - self.last_cloud_time).abs() >= 0.083
                || (cover - self.last_cloud_cover).abs() >= 0.002;
            if need_update {
                stats.cloud_updated = true;
                let unit = w.max(h) * 4.2;
                let cu = CloudUniforms {
                    view_wind: [w, h, env.cloud_wind[0] / unit, env.cloud_wind[1] / unit],
                    params: [time, cover, unit, 0.0],
                };
                queue.write_buffer(&self.ub_cloud, 0, bytemuck::bytes_of(&cu));
                let rt = self.cloud_rt.as_ref().unwrap();
                let mut rp = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("pass-cloud"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: &rt.view,
                        resolve_target: None,
                        ops: wgpu::Operations {
                            load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                            store: wgpu::StoreOp::Store,
                        },
                    })],
                    depth_stencil_attachment: None,
                    ..Default::default()
                });
                rp.set_pipeline(&self.pipe_cloud);
                rp.set_bind_group(0, &self.bg_cloud, &[]);
                rp.draw(0..3, 0..1);
                stats.draw_calls += 1;
                self.last_cloud_time = time;
                self.last_cloud_cover = cover;
                self.cloud_valid = true;
            }
            2
        } else {
            if self.cloud_rt.is_some() {
                self.cloud_rt = None;
                self.cloud_valid = false;
                self.cached_pass_key = None;
            }
            if cover >= 0.9995 { 1 } else { 0 }
        };

        // Pack all 8 sprite uniform slots into ONE contiguous upload (1 staging blit instead of 8!)
        let make_sp_u = |mode: i32, bias: f32, caustic_k: f32, shadow_cloud: f32| SpriteUniforms {
            view_mode: [w, h, mode as f32, bias],
            light_k: [env.sun[0], env.sun[1], env.sun[2], env.sun_k],
            misc: [caustic_k, shadow_cloud, 0.0, 0.0],
            plant_look: [env.bright, env.sat, env.cloud_shade, env.wet_cover],
            plant_air: [env.sky_k, env.vignette, env.mist, env.flash],
            plant_tint: [env.tint[0], env.tint[1], env.tint[2], 0.0],
            plant_sky: [env.sky[0], env.sky[1], env.sky[2], 0.0],
            _pad: [0.0; 4],
        };
        let sp_slots = [
            make_sp_u(1, 0.15, 0.0, 0.0),               // 0: shadow
            make_sp_u(0, -0.9, env.caustic * 0.35, 0.0), // 1: under
            make_sp_u(0, 0.0, 0.0, 0.0),                // 2: surface
            make_sp_u(1, 0.4, 0.0, 1.0),                // 3: plantShadow
            make_sp_u(3, -0.8, 0.0, 0.0),               // 4: plants
            make_sp_u(1, 2.6, 0.0, 1.0),                // 5: airShadow
            make_sp_u(0, -0.2, 0.0, 0.0),               // 6: air
            make_sp_u(2, 0.0, 0.0, 0.0),                // 7: glow
        ];
        let mut sp_buf = [0u8; 8 * SPRITE_SLOT_STRIDE as usize];
        let sp_u_len = std::mem::size_of::<SpriteUniforms>();
        for (idx, u) in sp_slots.iter().enumerate() {
            let off = idx * SPRITE_SLOT_STRIDE as usize;
            sp_buf[off..off + sp_u_len].copy_from_slice(bytemuck::bytes_of(u));
        }
        queue.write_buffer(&self.ub_sprite, 0, &sp_buf);

        // Rebuild cached pass bind groups ONLY when cloud/caustic/shadow texture selection changes (0 allocs/frame!)
        let shadow_active = self.geom.slices[Layer::Shadow as usize].index_count > 0;
        let pass_key = (cloud_mode, caustic_active, shadow_active);
        if self.cached_pass_key != Some(pass_key) {
            let caustic_view = if caustic_active { &self.caustic_rt.view } else { &self.zero_r8.view };
            let cloud_view = match cloud_mode {
                2 => &self.cloud_rt.as_ref().unwrap().view,
                1 => &self.one_r8.view,
                _ => &self.zero_r8.view,
            };
            let shadow_view = if shadow_active { &self.shadow_rt.full_view } else { &self.zero_r8.view };
            let sp_size = std::num::NonZeroU64::new(sp_u_len as u64);

            self.bg_sprite_cached = Some(device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("bg-sprite-cached"),
                layout: &self.bgl_sprite,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                            buffer: &self.ub_sprite,
                            offset: 0,
                            size: sp_size,
                        }),
                    },
                    wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&self.atlas.full_view) },
                    wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(caustic_view) },
                    wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::TextureView(cloud_view) },
                    wgpu::BindGroupEntry { binding: 4, resource: wgpu::BindingResource::TextureView(&self.surface_rt.view) },
                    wgpu::BindGroupEntry { binding: 5, resource: wgpu::BindingResource::Sampler(&self.samp_trilinear) },
                    wgpu::BindGroupEntry { binding: 6, resource: wgpu::BindingResource::Sampler(&self.samp_clamp) },
                ],
            }));
            self.bg_bed_cached = Some(device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("bg-bed-cached"),
                layout: &self.bgl_bed,
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: self.ub_bed.as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&self.bed.full_view) },
                    wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(shadow_view) },
                    wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::TextureView(caustic_view) },
                    wgpu::BindGroupEntry { binding: 4, resource: wgpu::BindingResource::TextureView(&self.float_mask.full_view) },
                    wgpu::BindGroupEntry { binding: 5, resource: wgpu::BindingResource::TextureView(cloud_view) },
                    wgpu::BindGroupEntry { binding: 6, resource: wgpu::BindingResource::Sampler(&self.samp_trilinear) },
                    wgpu::BindGroupEntry { binding: 7, resource: wgpu::BindingResource::Sampler(&self.samp_clamp) },
                ],
            }));
            self.bg_final_cached = Some(device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("bg-final-cached"),
                layout: &self.bgl_final,
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: self.ub_final.as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&self.scene_rt.view) },
                    wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(&self.surface_rt.view) },
                    wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::TextureView(&self.noise_tex.view) },
                    wgpu::BindGroupEntry { binding: 4, resource: wgpu::BindingResource::TextureView(&self.float_mask.full_view) },
                    wgpu::BindGroupEntry { binding: 5, resource: wgpu::BindingResource::TextureView(cloud_view) },
                    wgpu::BindGroupEntry { binding: 6, resource: wgpu::BindingResource::TextureView(&self.bed.full_view) },
                    wgpu::BindGroupEntry { binding: 7, resource: wgpu::BindingResource::Sampler(&self.samp_trilinear) },
                    wgpu::BindGroupEntry { binding: 8, resource: wgpu::BindingResource::Sampler(&self.samp_clamp) },
                    wgpu::BindGroupEntry { binding: 9, resource: wgpu::BindingResource::Sampler(&self.samp_repeat) },
                ],
            }));
            self.bg_floater_cached = Some(device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("bg-floater-cached"),
                layout: &self.bgl_floater,
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: self.ub_floater.as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&self.bed.full_view) },
                    wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(&self.surface_rt.view) },
                    wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::TextureView(&self.noise_tex.view) },
                    wgpu::BindGroupEntry { binding: 4, resource: wgpu::BindingResource::TextureView(cloud_view) },
                    wgpu::BindGroupEntry { binding: 5, resource: wgpu::BindingResource::TextureView(&self.float_mask.full_view) },
                    wgpu::BindGroupEntry { binding: 6, resource: wgpu::BindingResource::Sampler(&self.samp_trilinear) },
                    wgpu::BindGroupEntry { binding: 7, resource: wgpu::BindingResource::Sampler(&self.samp_clamp) },
                    wgpu::BindGroupEntry { binding: 8, resource: wgpu::BindingResource::Sampler(&self.samp_repeat) },
                ],
            }));
            self.cached_pass_key = Some(pass_key);
        }

        let bg_sprite = self.bg_sprite_cached.as_ref().unwrap();
        let bg_bed = self.bg_bed_cached.as_ref().unwrap();
        let bg_final = self.bg_final_cached.as_ref().unwrap();
        let bg_floater_ref = self.bg_floater_cached.as_ref().unwrap();

        // 4. Underwater shadows on R8Unorm (sunny: only mip 0..=1 needed; cloudy: mip 0..=3!)
        let sh_slice = &self.geom.slices[Layer::Shadow as usize];
        if shadow_active {
            stats.shadow_active = true;
            {
                let mut rp = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("pass-shadow"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: &self.shadow_rt.mip_views[0],
                        resolve_target: None,
                        ops: wgpu::Operations {
                            load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                            store: wgpu::StoreOp::Store,
                        },
                    })],
                    depth_stencil_attachment: None,
                    ..Default::default()
                });
                rp.set_pipeline(&self.pipe_sprite_shadow_r8);
                rp.set_bind_group(0, bg_sprite, &[0]);
                rp.set_vertex_buffer(0, self.vbo.slice(..));
                rp.set_index_buffer(self.ibo.slice(..), wgpu::IndexFormat::Uint32);
                rp.draw_indexed(sh_slice.first_index..(sh_slice.first_index + sh_slice.index_count), 0, 0..1);
                stats.draw_calls += 1;
            }
            let mip_steps = if cloud_mode == 0 { 1 } else { (SHADOW_MIP_COUNT - 1) as usize };
            Self::generate_mips_cached(encoder, &self.pipe_mip_r8, &self.shadow_rt, &self.bg_shadow_mips, mip_steps);
        }

        // 5. Underwater scene (Bed + Under creatures merged in ONE RenderPass!)
        let fo = 11.0 * (w.min(h) / 800.0).min(1.2);
        let sx = env.shadow_dir[0] * fo / w;
        let sy = env.shadow_dir[1] * fo / h;
        let bed_u = BedUniforms {
            bed_u: bu,
            bed_v: bv,
            shift_texel: [
                bu[0] * sx + bu[1] * sy,
                bv[0] * sx + bv[1] * sy,
                1.0 / self.shadow_rt.width as f32,
                1.0 / self.shadow_rt.height as f32,
            ],
            caustic_tint_k: [env.caustic_tint[0], env.caustic_tint[1], env.caustic_tint[2], env.caustic],
            extra: [env.shadow, 0.0, 0.0, 0.0],
        };
        queue.write_buffer(&self.ub_bed, 0, bytemuck::bytes_of(&bed_u));
        {
            let mut rp = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("pass-scene"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &self.scene_rt.view,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                ..Default::default()
            });
            rp.set_pipeline(&self.pipe_bed);
            rp.set_bind_group(0, bg_bed, &[]);
            rp.draw(0..3, 0..1);
            stats.draw_calls += 1;

            let under = &self.geom.slices[Layer::Under as usize];
            if under.index_count > 0 {
                rp.set_pipeline(&self.pipe_sprite_under);
                rp.set_bind_group(0, bg_sprite, &[SPRITE_SLOT_STRIDE as u32]);
                rp.set_vertex_buffer(0, self.vbo.slice(..));
                rp.set_index_buffer(self.ibo.slice(..), wgpu::IndexFormat::Uint32);
                rp.draw_indexed(under.first_index..(under.first_index + under.index_count), 0, 0..1);
                stats.draw_calls += 1;
            }
        }

        // 6. Water surface (slopes, inlet flow, sun glitter)
        let surf_u = SurfaceUniforms {
            bed_u: bu,
            bed_v: bv,
            view_sim: [w, h, 1.0 / self.sim_rt[0].width as f32, 1.0 / self.sim_rt[0].height as f32],
            sun_time: [env.sun[0], env.sun[1], env.sun[2], time],
            amps: [if stats.ripples_active { env.ripple } else { 0.0 }, env.wave, 0.0, 0.0],
        };
        queue.write_buffer(&self.ub_surface, 0, bytemuck::bytes_of(&surf_u));
        {
            let mut rp = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("pass-surface"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &self.surface_rt.view,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                ..Default::default()
            });
            rp.set_pipeline(&self.pipe_surface);
            let bg_sf = if stats.ripples_active {
                &self.bg_surface_live[self.sim_idx]
            } else {
                &self.bg_surface_sleep
            };
            rp.set_bind_group(0, bg_sf, &[]);
            rp.draw(0..3, 0..1);
            stats.draw_calls += 1;
        }

        // 7. Final composite + floaters + surface + plantShadow + plants + airShadow + air + glow (SINGLE RENDER PASS!)
        let fn_u = FinalUniforms {
            bed_u: bu,
            bed_v: bv,
            moon_disc: env.moon_disc,
            view_time_refract: [w, h, time, env.refract],
            p1: [env.glint, env.sky_k, env.vignette, env.moon],
            p2: [env.bright, env.sat, env.shade, env.cloud_shade],
            p3: [env.mist, env.flash, env.pond.bright, env.pond.sat],
            p4: [env.pond_deep, 0.0, 0.0, 0.0],
            glint_color: [env.glint_color[0], env.glint_color[1], env.glint_color[2], 0.0],
            sky: [env.sky[0], env.sky[1], env.sky[2], 0.0],
            tint: [env.tint[0], env.tint[1], env.tint[2], 0.0],
            sun: [env.sun[0], env.sun[1], env.sun[2], 0.0],
            pond_tint: [env.pond.tint[0], env.pond.tint[1], env.pond.tint[2], 0.0],
            deep: [env.water[0], env.water[1], env.water[2], 0.0],
        };
        queue.write_buffer(&self.ub_final, 0, bytemuck::bytes_of(&fn_u));

        let fl_slice = &self.geom.slices[Layer::Floaters as usize];
        if fl_slice.index_count > 0 {
            let fl_u = FloaterUniforms {
                view_time_snow: [w, h, time, env.snow_cover],
                p1: [env.bright, env.sat, env.vignette, env.shade],
                p2: [env.sky_k, env.wet_cover, env.rain_k, env.cloud_shade],
                p3: [env.mist, env.flash, 0.0, 0.0],
                tint: [env.tint[0], env.tint[1], env.tint[2], 0.0],
                sky: [env.sky[0], env.sky[1], env.sky[2], 0.0],
            };
            queue.write_buffer(&self.ub_floater, 0, bytemuck::bytes_of(&fl_u));
        }

        {
            let mut rp = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("pass-final"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: target_view,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                ..Default::default()
            });

            // 7A. Water + dry banks composite
            rp.set_pipeline(&self.pipe_final);
            rp.set_bind_group(0, bg_final, &[]);
            rp.draw(0..3, 0..1);
            stats.draw_calls += 1;

            // Bind unified VBO/IBO once for all overlay draws
            if !self.geom.indices.is_empty() {
                rp.set_vertex_buffer(0, self.vbo.slice(..));
                rp.set_index_buffer(self.ibo.slice(..), wgpu::IndexFormat::Uint32);
            }

            // 7B. Floaters
            if fl_slice.index_count > 0 {
                rp.set_pipeline(&self.pipe_floater);
                rp.set_bind_group(0, bg_floater_ref, &[]);
                rp.draw_indexed(fl_slice.first_index..(fl_slice.first_index + fl_slice.index_count), 0, 0..1);
                stats.draw_calls += 1;
            }

            // 7C. Surface, PlantShadow, Plants, AirShadow, Air
            let above_layers: [(Layer, u32); 5] = [
                (Layer::Surface, 2),
                (Layer::PlantShadow, 3),
                (Layer::Plants, 4),
                (Layer::AirShadow, 5),
                (Layer::Air, 6),
            ];
            let mut bound_final_pipe = false;
            for (layer, slot) in above_layers {
                let s = &self.geom.slices[layer as usize];
                if s.index_count == 0 {
                    continue;
                }
                if !bound_final_pipe {
                    rp.set_pipeline(&self.pipe_sprite_final);
                    bound_final_pipe = true;
                }
                rp.set_bind_group(0, bg_sprite, &[(slot as u64 * SPRITE_SLOT_STRIDE) as u32]);
                rp.draw_indexed(s.first_index..(s.first_index + s.index_count), 0, 0..1);
                stats.draw_calls += 1;
            }

            // 7D. Additive Glow (lanterns, fireflies, sparkles)
            let glow = &self.geom.slices[Layer::Glow as usize];
            if glow.index_count > 0 {
                rp.set_pipeline(&self.pipe_sprite_glow);
                rp.set_bind_group(0, bg_sprite, &[(7 * SPRITE_SLOT_STRIDE) as u32]);
                rp.draw_indexed(glow.first_index..(glow.first_index + glow.index_count), 0, 0..1);
                stats.draw_calls += 1;
            }

            // 7E. Retained vector UI overlay (0 cost when hidden or wallpaper-only)
            if self.ui_overlay_active {
                if let Some(bg_ui) = &self.ui_overlay_bg {
                    rp.set_pipeline(&self.pipe_overlay);
                    rp.set_bind_group(0, bg_ui, &[]);
                    rp.draw(0..3, 0..1);
                    stats.draw_calls += 1;
                }
            }
        }

        self.last_stats = stats;
    }

    /// Render a frame into an offscreen RGBA8 texture and read it back to CPU memory (for headless testing & screenshots).
    pub fn render_to_rgba(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        time: f32,
        dt: f32,
        env: &LookEnv,
        frame: &SceneFrame,
    ) -> (u32, u32, Vec<u8>) {
        let w = self.phys_w;
        let h = self.phys_h;
        let tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("moyu-offscreen-out"),
            size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: self.surface_format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let view = tex.create_view(&Default::default());

        let unpadded_bpr = w * 4;
        let align = wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
        let padded_bpr = unpadded_bpr.div_ceil(align) * align;
        let buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("moyu-readback"),
            size: (padded_bpr * h) as u64,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });

        let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("moyu-offscreen-enc"),
        });
        self.render(device, queue, &mut enc, &view, time, dt, env, frame);
        enc.copy_texture_to_buffer(
            tex.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &buf,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(padded_bpr),
                    rows_per_image: Some(h),
                },
            },
            wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
        );
        queue.submit(Some(enc.finish()));

        let slice = buf.slice(..);
        let (tx, rx) = std::sync::mpsc::channel();
        slice.map_async(wgpu::MapMode::Read, move |res| {
            let _ = tx.send(res);
        });
        device.poll(wgpu::Maintain::Wait);
        rx.recv().expect("map channel").expect("map_async ok");

        let mapped = slice.get_mapped_range();
        let mut out = vec![0u8; (w * h * 4) as usize];
        let is_bgra = matches!(
            self.surface_format,
            wgpu::TextureFormat::Bgra8Unorm | wgpu::TextureFormat::Bgra8UnormSrgb
        );
        for row in 0..h as usize {
            let src = &mapped[row * padded_bpr as usize..row * padded_bpr as usize + unpadded_bpr as usize];
            let dst = &mut out[row * unpadded_bpr as usize..(row + 1) * unpadded_bpr as usize];
            if is_bgra {
                for px in 0..w as usize {
                    let i = px * 4;
                    dst[i] = src[i + 2];
                    dst[i + 1] = src[i + 1];
                    dst[i + 2] = src[i];
                    dst[i + 3] = src[i + 3];
                }
            } else {
                dst.copy_from_slice(src);
            }
        }
        drop(mapped);
        buf.unmap();
        (w, h, out)
    }
}
