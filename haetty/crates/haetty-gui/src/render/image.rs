use haetty_core::Rgb;
use haetty_desktop::canvas::Canvas as Picture;
use haetty_desktop::wire::Rect as SourceRect;

use super::canvas::{pack, Canvas, Rect};

pub type Bands = Vec<(u32, u32)>;

#[derive(Clone, Copy)]
pub struct Image<'a> {
    pub rect: Rect,
    pub picture: &'a Picture,
    pub dirty: &'a [SourceRect],
    pub full: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Key {
    fw: u32,
    fh: u32,
    rw: u32,
    rh: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Scaler {
    key: Key,
    dw: u32,
    dh: u32,
    ox: u32,
    oy: u32,
    k: u32,
    xs: Vec<u32>,
    ys: Vec<u32>,
}

type Span = (u32, u32);

fn table(n: u32, from: u32, to: u32) -> Vec<u32> {
    (0..n).map(|i| (u64::from(i) * u64::from(from) / u64::from(to)) as u32).collect()
}

fn hit(lo: u32, hi: u32, from: u32, to: u32, k: u32) -> Span {
    let up = |v: u64| (v * u64::from(to)).div_ceil(u64::from(from)) as u32;
    let first = up(u64::from(lo + 1).saturating_sub(u64::from(k)));
    let last = up(u64::from(hi)).min(to);
    (first.min(last), last)
}

impl Scaler {
    pub fn new(fw: u32, fh: u32, rw: u32, rh: u32) -> Option<Scaler> {
        if fw == 0 || fh == 0 || rw == 0 || rh == 0 {
            return None;
        }
        let (dw, dh) = if u64::from(rw) * u64::from(fh) <= u64::from(rh) * u64::from(fw) {
            (rw, ((u64::from(fh) * u64::from(rw) / u64::from(fw)) as u32).max(1))
        } else {
            (((u64::from(fw) * u64::from(rh) / u64::from(fh)) as u32).max(1), rh)
        };
        let k = (fw / dw).min(fh / dh).max(1);
        Some(Scaler {
            key: Key { fw, fh, rw, rh },
            dw,
            dh,
            ox: (rw - dw) / 2,
            oy: (rh - dh) / 2,
            k,
            xs: table(dw, fw, dw),
            ys: table(dh, fh, dh),
        })
    }

    #[cfg(test)]
    pub fn area(&self) -> (u32, u32, u32, u32) {
        (self.ox, self.oy, self.dw, self.dh)
    }

    pub fn box_size(&self) -> u32 {
        if self.k >= 2 {
            self.k
        } else {
            1
        }
    }

    pub fn source_to_local(&self, r: SourceRect) -> Option<(Span, Span)> {
        let (fw, fh) = (self.key.fw, self.key.fh);
        let (x0, y0) = (u32::from(r.x).min(fw), u32::from(r.y).min(fh));
        let (x1, y1) = ((x0 + u32::from(r.w)).min(fw), (y0 + u32::from(r.h)).min(fh));
        if x1 <= x0 || y1 <= y0 {
            return None;
        }
        let k = self.box_size();
        let cols = hit(x0, x1, fw, self.dw, k);
        let rows = hit(y0, y1, fh, self.dh, k);
        if cols.1 <= cols.0 || rows.1 <= rows.0 {
            return None;
        }
        Some(((cols.0 + self.ox, cols.1 + self.ox), (rows.0 + self.oy, rows.1 + self.oy)))
    }

    pub fn paint(
        &self,
        dst: &mut Canvas,
        pic: &Picture,
        origin: (i32, i32),
        bg: Rgb,
        cols: Span,
        rows: Span,
    ) -> Option<Span> {
        let (cw, ch) = (i64::from(dst.width), i64::from(dst.height));
        let (rx, ry) = (i64::from(origin.0), i64::from(origin.1));
        let c0 = i64::from(cols.0.min(self.key.rw)).max(-rx);
        let c1 = i64::from(cols.1.min(self.key.rw)).min(cw - rx);
        let r0 = i64::from(rows.0.min(self.key.rh)).max(-ry);
        let r1 = i64::from(rows.1.min(self.key.rh)).min(ch - ry);
        if c1 <= c0 || r1 <= r0 {
            return None;
        }
        let (c0, c1, r0, r1) = (c0 as u32, c1 as u32, r0 as u32, r1 as u32);
        let ix0 = c0.max(self.ox);
        let ix1 = c1.min(self.ox + self.dw);
        let iy0 = r0.max(self.oy);
        let iy1 = r1.min(self.oy + self.dh);
        let inside = ix0 == c0 && ix1 == c1 && iy0 == r0 && iy1 == r1;
        let stride = dst.width as usize;
        let base = |lx: u32, ly: u32| ((ry + i64::from(ly)) as usize) * stride + (rx + i64::from(lx)) as usize;
        if !inside {
            let p = pack(bg);
            for ly in r0..r1 {
                let s = base(c0, ly);
                dst.pixels[s..s + (c1 - c0) as usize].fill(p);
            }
        }
        let (fw, fh) = (self.key.fw as usize, self.key.fh as usize);
        if pic.pixels.len() == fw * fh && ix1 > ix0 && iy1 > iy0 {
            let k = self.box_size() as usize;
            for ly in iy0..iy1 {
                let sy = self.ys[(ly - self.oy) as usize] as usize;
                let start = base(ix0, ly);
                let d = &mut dst.pixels[start..start + (ix1 - ix0) as usize];
                let xs = &self.xs[(ix0 - self.ox) as usize..(ix1 - self.ox) as usize];
                if k == 1 {
                    let row = &pic.pixels[sy * fw..(sy + 1) * fw];
                    if self.dw as usize == fw {
                        d.copy_from_slice(&row[xs[0] as usize..xs[0] as usize + d.len()]);
                    } else {
                        for (px, &sx) in d.iter_mut().zip(xs) {
                            *px = row[sx as usize];
                        }
                    }
                } else {
                    let sy1 = (sy + k).min(fh);
                    for (px, &sx) in d.iter_mut().zip(xs) {
                        let sx = sx as usize;
                        let sx1 = (sx + k).min(fw);
                        let (mut r, mut g, mut b) = (0u32, 0u32, 0u32);
                        for y in sy..sy1 {
                            for &p in &pic.pixels[y * fw + sx..y * fw + sx1] {
                                r += (p >> 16) & 255;
                                g += (p >> 8) & 255;
                                b += p & 255;
                            }
                        }
                        let n = ((sx1 - sx) * (sy1 - sy)) as u32;
                        *px = ((r + n / 2) / n) << 16 | ((g + n / 2) / n) << 8 | ((b + n / 2) / n);
                    }
                }
            }
        }
        let top = ry + i64::from(r0);
        let bottom = ry + i64::from(r1);
        Some((top as u32, bottom as u32))
    }
}

#[derive(Default)]
pub struct ImageState {
    placed: Vec<(Rect, u32, u32)>,
    scalers: Vec<Option<Scaler>>,
}

impl ImageState {
    pub fn layout_changed(&self, images: &[Image]) -> bool {
        images.len() != self.placed.len()
            || images
                .iter()
                .zip(&self.placed)
                .any(|(i, p)| *p != (i.rect, u32::from(i.picture.width), u32::from(i.picture.height)))
    }

    pub fn draw(&mut self, dst: &mut Canvas, images: &[Image], bg: Rgb, painted: &[Span], full: bool) -> Bands {
        let mut bands: Bands = vec![];
        self.scalers.resize_with(images.len(), || None);
        for (i, img) in images.iter().enumerate() {
            let (fw, fh) = (u32::from(img.picture.width), u32::from(img.picture.height));
            let (rw, rh) = (img.rect.w.max(0) as u32, img.rect.h.max(0) as u32);
            let key = Key { fw, fh, rw, rh };
            if self.scalers[i].as_ref().map(|s| s.key) != Some(key) {
                self.scalers[i] = Scaler::new(fw, fh, rw, rh);
            }
            let Some(s) = self.scalers[i].as_ref() else {
                if full {
                    dst.fill(img.rect, bg);
                    bands.push((img.rect.y.max(0) as u32, (img.rect.y + img.rect.h).max(0) as u32));
                }
                continue;
            };
            let origin = (img.rect.x, img.rect.y);
            let mut regions: Vec<(Span, Span)> = vec![];
            if full || img.full {
                regions.push(((0, rw), (0, rh)));
            } else {
                regions.extend(img.dirty.iter().filter_map(|r| s.source_to_local(*r)));
                for &(a, z) in painted {
                    let lo = (i64::from(a) - i64::from(origin.1)).clamp(0, i64::from(rh)) as u32;
                    let hi = (i64::from(z) - i64::from(origin.1)).clamp(0, i64::from(rh)) as u32;
                    if hi > lo {
                        regions.push(((0, rw), (lo, hi)));
                    }
                }
            }
            for (cols, rows) in regions {
                if let Some(b) = s.paint(dst, img.picture, origin, bg, cols, rows) {
                    bands.push(b);
                }
            }
        }
        self.placed =
            images.iter().map(|i| (i.rect, u32::from(i.picture.width), u32::from(i.picture.height))).collect();
        bands
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BG: Rgb = Rgb { r: 1, g: 2, b: 3 };

    fn picture(w: u16, h: u16, f: impl Fn(u16, u16) -> u32) -> Picture {
        let mut p = Picture::new(w, h);
        for y in 0..h {
            for x in 0..w {
                p.pixels[usize::from(y) * usize::from(w) + usize::from(x)] = f(x, y);
            }
        }
        p
    }

    fn draw(pic: &Picture, w: u32, h: u32, rect: Rect) -> Canvas {
        let mut c = Canvas::new(w, h);
        c.fill(c.bounds(), BG);
        let mut st = ImageState::default();
        let img = Image { rect, picture: pic, dirty: &[], full: true };
        st.draw(&mut c, &[img], BG, &[], true);
        c
    }

    #[test]
    fn one_to_one_copies_every_pixel() {
        let pic = picture(5, 4, |x, y| u32::from(y) * 100 + u32::from(x));
        let c = draw(&pic, 8, 6, Rect::new(2, 1, 5, 4));
        for y in 0..4 {
            for x in 0..5 {
                assert_eq!(c.get(2 + x, 1 + y), (y as u32) * 100 + x as u32);
            }
        }
        assert_eq!(c.get(1, 1), pack(BG));
        assert_eq!(c.get(7, 1), pack(BG));
        assert_eq!(c.get(2, 0), pack(BG));
        assert_eq!(c.get(2, 5), pack(BG));
    }

    #[test]
    fn two_to_one_averages_two_by_two_blocks() {
        let pic = picture(4, 4, |x, y| match (x / 2, y / 2) {
            (0, 0) => ((x as u32 + y as u32 * 2) * 10) << 16 | 0x0000ff,
            (1, 0) => 0x00ff00,
            (0, 1) => 0xff0000,
            _ => 0x101010,
        });
        let c = draw(&pic, 2, 2, Rect::new(0, 0, 2, 2));
        assert_eq!(c.get(0, 0), 15u32 << 16 | 0x0000ff);
        assert_eq!(c.get(1, 0), 0x00ff00);
        assert_eq!(c.get(0, 1), 0xff0000);
        assert_eq!(c.get(1, 1), 0x101010);
        let s = Scaler::new(4, 4, 2, 2).map(|s| s.box_size());
        assert_eq!(s, Some(2));
        assert_eq!(Scaler::new(4, 4, 3, 3).map(|s| s.box_size()), Some(1), "under 2x stays nearest");
    }

    #[test]
    fn upscaling_repeats_pixels_and_keeps_the_aspect_ratio() {
        let pic = picture(2, 1, |x, _| if x == 0 { 0xaa0000 } else { 0x0000bb });
        let c = draw(&pic, 8, 8, Rect::new(0, 0, 8, 8));
        let s = Scaler::new(2, 1, 8, 8).map(|s| s.area());
        assert_eq!(s, Some((0, 2, 8, 4)));
        assert_eq!(c.get(0, 2), 0xaa0000);
        assert_eq!(c.get(3, 5), 0xaa0000);
        assert_eq!(c.get(4, 2), 0x0000bb);
        assert_eq!(c.get(7, 5), 0x0000bb);
        for x in 0..8 {
            assert_eq!(c.get(x, 1), pack(BG));
            assert_eq!(c.get(x, 6), pack(BG));
        }
    }

    #[test]
    fn the_letterbox_is_the_background_and_the_picture_is_centred() {
        let pic = picture(4, 2, |_, _| 0x00ffffff);
        let c = draw(&pic, 4, 4, Rect::new(0, 0, 4, 4));
        for x in 0..4 {
            assert_eq!(c.get(x, 0), pack(BG));
            assert_eq!(c.get(x, 1), 0xffffff);
            assert_eq!(c.get(x, 2), 0xffffff);
            assert_eq!(c.get(x, 3), pack(BG));
        }
        let tall = picture(2, 4, |_, _| 0x00ffffff);
        let c = draw(&tall, 6, 4, Rect::new(0, 0, 6, 4));
        assert_eq!((c.get(1, 0), c.get(2, 0), c.get(3, 3), c.get(4, 3)), (pack(BG), 0xffffff, 0xffffff, pack(BG)));
    }

    #[test]
    fn a_dirty_source_rect_maps_to_the_destination_rows_it_can_change() {
        let s = Scaler::new(100, 100, 50, 50);
        let s = s.as_ref().map(|s| s.source_to_local(SourceRect { x: 20, y: 10, w: 10, h: 10 }));
        assert_eq!(s, Some(Some(((10, 15), (5, 10)))));
        let one = Scaler::new(100, 100, 100, 100).map(|s| s.source_to_local(SourceRect { x: 3, y: 7, w: 2, h: 5 }));
        assert_eq!(one, Some(Some(((3, 5), (7, 12)))));
        let up = Scaler::new(10, 10, 30, 30).map(|s| s.source_to_local(SourceRect { x: 2, y: 4, w: 1, h: 1 }));
        assert_eq!(up, Some(Some(((6, 9), (12, 15)))));
        let off = Scaler::new(10, 10, 10, 10).map(|s| s.source_to_local(SourceRect { x: 20, y: 4, w: 1, h: 1 }));
        assert_eq!(off, Some(None));
        let letter = Scaler::new(4, 2, 4, 4).map(|s| s.source_to_local(SourceRect { x: 0, y: 1, w: 4, h: 1 }));
        assert_eq!(letter, Some(Some(((0, 4), (2, 3)))));
    }

    #[test]
    fn only_the_dirty_band_is_redrawn_and_reported() {
        let mut pic = picture(100, 100, |_, _| 0x00112233);
        let mut c = Canvas::new(60, 60);
        let mut st = ImageState::default();
        let rect = Rect::new(5, 5, 50, 50);
        let first = [Image { rect, picture: &pic, dirty: &[], full: true }];
        assert!(st.layout_changed(&first));
        let all = st.draw(&mut c, &first, BG, &[], true);
        assert_eq!(all, vec![(5, 55)]);
        assert!(!st.layout_changed(&first));
        for y in 10..20 {
            for x in 20..30 {
                pic.pixels[y * 100 + x] = 0x00ff0000;
            }
        }
        let dirty = [SourceRect { x: 20, y: 10, w: 10, h: 10 }];
        let next = [Image { rect, picture: &pic, dirty: &dirty, full: false }];
        let bands = st.draw(&mut c, &next, BG, &[], false);
        assert_eq!(bands, vec![(10, 15)]);
        assert_eq!(c.get(5 + 10, 5 + 6), 0xff0000);
        assert_eq!(c.get(5 + 9, 5 + 6), 0x112233);
        assert_eq!(c.get(5 + 10, 5 + 10), 0x112233);
        let none =
            st.draw(&mut c, &next[..1].iter().map(|i| Image { dirty: &[], ..*i }).collect::<Vec<_>>(), BG, &[], false);
        assert!(none.is_empty());
    }

    #[test]
    fn cell_rows_painted_over_the_picture_are_redrawn_from_it() {
        let pic = picture(8, 8, |_, _| 0x00123456);
        let mut c = Canvas::new(12, 12);
        let mut st = ImageState::default();
        let rect = Rect::new(2, 2, 8, 8);
        let imgs = [Image { rect, picture: &pic, dirty: &[], full: false }];
        st.draw(&mut c, &imgs, BG, &[], true);
        c.fill(Rect::new(0, 4, 12, 2), BG);
        assert_eq!(c.get(5, 4), pack(BG));
        let bands = st.draw(&mut c, &imgs, BG, &[(4, 6)], false);
        assert_eq!(bands, vec![(4, 6)]);
        assert_eq!(c.get(5, 4), 0x123456);
        assert_eq!(c.get(1, 4), pack(BG), "outside the rect stays as the cells left it");
    }

    #[test]
    fn a_bad_picture_or_an_empty_rect_draws_the_background_and_never_panics() {
        let mut bad = Picture::new(4, 4);
        bad.pixels.truncate(3);
        let c = draw(&bad, 6, 6, Rect::new(1, 1, 4, 4));
        assert_eq!(c.get(2, 2), pack(BG));
        let pic = picture(4, 4, |_, _| 7);
        let c = draw(&pic, 6, 6, Rect::new(4, 4, 10, 10));
        assert_eq!((c.get(4, 4), c.get(5, 5)), (7, 7), "a rect partly outside the canvas is clipped");
        let c = draw(&pic, 6, 6, Rect::new(0, 0, 0, 0));
        assert_eq!(c.get(0, 0), pack(BG));
        assert_eq!(Scaler::new(0, 4, 4, 4), None);
    }

    #[test]
    #[ignore]
    fn bench_full_and_one_tile() {
        let pic = picture(1920, 1200, |x, y| (u32::from(x) * 7) ^ (u32::from(y) * 13));
        let mut c = Canvas::new(1300, 820);
        let mut st = ImageState::default();
        let rect = Rect::new(10, 10, 1280, 800);
        let full = [Image { rect, picture: &pic, dirty: &[], full: true }];
        st.draw(&mut c, &full, BG, &[], true);
        let t = std::time::Instant::now();
        let n = 20;
        for _ in 0..n {
            st.draw(&mut c, &full, BG, &[], true);
        }
        let full_ms = t.elapsed().as_secs_f64() * 1000.0 / n as f64;
        let tile = [SourceRect { x: 640, y: 320, w: 64, h: 64 }];
        let one = [Image { rect, picture: &pic, dirty: &tile, full: false }];
        let t = std::time::Instant::now();
        let n = 2000;
        for _ in 0..n {
            st.draw(&mut c, &one, BG, &[], false);
        }
        let tile_ms = t.elapsed().as_secs_f64() * 1000.0 / n as f64;
        println!("image bench 1920x1200 -> 1280x800: full {full_ms:.3} ms, one 64 px tile {tile_ms:.4} ms");
    }
}
