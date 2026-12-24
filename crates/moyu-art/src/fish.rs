use crate::noise::{
    Sprite, TAU, ValueNoise, circle_path, clamp01, clip_mask_from_path, color_rgba, ellipse_path,
    hash, make_pixmap, mix, paint_linear, paint_radial, paint_solid, pixmap_from_premul, rect_path,
    smooth, stroke_style,
};
use moyu_core::{
    BODY_HALF, BODY_LEFT, BODY_NOSE, BODY_WIDTH, FinStyle, Fish, FishKind, FishShape, LcgRng,
    PaintMark, palette_by_index, parse_hex_rgb,
};
use tiny_skia::{BlendMode, FillRule, PathBuilder, Transform};

pub const FISH_PPU: f64 = 3.5;

#[derive(Debug, Clone, Copy)]
pub struct FishForm {
    pub tail_type: &'static str,
    pub length: f64,
    pub width: f64,
    pub peak: f64,
    pub front: f64,
    pub stalk: f64,
    pub tail_root: f64,
    pub tail_width: f64,
    pub tail_base: f64,
    pub tail_notch: f64,
    pub eye_x: f64,
    pub eye: f64,
    pub gill_x: f64,
    pub scales: f64,
}

pub fn fish_form(shape: FishShape) -> FishForm {
    match shape {
        FishShape::Koi => FishForm {
            tail_type: "forked",
            length: 64.0,
            width: 9.4,
            peak: 0.4,
            front: 0.55,
            stalk: 0.25,
            tail_root: -24.0,
            tail_width: 12.0,
            tail_base: 2.8,
            tail_notch: -43.0,
            eye_x: 25.8,
            eye: 1.2,
            gill_x: 18.6,
            scales: 1.0,
        },
        FishShape::Fantail => FishForm {
            tail_type: "double-fan",
            length: 46.0,
            width: 12.2,
            peak: 0.4,
            front: 0.65,
            stalk: 0.18,
            tail_root: -9.0,
            tail_width: 13.0,
            tail_base: 3.2,
            tail_notch: -42.0,
            eye_x: 26.6,
            eye: 1.25,
            gill_x: 19.5,
            scales: 1.0,
        },
        FishShape::Comet => FishForm {
            tail_type: "long-single",
            length: 55.0,
            width: 7.2,
            peak: 0.37,
            front: 0.55,
            stalk: 0.23,
            tail_root: -18.0,
            tail_width: 12.2,
            tail_base: 2.1,
            tail_notch: -34.0,
            eye_x: 25.4,
            eye: 1.45,
            gill_x: 20.0,
            scales: 0.85,
        },
        FishShape::Medaka => FishForm {
            tail_type: "rounded",
            length: 64.0,
            width: 4.35,
            peak: 0.28,
            front: 0.43,
            stalk: 0.3,
            tail_root: -27.0,
            tail_width: 6.5,
            tail_base: 1.3,
            tail_notch: -55.0,
            eye_x: 28.0,
            eye: 0.96,
            gill_x: 23.0,
            scales: 0.5,
        },
        FishShape::Guppy => FishForm {
            tail_type: "fan",
            length: 44.0,
            width: 4.75,
            peak: 0.33,
            front: 0.5,
            stalk: 0.2,
            tail_root: -7.0,
            tail_width: 12.8,
            tail_base: 1.2,
            tail_notch: -56.0,
            eye_x: 28.0,
            eye: 0.9,
            gill_x: 24.0,
            scales: 0.6,
        },
        FishShape::Dragon => FishForm {
            tail_type: "arowana",
            length: 74.0,
            width: 5.0,
            peak: 0.46,
            front: 0.68,
            stalk: 0.16,
            tail_root: -25.0,
            tail_width: 13.6,
            tail_base: 2.0,
            tail_notch: -45.0,
            eye_x: 29.2,
            eye: 0.92,
            gill_x: 21.2,
            scales: 1.42,
        },
    }
}

pub fn girth_of(seed: u32) -> f64 {
    0.93 + LcgRng::new(seed.wrapping_add(3)).next_f64() * 0.14
}

pub fn half_width(x: f64, girth: f64, shape: FishShape) -> f64 {
    let form = fish_form(shape);
    let t = (BODY_NOSE - x) / form.length;
    if !(0.0..=1.0).contains(&t) {
        return 0.0;
    }
    let w = form.width * girth;
    let end = if t > 0.97 {
        (1.0 - ((t - 0.97) / 0.03).powi(2)).max(0.0).sqrt()
    } else {
        1.0
    };
    match shape {
        FishShape::Dragon => {
            let head = 0.32 + 0.68 * smooth(0.0, 0.28, t);
            let shoulder = 1.0 + 0.05 * (-((t - 0.34) / 0.27).powi(2)).exp();
            let taper = 1.0 - 0.77 * smooth(0.48, 0.99, t);
            let waist = 1.0 - 0.035 * smooth(0.72, 0.98, t);
            w * head * shoulder * taper * waist * end
        }
        FishShape::Fantail => {
            let head = 0.23 + 0.77 * smooth(0.0, 0.3, t);
            let dome = 1.0 + 0.1 * (-((t - 0.43) / 0.29).powi(2)).exp();
            let rear = 1.0 - 0.64 * smooth(0.6, 1.0, t);
            let belly = 1.0 + 0.02 * (-((t - 0.57) / 0.25).powi(2)).exp();
            w * head * dome * rear * belly * end
        }
        FishShape::Comet => {
            let head = 0.46 + 0.54 * smooth(0.0, 0.22, t);
            let snout = if t < 0.085 {
                0.42 + 0.58 * (1.0 - ((0.085 - t) / 0.085).powi(2)).max(0.0).sqrt()
            } else {
                1.0
            };
            w * head * snout * (1.0 - 0.38 * smooth(0.42, 0.98, t)) * end
        }
        FishShape::Guppy => {
            let head = 0.18 + 0.82 * smooth(0.0, 0.24, t);
            w * head * (1.0 - 0.32 * smooth(0.4, 0.98, t)) * end
        }
        FishShape::Medaka => {
            let head = 0.22 + 0.78 * smooth(0.0, 0.25, t);
            w * head * (1.0 - 0.25 * smooth(0.48, 0.98, t)) * end
        }
        FishShape::Koi => {
            if t < form.peak {
                let s = t / form.peak;
                w * (1.0 - (1.0 - s) * (1.0 - s)).powf(form.front) * end
            } else {
                w * (1.0 - (1.0 - form.stalk) * smooth(form.peak, 0.97, t)) * end
            }
        }
    }
}

struct ScaleHit {
    r: f64,
    id: i64,
    x: f64,
    y: f64,
    dx: f64,
}

struct ScaleSampler {
    sx: f64,
    sy: f64,
    r: f64,
    first: i32,
    cols: usize,
    rows: std::collections::HashMap<i32, Vec<[f64; 2]>>,
}

impl ScaleSampler {
    fn new(size: f64, shape: FishShape) -> Self {
        let dragon = shape == FishShape::Dragon;
        let small = matches!(shape, FishShape::Medaka | FishShape::Guppy);
        let sx = (if dragon {
            2.7
        } else if small {
            1.15
        } else {
            1.85
        }) * size;
        let sy = (if dragon {
            2.2
        } else if small {
            0.95
        } else {
            1.55
        }) * size;
        let r = sx * if dragon { 0.78 } else { 0.74 };
        let first = (BODY_LEFT / sx).floor() as i32 - 2;
        let last = ((BODY_LEFT + BODY_WIDTH) / sx).ceil() as i32 + 2;
        let cols = (last - first + 1).max(1) as usize;
        Self {
            sx,
            sy,
            r,
            first,
            cols,
            rows: std::collections::HashMap::new(),
        }
    }

    fn centres(&mut self, rr: i32) -> &[[f64; 2]] {
        let sx = self.sx;
        let sy = self.sy;
        let first = self.first;
        let cols = self.cols;
        self.rows.entry(rr).or_insert_with(|| {
            let off = if (rr & 1) != 0 { sx * 0.5 } else { 0.0 };
            let mut row = Vec::with_capacity(cols);
            for i in 0..cols {
                let cc = first + i as i32;
                let cx = (cc as f64) * sx + off + (hash(rr as f64 * 13.1 + cc as f64 * 7.7) - 0.5) * sx * 0.22;
                let dy = (hash(rr as f64 * 5.3 - cc as f64 * 11.9) - 0.5) * sy * 0.18;
                row.push([cx, dy]);
            }
            row
        })
    }

    fn sample(&mut self, x: f64, y: f64, w: f64) -> Option<ScaleHit> {
        let ys = (y / w).clamp(-0.999, 0.999).asin() * w;
        let row = (ys / self.sy).round() as i32;
        let mut best_x = f64::NEG_INFINITY;
        let mut hit: Option<ScaleHit> = None;
        let sx = self.sx;
        let sy = self.sy;
        let r = self.r;
        let first = self.first;
        let cols = self.cols as i32;

        for rr in (row - 1)..=(row + 1) {
            let cy = (rr as f64) * sy;
            let col = ((x - if (rr & 1) != 0 { sx * 0.5 } else { 0.0 }) / sx).round() as i32;
            let cells = self.centres(rr);
            for cc in (col - 1)..=(col + 1) {
                let idx = cc - first;
                if idx < 0 || idx >= cols {
                    continue;
                }
                let [cx, oy] = cells[idx as usize];
                let dx = x - cx;
                let dy = ys - cy - oy;
                if cx <= best_x || dx.abs() >= r || dy.abs() >= r {
                    continue;
                }
                let d = dx.hypot(dy);
                if d < r {
                    best_x = cx;
                    hit = Some(ScaleHit {
                        r: d / r,
                        id: (rr as i64) * 997 + (cc as i64),
                        x: cx,
                        dx: dx / r,
                        y: (cy / w).clamp(-1.5, 1.5).sin() * w,
                    });
                }
            }
        }
        hit
    }
}

struct PatternEval {
    kind: FishKind,
    n: ValueNoise,
    n2: ValueNoise,
    ox: f64,
    oy: f64,
    th: f64,
    head_red: bool,
    band: f64,
    split: f64,
    tx: f64,
    tr: f64,
}

impl PatternEval {
    fn new(kind: FishKind, seed: u32) -> Self {
        let mut r = LcgRng::new(seed.wrapping_add(11));
        let n = ValueNoise::new(seed);
        let n2 = ValueNoise::new(seed.wrapping_add(101));
        let ox = r.next_f64() * 50.0;
        let oy = r.next_f64() * 50.0;
        let th = 0.5 + (r.next_f64() - 0.5) * 0.12 + if kind == FishKind::Sanke { 0.03 } else { 0.0 };
        let head_red = r.next_f64() < 0.75;
        let band = r.next_f64() * TAU;
        let split = if r.next_f64() < 0.5 { -1.0 } else { 1.0 };
        let tx = 23.5 + r.next_f64() * 1.5;
        let tr = 5.6 + r.next_f64() * 1.1;
        Self {
            kind,
            n,
            n2,
            ox,
            oy,
            th,
            head_red,
            band,
            split,
            tx,
            tr,
        }
    }

    #[inline]
    fn eval(&self, x: f64, y: f64, w: f64) -> [f64; 2] {
        let v = (y / w.max(0.5)).clamp(-1.0, 1.0);
        let mut out = [-1.0, -1.0];
        match self.kind {
            FishKind::Kohaku | FishKind::Sanke | FishKind::Comet => {
                let mut val =
                    self.n.fbm(x * 0.075 + self.ox, v * 1.05 + self.oy, 4) + 0.14 * (x * 0.16 + self.band).sin();
                if self.head_red {
                    val += 0.2 * smooth(17.0, 25.0, x);
                }
                out[0] = val - self.th - 0.6 * smooth(30.5, 33.5, x) - 0.08 * smooth(0.7, 1.0, v.abs());
                if self.kind == FishKind::Sanke {
                    out[1] = self.n2.fbm(x * 0.2 + self.ox, v * 1.8 + self.oy, 3)
                        - 0.72
                        - 0.3 * smooth(13.0, 19.0, x);
                }
            }
            FishKind::Utsuri => {
                let val = self.n.fbm(x * 0.06 + self.ox, v * 0.9 + self.oy, 4)
                    + 0.12 * (x * 0.13 + self.band).sin()
                    + 0.35 * smooth(17.0, 21.0, x) * smooth(-0.15, 0.15, self.split * v + (x - 26.0) * 0.12);
                out[1] = val - self.th - 0.04;
            }
            FishKind::Tancho => {
                out[0] = (self.tr
                    - (x - self.tx).hypot(y)
                    - (self.n.sample(x * 0.5 + self.ox, y * 0.5 + self.oy) - 0.5) * 1.4)
                    * 0.06;
            }
            _ => {}
        }
        out
    }
}

/// Generate a complete premultiplied RGBA8 fish sprite (identical pixels to `art.js::fishSprite`).
pub fn render_fish_sprite(palette_idx: usize, seed: u32, marks: &[PaintMark], ppu: f64) -> Sprite {
    let pal = palette_by_index(palette_idx);
    let kind = pal.kind;
    let shape = pal.shape;
    let girth = girth_of(seed);
    let pattern = PatternEval::new(kind, seed);
    let grain = ValueNoise::new(seed.wrapping_add(7));
    let w_px = (BODY_WIDTH * ppu).round() as usize;
    let h_px = (BODY_HALF * 2.0 * ppu).round() as usize;
    let n_pix = w_px * h_px;

    let mut albedo = vec![0u8; n_pix * 4];
    let mut shade = vec![0.0f32; n_pix];
    let mut spec = vec![0.0f32; n_pix];
    let mut fin_buf = vec![0u8; n_pix * 4];

    let base_u = parse_hex_rgb(pal.base);
    let hi_u = parse_hex_rgb(pal.spot);
    let sumi_u = parse_hex_rgb(pal.second.unwrap_or(pal.spot));
    let fin_u = parse_hex_rgb(pal.fin);

    let base = [base_u[0] as f64, base_u[1] as f64, base_u[2] as f64];
    let hi_c = [hi_u[0] as f64, hi_u[1] as f64, hi_u[2] as f64];
    let sumi_c = [sumi_u[0] as f64, sumi_u[1] as f64, sumi_u[2] as f64];
    let fin_c = [fin_u[0] as f64, fin_u[1] as f64, fin_u[2] as f64];
    let hi_deep = [hi_c[0] * 0.86, hi_c[1] * 0.86, hi_c[2] * 0.86];
    let hi_edge = [
        mix(hi_c[0], 238.0, 0.35),
        mix(hi_c[1], 128.0, 0.35),
        mix(hi_c[2], 74.0, 0.35),
    ];

    let form = fish_form(shape);
    let metal = kind == FishKind::Ogon;
    let dark = kind == FishKind::Karasu;
    let red = kind == FishKind::Benigoi;
    let dragon = shape == FishShape::Dragon;
    let medaka = shape == FishShape::Medaka;
    let guppy = shape == FishShape::Guppy;
    let patterned = matches!(
        kind,
        FishKind::Kohaku | FishKind::Sanke | FishKind::Utsuri | FishKind::Tancho | FishKind::Comet
    );

    let ped = pattern.eval(form.tail_root, 0.0, 3.0);
    let mut sampler = ScaleSampler::new(form.scales, shape);
    let widths: Vec<f64> = (0..w_px)
        .map(|px| half_width((px as f64 + 0.5) / ppu + BODY_LEFT, girth, shape))
        .collect();

    for py in 0..h_px {
        let y = (py as f64 + 0.5) / ppu - BODY_HALF;
        let ay = y.abs();
        for px in 0..w_px {
            let x = (px as f64 + 0.5) / ppu + BODY_LEFT;
            let i = py * w_px + px;
            let j = i * 4;
            let w = widths[px];
            if w > 0.0 {
                let cov = clamp01((w - ay) * ppu + 0.5);
                if cov > 0.0 {
                    let v = (y / w).clamp(-1.0, 1.0);
                    let nz = (1.0 - v * v).max(0.0).sqrt();
                    let g = 0.96 + 0.08 * grain.fbm(x * 0.35, y * 0.35, 2);
                    let scale_zone = (if medaka || guppy { 0.0 } else { 1.0 })
                        * smooth(form.gill_x, form.gill_x - 4.0, x)
                        * smooth(34.0 - form.length, 38.0 - form.length, x)
                        * smooth(0.99, 0.86, v.abs());
                    let scale_hit = if scale_zone > 0.0 {
                        sampler.sample(x, y, w)
                    } else {
                        None
                    };
                    let mottle = 0.94 + 0.12 * grain.fbm(x * 0.09 + 40.0, y * 0.14, 3);
                    let (mut c0, mut c1, mut c2);
                    let mut hi = 0.0;
                    let mut sumi = 0.0;

                    if metal {
                        let k = nz.powf(1.4);
                        c0 = mix(166.0, 228.0, k);
                        c1 = mix(104.0, 172.0, k);
                        c2 = mix(22.0, 52.0, k);
                        let head = smooth(18.0, 28.0, x) * k;
                        c0 = mix(c0, 234.0, head * 0.3);
                        c1 = mix(c1, 184.0, head * 0.3);
                        c2 = mix(c2, 84.0, head * 0.3);
                    } else {
                        c0 = base[0];
                        c1 = base[1];
                        c2 = base[2];
                        if dark {
                            let side = smooth(0.62, 1.0, v.abs()) * 0.5;
                            c0 = mix(c0, 92.0, side);
                            c1 = mix(c1, 104.0, side);
                            c2 = mix(c2, 100.0, side);
                        } else if medaka {
                            let shine = (-((v / 0.24).powi(2))).exp()
                                * smooth(-27.0, -18.0, x)
                                * smooth(30.0, 23.0, x);
                            c0 = mix(c0, hi_c[0], shine * 0.65);
                            c1 = mix(c1, hi_c[1], shine * 0.65);
                            c2 = mix(c2, hi_c[2], shine * 0.65);
                        } else if guppy {
                            let rear = smooth(14.0, -5.0, x);
                            let flank = smooth(0.12, 0.9, v.abs());
                            if kind == FishKind::GuppyBlue {
                                let tuxedo = rear * (0.72 + flank * 0.24);
                                let iridescence = (-((v / 0.65).powi(2))).exp() * rear * 0.48;
                                c0 = mix(mix(c0, sumi_c[0], tuxedo), hi_c[0], iridescence);
                                c1 = mix(mix(c1, sumi_c[1], tuxedo), hi_c[1], iridescence);
                                c2 = mix(mix(c2, sumi_c[2], tuxedo), hi_c[2], iridescence);
                            } else {
                                let orange = (-(((x - 13.0) / 4.0).powi(2) + ((ay - w * 0.55) / 1.5).powi(2))).exp()
                                    + 0.8 * (-(((x - 1.0) / 3.5).powi(2) + ((y + w * 0.3) / 1.6).powi(2))).exp();
                                let spots = smooth(0.7, 0.86, grain.sample(x * 0.5 + 30.0, y * 0.8)) * rear * flank;
                                c0 = mix(mix(c0, hi_c[0], clamp01(orange)), sumi_c[0], spots);
                                c1 = mix(mix(c1, hi_c[1], clamp01(orange)), sumi_c[1], spots);
                                c2 = mix(mix(c2, hi_c[2], clamp01(orange)), sumi_c[2], spots);
                            }
                        } else if red {
                            let flank = smooth(0.15, 0.95, v.abs());
                            let head = smooth(16.0, 24.0, x);
                            c0 = mix(mix(176.0, 222.0, flank), 214.0, head * 0.5);
                            c1 = mix(mix(34.0, 70.0, flank), 66.0, head * 0.5);
                            c2 = mix(mix(26.0, 42.0, flank), 44.0, head * 0.5);
                        } else if dragon {
                            let flank = smooth(0.04, 0.92, v.abs());
                            let shoulder = smooth(12.0, 24.0, x);
                            let tail = smooth(-34.0, -22.0, x);
                            let shine = 0.18 + 0.34 * flank + 0.12 * shoulder;
                            c0 = mix(base[0], hi_c[0], shine);
                            c1 = mix(base[1], hi_c[1], shine);
                            c2 = mix(base[2], hi_c[2], shine);
                            let belly = smooth(0.05, 0.95, -v) * 0.22;
                            c0 = mix(c0, base[0] * 0.62, belly);
                            c1 = mix(c1, base[1] * 0.62, belly);
                            c2 = mix(c2, base[2] * 0.62, belly);
                            c0 = mix(c0, fin_c[0], tail * 0.12);
                            c1 = mix(c1, fin_c[1], tail * 0.12);
                            c2 = mix(c2, fin_c[2], tail * 0.12);
                        } else {
                            let flank = smooth(0.7, 1.0, v.abs()) * 0.3 + smooth(29.0, 33.0, x) * 0.3;
                            c0 = mix(c0, 236.0, flank);
                            c1 = mix(c1, 214.0, flank);
                            c2 = mix(c2, 202.0, flank);
                        }
                    }

                    if patterned {
                        let p = pattern.eval(x, y, w);
                        let q = if let Some(ref sc) = scale_hit {
                            pattern.eval(sc.x, sc.y, w)
                        } else {
                            p
                        };
                        let t = pattern.eval(x + 0.9, y, w);
                        let sashi = smooth(0.0, 0.025, p[0] - t[0]);
                        hi = mix(
                            smooth(-0.012, 0.012, q[0]),
                            smooth(-0.05, 0.04, p[0]),
                            if scale_hit.is_some() { sashi } else { 1.0 },
                        );
                        sumi = mix(
                            smooth(-0.012, 0.012, q[1]),
                            smooth(-0.025, 0.025, p[1]),
                            if scale_hit.is_some() { 0.3 } else { 1.0 },
                        );
                        let edge = 1.0 - smooth(0.0, 0.12, p[0]);
                        let hc0 = mix(hi_deep[0], hi_edge[0], edge);
                        let hc1 = mix(hi_deep[1], hi_edge[1], edge);
                        let hc2 = mix(hi_deep[2], hi_edge[2], edge);
                        let pale = sashi * (1.0 - smooth(0.0, 0.05, p[0])) * 0.35;
                        c0 = mix(c0, mix(hc0, c0, pale), hi);
                        c1 = mix(c1, mix(hc1, c1, pale), hi);
                        c2 = mix(c2, mix(hc2, c2, pale), hi);
                        c0 = mix(c0, sumi_c[0], sumi);
                        c1 = mix(c1, sumi_c[1], sumi);
                        c2 = mix(c2, sumi_c[2], sumi);
                    }

                    if let Some(ref sc) = scale_hit {
                        let tone = 1.0
                            + (hash(sc.id as f64 + seed as f64) - 0.5)
                                * (if metal {
                                    0.1
                                } else if red || dark {
                                    0.09
                                } else {
                                    0.05
                                })
                                * scale_zone;
                        c0 *= tone;
                        c1 *= tone;
                        c2 *= tone;
                    }
                    c0 *= mottle;
                    c1 *= mottle;
                    c2 *= mottle;

                    if let Some(ref sc) = scale_hit {
                        let back = smooth(0.1, -0.5, sc.dx);
                        let pocket = smooth(-0.35, 0.75, sc.dx) * (1.0 - smooth(0.86, 1.0, sc.r)) * scale_zone;
                        let line = smooth(0.84, 0.98, sc.r) * back * scale_zone;
                        let margin = smooth(0.5, 0.78, sc.r) * (1.0 - smooth(0.84, 0.95, sc.r)) * back * scale_zone;
                        let in_red = if patterned { hi } else if red { 1.0 } else { 0.0 };
                        let in_black = if dark { 1.0 } else if patterned { sumi } else { 0.0 };
                        let (pd, ld, mg, tint) = if dragon {
                            (0.18, 0.11, 0.15, hi_c)
                        } else if metal {
                            (0.11, 0.075, 0.085, [249.0, 216.0, 137.0])
                        } else if in_black > 0.5 {
                            (0.14, -0.2, 0.15, [109.0, 128.0, 121.0])
                        } else if in_red > 0.5 {
                            (0.12, 0.12, 0.08, [233.0, 109.0, 65.0])
                        } else {
                            (0.04, 0.07, 0.055, [251.0, 248.0, 230.0])
                        };
                        let k = 1.0 - pocket * pd - line * ld;
                        c0 = mix(c0 * k, tint[0], margin * mg);
                        c1 = mix(c1 * k, tint[1], margin * mg);
                        c2 = mix(c2 * k, tint[2], margin * mg);
                    }

                    let dorsal_back = if medaka {
                        -25.0
                    } else if guppy || shape == FishShape::Fantail {
                        -7.0
                    } else if dragon {
                        -22.0
                    } else {
                        -23.0
                    };
                    let dorsal_front = if medaka {
                        -11.0
                    } else if guppy {
                        9.0
                    } else if dragon {
                        -2.0
                    } else {
                        10.0
                    };
                    let along = smooth(dorsal_back, dorsal_back + 4.0, x)
                        * smooth(dorsal_front, dorsal_front - 4.0, x);
                    let core = smooth(0.6, 0.1, ay) * along * if dragon { 0.2 } else { 0.14 };
                    let mem = smooth(1.7, 0.6, ay)
                        * along
                        * (0.6 + 0.4 * (x * 3.4).sin())
                        * if guppy {
                            0.2
                        } else if dragon {
                            0.16
                        } else {
                            0.07
                        };
                    c0 = mix(mix(c0, fin_c[0], mem), c0 * 0.62, core);
                    c1 = mix(mix(c1, fin_c[1], mem), c1 * 0.64, core);
                    c2 = mix(mix(c2, fin_c[2], mem), c2 * 0.66, core);

                    albedo[j] = (c0 * g).clamp(0.0, 255.0) as u8;
                    albedo[j + 1] = (c1 * g).clamp(0.0, 255.0) as u8;
                    albedo[j + 2] = (c2 * g).clamp(0.0, 255.0) as u8;
                    albedo[j + 3] = (cov * 255.0).clamp(0.0, 255.0) as u8;

                    let sh = (0.72 + 0.28 * nz.powf(0.6)) * (1.0 - 0.18 * smooth(0.72, 1.0, v.abs()));
                    let sheen = (-(((v + 0.2) / 0.42).powi(2))).exp();
                    let mut sp = if dragon {
                        0.04 * nz * nz + 0.045 * sheen
                    } else if metal {
                        0.018 * nz.powi(3) + 0.03 * sheen
                    } else {
                        (if dark { 0.018 } else { 0.03 }) * sheen
                    };
                    if let Some(ref sc) = scale_hit {
                        let back = smooth(0.1, -0.5, sc.dx);
                        let band = smooth(0.5, 0.76, sc.r) * (1.0 - smooth(0.82, 0.92, sc.r)) * back * scale_zone;
                        let flash = if hash(sc.id as f64 * 3.1 + seed as f64) > if metal { 0.9 } else { 0.96 } {
                            (1.0 - sc.r) * scale_zone
                        } else {
                            0.0
                        };
                        if metal {
                            sp += band * 0.05 + flash * 0.04;
                        } else if dark {
                            sp += band * 0.02 + flash * 0.015;
                        } else {
                            sp += band * 0.025 + flash * 0.015;
                        }
                    }
                    sp += smooth(17.0, 25.0, x) * sheen * if metal { 0.025 } else if dark { 0.015 } else { 0.02 };
                    shade[i] = sh as f32;
                    spec[i] = sp as f32;
                }
            }

            // Caudal fin
            let tail_root = form.tail_root;
            let tail_length = tail_root + 56.0;
            if x < tail_root && x > -57.5 {
                let tail_u = clamp01((tail_root - x) / tail_length);
                let span_curve = match form.tail_type {
                    "fan" => 0.78,
                    "double-fan" => 0.58,
                    "rounded" => 0.68,
                    "long-single" => 0.72,
                    "arowana" => 0.66,
                    _ => 0.75,
                };
                let span = form.tail_base + (form.tail_width - form.tail_base) * tail_u.powf(span_curve);
                let lobe = ay / form.tail_width;
                let wob = (grain.sample(x * 0.35, y * 0.35) - 0.5) * 0.25;
                let end_x = match form.tail_type {
                    "double-fan" => {
                        -52.0 - 4.0 * (lobe * std::f64::consts::PI * 3.0).sin()
                            + 12.0 * (1.0 - smooth(0.0, 0.14, lobe))
                            + 4.0 * smooth(0.85, 1.0, lobe)
                            + wob
                    }
                    "fan" => -56.0 + 6.0 * lobe * lobe + wob,
                    "rounded" => -55.0 + 3.0 * lobe * lobe + wob,
                    "long-single" => {
                        -55.0 - 2.5 * (lobe * std::f64::consts::PI).sin()
                            + 4.0 * (1.0 - smooth(0.0, 0.18, lobe))
                            + wob
                    }
                    "arowana" => -57.0 + 10.0 * lobe.powf(1.55) + wob,
                    _ => mix(form.tail_notch, -56.0, smooth(0.04, 0.78, lobe)) + 2.5 * smooth(0.85, 1.0, lobe) + wob,
                };
                let edge = (span - ay).min(x - end_x).min(tail_root - x);
                if edge > -0.6 {
                    let th = y.atan2(-(x - tail_root + 1.0));
                    let ray = (0.5 + 0.5 * (th * 43.0 + tail_u * 0.5).cos()).powi(12);
                    let fold = 0.5 + 0.5 * (th * 10.0 + tail_u * 2.0).sin();
                    let rim = (1.0 - smooth(0.2, 1.2, edge)) * smooth(0.25, 0.6, tail_u);
                    let cleft = if form.tail_type == "double-fan" {
                        mix(0.18, 1.0, smooth(0.25, 2.1, ay))
                    } else {
                        1.0
                    };
                    let opacity_tail = match form.tail_type {
                        "rounded" => 0.22,
                        "fan" => 0.72,
                        "long-single" => 0.56,
                        "arowana" => 0.48,
                        _ => 0.34,
                    };
                    let ray_strength = match form.tail_type {
                        "rounded" => 0.045,
                        "arowana" => 0.075,
                        _ => 0.095,
                    };
                    let a = clamp01((edge + 0.6) / 1.2)
                        * (mix(0.74, opacity_tail, tail_u) + ray * ray_strength + rim * 0.1 - fold * 0.045)
                        * cleft;
                    let base2 = clamp01(1.0 - (tail_root - x) / 7.0);
                    let ped_hi = if ped[0] > 0.0 { 1.0 } else { 0.0 };
                    let ped_sumi = ped[1] > 0.0;
                    let mut f0 = mix(fin_c[0], mix(base[0], hi_c[0], ped_hi), base2 * 0.8);
                    let mut f1 = mix(fin_c[1], mix(base[1], hi_c[1], ped_hi), base2 * 0.8);
                    let mut f2 = mix(fin_c[2], mix(base[2], hi_c[2], ped_hi), base2 * 0.8);
                    if form.tail_type == "long-single" {
                        f0 = (f0 * 1.05 + 10.0).min(255.0);
                        f1 = (f1 * 1.04 + 7.0).min(255.0);
                        f2 = (f2 + 3.0).min(255.0);
                    }
                    if ped_sumi {
                        f0 = mix(f0, sumi_c[0], base2 * 0.7);
                        f1 = mix(f1, sumi_c[1], base2 * 0.7);
                        f2 = mix(f2, sumi_c[2], base2 * 0.7);
                    }
                    if form.tail_type == "fan" {
                        let lace = (0.5 + 0.5 * (th * 35.0 + (tail_u * 20.0).sin() * 1.8 + seed as f64).cos()).powi(8)
                            * smooth(0.2, 0.4, tail_u);
                        let freckle = smooth(0.61, 0.74, grain.sample(x * 0.65 + 50.0, y * 0.75 + 10.0))
                            * smooth(0.25, 0.5, tail_u);
                        let dark_mark = clamp01(lace * 0.5 + freckle * 0.7 + rim * 0.25);
                        f0 = mix(f0, sumi_c[0], dark_mark);
                        f1 = mix(f1, sumi_c[1], dark_mark);
                        f2 = mix(f2, sumi_c[2], dark_mark);
                    }
                    let lift = ray * (if metal { 18.0 } else { 13.0 }) + rim * 6.0;
                    fin_buf[j] = (f0 + lift).clamp(0.0, 255.0) as u8;
                    fin_buf[j + 1] = (f1 + lift).clamp(0.0, 255.0) as u8;
                    fin_buf[j + 2] = (f2 + lift * if metal { 0.6 } else { 1.0 }).clamp(0.0, 255.0) as u8;
                    fin_buf[j + 3] = (clamp01(a) * 255.0) as u8;
                }
            }
        }
    }

    // Apply user hand-painted marks onto body albedo (`source-atop`).
    if !marks.is_empty() {
        for m in marks {
            let [mr, mg, mb] = parse_hex_rgb(&m.color);
            let cx = (m.x - BODY_LEFT) * ppu;
            let cy = (m.y + BODY_HALF) * ppu;
            let rad = m.r * ppu;
            let x0 = ((cx - rad - 1.0).floor() as i32).max(0) as usize;
            let x1 = ((cx + rad + 1.0).ceil() as i32).min(w_px as i32 - 1) as usize;
            let y0 = ((cy - rad - 1.0).floor() as i32).max(0) as usize;
            let y1 = ((cy + rad + 1.0).ceil() as i32).min(h_px as i32 - 1) as usize;
            for py in y0..=y1 {
                for px in x0..=x1 {
                    let j = (py * w_px + px) * 4;
                    if albedo[j + 3] == 0 {
                        continue;
                    }
                    let d = (px as f64 + 0.5 - cx).hypot(py as f64 + 0.5 - cy);
                    let cov = clamp01(rad - d + 0.5);
                    if cov > 0.0 {
                        albedo[j] = mix(albedo[j] as f64, mr as f64, cov).round() as u8;
                        albedo[j + 1] = mix(albedo[j + 1] as f64, mg as f64, cov).round() as u8;
                        albedo[j + 2] = mix(albedo[j + 2] as f64, mb as f64, cov).round() as u8;
                    }
                }
            }
        }
    }

    // Composite shaded body + caudal fin into premultiplied RGBA pixmap.
    let mut premul = vec![0u8; n_pix * 4];
    for i in 0..n_pix {
        let j = i * 4;
        let ba = albedo[j + 3] as f64 / 255.0;
        let fa = fin_buf[j + 3] as f64 / 255.0;
        let a = ba + fa * (1.0 - ba);
        if a <= 0.0 {
            continue;
        }
        let sh = shade[i] as f64;
        let sp = spec[i] as f64 * 255.0;
        let k = fa * (1.0 - ba);
        let pr = ((albedo[j] as f64 * sh + sp).min(255.0) * ba + fin_buf[j] as f64 * k).clamp(0.0, 255.0);
        let pg = ((albedo[j + 1] as f64 * sh + sp).min(255.0) * ba + fin_buf[j + 1] as f64 * k).clamp(0.0, 255.0);
        let pb = ((albedo[j + 2] as f64 * sh + sp * 0.96).min(255.0) * ba + fin_buf[j + 2] as f64 * k).clamp(0.0, 255.0);
        let pa = (a * 255.0).round().clamp(0.0, 255.0) as u8;
        premul[j] = (pr.round() as u8).min(pa);
        premul[j + 1] = (pg.round() as u8).min(pa);
        premul[j + 2] = (pb.round() as u8).min(pa);
        premul[j + 3] = pa;
    }

    let mut pm = pixmap_from_premul(w_px as u32, h_px as u32, premul);
    let ts = Transform::from_translate((-BODY_LEFT) as f32, BODY_HALF as f32).post_scale(ppu as f32, ppu as f32);
    let small = matches!(shape, FishShape::Medaka | FishShape::Guppy);
    let ink_rgb: (u8, u8, u8) = if dark { (200, 210, 205) } else { (40, 52, 46) };

    // Head sheen (SourceAtop)
    let hg = paint_radial(
        25.5,
        -1.7,
        25.5,
        -1.7,
        8.0,
        vec![
            (0.0, color_rgba(255, 247, 221, 0.1)),
            (1.0, color_rgba(255, 247, 221, 0.0)),
        ],
        BlendMode::SourceAtop,
    );
    if let Some(rp) = rect_path(18.0, -9.0, 18.0, 18.0) {
        pm.fill_path(&rp, &hg, FillRule::Winding, ts, None);
    }

    // Fantail head wen
    if shape == FishShape::Fantail {
        let wen = [
            mix(base[0], hi_c[0], 0.35),
            mix(base[1], hi_c[1], 0.35),
            mix(base[2], hi_c[2], 0.35),
        ];
        let hi_w = [mix(wen[0], 255.0, 0.2), mix(wen[1], 210.0, 0.2), mix(wen[2], 165.0, 0.2)];
        let lo_w = [mix(wen[0], hi_c[0], 0.35), mix(wen[1], hi_c[1], 0.35), mix(wen[2], hi_c[2], 0.35)];
        let lobes = [
            (25.4f32, -2.6f32, 2.6f32, 2.5f32),
            (24.8, 0.0, 2.9, 2.8),
            (25.6, 2.8, 2.5, 2.4),
            (27.8, -1.6, 1.8, 1.6),
            (27.8, 1.7, 1.8, 1.6),
        ];
        for (idx, (cx, cy, rx, ry)) in lobes.iter().enumerate() {
            let paint = paint_radial(
                cx - 0.7,
                cy - 0.7,
                *cx,
                *cy,
                rx.max(*ry),
                vec![
                    (0.0, color_rgba(hi_w[0] as u8, hi_w[1] as u8, hi_w[2] as u8, 0.8)),
                    (0.45, color_rgba(wen[0] as u8, wen[1] as u8, wen[2] as u8, 0.68)),
                    (1.0, color_rgba(lo_w[0] as u8, lo_w[1] as u8, lo_w[2] as u8, 0.0)),
                ],
                BlendMode::SourceAtop,
            );
            if let Some(ep) = ellipse_path(*cx, *cy, *rx, *ry, if idx % 2 != 0 { -0.2 } else { 0.2 }) {
                pm.fill_path(&ep, &paint, FillRule::Winding, ts, None);
            }
        }
        let mut p_lo = paint_solid(color_rgba(lo_w[0] as u8, lo_w[1] as u8, lo_w[2] as u8, 0.3));
        p_lo.blend_mode = BlendMode::SourceAtop;
        let st = stroke_style(0.24, true);
        for (y0, y1, y2) in [(-2.6f32, -1.5f32, -2.2f32), (2.6, 1.5, 2.2)] {
            let mut pb = PathBuilder::new();
            pb.move_to(23.2, y0);
            pb.quad_to(25.6, y1, 27.6, y2);
            if let Some(p) = pb.finish() {
                pm.stroke_path(&p, &p_lo, &st, ts, None);
            }
        }
        let mut pb = PathBuilder::new();
        pb.move_to(24.2, -3.8);
        pb.quad_to(26.0, 0.0, 24.2, 3.8);
        if let Some(p) = pb.finish() {
            pm.stroke_path(&p, &p_lo, &st, ts, None);
        }
    }

    // Gills, nostrils, lips (SourceAtop)
    for s in [-1.0f64, 1.0] {
        let gx = form.gill_x;
        let w1 = half_width(gx, girth, shape);
        let w2 = half_width(gx - 2.4, girth, shape);
        let mut pb = PathBuilder::new();
        pb.move_to((gx + 0.2) as f32, (s * w1 * 0.42) as f32);
        pb.quad_to((gx - 0.4) as f32, (s * w1 * 0.85) as f32, (gx - 2.4) as f32, (s * w2 * 0.99) as f32);
        let mut paint = paint_solid(color_rgba(ink_rgb.0, ink_rgb.1, ink_rgb.2, 0.2));
        paint.blend_mode = BlendMode::SourceAtop;
        if let Some(p) = pb.finish() {
            pm.stroke_path(&p, &paint, &stroke_style(if small { 0.27 } else { 0.45 }, true), ts, None);
        }

        let mut pb2 = PathBuilder::new();
        pb2.move_to((gx + 0.9) as f32, (s * w1 * 0.48) as f32);
        pb2.quad_to((gx + 0.3) as f32, (s * w1 * 0.86) as f32, (gx - 1.6) as f32, (s * w2 * 0.95) as f32);
        let mut paint2 = paint_solid(color_rgba(245, 229, 192, 0.2));
        paint2.blend_mode = BlendMode::SourceAtop;
        if let Some(p) = pb2.finish() {
            pm.stroke_path(&p, &paint2, &stroke_style(if small { 0.2 } else { 0.3 }, true), ts, None);
        }

        let mut paint3 = paint_solid(color_rgba(ink_rgb.0, ink_rgb.1, ink_rgb.2, 0.3));
        paint3.blend_mode = BlendMode::SourceAtop;
        if let Some(ep) = ellipse_path(
            30.4,
            (s * if small { 0.9 } else { 2.0 }) as f32,
            if small { 0.23 } else { 0.42 },
            if small { 0.16 } else { 0.26 },
            (s * 0.2) as f32,
        ) {
            pm.fill_path(&ep, &paint3, FillRule::Winding, ts, None);
        }
    }

    let lip = if small { 0.85f32 } else { 1.8 };
    let mut pb = PathBuilder::new();
    pb.move_to(33.0, -lip);
    pb.quad_to(32.4, 0.0, 33.0, lip);
    let mut lip_p = paint_solid(color_rgba(ink_rgb.0, ink_rgb.1, ink_rgb.2, 0.32));
    lip_p.blend_mode = BlendMode::SourceAtop;
    if let Some(p) = pb.finish() {
        pm.stroke_path(&p, &lip_p, &stroke_style(0.38, true), ts, None);
    }
    let mut pb = PathBuilder::new();
    pb.move_to(33.5, -1.2);
    pb.quad_to(33.1, 0.0, 33.5, 1.2);
    let mut lip_hi = paint_solid(color_rgba(246, 222, 187, 0.36));
    lip_hi.blend_mode = BlendMode::SourceAtop;
    if let Some(p) = pb.finish() {
        pm.stroke_path(&p, &lip_hi, &stroke_style(0.32, true), ts, None);
    }

    // Dragon jaw, barbels, and rear fins (SourceOver)
    if dragon {
        let d_ink = if kind == FishKind::DragonSilver {
            color_rgba(42, 66, 67, 0.62)
        } else {
            color_rgba(55, 40, 29, 0.68)
        };
        let mut pb = PathBuilder::new();
        pb.move_to(29.6, -1.2);
        pb.quad_to(32.6, -2.4, 34.2, -1.7);
        pb.quad_to(32.8, -0.15, 30.1, 0.9);
        if let Some(p) = pb.finish() {
            pm.stroke_path(&p, &paint_solid(d_ink), &stroke_style(0.62, true), ts, None);
        }
        let fin_fill = match kind {
            FishKind::DragonSilver => color_rgba(177, 211, 211, 0.34),
            FishKind::DragonGold => color_rgba(205, 157, 64, 0.34),
            _ => color_rgba(166, 57, 43, 0.34),
        };
        let barb_c = if kind == FishKind::DragonGold {
            color_rgba(86, 55, 22, 0.78)
        } else {
            d_ink
        };
        for s in [-1.0f64, 1.0] {
            let mut pb = PathBuilder::new();
            pb.move_to(32.4, (s * 1.15) as f32);
            pb.quad_to(35.4, (s * 2.1) as f32, 38.1, (s * 3.65) as f32);
            pb.quad_to(39.1, (s * 4.25) as f32, 39.8, (s * 3.55) as f32);
            if let Some(p) = pb.finish() {
                pm.stroke_path(&p, &paint_solid(barb_c), &stroke_style(0.48, true), ts, None);
            }
            let dw = |xx: f64| half_width(xx, girth, FishShape::Dragon);
            let mut pb = PathBuilder::new();
            pb.move_to(-20.5, (s * (dw(-20.5) + 1.9)) as f32);
            pb.quad_to(-13.0, (s * (dw(-13.0) + 3.5)) as f32, -3.0, (s * (dw(-3.0) - 0.5)) as f32);
            pb.quad_to(-8.0, (s * (dw(-8.0) - 1.2)) as f32, -20.5, (s * (dw(-20.5) + 0.7)) as f32);
            pb.close();
            if let Some(p) = pb.finish() {
                pm.fill_path(&p, &paint_solid(fin_fill), FillRule::Winding, ts, None);
                pm.stroke_path(&p, &paint_solid(d_ink), &stroke_style(0.24, true), ts, None);
            }
        }
    }

    // Koi barbels + Eyes
    for s in [-1.0f64, 1.0] {
        if pal.is_starter_koi {
            let mut pb = PathBuilder::new();
            pb.move_to(32.5, (s * 1.9) as f32);
            pb.quad_to(33.8, (s * 2.4) as f32, 34.5, (s * 3.1) as f32);
            let c = if dark {
                color_rgba(135, 153, 137, 0.45)
            } else {
                color_rgba(210, 189, 148, 0.65)
            };
            if let Some(p) = pb.finish() {
                pm.stroke_path(&p, &paint_solid(c), &stroke_style(0.3, true), ts, None);
            }
        }
        let ex = form.eye_x as f32;
        let er = form.eye as f32;
        let big_eye = shape == FishShape::Comet;
        let ey = (s * (half_width(form.eye_x, girth, shape) - form.eye * if big_eye { 0.88 } else { 0.48 })) as f32;
        let iris_c = if metal {
            color_rgba(0xce, 0xad, 0x61, 1.0)
        } else if dark {
            color_rgba(0x8b, 0x9c, 0x7c, 1.0)
        } else {
            color_rgba(0xb8, 0xa3, 0x6a, 1.0)
        };
        let ring = paint_radial(
            ex + 0.2 * er,
            ey - 0.1 * er,
            ex,
            ey,
            er,
            vec![
                (0.0, if big_eye { color_rgba(0x10, 0x1b, 0x18, 1.0) } else { color_rgba(0x18, 0x25, 0x23, 1.0) }),
                (0.46, color_rgba(0x10, 0x1c, 0x1a, 1.0)),
                (0.6, iris_c),
                (0.8, color_rgba(0x6c, 0x74, 0x57, 1.0)),
                (1.0, color_rgba(51, 65, 50, 0.12)),
            ],
            BlendMode::SourceOver,
        );
        if let Some(ep) = ellipse_path(
            ex,
            ey,
            er,
            er * if big_eye { 1.0 } else { 0.82 },
            (s * if big_eye { 0.08 } else { 0.2 }) as f32,
        ) {
            pm.fill_path(&ep, &ring, FillRule::Winding, ts, None);
        }
        let mut pb = PathBuilder::new();
        pb.move_to(ex - er, ey - (s as f32) * 0.15 * er);
        pb.quad_to(ex, ey - (s as f32) * er, ex + er, ey - (s as f32) * 0.1 * er);
        if let Some(p) = pb.finish() {
            pm.stroke_path(
                &p,
                &paint_solid(color_rgba(ink_rgb.0, ink_rgb.1, ink_rgb.2, 0.32)),
                &stroke_style(if small { 0.16 } else { 0.25 }, true),
                ts,
                None,
            );
        }
        if let Some(cp) = circle_path(ex + 0.24 * er, ey - 0.22 * er, 0.19 * er) {
            pm.fill_path(&cp, &paint_solid(color_rgba(255, 250, 226, 0.85)), FillRule::Winding, ts, None);
        }
        if big_eye {
            if let Some(cp) = circle_path(ex - 0.3 * er, ey + 0.3 * er, 0.1 * er) {
                pm.fill_path(&cp, &paint_solid(color_rgba(255, 250, 226, 0.55)), FillRule::Winding, ts, None);
            }
        }
    }

    Sprite::from_pixmap(pm, ppu as f32, 0.5, 0.5)
}

pub fn fish_sprite(f: &Fish, ppu: f64) -> Sprite {
    render_fish_sprite(f.palette, f.seed, &f.marks, ppu)
}

pub fn fin_sprite(ppu: f64, motoguro: bool, style: FinStyle) -> Sprite {
    let mut pm = make_pixmap(21.0 * ppu, 14.0 * ppu);
    let ts = Transform::from_translate(1.0, 7.0).post_scale(ppu as f32, ppu as f32);
    let mut pb = PathBuilder::new();
    match style {
        FinStyle::Round => {
            pb.move_to(0.0, -1.5);
            pb.cubic_to(4.5, -4.7, 12.6, -6.5, 18.2, -3.3);
            pb.cubic_to(20.2, -1.8, 19.4, 2.1, 15.4, 4.8);
            pb.cubic_to(10.2, 7.1, 4.4, 3.7, 0.0, 1.5);
        }
        FinStyle::Long => {
            pb.move_to(0.0, -1.1);
            pb.cubic_to(5.0, -2.9, 13.8, -3.7, 20.0, -1.4);
            pb.cubic_to(19.4, 0.2, 16.2, 3.3, 11.6, 4.1);
            pb.cubic_to(6.2, 4.2, 2.8, 2.2, 0.0, 1.1);
        }
        FinStyle::Small => {
            pb.move_to(0.0, -0.9);
            pb.cubic_to(3.4, -2.5, 9.2, -3.2, 14.3, -1.7);
            pb.cubic_to(15.3, -0.6, 14.1, 1.5, 10.8, 2.6);
            pb.cubic_to(6.1, 3.1, 2.7, 1.7, 0.0, 0.9);
        }
        FinStyle::Pointed => {
            pb.move_to(0.0, -1.1);
            pb.cubic_to(4.8, -2.6, 13.2, -2.4, 20.0, -0.4);
            pb.cubic_to(16.4, 1.9, 12.4, 3.2, 7.4, 2.6);
            pb.cubic_to(3.8, 2.1, 1.5, 1.4, 0.0, 1.1);
        }
        FinStyle::Dragon => {
            pb.move_to(0.0, -0.9);
            pb.cubic_to(5.8, -3.5, 14.9, -4.2, 20.2, -2.2);
            pb.cubic_to(18.1, 0.7, 14.6, 3.5, 9.3, 4.2);
            pb.cubic_to(4.8, 3.6, 2.0, 1.5, 0.0, 0.9);
        }
        FinStyle::Koi => {
            pb.move_to(0.0, -1.4);
            pb.cubic_to(5.0, -3.9, 13.3, -6.2, 17.9, -3.9);
            pb.cubic_to(19.8, -2.8, 18.3, 1.0, 15.0, 3.9);
            pb.cubic_to(11.4, 6.4, 5.2, 3.3, 0.0, 1.4);
        }
    }
    pb.close();
    let path = pb.finish().expect("fin path");
    let grad = paint_linear(
        0.0,
        0.0,
        19.0,
        0.0,
        vec![
            (0.0, color_rgba(255, 255, 255, 0.83)),
            (0.5, color_rgba(255, 255, 255, 0.52)),
            (1.0, color_rgba(255, 255, 255, 0.23)),
        ],
        BlendMode::SourceOver,
    );
    pm.fill_path(&path, &grad, FillRule::Winding, ts, None);

    let clip = clip_mask_from_path(pm.width(), pm.height(), &path, ts);
    if motoguro {
        let m = paint_linear(
            0.0,
            0.0,
            11.0,
            0.0,
            vec![
                (0.0, color_rgba(24, 32, 31, 0.95)),
                (0.55, color_rgba(24, 32, 31, 0.8)),
                (1.0, color_rgba(24, 32, 31, 0.0)),
            ],
            BlendMode::SourceOver,
        );
        if let Some(rp) = rect_path(0.0, -8.0, 12.0, 16.0) {
            pm.fill_path(&rp, &m, FillRule::Winding, ts, clip.as_ref());
        }
    }
    let mut cut_p = paint_solid(color_rgba(0, 0, 0, 0.13));
    cut_p.blend_mode = BlendMode::DestinationOut;
    let cut_st = stroke_style(0.45, false);
    for k in 0..11 {
        let a = -0.42 + k as f32 * 0.084 + 0.042;
        let mut r = PathBuilder::new();
        r.move_to(0.5, 0.0);
        r.quad_to(9.0, a.sin() * 6.0, a.cos() * 20.0, a.sin() * 15.0);
        if let Some(p) = r.finish() {
            pm.stroke_path(&p, &cut_p, &cut_st, ts, clip.as_ref());
        }
    }
    let ray_st = stroke_style(0.2, false);
    for k in 0..12 {
        let a = -0.42 + k as f32 * 0.084;
        let mut r = PathBuilder::new();
        r.move_to(0.5, 0.0);
        r.quad_to(9.0, a.sin() * 6.0, a.cos() * 20.0, a.sin() * 15.0);
        let alpha = if motoguro && k % 2 != 0 { 0.19 } else { 0.26 };
        if let Some(p) = r.finish() {
            pm.stroke_path(&p, &paint_solid(color_rgba(255, 255, 255, alpha)), &ray_st, ts, clip.as_ref());
        }
    }
    pm.stroke_path(&path, &paint_solid(color_rgba(255, 255, 255, 0.22)), &stroke_style(0.3, false), ts, None);
    Sprite::from_pixmap(pm, ppu as f32, 1.0 / 21.0, 0.5)
}
