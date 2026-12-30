use serde::de::{Error as _, Visitor};
use serde::{Deserialize, Deserializer, Serialize, Serializer};

pub const TILE: u16 = 64;
pub const MAX_UPDATE_BYTES: usize = 4 << 20;

pub type DeskId = String;

#[derive(Clone, Default, PartialEq, Eq)]
pub struct Pixels(pub Vec<u8>);

impl std::fmt::Debug for Pixels {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "<{} bytes>", self.0.len())
    }
}

impl Serialize for Pixels {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_bytes(&self.0)
    }
}

struct PixelsVisitor;

impl<'de> Visitor<'de> for PixelsVisitor {
    type Value = Pixels;

    fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("bytes")
    }

    fn visit_bytes<E: serde::de::Error>(self, v: &[u8]) -> Result<Pixels, E> {
        Ok(Pixels(v.to_vec()))
    }

    fn visit_borrowed_bytes<E: serde::de::Error>(self, v: &'de [u8]) -> Result<Pixels, E> {
        Ok(Pixels(v.to_vec()))
    }

    fn visit_byte_buf<E: serde::de::Error>(self, v: Vec<u8>) -> Result<Pixels, E> {
        Ok(Pixels(v))
    }

    fn visit_seq<A: serde::de::SeqAccess<'de>>(self, mut a: A) -> Result<Pixels, A::Error> {
        let mut out = Vec::with_capacity(a.size_hint().unwrap_or(0).min(MAX_UPDATE_BYTES));
        while let Some(b) = a.next_element::<u8>()? {
            if out.len() >= MAX_UPDATE_BYTES {
                return Err(A::Error::custom("desktop tile too large"));
            }
            out.push(b);
        }
        Ok(Pixels(out))
    }
}

impl<'de> Deserialize<'de> for Pixels {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Pixels, D::Error> {
        d.deserialize_byte_buf(PixelsVisitor)
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Rect {
    pub x: u16,
    pub y: u16,
    pub w: u16,
    pub h: u16,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub enum Codec {
    Lz4,
    Jpeg,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub enum Op {
    Copy { from: Rect, to_x: u16, to_y: u16 },
    Fill { rect: Rect, rgb: u32 },
    Tile { rect: Rect, codec: Codec, data: Pixels },
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct CursorPos {
    pub x: i32,
    pub y: i32,
    pub visible: bool,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Update {
    pub desk: DeskId,
    pub seq: u64,
    pub stamp_ms: u64,
    pub width: u16,
    pub height: u16,
    pub reset: bool,
    pub more: bool,
    pub ops: Vec<Op>,
    pub cursor: Option<CursorPos>,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    Auto,
    X11,
    Portal,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub enum Opened {
    Ready { desk: DeskId, width: u16, height: u16, kind: Source },
    Refused { reason: String },
}
