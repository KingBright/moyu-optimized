// ============================================================================
// MoYu Native wgpu Shaders (1:1 lossless visual parity with gl.js + zero-loss power opts)
// Coordinate convention:
//   - wgpu render targets have UV (0,0) at TOP-LEFT, (1,1) at BOTTOM-RIGHT.
//   - gl_uv has (0,0) at BOTTOM-LEFT, (1,1) at TOP-RIGHT (matching gl.js).
//   - fbo_uv(gl_uv) maps gl_uv -> wgpu FBO sampling UV.
//   - bed_uv(gl_uv) maps gl_uv -> painted pond bed UV (top-left origin, matching PNG).
// ============================================================================

fn fbo_uv(gl_uv: vec2<f32>) -> vec2<f32> {
    return vec2<f32>(gl_uv.x, 1.0 - gl_uv.y);
}

fn bed_uv(gl_uv: vec2<f32>, bu: vec3<f32>, bv: vec3<f32>) -> vec2<f32> {
    let s = vec3<f32>(gl_uv.x, 1.0 - gl_uv.y, 1.0);
    return vec2<f32>(dot(bu, s), dot(bv, s));
}

// ============================================================================
// Shared Fullscreen Triangle Vertex Shader
// ============================================================================
struct QuadOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) gl_uv: vec2<f32>,
};

@vertex
fn vs_quad(@builtin(vertex_index) vid: u32) -> QuadOut {
    var positions = array<vec2<f32>, 3>(
        vec2<f32>(-1.0, -1.0),
        vec2<f32>(3.0, -1.0),
        vec2<f32>(-1.0, 3.0),
    );
    let p = positions[vid];
    var out: QuadOut;
    out.pos = vec4<f32>(p, 0.0, 1.0);
    out.gl_uv = p * 0.5 + 0.5;
    return out;
}

// ============================================================================
// Pass 0: Bilinear Mipmap Downsample (for bed, floatMask, atlas, shadow 0..3)
// ============================================================================
@group(0) @binding(0) var mip_tex: texture_2d<f32>;
@group(0) @binding(1) var mip_samp: sampler;

@fragment
fn fs_downsample(in: QuadOut) -> @location(0) vec4<f32> {
    return textureSampleLevel(mip_tex, mip_samp, fbo_uv(in.gl_uv), 0.0);
}

// ============================================================================
// Pass 7E: Custom Retained Vector UI Overlay (Premultiplied RGBA8, 1 triangle)
// ============================================================================
@fragment
fn fs_overlay(in: QuadOut) -> @location(0) vec4<f32> {
    return textureSampleLevel(mip_tex, mip_samp, fbo_uv(in.gl_uv), 0.0);
}

// ============================================================================
// Pass 1A: Ripple Drop Injection (Rg16Float)
// ============================================================================
struct DropUniforms {
    drops: array<vec4<f32>, 24>,
    params: vec4<f32>, // (count, aspect, 0, 0)
};

@group(0) @binding(0) var<uniform> u_drop: DropUniforms;
@group(0) @binding(1) var t_drop_state: texture_2d<f32>;
@group(0) @binding(2) var s_clamp: sampler;

@fragment
fn fs_drop(in: QuadOut) -> @location(0) vec4<f32> {
    var s = textureSampleLevel(t_drop_state, s_clamp, fbo_uv(in.gl_uv), 0.0);
    let count = i32(u_drop.params.x);
    let aspect = u_drop.params.y;
    for (var i = 0; i < 24; i = i + 1) {
        if (i >= count) {
            break;
        }
        let d = u_drop.drops[i];
        let r = length((in.gl_uv - d.xy) * vec2<f32>(aspect, 1.0)) / d.z;
        if (r < 1.0) {
            s.x += (0.5 + 0.5 * cos(r * 3.14159265)) * d.w;
        }
    }
    return s;
}

// ============================================================================
// Pass 1B: Wave Equation Ripple Simulation (Rg16Float)
// ============================================================================
struct SimUniforms {
    bed_u: vec4<f32>,
    bed_v: vec4<f32>,
    params: vec4<f32>, // (texel_x, texel_y, damp, aspect)
};

@group(0) @binding(0) var<uniform> u_sim: SimUniforms;
@group(0) @binding(1) var t_sim_state: texture_2d<f32>;
@group(0) @binding(2) var t_sim_float: texture_2d<f32>;
@group(0) @binding(3) var s_sim_clamp: sampler;

@fragment
fn fs_sim(in: QuadOut) -> @location(0) vec4<f32> {
    let uv = in.gl_uv;
    let tx = u_sim.params.xy;
    let damp = u_sim.params.z;
    let aspect = u_sim.params.w;

    var s = textureSampleLevel(t_sim_state, s_sim_clamp, fbo_uv(uv), 0.0);
    let avg = 0.25 * (
        textureSampleLevel(t_sim_state, s_sim_clamp, fbo_uv(uv + vec2<f32>(tx.x, 0.0)), 0.0).r
        + textureSampleLevel(t_sim_state, s_sim_clamp, fbo_uv(uv - vec2<f32>(tx.x, 0.0)), 0.0).r
        + textureSampleLevel(t_sim_state, s_sim_clamp, fbo_uv(uv + vec2<f32>(0.0, tx.y)), 0.0).r
        + textureSampleLevel(t_sim_state, s_sim_clamp, fbo_uv(uv - vec2<f32>(0.0, tx.y)), 0.0).r
    );
    s.y += (avg - s.x) * 1.9;
    let e = min(uv, vec2<f32>(1.0) - uv);
    let edge = smoothstep(0.0, 0.04, min(e.x * aspect, e.y));
    s.y *= mix(0.9, damp, edge);
    s.x += s.y;
    s.x = mix(s.x, avg, 0.012) * mix(0.95, 0.9993, edge);
    let mask = textureSampleLevel(t_sim_float, s_sim_clamp, bed_uv(uv, u_sim.bed_u.xyz, u_sim.bed_v.xyz), 0.0).r;
    return s * (1.0 - mask);
}

// ============================================================================
// Pass 2: Dual-Layer Voronoi Caustics (R8Unorm)
// Uses sin-free Dave Hoskins 2D hash inside the 3x3 Voronoi loop (removes 36 sin/px)
// while keeping identical Voronoi cell geometry and animation.
// ============================================================================
struct CausticUniforms {
    bed_u: vec4<f32>,
    bed_v: vec4<f32>,
    params: vec4<f32>, // (view_x, view_y, time, cell)
};

@group(0) @binding(0) var<uniform> u_caustic: CausticUniforms;
@group(0) @binding(1) var t_caustic_noise: texture_2d<f32>;
@group(0) @binding(2) var t_caustic_float: texture_2d<f32>;
@group(0) @binding(3) var s_caustic_repeat: sampler;
@group(0) @binding(4) var s_caustic_clamp: sampler;

fn fast_hash2(p_in: vec2<f32>) -> vec2<f32> {
    var p3 = fract(vec3<f32>(p_in.x, p_in.y, p_in.x) * vec3<f32>(0.1031, 0.1030, 0.0973));
    p3 += vec3<f32>(dot(p3, p3.yzx + 33.33));
    return fract((p3.xx + p3.yz) * p3.zy);
}

fn voronoi_edges(p: vec2<f32>, t: f32) -> f32 {
    let i = floor(p);
    let f = fract(p);
    var d1 = 9.0;
    var d2 = 9.0;
    for (var y = -1; y <= 1; y = y + 1) {
        for (var x = -1; x <= 1; x = x + 1) {
            let g = vec2<f32>(f32(x), f32(y));
            let h = fast_hash2(i + g);
            let c = g + 0.5 + 0.38 * sin(t * (0.55 + 0.45 * h.yx) + 6.2831 * h) - f;
            let d = dot(c, c);
            if (d < d1) {
                d2 = d1;
                d1 = d;
            } else if (d < d2) {
                d2 = d;
            }
        }
    }
    return sqrt(d2) - sqrt(d1);
}

@fragment
fn fs_caustic(in: QuadOut) -> @location(0) vec4<f32> {
    // Early-out solid dry banks & emergent rocks using mip-2 (4x4 neighborhood conservative check -> zero shoreline bleed, skips ~30% of all 36-sin Voronoi ALU!)
    let b = bed_uv(in.gl_uv, u_caustic.bed_u.xyz, u_caustic.bed_v.xyz);
    if (textureSampleLevel(t_caustic_float, s_caustic_clamp, b, 2.0).r >= 0.999) {
        return vec4<f32>(0.0, 0.0, 0.0, 1.0);
    }

    let view = u_caustic.params.xy;
    let time = u_caustic.params.z;
    let cell = u_caustic.params.w;

    let px = in.gl_uv * view;
    let w = textureSampleLevel(t_caustic_noise, s_caustic_repeat, px / 640.0 + vec2<f32>(time * 0.007, -time * 0.005), 0.0).rg - 0.5;
    let w2 = textureSampleLevel(t_caustic_noise, s_caustic_repeat, px / 300.0 + vec2<f32>(-time * 0.011, time * 0.008), 0.0).ba - 0.5;
    let p = px / cell + w * 1.3 + w2 * 0.5;
    let e1 = voronoi_edges(p, time * 0.8);
    let e2 = voronoi_edges(p * 1.55 + 7.3, time * 1.1 + 3.0);
    let k1 = 1.0 - smoothstep(0.0, 0.2, e1);
    let k2 = 1.0 - smoothstep(0.0, 0.16, e2);
    var c = k1 * k1 * k1 + 0.5 * k2 * k2 * k2;
    c *= 0.45 + 0.9 * textureSampleLevel(t_caustic_noise, s_caustic_repeat, px / 1200.0 + vec2<f32>(time * 0.004), 0.0).g;
    return vec4<f32>(c, c, c, 1.0);
}

// ============================================================================
// Pass 3: Drifting Cloud Shadows (R8Unorm, updated at <=12Hz when 0 < cover < 1)
// ============================================================================
struct CloudUniforms {
    view_wind: vec4<f32>, // (view_x, view_y, wind_x, wind_y)
    params: vec4<f32>,    // (time, cover, unit, 0)
};

@group(0) @binding(0) var<uniform> u_cloud: CloudUniforms;
@group(0) @binding(1) var t_cloud_noise: texture_2d<f32>;
@group(0) @binding(2) var s_cloud_repeat: sampler;

@fragment
fn fs_cloud(in: QuadOut) -> @location(0) vec4<f32> {
    let cover = u_cloud.params.y;
    if (cover <= 0.0) {
        return vec4<f32>(0.0, 0.0, 0.0, 1.0);
    }
    let view = u_cloud.view_wind.xy;
    let wind = u_cloud.view_wind.zw;
    let time = u_cloud.params.x;
    let unit = u_cloud.params.z;

    var p = in.gl_uv * view / unit - wind * time;
    let warp = vec2<f32>(
        textureSampleLevel(t_cloud_noise, s_cloud_repeat, p * 0.7 + vec2<f32>(0.13, time * 0.0011), 0.0).a,
        textureSampleLevel(t_cloud_noise, s_cloud_repeat, p * 0.7 + vec2<f32>(0.61, -time * 0.0009), 0.0).g
    ) - 0.5;
    p += warp * 0.08;
    let n = textureSampleLevel(t_cloud_noise, s_cloud_repeat, p, 0.0).r * 0.62
        + textureSampleLevel(t_cloud_noise, s_cloud_repeat, p * 2.1 + 0.31, 0.0).b * 0.26
        + textureSampleLevel(t_cloud_noise, s_cloud_repeat, p * 4.3 + 0.77, 0.0).g * 0.12;
    let thr = mix(0.63, 0.37, cover);
    let shade = smoothstep(thr - 0.03, thr + 0.045, n) * (0.7 + 0.3 * smoothstep(thr, thr + 0.1, n));
    return vec4<f32>(mix(shade, 1.0, smoothstep(0.85, 1.0, cover)), 0.0, 0.0, 1.0);
}

// ============================================================================
// Pass 5A: Underwater Pond Bed (reads R8Unorm shadow mips 0..3 + caustics + cloud)
// ============================================================================
struct BedUniforms {
    bed_u: vec4<f32>,
    bed_v: vec4<f32>,
    shift_texel: vec4<f32>,    // (float_shift.x, float_shift.y, shadow_texel.x, shadow_texel.y)
    caustic_tint_k: vec4<f32>, // (caustic_tint.rgb, caustic_k)
    extra: vec4<f32>,          // (shadow_k, 0, 0, 0)
};

@group(0) @binding(0) var<uniform> u_bed: BedUniforms;
@group(0) @binding(1) var t_bed_img: texture_2d<f32>;
@group(0) @binding(2) var t_bed_shadow: texture_2d<f32>;
@group(0) @binding(3) var t_bed_caustic: texture_2d<f32>;
@group(0) @binding(4) var t_bed_float: texture_2d<f32>;
@group(0) @binding(5) var t_bed_cloud: texture_2d<f32>;
@group(0) @binding(6) var s_bed_trilinear: sampler;
@group(0) @binding(7) var s_bed_linear: sampler;

fn shadow_at(gl_uv: vec2<f32>, lod: f32) -> f32 {
    let t = u_bed.shift_texel.zw * exp2(lod) * 0.7;
    return 0.25 * (
        textureSampleLevel(t_bed_shadow, s_bed_trilinear, fbo_uv(gl_uv + t), lod).r
        + textureSampleLevel(t_bed_shadow, s_bed_trilinear, fbo_uv(gl_uv - t), lod).r
        + textureSampleLevel(t_bed_shadow, s_bed_trilinear, fbo_uv(gl_uv + vec2<f32>(t.x, -t.y)), lod).r
        + textureSampleLevel(t_bed_shadow, s_bed_trilinear, fbo_uv(gl_uv + vec2<f32>(-t.x, t.y)), lod).r
    );
}

@fragment
fn fs_bed(in: QuadOut) -> @location(0) vec4<f32> {
    let b = bed_uv(in.gl_uv, u_bed.bed_u.xyz, u_bed.bed_v.xyz);
    let ddx_b = dpdx(b);
    let ddy_b = dpdy(b);
    let f_here = textureSampleGrad(t_bed_float, s_bed_trilinear, b, ddx_b, ddy_b).r;
    if (f_here >= 0.999) {
        // Dry banks are overwritten by pass 7A; keep cheap mip-5 color for shoreline bilinear edge safety.
        return vec4<f32>(textureSampleLevel(t_bed_img, s_bed_trilinear, b, 5.0).rgb * 0.82, 1.0);
    }
    var c = textureSampleGrad(t_bed_img, s_bed_trilinear, b, ddx_b, ddy_b).rgb;
    if (f_here > 0.001) {
        c = mix(c, textureSampleLevel(t_bed_img, s_bed_trilinear, b, 5.0).rgb * 0.82, f_here);
    }
    let sun = 1.0 - textureSampleLevel(t_bed_cloud, s_bed_linear, fbo_uv(in.gl_uv), 0.0).r;
    let sh = max(
        shadow_at(in.gl_uv, 0.3 + (1.0 - sun) * 1.7),
        textureSampleLevel(t_bed_float, s_bed_trilinear, b - u_bed.shift_texel.xy, 2.0 + (1.0 - sun)).g * 0.6
    ) * mix(0.42, 1.0, sun);
    c *= 1.0 - sh * u_bed.extra.x * vec3<f32>(1.0, 0.86, 0.72);
    if (u_bed.caustic_tint_k.w > 0.001) {
        let caust = textureSampleLevel(t_bed_caustic, s_bed_linear, fbo_uv(in.gl_uv), 0.0).r;
        c += caust * u_bed.caustic_tint_k.w * u_bed.caustic_tint_k.xyz * (1.0 - sh) * mix(0.06, 1.0, sun * sun);
    }
    return vec4<f32>(c, 1.0);
}

// ============================================================================
// Sprite / Fish / Plant / Shadow / Glow Pipeline
// ============================================================================
struct SpriteIn {
    @location(0) pos: vec2<f32>,
    @location(1) uv: vec2<f32>,
    @location(2) color: vec4<f32>,
    @location(3) fog: vec4<f32>,
    @location(4) light: vec4<f32>,
};

struct SpriteOut {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) color: vec4<f32>,
    @location(2) fog: vec4<f32>,
    @location(3) light: vec4<f32>,
    @location(4) screen: vec2<f32>,
    @location(5) plant_slope: vec2<f32>,
};

struct SpriteUniforms {
    view_mode: vec4<f32>,   // (view_x, view_y, mode, bias)
    light_k: vec4<f32>,     // (light.xyz, light_k)
    misc: vec4<f32>,        // (caustic_k, shadow_cloud, 0, 0)
    plant_look: vec4<f32>,  // (bright, sat, cloud_shade, wet_cover)
    plant_air: vec4<f32>,   // (sky_k, vignette, mist, flash)
    plant_tint: vec4<f32>,  // (tint.rgb, 0)
    plant_sky: vec4<f32>,   // (sky.rgb, 0)
    _pad: vec4<f32>,
};

@group(0) @binding(0) var<uniform> u_sprite: SpriteUniforms;
@group(0) @binding(1) var t_atlas: texture_2d<f32>;
@group(0) @binding(2) var t_sp_caustic: texture_2d<f32>;
@group(0) @binding(3) var t_sp_cloud: texture_2d<f32>;
@group(0) @binding(4) var t_sp_surface: texture_2d<f32>;
@group(0) @binding(5) var s_sp_trilinear: sampler;
@group(0) @binding(6) var s_sp_linear: sampler;

@vertex
fn vs_sprite(in: SpriteIn) -> SpriteOut {
    let view = u_sprite.view_mode.xy;
    var pos = in.pos;
    var plant_slope = vec2<f32>(0.0);
    if (in.light.w < 0.0) {
        let uv_top = vec2<f32>(pos.x / view.x, pos.y / view.y);
        plant_slope = (textureSampleLevel(t_sp_surface, s_sp_linear, uv_top, 0.0).rg - 0.5) * 4.0;
        let flex = select(pow(max(0.0, -in.light.y), 2.0), 1.0, in.light.w > -1.5);
        pos += vec2<f32>(plant_slope.x, -plant_slope.y) * in.light.z * 2.8 * flex;
    }
    var c = pos / view * 2.0 - 1.0;
    c.y = -c.y;
    var out: SpriteOut;
    out.clip_pos = vec4<f32>(c, 0.0, 1.0);
    out.screen = c * 0.5 + 0.5;
    out.uv = in.uv;
    out.color = in.color;
    out.fog = in.fog;
    out.light = in.light;
    out.plant_slope = plant_slope;
    return out;
}

@fragment
fn fs_sprite_shadow_r8(in: SpriteOut) -> @location(0) vec4<f32> {
    let t = textureSampleBias(t_atlas, s_sp_trilinear, in.uv, u_sprite.view_mode.w + in.fog.x);
    let a = t.a * in.color.a;
    let sun = 1.0 - textureSampleLevel(t_sp_cloud, s_sp_linear, fbo_uv(in.screen), 0.0).r;
    let sa = a * mix(1.0, 0.35 + 0.65 * sun, u_sprite.misc.y);
    return vec4<f32>(sa, 0.0, 0.0, sa);
}

@fragment
fn fs_sprite(in: SpriteOut) -> @location(0) vec4<f32> {
    let mode = i32(u_sprite.view_mode.z);
    let bias = u_sprite.view_mode.w + select(0.0, in.fog.x, mode == 1);
    let t = textureSampleBias(t_atlas, s_sp_trilinear, in.uv, bias);
    // Note: WGSL dpdy increases downward, opposite of WebGL dFdy (upward). Negate dpdy for exact parity!
    let across = vec2<f32>(dpdx(in.light.x), -dpdy(in.light.x));
    let a = t.a * in.color.a;
    let sun = 1.0 - textureSampleLevel(t_sp_cloud, s_sp_linear, fbo_uv(in.screen), 0.0).r;

    if (mode == 1) {
        return vec4<f32>(0.0, 0.0, 0.0, a * mix(1.0, 0.35 + 0.65 * sun, u_sprite.misc.y));
    }

    var rgb = t.rgb * in.color.rgb * in.color.a;

    if (mode == 3) {
        var c = rgb / max(a, 0.001);
        if (in.light.w > -1.5 && in.light.w < 0.0) {
            let n = normalize(vec3<f32>(in.light.xy * 0.18 - in.plant_slope * 0.32, 1.0));
            c *= 1.0 + dot(n.xy, normalize(u_sprite.light_k.xy)) * 0.38 * sun;
            let half_v = normalize(u_sprite.light_k.xyz + vec3<f32>(0.0, 0.0, 1.0));
            c += vec3<f32>(0.13, 0.17, 0.10) * pow(max(dot(n, half_v), 0.0), 18.0) * sun * u_sprite.light_k.w;
            c = mix(c, vec3<f32>(0.10, 0.26, 0.23), (1.0 - smoothstep(0.15, 0.8, t.a)) * 0.22);
        }
        let dim = (1.0 - sun) * u_sprite.plant_look.z;
        c *= (1.0 - dim * 0.78) * (1.0 - u_sprite.plant_look.w * 0.1);
        c = mix(c * vec3<f32>(1.025, 1.01, 0.98), c * vec3<f32>(0.95, 1.005, 1.055), min(1.0, dim * 0.55));
        c = mix(c, u_sprite.plant_sky.xyz, u_sprite.plant_air.x * 0.6);
        let lum = dot(c, vec3<f32>(0.299, 0.587, 0.114));
        c = mix(vec3<f32>(lum), c, u_sprite.plant_look.y) * u_sprite.plant_look.x * u_sprite.plant_tint.xyz;
        c = mix(c, u_sprite.plant_sky.xyz * u_sprite.plant_look.x, u_sprite.plant_air.z * 0.3);
        c += u_sprite.plant_air.w * (c * 1.3 + vec3<f32>(0.1, 0.12, 0.16));
        let v = in.screen - 0.5;
        c *= 1.0 - dot(v, v) * u_sprite.plant_air.y;
        return vec4<f32>(c * a, a);
    }

    if (in.light.y > 0.02) {
        let q = in.light.x / in.light.y;
        let lat = clamp(q, -0.999, 0.999);
        let body = 1.0 - smoothstep(0.96, 1.02, abs(q));
        let lk = u_sprite.light_k.w * mix(0.3, 1.0, sun);
        let n = vec3<f32>(normalize(across + vec2<f32>(1e-7)) * lat, sqrt(1.0 - lat * lat));
        let L = normalize(u_sprite.light_k.xyz);
        let half_v = normalize(L + vec3<f32>(0.0, 0.0, 1.0));
        let sp = pow(max(dot(n, half_v), 0.0), mix(20.0, 46.0, in.light.z)) * in.light.w * u_sprite.light_k.w * mix(0.12, 1.0, sun);
        let tint = mix(vec3<f32>(1.0, 0.97, 0.9), clamp(t.rgb / max(t.a, 0.01) * 1.3, vec3<f32>(0.0), vec3<f32>(1.4)), in.light.z * 0.7);
        rgb = mix(rgb, rgb * (1.0 + dot(n.xy, normalize(L.xy)) * 0.22 * lk) + tint * sp * a, body);
    }

    let caustic_k = u_sprite.misc.x;
    if (caustic_k > 0.0) {
        rgb += textureSampleLevel(t_sp_caustic, s_sp_linear, fbo_uv(in.screen), 0.0).r * caustic_k * a;
    }
    rgb = mix(rgb, in.fog.rgb * a, in.fog.a);
    if (mode == 2) {
        return vec4<f32>(rgb, 0.0);
    }
    return vec4<f32>(rgb, a);
}

// ============================================================================
// Pass 6: Water Surface (slopes, left inlet flow + wavelets, capillary sun glint)
// ============================================================================
struct SurfaceUniforms {
    bed_u: vec4<f32>,
    bed_v: vec4<f32>,
    view_sim: vec4<f32>, // (view_x, view_y, sim_texel_x, sim_texel_y)
    sun_time: vec4<f32>, // (sun.xyz, time)
    amps: vec4<f32>,     // (ripple, wave_amp, 0, 0)
};

@group(0) @binding(0) var<uniform> u_surf: SurfaceUniforms;
@group(0) @binding(1) var t_sf_height: texture_2d<f32>;
@group(0) @binding(2) var t_sf_waves: texture_2d<f32>;
@group(0) @binding(3) var t_sf_noise: texture_2d<f32>;
@group(0) @binding(4) var s_sf_clamp: sampler;
@group(0) @binding(5) var s_sf_repeat: sampler;

@fragment
fn fs_surface(in: QuadOut) -> @location(0) vec4<f32> {
    let view = u_surf.view_sim.xy;
    let st = u_surf.view_sim.zw * 1.5;
    let sun = u_surf.sun_time.xyz;
    let time = u_surf.sun_time.w;
    let ripple = u_surf.amps.x;
    let wave_amp = u_surf.amps.y;

    let uv = in.gl_uv;
    let px = uv * view;
    var g = vec2<f32>(0.0);
    if (ripple > 0.0) {
        let hL = textureSampleLevel(t_sf_height, s_sf_clamp, fbo_uv(uv - vec2<f32>(st.x, 0.0)), 0.0).r;
        let hR = textureSampleLevel(t_sf_height, s_sf_clamp, fbo_uv(uv + vec2<f32>(st.x, 0.0)), 0.0).r;
        let hD = textureSampleLevel(t_sf_height, s_sf_clamp, fbo_uv(uv - vec2<f32>(0.0, st.y)), 0.0).r;
        let hU = textureSampleLevel(t_sf_height, s_sf_clamp, fbo_uv(uv + vec2<f32>(0.0, st.y)), 0.0).r;
        g = vec2<f32>(hR - hL, hU - hD) * ripple;
    }

    let r1 = mat2x2<f32>(0.8, 0.6, -0.6, 0.8);
    let r2 = mat2x2<f32>(0.28, -0.96, 0.96, 0.28);
    let w1 = textureSampleLevel(t_sf_waves, s_sf_repeat, (r1 * px) / 560.0 + vec2<f32>(time * 0.010, time * 0.006), 0.0).rg * 2.0 - 1.0;
    let w2 = textureSampleLevel(t_sf_waves, s_sf_repeat, (r2 * px) / 330.0 + vec2<f32>(-time * 0.008, time * 0.011), 0.0).rg * 2.0 - 1.0;
    let w3 = textureSampleLevel(t_sf_waves, s_sf_repeat, px / 170.0 + vec2<f32>(time * 0.017, -time * 0.013), 0.0).rg * 2.0 - 1.0;
    g += (transpose(r1) * w1 * 0.55 + transpose(r2) * w2 * 0.4 + w3 * 0.22) * wave_amp;

    // Left inlet flow zone (only ~6% of screen -> early-out skips 5 fetches + 2 sin on 94% of pixels)
    let bed = bed_uv(uv, u_surf.bed_u.xyz, u_surf.bed_v.xyz);
    let flow_zone = (bed - vec2<f32>(0.079, 0.555)) / vec2<f32>(0.080, 0.170);
    if (dot(flow_zone, flow_zone) < 2.25) {
        let flow_r = length(flow_zone) + (textureSampleLevel(t_sf_noise, s_sf_repeat, bed * vec2<f32>(3.1, 2.7), 0.0).r - 0.5) * 0.12;
        let flow_fade_edge = flow_r + max(0.0, flow_zone.x) * 0.32;
        let left = 1.0 - smoothstep(0.45, 1.32, flow_fade_edge);
        if (left > 0.0001) {
            var flow_p = vec2<f32>(px.x / 420.0 - time * 0.07, px.y / 64.0 + sin(px.x / 240.0 + time * 0.18) * 0.08);
            let meander = textureSampleLevel(t_sf_noise, s_sf_repeat, vec2<f32>(px.x / 760.0, px.y / 520.0) + vec2<f32>(time * 0.004, 0.0), 0.0).rg - 0.5;
            flow_p += vec2<f32>(meander.x * 0.08, meander.y * 0.55);
            let flow = textureSampleLevel(t_sf_waves, s_sf_repeat, flow_p, 0.0).rg * 2.0 - 1.0;
            g += vec2<f32>(flow.x * 0.74, flow.y * 0.14) * left * wave_amp;

            let wave_p = vec2<f32>(px.x / 150.0 - time * 0.055, px.y / 48.0 + sin(px.x / 190.0 + time * 0.24) * 0.12);
            let wave_n = textureSampleLevel(t_sf_noise, s_sf_repeat, wave_p, 0.0).r;
            let wavelet = smoothstep(0.60, 0.78, wave_n) * (1.0 - smoothstep(0.82, 0.94, wave_n));
            let wn2 = textureSampleLevel(t_sf_noise, s_sf_repeat, wave_p + 0.37, 0.0).g;
            g += vec2<f32>(wavelet * 0.16, (wn2 - 0.5) * 0.10) * left * wave_amp;
        }
    }

    g /= 1.0 + length(g) * 0.8;

    let hf = textureSampleLevel(t_sf_waves, s_sf_repeat, px / 44.0 + vec2<f32>(time * 0.09, -time * 0.07), 0.0).rg * 2.0 - 1.0;
    let hf2 = textureSampleLevel(t_sf_waves, s_sf_repeat, (r2 * px) / 27.0 + vec2<f32>(-time * 0.12, time * 0.05), 0.0).rg * 2.0 - 1.0;
    let ng = normalize(vec3<f32>(-(g * 0.6 + (hf + transpose(r2) * hf2) * 0.2 * (0.4 + wave_amp)), 1.0));
    let patchy = smoothstep(0.3, 0.75, textureSampleLevel(t_sf_noise, s_sf_repeat, px / 480.0 + vec2<f32>(time * 0.012, time * 0.007), 0.0).b);
    let glint = pow(max(dot(ng, normalize(sun + vec3<f32>(0.0, 0.0, 1.0))), 0.0), 1100.0) * patchy;
    return vec4<f32>(g * 0.25 + 0.5, min(1.0, glint), 1.0);
}

// ============================================================================
// Shared Rain Mist Helper
// ============================================================================
fn mist_at(tex: texture_2d<f32>, samp: sampler, px: vec2<f32>, t: f32) -> f32 {
    let m = textureSampleLevel(tex, samp, px / 1100.0 + vec2<f32>(t * 0.011, t * 0.004), 0.0).r * 0.6
        + textureSampleLevel(tex, samp, px / 480.0 + vec2<f32>(-t * 0.017, t * 0.009), 0.0).a * 0.4;
    return smoothstep(0.36, 0.72, m);
}

fn star_hash(p: vec2<f32>) -> f32 {
    return fract(sin(dot(p, vec2<f32>(127.1, 311.7))) * 43758.5453);
}

// ============================================================================
// Pass 7A: Final Compositing (Refraction, Clouds, Sky, Moon/Stars, Dry Banks, Mist, Vignette)
// ============================================================================
struct FinalUniforms {
    bed_u: vec4<f32>,
    bed_v: vec4<f32>,
    moon_disc: vec4<f32>,
    view_time_refract: vec4<f32>, // (view_x, view_y, time, refract)
    p1: vec4<f32>,                // (glint, sky_k, vignette, moon)
    p2: vec4<f32>,                // (bright, sat, shade, cloud_shade)
    p3: vec4<f32>,                // (mist, flash, pond_bright, pond_sat)
    p4: vec4<f32>,                // (pond_deep, 0, 0, 0)
    glint_color: vec4<f32>,
    sky: vec4<f32>,
    tint: vec4<f32>,
    sun: vec4<f32>,
    pond_tint: vec4<f32>,
    deep: vec4<f32>,
};

@group(0) @binding(0) var<uniform> u_final: FinalUniforms;
@group(0) @binding(1) var t_fn_scene: texture_2d<f32>;
@group(0) @binding(2) var t_fn_surface: texture_2d<f32>;
@group(0) @binding(3) var t_fn_noise: texture_2d<f32>;
@group(0) @binding(4) var t_fn_float: texture_2d<f32>;
@group(0) @binding(5) var t_fn_cloud: texture_2d<f32>;
@group(0) @binding(6) var t_fn_bed: texture_2d<f32>;
@group(0) @binding(7) var s_fn_trilinear: sampler;
@group(0) @binding(8) var s_fn_linear: sampler;
@group(0) @binding(9) var s_fn_repeat: sampler;

@fragment
fn fs_final(in: QuadOut) -> @location(0) vec4<f32> {
    let uv = in.gl_uv;
    let view = u_final.view_time_refract.xy;
    let time = u_final.view_time_refract.z;
    let refract_px = u_final.view_time_refract.w;

    let glint_k = u_final.p1.x;
    let sky_k = u_final.p1.y;
    let vignette = u_final.p1.z;
    let moon_k = u_final.p1.w;

    let bright = u_final.p2.x;
    let sat = u_final.p2.y;
    let shade_k = u_final.p2.z;
    let cloud_shade = u_final.p2.w;

    let mist_k = u_final.p3.x;
    let flash_k = u_final.p3.y;
    let pond_bright = u_final.p3.z;
    let pond_sat = u_final.p3.w;
    let pond_deep = u_final.p4.x;

    let bed = bed_uv(uv, u_final.bed_u.xyz, u_final.bed_v.xyz);
    let ddx_b = dpdx(bed);
    let ddy_b = dpdy(bed);
    let fm = textureSampleGrad(t_fn_float, s_fn_trilinear, bed, ddx_b, ddy_b).rgb;
    let cloud = textureSampleLevel(t_fn_cloud, s_fn_linear, fbo_uv(uv), 0.0).r;
    let dim = cloud * cloud_shade;
    var col = vec3<f32>(0.0);

    // Water refraction, sky reflection, glint, moon/stars, inlet flow (skipped on 100% dry banks)
    if (fm.r < 0.999) {
        let sf = textureSampleLevel(t_fn_surface, s_fn_linear, fbo_uv(uv), 0.0);
        let g = (sf.rg - 0.5) * 4.0;
        let N = normalize(vec3<f32>(-g, 1.0));
        var offset = N.xy * refract_px / view;

        let uv_end = clamp(uv + offset, vec2<f32>(0.001), vec2<f32>(0.999));
        let uv_mid = clamp(uv + offset * 0.5, vec2<f32>(0.001), vec2<f32>(0.999));
        let crossed = max(
            textureSampleLevel(t_fn_float, s_fn_trilinear, bed_uv(uv_end, u_final.bed_u.xyz, u_final.bed_v.xyz), 0.0).r,
            textureSampleLevel(t_fn_float, s_fn_trilinear, bed_uv(uv_mid, u_final.bed_u.xyz, u_final.bed_v.xyz), 0.0).r
        );
        offset *= 1.0 - smoothstep(0.02, 0.35, crossed);

        let refr_uv = clamp(uv + offset, vec2<f32>(0.001), vec2<f32>(0.999));
        col = textureSampleLevel(t_fn_scene, s_fn_linear, fbo_uv(refr_uv), 0.0).rgb;

        col *= (1.0 - dim * 0.78) * (1.0 + dot(-g, normalize(u_final.sun.xy)) * shade_k * (1.0 - cloud * 0.6));
        col = mix(col * vec3<f32>(1.025, 1.01, 0.98), col * vec3<f32>(0.95, 1.005, 1.055), min(1.0, dim * 0.55));
        col = mix(col, u_final.sky.xyz, clamp(sky_k * (1.0 + length(g) * 5.0) + dim * 0.08, 0.0, 0.6));
        col += vec3<f32>(0.006, 0.012, 0.016) * dim;
        col = mix(col, u_final.deep.xyz, pond_deep);

        var glint = u_final.glint_color.xyz * sf.b * 2.4 * glint_k * (1.0 - cloud * 0.92);
        var night = vec3<f32>(0.0);

        if (moon_k > 0.0) {
            let px = uv * view;
            let rp = px + g * 22.0;
            let d = (rp - u_final.moon_disc.xy) / u_final.moon_disc.z;
            let r = length(d);
            let s = sqrt(max(0.0, 1.0 - d.y * d.y));
            let k = cos(u_final.moon_disc.w);
            let illum = 0.5 - 0.5 * k;
            let lit = select(
                smoothstep(-k * s + 0.07, -k * s - 0.07, d.x),
                smoothstep(k * s - 0.07, k * s + 0.07, d.x),
                u_final.moon_disc.w < 3.14159
            );
            var maria = 0.0;
            maria += 1.0 - smoothstep(0.16, 0.30, length(d - vec2<f32>(-0.32, 0.30)));
            maria += 1.0 - smoothstep(0.12, 0.24, length(d - vec2<f32>(0.18, 0.36)));
            maria += 1.0 - smoothstep(0.12, 0.26, length(d - vec2<f32>(0.36, 0.06)));
            maria += 1.0 - smoothstep(0.18, 0.34, length(d - vec2<f32>(-0.52, -0.06)));
            maria += 1.0 - smoothstep(0.08, 0.20, length(d - vec2<f32>(-0.08, -0.40)));
            let face = (1.0 - 0.24 * min(maria, 1.0)) * (0.9 + 0.16 * textureSampleLevel(t_fn_noise, s_fn_repeat, d * 0.5 + 0.37, 0.0).r);
            let disc = (1.0 - smoothstep(0.93, 1.03, r)) * mix(0.05, 1.0, lit) * face * (1.0 - 0.18 * r * r) * clamp(1.0 + dot(-g, vec2<f32>(-0.6, 0.6)) * 1.4, 0.35, 1.6);
            night += vec3<f32>(0.93, 0.92, 0.86) * disc * 0.78
                + vec3<f32>(0.6, 0.72, 1.0) * (exp(-r * r / 6.0) * 0.2 + exp(-r / 3.5) * 0.08) * (0.3 + 0.7 * illum);

            glint *= (0.3 + exp(-length((px - u_final.moon_disc.xy) / u_final.moon_disc.z) / 5.0) * 1.3) * (0.3 + 0.7 * illum);
            let cell = floor(rp / 38.0);
            let f = fract(rp / 38.0) - 0.5;
            let sp = vec2<f32>(star_hash(cell + 3.1), star_hash(cell + 7.7)) - 0.5;
            let h = star_hash(cell);
            let q = dot(f - sp * 0.7, f - sp * 0.7);
            if (h > 0.965) {
                night += vec3<f32>(0.8, 0.86, 1.0) * exp(-q * 420.0) * (0.55 + 0.45 * sin(time * (1.0 + h * 3.0) + h * 40.0)) * (0.6 + 3.0 * (h - 0.965));
            }
            let to_moon = normalize(u_final.moon_disc.xy - px + vec2<f32>(1e-4));
            let reach = exp(-length(px - u_final.moon_disc.xy) / (u_final.moon_disc.z * 16.0));
            night += vec3<f32>(0.55, 0.66, 0.9) * (max(0.0, dot(-g, to_moon)) * 0.6 + length(g) * 0.14) * (0.35 + 0.65 * reach) * (0.4 + 0.6 * illum);
            night = (night + glint) * moon_k * (1.0 - cloud * 0.9);
            glint = vec3<f32>(0.0);
        }

        col += glint;
        col *= 1.0 - fm.b * (1.0 - fm.r) * 0.22;

        // Left inlet flow streaks & wavelets (only ~6% of screen -> skip 6 fetches + 2 sin on 94% of pixels)
        let flow_zone = (bed - vec2<f32>(0.079, 0.555)) / vec2<f32>(0.080, 0.170);
        if (dot(flow_zone, flow_zone) < 2.25) {
            let flow_r = length(flow_zone) + (textureSampleLevel(t_fn_noise, s_fn_repeat, bed * vec2<f32>(3.1, 2.7), 0.0).r - 0.5) * 0.12;
            let flow_fade_edge = flow_r + max(0.0, flow_zone.x) * 0.32;
            let left_flow = (1.0 - smoothstep(0.45, 1.32, flow_fade_edge)) * (1.0 - fm.r);
            if (left_flow > 0.0001) {
                let fpx = uv * view;
                var fp = vec2<f32>(fpx.x / 420.0 - time * 0.07, fpx.y / 64.0 + sin(fpx.x / 240.0 + time * 0.18) * 0.08);
                let meander = textureSampleLevel(t_fn_noise, s_fn_repeat, vec2<f32>(fpx.x / 760.0, fpx.y / 520.0) + vec2<f32>(time * 0.004, 0.0), 0.0).rg - 0.5;
                fp += vec2<f32>(meander.x * 0.08, meander.y * 0.55);
                let band = textureSampleLevel(t_fn_noise, s_fn_repeat, fp, 0.0).r;
                let detail = textureSampleLevel(t_fn_noise, s_fn_repeat, fp * vec2<f32>(1.9, 1.5) + 0.31, 0.0).b;
                let gaps = smoothstep(0.42, 0.68, textureSampleLevel(t_fn_noise, s_fn_repeat, fp * vec2<f32>(0.7, 2.2) + 0.47, 0.0).g);
                let streak = smoothstep(0.53, 0.70, band) * mix(0.30, 1.0, gaps) * (0.35 + 0.65 * detail);
                let edge = smoothstep(0.45, 0.52, band) - smoothstep(0.56, 0.65, band);
                col += vec3<f32>(0.42, 0.62, 0.56) * streak * left_flow * 0.26 * (1.0 - cloud * 0.7);
                col *= 1.0 - edge * left_flow * 0.09 * (1.0 - cloud * 0.7);

                let wave_p = vec2<f32>(fpx.x / 150.0 - time * 0.055, fpx.y / 48.0 + sin(fpx.x / 190.0 + time * 0.24) * 0.12);
                let wave_n = textureSampleLevel(t_fn_noise, s_fn_repeat, wave_p, 0.0).r;
                let wavelet = smoothstep(0.60, 0.78, wave_n) * (1.0 - smoothstep(0.82, 0.94, wave_n));
                col += vec3<f32>(0.36, 0.55, 0.52) * wavelet * left_flow * 0.12 * (1.0 - cloud * 0.7);
            }
        }

        let l = dot(col, vec3<f32>(0.299, 0.587, 0.114));
        col = mix(vec3<f32>(l), col, pond_sat) * pond_bright * u_final.pond_tint.xyz + night;
    }

    // Dry banks and emergent rocks (skipped on 100% open water -> saves 4K trilinear bed tap on ~65% of screen!)
    if (fm.r > 0.001) {
        var dry = textureSampleGrad(t_fn_bed, s_fn_trilinear, bed, ddx_b, ddy_b).rgb;
        dry *= 1.0 - dim * 0.78;
        dry = mix(dry * vec3<f32>(1.025, 1.01, 0.98), dry * vec3<f32>(0.96, 1.005, 1.04), min(1.0, dim * 0.55));
        dry = mix(dry, u_final.sky.xyz, clamp(sky_k * 0.5 + dim * 0.07, 0.0, 0.6));
        let dl = dot(dry, vec3<f32>(0.299, 0.587, 0.114));
        dry = mix(vec3<f32>(dl), dry, sat) * bright * u_final.tint.xyz;
        col = mix(col, dry, fm.r);
    }

    if (mist_k > 0.0) {
        col = mix(col, u_final.sky.xyz * bright * 1.08, mist_at(t_fn_noise, s_fn_repeat, uv * view, time) * mist_k);
    }
    col += flash_k * (col * 1.3 + vec3<f32>(0.1, 0.12, 0.16));
    let v = uv - 0.5;
    col *= 1.0 - dot(v, v) * vignette;
    return vec4<f32>(col, 1.0);
}

// ============================================================================
// Pass 7B: Floating Leaves, Flowers & Emergent Rocks (Rain Beads, Lotus Pool, Wet Streaks, Snow)
// ============================================================================
struct FloaterUniforms {
    view_time_snow: vec4<f32>, // (view_x, view_y, time, snow)
    p1: vec4<f32>,             // (bright, sat, vignette, shade)
    p2: vec4<f32>,             // (sky_k, wet, rain, cloud_shade)
    p3: vec4<f32>,             // (mist, flash, 0, 0)
    tint: vec4<f32>,
    sky: vec4<f32>,
};

struct FloaterOut {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) local: vec2<f32>,
    @location(2) screen: vec2<f32>,
    @location(3) tilt: vec2<f32>,
    @location(4) params: vec4<f32>, // (snow_k, wet_kind, pool, seed)
};

@group(0) @binding(0) var<uniform> u_fl: FloaterUniforms;
@group(0) @binding(1) var t_fl_bed: texture_2d<f32>;
@group(0) @binding(2) var t_fl_surface: texture_2d<f32>;
@group(0) @binding(3) var t_fl_noise: texture_2d<f32>;
@group(0) @binding(4) var t_fl_cloud: texture_2d<f32>;
@group(0) @binding(5) var t_fl_float: texture_2d<f32>;
@group(0) @binding(6) var s_fl_trilinear: sampler;
@group(0) @binding(7) var s_fl_linear: sampler;
@group(0) @binding(8) var s_fl_repeat: sampler;

@vertex
fn vs_float(in: SpriteIn) -> FloaterOut {
    let view = u_fl.view_time_snow.xy;
    let c = in.fog.xy;
    let r = in.fog.zw;
    var g = textureSampleLevel(t_fl_surface, s_fl_linear, fbo_uv(c + vec2<f32>(r.x, 0.0)), 0.0).rg
        + textureSampleLevel(t_fl_surface, s_fl_linear, fbo_uv(c - vec2<f32>(r.x, 0.0)), 0.0).rg
        + textureSampleLevel(t_fl_surface, s_fl_linear, fbo_uv(c + vec2<f32>(0.0, r.y)), 0.0).rg
        + textureSampleLevel(t_fl_surface, s_fl_linear, fbo_uv(c - vec2<f32>(0.0, r.y)), 0.0).rg;
    g = (g * 0.25 - 0.5) * 4.0;
    let tilt = vec2<f32>(-g.x, g.y);
    var q = (in.pos + tilt * in.color.z) / view * 2.0 - 1.0;
    q.y = -q.y;

    var out: FloaterOut;
    out.clip_pos = vec4<f32>(q, 0.0, 1.0);
    out.uv = in.uv;
    out.local = in.color.xy;
    out.screen = q * 0.5 + 0.5;
    out.tilt = tilt;
    out.params = vec4<f32>(in.color.w, in.light.x, in.light.y, in.light.z);
    return out;
}

@fragment
fn fs_float(in: FloaterOut) -> @location(0) vec4<f32> {
    let view = u_fl.view_time_snow.xy;
    let time = u_fl.view_time_snow.z;
    let u_snow = u_fl.view_time_snow.w;

    let bright = u_fl.p1.x;
    let sat = u_fl.p1.y;
    let vignette = u_fl.p1.z;
    let shade = u_fl.p1.w;

    let sky_k = u_fl.p2.x;
    let u_wet = u_fl.p2.y;
    let u_rain = u_fl.p2.z;
    let cloud_shade = u_fl.p2.w;

    let mist_k = u_fl.p3.x;
    let flash_k = u_fl.p3.y;

    let v_snow_k = in.params.x;
    let v_wet = in.params.y;
    let v_pool = in.params.z;
    let v_seed = in.params.w;

    // Sample mipmapped textures unconditionally before branches
    let float_r = textureSample(t_fl_float, s_fl_trilinear, in.uv).r;
    var c = textureSample(t_fl_bed, s_fl_trilinear, in.uv).rgb * (1.0 + shade * 0.15);

    let e = length(in.local);
    var a = 1.0 - smoothstep(1.0 - fwidth(e) * 1.6, 1.0, e);
    let snow = u_snow * v_snow_k;
    if (v_wet < 0.05) {
        a *= float_r;
    }

    if (u_wet > 0.0) {
        let lum = dot(c, vec3<f32>(0.299, 0.587, 0.114));
        if (v_wet > 0.05) {
            c = mix(vec3<f32>(lum), c, 1.0 + 0.45 * u_wet * v_wet) * (1.0 - 0.1 * u_wet * v_wet);
            let bq = mat2x2<f32>(0.8, -0.6, 0.6, 0.8) * in.uv * 62.0 + 0.37;
            let wet_patch = smoothstep(0.3, 0.62, textureSampleLevel(t_fl_noise, s_fl_repeat, in.uv * 9.0 + 0.63, 0.0).b + (0.55 - e) * 0.45);
            let n1 = textureSampleLevel(t_fl_noise, s_fl_repeat, bq, 0.0).r;
            let n2 = textureSampleLevel(t_fl_noise, s_fl_repeat, mat2x2<f32>(0.6, 0.8, -0.8, 0.6) * in.uv * 118.0 + 0.71, 0.0).g;
            let bead = smoothstep(0.6, 0.74, n1) * (0.6 + 0.4 * smoothstep(0.42, 0.68, n2)) * u_wet * wet_patch * v_wet * clamp(mix(1.4, 0.3, e), 0.0, 1.0);
            let to_light = n1 - textureSampleLevel(t_fl_noise, s_fl_repeat, bq - 0.006, 0.0).r;
            let core = smoothstep(0.7, 0.84, n1);
            let glint = smoothstep(0.012, 0.045, to_light);
            let focus = smoothstep(0.012, 0.05, -to_light) * core;
            c *= 1.0 - bead * (0.42 - core * 0.18);
            c += vec3<f32>(1.0, 1.0, 0.97) * bead * (glint * 0.9 + focus * 0.3) * (0.85 + 0.15 * sin(time * 0.6 + n1 * 40.0 + n2 * 25.0));

            if (v_pool > 0.0) {
                let pc = in.local - vec2<f32>(0.04, 0.06) - in.tilt * 0.12;
                let pr = (0.1 + 0.17 * smoothstep(0.1, 1.0, u_wet)) * v_pool;
                let ang = atan2(pc.y, pc.x);
                let pe = length(pc) / (1.0 + 0.16 * sin(ang * 3.0 + v_seed * 20.0) + 0.08 * sin(ang * 5.0 - v_seed * 11.0))
                    + (textureSampleLevel(t_fl_noise, s_fl_repeat, in.uv * 13.0 + v_seed, 0.0).r - 0.5) * 0.05;
                let pool = (1.0 - smoothstep(pr - 0.025, pr + 0.003, pe)) * smoothstep(0.05, 0.35, u_wet);
                let beat = time * (0.45 + 0.9 * u_rain) + v_seed * 7.0;
                let age = fract(beat);
                let fired = step(0.35, fract(sin(floor(beat) * 12.9898 + v_seed * 78.2) * 43758.5));
                let ring = exp(-pow((pe - age * pr * 1.05) / (pr * 0.07 + 0.004), 2.0)) * (1.0 - age) * fired;
                let q = pe / max(pr, 1e-4);
                let toward = dot(normalize(pc + vec2<f32>(1e-4)), vec2<f32>(-0.7071, -0.7071));
                let band = smoothstep(0.62, 0.95, q);
                let p_glint = smoothstep(0.55, 0.85, q) * (1.0 - smoothstep(0.85, 0.98, q)) * smoothstep(0.55, 0.95, toward);
                let crescent = smoothstep(0.7, 0.92, q) * (1.0 - smoothstep(0.92, 1.0, q)) * smoothstep(0.3, 0.9, -toward);
                let water = c * mix(0.86, 0.5, band) + u_fl.sky.xyz * 0.1 + vec3<f32>(1.0) * (p_glint * 0.55 + crescent * 0.28 + ring * 0.22);
                c = mix(c, water, pool);
            }
        } else {
            c = mix(vec3<f32>(lum), c, 1.0 + 0.3 * u_wet) * (1.0 - 0.12 * u_wet);
            let band_id = floor(in.uv.x * 140.0);
            let strength = fract(sin(band_id * 12.9898) * 43758.5453);
            let run = textureSampleLevel(t_fl_noise, s_fl_repeat, vec2<f32>(band_id / 91.0 + 0.5, in.uv.y * 2.2), 0.0).r;
            let fx = fract(in.uv.x * 140.0);
            let streak = smoothstep(0.35, 0.7, strength * 0.85 + run * 0.3 - 0.05) * smoothstep(0.0, 0.35, fx) * smoothstep(1.0, 0.65, fx);
            let base = 0.6 + 0.4 * in.local.y;
            let drop_v = smoothstep(0.82, 0.93, textureSampleLevel(t_fl_noise, s_fl_repeat, in.uv * 96.0, 0.0).g) * (0.75 + 0.25 * sin(time * 0.8 + strength * 40.0));
            let w = u_wet * mix(0.35, 1.0, streak) * base;
            c *= 1.0 - w * 0.26;
            c += (u_fl.sky.xyz * 0.9 + 0.1) * w * (streak * 0.18 + drop_v * 0.55);
            let top = smoothstep(0.35, -0.75, in.local.y) * (1.0 - smoothstep(0.55, 1.0, e));
            c += (u_fl.sky.xyz * 0.9 + 0.1) * u_wet * top * smoothstep(0.5, 0.78, textureSampleLevel(t_fl_noise, s_fl_repeat, in.uv * 40.0, 0.0).g) * 0.22;
        }
    }

    let n = textureSampleLevel(t_fl_noise, s_fl_repeat, in.uv * 7.0, 0.0).r * 0.7
        + textureSampleLevel(t_fl_noise, s_fl_repeat, in.uv * 23.0, 0.0).g * 0.3
        - e * 0.25;
    c = mix(c, vec3<f32>(0.93, 0.95, 0.98), smoothstep(0.72 - 0.55 * snow, 0.82 - 0.5 * snow, n) * min(1.0, snow * 2.0) * 0.9);

    let dim = textureSampleLevel(t_fl_cloud, s_fl_linear, fbo_uv(in.screen), 0.0).r * cloud_shade;
    c *= 1.0 - dim * 0.78;
    c = mix(c * vec3<f32>(1.025, 1.01, 0.98), c * vec3<f32>(0.95, 1.005, 1.055), min(1.0, dim * 0.55));
    c = mix(c, u_fl.sky.xyz, sky_k * 0.8 + dim * 0.02);
    let l = dot(c, vec3<f32>(0.299, 0.587, 0.114));
    c = mix(vec3<f32>(l), c, sat) * bright * u_fl.tint.xyz;
    if (mist_k > 0.0) {
        c = mix(c, u_fl.sky.xyz * bright * 1.08, mist_at(t_fl_noise, s_fl_repeat, in.screen * view, time) * mist_k);
    }
    c += flash_k * (c * 1.3 + vec3<f32>(0.1, 0.12, 0.16));
    let v = in.screen - 0.5;
    c *= 1.0 - dot(v, v) * vignette;
    return vec4<f32>(c * a, a);
}
