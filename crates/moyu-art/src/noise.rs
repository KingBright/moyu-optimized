use moyu_core::{LcgRng, parse_hex_rgb};
use tiny_skia::{
    BlendMode, Color, ColorU8, FillRule, GradientStop, LineCap, LineJoin, LinearGradient, Mask,
    Paint, Path, PathBuilder, Pixmap, Point, RadialGradient, Rect, SpreadMode, Stroke, Transform,
};

pub const TAU: f64 = std::f64::consts::TAU;

#[inline]
pub fn clamp01(v: f64) -> f64 {
    if v < 0.0 {
        0.0
    } else if v > 1.0 {
        1.0
    } else {
        v
    }
}

#[inline]
pub fn smooth(a: f64, b: f64, v: f64) -> f64 {
    let t = clamp01((v - a) / (b - a));
    t * t * (3.0 - 2.0 * t)
}

#[inline]
pub fn mix(a: f64, b: f64, t: f64) -> f64 {
    a + (b - a) * t
}

#[inline]
pub fn hash(n: f64) -> f64 {
    let v = (n * 127.1 + 311.7).sin() * 43758.5453;
    v - v.floor()
}

#[derive(Debug, Clone)]
pub struct ValueNoise {
    perm: [u8; 512],
    vals: [f32; 256],
}

impl ValueNoise {
    pub fn new(seed: u32) -> Self {
        let mut r = LcgRng::new(seed.wrapping_mul(7919).wrapping_add(17));
        let mut perm = [0u8; 512];
        let mut vals = [0.0f32; 256];
        for i in 0..256 {
            perm[i] = i as u8;
            vals[i] = r.next_f64() as f32;
        }
        for i in (1..=255).rev() {
            let j = (r.next_f64() * (i + 1) as f64).floor() as usize;
            perm.swap(i, j);
        }
        for i in 0..256 {
            perm[i + 256] = perm[i];
        }
        Self { perm, vals }
    }

    #[inline]
    pub fn sample(&self, x: f64, y: f64) -> f64 {
        let xi = x.floor();
        let yi = y.floor();
        let xf = x - xi;
        let yf = y - yi;
        let u = xf * xf * (3.0 - 2.0 * xf);
        let v = yf * yf * (3.0 - 2.0 * yf);
        let x0 = (xi as i32 & 255) as usize;
        let y0 = (yi as i32 & 255) as usize;
        let px0 = self.perm[x0] as usize;
        let px1 = self.perm[x0 + 1] as usize;
        let a = self.vals[self.perm[px0 + y0] as usize] as f64;
        let b = self.vals[self.perm[px1 + y0] as usize] as f64;
        let c = self.vals[self.perm[px0 + y0 + 1] as usize] as f64;
        let d = self.vals[self.perm[px1 + y0 + 1] as usize] as f64;
        a + (b - a) * u + (c - a) * v + (a - b - c + d) * u * v
    }

    #[inline]
    pub fn fbm(&self, x: f64, y: f64, oct: usize) -> f64 {
        let mut s = 0.0;
        let mut a = 0.5;
        let mut f = 1.0;
        let mut t = 0.0;
        for i in 0..oct {
            let fi = i as f64;
            s += a * self.sample(x * f + fi * 17.3, y * f - fi * 9.1);
            t += a;
            a *= 0.5;
            f *= 2.03;
        }
        s / t
    }
}

/// Premultiplied RGBA8 sprite ready for atlas packing and GPU upload.
#[derive(Debug, Clone)]
pub struct Sprite {
    pub width: u32,
    pub height: u32,
    /// Premultiplied RGBA8 pixels (`width * height * 4`).
    pub data: Vec<u8>,
    pub ppu: f32,
    pub px: f32,
    pub py: f32,
}

impl Sprite {
    pub fn from_pixmap(pm: Pixmap, ppu: f32, px: f32, py: f32) -> Self {
        Self {
            width: pm.width(),
            height: pm.height(),
            data: pm.take(),
            ppu,
            px,
            py,
        }
    }

    pub fn from_straight_rgba(width: u32, height: u32, straight: &[u8], ppu: f32, px: f32, py: f32) -> Self {
        let mut data = vec![0u8; straight.len()];
        for (dst, src) in data.chunks_exact_mut(4).zip(straight.chunks_exact(4)) {
            let a = src[3] as u32;
            dst[0] = ((src[0] as u32 * a + 127) / 255) as u8;
            dst[1] = ((src[1] as u32 * a + 127) / 255) as u8;
            dst[2] = ((src[2] as u32 * a + 127) / 255) as u8;
            dst[3] = src[3];
        }
        Self {
            width,
            height,
            data,
            ppu,
            px,
            py,
        }
    }
}

pub fn make_pixmap(w: f64, h: f64) -> Pixmap {
    let wi = (w.ceil() as u32).max(1);
    let hi = (h.ceil() as u32).max(1);
    Pixmap::new(wi, hi).expect("pixmap allocation")
}

pub fn color_hex(hex: &str, alpha: f32) -> Color {
    let [r, g, b] = parse_hex_rgb(hex);
    Color::from_rgba(r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0, alpha).unwrap_or(Color::WHITE)
}

pub fn color_rgba(r: u8, g: u8, b: u8, a: f32) -> Color {
    Color::from_rgba(r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0, a.clamp(0.0, 1.0))
        .unwrap_or(Color::TRANSPARENT)
}

pub fn paint_solid(c: Color) -> Paint<'static> {
    let mut p = Paint::default();
    p.set_color(c);
    p.anti_alias = true;
    p
}

pub fn paint_linear(
    x0: f32,
    y0: f32,
    x1: f32,
    y1: f32,
    stops: Vec<(f32, Color)>,
    blend: BlendMode,
) -> Paint<'static> {
    let g_stops: Vec<GradientStop> = stops
        .into_iter()
        .map(|(pos, col)| GradientStop::new(pos, col))
        .collect();
    let mut p = Paint::default();
    p.anti_alias = true;
    p.blend_mode = blend;
    if let Some(sh) = LinearGradient::new(
        Point::from_xy(x0, y0),
        Point::from_xy(x1, y1),
        g_stops,
        SpreadMode::Pad,
        Transform::identity(),
    ) {
        p.shader = sh;
    }
    p
}

pub fn paint_radial(
    fx: f32,
    fy: f32,
    cx: f32,
    cy: f32,
    r: f32,
    stops: Vec<(f32, Color)>,
    blend: BlendMode,
) -> Paint<'static> {
    let g_stops: Vec<GradientStop> = stops
        .into_iter()
        .map(|(pos, col)| GradientStop::new(pos, col))
        .collect();
    let mut p = Paint::default();
    p.anti_alias = true;
    p.blend_mode = blend;
    if let Some(sh) = RadialGradient::new(
        Point::from_xy(fx, fy),
        Point::from_xy(cx, cy),
        r.max(0.001),
        g_stops,
        SpreadMode::Pad,
        Transform::identity(),
    ) {
        p.shader = sh;
    }
    p
}

pub fn stroke_style(width: f32, round: bool) -> Stroke {
    Stroke {
        width,
        line_cap: if round { LineCap::Round } else { LineCap::Butt },
        line_join: if round { LineJoin::Round } else { LineJoin::Miter },
        ..Stroke::default()
    }
}

pub fn ellipse_path(cx: f32, cy: f32, rx: f32, ry: f32, rot_rad: f32) -> Option<Path> {
    let rect = Rect::from_xywh(-rx, -ry, rx * 2.0, ry * 2.0)?;
    let p = PathBuilder::from_oval(rect)?;
    let ts = Transform::from_rotate(rot_rad.to_degrees()).post_translate(cx, cy);
    p.transform(ts)
}

pub fn circle_path(cx: f32, cy: f32, r: f32) -> Option<Path> {
    PathBuilder::from_circle(cx, cy, r)
}

pub fn rect_path(x: f32, y: f32, w: f32, h: f32) -> Option<Path> {
    Rect::from_xywh(x, y, w, h).map(PathBuilder::from_rect)
}

pub fn clip_mask_from_path(w: u32, h: u32, path: &Path, ts: Transform) -> Option<Mask> {
    let mut mask = Mask::new(w, h)?;
    mask.fill_path(path, FillRule::Winding, true, ts);
    Some(mask)
}

/// Fast separable box blur (3 passes approximates Gaussian blur) on premultiplied RGBA8 buffer.
pub fn blur_premul_rgba(src: &[u8], w: usize, h: usize, radius: f32) -> Vec<u8> {
    let r = radius.round().max(1.0) as i32;
    let mut a = src.to_vec();
    let mut b = vec![0u8; src.len()];
    for _ in 0..3 {
        // Horizontal
        for y in 0..h {
            let row = y * w * 4;
            for x in 0..w {
                let mut sum = [0u32; 4];
                let mut cnt = 0u32;
                let x0 = (x as i32 - r).max(0) as usize;
                let x1 = (x as i32 + r).min(w as i32 - 1) as usize;
                for xx in x0..=x1 {
                    let i = row + xx * 4;
                    sum[0] += a[i] as u32;
                    sum[1] += a[i + 1] as u32;
                    sum[2] += a[i + 2] as u32;
                    sum[3] += a[i + 3] as u32;
                    cnt += 1;
                }
                let o = row + x * 4;
                b[o] = (sum[0] / cnt) as u8;
                b[o + 1] = (sum[1] / cnt) as u8;
                b[o + 2] = (sum[2] / cnt) as u8;
                b[o + 3] = (sum[3] / cnt) as u8;
            }
        }
        // Vertical
        for y in 0..h {
            let y0 = (y as i32 - r).max(0) as usize;
            let y1 = (y as i32 + r).min(h as i32 - 1) as usize;
            for x in 0..w {
                let mut sum = [0u32; 4];
                let mut cnt = 0u32;
                for yy in y0..=y1 {
                    let i = (yy * w + x) * 4;
                    sum[0] += b[i] as u32;
                    sum[1] += b[i + 1] as u32;
                    sum[2] += b[i + 2] as u32;
                    sum[3] += b[i + 3] as u32;
                    cnt += 1;
                }
                let o = (y * w + x) * 4;
                a[o] = (sum[0] / cnt) as u8;
                a[o + 1] = (sum[1] / cnt) as u8;
                a[o + 2] = (sum[2] / cnt) as u8;
                a[o + 3] = (sum[3] / cnt) as u8;
            }
        }
    }
    a
}

#[inline]
pub fn premul_u8(r: f64, g: f64, b: f64, a_01: f64) -> [u8; 4] {
    let a = clamp01(a_01);
    let au = (a * 255.0).round().clamp(0.0, 255.0) as u8;
    let ru = (r.clamp(0.0, 255.0) * a).round().clamp(0.0, au as f64) as u8;
    let gu = (g.clamp(0.0, 255.0) * a).round().clamp(0.0, au as f64) as u8;
    let bu = (b.clamp(0.0, 255.0) * a).round().clamp(0.0, au as f64) as u8;
    [ru, gu, bu, au]
}

pub fn pixmap_from_premul(w: u32, h: u32, data: Vec<u8>) -> Pixmap {
    let mut pm = Pixmap::new(w, h).expect("pixmap");
    let dst = pm.pixels_mut();
    for (p, chunk) in dst.iter_mut().zip(data.chunks_exact(4)) {
        // Ensure valid premul invariant for tiny-skia
        let a = chunk[3];
        let r = chunk[0].min(a);
        let g = chunk[1].min(a);
        let b = chunk[2].min(a);
        *p = ColorU8::from_rgba(r, g, b, a).premultiply();
        // Wait: ColorU8::from_rgba treats bytes as straight and premultiplies!
        // Instead write directly to pm.data_mut().
    }
    pm.data_mut().copy_from_slice(&data);
    // Clamp RGB <= A for tiny-skia safety
    for chunk in pm.data_mut().chunks_exact_mut(4) {
        let a = chunk[3];
        chunk[0] = chunk[0].min(a);
        chunk[1] = chunk[1].min(a);
        chunk[2] = chunk[2].min(a);
    }
    pm
}
