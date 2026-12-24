use cosmic_text::{
    Align, Attrs, Buffer, Color as CtColor, Family, FontSystem, Metrics, Shaping, SwashCache,
    Weight, Wrap,
};
use tiny_skia::{
    Color, FillRule, GradientStop, LineCap, LineJoin, LinearGradient, Mask, Paint, Path,
    PathBuilder, Pixmap, PixmapPaint, Point, RadialGradient, SpreadMode, Stroke, Transform,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextStyle {
    Sans,
    SansLight,
    SansMedium,
    Serif,
    SerifMedium,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IconKind {
    Feed,
    Fish,
    Turtle,
    Sun,
    Cloud,
    Rain,
    Snow,
    Moon,
    SoundOn,
    SoundOff,
    Zen,
    Collapse,
    Expand,
    Sliders,
    Close,
    ChevronDown,
    Refresh,
    Brush,
    Check,
    Plus,
    Trash,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    pub const fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x, y, w, h }
    }

    pub fn contains(&self, px: f32, py: f32) -> bool {
        px >= self.x && px <= self.x + self.w && py >= self.y && py <= self.y + self.h
    }

    pub fn inset(&self, dx: f32, dy: f32) -> Self {
        Self {
            x: self.x + dx,
            y: self.y + dy,
            w: (self.w - dx * 2.0).max(0.0),
            h: (self.h - dy * 2.0).max(0.0),
        }
    }
}

#[inline]
pub fn rgba(r: u8, g: u8, b: u8, a: u8) -> Color {
    Color::from_rgba8(r, g, b, a)
}

#[inline]
pub fn hex_rgba(hex: u32, a: u8) -> Color {
    rgba(((hex >> 16) & 0xFF) as u8, ((hex >> 8) & 0xFF) as u8, (hex & 0xFF) as u8, a)
}

/// Hand-crafted HiDPI vector + typography canvas (tiny-skia + cosmic-text).
pub struct UiCanvas {
    pub pixmap: Pixmap,
    pub width: f32,
    pub height: f32,
    pub scale: f32,
    pub font_system: FontSystem,
    pub swash_cache: SwashCache,
    serif_family: Option<String>,
    sans_family: Option<String>,
    /// Subtle baked organic rice-paper speckle tile (128x128 premultiplied RGBA).
    paper_grain: Pixmap,
}

impl UiCanvas {
    pub fn new(width: f32, height: f32, scale: f32) -> Self {
        let scale = scale.clamp(1.0, 3.0);
        let pw = (width * scale).round().max(1.0) as u32;
        let ph = (height * scale).round().max(1.0) as u32;
        let font_system = FontSystem::new();
        let (serif_family, sans_family) = detect_cjk_families(&font_system);
        let paper_grain = build_paper_grain_tile();
        Self {
            pixmap: Pixmap::new(pw, ph).expect("ui pixmap"),
            width,
            height,
            scale,
            font_system,
            swash_cache: SwashCache::new(),
            serif_family,
            sans_family,
            paper_grain,
        }
    }

    pub fn resize(&mut self, width: f32, height: f32, scale: f32) {
        let scale = scale.clamp(1.0, 3.0);
        let pw = (width * scale).round().max(1.0) as u32;
        let ph = (height * scale).round().max(1.0) as u32;
        self.width = width;
        self.height = height;
        self.scale = scale;
        if self.pixmap.width() != pw || self.pixmap.height() != ph {
            self.pixmap = Pixmap::new(pw, ph).expect("ui pixmap resize");
        }
    }

    pub fn clear(&mut self) {
        self.pixmap.data_mut().fill(0);
    }

    pub fn pixel_size(&self) -> (u32, u32) {
        (self.pixmap.width(), self.pixmap.height())
    }

    pub fn bytes(&self) -> &[u8] {
        self.pixmap.data()
    }

    fn xf(&self) -> Transform {
        Transform::from_scale(self.scale, self.scale)
    }

    pub fn make_clip(&self, rect: Rect, radius: f32) -> Option<Mask> {
        let sp = rounded_rect_path(
            Rect::new(rect.x * self.scale, rect.y * self.scale, rect.w * self.scale, rect.h * self.scale),
            radius * self.scale,
        )?;
        let mut mask = Mask::new(self.pixmap.width(), self.pixmap.height())?;
        mask.fill_path(&sp, FillRule::Winding, true, Transform::identity());
        Some(mask)
    }

    pub fn fill_rect(&mut self, rect: Rect, color: Color, clip: Option<&Mask>) {
        if let Some(p) = rect_path(rect) {
            let mut paint = Paint::default();
            paint.set_color(color);
            paint.anti_alias = true;
            self.pixmap.fill_path(&p, &paint, FillRule::Winding, self.xf(), clip);
        }
    }

    pub fn fill_rounded_rect(&mut self, rect: Rect, radius: f32, color: Color, clip: Option<&Mask>) {
        if let Some(p) = rounded_rect_path(rect, radius) {
            let mut paint = Paint::default();
            paint.set_color(color);
            paint.anti_alias = true;
            self.pixmap.fill_path(&p, &paint, FillRule::Winding, self.xf(), clip);
        }
    }

    pub fn stroke_rounded_rect(
        &mut self,
        rect: Rect,
        radius: f32,
        width: f32,
        color: Color,
        clip: Option<&Mask>,
    ) {
        if let Some(p) = rounded_rect_path(rect, radius) {
            let mut paint = Paint::default();
            paint.set_color(color);
            paint.anti_alias = true;
            let stroke = Stroke {
                width,
                line_cap: LineCap::Round,
                line_join: LineJoin::Round,
                ..Default::default()
            };
            self.pixmap.stroke_path(&p, &paint, &stroke, self.xf(), clip);
        }
    }

    /// Multi-ring ultra-soft ambient shadow matching editorial rice-paper elevation.
    pub fn shadow_rounded_rect(&mut self, rect: Rect, radius: f32, spread: f32, y_off: f32, alpha: u8) {
        let layers = [
            (spread * 1.00, y_off * 1.00, (alpha as f32 * 0.16) as u8),
            (spread * 0.68, y_off * 0.72, (alpha as f32 * 0.24) as u8),
            (spread * 0.42, y_off * 0.48, (alpha as f32 * 0.34) as u8),
            (spread * 0.20, y_off * 0.26, (alpha as f32 * 0.46) as u8),
        ];
        for (s, dy, a) in layers {
            if a == 0 {
                continue;
            }
            let r = Rect::new(rect.x - s * 0.6, rect.y + dy - s * 0.35, rect.w + s * 1.2, rect.h + s * 1.1);
            self.fill_rounded_rect(r, radius + s * 0.45, rgba(22, 43, 50, a), None);
        }
    }

    /// Signature Xuan rice-paper card: subtle warm vertical paper gradient, fine organic fiber grain,
    /// inner top sheen, crisp hairline border, and soft ambient shadow.
    pub fn draw_rice_paper_card(
        &mut self,
        rect: Rect,
        radius: f32,
        night: bool,
        translucent: bool,
        elevated: bool,
    ) {
        if elevated {
            self.shadow_rounded_rect(rect, radius, 26.0, 14.0, 68);
        } else {
            self.shadow_rounded_rect(rect, radius, 14.0, 5.0, 44);
        }

        let (top_c, bot_c, border_c) = if night {
            let a = if translucent { 228 } else { 246 };
            (rgba(222, 230, 222, a), rgba(208, 218, 211, a), rgba(247, 250, 240, 118))
        } else {
            let a = if translucent { 224 } else { 248 };
            (rgba(247, 245, 234, a), rgba(238, 240, 225, a), rgba(255, 254, 246, 175))
        };

        if let Some(p) = rounded_rect_path(rect, radius) {
            let mut paint = Paint::default();
            paint.anti_alias = true;
            if let Some(grad) = LinearGradient::new(
                Point::from_xy(rect.x, rect.y),
                Point::from_xy(rect.x, rect.y + rect.h),
                vec![GradientStop::new(0.0, top_c), GradientStop::new(1.0, bot_c)],
                SpreadMode::Pad,
                Transform::identity(),
            ) {
                paint.shader = grad;
            } else {
                paint.set_color(top_c);
            }
            self.pixmap.fill_path(&p, &paint, FillRule::Winding, self.xf(), None);
        }

        // Subtle organic Xuan paper grain tiled inside the rounded silhouette
        if let Some(clip) = self.make_clip(rect, radius) {
            let tile_w = self.paper_grain.width() as f32 / self.scale;
            let tile_h = self.paper_grain.height() as f32 / self.scale;
            let mut pp = PixmapPaint::default();
            pp.opacity = if night { 0.35 } else { 0.55 };
            let mut y = rect.y;
            while y < rect.y + rect.h {
                let mut x = rect.x;
                while x < rect.x + rect.w {
                    self.pixmap.draw_pixmap(
                        (x * self.scale).round() as i32,
                        (y * self.scale).round() as i32,
                        self.paper_grain.as_ref(),
                        &pp,
                        Transform::identity(),
                        Some(&clip),
                    );
                    x += tile_w;
                }
                y += tile_h;
            }
        }

        // Hairline warm ink/ivory rim
        self.stroke_rounded_rect(rect.inset(0.5, 0.5), (radius - 0.5).max(0.0), 1.0, border_c, None);
        self.stroke_rounded_rect(
            rect.inset(0.25, 0.25),
            radius,
            0.75,
            rgba(114, 131, 101, if night { 50 } else { 42 }),
            None,
        );
    }

    pub fn fill_radial_pond_preview(&mut self, rect: Rect, radius: f32, clip: Option<&Mask>) {
        if let Some(p) = rounded_rect_path(rect, radius) {
            let mut paint = Paint::default();
            paint.anti_alias = true;
            let cx = rect.x + rect.w * 0.5;
            let cy = rect.y + rect.h * 0.5;
            let rad = rect.w.max(rect.h) * 0.58;
            if let Some(grad) = RadialGradient::new(
                Point::from_xy(cx, cy),
                Point::from_xy(cx, cy),
                rad,
                vec![
                    GradientStop::new(0.0, hex_rgba(0xb4c6b2, 255)),
                    GradientStop::new(1.0, hex_rgba(0x8ea696, 255)),
                ],
                SpreadMode::Pad,
                Transform::identity(),
            ) {
                paint.shader = grad;
            }
            self.pixmap.fill_path(&p, &paint, FillRule::Winding, self.xf(), clip);
        }
    }

    pub fn fill_circle(&mut self, cx: f32, cy: f32, r: f32, color: Color, clip: Option<&Mask>) {
        if let Some(p) = PathBuilder::from_circle(cx, cy, r) {
            let mut paint = Paint::default();
            paint.set_color(color);
            paint.anti_alias = true;
            self.pixmap.fill_path(&p, &paint, FillRule::Winding, self.xf(), clip);
        }
    }

    pub fn stroke_circle(
        &mut self,
        cx: f32,
        cy: f32,
        r: f32,
        width: f32,
        color: Color,
        clip: Option<&Mask>,
    ) {
        if let Some(p) = PathBuilder::from_circle(cx, cy, r) {
            let mut paint = Paint::default();
            paint.set_color(color);
            paint.anti_alias = true;
            let stroke = Stroke { width, ..Default::default() };
            self.pixmap.stroke_path(&p, &paint, &stroke, self.xf(), clip);
        }
    }

    pub fn draw_line(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, width: f32, color: Color, clip: Option<&Mask>) {
        let mut pb = PathBuilder::new();
        pb.move_to(x0, y0);
        pb.line_to(x1, y1);
        if let Some(p) = pb.finish() {
            let mut paint = Paint::default();
            paint.set_color(color);
            paint.anti_alias = true;
            let stroke = Stroke { width, line_cap: LineCap::Round, ..Default::default() };
            self.pixmap.stroke_path(&p, &paint, &stroke, self.xf(), clip);
        }
    }

    /// Blit a premultiplied Pixmap scaled to cover/fit `rect`, optionally clipped to rounded corners.
    pub fn draw_pixmap_fit(&mut self, src: &Pixmap, rect: Rect, radius: f32, cover: bool, outer_clip: Option<&Mask>) {
        let sw = src.width() as f32;
        let sh = src.height() as f32;
        if sw <= 0.0 || sh <= 0.0 || rect.w <= 0.0 || rect.h <= 0.0 {
            return;
        }
        let dw = rect.w * self.scale;
        let dh = rect.h * self.scale;
        let s = if cover { (dw / sw).max(dh / sh) } else { (dw / sw).min(dh / sh) };
        let ox = rect.x * self.scale + (dw - sw * s) * 0.5;
        let oy = rect.y * self.scale + (dh - sh * s) * 0.5;

        let local_clip = if radius > 0.0 { self.make_clip(rect, radius) } else { None };
        let clip_ref = local_clip.as_ref().or(outer_clip);
        let mut pp = PixmapPaint::default();
        pp.quality = tiny_skia::FilterQuality::Bilinear;
        let xf = Transform::from_row(s, 0.0, 0.0, s, ox, oy);
        self.pixmap.draw_pixmap(0, 0, src.as_ref(), &pp, xf, clip_ref);
    }

    /// Draw crisp HiDPI shaped text via `cosmic-text` onto the premultiplied Pixmap.
    pub fn draw_text(
        &mut self,
        text: &str,
        rect: Rect,
        size: f32,
        style: TextStyle,
        align: Align,
        color: Color,
        clip_rect: Option<Rect>,
    ) {
        if text.is_empty() || rect.w <= 1.0 || rect.h <= 1.0 {
            return;
        }
        let px_size = (size * self.scale).max(6.0);
        let line_h = (px_size * 1.32).round();
        let mut buf = Buffer::new(&mut self.font_system, Metrics::new(px_size, line_h));
        buf.set_wrap(&mut self.font_system, Wrap::WordOrGlyph);
        buf.set_size(&mut self.font_system, Some(rect.w * self.scale), Some(rect.h * self.scale));

        let mut attrs = match style {
            TextStyle::Serif | TextStyle::SerifMedium => {
                let mut a = Attrs::new();
                a = match &self.serif_family {
                    Some(name) => a.family(Family::Name(name)),
                    None => a.family(Family::Serif),
                };
                if style == TextStyle::SerifMedium {
                    a = a.weight(Weight::MEDIUM);
                }
                a
            }
            TextStyle::Sans | TextStyle::SansLight | TextStyle::SansMedium => {
                let mut a = Attrs::new();
                a = match &self.sans_family {
                    Some(name) => a.family(Family::Name(name)),
                    None => a.family(Family::SansSerif),
                };
                match style {
                    TextStyle::SansLight => a = a.weight(Weight::LIGHT),
                    TextStyle::SansMedium => a = a.weight(Weight::MEDIUM),
                    _ => {}
                }
                a
            }
        };
        let cr = (color.red() * 255.0).round() as u8;
        let cg = (color.green() * 255.0).round() as u8;
        let cb = (color.blue() * 255.0).round() as u8;
        let ca = (color.alpha() * 255.0).round() as u8;
        attrs = attrs.color(CtColor::rgba(cr, cg, cb, ca));

        buf.set_text(&mut self.font_system, text, &attrs, Shaping::Advanced);
        for line in &mut buf.lines {
            line.set_align(Some(align));
        }
        buf.shape_until_scroll(&mut self.font_system, false);

        let ox = (rect.x * self.scale).round() as i32;
        let oy = (rect.y * self.scale).round() as i32;
        let pw = self.pixmap.width() as i32;
        let ph = self.pixmap.height() as i32;
        let (cx0, cy0, cx1, cy1) = match clip_rect {
            Some(c) => (
                ((c.x * self.scale).floor() as i32).max(0),
                ((c.y * self.scale).floor() as i32).max(0),
                ((c.x + c.w) * self.scale).ceil().min(pw as f32) as i32,
                ((c.y + c.h) * self.scale).ceil().min(ph as f32) as i32,
            ),
            None => (0, 0, pw, ph),
        };
        let data = self.pixmap.data_mut();
        let base_a = ca as f32 / 255.0;

        buf.draw(&mut self.font_system, &mut self.swash_cache, CtColor::rgba(cr, cg, cb, ca), |gx, gy, gw, gh, c| {
            let a_u8 = ((c.a() as f32) * base_a).round() as u8;
            if a_u8 == 0 {
                return;
            }
            let sa = a_u8 as f32 / 255.0;
            let inv = 1.0 - sa;
            let sr = c.r() as f32 * sa;
            let sg = c.g() as f32 * sa;
            let sb = c.b() as f32 * sa;
            let sa255 = a_u8 as f32;

            let y0 = (oy + gy).max(cy0);
            let y1 = (oy + gy + gh as i32).min(cy1);
            let x0 = (ox + gx).max(cx0);
            let x1 = (ox + gx + gw as i32).min(cx1);
            if x0 >= x1 || y0 >= y1 {
                return;
            }
            for py in y0..y1 {
                let row = (py as usize) * (pw as usize);
                for px in x0..x1 {
                    let i = (row + px as usize) * 4;
                    data[i] = (sr + data[i] as f32 * inv).min(255.0) as u8;
                    data[i + 1] = (sg + data[i + 1] as f32 * inv).min(255.0) as u8;
                    data[i + 2] = (sb + data[i + 2] as f32 * inv).min(255.0) as u8;
                    data[i + 3] = (sa255 + data[i + 3] as f32 * inv).min(255.0) as u8;
                }
            }
        });
    }

    pub fn draw_text_shadow(
        &mut self,
        text: &str,
        rect: Rect,
        size: f32,
        style: TextStyle,
        align: Align,
        color: Color,
        shadow: Color,
    ) {
        self.draw_text(text, Rect::new(rect.x, rect.y + 1.0, rect.w, rect.h), size, style, align, shadow, None);
        self.draw_text(text, rect, size, style, align, color, None);
    }

    /// Crisp 1.5px stroke hand-drawn vector icons matching original SVG set.
    pub fn draw_icon(&mut self, icon: IconKind, cx: f32, cy: f32, size: f32, color: Color, clip: Option<&Mask>) {
        let s = size / 24.0;
        let ox = cx - size * 0.5;
        let oy = cy - size * 0.5;
        let mut paint = Paint::default();
        paint.set_color(color);
        paint.anti_alias = true;
        let stroke = Stroke {
            width: 1.55 * s.max(0.75),
            line_cap: LineCap::Round,
            line_join: LineJoin::Round,
            ..Default::default()
        };
        let xf = self.xf();

        let pt = |x: f32, y: f32| (ox + x * s, oy + y * s);
        let stroke_pb = |pm: &mut Pixmap, pb: PathBuilder| {
            if let Some(p) = pb.finish() {
                pm.stroke_path(&p, &paint, &stroke, xf, clip);
            }
        };

        match icon {
            IconKind::Feed => {
                // Concentric ripples + falling pellet dots
                for (px, py, r) in [(12.0, 7.0, 1.8), (8.2, 11.2, 1.4), (15.8, 10.6, 1.3)] {
                    let (x, y) = pt(px, py);
                    self.fill_circle(x, y, r * s, color, clip);
                }
                let mut pb = PathBuilder::new();
                let (x0, y0) = pt(5.0, 16.5);
                let (x1, y1) = pt(12.0, 20.5);
                let (x2, y2) = pt(19.0, 16.5);
                pb.move_to(x0, y0);
                pb.quad_to(x1, y1, x2, y2);
                stroke_pb(&mut self.pixmap, pb);
            }
            IconKind::Fish => {
                let mut pb = PathBuilder::new();
                let (x0, y0) = pt(19.5, 12.0);
                let (x1, y1) = pt(13.5, 5.8);
                let (x2, y2) = pt(7.5, 12.0);
                let (x3, y3) = pt(13.5, 18.2);
                pb.move_to(x0, y0);
                pb.quad_to(x1, y1, x2, y2);
                pb.quad_to(x3, y3, x0, y0);
                // Tail fork
                let (t1x, t1y) = pt(4.0, 8.2);
                let (t2x, t2y) = pt(4.0, 15.8);
                pb.move_to(x2, y2);
                pb.line_to(t1x, t1y);
                pb.move_to(x2, y2);
                pb.line_to(t2x, t2y);
                stroke_pb(&mut self.pixmap, pb);
                let (ex, ey) = pt(15.6, 11.2);
                self.fill_circle(ex, ey, 1.1 * s, color, clip);
            }
            IconKind::Turtle => {
                // Domed shell + head + four flippers
                let mut pb = PathBuilder::new();
                let (sx, sy) = pt(5.5, 14.5);
                let (tx, ty) = pt(11.5, 5.2);
                let (ex, ey) = pt(17.5, 14.5);
                pb.move_to(sx, sy);
                pb.quad_to(tx, ty, ex, ey);
                pb.close();
                // Head
                let (hx, hy) = pt(19.5, 12.2);
                pb.move_to(ex, ey - 1.5 * s);
                pb.line_to(hx, hy);
                // Legs
                let (l1x, l1y) = pt(7.5, 14.5);
                let (l2x, l2y) = pt(6.5, 18.0);
                let (r1x, r1y) = pt(15.2, 14.5);
                let (r2x, r2y) = pt(16.2, 18.0);
                pb.move_to(l1x, l1y);
                pb.line_to(l2x, l2y);
                pb.move_to(r1x, r1y);
                pb.line_to(r2x, r2y);
                stroke_pb(&mut self.pixmap, pb);
            }
            IconKind::Sun => {
                self.stroke_circle(cx, cy, 4.2 * s, stroke.width, color, clip);
                let mut pb = PathBuilder::new();
                for i in 0..8 {
                    let a = i as f32 * std::f32::consts::FRAC_PI_4;
                    let (c, sn) = (a.cos(), a.sin());
                    pb.move_to(cx + c * 6.8 * s, cy + sn * 6.8 * s);
                    pb.line_to(cx + c * 9.0 * s, cy + sn * 9.0 * s);
                }
                stroke_pb(&mut self.pixmap, pb);
            }
            IconKind::Cloud => {
                let mut pb = PathBuilder::new();
                let (x0, y0) = pt(6.5, 17.0);
                let (x1, y1) = pt(17.8, 17.0);
                pb.move_to(x0, y0);
                pb.line_to(x1, y1);
                let (c1x, c1y) = pt(21.2, 17.0);
                let (c2x, c2y) = pt(20.6, 11.2);
                let (p1x, p1y) = pt(16.5, 11.2);
                pb.cubic_to(c1x, c1y, c2x, c2y, p1x, p1y);
                let (c3x, c3y) = pt(15.8, 6.2);
                let (c4x, c4y) = pt(8.8, 6.2);
                let (p2x, p2y) = pt(8.0, 11.0);
                pb.cubic_to(c3x, c3y, c4x, c4y, p2x, p2y);
                let (c5x, c5y) = pt(3.6, 11.2);
                let (c6x, c6y) = pt(3.2, 17.0);
                pb.cubic_to(c5x, c5y, c6x, c6y, x0, y0);
                stroke_pb(&mut self.pixmap, pb);
            }
            IconKind::Rain => {
                self.draw_icon(IconKind::Cloud, cx, cy - 2.2 * s, size * 0.88, color, clip);
                let mut pb = PathBuilder::new();
                for rx in [8.5f32, 12.2, 15.8] {
                    let (ax, ay) = pt(rx, 16.5);
                    let (bx, by) = pt(rx - 1.2, 20.5);
                    pb.move_to(ax, ay);
                    pb.line_to(bx, by);
                }
                stroke_pb(&mut self.pixmap, pb);
            }
            IconKind::Snow => {
                let mut pb = PathBuilder::new();
                for i in 0..3 {
                    let a = i as f32 * std::f32::consts::FRAC_PI_3;
                    let (c, sn) = (a.cos(), a.sin());
                    pb.move_to(cx - c * 7.8 * s, cy - sn * 7.8 * s);
                    pb.line_to(cx + c * 7.8 * s, cy + sn * 7.8 * s);
                }
                stroke_pb(&mut self.pixmap, pb);
                self.fill_circle(cx, cy, 1.5 * s, color, clip);
            }
            IconKind::Moon => {
                let mut pb = PathBuilder::new();
                let (x0, y0) = pt(17.5, 15.0);
                let (c1x, c1y) = pt(12.2, 16.4);
                let (c2x, c2y) = pt(8.6, 11.8);
                let (x1, y1) = pt(10.8, 5.5);
                let (c3x, c3y) = pt(4.5, 7.2);
                let (c4x, c4y) = pt(4.2, 17.8);
                let (x2, y2) = pt(12.2, 19.2);
                let (c5x, c5y) = pt(15.2, 19.6);
                let (c6x, c6y) = pt(17.0, 17.5);
                pb.move_to(x0, y0);
                pb.cubic_to(c1x, c1y, c2x, c2y, x1, y1);
                pb.cubic_to(c3x, c3y, c4x, c4y, x2, y2);
                pb.cubic_to(c5x, c5y, c6x, c6y, x0, y0);
                stroke_pb(&mut self.pixmap, pb);
            }
            IconKind::SoundOn | IconKind::SoundOff => {
                let mut pb = PathBuilder::new();
                let (a, b) = pt(5.0, 10.0);
                let (c, d) = pt(8.5, 10.0);
                let (e, f) = pt(13.0, 6.2);
                let (g, h) = pt(13.0, 17.8);
                let (i, j) = pt(8.5, 14.0);
                let (k, l) = pt(5.0, 14.0);
                pb.move_to(a, b);
                pb.line_to(c, d);
                pb.line_to(e, f);
                pb.line_to(g, h);
                pb.line_to(i, j);
                pb.line_to(k, l);
                pb.close();
                if icon == IconKind::SoundOn {
                    let (w1x, w1y) = pt(16.0, 9.2);
                    let (w1c, w1cy) = pt(17.8, 12.0);
                    let (w1ex, w1ey) = pt(16.0, 14.8);
                    pb.move_to(w1x, w1y);
                    pb.quad_to(w1c, w1cy, w1ex, w1ey);
                    let (w2x, w2y) = pt(18.5, 7.0);
                    let (w2c, w2cy) = pt(21.4, 12.0);
                    let (w2ex, w2ey) = pt(18.5, 17.0);
                    pb.move_to(w2x, w2y);
                    pb.quad_to(w2c, w2cy, w2ex, w2ey);
                } else {
                    let (x1, y1) = pt(16.2, 9.5);
                    let (x2, y2) = pt(20.2, 14.5);
                    let (x3, y3) = pt(20.2, 9.5);
                    let (x4, y4) = pt(16.2, 14.5);
                    pb.move_to(x1, y1);
                    pb.line_to(x2, y2);
                    pb.move_to(x3, y3);
                    pb.line_to(x4, y4);
                }
                stroke_pb(&mut self.pixmap, pb);
            }
            IconKind::Zen => {
                // Open eye / tranquil view frame
                let mut pb = PathBuilder::new();
                for (x0, y0, x1, y1, x2, y2) in [
                    (5.0, 9.0, 5.0, 5.5, 8.5, 5.5),
                    (15.5, 5.5, 19.0, 5.5, 19.0, 9.0),
                    (19.0, 15.0, 19.0, 18.5, 15.5, 18.5),
                    (8.5, 18.5, 5.0, 18.5, 5.0, 15.0),
                ] {
                    let (ax, ay) = pt(x0, y0);
                    let (bx, by) = pt(x1, y1);
                    let (cx2, cy2) = pt(x2, y2);
                    pb.move_to(ax, ay);
                    pb.line_to(bx, by);
                    pb.line_to(cx2, cy2);
                }
                stroke_pb(&mut self.pixmap, pb);
                self.fill_circle(cx, cy, 1.5 * s, color, clip);
            }
            IconKind::Collapse => {
                let mut pb = PathBuilder::new();
                let (a, b) = pt(7.0, 14.5);
                let (c, d) = pt(12.0, 9.5);
                let (e, f) = pt(17.0, 14.5);
                pb.move_to(a, b);
                pb.line_to(c, d);
                pb.line_to(e, f);
                stroke_pb(&mut self.pixmap, pb);
            }
            IconKind::ChevronDown | IconKind::Expand => {
                let mut pb = PathBuilder::new();
                let (a, b) = pt(7.0, 9.5);
                let (c, d) = pt(12.0, 14.5);
                let (e, f) = pt(17.0, 9.5);
                pb.move_to(a, b);
                pb.line_to(c, d);
                pb.line_to(e, f);
                stroke_pb(&mut self.pixmap, pb);
            }
            IconKind::Sliders => {
                let mut pb = PathBuilder::new();
                for (y, kx) in [(7.5f32, 9.0f32), (12.0, 15.0), (16.5, 10.5)] {
                    let (x0, yy) = pt(5.0, y);
                    let (x1, _) = pt(19.0, y);
                    pb.move_to(x0, yy);
                    pb.line_to(x1, yy);
                    let (cx2, cy2) = pt(kx, y);
                    self.fill_circle(cx2, cy2, 2.0 * s, color, clip);
                }
                stroke_pb(&mut self.pixmap, pb);
            }
            IconKind::Close => {
                let mut pb = PathBuilder::new();
                let (a, b) = pt(7.0, 7.0);
                let (c, d) = pt(17.0, 17.0);
                let (e, f) = pt(17.0, 7.0);
                let (g, h) = pt(7.0, 17.0);
                pb.move_to(a, b);
                pb.line_to(c, d);
                pb.move_to(e, f);
                pb.line_to(g, h);
                stroke_pb(&mut self.pixmap, pb);
            }
            IconKind::Check => {
                let mut pb = PathBuilder::new();
                let (a, b) = pt(6.0, 12.5);
                let (c, d) = pt(10.5, 16.8);
                let (e, f) = pt(18.0, 7.5);
                pb.move_to(a, b);
                pb.line_to(c, d);
                pb.line_to(e, f);
                stroke_pb(&mut self.pixmap, pb);
            }
            IconKind::Plus => {
                let mut pb = PathBuilder::new();
                let (a, b) = pt(12.0, 6.0);
                let (c, d) = pt(12.0, 18.0);
                let (e, f) = pt(6.0, 12.0);
                let (g, h) = pt(18.0, 12.0);
                pb.move_to(a, b);
                pb.line_to(c, d);
                pb.move_to(e, f);
                pb.line_to(g, h);
                stroke_pb(&mut self.pixmap, pb);
            }
            IconKind::Refresh => {
                let mut pb = PathBuilder::new();
                let (a, b) = pt(18.0, 9.5);
                let (c, d) = pt(12.0, 4.5);
                let (e, f) = pt(6.0, 12.0);
                let (g, h) = pt(12.0, 19.5);
                let (i, j) = pt(17.5, 15.5);
                pb.move_to(a, b);
                pb.quad_to(c, d, e, f);
                pb.quad_to(g, h, i, j);
                pb.move_to(a, b);
                let (ax, ay) = pt(18.5, 5.5);
                let (bx, by) = pt(14.5, 9.8);
                pb.line_to(ax, ay);
                pb.move_to(a, b);
                pb.line_to(bx, by);
                stroke_pb(&mut self.pixmap, pb);
            }
            IconKind::Brush => {
                let mut pb = PathBuilder::new();
                let (a, b) = pt(17.5, 6.0);
                let (c, d) = pt(10.0, 13.5);
                let (e, f) = pt(6.5, 17.5);
                pb.move_to(a, b);
                pb.line_to(c, d);
                pb.quad_to(c - 3.0 * s, d + 1.0 * s, e, f);
                stroke_pb(&mut self.pixmap, pb);
            }
            IconKind::Trash => {
                let mut pb = PathBuilder::new();
                let (a, b) = pt(6.0, 8.0);
                let (c, d) = pt(18.0, 8.0);
                let (e, f) = pt(8.0, 8.0);
                let (g, h) = pt(8.8, 18.5);
                let (i, j) = pt(15.2, 18.5);
                let (k, l) = pt(16.0, 8.0);
                pb.move_to(a, b);
                pb.line_to(c, d);
                pb.move_to(e, f);
                pb.line_to(g, h);
                pb.line_to(i, j);
                pb.line_to(k, l);
                stroke_pb(&mut self.pixmap, pb);
            }
        }
    }
}

fn rect_path(r: Rect) -> Option<Path> {
    let mut pb = PathBuilder::new();
    pb.move_to(r.x, r.y);
    pb.line_to(r.x + r.w, r.y);
    pb.line_to(r.x + r.w, r.y + r.h);
    pb.line_to(r.x, r.y + r.h);
    pb.close();
    pb.finish()
}

pub fn rounded_rect_path(r: Rect, radius: f32) -> Option<Path> {
    if r.w <= 0.0 || r.h <= 0.0 {
        return None;
    }
    let rad = radius.min(r.w * 0.5).min(r.h * 0.5).max(0.0);
    if rad < 0.25 {
        return rect_path(r);
    }
    const K: f32 = 0.5522848;
    let c = rad * K;
    let x0 = r.x;
    let y0 = r.y;
    let x1 = r.x + r.w;
    let y1 = r.y + r.h;
    let mut pb = PathBuilder::new();
    pb.move_to(x0 + rad, y0);
    pb.line_to(x1 - rad, y0);
    pb.cubic_to(x1 - rad + c, y0, x1, y0 + rad - c, x1, y0 + rad);
    pb.line_to(x1, y1 - rad);
    pb.cubic_to(x1, y1 - rad + c, x1 - rad + c, y1, x1 - rad, y1);
    pb.line_to(x0 + rad, y1);
    pb.cubic_to(x0 + rad - c, y1, x0, y1 - rad + c, x0, y1 - rad);
    pb.line_to(x0, y0 + rad);
    pb.cubic_to(x0, y0 + rad - c, x0 + rad - c, y0, x0 + rad, y0);
    pb.close();
    pb.finish()
}

fn detect_cjk_families(fs: &FontSystem) -> (Option<String>, Option<String>) {
    let serif_prefs = [
        "Songti SC",
        "STSong",
        "Noto Serif CJK SC",
        "Source Han Serif SC",
        "SimSun",
        "NSimSun",
        "FangSong",
        "KaiTi",
    ];
    let sans_prefs = [
        "PingFang SC",
        "Hiragino Sans GB",
        "Microsoft YaHei",
        "Microsoft YaHei UI",
        "Noto Sans CJK SC",
        "Source Han Sans SC",
        "WenQuanYi Micro Hei",
    ];
    let mut found_serif: Option<(usize, String)> = None;
    let mut found_sans: Option<(usize, String)> = None;
    for face in fs.db().faces() {
        for (name, _) in &face.families {
            if let Some(pos) = serif_prefs.iter().position(|&p| p.eq_ignore_ascii_case(name)) {
                if found_serif.as_ref().map_or(true, |(best, _)| pos < *best) {
                    found_serif = Some((pos, name.clone()));
                }
            }
            if let Some(pos) = sans_prefs.iter().position(|&p| p.eq_ignore_ascii_case(name)) {
                if found_sans.as_ref().map_or(true, |(best, _)| pos < *best) {
                    found_sans = Some((pos, name.clone()));
                }
            }
        }
    }
    (found_serif.map(|(_, s)| s), found_sans.map(|(_, s)| s))
}

fn build_paper_grain_tile() -> Pixmap {
    let size = 128u32;
    let mut pm = Pixmap::new(size, size).expect("paper grain");
    let data = pm.data_mut();
    let mut seed = 0x9E37_79B9u32;
    for y in 0..size {
        for x in 0..size {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            let r = (seed >> 24) as u8;
            let idx = ((y * size + x) * 4) as usize;
            // Subtle warm mineral paper fiber flecks
            if r > 228 {
                let a = (r - 228) / 3;
                data[idx] = ((188u16 * a as u16) / 255) as u8;
                data[idx + 1] = ((184u16 * a as u16) / 255) as u8;
                data[idx + 2] = ((162u16 * a as u16) / 255) as u8;
                data[idx + 3] = a;
            } else if r < 18 {
                let a = (18 - r) / 3;
                data[idx] = ((255u16 * a as u16) / 255) as u8;
                data[idx + 1] = ((253u16 * a as u16) / 255) as u8;
                data[idx + 2] = ((245u16 * a as u16) / 255) as u8;
                data[idx + 3] = a;
            }
        }
    }
    pm
}
