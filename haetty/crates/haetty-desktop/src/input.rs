use std::fmt;

use serde::{Deserialize, Serialize};

use crate::wire::DeskId;

pub const NOTCH: i16 = 120;
pub const MAX_WHEEL: i16 = NOTCH * 16;
pub const MAX_KEY_CODE: u16 = 0x2ff;
pub const MAX_REASON: usize = 120;
pub const BUTTONS: [u8; 5] = [1, 2, 3, 8, 9];
pub const KEYSYM_UNICODE: u32 = 0x0100_0000;

pub fn unicode_keysym(c: char) -> Option<u32> {
    let cp = u32::from(c);
    match cp {
        0x20..=0x7e | 0xa0..=0xff => Some(cp),
        0x100..=0x10_ffff => Some(KEYSYM_UNICODE | cp),
        _ => None,
    }
}

pub fn keysym_ok(keysym: u32) -> bool {
    match keysym {
        0x20..=0x7e | 0xa0..=0xff | 0xfd00..=0xffff => true,
        k if k > KEYSYM_UNICODE => char::from_u32(k - KEYSYM_UNICODE).is_some_and(|c| u32::from(c) >= 0x100),
        _ => false,
    }
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Eq)]
pub struct Arm {
    pub desk: DeskId,
    pub on: bool,
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Eq)]
pub struct Key {
    pub desk: DeskId,
    pub keysym: u32,
    pub code: u16,
    pub down: bool,
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Eq)]
pub struct Pointer {
    pub desk: DeskId,
    pub x: u16,
    pub y: u16,
    pub w: u16,
    pub h: u16,
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Eq)]
pub struct Button {
    pub desk: DeskId,
    pub button: u8,
    pub down: bool,
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Eq)]
pub struct Wheel {
    pub desk: DeskId,
    pub dx: i16,
    pub dy: i16,
}

impl Key {
    pub fn valid(&self) -> bool {
        keysym_ok(self.keysym) && self.code <= MAX_KEY_CODE
    }
}

impl Pointer {
    pub fn valid(&self) -> bool {
        self.w > 0 && self.h > 0 && self.x < self.w && self.y < self.h
    }
}

impl Button {
    pub fn valid(&self) -> bool {
        BUTTONS.contains(&self.button)
    }
}

impl Wheel {
    pub fn valid(&self) -> bool {
        let ok = |v: i16| v != i16::MIN && v.abs() <= MAX_WHEEL;
        ok(self.dx) && ok(self.dy)
    }
}

impl fmt::Debug for Arm {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "desktop input {}", if self.on { "arm" } else { "disarm" })
    }
}

impl fmt::Debug for Key {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("desktop key event")
    }
}

impl fmt::Debug for Pointer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("desktop pointer event")
    }
}

impl fmt::Debug for Button {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("desktop button event")
    }
}

impl fmt::Debug for Wheel {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("desktop wheel event")
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub enum InputState {
    Granted,
    Waiting,
    Refused { reason: String },
}

impl InputState {
    pub fn refused(reason: &str) -> InputState {
        let plain: String = reason.chars().filter(|c| !c.is_control()).take(MAX_REASON).collect();
        InputState::Refused { reason: plain }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn desk() -> DeskId {
        "d1".to_string()
    }

    fn round<T: Serialize + for<'a> Deserialize<'a> + PartialEq + fmt::Debug>(v: &T) {
        let bytes = postcard::to_stdvec(v).unwrap();
        let back: T = postcard::from_bytes(&bytes).unwrap();
        assert_eq!(&back, v);
    }

    #[test]
    fn every_payload_survives_postcard() {
        round(&Arm { desk: desk(), on: true });
        round(&Key { desk: desk(), keysym: 0x61, code: 30, down: true });
        round(&Pointer { desk: desk(), x: 5, y: 6, w: 1536, h: 864 });
        round(&Button { desk: desk(), button: 9, down: false });
        round(&Wheel { desk: desk(), dx: -120, dy: 240 });
        round(&InputState::Granted);
        round(&InputState::Waiting);
        round(&InputState::refused("a session asks here"));
    }

    #[test]
    fn debug_never_prints_a_keysym_a_text_or_a_coordinate() {
        let k = Key { desk: desk(), keysym: 0x0100_c548, code: 33, down: true };
        let p = Pointer { desk: desk(), x: 731, y: 412, w: 1536, h: 864 };
        let b = Button { desk: desk(), button: 3, down: true };
        let w = Wheel { desk: desk(), dx: 117, dy: -363 };
        let shown = format!("{k:?} {p:?} {b:?} {w:?} {:?}", Arm { desk: desk(), on: true });
        for secret in ["1073", "c548", "731", "412", "117", "363", "33", "keysym", "code"] {
            assert!(!shown.contains(secret), "{secret} in {shown}");
        }
    }

    #[test]
    fn keysyms_are_the_x11_ones_and_unicode_follows_the_x11_rule() {
        assert_eq!(unicode_keysym('a'), Some(0x61));
        assert_eq!(unicode_keysym('\u{e9}'), Some(0xe9));
        assert_eq!(unicode_keysym('\u{d55c}'), Some(0x0100_d55c));
        assert_eq!(unicode_keysym('\u{1f600}'), Some(0x0101_f600));
        assert_eq!(unicode_keysym('\n'), None);
        assert_eq!(unicode_keysym('\u{7f}'), None);
        assert_eq!(unicode_keysym('\u{85}'), None);
        for ok in [0x20, 0x7e, 0xa0, 0xff, 0xff0d, 0xffe1, 0x0100_d55c, 0x0110_ffff] {
            assert!(keysym_ok(ok), "{ok:#x}");
        }
        for bad in [0, 0x1f, 0x7f, 0x9f, 0x100, 0xfcff, 0x0100_0000, 0x0100_0041, 0x0111_0000, 0x0100_d800, u32::MAX] {
            assert!(!keysym_ok(bad), "{bad:#x}");
        }
    }

    #[test]
    fn a_malformed_event_is_not_valid_and_never_panics() {
        let key = |keysym, code| Key { desk: desk(), keysym, code, down: true };
        assert!(key(0x61, 0).valid() && key(0x61, MAX_KEY_CODE).valid());
        assert!(!key(0x61, MAX_KEY_CODE + 1).valid() && !key(0, 30).valid());
        let at = |x, y, w, h| Pointer { desk: desk(), x, y, w, h };
        assert!(at(0, 0, 1, 1).valid() && at(1535, 863, 1536, 864).valid());
        assert!(!at(1536, 0, 1536, 864).valid() && !at(0, 864, 1536, 864).valid() && !at(0, 0, 0, 864).valid());
        assert!(!at(u16::MAX, u16::MAX, u16::MAX, u16::MAX).valid());
        for button in BUTTONS {
            assert!(Button { desk: desk(), button, down: true }.valid());
        }
        for button in [0, 4, 5, 6, 7, 10, 255] {
            assert!(!Button { desk: desk(), button, down: true }.valid(), "{button}");
        }
        let wheel = |dx, dy| Wheel { desk: desk(), dx, dy };
        assert!(wheel(0, 0).valid() && wheel(-MAX_WHEEL, MAX_WHEEL).valid());
        assert!(!wheel(MAX_WHEEL + 1, 0).valid() && !wheel(0, i16::MIN).valid() && !wheel(i16::MAX, 0).valid());
    }

    #[test]
    fn a_refusal_reason_is_one_bounded_plain_line() {
        let InputState::Refused { reason } = InputState::refused(&format!("a\nb\u{1b}[31m{}", "x".repeat(500))) else {
            panic!("not a refusal");
        };
        assert_eq!(reason.chars().count(), MAX_REASON);
        assert!(!reason.chars().any(char::is_control));
    }
}
