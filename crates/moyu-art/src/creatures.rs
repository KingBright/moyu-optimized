use crate::fish::fin_sprite;
use crate::noise::{
    Sprite, TAU, ValueNoise, blur_premul_rgba, circle_path, clamp01, clip_mask_from_path, color_hex,
    color_rgba, ellipse_path, hash, make_pixmap, mix, paint_linear, paint_radial, paint_solid,
    pixmap_from_premul, premul_u8, rect_path, smooth, stroke_style,
};
use moyu_core::{FinStyle, LcgRng, TURTLE_SPECIES, TurtleSpecies, parse_hex_rgb};
use serde::Deserialize;
use std::collections::HashMap;
use tiny_skia::{BlendMode, FillRule, Mask, Path, PathBuilder, Pixmap, Transform};

const TURTLE_VERTEBRALS: [f64; 6] = [20.1, 12.4, 4.2, -4.3, -12.6, -20.1];
const TURTLE_PLEURALS: [f64; 5] = [20.0, 9.0, -1.3, -11.2, -21.0];

pub fn turtle_shell_half_width(x: f64, variant: usize) -> f64 {
    let t = &TURTLE_SPECIES[variant.min(TURTLE_SPECIES.len() - 1)];
    let u = x / 22.0;
    if u.abs() >= 1.0 {
        return 0.0;
    }
    17.6 * t.shell_width * (1.0 - u * u).powf(0.48) * (1.0 - t.shell_rear * u)
}

fn shell_sprite(v: usize, ppu: f64) -> Sprite {
    let t = &TURTLE_SPECIES[v];
    let w_u = 50.0;
    let h_u = 42.0;
    let cw = (w_u * ppu).ceil() as usize;
    let ch = (h_u * ppu).ceil() as usize;
    let mut data = vec![0u8; cw * ch * 4];
    let n = ValueNoise::new((v as u32) * 31 + 5);
    let base_u = parse_hex_rgb(t.shell);
    let light_u = parse_hex_rgb(t.light);
    let seam_u = parse_hex_rgb(t.seam);
    let line_u = parse_hex_rgb(t.line);
    let base = [base_u[0] as f64, base_u[1] as f64, base_u[2] as f64];
    let light = [light_u[0] as f64, light_u[1] as f64, light_u[2] as f64];
    let seam = [seam_u[0] as f64, seam_u[1] as f64, seam_u[2] as f64];
    let line = [line_u[0] as f64, line_u[1] as f64, line_u[2] as f64];

    for py in 0..ch {
        for px in 0..cw {
            let x = (px as f64 + 0.5) / ppu - w_u * 0.5;
            let y = (py as f64 + 0.5) / ppu - h_u * 0.5;
            let ay = y.abs();
            let u = x / 22.0;
            let ry = 17.6 * t.shell_width * (1.0 - t.shell_rear * u);
            let theta = (y / ry).atan2(u);
            let rr = u.hypot(y / ry);
            let scallop = t.serration * smooth(0.05, -0.75, u) * (0.5 + 0.5 * (theta * 24.0).cos());
            let edge = (1.0 - rr) * 22.0_f64.min(ry) - scallop;
            if edge < -0.6 {
                continue;
            }
            let cov = clamp01((edge + 0.5) * ppu);
            let c_w = ry * (0.285 + 0.035 * (x * 0.38).cos());
            let marginal = rr > 0.865;
            let central = ay < c_w;
            let boundaries: &[f64] = if central { &TURTLE_VERTEBRALS } else { &TURTLE_PLEURALS };
            let qx = x + if central { (ay / c_w) * 0.55 } else { (ay - c_w) * 0.22 };
            let mut index = 0usize;
            while index < boundaries.len() - 2 && qx < boundaries[index + 1] {
                index += 1;
            }
            let mut transverse = f64::INFINITY;
            for &b in &boundaries[1..(boundaries.len() - 1)] {
                transverse = transverse.min((qx - b).abs());
            }
            let shield_seam = transverse.min((ay - c_w).abs());
            let marginal_seam = (theta * 12.0 + 0.16).sin().abs() * 2.7;
            let groove = if marginal {
                marginal_seam.min((rr - 0.865).abs() * ry)
            } else {
                shield_seam
            };
            let suture = 1.0 - smooth(0.06, 0.3, groove);
            let lip = smooth(0.28, 0.46, groove) * (1.0 - smooth(0.46, 0.72, groove));
            let cx = (boundaries[index] + boundaries[index + 1]) * 0.5;
            let cy = if central {
                0.0
            } else {
                (if y >= 0.0 { 1.0 } else { -1.0 }) * ry * 0.59
            };
            let sx = (boundaries[index] - boundaries[index + 1]) * 0.5;
            let sy = if central { c_w } else { ry * 0.32 };
            let scute_r = (((x - cx) / sx).abs().powf(2.7) + ((y - cy) / sy).abs().powf(2.7)).powf(1.0 / 2.7);
            let id = if central {
                index
            } else if y > 0.0 {
                index + 5
            } else {
                index + 9
            };
            let mottling = n.fbm(x * 0.18, y * 0.18, 3);
            let pigment = 0.12 + 0.1 * mottling + 0.025 * hash(id as f64 * 17.0 + v as f64 * 31.0);
            let mut c0 = mix(base[0], light[0], pigment);
            let mut c1 = mix(base[1], light[1], pigment);
            let mut c2 = mix(base[2], light[2], pigment);
            let growth = (0.5 + 0.5 * (scute_r * 38.0 + n.sample(x * 0.3, y * 0.3) * 0.9).cos()).powi(16) * 0.035;
            let pattern_r = scute_r + (n.sample(x * 0.33, y * 0.33) - 0.5) * 0.06;
            let lp = if t.is_slider {
                (-(((pattern_r - 0.68) / 0.065).powi(2))).exp() * 0.23
                    + (-(((pattern_r - 0.88) / 0.04).powi(2))).exp() * 0.11
            } else {
                0.0
            };
            let rays = if t.is_slider {
                (0.5 + 0.5 * ((y - cy).atan2(x - cx) * 5.0 + id as f64).sin()).powi(16)
                    * smooth(0.25, 0.85, scute_r)
                    * 0.17
            } else {
                0.0
            };
            let rim_mark = if marginal {
                smooth(0.35, 0.85, (theta * 24.0 + 0.3).sin()) * if t.is_slider { 0.27 } else { 0.06 }
            } else {
                0.0
            };
            let warmth = if marginal { rim_mark } else { lp + rays + growth };
            c0 = mix(c0, line[0], warmth);
            c1 = mix(c1, line[1], warmth);
            c2 = mix(c2, line[2], warmth);

            let dome = (1.0 - (rr * 0.96).min(1.0).powi(2)).max(0.0).sqrt();
            let mut lit = 0.79 + 0.21 * dome - y / ry * 0.07 - u * 0.035 - growth;
            let along = smooth(-20.0, -15.0, x) * smooth(19.0, 14.0, x);
            if t.keels > 0 {
                for ridge in [-ry * 0.49, 0.0, ry * 0.49] {
                    lit += (-(((y - ridge + 0.36) / 0.38).powi(2))).exp() * 0.16 * along;
                    lit -= (-(((y - ridge - 0.5) / 0.42).powi(2))).exp() * 0.12 * along;
                }
            }
            let grain = 0.96 + 0.065 * n.sample(x * 1.3, y * 1.3);
            c0 *= lit * grain;
            c1 *= lit * grain;
            c2 *= lit * grain;
            c0 = mix(c0, seam[0], suture * 0.75);
            c1 = mix(c1, seam[1], suture * 0.75);
            c2 = mix(c2, seam[2], suture * 0.75);
            let highlight = lip * 0.055
                + (-(((x + 5.0) / 15.0).powi(2) + ((y + 4.0) / 9.0).powi(2))).exp() * 0.025;
            let px_out = premul_u8(c0 + highlight * 156.0, c1 + highlight * 158.0, c2 + highlight * 133.0, cov);
            let j = (py * cw + px) * 4;
            data[j..j + 4].copy_from_slice(&px_out);
        }
    }
    Sprite {
        width: cw as u32,
        height: ch as u32,
        data,
        ppu: ppu as f32,
        px: 0.5,
        py: 0.5,
    }
}

fn skin_paint(pm: &mut Pixmap, t: &TurtleSpecies, path: &Path, len: f32, stripes: &[f32], ts: Transform) -> Option<Mask> {
    pm.fill_path(path, &paint_solid(color_hex(t.skin, 1.0)), FillRule::Winding, ts, None);
    let clip = clip_mask_from_path(pm.width(), pm.height(), path, ts);
    let s_alpha = if t.is_slider { 0.72 } else { 0.38 };
    let sp = paint_solid(color_hex(t.stripe, s_alpha));
    for (k, &sy) in stripes.iter().enumerate() {
        let mut pb = PathBuilder::new();
        pb.move_to(-2.0, sy);
        pb.cubic_to(len * 0.3, sy * 1.1, len * 0.7, sy * 0.88, len + 1.0, sy * 0.55);
        if let Some(p) = pb.finish() {
            pm.stroke_path(&p, &sp, &stroke_style(if k % 2 != 0 { 0.19 } else { 0.28 }, false), ts, clip.as_ref());
        }
    }
    let scale_p = paint_solid(color_rgba(32, 56, 36, 0.11));
    let mut x = 2.0f32;
    while x < len {
        let mut y = -4.0f32;
        while y <= 4.0 {
            let ox = hash((x * 7.0 + y) as f64) as f32 * 0.45;
            if let Some(ep) = ellipse_path(x + ox, y, 0.24, 0.18, 0.0) {
                pm.fill_path(&ep, &scale_p, FillRule::Winding, ts, clip.as_ref());
            }
            y += 1.3;
        }
        x += 1.4;
    }
    let g = paint_linear(
        0.0,
        -6.0,
        0.0,
        6.0,
        vec![
            (0.0, color_rgba(20, 24, 20, 0.2)),
            (0.35, color_rgba(227, 222, 195, 0.08)),
            (1.0, color_rgba(20, 24, 20, 0.25)),
        ],
        BlendMode::SourceOver,
    );
    if let Some(rp) = rect_path(-3.0, -8.0, len + 6.0, 16.0) {
        pm.fill_path(&rp, &g, FillRule::Winding, ts, clip.as_ref());
    }
    pm.stroke_path(path, &paint_solid(color_rgba(33, 53, 34, 0.3)), &stroke_style(0.28, false), ts, None);
    clip
}

pub fn turtle_sprites(v: usize, ppu: f64) -> HashMap<String, Sprite> {
    let t = &TURTLE_SPECIES[v];
    let mut out = HashMap::new();
    out.insert(format!("turtle{v}_shell"), shell_sprite(v, ppu));

    // Head
    {
        let mut pm = make_pixmap(19.0 * ppu, 12.0 * ppu);
        let ts = Transform::from_scale(t.head_length as f32, t.head_width as f32)
            .post_translate(1.0, 6.0)
            .post_scale(ppu as f32, ppu as f32);
        let mut pb = PathBuilder::new();
        pb.move_to(0.0, -2.0);
        pb.cubic_to(3.0, -2.15, 5.5, -3.6, 9.2, -3.6);
        pb.cubic_to(12.0, -3.65, 14.3, -2.65, 15.1, -1.15);
        pb.quad_to(15.8, 0.0, 15.1, 1.15);
        pb.cubic_to(14.3, 2.65, 12.0, 3.65, 9.2, 3.6);
        pb.cubic_to(5.5, 3.6, 3.0, 2.15, 0.0, 2.0);
        pb.close();
        let path = pb.finish().unwrap();
        let stripes: &[f32] = if t.is_slider {
            &[-2.7, -1.8, -0.85, 0.85, 1.8, 2.7]
        } else {
            &[]
        };
        let clip = skin_paint(&mut pm, t, &path, 16.0, stripes, ts);
        for s in [-1.0f32, 1.0] {
            if t.id == "yellow-throat" {
                let mut p1 = PathBuilder::new();
                p1.move_to(0.0, s * 1.7);
                p1.cubic_to(4.0, s * 2.1, 8.0, s * 3.3, 11.2, s * 2.65);
                if let Some(p) = p1.finish() {
                    pm.stroke_path(&p, &paint_solid(color_hex(t.stripe, 1.0)), &stroke_style(0.8, true), ts, clip.as_ref());
                }
                let mut p2 = PathBuilder::new();
                p2.move_to(9.0, s * 3.5);
                p2.quad_to(13.0, s * 3.15, 15.3, s * 1.3);
                if let Some(p) = p2.finish() {
                    pm.stroke_path(&p, &paint_solid(color_hex("#c7c3a0", 1.0)), &stroke_style(0.45, true), ts, clip.as_ref());
                }
            } else if t.id == "reeves" {
                let sp = paint_solid(color_hex(t.stripe, 1.0));
                for offset in [0.0f32, 0.75] {
                    let mut p1 = PathBuilder::new();
                    p1.move_to(0.0, s * (1.25 + offset));
                    p1.cubic_to(3.0, s * (1.6 + offset), 5.0, s * (2.0 + offset), 7.4, s * (2.15 + offset));
                    if let Some(p) = p1.finish() {
                        pm.stroke_path(&p, &sp, &stroke_style(0.32, true), ts, clip.as_ref());
                    }
                }
                for (dx, dy) in [(8.0f32, 2.6f32), (9.1, 2.8), (7.8, 3.1), (10.1, 2.5)] {
                    if let Some(ep) = ellipse_path(dx, s * dy, 0.42, 0.16, -s * 0.2) {
                        pm.fill_path(&ep, &sp, FillRule::Winding, ts, clip.as_ref());
                    }
                }
            }
            if let Some(ear) = t.ear {
                let mut ep = PathBuilder::new();
                if t.id == "yellow-belly" {
                    ep.move_to(7.7, s * 1.1);
                    ep.cubic_to(8.8, s * 1.15, 9.6, s * 2.1, 9.7, s * 3.35);
                    ep.line_to(7.2, s * 3.5);
                    ep.cubic_to(7.6, s * 2.5, 7.3, s * 1.8, 7.7, s * 1.1);
                } else {
                    ep.move_to(3.7, s * 2.15);
                    ep.cubic_to(5.4, s * 1.9, 8.1, s * 2.35, 10.4, s * 2.7);
                    ep.quad_to(8.1, s * 3.3, 5.0, s * 2.95);
                    ep.close();
                }
                if let Some(p) = ep.finish() {
                    pm.fill_path(&p, &paint_solid(color_hex(ear, 1.0)), FillRule::Winding, ts, clip.as_ref());
                }
            }
            let ex = 12.15f32;
            let ey = s * 2.55;
            let eye = paint_radial(
                ex + 0.15,
                ey - 0.12,
                ex,
                ey,
                0.78,
                vec![
                    (0.0, color_hex("#111a16", 1.0)),
                    (0.5, color_hex("#141b15", 1.0)),
                    (0.65, color_hex(if t.id == "yellow-throat" { "#afa880" } else { "#a99d62" }, 1.0)),
                    (0.9, color_hex("#5d6350", 1.0)),
                    (1.0, color_hex("#30382b", 1.0)),
                ],
                BlendMode::SourceOver,
            );
            if let Some(ep) = ellipse_path(ex, ey, 0.8, 0.65, s * 0.15) {
                pm.fill_path(&ep, &eye, FillRule::Winding, ts, clip.as_ref());
            }
            let mut lid = PathBuilder::new();
            lid.move_to(ex - 0.65, ey);
            lid.quad_to(ex, ey - s * 0.74, ex + 0.7, ey);
            if let Some(p) = lid.finish() {
                pm.stroke_path(&p, &paint_solid(color_hex("#282f25", 1.0)), &stroke_style(0.18, true), ts, clip.as_ref());
            }
            if let Some(cp) = circle_path(ex + 0.16, ey - 0.16, 0.13) {
                pm.fill_path(&cp, &paint_solid(color_rgba(245, 242, 221, 0.82)), FillRule::Winding, ts, clip.as_ref());
            }
            if let Some(cp) = circle_path(14.95, s * 0.55, 0.13) {
                pm.fill_path(&cp, &paint_solid(color_rgba(25, 32, 25, 0.7)), FillRule::Winding, ts, clip.as_ref());
            }
            let mut m = PathBuilder::new();
            m.move_to(15.1, s * 1.25);
            m.quad_to(13.8, s * 2.1, 13.3, s * 1.9);
            if let Some(p) = m.finish() {
                pm.stroke_path(&p, &paint_solid(color_rgba(29, 35, 28, 0.5)), &stroke_style(0.2, true), ts, clip.as_ref());
            }
        }
        out.insert(format!("turtle{v}_head"), Sprite::from_pixmap(pm, ppu as f32, 1.0 / 19.0, 0.5));
    }

    // Front & back legs
    let make_leg = |len: f32, wide: f32, claws: usize| -> Sprite {
        let mut pm = make_pixmap((len + 3.0) as f64 * ppu, (wide + 5.0) as f64 * ppu);
        let ts = Transform::from_translate(1.0, (wide + 5.0) * 0.5).post_scale(ppu as f32, ppu as f32);
        let mut q = PathBuilder::new();
        q.move_to(0.0, -2.1);
        q.cubic_to(len * 0.25, -2.5, len * 0.38, -0.15, len * 0.55, -0.65);
        q.cubic_to(len * 0.69, -wide * 0.48, len * 0.89, -wide * 0.52, len + 0.25, -wide * 0.31);
        for k in 0..claws {
            let a = -std::f32::consts::FRAC_PI_2 + (k as f32) / ((claws - 1) as f32) * std::f32::consts::PI;
            let b = a + std::f32::consts::PI / ((claws - 1) as f32) * 0.5;
            q.quad_to(
                len + 0.45 + a.cos() * 0.65,
                a.sin() * wide * 0.4,
                len - 0.05 + b.cos() * 0.65,
                b.sin() * wide * 0.34,
            );
        }
        q.cubic_to(len * 0.85, wide * 0.54, len * 0.7, wide * 0.5, len * 0.58, 2.5);
        q.cubic_to(len * 0.4, 2.7, len * 0.3, 0.95, 0.0, 2.1);
        q.close();
        let path = q.finish().unwrap();
        let stripes: &[f32] = if t.is_slider {
            &[-2.0, -1.0, 0.0, 1.0, 2.0]
        } else if t.id == "reeves" {
            &[-1.1, 1.1]
        } else {
            &[]
        };
        let _ = skin_paint(&mut pm, t, &path, len, stripes, ts);
        for k in 0..claws {
            let yy = (k as f32 - (claws as f32 - 1.0) * 0.5) * (wide * 0.68 / claws as f32);
            let tip = len + 0.55 - yy.abs() * 0.12;
            let mut p1 = PathBuilder::new();
            p1.move_to(len * 0.65, yy * 0.3);
            p1.quad_to(len * 0.85, yy * 0.8, tip, yy);
            if let Some(p) = p1.finish() {
                pm.stroke_path(&p, &paint_solid(color_rgba(43, 65, 38, 0.22)), &stroke_style(0.25, true), ts, None);
            }
            let mut p2 = PathBuilder::new();
            p2.move_to(tip - 0.15, yy);
            p2.quad_to(tip + 0.5, yy * 1.05, tip + 1.1, yy * 1.08);
            if let Some(p) = p2.finish() {
                pm.stroke_path(&p, &paint_solid(color_rgba(190, 185, 158, 0.9)), &stroke_style(0.25, true), ts, None);
            }
        }
        Sprite::from_pixmap(pm, ppu as f32, 1.0 / (len + 3.0), 0.5)
    };
    out.insert(
        format!("turtle{v}_front"),
        make_leg(if t.is_slider { 10.3 } else { 9.4 }, 6.3, 5),
    );
    out.insert(format!("turtle{v}_back"), make_leg(9.3, 7.6, 5));

    // Tail
    {
        let tail = t.tail_length as f32;
        let mut pm = make_pixmap((tail + 2.0) as f64 * ppu, 5.0 * ppu);
        let ts = Transform::from_translate(0.5, 2.5).post_scale(ppu as f32, ppu as f32);
        let mut p = PathBuilder::new();
        p.move_to(0.0, -1.35);
        p.quad_to(tail * 0.6, -0.8, tail, 0.0);
        p.quad_to(tail * 0.6, 0.8, 0.0, 1.35);
        p.close();
        let path = p.finish().unwrap();
        let stripes: &[f32] = if t.is_slider { &[-0.55, 0.55] } else { &[] };
        let _ = skin_paint(&mut pm, t, &path, tail, stripes, ts);
        out.insert(format!("turtle{v}_tail"), Sprite::from_pixmap(pm, ppu as f32, 0.5 / (tail + 2.0), 0.5));
    }
    out
}

fn butterfly_sprites(species: usize, ppu: f64) -> (Sprite, Sprite) {
    let (fill0, fill1, vein, dust, tail) = match species {
        0 => ("#f7f4ea", "#efe9d8", color_rgba(120, 120, 105, 0.35), color_rgba(90, 92, 86, 0.55), false),
        1 => ("#f6dc6c", "#f1c94c", color_rgba(150, 110, 40, 0.35), color_rgba(160, 120, 50, 0.45), false),
        _ => ("#26292a", "#1b1d1e", color_rgba(0, 0, 0, 0.4), color_rgba(10, 10, 10, 0.5), true),
    };
    let mut pm = make_pixmap(38.0 * ppu, 58.0 * ppu);
    let ts = Transform::from_translate(0.5, 24.0).post_scale(ppu as f32, ppu as f32);

    let mut fore = PathBuilder::new();
    fore.move_to(0.0, -2.5);
    fore.cubic_to(8.0, -12.0, 22.0, -23.0, 33.0, -22.0);
    fore.cubic_to(36.0, -20.0, 34.0, -11.0, 30.0, -4.0);
    fore.cubic_to(27.0, 0.0, 20.0, 2.0, 12.0, 2.0);
    fore.cubic_to(6.0, 2.0, 2.0, 1.0, 0.0, 0.5);
    fore.close();
    let fore_p = fore.finish().unwrap();

    let mut hind = PathBuilder::new();
    hind.move_to(0.0, 0.0);
    hind.cubic_to(8.0, -1.0, 20.0, -1.0, 25.0, 6.0);
    if tail {
        hind.cubic_to(26.0, 12.0, 22.0, 18.0, 19.0, 21.0);
        hind.cubic_to(18.5, 25.0, 19.0, 30.0, 17.0, 33.0);
        hind.cubic_to(15.4, 30.0, 15.2, 26.0, 15.4, 23.0);
        hind.cubic_to(11.0, 25.0, 5.0, 20.0, 2.0, 12.0);
    } else {
        hind.cubic_to(29.0, 13.0, 23.0, 23.0, 15.0, 25.0);
        hind.cubic_to(7.0, 25.0, 3.0, 18.0, 1.5, 11.0);
    }
    hind.close();
    let hind_p = hind.finish().unwrap();

    for (path, is_fore) in [(&hind_p, false), (&fore_p, true)] {
        let g = paint_radial(
            0.0,
            0.0,
            0.0,
            0.0,
            34.0,
            vec![(0.0, color_hex(fill1, 1.0)), (1.0, color_hex(fill0, 1.0))],
            BlendMode::SourceOver,
        );
        pm.fill_path(path, &g, FillRule::Winding, ts, None);
        let clip = clip_mask_from_path(pm.width(), pm.height(), path, ts);
        if species == 0 && is_fore {
            let a = paint_radial(
                34.0,
                -22.0,
                34.0,
                -22.0,
                11.0,
                vec![
                    (0.0, color_rgba(40, 40, 38, 0.95)),
                    (0.7, color_rgba(40, 40, 38, 0.85)),
                    (1.0, color_rgba(40, 40, 38, 0.0)),
                ],
                BlendMode::SourceOver,
            );
            if let Some(rp) = rect_path(18.0, -30.0, 22.0, 22.0) {
                pm.fill_path(&rp, &a, FillRule::Winding, ts, clip.as_ref());
            }
            if let Some(cp) = circle_path(20.0, -8.0, 2.4) {
                pm.fill_path(&cp, &paint_solid(color_rgba(45, 45, 42, 0.85)), FillRule::Winding, ts, clip.as_ref());
            }
        }
        if species == 0 && !is_fore {
            if let Some(cp) = circle_path(18.0, 1.0, 1.6) {
                pm.fill_path(&cp, &paint_solid(color_rgba(60, 60, 55, 0.5)), FillRule::Winding, ts, clip.as_ref());
            }
        }
        if species == 1 {
            pm.stroke_path(path, &paint_solid(color_rgba(92, 62, 28, 0.55)), &stroke_style(2.2, false), ts, clip.as_ref());
            if is_fore {
                if let Some(cp) = circle_path(17.0, -9.0, 1.3) {
                    pm.fill_path(&cp, &paint_solid(color_rgba(80, 50, 20, 0.8)), FillRule::Winding, ts, clip.as_ref());
                }
            } else if let Some(cp) = circle_path(13.0, 9.0, 1.6) {
                pm.fill_path(&cp, &paint_solid(color_rgba(232, 130, 40, 0.85)), FillRule::Winding, ts, clip.as_ref());
            }
        }
        if species == 2 {
            let cream = paint_solid(color_rgba(240, 234, 212, 0.92));
            if is_fore {
                for k in 0..6 {
                    if let Some(ep) = ellipse_path(27.0 - k as f32 * 0.6, -17.0 + k as f32 * 3.2, 1.3, 0.9, 0.4) {
                        pm.fill_path(&ep, &cream, FillRule::Winding, ts, clip.as_ref());
                    }
                }
            } else {
                for k in 0..5 {
                    if let Some(ep) = ellipse_path(6.0 + k as f32 * 3.3, 6.0 + k as f32 * 0.9, 1.9, 3.2, -0.5) {
                        pm.fill_path(&ep, &cream, FillRule::Winding, ts, clip.as_ref());
                    }
                }
                let red_p = paint_solid(color_rgba(196, 72, 50, 0.9));
                for k in 0..3 {
                    if let Some(cp) = circle_path(11.0 + k as f32 * 3.6, 18.5 - k as f32 * 3.0, 1.05) {
                        pm.fill_path(&cp, &red_p, FillRule::Winding, ts, clip.as_ref());
                    }
                }
                if let Some(cp) = circle_path(20.5, 12.0, 1.2) {
                    pm.fill_path(&cp, &paint_solid(color_rgba(120, 160, 190, 0.55)), FillRule::Winding, ts, clip.as_ref());
                }
            }
        }
        let vs: &[(f32, f32)] = if is_fore {
            &[(-0.95, 34.0), (-0.75, 36.0), (-0.55, 34.0), (-0.35, 31.0), (-0.15, 28.0), (0.05, 22.0)]
        } else {
            &[(0.05, 26.0), (0.35, 27.0), (0.7, 27.0), (1.05, 26.0), (1.35, 22.0)]
        };
        let vp = paint_solid(vein);
        let vst = stroke_style(0.32, false);
        for &(a, l) in vs {
            let mut pb = PathBuilder::new();
            pb.move_to(1.0, if is_fore { -0.5 } else { 1.0 });
            pb.quad_to(a.cos() * l * 0.5, a.sin() * l * 0.5 + if is_fore { -1.0 } else { 1.0 }, a.cos() * l, a.sin() * l);
            if let Some(p) = pb.finish() {
                pm.stroke_path(&p, &vp, &vst, ts, clip.as_ref());
            }
        }
        let dp = paint_radial(
            0.0,
            0.0,
            0.0,
            0.0,
            9.0,
            vec![(0.0, dust), (1.0, color_rgba(0, 0, 0, 0.0))],
            BlendMode::SourceOver,
        );
        if let Some(rp) = rect_path(-1.0, -12.0, 14.0, 24.0) {
            pm.fill_path(&rp, &dp, FillRule::Winding, ts, clip.as_ref());
        }
        let border = if species == 2 {
            color_rgba(10, 10, 10, 0.6)
        } else {
            color_rgba(80, 72, 60, 0.35)
        };
        pm.stroke_path(path, &paint_solid(border), &stroke_style(0.35, false), ts, None);
    }
    let wing = Sprite::from_pixmap(pm, ppu as f32, 0.5 / 38.0, 24.0 / 58.0);

    // Body
    let mut b = make_pixmap(10.0 * ppu, 30.0 * ppu);
    let bts = Transform::from_translate(5.0, 11.0).post_scale(ppu as f32, ppu as f32);
    let ant_c = color_hex(if species == 2 { "#2a2a28" } else { "#4b4a40" }, 1.0);
    for s in [-1.0f32, 1.0] {
        let mut pb = PathBuilder::new();
        pb.move_to(s * 0.4, -4.4);
        pb.quad_to(s * 1.6, -8.0, s * 3.2, -10.2);
        if let Some(p) = pb.finish() {
            b.stroke_path(&p, &paint_solid(ant_c), &stroke_style(0.35, true), bts, None);
        }
        if let Some(cp) = circle_path(s * 3.3, -10.3, 0.5) {
            b.fill_path(&cp, &paint_solid(ant_c), FillRule::Winding, bts, None);
        }
    }
    let body_g = paint_linear(
        -1.5,
        0.0,
        1.5,
        0.0,
        vec![
            (0.0, color_hex("#2e2c26", 1.0)),
            (0.5, color_hex(if species == 1 { "#8a7a4a" } else { "#5a574c" }, 1.0)),
            (1.0, color_hex("#2e2c26", 1.0)),
        ],
        BlendMode::SourceOver,
    );
    if let Some(ep) = ellipse_path(0.0, -3.6, 1.2, 1.1, 0.0) {
        b.fill_path(&ep, &body_g, FillRule::Winding, bts, None);
    }
    if let Some(ep) = ellipse_path(0.0, 0.2, 1.55, 3.0, 0.0) {
        b.fill_path(&ep, &body_g, FillRule::Winding, bts, None);
    }
    let mut ab = PathBuilder::new();
    ab.move_to(-1.1, 2.4);
    ab.quad_to(-1.2, 10.0, 0.0, 15.5);
    ab.quad_to(1.2, 10.0, 1.1, 2.4);
    ab.close();
    if let Some(p) = ab.finish() {
        b.fill_path(&p, &body_g, FillRule::Winding, bts, None);
    }
    let seg_p = paint_solid(color_rgba(230, 220, 190, 0.25));
    for k in 0..5 {
        let mut pb = PathBuilder::new();
        pb.move_to(-1.0, 4.0 + k as f32 * 2.2);
        pb.line_to(1.0, 4.0 + k as f32 * 2.2);
        if let Some(p) = pb.finish() {
            b.stroke_path(&p, &seg_p, &stroke_style(0.2, false), bts, None);
        }
    }
    let body = Sprite::from_pixmap(b, ppu as f32, 0.5, 11.0 / 30.0);
    (wing, body)
}

fn dragonfly_sprites(species: usize, ppu: f64) -> (Sprite, Sprite) {
    let (th0, th1, ab0, ab1, eye, vein, tint) = if species == 0 {
        (
            "#b8412c",
            "#8e2c1e",
            "#d24b2f",
            "#9b2f1c",
            "#7a2418",
            color_rgba(110, 60, 35, 0.55),
            color_rgba(222, 150, 80, 0.5),
        )
    } else {
        (
            "#5c8a3a",
            "#34552a",
            "#3f8fb0",
            "#23566e",
            "#2f6f5a",
            color_rgba(40, 60, 70, 0.55),
            color_rgba(170, 200, 180, 0.4),
        )
    };
    let mut b = make_pixmap(10.0 * ppu, 40.0 * ppu);
    let ts = Transform::from_translate(5.0, 9.0).post_scale(ppu as f32, ppu as f32);
    let ab_g = paint_linear(
        -1.1,
        0.0,
        1.1,
        0.0,
        vec![
            (0.0, color_hex(ab1, 1.0)),
            (0.5, color_hex(ab0, 1.0)),
            (1.0, color_hex(ab1, 1.0)),
        ],
        BlendMode::SourceOver,
    );
    let mut pb = PathBuilder::new();
    pb.move_to(-1.0, 2.0);
    pb.cubic_to(-1.1, 12.0, -0.8, 22.0, -0.45, 29.0);
    pb.line_to(0.45, 29.0);
    pb.cubic_to(0.8, 22.0, 1.1, 12.0, 1.0, 2.0);
    pb.close();
    if let Some(p) = pb.finish() {
        b.fill_path(&p, &ab_g, FillRule::Winding, ts, None);
    }
    let seg_p = paint_solid(color_rgba(30, 15, 10, 0.45));
    for k in 0..9 {
        let yy = 4.0 + k as f32 * 2.8;
        let hw = 1.0 - k as f32 * 0.06;
        let mut sp = PathBuilder::new();
        sp.move_to(-hw, yy);
        sp.line_to(hw, yy);
        if let Some(p) = sp.finish() {
            b.stroke_path(&p, &seg_p, &stroke_style(0.22, false), ts, None);
        }
    }
    let th_g = paint_linear(
        -2.0,
        0.0,
        2.0,
        0.0,
        vec![
            (0.0, color_hex(th1, 1.0)),
            (0.5, color_hex(th0, 1.0)),
            (1.0, color_hex(th1, 1.0)),
        ],
        BlendMode::SourceOver,
    );
    if let Some(ep) = ellipse_path(0.0, 0.0, 2.0, 3.2, 0.0) {
        b.fill_path(&ep, &th_g, FillRule::Winding, ts, None);
    }
    let mut stripe = PathBuilder::new();
    stripe.move_to(-0.9, -2.2);
    stripe.line_to(-0.6, 2.2);
    stripe.move_to(0.9, -2.2);
    stripe.line_to(0.6, 2.2);
    if let Some(p) = stripe.finish() {
        b.stroke_path(&p, &paint_solid(color_rgba(255, 240, 200, 0.25)), &stroke_style(0.3, false), ts, None);
    }
    for s in [-1.0f32, 1.0] {
        let eg = paint_radial(
            s * 1.3,
            -4.3,
            s * 1.2,
            -4.2,
            2.0,
            vec![
                (0.0, color_rgba(255, 255, 255, 1.0)),
                (0.2, color_hex(eye, 1.0)),
                (1.0, color_rgba(20, 20, 20, 0.9)),
            ],
            BlendMode::SourceOver,
        );
        if let Some(ep) = ellipse_path(s * 1.2, -4.2, 1.6, 1.7, 0.0) {
            b.fill_path(&ep, &eg, FillRule::Winding, ts, None);
        }
    }
    let body = Sprite::from_pixmap(b, ppu as f32, 0.5, 9.0 / 40.0);

    // Wing
    let mut w = make_pixmap(18.0 * ppu, 5.0 * ppu);
    let wts = Transform::from_translate(0.5, 2.5).post_scale(ppu as f32, ppu as f32);
    let mut wp = PathBuilder::new();
    wp.move_to(0.0, -0.5);
    wp.cubic_to(4.0, -2.0, 13.0, -2.1, 16.6, -0.9);
    wp.quad_to(17.4, 0.0, 16.4, 0.8);
    wp.cubic_to(12.0, 1.9, 4.0, 1.6, 0.0, 0.6);
    wp.close();
    let wpath = wp.finish().unwrap();
    let wg = paint_linear(
        0.0,
        0.0,
        17.0,
        0.0,
        vec![
            (0.0, tint),
            (0.35, color_rgba(236, 242, 246, 0.42)),
            (1.0, color_rgba(236, 242, 246, 0.34)),
        ],
        BlendMode::SourceOver,
    );
    w.fill_path(&wpath, &wg, FillRule::Winding, wts, None);
    let clip = clip_mask_from_path(w.width(), w.height(), &wpath, wts);
    let vp = paint_solid(vein);
    let vst = stroke_style(0.12, false);
    for k in -2..=2 {
        let mut pb = PathBuilder::new();
        pb.move_to(0.0, k as f32 * 0.15);
        pb.quad_to(8.0, k as f32 * 0.55, 17.0, k as f32 * 0.35);
        if let Some(p) = pb.finish() {
            w.stroke_path(&p, &vp, &vst, wts, clip.as_ref());
        }
    }
    for k in 1..34 {
        let mut pb = PathBuilder::new();
        pb.move_to(k as f32 * 0.5, -2.0);
        pb.line_to(k as f32 * 0.5 + 0.2, 2.0);
        if let Some(p) = pb.finish() {
            w.stroke_path(&p, &vp, &vst, wts, clip.as_ref());
        }
    }
    if let Some(rp) = rect_path(14.4, -1.05, 1.3, 0.6) {
        w.fill_path(&rp, &paint_solid(color_rgba(40, 30, 25, 0.8)), FillRule::Winding, wts, clip.as_ref());
    }
    w.stroke_path(&wpath, &paint_solid(color_rgba(70, 70, 70, 0.55)), &stroke_style(0.18, false), wts, None);
    let mut hi = PathBuilder::new();
    hi.move_to(0.5, -0.6);
    hi.cubic_to(4.0, -1.8, 12.0, -1.9, 16.3, -0.8);
    if let Some(p) = hi.finish() {
        w.stroke_path(&p, &paint_solid(color_rgba(255, 255, 255, 0.55)), &stroke_style(0.25, false), wts, None);
    }
    let wing = Sprite::from_pixmap(w, ppu as f32, 0.5 / 18.0, 0.5);
    (body, wing)
}

fn crab_sprites(v: usize, ppu: f64) -> HashMap<String, Sprite> {
    let (shell, light, groove, claw, tip, leg, eye) = if v == 0 {
        ("#7a3620", "#b4643c", "#4a1c10", "#b3502c", "#ecd2a8", "#8c4428", "#1b1310")
    } else {
        ("#57542f", "#8a8350", "#2e2c16", "#9b5a34", "#e2cfa0", "#5f5a33", "#15140d")
    };
    let mut out = HashMap::new();
    // Carapace
    {
        let mut pm = make_pixmap(12.0 * ppu, 14.0 * ppu);
        let ts = Transform::from_translate(6.0, 7.0).post_scale(ppu as f32, ppu as f32);
        let mut pb = PathBuilder::new();
        pb.move_to(4.9, -5.6);
        pb.cubic_to(5.6, -3.0, 5.4, 3.0, 4.9, 5.6);
        pb.cubic_to(2.4, 6.4, -2.6, 5.6, -4.4, 3.4);
        pb.cubic_to(-5.4, 1.4, -5.4, -1.4, -4.4, -3.4);
        pb.cubic_to(-2.6, -5.6, 2.4, -6.4, 4.9, -5.6);
        pb.close();
        let path = pb.finish().unwrap();
        let g = paint_radial(
            1.0,
            -1.0,
            0.0,
            0.0,
            6.6,
            vec![
                (0.0, color_hex(light, 1.0)),
                (0.55, color_hex(shell, 1.0)),
                (1.0, color_hex(groove, 1.0)),
            ],
            BlendMode::SourceOver,
        );
        pm.fill_path(&path, &g, FillRule::Winding, ts, None);
        let clip = clip_mask_from_path(pm.width(), pm.height(), &path, ts);
        let n = ValueNoise::new((v as u32) * 31 + 5);
        for i in 0..60 {
            let fi = i as f64;
            let a = n.sample(fi * 0.7, 1.3) * TAU;
            let r = n.sample(3.1, fi * 0.9).sqrt() * 5.2;
            let rad = (0.22 + n.sample(fi, 7.0) * 0.2) as f32;
            let c = if n.sample(fi, 2.0) > 0.5 {
                color_rgba(255, 230, 190, 0.16)
            } else {
                color_rgba(30, 10, 4, 0.18)
            };
            if let Some(cp) = circle_path((a.cos() * r * 0.9) as f32, (a.sin() * r) as f32, rad) {
                pm.fill_path(&cp, &paint_solid(c), FillRule::Winding, ts, clip.as_ref());
            }
        }
        let mut gp = PathBuilder::new();
        gp.move_to(-0.4, -2.6);
        gp.quad_to(0.4, 0.0, -0.4, 2.6);
        gp.move_to(1.8, -2.2);
        gp.quad_to(0.2, -1.4, -1.8, -2.2);
        gp.move_to(1.8, 2.2);
        gp.quad_to(0.2, 1.4, -1.8, 2.2);
        if let Some(p) = gp.finish() {
            pm.stroke_path(&p, &paint_solid(color_hex(groove, 0.55)), &stroke_style(0.32, false), ts, clip.as_ref());
        }
        pm.stroke_path(&path, &paint_solid(color_rgba(20, 8, 4, 0.5)), &stroke_style(0.28, false), ts, None);
        for s in [-1.0f32, 1.0] {
            if let Some(ep) = ellipse_path(5.4, s * 2.2, 0.8, 0.6, 0.0) {
                pm.fill_path(&ep, &paint_solid(color_hex(eye, 1.0)), FillRule::Winding, ts, None);
            }
            if let Some(cp) = circle_path(5.6, s * 2.2 - 0.2, 0.2) {
                pm.fill_path(&cp, &paint_solid(color_rgba(255, 255, 255, 0.7)), FillRule::Winding, ts, None);
            }
        }
        out.insert(format!("crab{v}_body"), Sprite::from_pixmap(pm, ppu as f32, 0.5, 0.5));
    }
    // Leg
    {
        let mut pm = make_pixmap(9.0 * ppu, 5.0 * ppu);
        let ts = Transform::from_translate(0.0, 1.4).post_scale(ppu as f32, ppu as f32);
        let mut p1 = PathBuilder::new();
        p1.move_to(0.3, 0.0);
        p1.line_to(4.4, -0.25);
        if let Some(p) = p1.finish() {
            pm.stroke_path(&p, &paint_solid(color_hex(leg, 1.0)), &stroke_style(1.25, true), ts, None);
        }
        let mut p2 = PathBuilder::new();
        p2.move_to(4.4, -0.25);
        p2.line_to(7.0, 1.7);
        if let Some(p) = p2.finish() {
            pm.stroke_path(&p, &paint_solid(color_hex(leg, 1.0)), &stroke_style(0.9, true), ts, None);
        }
        let mut p3 = PathBuilder::new();
        p3.move_to(6.6, 1.4);
        p3.line_to(8.1, 3.0);
        if let Some(p) = p3.finish() {
            pm.stroke_path(&p, &paint_solid(color_hex(groove, 1.0)), &stroke_style(0.55, true), ts, None);
        }
        if let Some(cp) = circle_path(4.4, -0.25, 0.5) {
            pm.fill_path(&cp, &paint_solid(color_hex(light, 1.0)), FillRule::Winding, ts, None);
        }
        let mut p4 = PathBuilder::new();
        p4.move_to(0.6, -0.4);
        p4.line_to(4.0, -0.6);
        if let Some(p) = p4.finish() {
            pm.stroke_path(&p, &paint_solid(color_rgba(255, 230, 190, 0.25)), &stroke_style(0.3, true), ts, None);
        }
        out.insert(format!("crab{v}_leg"), Sprite::from_pixmap(pm, ppu as f32, 0.0, 1.4 / 5.0));
    }
    // Claw
    {
        let mut pm = make_pixmap(9.0 * ppu, 6.0 * ppu);
        let ts = Transform::from_translate(0.2, 3.0).post_scale(ppu as f32, ppu as f32);
        let mut arm = PathBuilder::new();
        arm.move_to(0.0, 0.0);
        arm.line_to(3.0, 0.4);
        if let Some(p) = arm.finish() {
            pm.stroke_path(&p, &paint_solid(color_hex(claw, 1.0)), &stroke_style(1.1, true), ts, None);
        }
        let palm = paint_linear(
            3.0,
            -1.6,
            3.0,
            2.4,
            vec![(0.0, color_hex(light, 1.0)), (1.0, color_hex(claw, 1.0))],
            BlendMode::SourceOver,
        );
        if let Some(ep) = ellipse_path(4.6, 0.5, 2.0, 1.55, -0.15) {
            pm.fill_path(&ep, &palm, FillRule::Winding, ts, None);
            pm.stroke_path(&ep, &paint_solid(color_rgba(30, 10, 4, 0.35)), &stroke_style(0.22, false), ts, None);
        }
        let tip_p = paint_solid(color_hex(tip, 1.0));
        let mut f1 = PathBuilder::new();
        f1.move_to(6.0, -0.5);
        f1.quad_to(8.4, -1.2, 8.6, 0.2);
        f1.quad_to(7.6, -0.1, 6.2, 0.3);
        f1.close();
        if let Some(p) = f1.finish() {
            pm.fill_path(&p, &tip_p, FillRule::Winding, ts, None);
        }
        let mut f2 = PathBuilder::new();
        f2.move_to(6.0, 1.2);
        f2.quad_to(8.0, 2.1, 8.3, 0.9);
        f2.quad_to(7.3, 1.0, 6.1, 0.6);
        f2.close();
        if let Some(p) = f2.finish() {
            pm.fill_path(&p, &tip_p, FillRule::Winding, ts, None);
        }
        out.insert(format!("crab{v}_claw"), Sprite::from_pixmap(pm, ppu as f32, 0.02, 0.5));
    }
    out
}

fn pellet_sprite() -> Sprite {
    let mut pm = make_pixmap(28.0, 28.0);
    let g = paint_radial(
        11.0,
        10.0,
        14.0,
        14.0,
        11.0,
        vec![
            (0.0, color_hex("#e2c27c", 1.0)),
            (0.35, color_hex("#b88645", 1.0)),
            (0.85, color_hex("#7c5226", 1.0)),
            (1.0, color_rgba(90, 60, 30, 0.0)),
        ],
        BlendMode::SourceOver,
    );
    if let Some(cp) = circle_path(14.0, 14.0, 11.0) {
        pm.fill_path(&cp, &g, FillRule::Winding, Transform::identity(), None);
    }
    if let Some(ep) = ellipse_path(10.5, 9.5, 2.6, 1.8, -0.6) {
        pm.fill_path(&ep, &paint_solid(color_rgba(255, 248, 220, 0.75)), FillRule::Winding, Transform::identity(), None);
    }
    Sprite::from_pixmap(pm, 4.0, 0.5, 0.5)
}

fn dot_sprite() -> Sprite {
    let mut pm = make_pixmap(48.0, 48.0);
    let g = paint_radial(
        24.0,
        24.0,
        24.0,
        24.0,
        23.0,
        vec![
            (0.0, color_rgba(255, 255, 255, 1.0)),
            (0.25, color_rgba(255, 255, 255, 0.75)),
            (0.6, color_rgba(255, 255, 255, 0.18)),
            (1.0, color_rgba(255, 255, 255, 0.0)),
        ],
        BlendMode::SourceOver,
    );
    if let Some(rp) = rect_path(0.0, 0.0, 48.0, 48.0) {
        pm.fill_path(&rp, &g, FillRule::Winding, Transform::identity(), None);
    }
    Sprite::from_pixmap(pm, 4.0, 0.5, 0.5)
}

fn flake_sprite() -> Sprite {
    let mut pm = make_pixmap(32.0, 32.0);
    let g = paint_radial(
        15.0,
        15.0,
        16.0,
        16.0,
        15.0,
        vec![
            (0.0, color_rgba(255, 255, 255, 1.0)),
            (0.45, color_rgba(250, 252, 255, 0.92)),
            (0.8, color_rgba(240, 246, 255, 0.35)),
            (1.0, color_rgba(240, 246, 255, 0.0)),
        ],
        BlendMode::SourceOver,
    );
    if let Some(rp) = rect_path(0.0, 0.0, 32.0, 32.0) {
        pm.fill_path(&rp, &g, FillRule::Winding, Transform::identity(), None);
    }
    Sprite::from_pixmap(pm, 4.0, 0.5, 0.5)
}

fn ring_sprite() -> Sprite {
    let mut pm = make_pixmap(64.0, 64.0);
    if let Some(cp) = circle_path(32.0, 32.0, 24.0) {
        pm.stroke_path(&cp, &paint_solid(color_rgba(255, 255, 255, 0.3)), &stroke_style(7.0, false), Transform::identity(), None);
        pm.stroke_path(&cp, &paint_solid(color_rgba(255, 255, 255, 0.95)), &stroke_style(2.4, false), Transform::identity(), None);
    }
    Sprite::from_pixmap(pm, 4.0, 0.5, 0.5)
}

fn streak_sprite() -> Sprite {
    let mut pm = make_pixmap(10.0, 90.0);
    let g = paint_linear(
        0.0,
        0.0,
        0.0,
        90.0,
        vec![
            (0.0, color_rgba(255, 255, 255, 0.0)),
            (0.75, color_rgba(255, 255, 255, 0.55)),
            (1.0, color_rgba(255, 255, 255, 0.9)),
        ],
        BlendMode::SourceOver,
    );
    let mut pb = PathBuilder::new();
    pb.move_to(4.4, 0.0);
    pb.line_to(5.6, 0.0);
    pb.line_to(6.4, 89.0);
    pb.line_to(3.6, 89.0);
    pb.close();
    if let Some(p) = pb.finish() {
        pm.fill_path(&p, &g, FillRule::Winding, Transform::identity(), None);
    }
    Sprite::from_pixmap(pm, 1.0, 0.5, 1.0)
}

fn petal_sprite(ppu: f64) -> Sprite {
    let mut pm = make_pixmap(20.0 * ppu, 10.0 * ppu);
    let ts = Transform::from_translate(1.0, 5.0).post_scale(ppu as f32, ppu as f32);
    let mut pb = PathBuilder::new();
    pb.move_to(0.0, 0.0);
    pb.cubic_to(3.0, -4.2, 12.0, -4.6, 18.0, 0.0);
    pb.cubic_to(12.0, 4.6, 3.0, 4.2, 0.0, 0.0);
    pb.close();
    let path = pb.finish().unwrap();
    let g = paint_linear(
        0.0,
        0.0,
        18.0,
        0.0,
        vec![
            (0.0, color_hex("#f6efe8", 1.0)),
            (0.55, color_hex("#f1cfd6", 1.0)),
            (1.0, color_hex("#e493a8", 1.0)),
        ],
        BlendMode::SourceOver,
    );
    pm.fill_path(&path, &g, FillRule::Winding, ts, None);
    let clip = clip_mask_from_path(pm.width(), pm.height(), &path, ts);
    let vp = paint_solid(color_rgba(205, 120, 145, 0.35));
    for k in -3..=3 {
        let mut r = PathBuilder::new();
        r.move_to(0.5, 0.0);
        r.quad_to(9.0, k as f32 * 1.1, 18.0, k as f32 * 0.3);
        if let Some(p) = r.finish() {
            pm.stroke_path(&p, &vp, &stroke_style(0.2, false), ts, clip.as_ref());
        }
    }
    let s = paint_linear(
        0.0,
        -4.0,
        0.0,
        4.0,
        vec![
            (0.0, color_rgba(255, 255, 255, 0.35)),
            (0.5, color_rgba(255, 255, 255, 0.0)),
            (1.0, color_rgba(120, 60, 80, 0.15)),
        ],
        BlendMode::SourceOver,
    );
    if let Some(rp) = rect_path(0.0, -5.0, 19.0, 10.0) {
        pm.fill_path(&rp, &s, FillRule::Winding, ts, clip.as_ref());
    }
    Sprite::from_pixmap(pm, ppu as f32, 0.5, 0.5)
}

fn lotus_dew(pm: &mut Pixmap, cx: f32, cy: f32, rx: f32, ry: f32, dry: bool, petals: bool, ts: Transform) {
    let beads: &[(f32, f32, f32)] = if petals {
        &[(-0.29, -0.11, 0.034), (0.26, 0.15, 0.025)]
    } else if dry {
        &[(-0.32, -0.25, 0.062), (0.34, 0.18, 0.052)]
    } else {
        &[(-0.32, -0.25, 0.062), (0.34, 0.18, 0.052), (-0.10, 0.43, 0.028), (0.10, -0.40, 0.023)]
    };
    let ga = if dry { 0.5f32 } else { 0.9 };
    for &(dx, dy, size) in beads {
        let x = cx + dx * rx;
        let y = cy + dy * ry;
        let r = size * rx;
        let h = r * 0.85;
        let mut sh = paint_solid(color_rgba(6, 37, 34, 0.27 * ga));
        sh.blend_mode = BlendMode::SourceAtop;
        if let Some(ep) = ellipse_path(x + r * 0.18, y + h * 0.35, r * 1.07, h, 0.0) {
            pm.fill_path(&ep, &sh, FillRule::Winding, ts, None);
        }
        let glass = paint_radial(
            x - r * 0.28,
            y - h * 0.30,
            x,
            y,
            r,
            vec![
                (0.0, color_rgba(231, 250, 228, 0.60 * ga)),
                (0.35, color_rgba(156, 213, 186, 0.24 * ga)),
                (0.72, color_rgba(34, 97, 77, 0.16 * ga)),
                (1.0, color_rgba(183, 231, 211, 0.52 * ga)),
            ],
            BlendMode::SourceAtop,
        );
        if let Some(ep) = ellipse_path(x, y, r, h, 0.0) {
            pm.fill_path(&ep, &glass, FillRule::Winding, ts, None);
        }
        let mut hi = paint_solid(color_rgba(250, 255, 238, 0.88 * ga));
        hi.blend_mode = BlendMode::SourceAtop;
        if let Some(ep) = ellipse_path(x - r * 0.28, y - h * 0.35, r * 0.24, h * 0.17, -0.45) {
            pm.fill_path(&ep, &hi, FillRule::Winding, ts, None);
        }
    }
}

fn lotus_leaf_fallback(age: &str, ppu: f64) -> Sprite {
    let mut pm = make_pixmap(96.0 * ppu, 80.0 * ppu);
    let ts = Transform::from_translate(48.0, 40.0).post_scale(ppu as f32, ppu as f32);
    let dry = age == "dry";
    let yellow = age == "yellow";
    let mut rnd = LcgRng::new(if dry { 143 } else if yellow { 97 } else { 41 });
    let mut pb = PathBuilder::new();
    for i in 0..=100 {
        let a = 0.15 + (i as f64) / 100.0 * (TAU - 0.38);
        let r = 39.0 * (1.0 + (a * 11.0).sin() * 0.035 + (a * 5.0 + 1.0).sin() * 0.03);
        let x = (a.cos() * r) as f32;
        let y = (a.sin() * r * if dry { 0.54 } else { 0.8 }) as f32;
        if i == 0 {
            pb.move_to(x, y);
        } else {
            pb.line_to(x, y);
        }
    }
    pb.line_to(34.0, 0.0);
    pb.close();
    let path = pb.finish().unwrap();
    let stops = if dry {
        vec![(0.0, color_hex("#ba985b", 1.0)), (0.5, color_hex("#80613b", 1.0)), (1.0, color_hex("#493d2e", 1.0))]
    } else if yellow {
        vec![(0.0, color_hex("#d6bd60", 1.0)), (0.5, color_hex("#9b9b47", 1.0)), (1.0, color_hex("#566c37", 1.0))]
    } else {
        vec![(0.0, color_hex("#a5bd6c", 1.0)), (0.5, color_hex("#608d53", 1.0)), (1.0, color_hex("#2d604b", 1.0))]
    };
    let g = paint_radial(-10.0, -11.0, 3.0, 4.0, 43.0, stops, BlendMode::SourceOver);
    pm.fill_path(&path, &g, FillRule::Winding, ts, None);
    pm.stroke_path(
        &path,
        &paint_solid(color_hex(if dry { "#65503a" } else { "#3f6745" }, 1.0)),
        &stroke_style(0.8, false),
        ts,
        None,
    );
    let clip = clip_mask_from_path(pm.width(), pm.height(), &path, ts);
    let vp = paint_solid(if dry {
        color_rgba(224, 190, 127, 0.07)
    } else {
        color_rgba(225, 230, 146, 0.06)
    });
    for i in 0..18 {
        let a = (i as f64) / 18.0 * TAU;
        let x = (a.cos() * 42.0) as f32;
        let y = (a.sin() * if dry { 25.0 } else { 34.0 }) as f32;
        let mut r = PathBuilder::new();
        r.move_to(2.0, 2.0);
        r.quad_to(x * 0.55 + 2.0, y * 0.4 + 2.0, x, y);
        if let Some(p) = r.finish() {
            pm.stroke_path(&p, &vp, &stroke_style(0.45, false), ts, clip.as_ref());
        }
    }
    let sp1 = paint_solid(color_rgba(234, 223, 154, 0.06));
    let sp2 = paint_solid(color_rgba(27, 58, 37, 0.07));
    for _ in 0..700 {
        let p = if rnd.next_f64() < 0.5 { &sp1 } else { &sp2 };
        let rx = (rnd.next_f64() * 90.0 - 45.0) as f32;
        let ry = (rnd.next_f64() * 70.0 - 35.0) as f32;
        let rw = (0.5 + rnd.next_f64() * 1.5) as f32;
        let rh = (0.4 + rnd.next_f64()) as f32;
        if let Some(rp) = rect_path(rx, ry, rw, rh) {
            pm.fill_path(&rp, p, FillRule::Winding, ts, clip.as_ref());
        }
    }
    if let Some(ep) = ellipse_path(2.0, 2.0, 2.3, 1.8, 0.0) {
        pm.fill_path(&ep, &paint_solid(color_hex(if dry { "#6c5234" } else { "#b9c778" }, 1.0)), FillRule::Winding, ts, None);
    }
    lotus_dew(&mut pm, 2.0, 2.0, 39.0, if dry { 23.0 } else { 31.0 }, dry, false, ts);
    Sprite::from_pixmap(pm, ppu as f32, 0.5, 0.5)
}

fn lotus_flower_fallback(bud: bool, ppu: f64) -> Sprite {
    let mut pm = make_pixmap(84.0 * ppu, 84.0 * ppu);
    let ts = Transform::from_translate(42.0, 42.0).post_scale(ppu as f32, ppu as f32);
    let draw_petal = |pm: &mut Pixmap, angle: f32, len: f32, wide: f32, inner: bool| {
        let pts = Transform::from_rotate(angle.to_degrees()).post_concat(ts);
        let mut p = PathBuilder::new();
        p.move_to(0.0, 5.0);
        p.cubic_to(-wide, -len * 0.2, -wide * 0.5, -len * 0.8, 0.0, -len);
        p.cubic_to(wide * 0.5, -len * 0.8, wide, -len * 0.2, 0.0, 5.0);
        p.close();
        if let Some(path) = p.finish() {
            let g = paint_linear(
                0.0,
                3.0,
                0.0,
                -len,
                vec![
                    (0.0, color_hex("#e9ce9f", 1.0)),
                    (0.35, color_hex(if inner { "#fff1df" } else { "#f2d6ce" }, 1.0)),
                    (0.8, color_hex("#eba2b1", 1.0)),
                    (1.0, color_hex("#bd627f", 1.0)),
                ],
                BlendMode::SourceOver,
            );
            pm.fill_path(&path, &g, FillRule::Winding, pts, None);
            pm.stroke_path(&path, &paint_solid(color_rgba(153, 74, 100, 0.11)), &stroke_style(0.5, false), pts, None);
        }
    };
    if bud {
        let mut st = PathBuilder::new();
        st.move_to(0.0, 30.0);
        st.quad_to(4.0, 16.0, 0.0, 2.0);
        if let Some(p) = st.finish() {
            pm.stroke_path(&p, &paint_solid(color_hex("#5b7950", 1.0)), &stroke_style(2.2, true), ts, None);
        }
        draw_petal(&mut pm, -0.18, 23.0, 10.0, false);
        draw_petal(&mut pm, 0.13, 26.0, 9.0, true);
    } else {
        for i in 0..11 {
            draw_petal(&mut pm, (i as f32) / 11.0 * (TAU as f32), 35.0 + (i as f32 * 2.0).sin() * 2.0, 13.0, false);
        }
        for i in 0..8 {
            draw_petal(&mut pm, (i as f32 + 0.35) / 8.0 * (TAU as f32), 25.0, 11.0, true);
        }
        for i in 0..6 {
            draw_petal(&mut pm, (i as f32 + 0.1) / 6.0 * (TAU as f32), 15.0, 7.0, true);
        }
        if let Some(cp) = circle_path(0.0, 0.0, 6.0) {
            pm.fill_path(&cp, &paint_solid(color_hex("#ddaf55", 1.0)), FillRule::Winding, ts, None);
        }
        for i in 0..15 {
            let a = (i as f32) / 15.0 * (TAU as f32);
            if let Some(cp) = circle_path(a.cos() * 6.0, a.sin() * 6.0, 1.1) {
                pm.fill_path(&cp, &paint_solid(color_hex("#f6de87", 1.0)), FillRule::Winding, ts, None);
            }
        }
        lotus_dew(&mut pm, 0.0, 0.0, 35.0, 35.0, false, true, ts);
    }
    Sprite::from_pixmap(pm, ppu as f32, 0.5, 0.5)
}

fn lotus_pod_sprite(dry: bool, ppu: f64) -> Sprite {
    let mut pm = make_pixmap(60.0 * ppu, 86.0 * ppu);
    let ts = Transform::from_scale(ppu as f32, ppu as f32);
    let mut rnd = LcgRng::new(if dry { 263 } else { 167 });
    let noise = ValueNoise::new(if dry { 61 } else { 53 });
    let mut stem = PathBuilder::new();
    stem.move_to(25.0, 79.0);
    stem.cubic_to(32.0, 61.0, 26.0, 52.0, 29.0, 33.0);
    if let Some(p) = stem.finish() {
        pm.stroke_path(&p, &paint_solid(color_hex(if dry { "#66583f" } else { "#355747" }, 1.0)), &stroke_style(2.8, true), ts, None);
        pm.stroke_path(&p, &paint_solid(color_hex(if dry { "#b19d75" } else { "#8d9f61" }, 1.0)), &stroke_style(0.8, true), ts, None);
    }
    let mut cup = PathBuilder::new();
    cup.move_to(10.0, 22.0);
    cup.line_to(22.0, 42.0);
    cup.quad_to(30.0, 46.0, 38.0, 41.0);
    cup.line_to(50.0, 22.0);
    cup.close();
    if let Some(p) = cup.finish() {
        let g = paint_linear(
            13.0,
            13.0,
            44.0,
            38.0,
            vec![
                (0.0, color_hex(if dry { "#a69167" } else { "#859a58" }, 1.0)),
                (0.5, color_hex(if dry { "#776344" } else { "#5d753f" }, 1.0)),
                (1.0, color_hex(if dry { "#40392d" } else { "#294e3d" }, 1.0)),
            ],
            BlendMode::SourceOver,
        );
        pm.fill_path(&p, &g, FillRule::Winding, ts, None);
    }
    let mut cap = PathBuilder::new();
    for i in 0..=64 {
        let a = (i as f64) / 64.0 * TAU;
        let r = 1.0 + (a * 9.0 + 1.0).sin() * 0.025 + (a * 5.0).cos() * 0.03;
        let x = (30.0 + a.cos() * 21.0 * r) as f32;
        let y = (21.0 + a.sin() * 12.5 * r) as f32;
        if i == 0 {
            cap.move_to(x, y);
        } else {
            cap.line_to(x, y);
        }
    }
    cap.close();
    let cap_p = cap.finish().unwrap();
    let light = paint_linear(
        11.0,
        10.0,
        46.0,
        33.0,
        vec![
            (0.0, color_hex(if dry { "#c6ae7b" } else { "#b2b676" }, 1.0)),
            (0.5, color_hex(if dry { "#927d54" } else { "#819552" }, 1.0)),
            (1.0, color_hex(if dry { "#5c523b" } else { "#486740" }, 1.0)),
        ],
        BlendMode::SourceOver,
    );
    pm.fill_path(&cap_p, &light, FillRule::Winding, ts, None);
    let clip = clip_mask_from_path(pm.width(), pm.height(), &cap_p, ts);
    for _ in 0..190 {
        let x = 8.0 + rnd.next_f64() * 44.0;
        let y = 7.0 + rnd.next_f64() * 29.0;
        let v = noise.sample(x * 0.32, y * 0.38);
        let c = if v > 0.5 {
            color_rgba(205, 197, 131, 0.17)
        } else {
            color_rgba(36, 58, 40, 0.23)
        };
        let lw = (0.4 + rnd.next_f64() * 1.2) as f32;
        let mut pb = PathBuilder::new();
        pb.move_to(x as f32, y as f32);
        pb.line_to((x + 1.0 + rnd.next_f64() * 2.0) as f32, (y - 0.5 - rnd.next_f64()) as f32);
        if let Some(p) = pb.finish() {
            pm.stroke_path(&p, &paint_solid(c), &stroke_style(lw, false), ts, clip.as_ref());
        }
    }
    for (x, y) in [(20.0f32, 19.0f32), (29.0, 14.0), (40.0, 18.0), (18.0, 25.0), (30.0, 24.0), (40.0, 27.0)] {
        let h = paint_radial(
            x - 0.4,
            y + 0.5,
            x,
            y,
            3.6,
            vec![
                (0.0, color_hex(if dry { "#2e2d25" } else { "#253e30" }, 1.0)),
                (0.65, color_hex(if dry { "#594d32" } else { "#47613b" }, 1.0)),
                (1.0, color_hex(if dry { "#a39161" } else { "#92a25c" }, 1.0)),
            ],
            BlendMode::SourceOver,
        );
        if let Some(ep) = ellipse_path(x, y, 3.2, 2.7, -0.2) {
            pm.fill_path(&ep, &h, FillRule::Winding, ts, clip.as_ref());
        }
    }
    Sprite::from_pixmap(pm, ppu as f32, 0.5, 0.72)
}

fn lotus_stem_sprite(ppu: f64) -> Sprite {
    let mut pm = make_pixmap(68.0 * ppu, 94.0 * ppu);
    let ts = Transform::from_scale(ppu as f32, ppu as f32);
    let mut p1 = PathBuilder::new();
    p1.move_to(22.0, 86.0);
    p1.cubic_to(20.0, 57.0, 34.0, 40.0, 29.0, 18.0);
    p1.line_to(42.0, 10.0);
    if let Some(p) = p1.finish() {
        pm.stroke_path(&p, &paint_solid(color_hex("#8e7755", 1.0)), &stroke_style(2.4, true), ts, None);
    }
    let mut p2 = PathBuilder::new();
    p2.move_to(45.0, 87.0);
    p2.quad_to(39.0, 58.0, 51.0, 34.0);
    p2.line_to(43.0, 28.0);
    if let Some(p) = p2.finish() {
        pm.stroke_path(&p, &paint_solid(color_hex("#8e7755", 1.0)), &stroke_style(2.4, true), ts, None);
    }
    let mut p3 = PathBuilder::new();
    p3.move_to(21.0, 84.0);
    p3.quad_to(24.0, 49.0, 29.0, 24.0);
    if let Some(p) = p3.finish() {
        pm.stroke_path(&p, &paint_solid(color_rgba(226, 216, 186, 0.65)), &stroke_style(0.65, true), ts, None);
    }
    Sprite::from_pixmap(pm, ppu as f32, 0.5, 0.86)
}

fn lantern_sprite(ppu: f64) -> Sprite {
    let mut pm = make_pixmap(60.0 * ppu, 60.0 * ppu);
    let ts = Transform::from_translate(30.0, 30.0).post_scale(ppu as f32, ppu as f32);
    let mut rnd = LcgRng::new(613);
    let noise = ValueNoise::new(37);
    let draw_petal = |pm: &mut Pixmap, angle: f32, len: f32, wide: f32, inner: bool, alpha: f32| {
        let pts = Transform::from_rotate(angle.to_degrees()).post_concat(ts);
        let mut p = PathBuilder::new();
        p.move_to(0.0, 3.5);
        p.cubic_to(-wide, -len * 0.12, -wide * 0.95, -len * 0.62, -wide * 0.38, -len * 0.86);
        p.quad_to(0.0, -len, wide * 0.38, -len * 0.86);
        p.cubic_to(wide * 0.95, -len * 0.62, wide, -len * 0.12, 0.0, 3.5);
        p.close();
        if let Some(path) = p.finish() {
            let stops = if inner {
                vec![
                    (0.0, color_hex("#fdeed9", alpha)),
                    (0.5, color_hex("#f7d2ba", alpha)),
                    (1.0, color_hex("#e9ab90", alpha)),
                ]
            } else {
                vec![
                    (0.0, color_hex("#f2d8c6", alpha)),
                    (0.45, color_hex("#ecc0ac", alpha)),
                    (0.8, color_hex("#dc9c8a", alpha)),
                    (1.0, color_hex("#c98477", alpha)),
                ]
            };
            let g = paint_linear(0.0, 3.5, 0.0, -len, stops, BlendMode::SourceOver);
            pm.fill_path(&path, &g, FillRule::Winding, pts, None);
            let mut fold = PathBuilder::new();
            fold.move_to(0.0, 1.5);
            fold.quad_to(wide * 0.1, -len * 0.45, 0.0, -len * 0.88);
            if let Some(fp) = fold.finish() {
                pm.stroke_path(&fp, &paint_solid(color_rgba(140, 82, 68, alpha * 0.38)), &stroke_style(0.45, false), pts, None);
            }
            pm.stroke_path(&path, &paint_solid(color_rgba(255, 247, 230, alpha * 0.32)), &stroke_style(0.6, false), pts, None);
        }
    };
    for i in 0..8 {
        draw_petal(&mut pm, (i as f32) / 8.0 * (TAU as f32) + 0.1, 20.0 + (i as f32 * 1.7).sin() * 1.4, 8.4, false, 0.94);
    }
    for i in 0..6 {
        draw_petal(&mut pm, (i as f32 + 0.45) / 6.0 * (TAU as f32), 13.0, 6.2, true, 0.92);
    }
    let glow = paint_radial(
        0.0,
        0.0,
        0.0,
        0.0,
        8.0,
        vec![
            (0.0, color_rgba(255, 236, 186, 0.85)),
            (0.42, color_rgba(247, 197, 130, 0.45)),
            (1.0, color_rgba(226, 164, 102, 0.0)),
        ],
        BlendMode::SourceOver,
    );
    if let Some(cp) = circle_path(0.0, 0.0, 8.0) {
        pm.fill_path(&cp, &glow, FillRule::Winding, ts, None);
    }
    if let Some(cp) = circle_path(0.0, 0.0, 1.7) {
        pm.fill_path(&cp, &paint_solid(color_rgba(255, 242, 204, 0.9)), FillRule::Winding, ts, None);
    }
    for _ in 0..150 {
        let a = rnd.angle();
        let r = rnd.next_f64().sqrt() * 20.0;
        let x = (a.cos() * r) as f32;
        let y = (a.sin() * r) as f32;
        let c = if noise.sample(x as f64 * 0.22, y as f64 * 0.22) > 0.5 {
            color_rgba(255, 246, 226, 0.06)
        } else {
            color_rgba(122, 74, 60, 0.06)
        };
        if let Some(rp) = rect_path(x, y, 0.8, 0.8) {
            pm.fill_path(&rp, &paint_solid(c), FillRule::Winding, ts, None);
        }
    }
    let w = pm.width() as usize;
    let h = pm.height() as usize;
    let soft = blur_premul_rgba(pm.data(), w, h, (0.8 * ppu) as f32);
    Sprite {
        width: w as u32,
        height: h as u32,
        data: soft,
        ppu: ppu as f32,
        px: 0.5,
        py: 0.5,
    }
}

fn leaf_water_sprite(ppu: f64) -> Sprite {
    let mut pm = make_pixmap(56.0 * ppu, 42.0 * ppu);
    let ts = Transform::from_translate(28.0, 21.0).post_scale(ppu as f32, ppu as f32);
    let mut pb = PathBuilder::new();
    for i in 0..=48 {
        let a = (i as f64) / 48.0 * TAU;
        let r = 1.0 + (a * 3.0 + 1.2).sin() * 0.04 + (a * 5.0).cos() * 0.03;
        let x = (a.cos() * 20.0 * r) as f32;
        let y = (a.sin() * 13.0 * r) as f32;
        if i == 0 {
            pb.move_to(x, y);
        } else {
            pb.line_to(x, y);
        }
    }
    pb.close();
    let path = pb.finish().unwrap();
    let g = paint_linear(
        0.0,
        -13.0,
        0.0,
        13.0,
        vec![
            (0.0, color_rgba(214, 238, 232, 0.68)),
            (0.45, color_rgba(150, 190, 183, 0.56)),
            (1.0, color_rgba(92, 137, 132, 0.6)),
        ],
        BlendMode::SourceOver,
    );
    pm.fill_path(&path, &g, FillRule::Winding, ts, None);
    let clip = clip_mask_from_path(pm.width(), pm.height(), &path, ts);
    let sky = paint_linear(
        0.0,
        -13.0,
        0.0,
        2.0,
        vec![(0.0, color_rgba(238, 249, 242, 0.5)), (1.0, color_rgba(238, 249, 242, 0.0))],
        BlendMode::SourceOver,
    );
    if let Some(rp) = rect_path(-22.0, -14.0, 44.0, 18.0) {
        pm.fill_path(&rp, &sky, FillRule::Winding, ts, clip.as_ref());
    }
    let dark = paint_linear(
        0.0,
        3.0,
        0.0,
        13.0,
        vec![(0.0, color_rgba(36, 74, 72, 0.0)), (1.0, color_rgba(28, 60, 58, 0.32))],
        BlendMode::SourceOver,
    );
    if let Some(rp) = rect_path(-22.0, 2.0, 44.0, 12.0) {
        pm.fill_path(&rp, &dark, FillRule::Winding, ts, clip.as_ref());
    }
    pm.stroke_path(&path, &paint_solid(color_rgba(228, 248, 240, 0.55)), &stroke_style(1.1, false), ts, None);
    if let Some(ep) = ellipse_path(-3.0, -3.5, 6.5, 2.4, -0.35) {
        pm.stroke_path(&ep, &paint_solid(color_rgba(255, 255, 250, 0.75)), &stroke_style(0.5, false), ts, None);
    }
    if let Some(ep) = ellipse_path(2.5, 1.0, 1.6, 0.9, -0.3) {
        pm.fill_path(&ep, &paint_solid(color_rgba(255, 255, 250, 0.8)), FillRule::Winding, ts, None);
    }
    Sprite::from_pixmap(pm, ppu as f32, 0.5, 0.5)
}

/// Repaint the original lotus cutouts (`assets/lotus-original.png`) matching `art.js::originalLotusSprites`.
pub fn original_lotus_sprites(rgba_straight: &[u8], img_w: u32, img_h: u32) -> HashMap<String, Sprite> {
    let mut sprites = HashMap::new();
    let names = ["lotusLeaf", "lotusYellowLeaf", "lotusDryLeaf", "lotusFlower", "lotusBud"];
    for (i, &name) in names.iter().enumerate() {
        let w = if i < 3 { 192usize } else { 168usize };
        let h = if i < 3 { 160usize } else { 168usize };
        let src_x0 = i * 192 + (192 - w) / 2;
        let mut cut_straight = vec![0u8; w * h * 4];
        for y in 0..h {
            if y as u32 >= img_h {
                break;
            }
            for x in 0..w {
                let sx = src_x0 + x;
                if sx as u32 >= img_w {
                    continue;
                }
                let si = (y * img_w as usize + sx) * 4;
                let di = (y * w + x) * 4;
                cut_straight[di..di + 4].copy_from_slice(&rgba_straight[si..si + 4]);
            }
        }
        // Build blurred version for soft tone mapping
        let blurred = blur_premul_rgba(&cut_straight, w, h, 3.0);
        let leaf = i < 3;
        let noise = ValueNoise::new(47 + (i as u32) * 29);
        let tones: [[f64; 3]; 3] = match i {
            2 => [[40.0, 44.0, 39.0], [99.0, 83.0, 57.0], [166.0, 141.0, 86.0]],
            1 => [[34.0, 62.0, 50.0], [119.0, 121.0, 57.0], [189.0, 166.0, 89.0]],
            _ => [[13.0, 48.0, 46.0], [31.0, 86.0, 73.0], [111.0, 162.0, 91.0]],
        };
        let mut premul = vec![0u8; w * h * 4];
        for y in 0..h {
            for x in 0..w {
                let idx = (y * w + x) * 4;
                let a = cut_straight[idx + 3];
                if a == 0 {
                    continue;
                }
                let nx = (x as f64 - w as f64 * 0.49) / (w as f64 * 0.44);
                let ny = (y as f64 - h as f64 * 0.52) / (h as f64 * 0.43);
                let ang = ny.atan2(nx);
                let r = nx.hypot(ny);
                let br = blurred[idx] as f64;
                let bg = blurred[idx + 1] as f64;
                let bb = blurred[idx + 2] as f64;
                let luma = (br * 0.3 + bg * 0.59 + bb * 0.11) / 255.0;
                let brush = (noise.sample(x as f64 / 11.0, y as f64 / 8.0) * 6.0).floor() / 5.0 - 0.5;
                let rgb = if leaf {
                    let fold = (ang * 13.0 + r * 2.0).cos() * 0.011 + (ang * 6.0 - r * 3.0).sin() * 0.008;
                    let q = clamp01(
                        0.53 - nx * 0.13 - ny * 0.18 + fold + brush * 0.08 + (luma - 0.4) * 0.065
                            - smooth(0.83, 1.12, r) * 0.17,
                    );
                    let (k, t) = if q < 0.5 { (0, q * 2.0) } else { (1, q * 2.0 - 1.0) };
                    let grain = (noise.sample(x as f64 / 2.5, y as f64 / 3.0) - 0.5) * 2.0;
                    [
                        mix(tones[k][0], tones[k + 1][0], t) + grain,
                        mix(tones[k][1], tones[k + 1][1], t) + grain,
                        mix(tones[k][2], tones[k + 1][2], t) + grain,
                    ]
                } else {
                    let green = bg > br * 1.06 && (y as f64) > (h as f64) * 0.48;
                    let gold = br > bb * 1.3 && bg > bb * 1.18;
                    let colors = if green {
                        [[27.0, 61.0, 49.0], [108.0, 137.0, 78.0]]
                    } else if gold {
                        [[145.0, 111.0, 52.0], [230.0, 204.0, 113.0]]
                    } else {
                        [[115.0, 65.0, 87.0], [246.0, 220.0, 212.0]]
                    };
                    let q = clamp01((luma - 0.21) / 0.69 + brush * 0.025 - nx * 0.045 - ny * 0.035);
                    let blend_k = if gold || green { 0.1 } else { 0.15 };
                    let grain = (noise.sample(x as f64 / 3.0, y as f64 / 4.0) - 0.5) * 1.5;
                    [
                        mix(mix(colors[0][0], colors[1][0], q), br, blend_k) + grain,
                        mix(mix(colors[0][1], colors[1][1], q), bg, blend_k) + grain,
                        mix(mix(colors[0][2], colors[1][2], q), bb, blend_k) + grain,
                    ]
                };
                let p = premul_u8(rgb[0], rgb[1], rgb[2], a as f64 / 255.0);
                premul[idx..idx + 4].copy_from_slice(&p);
            }
        }
        let mut pm = pixmap_from_premul(w as u32, h as u32, premul);
        if leaf {
            let mut rnd = LcgRng::new(93);
            let cx = w as f32 * 0.49;
            let cy = h as f32 * 0.52;
            let mut vp = paint_solid(if i == 2 {
                color_rgba(194, 173, 118, 0.04)
            } else {
                color_rgba(192, 211, 130, 0.045)
            });
            vp.blend_mode = BlendMode::SourceAtop;
            for j in 0..16 {
                let a = (j as f64) / 16.0 * TAU + 0.04;
                let ex = (a.cos() * w as f64 * 0.44) as f32;
                let ey = (a.sin() * h as f64 * 0.42) as f32;
                let lw = (0.75 + rnd.next_f64() * 0.2) as f32;
                let mut pb = PathBuilder::new();
                pb.move_to(cx, cy);
                pb.quad_to(cx + ex * 0.5 - ey * 0.035, cy + ey * 0.48 + ex * 0.025, cx + ex * 0.94, cy + ey * 0.94);
                if let Some(p) = pb.finish() {
                    pm.stroke_path(&p, &vp, &stroke_style(lw, true), Transform::identity(), None);
                }
                for k in 1..6 {
                    let t = k as f32 / 7.0;
                    let px = cx + ex * t;
                    let py = cy + ey * t;
                    let side = if k % 2 != 0 { 1.0f32 } else { -1.0 };
                    let mut sp = paint_solid(if k % 3 != 0 {
                        color_rgba(174, 196, 118, 0.02)
                    } else {
                        color_rgba(8, 46, 45, 0.03)
                    });
                    sp.blend_mode = BlendMode::SourceAtop;
                    let lw2 = (1.2 + rnd.next_f64()) as f32;
                    let mut pb2 = PathBuilder::new();
                    pb2.move_to(px, py);
                    pb2.line_to(px + ex * 0.07 - ey * side * 0.09, py + ey * 0.07 + ex * side * 0.06);
                    if let Some(p) = pb2.finish() {
                        pm.stroke_path(&p, &sp, &stroke_style(lw2, true), Transform::identity(), None);
                    }
                }
            }
            let mut center_p = paint_solid(color_hex(if i == 2 { "#99825b" } else { "#9eae6e" }, 1.0));
            center_p.blend_mode = BlendMode::SourceAtop;
            if let Some(ep) = ellipse_path(cx, cy, 3.0, 2.0, -0.3) {
                pm.fill_path(&ep, &center_p, FillRule::Winding, Transform::identity(), None);
            }
            lotus_dew(&mut pm, cx, cy, w as f32 * 0.44, h as f32 * 0.42, i == 2, false, Transform::identity());
        } else if i == 3 {
            lotus_dew(&mut pm, w as f32 * 0.5, h as f32 * 0.5, w as f32 * 0.43, h as f32 * 0.43, false, true, Transform::identity());
        }

        let (final_pm, py) = if i == 3 {
            let mut tall = Pixmap::new(w as u32, 208).unwrap();
            let mut st = PathBuilder::new();
            st.move_to(85.0, 188.0);
            st.cubic_to(82.0, 170.0, 91.0, 151.0, 83.0, 126.0);
            if let Some(p) = st.finish() {
                tall.stroke_path(&p, &paint_solid(color_hex("#264f43", 1.0)), &stroke_style(4.0, true), Transform::identity(), None);
                tall.stroke_path(&p, &paint_solid(color_hex("#839b65", 1.0)), &stroke_style(1.2, true), Transform::identity(), None);
            }
            tall.draw_pixmap(0, 0, pm.as_ref(), &tiny_skia::PixmapPaint::default(), Transform::identity(), None);
            (tall, 0.86f32)
        } else {
            (pm, if i == 4 { 0.82 } else { 0.5 })
        };
        sprites.insert(name.to_string(), Sprite::from_pixmap(final_pm, 2.0, 0.5, py));
    }
    sprites
}

#[derive(Debug, Clone, Deserialize)]
pub struct DrifterDef {
    pub sprite: String,
    pub ix: f64,
    pub iy: f64,
    pub w: u32,
    pub h: u32,
    pub tx: u32,
    pub ty: u32,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct DrifterCatalog {
    #[serde(default)]
    pub spring: Vec<DrifterDef>,
    #[serde(default)]
    pub summer: Vec<DrifterDef>,
    #[serde(default)]
    pub autumn: Vec<DrifterDef>,
    #[serde(default)]
    pub winter: Vec<DrifterDef>,
}

impl DrifterCatalog {
    pub fn for_season(&self, season: moyu_core::Season) -> &[DrifterDef] {
        match season {
            moyu_core::Season::Spring => &self.spring,
            moyu_core::Season::Summer => &self.summer,
            moyu_core::Season::Autumn => &self.autumn,
            moyu_core::Season::Winter => &self.winter,
        }
    }
}

pub fn drifting_sprites(rgba_straight: &[u8], img_w: u32, img_h: u32, catalog: &DrifterCatalog) -> HashMap<String, Sprite> {
    let mut out = HashMap::new();
    for list in [&catalog.spring, &catalog.summer, &catalog.autumn, &catalog.winter] {
        for d in list {
            let mut straight = vec![0u8; (d.w * d.h * 4) as usize];
            for y in 0..d.h {
                let sy = d.ty + y;
                if sy >= img_h {
                    continue;
                }
                for x in 0..d.w {
                    let sx = d.tx + x;
                    if sx >= img_w {
                        continue;
                    }
                    let si = ((sy * img_w + sx) * 4) as usize;
                    let di = ((y * d.w + x) * 4) as usize;
                    straight[di..di + 4].copy_from_slice(&rgba_straight[si..si + 4]);
                }
            }
            out.insert(
                d.sprite.clone(),
                Sprite::from_straight_rgba(d.w, d.h, &straight, 1.0, 0.5, 0.5),
            );
        }
    }
    out
}

pub fn build_misc_sprites(
    lotus_png: Option<(&[u8], u32, u32)>,
    drifting_png: Option<(&[u8], u32, u32, &DrifterCatalog)>,
) -> HashMap<String, Sprite> {
    let mut s = HashMap::new();
    s.insert("fin".into(), fin_sprite(4.0, false, FinStyle::Koi));
    s.insert("finMoto".into(), fin_sprite(4.0, true, FinStyle::Koi));
    s.insert("finRound".into(), fin_sprite(4.0, false, FinStyle::Round));
    s.insert("finLong".into(), fin_sprite(4.0, false, FinStyle::Long));
    s.insert("finSmall".into(), fin_sprite(4.0, false, FinStyle::Small));
    s.insert("finPointed".into(), fin_sprite(4.0, false, FinStyle::Pointed));
    s.insert("finDragon".into(), fin_sprite(4.0, false, FinStyle::Dragon));

    s.insert("pellet".into(), pellet_sprite());
    s.insert("dot".into(), dot_sprite());
    s.insert("flake".into(), flake_sprite());
    s.insert("streak".into(), streak_sprite());
    s.insert("ring".into(), ring_sprite());
    s.insert("petal".into(), petal_sprite(4.0));

    s.insert("lotusLeaf".into(), lotus_leaf_fallback("green", 2.0));
    s.insert("lotusYellowLeaf".into(), lotus_leaf_fallback("yellow", 2.0));
    s.insert("lotusDryLeaf".into(), lotus_leaf_fallback("dry", 2.0));
    s.insert("lotusFlower".into(), lotus_flower_fallback(false, 2.0));
    s.insert("lotusBud".into(), lotus_flower_fallback(true, 2.0));
    s.insert("lotusPod".into(), lotus_pod_sprite(false, 2.0));
    s.insert("lotusDryPod".into(), lotus_pod_sprite(true, 2.0));
    s.insert("lotusStem".into(), lotus_stem_sprite(2.0));
    s.insert("lantern".into(), lantern_sprite(2.0));
    s.insert("leafWater".into(), leaf_water_sprite(2.0));

    for v in 0..TURTLE_SPECIES.len() {
        for (k, sp) in turtle_sprites(v, 4.0) {
            s.insert(k, sp);
        }
    }
    for b in 0..3 {
        let (wing, body) = butterfly_sprites(b, 3.2);
        s.insert(format!("bf{b}_wing"), wing);
        s.insert(format!("bf{b}_body"), body);
    }
    for d in 0..2 {
        let (body, wing) = dragonfly_sprites(d, 4.0);
        s.insert(format!("df{d}_body"), body);
        s.insert(format!("df{d}_wing"), wing);
    }
    for v in 0..2 {
        for (k, sp) in crab_sprites(v, 6.0) {
            s.insert(k, sp);
        }
    }
    if let Some((rgba, w, h)) = lotus_png {
        for (k, sp) in original_lotus_sprites(rgba, w, h) {
            s.insert(k, sp);
        }
    }
    if let Some((rgba, w, h, cat)) = drifting_png {
        for (k, sp) in drifting_sprites(rgba, w, h, cat) {
            s.insert(k, sp);
        }
    }
    s
}
