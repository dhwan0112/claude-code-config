use crate::tiles::{row_equal, Frame};
use crate::wire::{Rect, TILE};

const BLOCK: usize = 16;
const MIN_BENEFIT: usize = 16;
const MIN_VOTES: u32 = 8;
const MIN_ANCHOR_VOTES: u32 = 3;
const SAMPLE: usize = 2;
const CANDIDATES: usize = 2;
const MARGIN: usize = 2 * TILE as usize;
const ANCHOR_ROWS: usize = 16;
const SHARP: u32 = 48;
const MIN_SHARP: usize = 3;
const SEG: usize = 16;
const GENERAL_REACH: usize = 192;
const HASH_STEP: usize = 4;
const MASK: u32 = 0x00FF_FFFF;
const POLY: u64 = 0x9E37_79B9_7F4A_7C15 | 1;

const fn weights() -> [u64; 64] {
    let mut a = [0u64; 64];
    let mut s = 0x1234_5678_9ABC_DEF0u64;
    let mut i = 0;
    while i < 64 {
        s = s.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = s;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        a[i] = (z ^ (z >> 31)) | 1;
        i += 1;
    }
    a
}

static WEIGHTS: [u64; 64] = weights();

fn mix(mut z: u64) -> u64 {
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

fn hash_model(row: &[u32]) -> u64 {
    let mut h = 0u64;
    for (&p, &w) in row.iter().step_by(HASH_STEP).zip(WEIGHTS.iter()) {
        h = h.wrapping_add((u64::from(p) + 1).wrapping_mul(w));
    }
    mix(h ^ row.len() as u64)
}

fn hash_bgrx(row: &[u8]) -> u64 {
    let (px, _) = row.as_chunks::<4>();
    let mut h = 0u64;
    for (c, &w) in px.iter().step_by(HASH_STEP).zip(WEIGHTS.iter()) {
        h = h.wrapping_add((u64::from(u32::from_le_bytes(*c) & MASK) + 1).wrapping_mul(w));
    }
    mix(h ^ px.len() as u64)
}

pub(crate) struct Move {
    pub from: Rect,
    pub to_x: u16,
    pub to_y: u16,
}

struct Table {
    slots: Vec<(u64, u32)>,
    mask: usize,
}

const DUPLICATE: u32 = u32::MAX;

impl Table {
    fn new(n: usize) -> Table {
        let cap = (n * 2).max(16).next_power_of_two();
        Table { slots: vec![(0, 0); cap], mask: cap - 1 }
    }

    fn clear(&mut self) {
        self.slots.fill((0, 0));
    }

    fn insert(&mut self, key: u64, val: u32) {
        let mut i = key as usize & self.mask;
        loop {
            let slot = &mut self.slots[i];
            if slot.1 == 0 {
                *slot = (key, val + 1);
                return;
            }
            if slot.0 == key {
                slot.1 = DUPLICATE;
                return;
            }
            i = (i + 1) & self.mask;
        }
    }

    fn get(&self, key: u64) -> Option<u32> {
        let mut i = key as usize & self.mask;
        loop {
            let slot = &self.slots[i];
            if slot.1 == 0 {
                return None;
            }
            if slot.0 == key {
                return if slot.1 == DUPLICATE { None } else { Some(slot.1 - 1) };
            }
            i = (i + 1) & self.mask;
        }
    }
}

fn bloom_slot(h: u64) -> usize {
    (h.wrapping_mul(0xD6E8_FEB8_6659_FD93) >> 57) as usize
}

fn vote<K: PartialEq>(votes: &mut Vec<(K, u32)>, key: K) {
    if let Some(v) = votes.iter_mut().find(|v| v.0 == key) {
        v.1 += 1;
    } else if votes.len() < 512 {
        votes.push((key, 1));
    }
}

fn best<K: Copy>(votes: &[(K, u32)], min: u32) -> Vec<K> {
    let mut v: Vec<(K, u32)> = votes.iter().copied().filter(|v| v.1 >= min).collect();
    v.sort_by_key(|v| std::cmp::Reverse(v.1));
    v.truncate(CANDIDATES);
    v.into_iter().map(|v| v.0).collect()
}

struct Best {
    benefit: usize,
    area: usize,
    l: usize,
    r: usize,
    t: usize,
    b: usize,
}

struct Anchor {
    hash: u64,
    x: usize,
    y: usize,
    seg: [u32; SEG],
}

struct Search<'a> {
    model: &'a [u32],
    frame: &'a Frame<'a>,
    w: usize,
    h: usize,
    x0: usize,
    y0: usize,
    x1: usize,
    y1: usize,
}

pub(crate) fn find(model: &[u32], frame: &Frame<'_>, changed: &[bool], tiles_x: usize, general: bool) -> Option<Move> {
    let (w, h) = (usize::from(frame.width), usize::from(frame.height));
    let tile = usize::from(TILE);
    let (mut tx0, mut ty0, mut tx1, mut ty1) = (usize::MAX, usize::MAX, 0, 0);
    for (t, &c) in changed.iter().enumerate() {
        if c {
            let (tx, ty) = (t % tiles_x, t / tiles_x);
            tx0 = tx0.min(tx);
            ty0 = ty0.min(ty);
            tx1 = tx1.max(tx + 1);
            ty1 = ty1.max(ty + 1);
        }
    }
    if tx1 == 0 {
        return None;
    }
    let (x0, y0, x1, y1) = (tx0 * tile, ty0 * tile, (tx1 * tile).min(w), (ty1 * tile).min(h));
    let s = Search { model, frame, w, h, x0, y0, x1, y1 };
    if let Some(m) = s.vertical().into_iter().find_map(|sy| s.extent(0, sy)) {
        return Some(m);
    }
    if let Some(m) = s.horizontal().into_iter().find_map(|sx| s.extent(sx, 0)) {
        return Some(m);
    }
    if general {
        return s.general().into_iter().find_map(|(sx, sy)| s.extent(sx, sy));
    }
    None
}

impl Search<'_> {
    fn vertical(&self) -> Vec<i32> {
        let w = self.w;
        let oy0 = self.y0.saturating_sub(MARGIN);
        let oy1 = (self.y1 + MARGIN).min(self.h);
        let mut table = Table::new(oy1 - oy0);
        let mut votes: Vec<(i32, u32)> = Vec::new();
        let mut x = self.x0;
        while x < self.x1 {
            let xe = (x + usize::from(TILE)).min(self.x1);
            table.clear();
            for y in oy0..oy1 {
                table.insert(hash_model(&self.model[y * w + x..y * w + xe]), y as u32);
            }
            for y in (self.y0..self.y1).step_by(SAMPLE) {
                if let Some(o) = table.get(hash_bgrx(self.frame.row(x, y, xe - x))) {
                    let s = y as i32 - o as i32;
                    if s != 0 {
                        vote(&mut votes, s);
                    }
                }
            }
            x = xe;
        }
        best(&votes, MIN_VOTES)
    }

    fn horizontal(&self) -> Vec<i32> {
        let w = self.w;
        let ox0 = self.x0.saturating_sub(MARGIN);
        let ox1 = (self.x1 + MARGIN).min(w);
        let mut old = vec![0u64; ox1 - ox0];
        let mut new = vec![0u64; self.x1 - self.x0];
        let mut table = Table::new(ox1 - ox0);
        let mut votes: Vec<(i32, u32)> = Vec::new();
        let mut y = self.y0;
        while y < self.y1 {
            let ye = (y + usize::from(TILE)).min(self.y1);
            old.fill(0);
            new.fill(0);
            for yy in (y..ye).step_by(HASH_STEP) {
                let wt = WEIGHTS[yy - y];
                for (a, &p) in old.iter_mut().zip(&self.model[yy * w + ox0..yy * w + ox1]) {
                    *a = a.wrapping_add((u64::from(p) + 1).wrapping_mul(wt));
                }
                let bytes = self.frame.row(self.x0, yy, self.x1 - self.x0);
                for (a, c) in new.iter_mut().zip(bytes.as_chunks::<4>().0) {
                    *a = a.wrapping_add((u64::from(u32::from_le_bytes(*c) & MASK) + 1).wrapping_mul(wt));
                }
            }
            table.clear();
            for (i, &a) in old.iter().enumerate() {
                table.insert(mix(a), i as u32);
            }
            for i in (0..new.len()).step_by(SAMPLE) {
                if let Some(o) = table.get(mix(new[i])) {
                    let s = (self.x0 + i) as i32 - (ox0 + o as usize) as i32;
                    if s != 0 {
                        vote(&mut votes, s);
                    }
                }
            }
            y = ye;
        }
        best(&votes, MIN_VOTES)
    }

    fn poly(seg: &[u32]) -> u64 {
        let mut h = 0u64;
        for &p in seg {
            h = h.wrapping_mul(POLY).wrapping_add(u64::from(p) + 1);
        }
        h
    }

    fn sharp_edges(seg: &[u32]) -> usize {
        seg.windows(2)
            .filter(|p| {
                let d = |s: u32| ((p[0] >> s) & 255).abs_diff((p[1] >> s) & 255);
                d(0) + d(8) + d(16) >= SHARP
            })
            .count()
    }

    fn seg_at(&self, x: usize, y: usize) -> [u32; SEG] {
        let mut out = [0u32; SEG];
        for (o, c) in out.iter_mut().zip(self.frame.row(x, y, SEG).as_chunks::<4>().0) {
            *o = u32::from_le_bytes(*c) & MASK;
        }
        out
    }

    fn anchor_at(&self, x: usize, y: usize) -> Option<Anchor> {
        let seg = self.seg_at(x, y);
        let above = y > self.y0 && seg == self.seg_at(x, y - 1);
        let below = y + 1 < self.y1 && seg == self.seg_at(x, y + 1);
        let same = seg[..] == self.model[y * self.w + x..y * self.w + x + SEG];
        if above || below || same || Self::sharp_edges(&seg) < MIN_SHARP {
            return None;
        }
        Some(Anchor { hash: Self::poly(&seg), x, y, seg })
    }

    fn anchors(&self) -> Vec<Anchor> {
        let mut out: Vec<Anchor> = Vec::new();
        if self.x1 - self.x0 < SEG {
            return out;
        }
        let rows = self.y1 - self.y0;
        let last = (self.x1 - self.x0) / SEG;
        for k in 0..ANCHOR_ROWS {
            let y = self.y0 + rows * (2 * k + 1) / (2 * ANCHOR_ROWS);
            let from_left = (0..last).map(|i| self.x0 + i * SEG);
            let from_right = (0..last).rev().map(|i| self.x0 + i * SEG);
            for xs in [from_left.collect::<Vec<_>>(), from_right.collect::<Vec<_>>()] {
                if let Some(a) = xs.into_iter().find_map(|x| self.anchor_at(x, y)) {
                    if !out.iter().any(|o| o.hash == a.hash) {
                        out.push(a);
                    }
                }
            }
        }
        out
    }

    fn general(&self) -> Vec<(i32, i32)> {
        let anchors = self.anchors();
        if anchors.len() < 3 {
            return Vec::new();
        }
        let mut bloom = [0u64; 2];
        for a in &anchors {
            let s = bloom_slot(a.hash);
            bloom[s >> 6] |= 1 << (s & 63);
        }
        let mut top = 1u64;
        for _ in 0..SEG {
            top = top.wrapping_mul(POLY);
        }
        let ox0 = self.x0.saturating_sub(GENERAL_REACH);
        let ox1 = (self.x1 + GENERAL_REACH).min(self.w);
        let oy0 = self.y0.saturating_sub(GENERAL_REACH);
        let oy1 = (self.y1 + GENERAL_REACH).min(self.h);
        if ox1 - ox0 < SEG {
            return Vec::new();
        }
        let mut votes: Vec<((i32, i32), u32)> = Vec::new();
        let ys: Vec<usize> = (oy0..oy1).collect();
        let (groups, rest) = ys.as_chunks::<4>();
        for g in groups {
            self.scan::<4>(*g, (ox0, ox1), top, (&bloom, &anchors), &mut votes);
        }
        for &y in rest {
            self.scan::<1>([y], (ox0, ox1), top, (&bloom, &anchors), &mut votes);
        }
        best(&votes, MIN_ANCHOR_VOTES)
    }

    fn scan<const N: usize>(
        &self,
        ys: [usize; N],
        cols: (usize, usize),
        top: u64,
        known: (&[u64; 2], &[Anchor]),
        votes: &mut Vec<((i32, i32), u32)>,
    ) {
        let (ox0, ox1) = cols;
        let (bloom, anchors) = known;
        let rows: [&[u32]; N] = std::array::from_fn(|g| &self.model[ys[g] * self.w + ox0..ys[g] * self.w + ox1]);
        let mut hashes: [u64; N] = std::array::from_fn(|g| Self::poly(&rows[g][..SEG]));
        for i in 0..=(ox1 - ox0 - SEG) {
            if i > 0 {
                for (h, row) in hashes.iter_mut().zip(&rows) {
                    *h = h
                        .wrapping_mul(POLY)
                        .wrapping_add(u64::from(row[i + SEG - 1]) + 1)
                        .wrapping_sub((u64::from(row[i - 1]) + 1).wrapping_mul(top));
                }
            }
            for (g, (&h, row)) in hashes.iter().zip(&rows).enumerate() {
                let slot = bloom_slot(h);
                if bloom[slot >> 6] & (1 << (slot & 63)) == 0 {
                    continue;
                }
                for a in anchors {
                    if a.hash == h && a.seg[..] == row[i..i + SEG] {
                        let s = (a.x as i32 - (ox0 + i) as i32, a.y as i32 - ys[g] as i32);
                        if s != (0, 0) {
                            vote(votes, s);
                        }
                    }
                }
            }
        }
    }

    fn src(&self, v: usize, s: i32, limit: usize) -> Option<usize> {
        let t = v as i64 - i64::from(s);
        if t < 0 || t >= limit as i64 {
            None
        } else {
            Some(t as usize)
        }
    }

    fn block_matches(&self, x0: usize, x1: usize, y0: usize, y1: usize, sx: i32, sy: i32) -> bool {
        let w = self.w;
        let (Some(sx0), Some(sy0)) = (self.src(x0, sx, w), self.src(y0, sy, self.h)) else {
            return false;
        };
        if self.src(x1 - 1, sx, w).is_none() || self.src(y1 - 1, sy, self.h).is_none() {
            return false;
        }
        (0..y1 - y0).all(|r| {
            let o = (sy0 + r) * w + sx0;
            row_equal(self.frame.row(x0, y0 + r, x1 - x0), &self.model[o..o + (x1 - x0)])
        })
    }

    fn block_changed(&self, x0: usize, x1: usize, y0: usize, y1: usize) -> bool {
        let w = self.w;
        (y0..y1).any(|y| !row_equal(self.frame.row(x0, y, x1 - x0), &self.model[y * w + x0..y * w + x1]))
    }

    fn extent(&self, sx: i32, sy: i32) -> Option<Move> {
        let nbx = (self.x1 - self.x0).div_ceil(BLOCK);
        let nby = (self.y1 - self.y0).div_ceil(BLOCK);
        let mut ok = vec![false; nbx * nby];
        let mut prefix = vec![0usize; (nbx + 1) * (nby + 1)];
        for j in 0..nby {
            let (by0, by1) = (self.y0 + j * BLOCK, (self.y0 + (j + 1) * BLOCK).min(self.y1));
            for i in 0..nbx {
                let (bx0, bx1) = (self.x0 + i * BLOCK, (self.x0 + (i + 1) * BLOCK).min(self.x1));
                ok[j * nbx + i] = self.block_matches(bx0, bx1, by0, by1, sx, sy);
                let chg = usize::from(ok[j * nbx + i] && self.block_changed(bx0, bx1, by0, by1));
                prefix[(j + 1) * (nbx + 1) + i + 1] =
                    chg + prefix[j * (nbx + 1) + i + 1] + prefix[(j + 1) * (nbx + 1) + i] - prefix[j * (nbx + 1) + i];
            }
        }
        let benefit = |l: usize, r: usize, t: usize, b: usize| {
            prefix[b * (nbx + 1) + r] + prefix[t * (nbx + 1) + l]
                - prefix[t * (nbx + 1) + r]
                - prefix[b * (nbx + 1) + l]
        };
        let mut heights = vec![0usize; nbx];
        let mut chosen: Option<Best> = None;
        for j in 0..nby {
            for (hgt, &fits) in heights.iter_mut().zip(&ok[j * nbx..(j + 1) * nbx]) {
                *hgt = if fits { *hgt + 1 } else { 0 };
            }
            let mut stack: Vec<(usize, usize)> = Vec::new();
            for i in 0..=nbx {
                let hgt = heights.get(i).copied().unwrap_or(0);
                let mut start = i;
                while let Some(&(pos, ph)) = stack.last() {
                    if ph <= hgt {
                        break;
                    }
                    stack.pop();
                    start = pos;
                    let (t, b) = (j + 1 - ph, j + 1);
                    let cand = Best { benefit: benefit(pos, i, t, b), area: (i - pos) * ph, l: pos, r: i, t, b };
                    if chosen.as_ref().is_none_or(|c| (cand.benefit, cand.area) > (c.benefit, c.area)) {
                        chosen = Some(cand);
                    }
                }
                if hgt > 0 && stack.last().is_none_or(|&(_, ph)| ph < hgt) {
                    stack.push((start, hgt));
                }
            }
        }
        let Best { benefit: ben, l, r, t, b, .. } = chosen?;
        if ben < MIN_BENEFIT {
            return None;
        }
        let mut x0 = self.x0 + l * BLOCK;
        let mut x1 = (self.x0 + r * BLOCK).min(self.x1);
        let mut y0 = self.y0 + t * BLOCK;
        let mut y1 = (self.y0 + b * BLOCK).min(self.y1);
        for _ in 1..BLOCK {
            if x0 > self.x0 && self.block_matches(x0 - 1, x0, y0, y1, sx, sy) {
                x0 -= 1;
            } else {
                break;
            }
        }
        for _ in 1..BLOCK {
            if x1 < self.x1 && self.block_matches(x1, x1 + 1, y0, y1, sx, sy) {
                x1 += 1;
            } else {
                break;
            }
        }
        for _ in 1..BLOCK {
            if y0 > self.y0 && self.block_matches(x0, x1, y0 - 1, y0, sx, sy) {
                y0 -= 1;
            } else {
                break;
            }
        }
        for _ in 1..BLOCK {
            if y1 < self.y1 && self.block_matches(x0, x1, y1, y1 + 1, sx, sy) {
                y1 += 1;
            } else {
                break;
            }
        }
        let fx = u16::try_from(i64::try_from(x0).ok()? - i64::from(sx)).ok()?;
        let fy = u16::try_from(i64::try_from(y0).ok()? - i64::from(sy)).ok()?;
        Some(Move {
            from: Rect { x: fx, y: fy, w: u16::try_from(x1 - x0).ok()?, h: u16::try_from(y1 - y0).ok()? },
            to_x: u16::try_from(x0).ok()?,
            to_y: u16::try_from(y0).ok()?,
        })
    }
}
