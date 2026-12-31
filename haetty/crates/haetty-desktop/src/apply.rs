use crate::canvas::Canvas;
use crate::wire::{Codec, Op, Rect, Update, TILE};
use zune_jpeg::zune_core::bytestream::ZCursor;
use zune_jpeg::zune_core::colorspace::ColorSpace;
use zune_jpeg::zune_core::options::DecoderOptions;
use zune_jpeg::JpegDecoder;

pub const MAX_CANVAS_PIXELS: usize = 1 << 26;

const TILE_PIXELS: usize = TILE as usize * TILE as usize;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ApplyError {
    BadSize,
    TooLarge,
    Mismatch,
    OutOfBounds,
    BadTile,
    Lz4,
    Jpeg,
}

impl std::fmt::Display for ApplyError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            ApplyError::BadSize => "desktop update has a zero size",
            ApplyError::TooLarge => "desktop is larger than this client accepts",
            ApplyError::Mismatch => "desktop update does not fit the picture it follows",
            ApplyError::OutOfBounds => "desktop update draws outside the picture",
            ApplyError::BadTile => "desktop tile is larger than a tile",
            ApplyError::Lz4 => "desktop tile does not decompress",
            ApplyError::Jpeg => "desktop tile is not the JPEG it claims to be",
        })
    }
}

impl std::error::Error for ApplyError {}

pub(crate) fn copy_rect(pixels: &mut [u32], stride: usize, from: Rect, to_x: usize, to_y: usize) {
    let (fx, fy, w, h) = (usize::from(from.x), usize::from(from.y), usize::from(from.w), usize::from(from.h));
    if to_y > fy {
        for r in (0..h).rev() {
            let s = (fy + r) * stride + fx;
            pixels.copy_within(s..s + w, (to_y + r) * stride + to_x);
        }
    } else {
        for r in 0..h {
            let s = (fy + r) * stride + fx;
            pixels.copy_within(s..s + w, (to_y + r) * stride + to_x);
        }
    }
}

impl Canvas {
    pub fn try_new(width: u16, height: u16) -> Option<Canvas> {
        let n = usize::from(width) * usize::from(height);
        if n == 0 || n > MAX_CANVAS_PIXELS {
            return None;
        }
        let mut pixels = Vec::new();
        pixels.try_reserve_exact(n).ok()?;
        pixels.resize(n, 0);
        Some(Canvas { width, height, pixels })
    }

    pub fn apply(&mut self, u: &Update) -> Result<Vec<Rect>, ApplyError> {
        let mut dirty = Vec::new();
        if u.reset {
            self.resize(u.width, u.height)?;
            dirty.push(Rect { x: 0, y: 0, w: u.width, h: u.height });
        } else if u.width != self.width || u.height != self.height || self.width == 0 {
            return Err(ApplyError::Mismatch);
        }
        for op in &u.ops {
            dirty.push(self.apply_op(op)?);
        }
        Ok(dirty)
    }

    fn resize(&mut self, width: u16, height: u16) -> Result<(), ApplyError> {
        if width == 0 || height == 0 {
            return Err(ApplyError::BadSize);
        }
        let n = usize::from(width) * usize::from(height);
        if n > MAX_CANVAS_PIXELS {
            return Err(ApplyError::TooLarge);
        }
        let mut pixels = Vec::new();
        pixels.try_reserve_exact(n).map_err(|_| ApplyError::TooLarge)?;
        pixels.resize(n, 0);
        self.width = width;
        self.height = height;
        self.pixels = pixels;
        Ok(())
    }

    fn check(&self, r: Rect) -> Result<(), ApplyError> {
        if r.w == 0 || r.h == 0 {
            return Err(ApplyError::OutOfBounds);
        }
        if u32::from(r.x) + u32::from(r.w) > u32::from(self.width)
            || u32::from(r.y) + u32::from(r.h) > u32::from(self.height)
        {
            return Err(ApplyError::OutOfBounds);
        }
        Ok(())
    }

    fn apply_op(&mut self, op: &Op) -> Result<Rect, ApplyError> {
        match op {
            Op::Copy { from, to_x, to_y } => {
                self.check(*from)?;
                let to = Rect { x: *to_x, y: *to_y, w: from.w, h: from.h };
                self.check(to)?;
                copy_rect(&mut self.pixels, usize::from(self.width), *from, usize::from(*to_x), usize::from(*to_y));
                Ok(to)
            }
            Op::Fill { rect, rgb } => {
                self.check(*rect)?;
                let v = rgb & 0x00FF_FFFF;
                let stride = usize::from(self.width);
                for y in usize::from(rect.y)..usize::from(rect.y) + usize::from(rect.h) {
                    let o = y * stride + usize::from(rect.x);
                    self.pixels[o..o + usize::from(rect.w)].fill(v);
                }
                Ok(*rect)
            }
            Op::Tile { rect, codec, data } => {
                self.check(*rect)?;
                if rect.w > TILE || rect.h > TILE {
                    return Err(ApplyError::BadTile);
                }
                let (w, h) = (usize::from(rect.w), usize::from(rect.h));
                let stride = usize::from(self.width);
                match codec {
                    Codec::Lz4 => {
                        let mut buf = [0u8; TILE_PIXELS * 4];
                        let want = w * h * 4;
                        let got =
                            lz4_flex::block::decompress_into(&data.0, &mut buf[..want]).map_err(|_| ApplyError::Lz4)?;
                        if got != want {
                            return Err(ApplyError::Lz4);
                        }
                        for r in 0..h {
                            let o = (usize::from(rect.y) + r) * stride + usize::from(rect.x);
                            let src = &buf[r * w * 4..(r + 1) * w * 4];
                            for (d, c) in self.pixels[o..o + w].iter_mut().zip(src.as_chunks::<4>().0) {
                                *d = u32::from_le_bytes(*c) & 0x00FF_FFFF;
                            }
                        }
                    }
                    Codec::Jpeg => {
                        let options = DecoderOptions::default()
                            .set_max_width(w)
                            .set_max_height(h)
                            .jpeg_set_out_colorspace(ColorSpace::RGB);
                        let mut dec = JpegDecoder::new_with_options(ZCursor::new(&data.0[..]), options);
                        dec.decode_headers().map_err(|_| ApplyError::Jpeg)?;
                        let info = dec.info().ok_or(ApplyError::Jpeg)?;
                        if usize::from(info.width) != w || usize::from(info.height) != h {
                            return Err(ApplyError::Jpeg);
                        }
                        let rgb = dec.decode().map_err(|_| ApplyError::Jpeg)?;
                        if rgb.len() != w * h * 3 {
                            return Err(ApplyError::Jpeg);
                        }
                        for r in 0..h {
                            let o = (usize::from(rect.y) + r) * stride + usize::from(rect.x);
                            let src = &rgb[r * w * 3..(r + 1) * w * 3];
                            for (d, c) in self.pixels[o..o + w].iter_mut().zip(src.as_chunks::<3>().0) {
                                *d = u32::from(c[0]) << 16 | u32::from(c[1]) << 8 | u32::from(c[2]);
                            }
                        }
                    }
                }
                Ok(*rect)
            }
        }
    }
}
