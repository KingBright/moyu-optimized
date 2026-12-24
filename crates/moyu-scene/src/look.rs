use moyu_core::{Season, Weather, clamp};
use std::f64::consts::TAU;

pub const POND_DEEP: f32 = 0.2;

#[derive(Debug, Clone, Copy)]
pub struct PondTone {
    pub bright: f32,
    pub sat: f32,
    pub tint: [f32; 3],
}

#[derive(Debug, Clone, Copy)]
pub struct LookEnv {
    pub sun: [f32; 3],
    pub sun_k: f32,
    pub bright: f32,
    pub sat: f32,
    pub tint: [f32; 3],
    pub caustic: f32,
    pub caustic_tint: [f32; 3],
    pub caustic_cell: f32,
    pub glint: f32,
    pub glint_color: [f32; 3],
    pub sky: [f32; 3],
    pub sky_k: f32,
    pub cloud_cover: f32,
    pub cloud_shade: f32,
    pub cloud_wind: [f32; 2],
    pub wave: f32,
    pub refract: f32,
    pub ripple: f32,
    pub shade: f32,
    pub shadow: f32,
    pub shadow_dir: [f32; 2],
    pub vignette: f32,
    pub water: [f32; 3],
    pub moon: f32,
    pub moon_disc: [f32; 4],
    pub mist: f32,
    pub snow_cover: f32,
    pub wet_cover: f32,
    pub rain_k: f32,
    pub flash: f32,
    pub pond: PondTone,
    pub pond_deep: f32,
}

fn base_look(weather: Weather) -> LookEnv {
    let mut env = match weather {
        Weather::Sunny => LookEnv {
            sun: [-0.45, 0.45, 0.77],
            sun_k: 1.0,
            bright: 1.02,
            sat: 0.85,
            tint: [1.02, 1.0, 0.96],
            caustic: 0.18,
            caustic_tint: [1.0, 0.97, 0.84],
            caustic_cell: 80.0,
            glint: 0.70,
            glint_color: [1.0, 0.96, 0.84],
            sky: [0.86, 0.93, 0.94],
            sky_k: 0.025,
            cloud_cover: 0.0,
            cloud_shade: 0.0,
            cloud_wind: [20.0, -7.0],
            wave: 0.6,
            refract: 14.0,
            ripple: 9.0,
            shade: 0.085,
            shadow: 0.8,
            shadow_dir: [0.7, 0.72],
            vignette: 0.26,
            water: [0.34, 0.47, 0.4],
            moon: 0.0,
            moon_disc: [0.0, 0.0, 1.0, 0.0],
            mist: 0.0,
            snow_cover: 0.0,
            wet_cover: 0.0,
            rain_k: 0.0,
            flash: 0.0,
            pond: PondTone {
                bright: 1.02,
                sat: 0.85,
                tint: [1.02, 1.0, 0.96],
            },
            pond_deep: POND_DEEP,
        },
        Weather::Cloudy => LookEnv {
            sun_k: 0.95,
            bright: 0.98,
            sat: 0.84,
            tint: [1.0, 1.0, 1.01],
            caustic: 0.16,
            caustic_tint: [1.0, 0.97, 0.88],
            glint: 0.60,
            glint_color: [1.0, 0.96, 0.86],
            sky: [0.82, 0.87, 0.88],
            sky_k: 0.065,
            cloud_cover: 0.56,
            cloud_shade: 0.30,
            wave: 0.7,
            refract: 14.0,
            ripple: 9.0,
            shade: 0.26,
            shadow: 0.78,
            vignette: 0.40,
            water: [0.35, 0.46, 0.42],
            ..base_look(Weather::Sunny)
        },
        Weather::Rain => LookEnv {
            sun_k: 0.4,
            bright: 0.76,
            sat: 0.56,
            tint: [0.93, 0.98, 1.04],
            caustic: 0.035,
            caustic_tint: [0.9, 0.95, 1.0],
            glint: 0.12,
            glint_color: [0.9, 0.95, 1.0],
            sky: [0.68, 0.74, 0.78],
            sky_k: 0.13,
            cloud_cover: 1.0,
            cloud_shade: 0.08,
            wave: 1.0,
            refract: 15.0,
            ripple: 10.0,
            shade: 0.3,
            shadow: 0.5,
            vignette: 0.65,
            water: [0.3, 0.39, 0.38],
            mist: 0.1,
            ..base_look(Weather::Sunny)
        },
        Weather::Snow => LookEnv {
            sun_k: 0.55,
            bright: 0.94,
            sat: 0.56,
            tint: [0.99, 1.02, 1.07],
            caustic: 0.06,
            caustic_tint: [0.95, 0.98, 1.0],
            glint: 0.28,
            glint_color: [0.95, 0.98, 1.0],
            sky: [0.9, 0.93, 0.96],
            sky_k: 0.11,
            cloud_cover: 0.75,
            cloud_shade: 0.2,
            wave: 0.42,
            refract: 13.0,
            ripple: 8.0,
            shade: 0.22,
            shadow: 0.5,
            vignette: 0.5,
            water: [0.4, 0.48, 0.48],
            mist: 0.04,
            ..base_look(Weather::Sunny)
        },
    };
    env.pond = PondTone {
        bright: env.bright,
        sat: env.sat,
        tint: env.tint,
    };
    env
}

pub fn look_for(weather: Weather, night: bool, rain: f32, snow: f32) -> LookEnv {
    let mut l = base_look(weather);
    if weather == Weather::Rain {
        l.bright = 0.86 - 0.16 * rain;
        l.sat = 0.64 - 0.1 * rain;
        l.wave = 0.72 + 0.55 * rain;
        l.sky_k = 0.09 + 0.07 * rain;
        l.mist = 0.04 + 0.12 * rain;
    } else if weather == Weather::Snow {
        l.bright = 0.9 + 0.08 * snow;
        l.sat = 0.62 - 0.15 * snow;
        l.cloud_cover = 0.6 + 0.4 * snow;
        l.sky_k = 0.08 + 0.09 * snow;
        l.caustic = 0.07 * (1.0 - snow * 0.6);
        l.wave = 0.5 - 0.12 * snow;
        l.mist = 0.02 + 0.06 * snow;
    }
    if night {
        l.sun_k *= 0.45;
        l.bright *= 0.46;
        l.sat *= 0.72;
        l.tint = [0.64, 0.8, 1.14];
        l.caustic *= 0.25;
        l.glint = 0.55;
        l.glint_color = [0.7, 0.82, 1.0];
        l.sky = [0.22, 0.3, 0.44];
        l.sky_k = l.sky_k * 1.3 + 0.04;
        l.wave *= 1.1;
        l.shadow *= 0.35;
        l.cloud_shade *= 0.5;
        l.moon = if matches!(weather, Weather::Sunny | Weather::Snow) {
            1.0
        } else {
            0.35
        };
        l.water = [0.2, 0.3, 0.36];
        l.mist *= 0.6;
    }
    l
}

pub fn pond_tone_for(look: &LookEnv, season: Season) -> PondTone {
    if season == Season::Winter {
        return PondTone {
            bright: look.bright,
            sat: look.sat,
            tint: look.tint,
        };
    }
    let winter = look_for(Weather::Snow, false, 0.5, 0.5);
    let base = base_look(Weather::Sunny);
    PondTone {
        bright: look.bright * winter.bright / base.bright,
        sat: look.sat * winter.sat / base.sat,
        tint: [
            look.tint[0] * winter.tint[0] / base.tint[0],
            look.tint[1] * winter.tint[1] / base.tint[1],
            look.tint[2] * winter.tint[2] / base.tint[2],
        ],
    }
}

#[inline]
fn lerp_f32(a: &mut f32, b: f32, t: f32) {
    *a += (b - *a) * t;
}

#[inline]
fn lerp_arr3(a: &mut [f32; 3], b: [f32; 3], t: f32) {
    for i in 0..3 {
        a[i] += (b[i] - a[i]) * t;
    }
}

pub fn lerp_look(a: &mut LookEnv, b: &LookEnv, t: f32) {
    lerp_f32(&mut a.sun_k, b.sun_k, t);
    lerp_f32(&mut a.bright, b.bright, t);
    lerp_f32(&mut a.sat, b.sat, t);
    lerp_arr3(&mut a.tint, b.tint, t);
    lerp_f32(&mut a.caustic, b.caustic, t);
    lerp_arr3(&mut a.caustic_tint, b.caustic_tint, t);
    lerp_f32(&mut a.glint, b.glint, t);
    lerp_arr3(&mut a.glint_color, b.glint_color, t);
    lerp_arr3(&mut a.sky, b.sky, t);
    lerp_f32(&mut a.sky_k, b.sky_k, t);
    lerp_f32(&mut a.cloud_cover, b.cloud_cover, t);
    lerp_f32(&mut a.cloud_shade, b.cloud_shade, t);
    lerp_f32(&mut a.wave, b.wave, t);
    lerp_f32(&mut a.refract, b.refract, t);
    lerp_f32(&mut a.ripple, b.ripple, t);
    lerp_f32(&mut a.shade, b.shade, t);
    lerp_f32(&mut a.shadow, b.shadow, t);
    lerp_f32(&mut a.vignette, b.vignette, t);
    lerp_arr3(&mut a.water, b.water, t);
    lerp_f32(&mut a.moon, b.moon, t);
    lerp_f32(&mut a.mist, b.mist, t);
}

#[derive(Debug, Clone, Copy)]
pub struct MoonPhaseInfo {
    pub age: f64,
    pub angle: f64,
    pub illum: f64,
    pub name: &'static str,
}

const MOON_NAMES: [&str; 8] = ["新月", "蛾眉月", "上弦月", "盈凸月", "满月", "亏凸月", "下弦月", "残月"];

/// Real lunar phase from known new moon (2000-01-06 18:14 UTC), matching `scene.js::moonPhase`.
pub fn moon_phase(unix_ms: i64) -> MoonPhaseInfo {
    const NEW_MOON_MS: f64 = 947_182_440_000.0;
    const MONTH: f64 = 29.530588853;
    let days = (unix_ms as f64 - NEW_MOON_MS) / 86_400_000.0;
    let age = ((days % MONTH) + MONTH) % MONTH;
    let angle = age / MONTH * TAU;
    let idx = ((age / MONTH * 8.0).round() as usize) % 8;
    MoonPhaseInfo {
        age,
        angle,
        illum: (1.0 - angle.cos()) * 0.5,
        name: MOON_NAMES[idx],
    }
}

pub fn smoothstep(a: f64, b: f64, v: f64) -> f64 {
    let t = clamp((v - a) / (b - a), 0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}
