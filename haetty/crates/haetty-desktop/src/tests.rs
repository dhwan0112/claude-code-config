use crate::apply::{ApplyError, MAX_CANVAS_PIXELS};
use crate::canvas::Canvas;
use crate::tiles::{Encoder, Frame};
use crate::wire::{Codec, CursorPos, Op, Pixels, Rect, Update, MAX_UPDATE_BYTES};

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    fn below(&mut self, n: u64) -> u64 {
        self.next() % n.max(1)
    }
}

fn hash(a: u64, b: u64, c: u64, d: u64) -> u64 {
    let mut z = a.wrapping_mul(0x9E37_79B9_7F4A_7C15)
        ^ b.wrapping_mul(0xBF58_476D_1CE4_E5B9)
        ^ c.wrapping_mul(0x94D0_49BB_1331_11EB)
        ^ d.wrapping_mul(0xD6E8_FEB8_6659_FD93);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

fn text_px(seed: u64, gx: i64, gy: i64) -> u32 {
    let (cx, cy) = (gx.div_euclid(8), gy.div_euclid(16));
    let (px, py) = (gx.rem_euclid(8), gy.rem_euclid(16));
    let present = hash(seed, cx as u64, cy as u64, 1) & 3 != 0;
    let ink = present && hash(seed, cx as u64, cy as u64, 2 + (py * 8 + px) as u64) % 100 < 35;
    if ink {
        0x0010_1010 | (hash(seed, cx as u64, cy as u64, 999) as u32 & 0x0000_3F00)
    } else {
        0x00F0_F0F0
    }
}

#[derive(Clone)]
struct Pic {
    w: usize,
    h: usize,
    px: Vec<u32>,
}

impl Pic {
    fn solid(w: usize, h: usize, c: u32) -> Pic {
        Pic { w, h, px: vec![c; w * h] }
    }

    fn text(w: usize, h: usize, seed: u64, ox: i64, oy: i64) -> Pic {
        let mut p = Pic::solid(w, h, 0);
        for y in 0..h {
            for x in 0..w {
                p.px[y * w + x] = text_px(seed, x as i64 + ox, y as i64 + oy);
            }
        }
        p
    }

    fn put_text(&mut self, r: Rect, seed: u64, ox: i64, oy: i64) {
        for y in 0..usize::from(r.h) {
            for x in 0..usize::from(r.w) {
                self.px[(usize::from(r.y) + y) * self.w + usize::from(r.x) + x] =
                    text_px(seed, x as i64 + ox, y as i64 + oy);
            }
        }
    }

    fn fill(&mut self, r: Rect, c: u32) {
        for y in 0..usize::from(r.h) {
            for x in 0..usize::from(r.w) {
                self.px[(usize::from(r.y) + y) * self.w + usize::from(r.x) + x] = c;
            }
        }
    }

    fn gradient(w: usize, h: usize) -> Pic {
        let mut p = Pic::solid(w, h, 0);
        for y in 0..h {
            for x in 0..w {
                p.px[y * w + x] = (((x * 255 / w) as u32) << 16) | (((y * 255 / h) as u32) << 8) | 0x40;
            }
        }
        p
    }

    fn video(&mut self, r: Rect, rng: &mut Rng, phase: usize) {
        for y in 0..usize::from(r.h) {
            for x in 0..usize::from(r.w) {
                let base = 128.0 + 90.0 * ((x + phase * 3) as f64 / 23.0).sin();
                let other = 128.0 + 90.0 * (y as f64 / 31.0).cos();
                let n = |rng: &mut Rng| rng.below(13) as i64 - 6;
                let (rr, gg, bb) = (base as i64 + n(rng), other as i64 + n(rng), 120 + n(rng));
                self.px[(usize::from(r.y) + y) * self.w + usize::from(r.x) + x] =
                    ((rr as u32) << 16) | ((gg as u32) << 8) | bb as u32;
            }
        }
    }

    fn bytes(&self, pad: usize) -> (Vec<u8>, usize) {
        let stride = self.w * 4 + pad;
        let mut out = vec![0xAAu8; stride * self.h];
        for y in 0..self.h {
            for x in 0..self.w {
                let p = self.px[y * self.w + x];
                let o = y * stride + x * 4;
                out[o..o + 4].copy_from_slice(&[p as u8, (p >> 8) as u8, (p >> 16) as u8, (x as u8) | 1]);
            }
        }
        (out, stride)
    }
}

struct Sim {
    enc: Encoder,
    canvas: Canvas,
    seq: u64,
    wire: usize,
}

impl Sim {
    fn new(enc: Encoder) -> Sim {
        Sim { enc, canvas: Canvas::new(0, 0), seq: 0, wire: 0 }
    }

    fn step(&mut self, pic: &Pic, damage: Option<&[Rect]>, cursor: Option<CursorPos>) -> Vec<Update> {
        let (buf, stride) = pic.bytes(16);
        self.seq += 1;
        let frame = Frame { width: pic.w as u16, height: pic.h as u16, stride, bgrx: &buf };
        let ups = self.enc.encode("d", self.seq, 7, frame, damage, cursor);
        self.wire = 0;
        for u in &ups {
            let wire = postcard::to_stdvec(u).unwrap();
            let back: Update = postcard::from_bytes(&wire).unwrap();
            assert_eq!(&back, u);
            self.wire += wire.len();
            self.canvas.apply(&back).unwrap();
        }
        ups
    }

    fn settle(&mut self, pic: &Pic) {
        for _ in 0..3 {
            if self.step(pic, Some(&[]), None).is_empty() {
                break;
            }
        }
    }

    fn step_exact(&mut self, pic: &Pic, damage: Option<&[Rect]>) -> (Vec<Update>, usize) {
        let ups = self.step(pic, damage, None);
        let wire = self.wire;
        if jpegs(&ups) == 0 {
            assert!(self.exact(pic), "a step without JPEG tiles is not exact");
        }
        self.settle(pic);
        assert!(self.exact(pic), "not exact after settling");
        (ups, wire)
    }

    fn exact(&self, pic: &Pic) -> bool {
        self.canvas.width as usize == pic.w && self.canvas.height as usize == pic.h && self.canvas.pixels == pic.px
    }
}

fn ops(ups: &[Update]) -> impl Iterator<Item = &Op> {
    ups.iter().flat_map(|u| u.ops.iter())
}

fn copies(ups: &[Update]) -> usize {
    ops(ups).filter(|o| matches!(o, Op::Copy { .. })).count()
}

fn jpegs(ups: &[Update]) -> usize {
    ops(ups).filter(|o| matches!(o, Op::Tile { codec: Codec::Jpeg, .. })).count()
}

fn tile_ops(ups: &[Update]) -> usize {
    ops(ups).filter(|o| !matches!(o, Op::Copy { .. })).count()
}

fn full_wire(pic: &Pic) -> usize {
    let mut sim = Sim::new(Encoder::new());
    sim.step(pic, None, None);
    sim.wire
}

#[test]
fn first_frame_is_a_reset_and_exact() {
    let pic = Pic::text(300, 150, 1, 0, 0);
    let mut sim = Sim::new(Encoder::new());
    let ups = sim.step(&pic, None, Some(CursorPos { x: 5, y: 6, visible: true }));
    assert_eq!(ups.len(), 1);
    assert!(ups[0].reset && !ups[0].more);
    assert_eq!((ups[0].width, ups[0].height, ups[0].seq, ups[0].stamp_ms), (300, 150, 1, 7));
    assert_eq!(ups[0].cursor, Some(CursorPos { x: 5, y: 6, visible: true }));
    assert!(sim.exact(&pic));
}

#[test]
fn flat_tiles_become_fills() {
    let pic = Pic::solid(200, 100, 0x0012_3456);
    let mut sim = Sim::new(Encoder::new());
    let ups = sim.step(&pic, None, None);
    assert!(ops(&ups).all(|o| matches!(o, Op::Fill { rgb: 0x0012_3456, .. })));
    assert!(sim.exact(&pic));
}

#[test]
fn typing_is_small_and_exact() {
    let mut pic = Pic::text(640, 400, 2, 0, 0);
    let mut sim = Sim::new(Encoder::new());
    sim.step(&pic, None, None);
    for i in 0..40 {
        let r = Rect { x: 100 + (i % 20) * 8, y: 160, w: 8, h: 16 };
        let before = pic.px.clone();
        pic.put_text(r, 100 + i as u64, 0, 0);
        let (ups, _) = sim.step_exact(&pic, Some(&[r]));
        assert_eq!(ups.is_empty(), before == pic.px, "typing step {i}");
        assert!(tile_ops(&ups) <= 2);
        assert_eq!(copies(&ups), 0);
    }
}

#[test]
fn nothing_changed_sends_nothing() {
    let pic = Pic::text(256, 128, 3, 0, 0);
    let mut sim = Sim::new(Encoder::new());
    sim.step(&pic, None, None);
    assert!(sim.step(&pic, None, None).is_empty());
    assert!(sim.step(&pic, Some(&[]), None).is_empty());
    assert!(sim.step(&pic, Some(&[Rect { x: 0, y: 0, w: 256, h: 128 }]), None).is_empty());
}

#[test]
fn damage_only_restricts_the_search() {
    let mut pic = Pic::text(256, 128, 3, 0, 0);
    let mut sim = Sim::new(Encoder::new());
    sim.step(&pic, None, None);
    pic.fill(Rect { x: 200, y: 100, w: 10, h: 10 }, 0x00FF_0000);
    assert!(sim.step(&pic, Some(&[Rect { x: 0, y: 0, w: 64, h: 64 }]), None).is_empty());
    assert!(!sim.exact(&pic));
    let ups = sim.step(&pic, None, None);
    assert_eq!(tile_ops(&ups), 1);
    assert!(sim.exact(&pic));
}

#[test]
fn cursor_only_changes() {
    let pic = Pic::text(256, 128, 4, 0, 0);
    let mut sim = Sim::new(Encoder::new());
    let c1 = CursorPos { x: 1, y: 2, visible: true };
    sim.step(&pic, None, Some(c1.clone()));
    assert!(sim.step(&pic, None, Some(c1.clone())).is_empty());
    assert!(sim.step(&pic, None, None).is_empty());
    let c2 = CursorPos { x: 9, y: 2, visible: false };
    let ups = sim.step(&pic, Some(&[]), Some(c2.clone()));
    assert_eq!(ups.len(), 1);
    assert!(ups[0].ops.is_empty() && !ups[0].reset && !ups[0].more);
    assert_eq!(ups[0].cursor, Some(c2.clone()));
    assert!(sim.step(&pic, None, Some(c2)).is_empty());
}

#[test]
fn vertical_scrolls_of_the_whole_screen() {
    let (w, h) = (640, 400);
    let full = full_wire(&Pic::text(w, h, 5, 0, 0));
    for dir in [1i64, -1] {
        for n in [1i64, 2, 3, 5, 8, 13, 16, 17, 33, 64, 100] {
            let mut sim = Sim::new(Encoder::new());
            sim.step(&Pic::text(w, h, 5, 0, 0), None, None);
            let mut off = 0;
            for step in 0..3 {
                off += dir * n;
                let pic = Pic::text(w, h, 5, 0, off);
                let whole = [Rect { x: 0, y: 0, w: w as u16, h: h as u16 }];
                let (ups, wire) = sim.step_exact(&pic, if step == 1 { None } else { Some(&whole) });
                assert!(copies(&ups) >= 1, "dir {dir} n {n} step {step}: no copy");
                assert!(wire < full / 2, "dir {dir} n {n} step {step}: {wire} of {full}");
            }
        }
    }
}

#[test]
fn scroll_inside_a_pane_leaves_the_rest_alone() {
    let (w, h) = (640, 400);
    let pane = Rect { x: 37, y: 29, w: 521, h: 333 };
    let mut pic = Pic::gradient(w, h);
    pic.put_text(pane, 6, 0, 0);
    let mut sim = Sim::new(Encoder::new());
    sim.step(&pic, None, None);
    let full = sim.wire;
    let mut off = 0;
    for (i, n) in [1i64, 2, 3, 16, 5, -4, -1, 40].iter().enumerate() {
        off += n;
        pic.put_text(pane, 6, 0, off);
        let (ups, wire) = sim.step_exact(&pic, Some(&[pane]));
        assert!(copies(&ups) >= 1, "pane step {i} n {n}: no copy");
        assert!(wire < full / 3, "pane step {i} n {n}: {wire} of {full}");
    }
}

#[test]
fn horizontal_scrolls() {
    let (w, h) = (640, 400);
    let full = full_wire(&Pic::text(w, h, 7, 0, 0));
    for n in [1i64, 2, 5, 8, 33, -1, -7, -64] {
        let mut sim = Sim::new(Encoder::new());
        sim.step(&Pic::text(w, h, 7, 0, 0), None, None);
        let mut off = 0;
        for step in 0..2 {
            off += n;
            let pic = Pic::text(w, h, 7, off, 0);
            let (ups, wire) = sim.step_exact(&pic, None);
            assert!(copies(&ups) >= 1, "n {n} step {step}: no copy");
            assert!(wire < full / 2, "n {n} step {step}: {wire} of {full}");
        }
    }
}

#[test]
fn a_moved_window_is_a_copy() {
    let (w, h) = (800, 500);
    let mut sim = Sim::new(Encoder::new());
    let mut pos = (100i64, 80i64);
    let size = (320u16, 240u16);
    let draw = |pos: (i64, i64)| {
        let mut pic = Pic::gradient(w, h);
        let r = Rect { x: pos.0 as u16, y: pos.1 as u16, w: size.0, h: size.1 };
        pic.put_text(r, 8, 0, 0);
        pic
    };
    sim.step(&draw(pos), None, None);
    let full = sim.wire;
    for (dx, dy) in [(37i64, 21i64), (-50, 0), (0, 33), (80, -40), (3, 2), (-120, 90)] {
        pos = (pos.0 + dx, pos.1 + dy);
        let pic = draw(pos);
        let (ups, wire) = sim.step_exact(&pic, None);
        assert!(copies(&ups) >= 1, "move ({dx},{dy}): no copy");
        assert!(wire < full / 2, "move ({dx},{dy}): {wire} of {full}");
    }
}

#[test]
fn size_change_resets() {
    let mut sim = Sim::new(Encoder::new());
    sim.step(&Pic::text(300, 200, 9, 0, 0), None, None);
    let bigger = Pic::text(500, 260, 9, 0, 0);
    let ups = sim.step(&bigger, Some(&[]), None);
    assert!(ups[0].reset);
    assert_eq!((sim.canvas.width, sim.canvas.height), (500, 260));
    assert!(sim.exact(&bigger));
    let smaller = Pic::text(70, 65, 9, 0, 0);
    let ups = sim.step(&smaller, None, None);
    assert!(ups[0].reset && sim.exact(&smaller));
    let (w, h) = (130, 70);
    let next = Pic::text(w, h, 9, 0, 0);
    assert!(sim.step(&next, None, None)[0].reset);
    assert!(sim.step(&next, None, None).is_empty());
}

#[test]
fn invalid_frames_produce_nothing() {
    let mut enc = Encoder::new();
    let buf = vec![0u8; 100];
    for (w, h, stride) in [(0u16, 10u16, 40usize), (10, 0, 40), (10, 10, 39), (10, 10, 40)] {
        assert!(enc.encode("d", 1, 0, Frame { width: w, height: h, stride, bgrx: &buf }, None, None).is_empty());
    }
}

#[test]
fn moving_noise_becomes_jpeg_and_is_refined_when_it_stops() {
    let (w, h) = (512, 320);
    let area = Rect { x: 64, y: 64, w: 256, h: 192 };
    let mut pic = Pic::text(w, h, 10, 0, 0);
    let mut sim = Sim::new(Encoder::new());
    sim.step(&pic, None, None);
    let mut rng = Rng(77);
    let mut first_jpeg = None;
    for i in 0..8 {
        pic.video(area, &mut rng, i);
        let ups = sim.step(&pic, Some(&[area]), None);
        if jpegs(&ups) > 0 && first_jpeg.is_none() {
            first_jpeg = Some(i);
        }
        let mut worst = 0u32;
        let mut sum = 0u64;
        for (a, b) in sim.canvas.pixels.iter().zip(&pic.px) {
            for s in [0, 8, 16] {
                let d = ((a >> s) & 255).abs_diff((b >> s) & 255);
                worst = worst.max(d);
                sum += u64::from(d);
            }
        }
        assert!(sum / (3 * (w * h) as u64) < 3, "mean error step {i}");
        assert!(worst < 120, "worst error step {i}: {worst}");
    }
    assert_eq!(first_jpeg, Some(2));
    assert!(!sim.exact(&pic));
    let ups = sim.step(&pic, Some(&[]), None);
    assert!(!ups.is_empty());
    assert_eq!(jpegs(&ups), 0);
    assert!(sim.exact(&pic));
    assert!(sim.step(&pic, Some(&[]), None).is_empty());
    assert!(sim.step(&pic, None, None).is_empty());
}

#[test]
fn scrolling_lossy_content_ends_exact() {
    let (w, h) = (512, 320);
    let mut sim = Sim::new(Encoder::new());
    let mut rng = Rng(5);
    let mut pic = Pic::text(w, h, 11, 0, 0);
    sim.step(&pic, None, None);
    let area = Rect { x: 0, y: 0, w: 512, h: 320 };
    for i in 0..5 {
        pic.video(area, &mut rng, i);
        sim.step(&pic, None, None);
    }
    assert!(!sim.exact(&pic));
    let mut shifted = pic.clone();
    for y in 0..h - 20 {
        let (a, b) = (y * w, (y + 20) * w);
        let row: Vec<u32> = pic.px[b..b + w].to_vec();
        shifted.px[a..a + w].copy_from_slice(&row);
    }
    for p in &mut shifted.px[(h - 20) * w..] {
        *p = 0x0000_FF00;
    }
    sim.step(&shifted, None, None);
    sim.step(&shifted, Some(&[]), None);
    sim.step(&shifted, Some(&[]), None);
    assert!(sim.exact(&shifted));
    assert!(sim.step(&shifted, None, None).is_empty());
}

#[test]
fn a_big_change_is_split_into_parts() {
    let (w, h) = (640, 400);
    let mut sim = Sim::new(Encoder::with_budget(20_000));
    let first = Pic::text(w, h, 12, 0, 0);
    let ups = sim.step(&first, None, Some(CursorPos { x: 1, y: 1, visible: true }));
    assert!(ups.len() > 3);
    assert!(sim.exact(&first));
    for (i, u) in ups.iter().enumerate() {
        assert_eq!((u.seq, u.reset, u.more), (1, i == 0, i + 1 != ups.len()));
        assert_eq!(u.cursor.is_some(), i + 1 == ups.len());
        let cost: usize = u.ops.iter().map(|o| if let Op::Tile { data, .. } = o { data.0.len() } else { 0 }).sum();
        assert!(cost <= 20_000 || u.ops.len() == 1, "part {i} costs {cost}");
    }
    let second = Pic::text(w, h, 13, 0, 0);
    let ups = sim.step(&second, None, None);
    assert!(ups.len() > 3);
    assert!(ups[1..].iter().all(|u| !u.reset && u.seq == 2 && u.width == 640));
    assert!(sim.exact(&second));
    let third = Pic::text(w, h, 13, 0, 9);
    let ups = sim.step(&third, None, None);
    assert!(sim.exact(&third));
    assert!(copies(&ups) >= 1);
}

#[test]
fn default_parts_fit_the_limit() {
    let mut rng = Rng(3);
    let (w, h) = (1920, 1200);
    let mut pic = Pic::solid(w, h, 0);
    for p in &mut pic.px {
        *p = rng.next() as u32 & 0x00FF_FFFF;
    }
    let mut sim = Sim::new(Encoder::new());
    let ups = sim.step(&pic, None, None);
    assert!(ups.len() >= 2);
    for u in &ups {
        assert!(postcard::to_stdvec(u).unwrap().len() <= MAX_UPDATE_BYTES);
    }
    assert!(sim.exact(&pic));
}

#[test]
fn update_survives_postcard() {
    let u = Update {
        desk: "desk-1".into(),
        seq: u64::MAX - 1,
        stamp_ms: 1_700_000_000_123,
        width: 1920,
        height: 1080,
        reset: true,
        more: true,
        ops: vec![
            Op::Copy { from: Rect { x: 1, y: 2, w: 3, h: 4 }, to_x: 5, to_y: 6 },
            Op::Fill { rect: Rect { x: 0, y: 0, w: 64, h: 64 }, rgb: 0x00AB_CDEF },
            Op::Tile {
                rect: Rect { x: 64, y: 0, w: 64, h: 64 },
                codec: Codec::Lz4,
                data: Pixels(vec![1, 2, 3, 255, 0]),
            },
            Op::Tile { rect: Rect { x: 128, y: 0, w: 1, h: 1 }, codec: Codec::Jpeg, data: Pixels(Vec::new()) },
        ],
        cursor: Some(CursorPos { x: -5, y: i32::MAX, visible: false }),
    };
    let bytes = postcard::to_stdvec(&u).unwrap();
    assert_eq!(postcard::from_bytes::<Update>(&bytes).unwrap(), u);
    assert_eq!(format!("{:?}", Pixels(vec![1; 9])), "<9 bytes>");
}

fn base_update(w: u16, h: u16, ops: Vec<Op>) -> Update {
    Update { desk: "d".into(), seq: 1, stamp_ms: 0, width: w, height: h, reset: false, more: false, ops, cursor: None }
}

#[test]
fn overlapping_copies_move_like_memmove() {
    let mut c = Canvas::new(40, 40);
    c.apply(&Update { reset: true, ..base_update(40, 40, Vec::new()) }).unwrap();
    for (i, p) in c.pixels.iter_mut().enumerate() {
        *p = i as u32;
    }
    let before = c.pixels.clone();
    for (from, to) in [
        ((5u16, 5u16, 20u16, 20u16), (8u16, 7u16)),
        ((10, 10, 25, 25), (3, 12)),
        ((0, 0, 30, 30), (4, 0)),
        ((6, 8, 30, 30), (2, 3)),
        ((0, 0, 40, 40), (0, 0)),
    ] {
        c.pixels = before.clone();
        let rect = Rect { x: from.0, y: from.1, w: from.2, h: from.3 };
        let dirty = c.apply(&base_update(40, 40, vec![Op::Copy { from: rect, to_x: to.0, to_y: to.1 }])).unwrap();
        assert_eq!(dirty, vec![Rect { x: to.0, y: to.1, w: rect.w, h: rect.h }]);
        let mut want = before.clone();
        for y in 0..usize::from(rect.h) {
            for x in 0..usize::from(rect.w) {
                want[(usize::from(to.1) + y) * 40 + usize::from(to.0) + x] =
                    before[(usize::from(rect.y) + y) * 40 + usize::from(rect.x) + x];
            }
        }
        assert_eq!(c.pixels, want, "copy {from:?} to {to:?}");
    }
}

#[test]
fn apply_refuses_what_does_not_fit() {
    let mut c = Canvas::new(0, 0);
    assert_eq!(c.apply(&base_update(10, 10, Vec::new())), Err(ApplyError::Mismatch));
    assert_eq!(c.apply(&Update { reset: true, ..base_update(0, 10, Vec::new()) }), Err(ApplyError::BadSize));
    assert_eq!(c.apply(&Update { reset: true, ..base_update(65535, 65535, Vec::new()) }), Err(ApplyError::TooLarge));
    c.apply(&Update { reset: true, ..base_update(100, 80, Vec::new()) }).unwrap();
    assert_eq!(c.apply(&base_update(100, 81, Vec::new())), Err(ApplyError::Mismatch));
    let r = |x, y, w, h| Rect { x, y, w, h };
    for bad in [
        Op::Fill { rect: r(90, 0, 11, 1), rgb: 0 },
        Op::Fill { rect: r(0, 79, 1, 2), rgb: 0 },
        Op::Fill { rect: r(0, 0, 0, 1), rgb: 0 },
        Op::Fill { rect: r(65535, 65535, 65535, 65535), rgb: 0 },
        Op::Copy { from: r(0, 0, 50, 50), to_x: 60, to_y: 0 },
        Op::Copy { from: r(60, 0, 50, 50), to_x: 0, to_y: 0 },
        Op::Copy { from: r(0, 0, 5, 5), to_x: 65535, to_y: 65535 },
        Op::Tile { rect: r(0, 0, 65, 1), codec: Codec::Lz4, data: Pixels(vec![0; 4]) },
        Op::Tile { rect: r(0, 0, 4, 4), codec: Codec::Lz4, data: Pixels(vec![0xFF; 20]) },
        Op::Tile { rect: r(0, 0, 4, 4), codec: Codec::Lz4, data: Pixels(Vec::new()) },
        Op::Tile { rect: r(0, 0, 4, 4), codec: Codec::Jpeg, data: Pixels(vec![0xFF, 0xD8, 0xFF]) },
        Op::Tile { rect: r(99, 79, 4, 4), codec: Codec::Lz4, data: Pixels(vec![0; 4]) },
    ] {
        let before = c.pixels.len();
        assert!(c.apply(&base_update(100, 80, vec![bad.clone()])).is_err(), "{bad:?}");
        assert_eq!(c.pixels.len(), before);
    }
}

#[test]
fn jpeg_tile_with_the_wrong_size_is_refused() {
    let mut pic = Pic::text(64, 64, 14, 0, 0);
    let mut rng = Rng(9);
    pic.video(Rect { x: 0, y: 0, w: 64, h: 64 }, &mut rng, 0);
    let mut sim = Sim::new(Encoder::new());
    sim.step(&Pic::solid(64, 64, 0), None, None);
    let mut jpeg = None;
    for i in 0..4 {
        pic.video(Rect { x: 0, y: 0, w: 64, h: 64 }, &mut rng, i);
        for u in sim.step(&pic, None, None) {
            for op in u.ops {
                if let Op::Tile { codec: Codec::Jpeg, data, .. } = op {
                    jpeg = Some(data);
                }
            }
        }
    }
    let data = jpeg.unwrap();
    let mut c = Canvas::new(0, 0);
    c.apply(&Update { reset: true, ..base_update(100, 100, Vec::new()) }).unwrap();
    let full = Rect { x: 0, y: 0, w: 64, h: 64 };
    c.apply(&base_update(100, 100, vec![Op::Tile { rect: full, codec: Codec::Jpeg, data: data.clone() }])).unwrap();
    for wrong in
        [Rect { x: 0, y: 0, w: 32, h: 64 }, Rect { x: 0, y: 0, w: 64, h: 63 }, Rect { x: 10, y: 10, w: 64, h: 64 }]
    {
        let r = c.apply(&base_update(100, 100, vec![Op::Tile { rect: wrong, codec: Codec::Jpeg, data: data.clone() }]));
        assert!(r.is_err() || wrong.x == 10, "{wrong:?}");
    }
    assert_eq!(
        c.apply(&base_update(
            100,
            100,
            vec![Op::Tile { rect: Rect { x: 0, y: 0, w: 32, h: 64 }, codec: Codec::Jpeg, data }]
        )),
        Err(ApplyError::Jpeg)
    );
}

fn random_op(rng: &mut Rng, real: &[Op]) -> Op {
    let r = |rng: &mut Rng| {
        let big = rng.below(4) == 0;
        let m = if big { 70000 } else { 80 };
        let v = |rng: &mut Rng| rng.below(m).min(65535) as u16;
        Rect { x: v(rng), y: v(rng), w: v(rng), h: v(rng) }
    };
    match rng.below(5) {
        0 => Op::Copy { from: r(rng), to_x: rng.below(90) as u16, to_y: rng.below(90) as u16 },
        1 => Op::Fill { rect: r(rng), rgb: rng.next() as u32 },
        2 | 3 if !real.is_empty() => {
            let Op::Tile { codec, data, .. } = &real[rng.below(real.len() as u64) as usize] else {
                return Op::Fill { rect: r(rng), rgb: 1 };
            };
            let mut d = data.0.clone();
            match rng.below(3) {
                0 => d.truncate(rng.below(d.len() as u64 + 1) as usize),
                1 if !d.is_empty() => {
                    let n = d.len() as u64;
                    for _ in 0..1 + rng.below(4) {
                        let i = rng.below(n) as usize;
                        d[i] ^= 1 << rng.below(8);
                    }
                }
                _ => {}
            }
            let rect = if rng.below(2) == 0 {
                Rect { x: rng.below(40) as u16, y: rng.below(40) as u16, w: 64, h: 64 }
            } else {
                r(rng)
            };
            Op::Tile { rect, codec: *codec, data: Pixels(d) }
        }
        _ => {
            let n = rng.below(40) as usize;
            let mut d: Vec<u8> = (0..n).map(|_| rng.next() as u8).collect();
            if rng.below(2) == 0 && n > 3 {
                d[..3].copy_from_slice(&[0xFF, 0xD8, 0xFF]);
            }
            Op::Tile { rect: r(rng), codec: if rng.below(2) == 0 { Codec::Lz4 } else { Codec::Jpeg }, data: Pixels(d) }
        }
    }
}

#[test]
fn hostile_updates_never_panic() {
    let mut pic = Pic::text(128, 128, 15, 0, 0);
    let mut sim = Sim::new(Encoder::new());
    let mut real: Vec<Op> = Vec::new();
    let mut rng = Rng(2024);
    real.extend(sim.step(&pic, None, None).into_iter().flat_map(|u| u.ops));
    for i in 0..5 {
        pic.video(Rect { x: 0, y: 0, w: 128, h: 128 }, &mut rng, i);
        real.extend(sim.step(&pic, None, None).into_iter().flat_map(|u| u.ops));
    }
    assert!(real.iter().any(|o| matches!(o, Op::Tile { codec: Codec::Jpeg, .. })));
    let mut c = Canvas::new(0, 0);
    c.apply(&Update { reset: true, ..base_update(90, 90, Vec::new()) }).unwrap();
    let mut errors = 0;
    for _ in 0..6000 {
        let n = 1 + rng.below(4);
        let ops: Vec<Op> = (0..n).map(|_| random_op(&mut rng, &real)).collect();
        let (w, h) = if rng.below(10) == 0 { (rng.below(70000) as u16, rng.below(70000) as u16) } else { (90, 90) };
        let reset = rng.below(30) == 0;
        let u = Update { reset, ..base_update(w, h, ops) };
        if c.apply(&u).is_err() {
            errors += 1;
        }
        assert_eq!(c.pixels.len(), usize::from(c.width) * usize::from(c.height));
        assert!(c.pixels.len() <= MAX_CANVAS_PIXELS);
        if c.width == 0 {
            c.apply(&Update { reset: true, ..base_update(90, 90, Vec::new()) }).unwrap();
        }
    }
    assert!(errors > 1000);
}

#[test]
fn truncated_valid_updates_never_panic() {
    let pic = Pic::text(200, 130, 16, 0, 0);
    let mut sim = Sim::new(Encoder::new());
    let ups = sim.step(&pic, None, None);
    let wire = postcard::to_stdvec(&ups[0]).unwrap();
    let mut c = Canvas::new(0, 0);
    let mut rng = Rng(8);
    for cut in 0..wire.len().min(3000) {
        if let Ok(u) = postcard::from_bytes::<Update>(&wire[..cut]) {
            let _ = c.apply(&u);
        }
    }
    for _ in 0..3000 {
        let mut w = wire.clone();
        for _ in 0..1 + rng.below(6) {
            let i = rng.below(w.len() as u64) as usize;
            w[i] = rng.next() as u8;
        }
        if let Ok(u) = postcard::from_bytes::<Update>(&w) {
            let _ = c.apply(&u);
        }
    }
}

#[test]
#[ignore]
fn bench_encoder() {
    use std::time::Instant;
    let (w, h) = (1920usize, 1200usize);
    let ms = |t: Instant, n: u32| t.elapsed().as_secs_f64() * 1000.0 / f64::from(n);
    let mut sim = Sim::new(Encoder::new());
    let mut pic = Pic::text(w, h, 20, 0, 0);
    let t = Instant::now();
    sim.step(&pic, None, None);
    println!("first frame {:.2} ms, {} bytes on the wire", ms(t, 1), sim.wire);

    let (buf, stride) = pic.bytes(0);
    let mut enc = Encoder::new();
    let frame = Frame { width: w as u16, height: h as u16, stride, bgrx: &buf };
    enc.encode("d", 1, 0, frame, None, None);
    let t = Instant::now();
    for i in 0..50 {
        assert!(enc.encode("d", 2 + i, 0, frame, None, None).is_empty());
    }
    println!("no change, full-frame diff: {:.2} ms", ms(t, 50));
    let t = Instant::now();
    for i in 0..50 {
        assert!(enc.encode("d", 100 + i, 0, frame, Some(&[Rect { x: 100, y: 100, w: 800, h: 600 }]), None).is_empty());
    }
    println!("no change, damage 800x600 diff: {:.2} ms", ms(t, 50));

    let mut total = 0.0;
    let n = 30;
    for i in 0..n {
        let r = Rect { x: 200 + (i as u16 % 40) * 8, y: 400, w: 8, h: 16 };
        let before = pic.px.clone();
        pic.put_text(r, 500 + i as u64, 0, 0);
        let (buf, stride) = pic.bytes(0);
        let t = Instant::now();
        let ups = enc.encode(
            "d",
            300 + i as u64,
            0,
            Frame { width: w as u16, height: h as u16, stride, bgrx: &buf },
            Some(&[r]),
            None,
        );
        total += t.elapsed().as_secs_f64() * 1000.0;
        assert_eq!(ups.is_empty(), before == pic.px);
    }
    println!("typing one glyph: {:.3} ms", total / f64::from(n));

    let mut off = 0;
    let mut total = 0.0;
    let mut bytes = 0;
    for i in 0..n {
        off += 16;
        let p = Pic::text(w, h, 20, 0, off);
        let (buf, stride) = p.bytes(0);
        let t = Instant::now();
        let ups = enc.encode(
            "d",
            400 + i as u64,
            0,
            Frame { width: w as u16, height: h as u16, stride, bgrx: &buf },
            None,
            None,
        );
        total += t.elapsed().as_secs_f64() * 1000.0;
        assert!(copies(&ups) >= 1);
        bytes += ups.iter().map(|u| postcard::to_stdvec(u).unwrap().len()).sum::<usize>();
    }
    println!(
        "scroll whole screen by one line, no damage: {:.2} ms, {} bytes per step",
        total / f64::from(n),
        bytes / n as usize
    );

    let pane = Rect { x: 0, y: 0, w: 1920, h: 600 };
    let mut total = 0.0;
    let mut bytes = 0;
    let mut base = Pic::text(w, h, 99, 0, 0);
    base.put_text(pane, 21, 0, 0);
    let (buf, stride) = base.bytes(0);
    enc.encode("d", 500, 0, Frame { width: w as u16, height: h as u16, stride, bgrx: &buf }, None, None);
    for i in 0..n {
        base.put_text(pane, 21, 0, 16 * (i as i64 + 1));
        let (buf, stride) = base.bytes(0);
        let t = Instant::now();
        let ups = enc.encode(
            "d",
            501 + i as u64,
            0,
            Frame { width: w as u16, height: h as u16, stride, bgrx: &buf },
            Some(&[pane]),
            None,
        );
        total += t.elapsed().as_secs_f64() * 1000.0;
        assert!(copies(&ups) >= 1);
        bytes += ups.iter().map(|u| postcard::to_stdvec(u).unwrap().len()).sum::<usize>();
    }
    println!(
        "scroll half the screen by one line, damage = pane: {:.2} ms, {} bytes per step",
        total / f64::from(n),
        bytes / n as usize
    );

    let mut rng = Rng(1);
    let area = Rect { x: 300, y: 200, w: 640, h: 360 };
    let mut total = 0.0;
    let mut bytes = 0;
    for i in 0..n {
        base.video(area, &mut rng, i as usize);
        let (buf, stride) = base.bytes(0);
        let t = Instant::now();
        let ups = enc.encode(
            "d",
            600 + i as u64,
            0,
            Frame { width: w as u16, height: h as u16, stride, bgrx: &buf },
            Some(&[area]),
            None,
        );
        total += t.elapsed().as_secs_f64() * 1000.0;
        bytes += ups.iter().map(|u| postcard::to_stdvec(u).unwrap().len()).sum::<usize>();
    }
    println!(
        "video region 640x360 changing every frame: {:.2} ms, {} bytes per step",
        total / f64::from(n),
        bytes / n as usize
    );

    let mut gradient = Pic::gradient(w, h);
    let mut enc2 = Encoder::new();
    let (buf, stride) = gradient.bytes(0);
    enc2.encode("d", 1, 0, Frame { width: w as u16, height: h as u16, stride, bgrx: &buf }, None, None);
    let mut pos = 100usize;
    let mut total = 0.0;
    let mut hits = 0;
    for i in 0..n {
        gradient = Pic::gradient(w, h);
        pos += 12;
        gradient.put_text(Rect { x: pos as u16, y: 150 + (i as u16 % 7) * 3, w: 640, h: 480 }, 22, 0, 0);
        let (buf, stride) = gradient.bytes(0);
        let t = Instant::now();
        let ups = enc2.encode(
            "d",
            2 + i as u64,
            0,
            Frame { width: w as u16, height: h as u16, stride, bgrx: &buf },
            None,
            None,
        );
        total += t.elapsed().as_secs_f64() * 1000.0;
        hits += usize::from(copies(&ups) >= 1);
    }
    println!("window 640x480 dragged, no damage: {:.2} ms, copy found in {hits} of {n}", total / f64::from(n));
}

#[test]
fn a_canvas_of_an_announced_size_is_built_only_inside_the_pixel_cap() {
    assert!(Canvas::try_new(65535, 65535).is_none());
    assert!(Canvas::try_new(0, 10).is_none());
    assert!(Canvas::try_new(10, 0).is_none());
    let c = Canvas::try_new(1920, 1080).unwrap();
    assert_eq!((c.width, c.height, c.pixels.len()), (1920, 1080, 1920 * 1080));
}
