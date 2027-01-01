use std::collections::HashMap;

use haetty_core::{CellFlags, CursorShape, Rgb, Snapshot, Underline, Width};
use swash::scale::{image::Content, Render, ScaleContext, Source, StrikeWith};
use swash::zeno::{Angle, Format, Transform};

use super::boxdraw;
use super::canvas::{mix, Canvas, Rect};
use super::shapes::{self, Symbols};
use super::{CellMetrics, PaddingStyle, Preedit, Scene, DEBUG_PADDING};
use crate::config::PaddingColor;
use crate::font::{Fonts, Presentation, Resolved, Style};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Metrics {
    pub px: f32,
    pub cell_w: i32,
    pub cell_h: i32,
    pub baseline: i32,
    pub underline: i32,
    pub strike: i32,
    pub stroke: i32,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct GlyphKey {
    face: usize,
    glyph: u16,
    px_bits: u32,
    bold: bool,
    strike: Option<u32>,
    italic: bool,
}

struct Raster {
    left: i32,
    top: i32,
    width: i32,
    height: i32,
    color: bool,
    data: Vec<u8>,
}

#[derive(Clone, Copy, Debug)]
struct Fit {
    px: f32,
    dx: i32,
}

#[derive(Clone, Copy, Debug)]
struct Ink {
    left: i32,
    top: i32,
    w: i32,
    h: i32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Look {
    pub cursor_text: Option<Rgb>,
    pub selection_bg: Option<Rgb>,
    pub selection_fg: Option<Rgb>,
    pub min_contrast: f32,
}

impl Look {
    pub fn of(t: &haetty_core::theme::Theme) -> Look {
        Look {
            cursor_text: t.cursor_text,
            selection_bg: t.selection_background,
            selection_fg: t.selection_foreground,
            min_contrast: 1.0,
        }
    }
}

pub struct Painter {
    look: Look,
    fonts: Fonts,
    ctx: ScaleContext,
    glyphs: HashMap<GlyphKey, Option<Raster>>,
    fits: HashMap<(usize, u16, u8, bool), Fit>,
    face_scales: HashMap<usize, Option<f32>>,
    symbols: Symbols,
    ceil_width: bool,
    m: Metrics,
}

impl Painter {
    pub fn new(fonts: Fonts, px: f32) -> Self {
        let mut p = Painter {
            look: Look::default(),
            fonts,
            ctx: ScaleContext::new(),
            glyphs: HashMap::new(),
            fits: HashMap::new(),
            face_scales: HashMap::new(),
            symbols: Symbols::DRAW,
            ceil_width: false,
            m: zero(),
        };
        p.set_px(px);
        p
    }

    pub fn set_look(&mut self, look: Look) {
        self.look = look;
    }

    #[cfg(test)]
    pub fn set_symbols(&mut self, symbols: Symbols) {
        if symbols != self.symbols {
            self.symbols = symbols;
            self.fits.clear();
        }
    }

    #[cfg(test)]
    pub fn set_ceil_width(&mut self, ceil: bool) {
        self.ceil_width = ceil;
        let px = self.m.px;
        self.m.px = 0.0;
        self.set_px(px);
    }

    pub fn memory(&self) -> String {
        let rasters: usize = self.glyphs.values().flatten().map(|r| r.data.capacity()).sum();
        let table = self.glyphs.capacity() * (std::mem::size_of::<GlyphKey>() + std::mem::size_of::<Option<Raster>>());
        format!(
            "glyph cache {} entries, rasters {} KB + table {} KB; fits {}; {}",
            self.glyphs.len(),
            rasters / 1024,
            table / 1024,
            self.fits.len(),
            self.fonts.memory()
        )
    }

    pub fn metrics(&self) -> Metrics {
        self.m
    }

    pub fn cell_metrics(&self) -> CellMetrics {
        CellMetrics { width: self.m.cell_w as u32, height: self.m.cell_h as u32 }
    }

    pub fn set_fonts(&mut self, fonts: Fonts) {
        self.fonts = fonts;
        let px = self.m.px;
        self.m.px = 0.0;
        self.set_px(px);
    }

    pub fn fonts_mut(&mut self) -> &mut Fonts {
        &mut self.fonts
    }

    pub fn set_px(&mut self, px: f32) {
        let px = px.clamp(4.0, 200.0);
        if px == self.m.px {
            return;
        }
        self.glyphs.clear();
        self.fits.clear();
        self.face_scales.clear();
        let font = self.fonts.primary().font();
        let fm = font.metrics(&[]).scale(px);
        let gm = font.glyph_metrics(&[]).scale(px);
        let zero_glyph = font.charmap().map('0');
        let adv = if zero_glyph != 0 { gm.advance_width(zero_glyph) } else { fm.average_width };
        let cell_w = if self.ceil_width { adv.ceil() } else { adv.round() }.max(1.0) as i32;
        let cell_h = (fm.ascent + fm.descent + fm.leading).round().max(1.0) as i32;
        let baseline = (fm.ascent + fm.leading / 2.0).round() as i32;
        let stroke = fm.stroke_size.round().max(1.0) as i32;
        let underline = (baseline + fm.underline_offset.abs().round().max(1.0) as i32).clamp(0, cell_h - stroke);
        let strike_off = if fm.strikeout_offset > 0.0 { fm.strikeout_offset } else { fm.x_height / 2.0 };
        let strike = (baseline - strike_off.round() as i32 - stroke / 2).clamp(0, cell_h - stroke);
        self.m = Metrics { px, cell_w, cell_h, baseline, underline, strike, stroke };
        log::debug!("metrics: {:?}", self.m);
    }

    pub fn paint_row(&mut self, cv: &mut Canvas, origin: (i32, i32), scene: &Scene, y: u16, pad: PaddingStyle) {
        let snap = scene.snap;
        let m = self.m;
        let top = origin.1 + y as i32 * m.cell_h;
        let band = Rect::new(0, top, cv.width as i32, m.cell_h);
        cv.reset_clip();
        cv.set_clip(band);
        cv.fill(band, snap.default_bg);
        if snap.cols > 0 {
            let right = origin.0 + snap.cols as i32 * m.cell_w;
            cv.fill(Rect::new(0, top, origin.0, m.cell_h), side_color(snap, 0, y, pad));
            cv.fill(Rect::new(right, top, cv.width as i32 - right, m.cell_h), side_color(snap, snap.cols - 1, y, pad));
        }

        let cursor = snap.cursor.filter(|c| c.y == y);
        let cursor_block = cursor.is_some_and(|c| scene.focused && c.shape == CursorShape::Block);
        let cursor_color = snap.cursor_color.unwrap_or(snap.default_fg);

        for x in 0..snap.cols {
            let cell = snap.cell(x, y).expect("cell");
            let (_, mut bg) = colors_with(snap, x, y, &self.look);
            if cursor_block && cursor.is_some_and(|c| c.x == x || (c.x + 1 == x && cell.width == Width::Spacer)) {
                bg = cursor_color;
            }
            cv.fill(Rect::new(origin.0 + x as i32 * m.cell_w, top, m.cell_w, m.cell_h), bg);
        }

        for x in 0..snap.cols {
            let cell = snap.cell(x, y).expect("cell");
            if cell.width == Width::Spacer {
                continue;
            }
            let span = if cell.width == Width::Wide { 2 } else { 1 };
            let (mut fg, bg) = colors_with(snap, x, y, &self.look);
            let on_cursor = cursor_block && cursor.is_some_and(|c| c.x == x);
            if on_cursor {
                fg = self.look.cursor_text.unwrap_or(bg);
            } else if !cell.flags.has(CellFlags::HAETTY_UI) && !super::contrast::exempt(&cell.text) {
                fg = super::contrast::contrasted(fg, bg, self.look.min_contrast);
            }
            let rect = Rect::new(origin.0 + x as i32 * m.cell_w, top, m.cell_w * span, m.cell_h);
            let f = cell.flags;
            if !cell.text.is_empty() && cell.text != " " && !f.has(CellFlags::INVISIBLE) {
                let style = Style { bold: f.has(CellFlags::BOLD), italic: f.has(CellFlags::ITALIC) };
                self.draw_text(cv, &cell.text, rect, span as u8, style, fg);
            }
            if f.has(CellFlags::UNDERLINE) {
                underline(cv, rect, top, &m, cell.underline, cell.underline_color.unwrap_or(fg));
            } else if cell.link.is_some() && cell.link.as_deref() == scene.hover_link {
                underline(cv, rect, top, &m, Underline::Single, fg);
            }
            if f.has(CellFlags::STRIKETHROUGH) {
                cv.fill(Rect::new(rect.x, top + m.strike, rect.w, m.stroke), fg);
            }
            if f.has(CellFlags::OVERLINE) {
                cv.fill(Rect::new(rect.x, top, rect.w, m.stroke), fg);
            }
            if f.has(CellFlags::TAB_ACTIVE) {
                let t = m.stroke.max(1);
                cv.fill(Rect::new(rect.x, top + m.cell_h - t, rect.w, t), fg);
            }
            if f.has(CellFlags::PROGRAM_BAR) {
                cv.fill(Rect::new(rect.x, top, (m.stroke * 2).max(2), m.cell_h), cell.underline_color.unwrap_or(fg));
            }
            if f.has(CellFlags::HOLLOW_CURSOR) {
                cv.frame(rect, m.stroke.max(1), cursor_color);
            }
        }

        if let Some(c) = cursor {
            let wide = snap.cell(c.x, y).is_some_and(|cell| cell.width == Width::Wide);
            let r = Rect::new(origin.0 + c.x as i32 * m.cell_w, top, m.cell_w * if wide { 2 } else { 1 }, m.cell_h);
            let t = m.stroke.max(1);
            match (scene.focused, c.shape) {
                (true, CursorShape::Block) => {}
                (true, CursorShape::Bar) => cv.fill(Rect::new(r.x, r.y, (t * 2).max(2), r.h), cursor_color),
                (true, CursorShape::Underline) => cv.fill(Rect::new(r.x, r.y + r.h - t * 2, r.w, t * 2), cursor_color),
                _ => cv.frame(r, t, cursor_color),
            }
        }

        if let (Some(pre), Some(c)) = (scene.preedit, snap.cursor.filter(|c| c.y == y)) {
            self.paint_preedit(cv, origin, snap, c.x, y, pre);
        }
        cv.reset_clip();
    }

    pub fn paint_vertical_padding(
        &mut self,
        cv: &mut Canvas,
        origin: (i32, i32),
        scene: &Scene,
        top: bool,
        pad: PaddingStyle,
    ) -> (i32, i32) {
        let snap = scene.snap;
        let m = self.m;
        let grid_bottom = origin.1 + snap.rows as i32 * m.cell_h;
        let (y0, h) = if top { (0, origin.1) } else { (grid_bottom, cv.height as i32 - grid_bottom) };
        if h <= 0 || snap.rows == 0 || snap.cols == 0 {
            return (y0, 0);
        }
        cv.reset_clip();
        let band = Rect::new(0, y0, cv.width as i32, h);
        let row = if top { 0 } else { snap.rows - 1 };
        if pad.debug {
            cv.fill(band, DEBUG_PADDING);
        } else if extends_vertically(snap, row, pad.color) {
            let right = origin.0 + snap.cols as i32 * m.cell_w;
            cv.fill(Rect::new(0, y0, origin.0, h), side_color(snap, 0, row, pad));
            cv.fill(Rect::new(right, y0, cv.width as i32 - right, h), side_color(snap, snap.cols - 1, row, pad));
            for x in 0..snap.cols {
                cv.fill(Rect::new(origin.0 + x as i32 * m.cell_w, y0, m.cell_w, h), cell_bg(snap, x, row));
            }
        } else {
            cv.fill(band, snap.default_bg);
        }
        (y0, h)
    }

    fn paint_preedit(&mut self, cv: &mut Canvas, origin: (i32, i32), snap: &Snapshot, cx: u16, y: u16, pre: &Preedit) {
        let m = self.m;
        let top = origin.1 + y as i32 * m.cell_h;
        let (fg, bg) = (snap.default_fg, snap.default_bg);
        let mut col = cx as i32;
        let mut caret_x = None;
        for (i, ch) in pre.text.char_indices() {
            if pre.cursor.is_some_and(|(s, _)| s == i) {
                caret_x = Some(col);
            }
            let w = crate::text_width(ch) as i32;
            if w == 0 {
                continue;
            }
            let rect = Rect::new(origin.0 + col * m.cell_w, top, m.cell_w * w, m.cell_h);
            cv.fill(rect, bg);
            let mut buf = [0u8; 4];
            self.draw_text(cv, ch.encode_utf8(&mut buf), rect, w as u8, Style::default(), fg);
            cv.fill(Rect::new(rect.x, top + m.underline, rect.w, m.stroke), fg);
            col += w;
        }
        if pre.cursor.is_some_and(|(s, _)| s >= pre.text.len()) {
            caret_x = Some(col);
        }
        if let Some(x) = caret_x {
            let r = Rect::new(origin.0 + x * m.cell_w, top, (m.stroke * 2).max(2), m.cell_h);
            cv.fill(r, snap.cursor_color.unwrap_or(fg));
        }
    }

    fn draw_text(&mut self, cv: &mut Canvas, text: &str, rect: Rect, span: u8, style: Style, fg: Rgb) {
        let mut chars = text.chars();
        let Some(first) = chars.next() else { return };
        if boxdraw::draw(cv, first, rect, self.m.stroke, fg) {
            return;
        }
        let pres = Presentation::of(text);
        if pres == Presentation::Text
            && span == 1
            && self.symbols.drawn(first)
            && chars.clone().all(|c| c == '\u{fe0e}')
            && shapes::draw(cv, first, rect, self.m.stroke, fg)
        {
            return;
        }
        let zwj = text.contains('\u{200d}');
        self.draw_char(cv, first, rect, span, style, pres, fg);
        if !zwj {
            for c in chars.filter(|c| !matches!(*c as u32, 0xFE00..=0xFE0F | 0x200C | 0x200D)) {
                self.draw_char(cv, c, rect, span, style, pres, fg);
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_char(&mut self, cv: &mut Canvas, c: char, rect: Rect, span: u8, style: Style, pres: Presentation, fg: Rgb) {
        let Some((key, x, y)) = self.place(c, span, style, pres) else { return };
        let Some(g) = self.glyphs.get(&key).and_then(|g| g.as_ref()) else { return };
        let (x0, y0) = (rect.x + x, rect.y + y);
        cv.set_clip(Rect::new(rect.x, rect.y, rect.w, rect.h));
        if g.color {
            for gy in 0..g.height {
                for gx in 0..g.width {
                    let i = ((gy * g.width + gx) * 4) as usize;
                    let (r, gg, b, a) = (g.data[i], g.data[i + 1], g.data[i + 2], g.data[i + 3]);
                    cv.blend(x0 + gx, y0 + gy, Rgb { r, g: gg, b }, a);
                }
            }
        } else {
            for gy in 0..g.height {
                for gx in 0..g.width {
                    let a = g.data[(gy * g.width + gx) as usize];
                    cv.blend(x0 + gx, y0 + gy, fg, a);
                }
            }
        }
        cv.set_clip(Rect::new(0, rect.y, cv.width as i32, rect.h));
    }

    fn place(&mut self, c: char, span: u8, style: Style, pres: Presentation) -> Option<(GlyphKey, i32, i32)> {
        let (res, fit, strike) = self.resolve_fit(c, span, style, pres)?;
        let key = GlyphKey {
            face: res.face,
            glyph: res.glyph,
            px_bits: fit.px.to_bits(),
            bold: res.synth_bold,
            strike,
            italic: res.synth_italic,
        };
        let baseline = self.m.baseline;
        let g = self.raster(key)?;
        Some((key, fit.dx + g.left, baseline - g.top))
    }

    fn resolve_fit(
        &mut self,
        c: char,
        span: u8,
        style: Style,
        pres: Presentation,
    ) -> Option<(Resolved, Fit, Option<u32>)> {
        let res = self.fonts.resolve(c, style, pres)?;
        let fit = self.fit(res.face, res.glyph, span, c, res.synth_bold);
        let real_bold = style.bold && !res.synth_bold;
        if !real_bold || span != 2 || self.fonts.is_primary(res.face) || self.fonts.face(res.face).color {
            return Some((res, fit, None));
        }
        let Some(regular) = self.fonts.resolve(c, Style { bold: false, ..style }, pres) else {
            return Some((res, fit, None));
        };
        if regular.face == res.face || self.fonts.face(regular.face).name != self.fonts.face(res.face).name {
            return Some((res, fit, None));
        }
        let regular_fit = self.fit(regular.face, regular.glyph, span, c, false);
        if fit.px >= regular_fit.px
            || self.ink_total(res.face, res.glyph, fit.px)
                >= self.ink_total(regular.face, regular.glyph, regular_fit.px)
        {
            return Some((res, fit, None));
        }
        let emboldened = Resolved { synth_bold: true, ..regular };
        let fit = self.fit(regular.face, regular.glyph, span, c, true);
        if fit.px < regular_fit.px {
            if let Some((fit, columns)) = self.strike_in_span(regular, regular_fit) {
                return Some((emboldened, fit, Some(columns)));
            }
        }
        Some((emboldened, fit, None))
    }

    fn strike_in_span(&mut self, regular: Resolved, fit: Fit) -> Option<(Fit, u32)> {
        let ink = self.ink(regular.face, regular.glyph, fit.px, false)?;
        let spare = (self.m.cell_w * 2 - ink.w).max(0);
        let columns = spare.min(strike_shift(fit.px) as i32);
        let left = (fit.dx + ink.left - columns / 2).clamp(0, spare - columns);
        Some((Fit { px: fit.px, dx: left - ink.left }, columns as u32))
    }

    fn raster(&mut self, key: GlyphKey) -> Option<&Raster> {
        if !self.glyphs.contains_key(&key) {
            let r = self.rasterize(key, f32::from_bits(key.px_bits));
            self.glyphs.insert(key, r);
        }
        self.glyphs.get(&key).and_then(|g| g.as_ref())
    }

    fn ink(&mut self, face: usize, glyph: u16, px: f32, bold: bool) -> Option<Ink> {
        let key = GlyphKey { face, glyph, px_bits: px.to_bits(), bold, strike: None, italic: false };
        self.raster(key).map(|g| Ink { left: g.left, top: g.top, w: g.width, h: g.height })
    }

    fn ink_total(&mut self, face: usize, glyph: u16, px: f32) -> u64 {
        let key = GlyphKey { face, glyph, px_bits: px.to_bits(), bold: false, strike: None, italic: false };
        self.raster(key).map_or(0, |g| ink_sum(&g.data))
    }

    fn fit(&mut self, face: usize, glyph: u16, span: u8, c: char, bold: bool) -> Fit {
        if let Some(f) = self.fits.get(&(face, glyph, span, bold)) {
            return *f;
        }
        let f = match self.wide_fallback_fit(face, glyph, span, c, bold) {
            Some(f) => f,
            None if span == 1 && self.symbols.fitted(c) => self.symbol_fit(face, glyph, bold),
            None => self.plain_fit(face, glyph, span),
        };
        self.fits.insert((face, glyph, span, bold), f);
        f
    }

    fn wide_fallback_fit(&mut self, face: usize, glyph: u16, span: u8, c: char, bold: bool) -> Option<Fit> {
        if span != 2 || self.fonts.is_primary(face) || self.fonts.face(face).color {
            return None;
        }
        let scale = self.face_scale(face)?;
        let m = self.m;
        let span_w = (m.cell_w * 2) as f32;
        let mut px = m.px * scale;
        for _ in 0..3 {
            let f = self.ink(face, glyph, px, bold).map_or(1.0, |ink| overflow_factor(ink, span_w, m));
            if f >= 1.0 {
                break;
            }
            px *= f * 0.995;
        }
        let ink = if centre_on_ink(c) { self.ink(face, glyph, px, bold) } else { None };
        let dx = match ink {
            Some(ink) => ((span_w - ink.w as f32) / 2.0).round() as i32 - ink.left,
            None => {
                let adv = self.fonts.face(face).font().glyph_metrics(&[]).scale(px).advance_width(glyph);
                ((span_w - adv) / 2.0).round().max(0.0) as i32
            }
        };
        Some(Fit { px, dx })
    }

    fn symbol_fit(&mut self, face: usize, glyph: u16, bold: bool) -> Fit {
        let m = self.m;
        let cell_w = m.cell_w as f32;
        let mut px = m.px;
        for _ in 0..3 {
            let f = self.ink(face, glyph, px, bold).map_or(1.0, |ink| overflow_factor(ink, cell_w, m));
            if f >= 1.0 {
                break;
            }
            px *= f * 0.995;
        }
        let dx = match self.ink(face, glyph, px, bold) {
            Some(ink) => ((cell_w - ink.w as f32) / 2.0).round() as i32 - ink.left,
            None => 0,
        };
        Fit { px, dx }
    }

    fn face_scale(&mut self, face: usize) -> Option<f32> {
        if let Some(s) = self.face_scales.get(&face) {
            return *s;
        }
        let m = self.m;
        let span_w = (m.cell_w * 2) as f32;
        let font = self.fonts.face(face).font();
        let map = |c: char| Some(font.charmap().map(c)).filter(|&g| g != 0);
        let (reference, tall_set) = match map('한') {
            Some(g) => (Some(g), ['한', '뷁', '읽']),
            None => (map('水'), ['水', '國', '龍']),
        };
        let tall: Vec<u16> = tall_set.into_iter().filter_map(map).collect();
        let adv = reference.map(|g| font.glyph_metrics(&[]).scale(m.px).advance_width(g)).filter(|&a| a > 0.0);
        let fits_at = |p: &mut Self, s: f32| {
            tall.iter()
                .filter_map(|&g| p.ink(face, g, m.px * s, false))
                .map(|ink| overflow_factor(ink, span_w, m))
                .fold(1.0f32, f32::min)
        };
        let s = adv.map(|adv| {
            let mut s = span_w / adv;
            for _ in 0..3 {
                let f = fits_at(self, s);
                if f >= 1.0 {
                    break;
                }
                s *= f * 0.995;
            }
            if s < 1.0 && fits_at(self, 1.0) >= 1.0 {
                s = 1.0;
            }
            s
        });
        log::debug!("font: {:?} in wide cells: scale {s:?}", self.fonts.face(face).name);
        self.face_scales.insert(face, s);
        s
    }

    fn plain_fit(&mut self, face: usize, glyph: u16, span: u8) -> Fit {
        let px = self.m.px;
        let span_w = (self.m.cell_w * span as i32) as f32;
        let adv = self.fonts.face(face).font().glyph_metrics(&[]).scale(px).advance_width(glyph);
        if adv > span_w * 1.05 && adv > 0.0 {
            Fit { px: px * span_w / adv, dx: 0 }
        } else if span > 1 && adv > 0.0 && adv < span_w {
            Fit { px, dx: ((span_w - adv) / 2.0).round() as i32 }
        } else {
            Fit { px, dx: 0 }
        }
    }

    fn image(&mut self, key: GlyphKey, px: f32, embolden: bool) -> Option<swash::scale::image::Image> {
        let font = self.fonts.face(key.face).font();
        let mut scaler = self.ctx.builder(font).size(px).hint(true).build();
        let sources = [
            Source::ColorOutline(0),
            Source::ColorBitmap(StrikeWith::BestFit),
            Source::Outline,
            Source::Bitmap(StrikeWith::BestFit),
        ];
        let mut render = Render::new(&sources);
        render.format(Format::Alpha);
        if embolden {
            render.embolden((px / 28.0).max(0.5));
        }
        if key.italic {
            render.transform(Some(Transform::skew(Angle::from_degrees(12.0), Angle::ZERO)));
        }
        render.render(&mut scaler, key.glyph)
    }

    fn rasterize(&mut self, key: GlyphKey, px: f32) -> Option<Raster> {
        let mut img = self.image(key, px, key.bold)?;
        if key.bold && img.content == Content::Mask {
            if let Some(plain) = self.image(key, px, false).filter(|p| p.content == Content::Mask) {
                let shift = strike_shift(px);
                if let Some(columns) = key.strike {
                    img = double_strike(plain, shift, columns);
                } else if embolden_collapsed(&plain, &img) {
                    img = double_strike(plain, shift, shift);
                }
            }
        }
        let p = img.placement;
        let (width, height) = (p.width as i32, p.height as i32);
        if width == 0 || height == 0 {
            return None;
        }
        let mut r = Raster { left: p.left, top: p.top, width, height, color: false, data: img.data };
        match img.content {
            Content::Mask => {}
            Content::Color => {
                r.color = true;
                let want = (px * 1.2).ceil() as i32;
                if height > want {
                    r = downscale_color(r, want as f32 / height as f32);
                }
            }
            Content::SubpixelMask => {
                r.data = r.data.chunks(4).map(|c| ((c[0] as u16 + c[1] as u16 + c[2] as u16) / 3) as u8).collect();
            }
        }
        Some(r)
    }
}

fn ink_sum(data: &[u8]) -> u64 {
    data.iter().map(|&v| u64::from(v)).sum()
}

fn embolden_collapsed(plain: &swash::scale::image::Image, bold: &swash::scale::image::Image) -> bool {
    let plain_sum = ink_sum(&plain.data);
    if plain_sum == 0 {
        return false;
    }
    if ink_sum(&bold.data) < plain_sum {
        return true;
    }
    let (pw, ph) = (plain.placement.width as i32, plain.placement.height as i32);
    let (bw, bh) = (bold.placement.width as i32, bold.placement.height as i32);
    let ox = plain.placement.left - bold.placement.left;
    let oy = bold.placement.top - plain.placement.top;
    let mut lost = 0u64;
    for py in 0..ph {
        for px in 0..pw {
            let pv = plain.data[(py * pw + px) as usize];
            if pv == 0 {
                continue;
            }
            let (bx, by) = (px + ox, py + oy);
            let mut near = 0u8;
            for dy in -1..=1 {
                let yy = by + dy;
                if yy < 0 || yy >= bh {
                    continue;
                }
                for dx in -1..=1 {
                    let xx = bx + dx;
                    if xx >= 0 && xx < bw {
                        near = near.max(bold.data[(yy * bw + xx) as usize]);
                    }
                }
            }
            lost += u64::from(pv.saturating_sub(near));
        }
    }
    lost * 20 > plain_sum
}

fn strike_shift(px: f32) -> u32 {
    (px / 14.0).round().max(1.0) as u32
}

fn double_strike(mut img: swash::scale::image::Image, shift: u32, columns: u32) -> swash::scale::image::Image {
    let (w, h) = (img.placement.width as usize, img.placement.height as usize);
    let (s, nw) = (shift as usize, w + columns as usize);
    let mut out = vec![0u8; nw * h];
    for y in 0..h {
        for x in 0..w {
            let v = img.data[y * w + x];
            for k in 0..=s.min(nw - 1 - x) {
                let o = &mut out[y * nw + x + k];
                *o = (*o).max(v);
            }
        }
    }
    img.data = out;
    img.placement.width = nw as u32;
    img
}

fn overflow_factor(ink: Ink, span_w: f32, m: Metrics) -> f32 {
    let mut f = 1.0f32;
    if ink.w as f32 > span_w {
        f = f.min(span_w / ink.w as f32);
    }
    if ink.top > m.baseline && ink.top > 0 {
        f = f.min(m.baseline as f32 / ink.top as f32);
    }
    let below = ink.h - ink.top;
    let room = m.cell_h - m.baseline;
    if below > room && below > 0 {
        f = f.min(room.max(0) as f32 / below as f32);
    }
    f
}

fn centre_on_ink(c: char) -> bool {
    matches!(c as u32, 0xAC00..=0xD7A3 | 0x3400..=0x4DBF | 0x4E00..=0x9FFF | 0xF900..=0xFAFF | 0x20000..=0x3FFFF)
}

fn underline(cv: &mut Canvas, rect: Rect, top: i32, m: &Metrics, kind: Underline, color: Rgb) {
    let t = m.stroke.max(1);
    let low = top + m.cell_h - t;
    let y0 = (top + m.underline).min(low);
    match kind {
        Underline::Single => cv.fill(Rect::new(rect.x, y0, rect.w, t), color),
        Underline::Double => {
            let y1 = (y0 + 2 * t).min(low);
            let y0 = (y1 - 2 * t).max(top);
            cv.fill(Rect::new(rect.x, y0, rect.w, t), color);
            cv.fill(Rect::new(rect.x, y1, rect.w, t), color);
        }
        Underline::Curly => {
            let amp = t.max(1);
            let mid = (y0 + amp).min(low - amp).max(top + amp);
            let period = m.cell_w.max(4) as f32;
            for x in rect.x..rect.x + rect.w {
                let phase = (x as f32 / period) * std::f32::consts::TAU;
                let dy = (phase.sin() * amp as f32).round() as i32;
                cv.fill(Rect::new(x, mid - dy, 1, t), color);
            }
        }
        Underline::Dotted => {
            let d = t;
            for x in rect.x..rect.x + rect.w {
                if (x / d) % 2 == 0 {
                    cv.fill(Rect::new(x, y0, 1, t), color);
                }
            }
        }
        Underline::Dashed => {
            let d = (m.cell_w / 3).max(2 * t).max(2);
            for x in rect.x..rect.x + rect.w {
                if (x / d) % 2 == 0 {
                    cv.fill(Rect::new(x, y0, 1, t), color);
                }
            }
        }
    }
}

fn zero() -> Metrics {
    Metrics { px: 0.0, cell_w: 1, cell_h: 1, baseline: 0, underline: 0, strike: 0, stroke: 1 }
}

fn downscale_color(r: Raster, s: f32) -> Raster {
    let w = ((r.width as f32 * s).round() as i32).max(1);
    let h = ((r.height as f32 * s).round() as i32).max(1);
    let mut data = Vec::with_capacity((w * h * 4) as usize);
    for y in 0..h {
        for x in 0..w {
            let sx = ((x as f32 + 0.5) / s) as i32;
            let sy = ((y as f32 + 0.5) / s) as i32;
            let i = ((sy.min(r.height - 1) * r.width + sx.min(r.width - 1)) * 4) as usize;
            data.extend_from_slice(&r.data[i..i + 4]);
        }
    }
    Raster {
        left: (r.left as f32 * s).round() as i32,
        top: (r.top as f32 * s).round() as i32,
        width: w,
        height: h,
        color: true,
        data,
    }
}

fn side_color(snap: &Snapshot, x: u16, y: u16, pad: PaddingStyle) -> Rgb {
    if pad.debug {
        return DEBUG_PADDING;
    }
    match pad.color {
        PaddingColor::Background => snap.default_bg,
        PaddingColor::Extend | PaddingColor::ExtendAlways => cell_bg(snap, x, y),
    }
}

fn cell_bg(snap: &Snapshot, x: u16, y: u16) -> Rgb {
    let c = snap.cell(x, y).expect("cell");
    if c.flags.has(CellFlags::INVERSE) {
        c.fg.unwrap_or(snap.default_fg)
    } else {
        c.bg.unwrap_or(snap.default_bg)
    }
}

fn extends_vertically(snap: &Snapshot, y: u16, mode: PaddingColor) -> bool {
    match mode {
        PaddingColor::Background => false,
        PaddingColor::ExtendAlways => true,
        PaddingColor::Extend => {
            if snap.modes.alt_screen {
                return true;
            }
            !(0..snap.cols).any(|x| {
                let c = snap.cell(x, y).expect("cell");
                let default_bg = c.bg.is_none() && !c.flags.has(CellFlags::INVERSE);
                default_bg || c.text.chars().any(is_powerline)
            })
        }
    }
}

fn is_powerline(c: char) -> bool {
    matches!(c as u32, 0xE0B0..=0xE0D7)
}

#[cfg(test)]
pub fn colors(snap: &Snapshot, x: u16, y: u16) -> (Rgb, Rgb) {
    colors_with(snap, x, y, &Look::default())
}

pub fn colors_with(snap: &Snapshot, x: u16, y: u16, look: &Look) -> (Rgb, Rgb) {
    let cell = snap.cell(x, y).expect("cell");
    let f = cell.flags;
    let mut fg = cell.fg.unwrap_or(snap.default_fg);
    let mut bg = cell.bg.unwrap_or(snap.default_bg);
    let selected = f.has(CellFlags::SELECTED);
    let themed = selected && (look.selection_bg.is_some() || look.selection_fg.is_some());
    if f.has(CellFlags::INVERSE) != (selected && !themed) {
        std::mem::swap(&mut fg, &mut bg);
    }
    if themed {
        bg = look.selection_bg.unwrap_or(bg);
        if let Some(sf) = look.selection_fg {
            if super::contrast::ratio(sf, bg) >= super::contrast::ratio(fg, bg) {
                fg = sf;
            }
        }
    }
    if f.has(CellFlags::FAINT) {
        fg = mix(fg, bg, 128);
    }
    if f.has(CellFlags::INVISIBLE) {
        fg = bg;
    }
    (fg, bg)
}

#[cfg(test)]
mod tests {
    use super::*;
    use haetty_core::{Cell, Cursor};

    const FG: Rgb = Rgb { r: 200, g: 200, b: 200 };
    const BG: Rgb = Rgb { r: 10, g: 10, b: 10 };
    const RED: Rgb = Rgb { r: 255, g: 0, b: 0 };

    fn snap(cols: u16, rows: u16) -> Snapshot {
        Snapshot {
            cols,
            rows,
            cells: vec![Cell::default(); cols as usize * rows as usize],
            default_fg: FG,
            default_bg: BG,
            ..Default::default()
        }
    }

    fn set(s: &mut Snapshot, x: u16, y: u16, c: Cell) {
        let i = y as usize * s.cols as usize + x as usize;
        s.cells[i] = c;
    }

    #[test]
    fn colors_apply_inverse_selection_faint_invisible() {
        let mut s = snap(4, 1);
        set(&mut s, 0, 0, Cell { fg: Some(RED), flags: CellFlags(CellFlags::INVERSE), ..Default::default() });
        set(&mut s, 1, 0, Cell { flags: CellFlags(CellFlags::SELECTED), ..Default::default() });
        set(&mut s, 2, 0, Cell { flags: CellFlags(CellFlags::INVERSE | CellFlags::SELECTED), ..Default::default() });
        set(&mut s, 3, 0, Cell { flags: CellFlags(CellFlags::FAINT), ..Default::default() });
        assert_eq!(colors(&s, 0, 0), (BG, RED));
        assert_eq!(colors(&s, 1, 0), (BG, FG));
        assert_eq!(colors(&s, 2, 0), (FG, BG));
        assert_eq!(colors(&s, 3, 0).0, mix(FG, BG, 128));
        let mut s = snap(1, 1);
        set(&mut s, 0, 0, Cell { flags: CellFlags(CellFlags::INVISIBLE), ..Default::default() });
        assert_eq!(colors(&s, 0, 0), (BG, BG));
        let sel = Rgb { r: 0x4e, g: 0x4e, b: 0x4e };
        let mut s = snap(2, 1);
        set(&mut s, 0, 0, Cell { fg: Some(RED), flags: CellFlags(CellFlags::SELECTED), ..Default::default() });
        set(&mut s, 1, 0, Cell { flags: CellFlags(CellFlags::SELECTED | CellFlags::INVERSE), ..Default::default() });
        let both = Look { selection_bg: Some(sel), selection_fg: Some(BG), ..Default::default() };
        assert_eq!(colors_with(&s, 0, 0, &both), (BG, sel));
        let bg_only = Look { selection_bg: Some(sel), ..Default::default() };
        assert_eq!(colors_with(&s, 0, 0, &bg_only), (RED, sel));
        assert_eq!(colors_with(&s, 1, 0, &bg_only), (BG, sel), "inverse still applies to the text");
        assert_eq!(colors_with(&s, 0, 0, &Look::default()), colors(&s, 0, 0));
        let t = haetty_core::theme::Theme::builtin("IBM 5153 CGA").unwrap();
        let look = Look::of(&t);
        let rgb = |v: u32| Rgb { r: (v >> 16) as u8, g: (v >> 8) as u8, b: v as u8 };
        let mut s = Snapshot { default_fg: t.foreground, default_bg: t.background, ..snap(4, 1) };
        let sel = CellFlags(CellFlags::SELECTED);
        set(&mut s, 0, 0, Cell { flags: sel, ..Default::default() });
        set(&mut s, 1, 0, Cell { fg: Some(t.palette[4]), flags: sel, ..Default::default() });
        set(&mut s, 2, 0, Cell { fg: Some(t.palette[15]), flags: sel, ..Default::default() });
        set(&mut s, 3, 0, Cell { fg: Some(t.palette[8]), flags: sel, ..Default::default() });
        let fill = rgb(0x4e4e4e);
        assert_eq!(colors_with(&s, 0, 0, &look), (rgb(0xcecece), fill), "default text 5.29 > 2.21: its own");
        assert_eq!(colors_with(&s, 1, 0, &look), (rgb(0x141414), fill), "blue 1.19 < 2.21: the theme's");
        assert_eq!(colors_with(&s, 2, 0, &look), (rgb(0xffffff), fill), "white 8.32: its own");
        assert_eq!(colors_with(&s, 3, 0, &look), (rgb(0x141414), fill), "colour 8 = the fill (1.00): the theme's");
    }

    fn painter() -> Option<Painter> {
        Fonts::load(None).ok().map(|f| Painter::new(f, 16.0))
    }

    fn scene<'a>(s: &'a Snapshot, dirty: &'a [bool], focused: bool, pre: Option<&'a Preedit>) -> Scene<'a> {
        Scene { snap: s, dirty, full: true, focused, preedit: pre, hover_link: None, images: &[] }
    }

    fn render(p: &mut Painter, sc: &Scene) -> Canvas {
        let m = p.metrics();
        let mut cv = Canvas::new((sc.snap.cols as i32 * m.cell_w) as u32, (sc.snap.rows as i32 * m.cell_h) as u32);
        for y in 0..sc.snap.rows {
            p.paint_row(&mut cv, (0, 0), sc, y, PaddingStyle::default());
        }
        cv
    }

    fn count(cv: &Canvas, r: Rect, pred: impl Fn(u32) -> bool) -> usize {
        let mut n = 0;
        for y in r.y..r.y + r.h {
            for x in r.x..r.x + r.w {
                if pred(cv.get(x, y)) {
                    n += 1;
                }
            }
        }
        n
    }

    #[test]
    fn minimum_contrast_leaves_haettys_own_cells_alone() {
        use crate::ui::{self, Compose, Greys, TabView};
        use haetty_proto::wire::{Attention, ClaudeInfo};
        let Some(mut p) = painter() else { return };
        let t = haetty_core::theme::Theme::builtin("IBM 5153 CGA").unwrap();
        let g = Greys::new(t.foreground, t.background, &t.palette);
        let (cols, rows) = (40u16, 4u16);
        let mut screen = Snapshot {
            cols,
            rows: 2,
            cells: vec![Cell::default(); cols as usize * 2],
            default_fg: t.foreground,
            default_bg: t.background,
            ..Default::default()
        };
        let mut row0 = vec![Cell::default(); cols as usize];
        ui::put(&mut row0, 0, "MMMM blue text", t.palette[4], t.background, false);
        screen.cells[..cols as usize].clone_from_slice(&row0);
        let tabs = [
            TabView {
                name: "a",
                exited: false,
                attention: Attention::None,
                observed: false,
                clear: false,
                mail: false,
                console_host: false,
                host: None,
                program: None,
                program_colour: None,
            },
            TabView {
                name: "b",
                exited: false,
                attention: Attention::Ask,
                observed: false,
                clear: false,
                mail: false,
                console_host: false,
                host: None,
                program: None,
                program_colour: None,
            },
        ];
        let info = ClaudeInfo { context_pct: Some(42.0), ..Default::default() };
        let composed = Compose {
            screen: &screen,
            accents: &t.palette,
            cols,
            rows,
            tab_bar: Some(ui::tab_bar(&ui::Bar::auto(&tabs, 0, cols as usize), cols as usize, g)),
            status: Some(ui::status_row_gear(Some(&info), cols as usize, g, "", false, true, false)),
            panel: None,
            diff: None,
            dock: 0,
            palette: None,
            hint: None,
            link: None,
            settings: None,
            gear: Some(ui::Gear { col: cols as usize - 1, row: rows as usize - 1, text: ui::GEAR, hover: false }),
            panes: vec![],
            seps: vec![],
            outline: None,
            strip: None,
        }
        .build();
        p.set_look(Look { min_contrast: 4.5, ..Look::of(&t) });
        let dirty = vec![true; rows as usize];
        let cv = render(&mut p, &scene(&composed, &dirty, false, None));
        let m = p.metrics();
        let row = |y: i32| Rect::new(0, y * m.cell_h, cols as i32 * m.cell_w, m.cell_h);
        let is = |c: Rgb| move |px: u32| px == crate::render::canvas::pack(c);
        let white = Rgb { r: 255, g: 255, b: 255 };
        assert!(count(&cv, row(1), is(white)) > 0 && count(&cv, row(1), is(t.palette[4])) == 0);
        assert!(count(&cv, row(0), is(t.palette[9])) > 0, "? mark in colour 9");
        assert_eq!(count(&cv, row(0), is(white)), 0);
        assert!(count(&cv, row(3), is(g.dim)) > 0, "dim labels");
        assert_eq!(count(&cv, row(3), is(white)), 0);
        let gear = Rect::new((cols as i32 - 1) * m.cell_w, 3 * m.cell_h, m.cell_w, m.cell_h);
        let cell_bg = cv.get(gear.x, gear.y);
        if p.fonts.text_glyph('\u{2699}') {
            assert!(count(&cv, gear, |px| px != cell_bg) > 0, "the button is drawn");
        }
        let not_grey = |px: u32| {
            let c = crate::render::canvas::unpack(px);
            c.r != c.g || c.g != c.b
        };
        assert_eq!(count(&cv, gear, not_grey), 0, "no colour in the button's cell");
        let brighter_than_dim = |px: u32| crate::render::canvas::unpack(px).r > g.dim.r.max(t.background.r);
        assert_eq!(
            count(&cv, gear, brighter_than_dim),
            0,
            "nothing in the button's cell is brighter than the dim grey"
        );
        p.set_look(Look { min_contrast: 1.0, ..Look::of(&t) });
        let cv1 = render(&mut p, &scene(&composed, &dirty, false, None));
        assert_eq!(count(&cv1, row(1), is(white)), 0, "off at 1");
        let same = (gear.y..gear.y + gear.h).all(|y| (gear.x..gear.x + gear.w).all(|x| cv1.get(x, y) == cv.get(x, y)));
        assert!(same, "the button at 1 as at 4.5");
        assert_eq!(
            count(&cv1, row(0), is(t.palette[9])),
            count(&cv, row(0), is(t.palette[9])),
            "same mark at 1 and 4.5"
        );
    }

    #[test]
    fn wide_character_covers_two_cells_and_spacer_draws_nothing() {
        let Some(mut p) = painter() else { return };
        let mut s = snap(4, 1);
        set(&mut s, 0, 0, Cell { text: "한".into(), width: Width::Wide, ..Default::default() });
        set(&mut s, 1, 0, Cell { width: Width::Spacer, ..Default::default() });
        let cv = render(&mut p, &scene(&s, &[true], true, None));
        let m = p.metrics();
        let bgp = crate::render::canvas::pack(BG);
        let first = count(&cv, Rect::new(0, 0, m.cell_w, m.cell_h), |px| px != bgp);
        let second = count(&cv, Rect::new(m.cell_w, 0, m.cell_w, m.cell_h), |px| px != bgp);
        let rest = count(&cv, Rect::new(2 * m.cell_w, 0, 2 * m.cell_w, m.cell_h), |px| px != bgp);
        if p.fonts.resolve('한', Style::default(), Presentation::Text).is_some() {
            assert!(first > 0 && second > 0, "glyph spans both cells ({first}, {second})");
        }
        assert_eq!(rest, 0);
    }

    #[test]
    fn underline_and_strikethrough_rows() {
        let Some(mut p) = painter() else { return };
        let mut s = snap(2, 1);
        set(&mut s, 0, 0, Cell { flags: CellFlags(CellFlags::UNDERLINE), ..Default::default() });
        set(&mut s, 1, 0, Cell { flags: CellFlags(CellFlags::STRIKETHROUGH), ..Default::default() });
        let cv = render(&mut p, &scene(&s, &[true], true, None));
        let m = p.metrics();
        let fgp = crate::render::canvas::pack(FG);
        assert_eq!(cv.get(0, m.underline), fgp);
        assert_eq!(cv.get(m.cell_w - 1, m.underline), fgp);
        assert_eq!(cv.get(m.cell_w, m.strike), fgp);
        assert!(m.strike < m.underline);
        assert_ne!(cv.get(0, m.strike), fgp);
    }

    #[test]
    fn cursor_shapes_and_hollow_when_unfocused() {
        let Some(mut p) = painter() else { return };
        let m = p.metrics();
        let cc = crate::render::canvas::pack(FG);
        let mut s = snap(3, 1);
        let cell = Rect::new(m.cell_w, 0, m.cell_w, m.cell_h);
        for (shape, focused) in [
            (CursorShape::Block, true),
            (CursorShape::Bar, true),
            (CursorShape::Underline, true),
            (CursorShape::Block, false),
        ] {
            s.cursor = Some(Cursor { x: 1, y: 0, shape, blinking: false });
            let cv = render(&mut p, &scene(&s, &[true], focused, None));
            let lit = count(&cv, cell, |px| px == cc);
            let total = (m.cell_w * m.cell_h) as usize;
            let center = cv.get(m.cell_w + m.cell_w / 2, m.cell_h / 2) == cc;
            match (shape, focused) {
                (CursorShape::Block, true) => assert_eq!(lit, total),
                (CursorShape::Bar, true) => {
                    assert!(cv.get(m.cell_w, m.cell_h / 2) == cc && !center && lit < total / 2)
                }
                (CursorShape::Underline, true) => {
                    assert!(cv.get(m.cell_w + 1, m.cell_h - 1) == cc && !center && lit < total / 2)
                }
                _ => assert!(cv.get(m.cell_w, 0) == cc && cv.get(2 * m.cell_w - 1, m.cell_h - 1) == cc && !center),
            }
            assert_eq!(count(&cv, Rect::new(0, 0, m.cell_w, m.cell_h), |px| px == cc), 0);
        }
    }

    #[test]
    fn hollow_cursor_flag_draws_a_frame_two_cells_wide_for_a_wide_cell() {
        let Some(mut p) = painter() else { return };
        let m = p.metrics();
        let cc = crate::render::canvas::pack(FG);
        let mut s = snap(5, 1);
        set(&mut s, 1, 0, Cell { flags: CellFlags(CellFlags::HOLLOW_CURSOR), ..Default::default() });
        set(
            &mut s,
            3,
            0,
            Cell { width: Width::Wide, flags: CellFlags(CellFlags::HOLLOW_CURSOR), ..Default::default() },
        );
        set(&mut s, 4, 0, Cell { width: Width::Spacer, ..Default::default() });
        let cv = render(&mut p, &scene(&s, &[true], true, None));
        let center = |x: i32, w: i32| cv.get(x * m.cell_w + w * m.cell_w / 2, m.cell_h / 2) == cc;
        assert!(cv.get(m.cell_w, 0) == cc && cv.get(2 * m.cell_w - 1, m.cell_h - 1) == cc && !center(1, 1));
        assert!(cv.get(3 * m.cell_w, 0) == cc && cv.get(5 * m.cell_w - 1, m.cell_h - 1) == cc && !center(3, 2));
        assert_eq!(count(&cv, Rect::new(0, 0, m.cell_w, m.cell_h), |px| px == cc), 0);
        assert_eq!(count(&cv, Rect::new(2 * m.cell_w, 0, m.cell_w, m.cell_h), |px| px == cc), 0);
    }

    #[test]
    fn block_cursor_shows_glyph_in_background_colour() {
        let Some(mut p) = painter() else { return };
        let mut s = snap(1, 1);
        set(&mut s, 0, 0, Cell { text: "M".into(), ..Default::default() });
        s.cursor = Some(Cursor { x: 0, y: 0, shape: CursorShape::Block, blinking: false });
        let cv = render(&mut p, &scene(&s, &[true], true, None));
        let bgp = crate::render::canvas::pack(BG);
        let m = p.metrics();
        assert!(count(&cv, Rect::new(0, 0, m.cell_w, m.cell_h), |px| px == bgp) > 0);
    }

    #[test]
    fn preedit_is_drawn_underlined_at_the_cursor() {
        let Some(mut p) = painter() else { return };
        let mut s = snap(6, 1);
        s.cursor = Some(Cursor { x: 2, y: 0, shape: CursorShape::Block, blinking: false });
        let pre = Preedit { text: "한".into(), cursor: None };
        let cv = render(&mut p, &scene(&s, &[true], true, Some(&pre)));
        let m = p.metrics();
        let fgp = crate::render::canvas::pack(FG);
        assert_eq!(cv.get(2 * m.cell_w, m.underline), fgp);
        assert_eq!(cv.get(4 * m.cell_w - 1, m.underline), fgp);
        assert_ne!(cv.get(4 * m.cell_w + 1, m.underline), fgp);
    }

    #[test]
    fn rows_repaint_independently() {
        let Some(mut p) = painter() else { return };
        let mut s = snap(3, 2);
        set(&mut s, 0, 0, Cell { text: "g".into(), ..Default::default() });
        set(&mut s, 0, 1, Cell { text: "Ê".into(), ..Default::default() });
        let full = render(&mut p, &scene(&s, &[true, true], true, None));
        let mut again = Canvas::new(full.width, full.height);
        again.pixels.clone_from(&full.pixels);
        p.paint_row(&mut again, (0, 0), &scene(&s, &[false, true], true, None), 1, PaddingStyle::default());
        assert!(again.pixels == full.pixels);
    }

    fn placed(p: &mut Painter, c: char, span: u8) -> Option<(usize, Rect)> {
        let (key, x, y) = p.place(c, span, Style::default(), Presentation::of(&c.to_string()))?;
        let g = p.glyphs.get(&key)?.as_ref()?;
        Some((key.face, Rect::new(x, y, g.width, g.height)))
    }

    #[test]
    fn synthetic_bold_never_has_less_ink_than_regular() {
        let Ok(fonts) = Fonts::load(None) else { return };
        let mut p = Painter::new(fonts, 16.0);
        let bold = Style { bold: true, italic: false };
        let ink = |p: &mut Painter, c: char, st: Style| -> Option<(u32, bool)> {
            let (key, _, _) = p.place(c, 2, st, Presentation::Text)?;
            let g = p.glyphs.get(&key)?.as_ref()?;
            Some((g.data.iter().map(|&v| v as u32).sum(), key.bold))
        };
        let sample = "드관프걸받라이버그래픽카와무해요한글서로소통해도좋아어느가지폴더에서두줄덧붙여남의은말참고만내승인으로키쓰니읽기별있을거든";
        let mut synthetic = 0;
        for scale in [1.0f32, 1.25, 1.5, 1.75, 2.0] {
            p.set_px(11.0 * 96.0 / 72.0 * scale);
            for c in sample.chars() {
                let (Some((r, _)), Some((b, synth))) = (ink(&mut p, c, Style::default()), ink(&mut p, c, bold)) else {
                    continue;
                };
                assert!(b >= r, "{c} at scale {scale}: bold ink {b} < regular {r} (synthetic {synth})");
                let Some(reg_res) = p.fonts.resolve(c, Style::default(), Presentation::Text) else { continue };
                let fit = p.fit(reg_res.face, reg_res.glyph, 2, c, true);
                let forced = GlyphKey {
                    face: reg_res.face,
                    glyph: reg_res.glyph,
                    px_bits: fit.px.to_bits(),
                    bold: true,
                    strike: None,
                    italic: false,
                };
                let plain_key = GlyphKey { bold: false, ..forced };
                if let (Some(pg), Some(bg)) = (
                    p.raster(plain_key).map(|g| (g.left, g.top, g.width, g.height, g.data.clone())),
                    p.raster(forced).map(|g| (g.left, g.top, g.width, g.height, g.data.clone())),
                ) {
                    let psum: u64 = pg.4.iter().map(|&v| u64::from(v)).sum();
                    let bsum: u64 = bg.4.iter().map(|&v| u64::from(v)).sum();
                    synthetic += 1;
                    assert!(bsum > psum, "{c} forced synthetic bold at scale {scale}: {bsum} <= {psum}");
                    let plain_img = swash::scale::image::Image {
                        placement: swash::zeno::Placement {
                            left: pg.0,
                            top: pg.1,
                            width: pg.2 as u32,
                            height: pg.3 as u32,
                        },
                        data: pg.4,
                        content: Content::Mask,
                        source: Source::Outline,
                    };
                    let bold_img = swash::scale::image::Image {
                        placement: swash::zeno::Placement {
                            left: bg.0,
                            top: bg.1,
                            width: bg.2 as u32,
                            height: bg.3 as u32,
                        },
                        data: bg.4,
                        content: Content::Mask,
                        source: Source::Outline,
                    };
                    assert!(
                        !embolden_collapsed(&plain_img, &bold_img),
                        "{c} at scale {scale}: rasterized synthetic bold still lost strokes"
                    );
                }
            }
        }
        eprintln!("{synthetic} forced synthetic bold glyphs checked");
    }

    #[test]
    fn real_bold_hangul_gives_way_to_emboldened_regular_only_where_it_would_be_smaller_and_lighter() {
        let Ok(fonts) = Fonts::load(None) else { return };
        let mut p = Painter::new(fonts, 16.0);
        let (mut kept, mut replaced) = (0, 0);
        for pt in [9.0f32, 10.0, 11.0, 12.0, 14.0] {
            for scale in [1.0f32, 1.25, 1.5, 1.75, 2.0] {
                p.set_px(pt * 96.0 / 72.0 * scale);
                for c in "드관프걸통좋폴은을붙한글".chars() {
                    for italic in [false, true] {
                        let style = Style { bold: true, italic };
                        let Some(bold) = p.fonts.resolve(c, style, Presentation::Text) else { continue };
                        let plain = Style { bold: false, italic };
                        let regular = p.fonts.resolve(c, plain, Presentation::Text).expect("regular");
                        if bold.synth_bold || p.fonts.is_primary(bold.face) || bold.face == regular.face {
                            continue;
                        }
                        let bold_px = p.fit(bold.face, bold.glyph, 2, c, false).px;
                        let regular_px = p.fit(regular.face, regular.glyph, 2, c, false).px;
                        let (key, _, _) = p.place(c, 2, style, Presentation::Text).expect("placed");
                        let same_family = p.fonts.face(bold.face).name == p.fonts.face(regular.face).name;
                        let bold_ink = p.ink_total(bold.face, bold.glyph, bold_px);
                        let regular_ink = p.ink_total(regular.face, regular.glyph, regular_px);
                        if same_family && bold_px < regular_px && bold_ink < regular_ink {
                            assert_eq!((key.face, key.bold), (regular.face, true), "{c} {pt} pt at scale {scale}");
                            assert_eq!(f32::from_bits(key.px_bits), regular_px, "{c} {pt} pt at scale {scale}");
                            replaced += 1;
                        } else {
                            assert_eq!((key.face, key.bold), (bold.face, false), "{c} {pt} pt at scale {scale}");
                            kept += 1;
                        }
                    }
                }
            }
        }
        eprintln!("real Bold kept {kept} times, replaced {replaced} times");
    }

    #[test]
    fn fallback_hangul_stays_inside_its_span() {
        for family in [None, Some("IBM Plex Mono")] {
            let fonts = match Fonts::load(family) {
                Ok(f) => f,
                Err(e) => {
                    eprintln!("no fonts ({e}); skipped");
                    return;
                }
            };
            if let Some(want) = family {
                if fonts.primary().name != want {
                    eprintln!("{want} not installed; skipped");
                    continue;
                }
            }
            let mut p = Painter::new(fonts, 16.0);
            let Some(probe) = p.fonts.resolve('한', Style::default(), Presentation::Text) else {
                eprintln!("no Hangul font installed; skipped");
                return;
            };
            if p.fonts.is_primary(probe.face) {
                eprintln!("{} covers Hangul in primary; skipped", p.fonts.primary().name);
                continue;
            }
            let mut checked = 0;
            for pt in [11.0f32, 13.0, 14.0] {
                for scale in [1.0f32, 1.25, 1.5, 1.75, 2.0] {
                    p.set_px(pt * 96.0 / 72.0 * scale);
                    let m = p.metrics();
                    for bold in [false, true] {
                        let style = Style { bold, italic: false };
                        for c in "가한글똠뷁쀍읽ㄱㅎㅏㅢ소느폴줄말만내인키니별거".chars() {
                            let (key, x, y) = p.place(c, 2, style, Presentation::Text).expect("placed");
                            let g = p.glyphs.get(&key).and_then(|g| g.as_ref()).expect("raster");
                            let (w, h) = (g.width, g.height);
                            assert!(
                                x >= 0 && x + w <= 2 * m.cell_w && y >= 0 && y + h <= m.cell_h,
                                "{} {c} {pt} pt x{scale} bold {bold}: ink {x}..{} x {y}..{} outside {}x{}",
                                p.fonts.primary().name,
                                x + w,
                                y + h,
                                2 * m.cell_w,
                                m.cell_h
                            );
                            checked += 1;
                        }
                    }
                }
            }
            eprintln!("{} -> {checked} Hangul glyphs inside their spans", p.fonts.primary().name);
        }
    }

    #[test]
    fn wide_fallback_hangul_fills_two_cells() {
        let Ok(fonts) = Fonts::load(None) else { return };
        let mut p = Painter::new(fonts, 16.0);
        let primary = p.fonts.primary().name.clone();
        for px in [11.0 * 96.0 / 72.0, 14.0 * 96.0 / 72.0, 16.0, 24.0] {
            p.set_px(px);
            let m = p.metrics();
            let span_w = 2 * m.cell_w;
            for c in "한글입력테스트뷁".chars() {
                let Some((face, b)) = placed(&mut p, c, 2) else {
                    eprintln!("no font for {c}; skipped");
                    return;
                };
                let name = p.fonts.face(face).name.clone();
                if p.fonts.is_primary(face) {
                    eprintln!("{primary} has {c}; nothing to test");
                    return;
                }
                let (left, right) = (b.x, span_w - (b.x + b.w));
                let ratio = b.w as f32 / span_w as f32;
                let glyph = p.fonts.resolve(c, Style::default(), Presentation::Text).expect("glyph").glyph;
                let unscaled =
                    p.ink(face, glyph, m.px, false).map(|i| (i.w, m.baseline - i.top, m.baseline - i.top + i.h));
                let fit = p.fit(face, glyph, 2, c, false);
                eprintln!(
                    "{primary} + {name} px {px:.2}→{:.2} cell {}x{} base {} {c}: ink {} of {span_w} ({ratio:.2}; unscaled {unscaled:?}), margins {left}/{right}, rows {}..{}",
                    fit.px, m.cell_w, m.cell_h, m.baseline, b.w, b.y, b.y + b.h
                );
                let min = if "한글스트".contains(c) { 0.72 } else { 0.60 };
                assert!(ratio >= min, "{c} at {px}: ink {} of {span_w}", b.w);
                if let Some((w, top, bottom)) = unscaled {
                    if top >= 0 && bottom <= m.cell_h {
                        assert!(b.w + 1 >= w, "{c} at {px}: narrower than unscaled ({} < {w})", b.w);
                    }
                }
                assert!((left - right).abs() <= 1, "{c} at {px}: margins {left}/{right}");
                assert!(b.y >= 0 && b.y + b.h <= m.cell_h, "{c} at {px}: rows {}..{} of {}", b.y, b.y + b.h, m.cell_h);
            }
        }
    }

    #[test]
    fn primary_wide_hangul_is_not_rescaled() {
        let name = "Noto Sans Mono CJK KR";
        let Ok(fonts) = Fonts::load(Some(name)) else { return };
        if fonts.primary().name != name {
            eprintln!("{name} not installed; skipped");
            return;
        }
        let mut p = Painter::new(fonts, 16.0);
        let res = p.fonts.resolve('한', Style::default(), Presentation::Text).expect("한");
        assert!(p.fonts.is_primary(res.face));
        let fit = p.fit(res.face, res.glyph, 2, '한', false);
        let plain = p.plain_fit(res.face, res.glyph, 2);
        assert_eq!((fit.px, fit.dx), (plain.px, plain.dx));
        assert_eq!(fit.px, p.metrics().px);
        assert!(p.wide_fallback_fit(res.face, res.glyph, 2, '한', false).is_none());
    }

    #[test]
    fn box_drawing_is_unaffected_by_wide_fallback_scaling() {
        let Some(mut p) = painter() else { return };
        let mut s = snap(2, 1);
        set(&mut s, 0, 0, Cell { text: "─".into(), width: Width::Wide, ..Default::default() });
        set(&mut s, 1, 0, Cell { width: Width::Spacer, ..Default::default() });
        let cv = render(&mut p, &scene(&s, &[true], true, None));
        let m = p.metrics();
        let fgp = crate::render::canvas::pack(FG);
        let mid = (0..m.cell_h).find(|&y| cv.get(0, y) == fgp).expect("line");
        assert!((0..2 * m.cell_w).all(|x| cv.get(x, mid) == fgp));
    }

    const BLUE: Rgb = Rgb { r: 0, g: 0, b: 200 };

    fn padded(p: &mut Painter, s: &Snapshot, color: PaddingColor, debug: bool, pad: i32) -> Canvas {
        let m = p.metrics();
        let w = s.cols as i32 * m.cell_w + 2 * pad + 3;
        let h = s.rows as i32 * m.cell_h + 2 * pad + 1;
        let mut cv = Canvas::new(w as u32, h as u32);
        let style = PaddingStyle { min: (pad as u32, pad as u32), balance: false, color, debug };
        let sc = Scene { snap: s, dirty: &[], full: true, focused: true, preedit: None, hover_link: None, images: &[] };
        for y in 0..s.rows {
            p.paint_row(&mut cv, (pad, pad), &sc, y, style);
        }
        p.paint_vertical_padding(&mut cv, (pad, pad), &sc, true, style);
        p.paint_vertical_padding(&mut cv, (pad, pad), &sc, false, style);
        cv
    }

    fn two_by_two() -> Snapshot {
        let mut s = snap(2, 2);
        for (x, y) in [(0, 0), (1, 0), (1, 1)] {
            set(&mut s, x, y, Cell { bg: Some(BLUE), ..Default::default() });
        }
        s
    }

    #[test]
    fn a_program_bar_cell_gets_a_two_stroke_bar_at_its_left_edge_in_its_own_colour() {
        let Some(mut p) = painter() else { return };
        let m = p.metrics();
        let orange = Rgb { r: 0xd9, g: 0x77, b: 0x57 };
        let mut s = snap(2, 1);
        set(
            &mut s,
            1,
            0,
            Cell { flags: CellFlags(CellFlags::PROGRAM_BAR), underline_color: Some(orange), ..Default::default() },
        );
        let cv = padded(&mut p, &s, PaddingColor::Background, false, 6);
        let (c, bg) = (crate::render::canvas::pack(orange), crate::render::canvas::pack(BG));
        let x0 = 6 + m.cell_w;
        let bar = (m.stroke * 2).max(2);
        for y in [6, 6 + m.cell_h / 2, 6 + m.cell_h - 1] {
            assert_eq!(cv.get(x0, y), c, "bar at the cell's left edge, row {y}");
            assert_eq!(cv.get(x0 + bar - 1, y), c);
            assert_eq!(cv.get(x0 + bar, y), bg, "only {bar} px wide");
            assert_eq!(cv.get(x0 - 1, y), bg, "nothing in the cell before");
        }
        assert_eq!(cv.get(6, 6), bg);
    }

    #[test]
    fn padding_background_mode_uses_default_bg_everywhere() {
        let Some(mut p) = painter() else { return };
        let cv = padded(&mut p, &two_by_two(), PaddingColor::Background, false, 6);
        let bg = crate::render::canvas::pack(BG);
        assert_eq!(cv.get(0, 0), bg);
        assert_eq!(cv.get(cv.width as i32 - 1, cv.height as i32 - 1), bg);
        assert_eq!(cv.get(0, 6), bg);
    }

    #[test]
    fn padding_extend_takes_the_cells_colour_not_the_selection() {
        let Some(mut p) = painter() else { return };
        let mut s = two_by_two();
        for c in s.cells.iter_mut() {
            c.flags.0 |= CellFlags::SELECTED;
        }
        let plain = padded(&mut p, &two_by_two(), PaddingColor::Extend, false, 6);
        let selected = padded(&mut p, &s, PaddingColor::Extend, false, 6);
        let (w, h) = (plain.width as i32, plain.height as i32);
        for (x, y) in [(0, 6), (w - 1, 6), (6, 0), (w - 1, 0), (0, h - 1)] {
            assert_eq!(selected.get(x, y), plain.get(x, y), "padding at {x},{y}");
        }
    }

    #[test]
    fn padding_extend_copies_edge_cells_with_heuristics() {
        let Some(mut p) = painter() else { return };
        let m = p.metrics();
        let s = two_by_two();
        let (blue, bg) = (crate::render::canvas::pack(BLUE), crate::render::canvas::pack(BG));
        let cv = padded(&mut p, &s, PaddingColor::Extend, false, 6);
        let (w, h) = (cv.width as i32, cv.height as i32);
        assert_eq!(cv.get(0, 6), blue);
        assert_eq!(cv.get(w - 1, 6), blue);
        assert_eq!(cv.get(0, 6 + m.cell_h), bg);
        assert_eq!(cv.get(w - 1, 6 + m.cell_h), blue);
        assert_eq!(cv.get(6, 0), blue);
        assert_eq!(cv.get(w - 1, 0), blue);
        assert_eq!(cv.get(6 + m.cell_w, h - 1), bg);
        let mut alt = s.clone();
        alt.modes.alt_screen = true;
        let cv = padded(&mut p, &alt, PaddingColor::Extend, false, 6);
        assert_eq!(cv.get(6 + m.cell_w, cv.height as i32 - 1), blue);
        let cv = padded(&mut p, &s, PaddingColor::ExtendAlways, false, 6);
        assert_eq!(cv.get(6 + m.cell_w, cv.height as i32 - 1), blue);
        assert_eq!(cv.get(0, cv.height as i32 - 1), bg);
    }

    #[test]
    fn padding_extend_skips_powerline_rows() {
        let Some(mut p) = painter() else { return };
        let mut s = snap(2, 1);
        set(&mut s, 0, 0, Cell { bg: Some(BLUE), text: "\u{e0b0}".into(), ..Default::default() });
        set(&mut s, 1, 0, Cell { bg: Some(BLUE), ..Default::default() });
        let cv = padded(&mut p, &s, PaddingColor::Extend, false, 6);
        assert_eq!(cv.get(6, 0), crate::render::canvas::pack(BG));
    }

    #[test]
    fn debug_padding_is_red_and_grid_is_not() {
        let Some(mut p) = painter() else { return };
        let m = p.metrics();
        let cv = padded(&mut p, &two_by_two(), PaddingColor::Extend, true, 6);
        let red = crate::render::canvas::pack(DEBUG_PADDING);
        let (w, h) = (cv.width as i32, cv.height as i32);
        for (x, y) in [(0, 0), (w - 1, 0), (0, h - 1), (w - 1, h - 1), (5, 10), (w - 2, 10), (10, 5), (10, h - 2)] {
            assert_eq!(cv.get(x, y), red, "({x},{y})");
        }
        assert_ne!(cv.get(6, 6), red);
        assert_ne!(cv.get(6 + 2 * m.cell_w - 1, 6 + 2 * m.cell_h - 1), red);
    }

    #[test]
    fn symbols_stay_inside_their_cell_at_every_size_and_scale() {
        let Some(mut p) = painter() else { return };
        let bgp = super::super::canvas::pack(BG);
        let font_check = |p: &mut Painter| {
            p.set_px(13.0 * 96.0 / 72.0);
            let cell_w = p.metrics().cell_w;
            placed(p, '✓', 1).map(|(_, b)| (b.x, b.x + b.w, cell_w))
        };
        p.set_symbols(Symbols::FONT);
        eprintln!("font ✓ at 13 pt: ink x {:?} (from, to, cell width)", font_check(&mut p));
        for pt in [11.0f64, 13.0, 14.0] {
            for scale in [1.0f64, 1.25, 1.5, 2.0] {
                p.set_px((pt * 96.0 / 72.0 * scale) as f32);
                let m = p.metrics();
                for c in ['○', '◌', '●', '□', '▸', '▾', '⚙', '✓'] {
                    if let Some((face, b)) = placed(&mut p, c, 1) {
                        let out = b.x < 0 || b.x + b.w > m.cell_w || b.y < 0 || b.y + b.h > m.cell_h;
                        eprintln!(
                            "font {c} at {pt} pt x{scale}: {} ink x {}..{} y {}..{} in {}x{}{}",
                            p.fonts.face(face).name,
                            b.x,
                            b.x + b.w,
                            b.y,
                            b.y + b.h,
                            m.cell_w,
                            m.cell_h,
                            if out { " CLIPPED" } else { "" }
                        );
                    }
                }
            }
        }
        p.set_ceil_width(true);
        for pt in [11.0f64, 13.0, 14.0] {
            for scale in [1.0f64, 1.25, 1.5, 2.0] {
                p.set_px((pt * 96.0 / 72.0 * scale) as f32);
                let ink = placed(&mut p, '✓', 1).map(|(_, b)| (b.x, b.x + b.w));
                eprintln!("ceil, unfitted ✓ at {pt} pt x{scale}: ink x {ink:?} of {}", p.metrics().cell_w);
            }
        }
        p.set_ceil_width(false);
        let draw = Symbols::DRAW;
        for symbols in [draw, Symbols { gear: false, ..draw }, Symbols { arrows: false, gear: false, ..draw }] {
            p.set_symbols(symbols);
            for pt in [11.0f64, 13.0, 14.0] {
                for scale in [1.0f64, 1.25, 1.5, 2.0] {
                    p.set_px((pt * 96.0 / 72.0 * scale) as f32);
                    let m = p.metrics();
                    for c in ['○', '◌', '●', '□', '▸', '▾', '⚙', '✓'] {
                        let at = format!("{c} at {pt} pt x{scale} ({}x{}, {symbols:?})", m.cell_w, m.cell_h);
                        if !symbols.drawn(c) {
                            let Some((face, b)) = placed(&mut p, c, 1) else { continue };
                            let face = p.fonts.face(face).name.clone();
                            assert!(
                                b.x >= 0 && b.x + b.w <= m.cell_w && b.y >= 0 && b.y + b.h <= m.cell_h,
                                "{at}: {face} ink x {}..{} y {}..{}",
                                b.x,
                                b.x + b.w,
                                b.y,
                                b.y + b.h
                            );
                            let (left, right) = (b.x, m.cell_w - b.x - b.w);
                            assert!((left - right).abs() <= 1, "{at}: {face} margins {left}/{right}");
                        }
                        let mut s = snap(3, 1);
                        set(&mut s, 1, 0, Cell { text: c.to_string(), ..Default::default() });
                        let dirty = [true];
                        let cv = render(&mut p, &scene(&s, &dirty, false, None));
                        let side = |x: i32| count(&cv, Rect::new(x, 0, m.cell_w, m.cell_h), |px| px != bgp);
                        assert_eq!(side(0) + side(2 * m.cell_w), 0, "{at}: ink beside its cell");
                        assert!(side(m.cell_w) > 0, "{at}: no ink");
                    }
                }
            }
        }
    }
}
