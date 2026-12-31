use crate::apply::copy_rect;
use crate::motion;
use crate::wire::{Codec, CursorPos, Op, Pixels, Rect, Update, MAX_UPDATE_BYTES, TILE};

const JPEG_QUALITY: u8 = 80;
const JPEG_STREAK: u8 = 3;
const JPEG_GAIN: usize = 2;
const JPEG_MIN_LOSSLESS: usize = 4096;
const MOTION_MIN_TILES: usize = 3;
const GENERAL_MIN_TILES: usize = 8;
const BACKOFF_MIN_TILES: usize = 16;
const MAX_COPIES: usize = 3;
const OP_OVERHEAD: usize = 24;

#[derive(Clone, Copy)]
pub struct Frame<'a> {
    pub width: u16,
    pub height: u16,
    pub stride: usize,
    pub bgrx: &'a [u8],
}

impl Frame<'_> {
    fn valid(&self) -> bool {
        let (w, h) = (usize::from(self.width), usize::from(self.height));
        w > 0 && h > 0 && self.stride >= w * 4 && self.bgrx.len() >= self.stride * (h - 1) + w * 4
    }

    pub(crate) fn row(&self, x: usize, y: usize, n: usize) -> &[u8] {
        let o = y * self.stride + x * 4;
        &self.bgrx[o..o + n * 4]
    }
}

pub(crate) fn row_equal(bgrx: &[u8], model: &[u32]) -> bool {
    let mut d = 0u32;
    for (c, m) in bgrx.as_chunks::<4>().0.iter().zip(model) {
        d |= (u32::from_le_bytes(*c) ^ m) & 0x00FF_FFFF;
    }
    d == 0
}

fn convert_row(bgrx: &[u8], out: &mut [u32]) {
    for (c, o) in bgrx.as_chunks::<4>().0.iter().zip(out) {
        *o = u32::from_le_bytes(*c) & 0x00FF_FFFF;
    }
}

fn op_cost(op: &Op) -> usize {
    match op {
        Op::Tile { data, .. } => OP_OVERHEAD + data.0.len(),
        _ => OP_OVERHEAD,
    }
}

pub struct Encoder {
    width: u16,
    height: u16,
    ready: bool,
    tiles_x: usize,
    tiles_y: usize,
    model: Vec<u32>,
    lossy: Vec<bool>,
    streak: Vec<u8>,
    cursor: Option<CursorPos>,
    budget: usize,
    bytes: Vec<u8>,
    fails: u8,
    backoff: u8,
}

impl Default for Encoder {
    fn default() -> Encoder {
        Encoder::new()
    }
}

impl Encoder {
    pub fn new() -> Encoder {
        Encoder::with_budget(MAX_UPDATE_BYTES)
    }

    pub(crate) fn with_budget(budget: usize) -> Encoder {
        Encoder {
            width: 0,
            height: 0,
            ready: false,
            tiles_x: 0,
            tiles_y: 0,
            model: Vec::new(),
            lossy: Vec::new(),
            streak: Vec::new(),
            cursor: None,
            budget,
            bytes: Vec::new(),
            fails: 0,
            backoff: 0,
        }
    }

    pub fn encode(
        &mut self,
        desk: &str,
        seq: u64,
        stamp_ms: u64,
        frame: Frame<'_>,
        damage: Option<&[Rect]>,
        cursor: Option<CursorPos>,
    ) -> Vec<Update> {
        if !frame.valid() {
            return Vec::new();
        }
        let reset = !self.ready || self.width != frame.width || self.height != frame.height;
        let mut ops = Vec::new();
        if reset {
            self.start(&frame, &mut ops);
        } else {
            self.delta(&frame, damage, &mut ops);
        }
        let send_cursor = match cursor {
            Some(c) if reset || self.cursor.as_ref() != Some(&c) => {
                self.cursor = Some(c.clone());
                Some(c)
            }
            _ => None,
        };
        if ops.is_empty() && !reset && send_cursor.is_none() {
            return Vec::new();
        }
        self.split(desk, seq, stamp_ms, reset, ops, send_cursor)
    }

    fn tile_rect(&self, t: usize) -> Rect {
        let (tx, ty) = (t % self.tiles_x, t / self.tiles_x);
        let (x, y) = (tx * usize::from(TILE), ty * usize::from(TILE));
        let w = (usize::from(self.width) - x).min(usize::from(TILE));
        let h = (usize::from(self.height) - y).min(usize::from(TILE));
        Rect { x: x as u16, y: y as u16, w: w as u16, h: h as u16 }
    }

    fn tile_range(&self, r: Rect) -> Option<(usize, usize, usize, usize)> {
        if r.w == 0 || r.h == 0 || r.x >= self.width || r.y >= self.height {
            return None;
        }
        let tile = usize::from(TILE);
        let x1 = (usize::from(r.x) + usize::from(r.w)).min(usize::from(self.width));
        let y1 = (usize::from(r.y) + usize::from(r.h)).min(usize::from(self.height));
        Some((usize::from(r.x) / tile, usize::from(r.y) / tile, (x1 - 1) / tile, (y1 - 1) / tile))
    }

    fn tile_changed(&self, frame: &Frame<'_>, t: usize) -> bool {
        let r = self.tile_rect(t);
        let (x, y, w) = (usize::from(r.x), usize::from(r.y), usize::from(r.w));
        let stride = usize::from(self.width);
        (0..usize::from(r.h))
            .any(|i| !row_equal(frame.row(x, y + i, w), &self.model[(y + i) * stride + x..(y + i) * stride + x + w]))
    }

    fn load_tile(&mut self, frame: &Frame<'_>, t: usize) {
        let r = self.tile_rect(t);
        let (x, y, w) = (usize::from(r.x), usize::from(r.y), usize::from(r.w));
        let stride = usize::from(self.width);
        for i in 0..usize::from(r.h) {
            convert_row(frame.row(x, y + i, w), &mut self.model[(y + i) * stride + x..(y + i) * stride + x + w]);
        }
    }

    fn tile_pixels(&self, r: Rect, out: &mut Vec<u32>) {
        out.clear();
        let (x, y, w) = (usize::from(r.x), usize::from(r.y), usize::from(r.w));
        let stride = usize::from(self.width);
        for i in 0..usize::from(r.h) {
            out.extend_from_slice(&self.model[(y + i) * stride + x..(y + i) * stride + x + w]);
        }
    }

    fn lossless(&mut self, r: Rect, px: &[u32]) -> Op {
        if let Some(&first) = px.first() {
            if px.iter().all(|&p| p == first) {
                return Op::Fill { rect: r, rgb: first };
            }
        }
        self.bytes.clear();
        for p in px {
            self.bytes.extend_from_slice(&p.to_le_bytes());
        }
        Op::Tile { rect: r, codec: Codec::Lz4, data: Pixels(lz4_flex::block::compress(&self.bytes)) }
    }

    fn lossy_tile(r: Rect, px: &[u32]) -> Option<Op> {
        let mut rgb = Vec::with_capacity(px.len() * 3);
        for p in px {
            rgb.extend_from_slice(&[(p >> 16) as u8, (p >> 8) as u8, *p as u8]);
        }
        let mut out = Vec::new();
        jpeg_encoder::Encoder::new(&mut out, JPEG_QUALITY).encode(&rgb, r.w, r.h, jpeg_encoder::ColorType::Rgb).ok()?;
        Some(Op::Tile { rect: r, codec: Codec::Jpeg, data: Pixels(out) })
    }

    fn start(&mut self, frame: &Frame<'_>, ops: &mut Vec<Op>) {
        let (w, h) = (usize::from(frame.width), usize::from(frame.height));
        let tile = usize::from(TILE);
        self.width = frame.width;
        self.height = frame.height;
        self.ready = true;
        self.tiles_x = w.div_ceil(tile);
        self.tiles_y = h.div_ceil(tile);
        let n = self.tiles_x * self.tiles_y;
        self.model = vec![0; w * h];
        for y in 0..h {
            convert_row(frame.row(0, y, w), &mut self.model[y * w..(y + 1) * w]);
        }
        self.lossy = vec![false; n];
        self.streak = vec![0; n];
        self.fails = 0;
        self.backoff = 0;
        let mut px = Vec::new();
        for t in 0..n {
            let r = self.tile_rect(t);
            self.tile_pixels(r, &mut px);
            let op = self.lossless(r, &px);
            ops.push(op);
        }
    }

    fn candidates(&self, damage: Option<&[Rect]>) -> Vec<bool> {
        let n = self.tiles_x * self.tiles_y;
        let Some(damage) = damage else {
            return vec![true; n];
        };
        let mut cand = vec![false; n];
        for r in damage {
            if let Some((tx0, ty0, tx1, ty1)) = self.tile_range(*r) {
                for ty in ty0..=ty1 {
                    cand[ty * self.tiles_x + tx0..=ty * self.tiles_x + tx1].fill(true);
                }
            }
        }
        cand
    }

    fn diff(&self, frame: &Frame<'_>, cand: &[bool], changed: &mut [bool]) -> usize {
        let mut count = 0;
        for (t, &c) in cand.iter().enumerate() {
            changed[t] = c && self.tile_changed(frame, t);
            count += usize::from(changed[t]);
        }
        count
    }

    fn apply_copy(&mut self, m: &motion::Move, cand: &mut [bool], ops: &mut Vec<Op>) {
        let to = Rect { x: m.to_x, y: m.to_y, w: m.from.w, h: m.from.h };
        let src_lossy = self.tile_range(m.from).is_some_and(|(tx0, ty0, tx1, ty1)| {
            (ty0..=ty1).any(|ty| (tx0..=tx1).any(|tx| self.lossy[ty * self.tiles_x + tx]))
        });
        copy_rect(&mut self.model, usize::from(self.width), m.from, usize::from(m.to_x), usize::from(m.to_y));
        ops.push(Op::Copy { from: m.from, to_x: m.to_x, to_y: m.to_y });
        if let Some((tx0, ty0, tx1, ty1)) = self.tile_range(to) {
            for ty in ty0..=ty1 {
                for tx in tx0..=tx1 {
                    let t = ty * self.tiles_x + tx;
                    cand[t] = true;
                    if src_lossy {
                        self.lossy[t] = true;
                    }
                }
            }
        }
    }

    fn delta(&mut self, frame: &Frame<'_>, damage: Option<&[Rect]>, ops: &mut Vec<Op>) {
        let n = self.tiles_x * self.tiles_y;
        let mut cand = self.candidates(damage);
        let mut changed = vec![false; n];
        let mut count = self.diff(frame, &cand, &mut changed);
        if count < MOTION_MIN_TILES {
            self.fails = 0;
            self.backoff = 0;
        }
        if count >= MOTION_MIN_TILES {
            if self.backoff > 0 {
                self.backoff -= 1;
            } else {
                for attempt in 0..MAX_COPIES {
                    if count < MOTION_MIN_TILES {
                        break;
                    }
                    let before = count;
                    match motion::find(&self.model, frame, &changed, self.tiles_x, count >= GENERAL_MIN_TILES) {
                        Some(m) => {
                            self.fails = 0;
                            self.apply_copy(&m, &mut cand, ops);
                            count = self.diff(frame, &cand, &mut changed);
                            if count * 2 < before {
                                break;
                            }
                        }
                        None => {
                            if attempt == 0 && count >= BACKOFF_MIN_TILES {
                                self.fails = (self.fails + 1).min(4);
                                if self.fails >= 2 {
                                    self.backoff = 1 << (self.fails - 1);
                                }
                            }
                            break;
                        }
                    }
                }
            }
        }
        let mut px = Vec::new();
        for (t, &is_changed) in changed.iter().enumerate() {
            let r = self.tile_rect(t);
            if is_changed {
                self.load_tile(frame, t);
                self.streak[t] = self.streak[t].saturating_add(1);
                self.tile_pixels(r, &mut px);
                let mut op = self.lossless(r, &px);
                self.lossy[t] = false;
                let lossless_len = if let Op::Tile { data, .. } = &op { data.0.len() } else { 0 };
                if self.streak[t] >= JPEG_STREAK && lossless_len >= JPEG_MIN_LOSSLESS {
                    if let Some(j) = Self::lossy_tile(r, &px) {
                        if matches!(&j, Op::Tile { data, .. } if data.0.len() * JPEG_GAIN <= lossless_len) {
                            op = j;
                            self.lossy[t] = true;
                        }
                    }
                }
                ops.push(op);
            } else {
                self.streak[t] = 0;
                if self.lossy[t] {
                    self.tile_pixels(r, &mut px);
                    let op = self.lossless(r, &px);
                    self.lossy[t] = false;
                    ops.push(op);
                }
            }
        }
    }

    fn split(
        &self,
        desk: &str,
        seq: u64,
        stamp_ms: u64,
        reset: bool,
        ops: Vec<Op>,
        cursor: Option<CursorPos>,
    ) -> Vec<Update> {
        let mut parts: Vec<Vec<Op>> = Vec::new();
        let mut cur: Vec<Op> = Vec::new();
        let mut size = 0;
        for op in ops {
            let c = op_cost(&op);
            if !cur.is_empty() && size + c > self.budget {
                parts.push(std::mem::take(&mut cur));
                size = 0;
            }
            size += c;
            cur.push(op);
        }
        parts.push(cur);
        let last = parts.len() - 1;
        let mut cursor = cursor;
        parts
            .into_iter()
            .enumerate()
            .map(|(i, ops)| Update {
                desk: desk.to_string(),
                seq,
                stamp_ms,
                width: self.width,
                height: self.height,
                reset: reset && i == 0,
                more: i != last,
                ops,
                cursor: if i == last { cursor.take() } else { None },
            })
            .collect()
    }
}
