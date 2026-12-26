use std::f32::consts::TAU;

use haetty_core::Rgb;

use super::boxdraw::centred;
use super::canvas::{Canvas, Rect};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Symbols {
    pub circles: bool,
    pub arrows: bool,
    pub gear: bool,
    pub fit: bool,
}

impl Symbols {
    pub const FONT: Symbols = Symbols { circles: false, arrows: false, gear: false, fit: false };
    pub const DRAW: Symbols = Symbols { circles: true, arrows: true, gear: true, fit: true };

    pub fn named(name: Option<&str>) -> Symbols {
        match name {
            Some("draw") => Symbols::DRAW,
            _ => Symbols::FONT,
        }
    }

    pub fn drawn(self, c: char) -> bool {
        match c {
            '○' | '◌' | '●' | '□' => self.circles,
            '▸' | '▾' => self.arrows,
            '⚙' => self.gear,
            _ => false,
        }
    }

    pub fn fitted(self, c: char) -> bool {
        self.fit && matches!(c, '✓' | '▸' | '▾' | '⚙') && !self.drawn(c)
    }
}

const SUB: i32 = 4;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Frame {
    pub cx: f32,
    pub cy: f32,
    pub radius: f32,
    pub light: f32,
}

pub fn frame(r: Rect, light: i32) -> Frame {
    let light = light.max(1);
    let cy = centred(r.h, light) as f32 + light as f32 / 2.0;
    let radius = (r.w as f32 / 2.0).min(cy).min(r.h as f32 - cy);
    Frame { cx: r.w as f32 / 2.0, cy, radius, light: light as f32 }
}

pub fn draw(cv: &mut Canvas, c: char, r: Rect, light: i32, fg: Rgb) -> bool {
    let f = frame(r, light);
    let ring = |x: f32, y: f32| {
        let d = (x - f.cx).hypot(y - f.cy);
        d <= f.radius && d >= f.radius - f.light
    };
    match c {
        '○' => paint(cv, r, fg, ring),
        '●' => paint(cv, r, fg, |x, y| (x - f.cx).hypot(y - f.cy) <= f.radius),
        '◌' => {
            let dots = 8.0;
            paint(cv, r, fg, |x, y| {
                let a = (y - f.cy).atan2(x - f.cx) / TAU * dots + 0.25;
                ring(x, y) && a - a.floor() < 0.5
            })
        }
        '□' => {
            let inset = (r.w as f32 * 0.1).round().max(1.0);
            let side = r.w as f32 - 2.0 * inset;
            let (x0, y0) = (inset, (f.cy - side / 2.0).round());
            let (x1, y1) = (x0 + side, y0 + side);
            let t = f.light;
            paint(cv, r, fg, |x, y| {
                let outer = x >= x0 && x < x1 && y >= y0 && y < y1;
                let inner = x >= x0 + t && x < x1 - t && y >= y0 + t && y < y1 - t;
                outer && !inner
            })
        }
        '▸' | '▾' => {
            let half = r.w as f32 * 0.32;
            let len = r.w as f32 * 0.55;
            let (a, b) = if c == '▸' { (f.cx - len / 2.0, f.cy) } else { (f.cx, f.cy - len / 2.0) };
            let tri = |u: f32, v: f32| u >= 0.0 && u <= len && v.abs() <= half * (1.0 - u / len);
            if c == '▸' {
                paint(cv, r, fg, |x, y| tri(x - a, y - b))
            } else {
                paint(cv, r, fg, |x, y| tri(y - b, x - a))
            }
        }
        '⚙' => {
            let (teeth, inner, hole) = (8.0, f.radius * 0.72, f.radius * 0.32);
            paint(cv, r, fg, |x, y| {
                let d = (x - f.cx).hypot(y - f.cy);
                let a = (y - f.cy).atan2(x - f.cx) / TAU * teeth + 0.25;
                let limit = if a - a.floor() < 0.5 { f.radius } else { inner };
                d <= limit && d >= hole
            })
        }
        _ => return false,
    }
    true
}

fn paint(cv: &mut Canvas, r: Rect, fg: Rgb, inside: impl Fn(f32, f32) -> bool) {
    let step = 1.0 / SUB as f32;
    for py in 0..r.h {
        for px in 0..r.w {
            let mut n = 0;
            for sy in 0..SUB {
                for sx in 0..SUB {
                    let x = px as f32 + (sx as f32 + 0.5) * step;
                    let y = py as f32 + (sy as f32 + 0.5) * step;
                    n += i32::from(inside(x, y));
                }
            }
            if n > 0 {
                cv.blend(r.x + px, r.y + py, fg, (n * 255 / (SUB * SUB)) as u8);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::boxdraw;
    use super::*;

    const FG: Rgb = Rgb { r: 255, g: 255, b: 255 };
    const PAD: i32 = 4;
    const SHAPES: [char; 7] = ['○', '◌', '●', '□', '▸', '▾', '⚙'];

    fn cells() -> Vec<(i32, i32, i32)> {
        let mut v = vec![];
        for pt in [11.0f64, 13.0, 14.0] {
            for scale in [1.0f64, 1.25, 1.5, 2.0] {
                let px = (pt * 96.0 / 72.0 * scale) as f32;
                let (w, h) = ((px * 0.6).round() as i32, (px * 1.3).round() as i32);
                for light in 1..=(px / 14.0).ceil() as i32 {
                    v.push((w, h, light));
                    v.push((w + 1, h, light));
                }
            }
        }
        v
    }

    fn drawn(c: char, w: i32, h: i32, light: i32) -> Canvas {
        let mut cv = Canvas::new((w + 2 * PAD) as u32, (h + 2 * PAD) as u32);
        let r = Rect::new(PAD, PAD, w, h);
        if !draw(&mut cv, c, r, light, FG) {
            assert!(boxdraw::draw(&mut cv, c, r, light, FG), "{c} is neither a shape nor a line");
        }
        cv
    }

    fn alpha(cv: &Canvas, x: i32, y: i32) -> u32 {
        cv.get(x + PAD, y + PAD) & 0xff
    }

    fn ink(cv: &Canvas, w: i32, h: i32) -> Vec<(i32, i32, u32)> {
        let mut v = vec![];
        for y in -PAD..h + PAD {
            for x in -PAD..w + PAD {
                let a = alpha(cv, x, y);
                if a > 0 {
                    v.push((x, y, a));
                }
            }
        }
        v
    }

    fn centroid(ink: &[(i32, i32, u32)]) -> (f32, f32) {
        let total: f32 = ink.iter().map(|p| p.2 as f32).sum();
        let x = ink.iter().map(|p| (p.0 as f32 + 0.5) * p.2 as f32).sum::<f32>() / total;
        let y = ink.iter().map(|p| (p.1 as f32 + 0.5) * p.2 as f32).sum::<f32>() / total;
        (x, y)
    }

    #[test]
    fn ink_stays_inside_the_cell_at_every_size_and_scale() {
        for (w, h, light) in cells() {
            for c in SHAPES {
                let cv = drawn(c, w, h, light);
                let ink = ink(&cv, w, h);
                assert!(!ink.is_empty(), "{c} {w}x{h} light {light}: no ink");
                let out = ink.iter().find(|p| p.0 < 0 || p.1 < 0 || p.0 >= w || p.1 >= h);
                assert_eq!(out, None, "{c} {w}x{h} light {light}: ink outside the cell");
            }
        }
    }

    #[test]
    fn ring_is_centred_on_the_line_axis_and_meets_both_connectors() {
        for (w, h, light) in cells() {
            let line = drawn('─', w, h, light);
            let rows: Vec<i32> = (0..h).filter(|&y| alpha(&line, 0, y) == 255).collect();
            let axis_y = (rows[0] + rows[rows.len() - 1] + 1) as f32 / 2.0;
            let vline = drawn('│', w, h, light);
            let cols: Vec<i32> = (0..w).filter(|&x| alpha(&vline, x, 0) == 255).collect();
            let axis_x = (cols[0] + cols[cols.len() - 1] + 1) as f32 / 2.0;
            for c in ['○', '●', '◌'] {
                let cv = drawn(c, w, h, light);
                let (cx, cy) = centroid(&ink(&cv, w, h));
                assert!((cy - axis_y).abs() < 0.01, "{c} {w}x{h} light {light}: centre y {cy}, line axis {axis_y}");
                assert!((cx - w as f32 / 2.0).abs() < 0.01, "{c} {w}x{h}: centre x {cx}");
                assert!((cx - axis_x).abs() <= 0.5, "{c} {w}x{h} light {light}: centre x {cx}, vertical line {axis_x}");
            }
            let ring = drawn('○', w, h, light);
            for &y in &rows {
                assert!(alpha(&ring, 0, y) >= 224, "○ {w}x{h} light {light}: left edge row {y} not met");
                assert!(alpha(&ring, w - 1, y) >= 224, "○ {w}x{h} light {light}: right edge row {y} not met");
            }
        }
    }

    #[test]
    fn ring_stroke_is_the_light_line_width() {
        for (w, h, light) in cells() {
            let f = frame(Rect::new(0, 0, w, h), light);
            let ring = drawn('○', w, h, light);
            let row = (f.cy - 0.5).round() as i32;
            let solid = (0..w / 2).take_while(|&x| alpha(&ring, x, row) >= 128).count() as i32;
            assert_eq!(solid, light, "○ {w}x{h} light {light}: stroke {solid}");
            assert_eq!(alpha(&ring, w / 2, row), 0, "○ {w}x{h}: centre filled");
        }
    }

    #[test]
    fn dotted_ring_reads_differently_from_the_ring() {
        for (w, h, light) in cells() {
            let sum = |c: char| ink(&drawn(c, w, h, light), w, h).iter().map(|p| p.2).sum::<u32>() as f32;
            let ratio = sum('◌') / sum('○');
            assert!((0.35..0.65).contains(&ratio), "◌ {w}x{h} light {light}: {ratio} of ○'s ink");
            let f = frame(Rect::new(0, 0, w, h), light);
            let mid = f.radius - f.light / 2.0;
            let dots = drawn('◌', w, h, light);
            let mut runs = 0;
            let mut was = false;
            for i in 0..=720 {
                let a = i as f32 / 720.0 * TAU;
                let (x, y) = (f.cx + mid * a.cos(), f.cy + mid * a.sin());
                let lit = alpha(&dots, x.floor() as i32, y.floor() as i32) >= 128;
                runs += usize::from(lit && !was);
                was = lit;
            }
            assert!(runs >= 6, "◌ {w}x{h} light {light}: {runs} dashes");
        }
    }

    #[test]
    fn disc_covers_the_ring_and_square_is_hollow() {
        for (w, h, light) in cells() {
            let (ring, disc, square) = (drawn('○', w, h, light), drawn('●', w, h, light), drawn('□', w, h, light));
            for (x, y, a) in ink(&ring, w, h) {
                assert!(alpha(&disc, x, y) >= a, "● {w}x{h}: misses ring pixel {x},{y}");
            }
            let f = frame(Rect::new(0, 0, w, h), light);
            let (cx, cy) = ((f.cx - 0.5) as i32, (f.cy - 0.5).round() as i32);
            assert_eq!(alpha(&square, cx, cy), 0, "□ {w}x{h}: filled");
            let (sx, sy) = centroid(&ink(&square, w, h));
            assert!((sx - f.cx).abs() < 0.01 && (sy - f.cy).abs() <= 0.5, "□ {w}x{h}: centre {sx},{sy}");
        }
    }

    #[test]
    fn symbols_by_name() {
        assert_eq!(Symbols::named(None), Symbols::FONT);
        assert_eq!(Symbols::named(Some("font")), Symbols::FONT);
        assert_eq!(Symbols::named(Some("draw")), Symbols::DRAW);
        assert!(Symbols::DRAW.drawn('○') && !Symbols::FONT.drawn('○'));
        assert!(Symbols::DRAW.fitted('✓') && !Symbols::DRAW.fitted('⚙') && !Symbols::DRAW.fitted('▸'));
        let font_gear = Symbols { gear: false, ..Symbols::DRAW };
        assert!(font_gear.fitted('⚙') && !font_gear.drawn('⚙'));
        assert!(!Symbols::DRAW.drawn('a') && !Symbols::DRAW.fitted('a'));
    }
}
