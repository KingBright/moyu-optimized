use crate::wav::StereoBuffer;
use moyu_core::LcgRng;
use std::f32::consts::{FRAC_PI_4, PI, TAU};

fn white_noise(n: usize, rng: &mut LcgRng) -> Vec<f32> {
    (0..n).map(|_| (rng.next_f64() * 2.0 - 1.0) as f32).collect()
}

/// Two-pass one-pole filter so loop seam has zero discontinuity (exact port of `audio.js::onePole`).
fn one_pole(data: &mut [f32], cutoff: f32, sr: u32, high: bool) {
    let a = (-TAU * cutoff / sr as f32).exp();
    let mut y = 0.0f32;
    for pass in 0..2 {
        for s in data.iter_mut() {
            let x = *s;
            y = (1.0 - a) * x + a * y;
            if pass == 1 {
                *s = if high { x - y } else { y };
            }
        }
    }
}

fn band(mut data: Vec<f32>, lo: f32, hi: f32, sr: u32) -> Vec<f32> {
    one_pole(&mut data, hi, sr, false);
    one_pole(&mut data, lo, sr, true);
    data
}

fn mix_into<F: Fn(usize) -> f32>(l: &mut [f32], r: &mut [f32], src: &[f32], gain: f32, pan: f32, lfo: F) {
    let ang = (pan + 1.0) * FRAC_PI_4;
    let gl = ang.cos() * gain;
    let gr = ang.sin() * gain;
    for i in 0..src.len() {
        let k = lfo(i);
        l[i] += src[i] * gl * k;
        r[i] += src[i] * gr * k;
    }
}

fn bubble(
    l: &mut [f32],
    r: &mut [f32],
    sr: u32,
    t0: f32,
    f0: f32,
    dur: f32,
    amp: f32,
    pan: f32,
    rise: f32,
) {
    let n = (dur * sr as f32 * 3.0) as usize;
    let start = (t0 * sr as f32) as usize;
    let len = l.len();
    let ang = (pan + 1.0) * FRAC_PI_4;
    let gl = ang.cos() * amp;
    let gr = ang.sin() * amp;
    let mut ph = 0.0f32;
    for i in 0..n {
        let t = i as f32 / sr as f32;
        let f = f0 * (1.0 + rise * (t / dur).min(1.0));
        ph += TAU * f / sr as f32;
        let v = ph.sin() * (t / 0.0012).min(1.0) * (-t / (dur * 0.35)).exp();
        let k = (start + i) % len;
        l[k] += v * gl;
        r[k] += v * gr;
    }
}

fn normalize(l: &mut [f32], r: &mut [f32], peak: f32) {
    let mut m = 1e-6f32;
    for i in 0..l.len() {
        m = m.max(l[i].abs()).max(r[i].abs());
    }
    let k = peak / m;
    for i in 0..l.len() {
        l[i] *= k;
        r[i] *= k;
    }
}

fn rand_range(rng: &mut LcgRng, a: f32, b: f32) -> f32 {
    a + rng.next_f64() as f32 * (b - a)
}

pub fn synth_rain(sr: u32, density: f32, seed: u32) -> StereoBuffer {
    let mut rng = LcgRng::new(seed);
    let n = sr as usize * 10;
    let mut l = vec![0.0f32; n];
    let mut r = vec![0.0f32; n];
    for pan in [-0.7f32, 0.7] {
        let src = band(white_noise(n, &mut rng), 900.0, 6500.0, sr);
        mix_into(&mut l, &mut r, &src, 0.06 + 0.14 * density, pan, |i| {
            1.0 + 0.1 * (TAU * 3.0 * i as f32 / n as f32 + pan).sin()
        });
    }
    let gap = 0.025 - 0.021 * density;
    let mut t = 0.0f32;
    while t < 10.0 {
        let f0 = 900.0 * 2.0f32.powf(rand_range(&mut rng, 0.0, 2.2));
        let amp = 0.09 * (rng.next_f64() as f32).powf(1.6);
        let dur = rand_range(&mut rng, 0.003, 0.008);
        let pan = rand_range(&mut rng, -0.9, 0.9);
        let rise = rand_range(&mut rng, 0.0, 0.3);
        bubble(&mut l, &mut r, sr, t, f0, dur, amp, pan, rise);
        if rng.next_f64() < 0.08 {
            let f1 = 500.0 * 2.0f32.powf(rand_range(&mut rng, 0.0, 1.6));
            let a1 = 0.14 * rng.next_f64() as f32;
            let p1 = rand_range(&mut rng, -0.8, 0.8);
            let r1 = rand_range(&mut rng, 0.5, 1.2);
            bubble(&mut l, &mut r, sr, t, f1, 12.0 / f1 + 0.01, a1, p1, r1);
        }
        t += rand_range(&mut rng, gap * 0.2, gap);
    }
    normalize(&mut l, &mut r, 0.45 + 0.3 * density);
    StereoBuffer { left: l, right: r, sample_rate: sr }
}

pub fn synth_night(sr: u32, seed: u32) -> StereoBuffer {
    let mut rng = LcgRng::new(seed);
    let n = sr as usize * 8;
    let mut l = vec![0.0f32; n];
    let mut r = vec![0.0f32; n];
    for c in 0..4 {
        let f = rand_range(&mut rng, 3900.0, 5100.0);
        let per = 8.0 / (8.0 / rand_range(&mut rng, 0.5, 0.95)).round().max(1.0);
        let pulses = 3 + (c % 2);
        let amp = rand_range(&mut rng, 0.05, 0.11);
        let pan = rand_range(&mut rng, -0.85, 0.85);
        let off = rand_range(&mut rng, 0.0, per);
        let ang = (pan + 1.0) * FRAC_PI_4;
        let gl = ang.cos() * amp;
        let gr = ang.sin() * amp;
        let mut t0 = off;
        while t0 < 8.0 + per {
            for p in 0..pulses {
                let s = ((t0 + p as f32 * 0.03) * sr as f32) as usize;
                let m = (0.016 * sr as f32) as usize;
                for i in 0..m {
                    let env = (PI * i as f32 / m as f32).sin().powi(2);
                    let v = (TAU * f * (s + i) as f32 / sr as f32).sin() * env;
                    let k = (s + i) % n;
                    l[k] += v * gl;
                    r[k] += v * gr;
                }
            }
            t0 += per;
        }
    }
    let src = band(white_noise(n, &mut rng), 5200.0, 9000.0, sr);
    mix_into(&mut l, &mut r, &src, 0.018, 0.0, |i| {
        1.0 + 0.6 * (TAU * 48.0 * i as f32 / n as f32).sin()
    });
    normalize(&mut l, &mut r, 0.7);
    StereoBuffer { left: l, right: r, sample_rate: sr }
}

pub fn synth_lapping(sr: u32, seed: u32) -> StereoBuffer {
    let mut rng = LcgRng::new(seed);
    let n = sr as usize * 12;
    let mut l = vec![0.0f32; n];
    let mut r = vec![0.0f32; n];
    let mut laps = Vec::new();
    let mut t = rand_range(&mut rng, 0.0, 0.5);
    while t < 12.0 {
        laps.push((t, rand_range(&mut rng, 0.6, 1.0), rand_range(&mut rng, -0.6, 0.6)));
        t += rand_range(&mut rng, 1.5, 3.0);
    }
    for pan in [-0.4f32, 0.4] {
        let src = band(white_noise(n, &mut rng), 90.0, 700.0, sr);
        mix_into(&mut l, &mut r, &src, 0.7, pan, |i| {
            let ts = i as f32 / sr as f32;
            let mut e = 0.06f32;
            for &(t0, a, _) in &laps {
                let u = ((ts - t0) % 12.0 + 12.0) % 12.0;
                e += a * if u < 0.3 { u / 0.3 } else { (-(u - 0.3) / 0.7).exp() };
            }
            e
        });
    }
    for &(t0, a, pan) in &laps {
        for k in 0..3 {
            let f0 = rand_range(&mut rng, 260.0, 620.0);
            let dt = k as f32 * rand_range(&mut rng, 0.05, 0.2);
            let amp = 0.18 * a * rand_range(&mut rng, 0.4, 1.0);
            let rise = rand_range(&mut rng, 0.3, 0.8);
            bubble(&mut l, &mut r, sr, t0 + 0.25 + dt, f0, 14.0 / f0 + 0.03, amp, pan, rise);
        }
    }
    normalize(&mut l, &mut r, 0.6);
    StereoBuffer { left: l, right: r, sample_rate: sr }
}

pub fn synth_leaves(sr: u32, seed: u32) -> StereoBuffer {
    let mut rng = LcgRng::new(seed);
    let n = sr as usize * 12;
    let mut l = vec![0.0f32; n];
    let mut r = vec![0.0f32; n];
    for pan in [-0.6f32, 0.6] {
        let src = band(white_noise(n, &mut rng), 350.0, 4300.0, sr);
        mix_into(&mut l, &mut r, &src, 0.25, pan, |i| {
            let p = i as f32 / n as f32;
            1.0 + 0.38 * (TAU * 2.0 * p + pan).sin() + 0.18 * (TAU * 5.0 * p + 1.0).sin()
        });
    }
    normalize(&mut l, &mut r, 0.35);
    StereoBuffer { left: l, right: r, sample_rate: sr }
}

pub fn synth_cicadas(sr: u32, seed: u32) -> StereoBuffer {
    let mut rng = LcgRng::new(seed);
    let n = sr as usize * 12;
    let mut l = vec![0.0f32; n];
    let mut r = vec![0.0f32; n];
    for pan in [-0.7f32, 0.45] {
        let src = band(white_noise(n, &mut rng), 2800.0, 6500.0, sr);
        mix_into(&mut l, &mut r, &src, 0.12, pan, |i| {
            let p = i as f32 / n as f32;
            1.0 + 0.5 * (TAU * 1.0 * p + pan).sin()
                + 0.3 * (TAU * 3.0 * p + 1.0).sin()
                + 0.24 * (TAU * 720.0 * p).sin()
        });
    }
    normalize(&mut l, &mut r, 0.3);
    StereoBuffer { left: l, right: r, sample_rate: sr }
}

pub fn synth_thunder_rumble(sr: u32, seed: u32) -> StereoBuffer {
    let mut rng = LcgRng::new(seed);
    let n = sr as usize * 7;
    let mut d = white_noise(n, &mut rng);
    let mut y = 0.0f32;
    for s in &mut d {
        y = y * 0.985 + *s * 0.15;
        *s = y;
    }
    one_pole(&mut d, 160.0, sr, false);
    let mut r = d.clone();
    normalize(&mut d, &mut r, 0.9);
    StereoBuffer { left: d, right: r, sample_rate: sr }
}

pub fn synth_spray(sr: u32, seed: u32) -> StereoBuffer {
    let mut rng = LcgRng::new(seed);
    let n = (sr as f32 * 0.2) as usize;
    let d = band(white_noise(n, &mut rng), 1800.0, 6000.0, sr);
    StereoBuffer { left: d.clone(), right: d, sample_rate: sr }
}

/// Lightweight stereo Schroeder reverb (4 combs + 2 allpasses) for natural water/weather space.
pub struct SoftReverb {
    combs_l: [Comb; 4],
    combs_r: [Comb; 4],
    allp_l: [Allpass; 2],
    allp_r: [Allpass; 2],
}

struct Comb {
    buf: Vec<f32>,
    idx: usize,
    lp: f32,
    feedback: f32,
    damp: f32,
}

impl Comb {
    fn new(len: usize, feedback: f32, damp: f32) -> Self {
        Self { buf: vec![0.0; len.max(1)], idx: 0, lp: 0.0, feedback, damp }
    }
    #[inline]
    fn process(&mut self, input: f32) -> f32 {
        let out = self.buf[self.idx];
        self.lp = out * (1.0 - self.damp) + self.lp * self.damp;
        self.buf[self.idx] = input + self.lp * self.feedback;
        self.idx = (self.idx + 1) % self.buf.len();
        out
    }
}

struct Allpass {
    buf: Vec<f32>,
    idx: usize,
}

impl Allpass {
    fn new(len: usize) -> Self {
        Self { buf: vec![0.0; len.max(1)], idx: 0 }
    }
    #[inline]
    fn process(&mut self, input: f32) -> f32 {
        let bufout = self.buf[self.idx];
        let out = -input + bufout;
        self.buf[self.idx] = input + bufout * 0.5;
        self.idx = (self.idx + 1) % self.buf.len();
        out
    }
}

impl SoftReverb {
    pub fn new(sr: u32) -> Self {
        let k = sr as f32 / 44100.0;
        let sc = |n: usize| ((n as f32 * k).round() as usize).max(8);
        Self {
            combs_l: [
                Comb::new(sc(1557), 0.80, 0.35),
                Comb::new(sc(1617), 0.79, 0.37),
                Comb::new(sc(1491), 0.81, 0.34),
                Comb::new(sc(1422), 0.78, 0.38),
            ],
            combs_r: [
                Comb::new(sc(1580), 0.80, 0.35),
                Comb::new(sc(1640), 0.79, 0.37),
                Comb::new(sc(1514), 0.81, 0.34),
                Comb::new(sc(1445), 0.78, 0.38),
            ],
            allp_l: [Allpass::new(sc(225)), Allpass::new(sc(556))],
            allp_r: [Allpass::new(sc(248)), Allpass::new(sc(579))],
        }
    }

    #[inline]
    pub fn process(&mut self, in_l: f32, in_r: f32) -> (f32, f32) {
        let mut ol = 0.0f32;
        let mut or = 0.0f32;
        for c in &mut self.combs_l {
            ol += c.process(in_l * 0.18);
        }
        for c in &mut self.combs_r {
            or += c.process(in_r * 0.18);
        }
        for a in &mut self.allp_l {
            ol = a.process(ol);
        }
        for a in &mut self.allp_r {
            or = a.process(or);
        }
        (ol, or)
    }
}
