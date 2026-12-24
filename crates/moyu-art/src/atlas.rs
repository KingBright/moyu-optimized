use crate::creatures::DrifterDef;
use crate::fish::FISH_PPU;
use crate::noise::{
    Sprite, TAU, clip_mask_from_path, color_rgba, ellipse_path, paint_solid, rect_path, smooth,
    stroke_style,
};
use moyu_core::{BODY_HALF, BODY_WIDTH, DESIGN_H, DESIGN_W, LcgRng, Season, pond_map};
use std::collections::HashMap;
use tiny_skia::{BlendMode, FillRule, PathBuilder, Pixmap, Transform};

pub const ATLAS_SIZE: u32 = 2048;
pub const CELL_W: u32 = 336; // round(96 * 3.5)
pub const CELL_H: u32 = 98; // round(28 * 3.5)
pub const CELL_COLS: u32 = 6;
pub const CELL_PITCH_X: u32 = 340;
pub const CELL_PITCH_Y: u32 = CELL_H + 4; // 102
pub const MISC_Y: u32 = CELL_PITCH_Y * 11 + 8; // 1130
pub const MAX_FISH: usize = 66;

#[inline]
pub fn cell_origin(cell: usize) -> (u32, u32) {
    let i = cell as u32;
    ((i % CELL_COLS) * CELL_PITCH_X + 2, (i / CELL_COLS) * CELL_PITCH_Y + 2)
}

#[derive(Debug, Clone, Copy)]
pub struct PackedSprite {
    pub x: u32,
    pub y: u32,
    pub w: u32,
    pub h: u32,
    pub ppu: f32,
    pub px: f32,
    pub py: f32,
    pub u0: f32,
    pub v0: f32,
    pub u1: f32,
    pub v1: f32,
}

pub struct SpriteAtlas {
    /// Premultiplied RGBA8 pixels (`2048 * 2048 * 4`).
    pub data: Vec<u8>,
    pub rects: HashMap<String, PackedSprite>,
}

impl SpriteAtlas {
    pub fn pack(sprites: &HashMap<String, Sprite>) -> Self {
        let mut entries: Vec<(&String, &Sprite)> = sprites.iter().collect();
        entries.sort_by(|a, b| b.1.height.cmp(&a.1.height).then_with(|| a.0.cmp(b.0)));

        let mut data = vec![0u8; (ATLAS_SIZE * ATLAS_SIZE * 4) as usize];
        let mut rects = HashMap::with_capacity(entries.len());
        let mut x = 4u32;
        let mut y = MISC_Y;
        let mut shelf = 0u32;

        for (name, sp) in entries {
            let w = sp.width;
            let h = sp.height;
            if x + w + 4 > ATLAS_SIZE {
                x = 4;
                y += shelf + 8;
                shelf = 0;
            }
            if y + h + 4 > ATLAS_SIZE {
                // Skip if overflow (should never happen with current sprites)
                continue;
            }
            blit_premul(&mut data, ATLAS_SIZE, x, y, &sp.data, w, h);
            let af = ATLAS_SIZE as f32;
            rects.insert(
                name.clone(),
                PackedSprite {
                    x,
                    y,
                    w,
                    h,
                    ppu: sp.ppu,
                    px: sp.px,
                    py: sp.py,
                    u0: x as f32 / af,
                    v0: y as f32 / af,
                    u1: (x + w) as f32 / af,
                    v1: (y + h) as f32 / af,
                },
            );
            x += w + 8;
            shelf = shelf.max(h);
        }

        let _ = (BODY_WIDTH, BODY_HALF, FISH_PPU);
        Self { data, rects }
    }

    pub fn set_fish(&mut self, cell: usize, sprite: &Sprite) -> Option<(u32, u32, u32, u32)> {
        if cell >= MAX_FISH {
            return None;
        }
        let (ox, oy) = cell_origin(cell);
        // Clear cell first
        for row in 0..CELL_H {
            let start = (((oy + row) * ATLAS_SIZE + ox) * 4) as usize;
            let end = start + (CELL_W * 4) as usize;
            self.data[start..end].fill(0);
        }
        let cw = sprite.width.min(CELL_W);
        let ch = sprite.height.min(CELL_H);
        blit_premul(&mut self.data, ATLAS_SIZE, ox, oy, &sprite.data, cw, ch);
        Some((ox, oy, CELL_W, CELL_H))
    }
}

fn blit_premul(dst: &mut [u8], dst_w: u32, ox: u32, oy: u32, src: &[u8], w: u32, h: u32) {
    let row_bytes = (w * 4) as usize;
    for row in 0..h {
        let di = (((oy + row) * dst_w + ox) * 4) as usize;
        let si = (row * w * 4) as usize;
        dst[di..di + row_bytes].copy_from_slice(&src[si..si + row_bytes]);
    }
}

/// Floater definition matching `scene.js::FLOATERS` / `seasonalFloaters`.
#[derive(Debug, Clone, Copy)]
pub struct FloaterDef {
    pub x: f64,
    pub y: f64,
    pub rx: f64,
    pub ry: f64,
    pub kind: char,
    pub rot: f64,
}

pub fn seasonal_floaters(season: Season, drifters: &[DrifterDef]) -> Vec<FloaterDef> {
    let raw: &[(f64, f64, f64, char, f64)] = match season {
        Season::Spring => &[
            (110.0, 365.0, 124.0, 'r', 122.0),
            (981.0, 94.0, 97.0, 'r', 91.0),
            (1259.0, 106.0, 106.0, 'r', 104.0),
            (1638.0, 812.0, 92.0, 'r', 63.0),
            (1008.0, 1041.0, 66.0, 'r', 54.0),
            (1128.0, 225.0, 34.0, 'f', 26.0),
            (1409.0, 108.0, 35.0, 'f', 39.0),
            (1186.0, 558.0, 14.0, 'f', 11.0),
            (1628.0, 572.0, 15.0, 'f', 10.0),
            (1719.0, 585.0, 14.0, 'f', 11.0),
        ],
        Season::Summer => &[
            (100.0, 360.0, 107.0, 'r', 122.0),
            (983.0, 96.0, 95.0, 'r', 105.0),
            (1261.0, 107.0, 92.0, 'r', 116.0),
            (1665.0, 718.0, 115.0, 'r', 75.0),
            (1056.0, 1135.0, 84.0, 'r', 60.0),
        ],
        Season::Autumn => &[
            (135.0, 338.0, 116.0, 'r', 101.0),
            (981.0, 107.0, 103.0, 'r', 103.0),
            (1263.0, 110.0, 94.0, 'r', 112.0),
            (1562.0, 752.0, 126.0, 'r', 74.0),
            (1123.0, 1133.0, 74.0, 'r', 43.0),
        ],
        Season::Winter => &[
            (98.0, 318.0, 102.0, 'r', 109.0),
            (981.0, 105.0, 96.0, 'r', 105.0),
            (1253.0, 105.0, 92.0, 'r', 114.0),
            (1596.0, 712.0, 138.0, 'r', 102.0),
            (1123.0, 1135.0, 93.0, 'r', 58.0),
        ],
    };
    raw.iter()
        .map(|&(x, y, rx, kind, ry)| FloaterDef {
            x: x * 1.25,
            y: y * 1.25,
            rx: rx * 1.25,
            ry: ry * 1.25,
            kind,
            rot: 0.0,
        })
        .filter(|f| {
            f.kind != 'f'
                || f.rx > 25.0
                || !drifters
                    .iter()
                    .any(|d| (d.ix - f.x).hypot(d.iy - f.y) < (d.w.max(d.h) as f64))
        })
        .collect()
}

fn canopy_outline(season: Season) -> &'static [[f64; 2]] {
    match season {
        Season::Spring => &[
            [0.64, 0.0], [1.0, 0.0], [1.0, 0.61], [0.92, 0.61], [0.82, 0.55], [0.82, 0.43],
            [0.85, 0.33], [0.73, 0.25], [0.68, 0.18],
        ],
        Season::Summer => &[
            [0.64, 0.0], [1.0, 0.0], [1.0, 0.57], [0.94, 0.57], [0.83, 0.45], [0.82, 0.3],
            [0.72, 0.25], [0.68, 0.17],
        ],
        Season::Autumn => &[
            [0.64, 0.0], [1.0, 0.0], [1.0, 0.61], [0.93, 0.61], [0.83, 0.48], [0.82, 0.33],
            [0.73, 0.25], [0.68, 0.18],
        ],
        Season::Winter => &[
            [0.64, 0.0], [1.0, 0.0], [1.0, 0.49], [0.94, 0.49], [0.86, 0.32], [0.74, 0.25],
            [0.68, 0.18],
        ],
    }
}

fn canopy_alpha(r: f64, g: f64, b: f64, season: Season) -> f64 {
    let winter = season == Season::Winter;
    let autumn = season == Season::Autumn;
    let warm = r - (g + b) * 0.5;
    let petals = smooth(
        if winter { -58.0 } else if autumn { -20.0 } else { -50.0 },
        if winter { -38.0 } else if autumn { -4.0 } else { -32.0 },
        warm,
    ) * smooth(
        if winter { -60.0 } else if autumn { -30.0 } else { -54.0 },
        if winter { -38.0 } else if autumn { -10.0 } else { -30.0 },
        r - g,
    );
    let leaves = smooth(4.0, 18.0, r - b) * smooth(18.0, 38.0, g - b) * (1.0 - smooth(135.0, 175.0, g));
    petals.max(leaves) * smooth(65.0, 90.0, r.max(g).max(b))
}

const WATER_RISE: f64 = 16.0;

/// Build the shoreline + rock + floater + overhanging canopy mask (`floatMask` in `scene.js`).
/// Returns `(width, height, premultiplied RGBA8)` where R = dry/above-water, G = shadow, B = wet contact line.
pub fn build_float_mask(
    bed_rgba: &[u8],
    bed_w: u32,
    bed_h: u32,
    season: Season,
    drifters: &[DrifterDef],
) -> (u32, u32, Vec<u8>) {
    let map = pond_map(season);
    let defs = seasonal_floaters(season, drifters);
    let k = (map.width / bed_w as f64).min(0.5);
    let cw = (bed_w as f64 * k).round().max(1.0) as u32;
    let ch = (bed_h as f64 * k).round().max(1.0) as u32;
    let kx = cw as f64 / DESIGN_W;
    let ky = ch as f64 / DESIGN_H;

    let mut pm = Pixmap::new(cw, ch).expect("floatMask pixmap");
    // Fill entire rect with red (dry bank)
    if let Some(rp) = rect_path(0.0, 0.0, cw as f32, ch as f32) {
        pm.fill_path(&rp, &paint_solid(color_rgba(255, 0, 0, 1.0)), FillRule::Winding, Transform::identity(), None);
    }
    // Cut out water polygon + WATER_RISE outward stroke
    let build_poly = |pts: &[[f64; 2]]| -> Option<tiny_skia::Path> {
        let mut pb = PathBuilder::new();
        for (i, &[u, v]) in pts.iter().enumerate() {
            let x = (u * cw as f64) as f32;
            let y = (v * ch as f64) as f32;
            if i == 0 {
                pb.move_to(x, y);
            } else {
                pb.line_to(x, y);
            }
        }
        pb.close();
        pb.finish()
    };
    if let Some(wp) = build_poly(&map.water) {
        let mut clear_p = paint_solid(color_rgba(255, 0, 0, 1.0));
        clear_p.blend_mode = BlendMode::DestinationOut;
        pm.fill_path(&wp, &clear_p, FillRule::Winding, Transform::identity(), None);
        pm.stroke_path(
            &wp,
            &clear_p,
            &stroke_style((WATER_RISE * 2.0 * kx) as f32, true),
            Transform::identity(),
            None,
        );
    }
    // Emergent rocks
    let red_p = paint_solid(color_rgba(255, 0, 0, 1.0));
    for rock in &map.rocks {
        if let Some(rp) = build_poly(rock) {
            pm.fill_path(&rp, &red_p, FillRule::Winding, Transform::identity(), None);
        }
    }
    // Non-rock floaters (flowers, buds, leaves)
    for f in &defs {
        if f.kind == 'r' {
            continue;
        }
        let grow = match f.kind {
            'f' | 'b' => 1.1,
            'l' => 1.02,
            _ => 1.0,
        };
        let stalk = f.kind == 'b' || (f.kind == 'f' && f.rx > 25.0);
        let col = if stalk {
            color_rgba(255, 255, 0, 1.0)
        } else {
            color_rgba(255, 255, 255, 1.0)
        };
        if let Some(ep) = ellipse_path(
            (f.x * kx) as f32,
            (f.y * ky) as f32,
            (f.rx * grow * kx) as f32,
            (f.ry * grow * ky) as f32,
            f.rot as f32,
        ) {
            pm.fill_path(&ep, &paint_solid(col), FillRule::Winding, Transform::identity(), None);
        }
    }

    // Overhanging canopy corner extracted from the 4K bed painting
    let outline = canopy_outline(season);
    if let Some(cp) = build_poly(outline) {
        if let Some(clip) = clip_mask_from_path(cw, ch, &cp, Transform::identity()) {
            let min_u = outline.iter().map(|p| p[0]).fold(1.0f64, f64::min);
            let max_v = outline.iter().map(|p| p[1]).fold(0.0f64, f64::max);
            let x0 = ((min_u * cw as f64).floor() as i32 - 1).max(0) as u32;
            let y1 = ((max_v * ch as f64).ceil() as u32 + 1).min(ch);
            let dst = pm.data_mut();
            let clip_data = clip.data();
            for y in 0..y1 {
                let sy = ((y as f64 + 0.5) / ch as f64 * bed_h as f64).floor().clamp(0.0, (bed_h - 1) as f64) as u32;
                for x in x0..cw {
                    let mask_v = clip_data[(y * cw + x) as usize] as f64 / 255.0;
                    if mask_v <= 0.0 {
                        continue;
                    }
                    let sx = ((x as f64 + 0.5) / cw as f64 * bed_w as f64).floor().clamp(0.0, (bed_w - 1) as f64) as u32;
                    let si = ((sy * bed_w + sx) * 4) as usize;
                    let ca = canopy_alpha(
                        bed_rgba[si] as f64,
                        bed_rgba[si + 1] as f64,
                        bed_rgba[si + 2] as f64,
                        season,
                    ) * mask_v;
                    if ca <= 0.0 {
                        continue;
                    }
                    let di = ((y * cw + x) * 4) as usize;
                    // SourceOver of premultiplied (255*ca, 0, 0, 255*ca)
                    let inv = 1.0 - ca;
                    let dr = (255.0 * ca + dst[di] as f64 * inv).round().clamp(0.0, 255.0) as u8;
                    let dg = (dst[di + 1] as f64 * inv).round().clamp(0.0, 255.0) as u8;
                    let db = (dst[di + 2] as f64 * inv).round().clamp(0.0, 255.0) as u8;
                    let da = (255.0 * ca + dst[di + 3] as f64 * inv).round().clamp(0.0, 255.0) as u8;
                    dst[di] = dr;
                    dst[di + 1] = dg;
                    dst[di + 2] = db;
                    dst[di + 3] = da;
                }
            }
        }
    }

    (cw, ch, pm.take())
}

/// 4-channel tileable value noise matching `gl.js::noiseData(256)` (un-premultiplied RGBA8).
pub fn build_noise_texture(size: usize, seed: u32) -> Vec<u8> {
    let mut rng = LcgRng::new(seed);
    let mut d = vec![0u8; size * size * 4];
    for ch in 0..4 {
        let grid = 8usize << (ch & 1);
        let mut lat = vec![0.0f32; grid * grid];
        for v in &mut lat {
            *v = rng.next_f64() as f32;
        }
        for y in 0..size {
            for x in 0..size {
                let mut v = 0.0f64;
                let mut amp = 0.5;
                let mut tot = 0.0;
                for o in 0..3 {
                    let g = grid << o;
                    let fx = (x as f64) / (size as f64) * (g as f64);
                    let fy = (y as f64) / (size as f64) * (g as f64);
                    let ix = fx.floor() as usize;
                    let iy = fy.floor() as usize;
                    let tx = fx - ix as f64;
                    let ty = fy - iy as f64;
                    let at = |a: usize, b: usize| -> f64 {
                        lat[((a % g) * 7 + (b % g) * 13 + o * 31) % lat.len()] as f64
                    };
                    let sx = tx * tx * (3.0 - 2.0 * tx);
                    let sy = ty * ty * (3.0 - 2.0 * ty);
                    let a = at(ix, iy);
                    let b = at(ix + 1, iy);
                    let c = at(ix, iy + 1);
                    let e = at(ix + 1, iy + 1);
                    v += amp * (a + (b - a) * sx + (c - a) * sy + (a - b - c + e) * sx * sy);
                    tot += amp;
                    amp *= 0.5;
                }
                d[(y * size + x) * 4 + ch] = ((v / tot) * 255.0).clamp(0.0, 255.0) as u8;
            }
        }
    }
    d
}

/// Tileable wave-slope map matching `gl.js::waveData(256)` (un-premultiplied RGBA8).
pub fn build_wave_texture(size: usize, seed: u32) -> Vec<u8> {
    let mut rng = LcgRng::new(seed);
    let mut waves = Vec::new();
    for _ in 0..26 {
        let a = rng.angle();
        let k = 2.0 + rng.next_f64() * 10.0;
        let kx = (a.cos() * k).round() as i32;
        let ky = (a.sin() * k).round() as i32;
        if kx == 0 && ky == 0 {
            continue;
        }
        let amp = 1.0 / (kx as f64).hypot(ky as f64).powf(1.25);
        let phase = rng.angle();
        let slopes: Vec<f64> = (0..size)
            .map(|i| ((i as f64) / (size as f64) * TAU + phase).cos() * amp)
            .collect();
        waves.push((kx, ky, slopes));
    }
    let mask = (size - 1) as i32;
    let mut gx = vec![0.0f32; size * size];
    let mut gy = vec![0.0f32; size * size];
    let mut max_v = 1e-6f64;
    for y in 0..size {
        for x in 0..size {
            let mut dx = 0.0;
            let mut dy = 0.0;
            for (kx, ky, slopes) in &waves {
                let ph = ((kx * x as i32 + ky * y as i32) & mask) as usize;
                let c = slopes[ph];
                dx += c * (*kx as f64);
                dy += c * (*ky as f64);
            }
            let i = y * size + x;
            gx[i] = dx as f32;
            gy[i] = dy as f32;
            max_v = max_v.max(dx.abs()).max(dy.abs());
        }
    }
    let mut d = vec![0u8; size * size * 4];
    for i in 0..(size * size) {
        d[i * 4] = (127.5 + gx[i] as f64 / max_v * 127.0).clamp(0.0, 255.0) as u8;
        d[i * 4 + 1] = (127.5 + gy[i] as f64 / max_v * 127.0).clamp(0.0, 255.0) as u8;
        d[i * 4 + 2] = 0;
        d[i * 4 + 3] = 255;
    }
    d
}
