use std::time::{Duration, Instant};

use haetty_desktop::input::{unicode_keysym, Arm, Button, InputState, Key, Pointer, Wheel, MAX_WHEEL, NOTCH};
use haetty_desktop::wire::DeskId;
use haetty_proto::wire::ClientMsg;
use winit::event::{ElementState, MouseButton};
use winit::keyboard::{KeyCode, ModifiersState, NamedKey};

use crate::input::RawKey;

pub const IDLE: Duration = Duration::from_secs(600);
pub const MOVE_INTERVAL: Duration = Duration::from_millis(8);
pub const MAX_COMMIT: usize = 256;
const PIXELS_PER_NOTCH: f64 = 40.0;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Out {
    Arm(Arm),
    Key(Key),
    Pointer(Pointer),
    Button(Button),
    Wheel(Wheel),
}

impl Out {
    pub fn message(self) -> ClientMsg {
        match self {
            Out::Arm(m) => ClientMsg::DesktopInput(m),
            Out::Key(m) => ClientMsg::DesktopKey(m),
            Out::Pointer(m) => ClientMsg::DesktopPointer(m),
            Out::Button(m) => ClientMsg::DesktopButton(m),
            Out::Wheel(m) => ClientMsg::DesktopWheel(m),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Off,
    Asked,
    On,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Reason {
    User,
    Focus,
    Tab,
    Pane,
    Link,
    Setting,
    Idle,
    Refused(String),
}

impl Reason {
    pub fn text(&self) -> Option<String> {
        match self {
            Reason::Idle => Some("input off · idle".to_string()),
            Reason::Refused(why) => Some(format!("input off · {why}")),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Context {
    pub enabled: bool,
    pub focused: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Geometry {
    pub origin: (i32, i32),
    pub area: (u32, u32, u32, u32),
    pub picture: (u16, u16),
}

impl Geometry {
    pub fn locate(&self, wx: f64, wy: f64) -> Option<(u16, u16)> {
        if !wx.is_finite() || !wy.is_finite() {
            return None;
        }
        let (ox, oy, dw, dh) = self.area;
        let lx = wx.floor() as i64 - i64::from(self.origin.0) - i64::from(ox);
        let ly = wy.floor() as i64 - i64::from(self.origin.1) - i64::from(oy);
        if lx < 0 || ly < 0 || lx >= i64::from(dw) || ly >= i64::from(dh) {
            return None;
        }
        let (fw, fh) = self.picture;
        let x = lx as u64 * u64::from(fw) / u64::from(dw);
        let y = ly as u64 * u64::from(fh) / u64::from(dh);
        Some((u16::try_from(x).ok()?, u16::try_from(y).ok()?))
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Scroll {
    Lines(f32, f32),
    Pixels(f64, f64),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Class {
    Shift,
    Ctrl,
    Alt,
    Super,
}

const CLASSES: [Class; 4] = [Class::Shift, Class::Ctrl, Class::Alt, Class::Super];

impl Class {
    fn down(self, m: ModifiersState) -> bool {
        match self {
            Class::Shift => m.shift_key(),
            Class::Ctrl => m.control_key(),
            Class::Alt => m.alt_key(),
            Class::Super => m.super_key(),
        }
    }

    fn left(self) -> (u32, u16) {
        match self {
            Class::Shift => (0xffe1, 42),
            Class::Ctrl => (0xffe3, 29),
            Class::Alt => (0xffe9, 56),
            Class::Super => (0xffeb, 125),
        }
    }
}

fn class_of(code: KeyCode) -> Option<Class> {
    match code {
        KeyCode::ShiftLeft | KeyCode::ShiftRight => Some(Class::Shift),
        KeyCode::ControlLeft | KeyCode::ControlRight => Some(Class::Ctrl),
        KeyCode::AltLeft | KeyCode::AltRight => Some(Class::Alt),
        KeyCode::SuperLeft | KeyCode::SuperRight => Some(Class::Super),
        _ => None,
    }
}

fn class_of_key(k: &RawKey) -> Option<Class> {
    k.code.and_then(class_of).or(match k.named {
        Some(NamedKey::Shift) => Some(Class::Shift),
        Some(NamedKey::Control) => Some(Class::Ctrl),
        Some(NamedKey::Alt) => Some(Class::Alt),
        Some(NamedKey::Super | NamedKey::Meta) => Some(Class::Super),
        _ => None,
    })
}

pub fn evdev(code: KeyCode) -> u16 {
    use KeyCode as C;
    match code {
        C::Escape => 1,
        C::Digit1 => 2,
        C::Digit2 => 3,
        C::Digit3 => 4,
        C::Digit4 => 5,
        C::Digit5 => 6,
        C::Digit6 => 7,
        C::Digit7 => 8,
        C::Digit8 => 9,
        C::Digit9 => 10,
        C::Digit0 => 11,
        C::Minus => 12,
        C::Equal => 13,
        C::Backspace => 14,
        C::Tab => 15,
        C::KeyQ => 16,
        C::KeyW => 17,
        C::KeyE => 18,
        C::KeyR => 19,
        C::KeyT => 20,
        C::KeyY => 21,
        C::KeyU => 22,
        C::KeyI => 23,
        C::KeyO => 24,
        C::KeyP => 25,
        C::BracketLeft => 26,
        C::BracketRight => 27,
        C::Enter => 28,
        C::ControlLeft => 29,
        C::KeyA => 30,
        C::KeyS => 31,
        C::KeyD => 32,
        C::KeyF => 33,
        C::KeyG => 34,
        C::KeyH => 35,
        C::KeyJ => 36,
        C::KeyK => 37,
        C::KeyL => 38,
        C::Semicolon => 39,
        C::Quote => 40,
        C::Backquote => 41,
        C::ShiftLeft => 42,
        C::Backslash => 43,
        C::KeyZ => 44,
        C::KeyX => 45,
        C::KeyC => 46,
        C::KeyV => 47,
        C::KeyB => 48,
        C::KeyN => 49,
        C::KeyM => 50,
        C::Comma => 51,
        C::Period => 52,
        C::Slash => 53,
        C::ShiftRight => 54,
        C::NumpadMultiply => 55,
        C::AltLeft => 56,
        C::Space => 57,
        C::CapsLock => 58,
        C::F1 => 59,
        C::F2 => 60,
        C::F3 => 61,
        C::F4 => 62,
        C::F5 => 63,
        C::F6 => 64,
        C::F7 => 65,
        C::F8 => 66,
        C::F9 => 67,
        C::F10 => 68,
        C::NumLock => 69,
        C::ScrollLock => 70,
        C::Numpad7 => 71,
        C::Numpad8 => 72,
        C::Numpad9 => 73,
        C::NumpadSubtract => 74,
        C::Numpad4 => 75,
        C::Numpad5 => 76,
        C::Numpad6 => 77,
        C::NumpadAdd => 78,
        C::Numpad1 => 79,
        C::Numpad2 => 80,
        C::Numpad3 => 81,
        C::Numpad0 => 82,
        C::NumpadDecimal => 83,
        C::IntlBackslash => 86,
        C::F11 => 87,
        C::F12 => 88,
        C::IntlRo => 89,
        C::Convert => 92,
        C::KanaMode => 93,
        C::NonConvert => 94,
        C::NumpadEnter => 96,
        C::ControlRight => 97,
        C::NumpadDivide => 98,
        C::PrintScreen => 99,
        C::AltRight => 100,
        C::Home => 102,
        C::ArrowUp => 103,
        C::PageUp => 104,
        C::ArrowLeft => 105,
        C::ArrowRight => 106,
        C::End => 107,
        C::ArrowDown => 108,
        C::PageDown => 109,
        C::Insert => 110,
        C::Delete => 111,
        C::NumpadEqual => 117,
        C::Pause => 119,
        C::NumpadComma => 121,
        C::Lang1 => 122,
        C::Lang2 => 123,
        C::IntlYen => 124,
        C::SuperLeft => 125,
        C::SuperRight => 126,
        C::ContextMenu => 127,
        C::Help => 138,
        C::F13 => 183,
        C::F14 => 184,
        C::F15 => 185,
        C::F16 => 186,
        C::F17 => 187,
        C::F18 => 188,
        C::F19 => 189,
        C::F20 => 190,
        C::F21 => 191,
        C::F22 => 192,
        C::F23 => 193,
        C::F24 => 194,
        _ => 0,
    }
}

fn us_char(code: KeyCode) -> Option<char> {
    use KeyCode as C;
    Some(match code {
        C::KeyA => 'a',
        C::KeyB => 'b',
        C::KeyC => 'c',
        C::KeyD => 'd',
        C::KeyE => 'e',
        C::KeyF => 'f',
        C::KeyG => 'g',
        C::KeyH => 'h',
        C::KeyI => 'i',
        C::KeyJ => 'j',
        C::KeyK => 'k',
        C::KeyL => 'l',
        C::KeyM => 'm',
        C::KeyN => 'n',
        C::KeyO => 'o',
        C::KeyP => 'p',
        C::KeyQ => 'q',
        C::KeyR => 'r',
        C::KeyS => 's',
        C::KeyT => 't',
        C::KeyU => 'u',
        C::KeyV => 'v',
        C::KeyW => 'w',
        C::KeyX => 'x',
        C::KeyY => 'y',
        C::KeyZ => 'z',
        C::Digit0 => '0',
        C::Digit1 => '1',
        C::Digit2 => '2',
        C::Digit3 => '3',
        C::Digit4 => '4',
        C::Digit5 => '5',
        C::Digit6 => '6',
        C::Digit7 => '7',
        C::Digit8 => '8',
        C::Digit9 => '9',
        C::Minus => '-',
        C::Equal => '=',
        C::BracketLeft => '[',
        C::BracketRight => ']',
        C::Backslash => '\\',
        C::Semicolon => ';',
        C::Quote => '\'',
        C::Backquote => '`',
        C::Comma => ',',
        C::Period => '.',
        C::Slash => '/',
        C::Space => ' ',
        _ => return None,
    })
}

fn named_keysym(n: NamedKey) -> Option<u32> {
    use NamedKey as N;
    Some(match n {
        N::Enter => 0xff0d,
        N::Tab => 0xff09,
        N::Backspace => 0xff08,
        N::Escape => 0xff1b,
        N::Delete => 0xffff,
        N::Insert => 0xff63,
        N::Home => 0xff50,
        N::End => 0xff57,
        N::PageUp => 0xff55,
        N::PageDown => 0xff56,
        N::ArrowLeft => 0xff51,
        N::ArrowUp => 0xff52,
        N::ArrowRight => 0xff53,
        N::ArrowDown => 0xff54,
        N::Space => 0x20,
        N::CapsLock => 0xffe5,
        N::NumLock => 0xff7f,
        N::ScrollLock => 0xff14,
        N::Pause => 0xff13,
        N::PrintScreen => 0xff61,
        N::ContextMenu => 0xff67,
        N::Help => 0xff6a,
        N::HangulMode => 0xff31,
        N::HanjaMode => 0xff34,
        N::AltGraph => 0xfe03,
        N::F1 => 0xffbe,
        N::F2 => 0xffbf,
        N::F3 => 0xffc0,
        N::F4 => 0xffc1,
        N::F5 => 0xffc2,
        N::F6 => 0xffc3,
        N::F7 => 0xffc4,
        N::F8 => 0xffc5,
        N::F9 => 0xffc6,
        N::F10 => 0xffc7,
        N::F11 => 0xffc8,
        N::F12 => 0xffc9,
        N::F13 => 0xffca,
        N::F14 => 0xffcb,
        N::F15 => 0xffcc,
        N::F16 => 0xffcd,
        N::F17 => 0xffce,
        N::F18 => 0xffcf,
        N::F19 => 0xffd0,
        N::F20 => 0xffd1,
        N::F21 => 0xffd2,
        N::F22 => 0xffd3,
        N::F23 => 0xffd4,
        N::F24 => 0xffd5,
        _ => return None,
    })
}

fn modifier_keysym(code: KeyCode) -> Option<u32> {
    match code {
        KeyCode::ShiftLeft => Some(0xffe1),
        KeyCode::ShiftRight => Some(0xffe2),
        KeyCode::ControlLeft => Some(0xffe3),
        KeyCode::ControlRight => Some(0xffe4),
        KeyCode::AltLeft => Some(0xffe9),
        KeyCode::AltRight => Some(0xffea),
        KeyCode::SuperLeft => Some(0xffeb),
        KeyCode::SuperRight => Some(0xffec),
        _ => None,
    }
}

pub fn keysym(k: &RawKey) -> Option<u32> {
    if let Some(sym) = k.code.and_then(modifier_keysym) {
        return Some(sym);
    }
    if let Some(n) = k.named {
        return named_keysym(n);
    }
    let printable = k.text.and_then(|t| t.chars().next()).filter(|c| !c.is_control());
    printable
        .or(k.unshifted.filter(|c| !c.is_control()))
        .or_else(|| {
            (k.mods.control_key() || k.mods.alt_key() || k.mods.super_key()).then(|| k.code.and_then(us_char)).flatten()
        })
        .and_then(unicode_keysym)
}

fn is_digit_1_to_9(code: KeyCode) -> bool {
    use KeyCode as C;
    matches!(
        code,
        C::Digit1 | C::Digit2 | C::Digit3 | C::Digit4 | C::Digit5 | C::Digit6 | C::Digit7 | C::Digit8 | C::Digit9
    )
}

pub fn window_chord(k: &RawKey, windows: bool) -> bool {
    let Some(code) = k.code else { return false };
    let m = k.mods;
    if windows && (m.super_key() || class_of(code) == Some(Class::Super)) {
        return true;
    }
    if class_of(code).is_some() {
        return false;
    }
    let (ctrl, shift, alt) = (m.control_key(), m.shift_key(), m.alt_key());
    (ctrl && shift)
        || (ctrl && matches!(code, KeyCode::Tab | KeyCode::PageUp | KeyCode::PageDown | KeyCode::Comma))
        || (alt && !ctrl && is_digit_1_to_9(code))
        || (alt && matches!(code, KeyCode::Tab | KeyCode::Escape | KeyCode::F4))
        || (ctrl && alt && code == KeyCode::Delete)
}

fn is_arm_chord(k: &RawKey) -> bool {
    let m = k.mods;
    m.control_key()
        && m.shift_key()
        && !m.alt_key()
        && !m.super_key()
        && (k.code == Some(KeyCode::KeyI) || k.unshifted == Some('i'))
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Id {
    Code(u16),
    Sym(u32),
}

#[derive(Clone)]
struct Held {
    id: Id,
    keysym: u32,
    code: u16,
    class: Option<Class>,
    synth: bool,
}

type Spot = (u16, u16, u16, u16);

pub struct DeskInput {
    desk: DeskId,
    windows: bool,
    phase: Phase,
    waiting: bool,
    notice: Option<Reason>,
    keys: Vec<Held>,
    buttons: Vec<u8>,
    activity: Instant,
    sent_at: Option<Instant>,
    sent: Option<Spot>,
    pending: Option<Spot>,
    rest: (f64, f64),
}

impl std::fmt::Debug for DeskInput {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "DeskInput({:?}, {} keys, {} buttons)", self.phase, self.keys.len(), self.buttons.len())
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Keyed {
    pub out: Vec<Out>,
    pub consumed: bool,
}

fn map_button(b: MouseButton) -> Option<u8> {
    match b {
        MouseButton::Left => Some(1),
        MouseButton::Middle => Some(2),
        MouseButton::Right => Some(3),
        MouseButton::Back => Some(8),
        MouseButton::Forward => Some(9),
        MouseButton::Other(_) => None,
    }
}

const MAX_HELD: usize = 64;

impl DeskInput {
    pub fn new(desk: &str, windows: bool, now: Instant) -> DeskInput {
        DeskInput {
            desk: desk.to_string(),
            windows,
            phase: Phase::Off,
            waiting: false,
            notice: None,
            keys: Vec::new(),
            buttons: Vec::new(),
            activity: now,
            sent_at: None,
            sent: None,
            pending: None,
            rest: (0.0, 0.0),
        }
    }

    #[cfg(test)]
    pub fn phase(&self) -> Phase {
        self.phase
    }

    pub fn idle_at(&self) -> Option<Instant> {
        (self.phase != Phase::Off).then_some(self.activity + IDLE)
    }

    pub fn flush_at(&self) -> Option<Instant> {
        self.pending.and(self.sent_at).map(|t| t + MOVE_INTERVAL)
    }

    pub fn asked(&self) -> bool {
        self.phase != Phase::Off
    }

    pub fn armed(&self) -> bool {
        self.phase == Phase::On
    }

    #[cfg(test)]
    pub fn waiting(&self) -> bool {
        self.waiting
    }

    #[cfg(test)]
    pub fn notice(&self) -> Option<&Reason> {
        self.notice.as_ref()
    }

    pub fn strip(&self) -> Option<String> {
        self.notice.as_ref().and_then(Reason::text)
    }

    fn key_out(&self, keysym: u32, code: u16, down: bool) -> Out {
        Out::Key(Key { desk: self.desk.clone(), keysym, code, down })
    }

    fn button_out(&self, button: u8, down: bool) -> Out {
        Out::Button(Button { desk: self.desk.clone(), button, down })
    }

    fn arm_out(&self, on: bool) -> Out {
        Out::Arm(Arm { desk: self.desk.clone(), on })
    }

    fn pointer_out(&self, (x, y, w, h): Spot) -> Out {
        Out::Pointer(Pointer { desk: self.desk.clone(), x, y, w, h })
    }

    fn clear(&mut self) {
        self.keys.clear();
        self.buttons.clear();
        self.pending = None;
        self.sent = None;
        self.sent_at = None;
        self.rest = (0.0, 0.0);
        self.waiting = false;
    }

    fn disarm(&mut self, reason: Reason, send: bool) -> Vec<Out> {
        if self.phase == Phase::Off {
            return Vec::new();
        }
        let mut out = Vec::new();
        if send {
            for h in &self.keys {
                out.push(self.key_out(h.keysym, h.code, false));
            }
            for b in &self.buttons {
                out.push(self.button_out(*b, false));
            }
            out.push(self.arm_out(false));
        }
        self.phase = Phase::Off;
        self.clear();
        self.notice = Some(reason);
        out
    }

    pub fn toggle(&mut self, ctx: &Context, now: Instant) -> Vec<Out> {
        if self.phase != Phase::Off {
            return self.disarm(Reason::User, true);
        }
        if !ctx.enabled || !ctx.focused {
            return Vec::new();
        }
        self.phase = Phase::Asked;
        self.notice = None;
        self.activity = now;
        vec![self.arm_out(true)]
    }

    pub fn answer(&mut self, state: &InputState, now: Instant) -> Vec<Out> {
        match state {
            InputState::Granted => {
                if self.phase == Phase::Asked {
                    self.phase = Phase::On;
                    self.waiting = false;
                    self.activity = now;
                }
                Vec::new()
            }
            InputState::Waiting => {
                if self.phase == Phase::Asked {
                    self.waiting = true;
                }
                Vec::new()
            }
            InputState::Refused { reason } => self.disarm(Reason::Refused(reason.clone()), false),
        }
    }

    pub fn focus_lost(&mut self) -> Vec<Out> {
        self.disarm(Reason::Focus, true)
    }

    pub fn tab_changed(&mut self) -> Vec<Out> {
        self.disarm(Reason::Tab, true)
    }

    pub fn pane_changed(&mut self) -> Vec<Out> {
        self.disarm(Reason::Pane, true)
    }

    pub fn link_changed(&mut self) -> Vec<Out> {
        self.disarm(Reason::Link, false)
    }

    pub fn setting_off(&mut self) -> Vec<Out> {
        self.disarm(Reason::Setting, true)
    }

    pub fn tick(&mut self, now: Instant) -> Vec<Out> {
        if self.phase != Phase::Off && now.saturating_duration_since(self.activity) >= IDLE {
            return self.disarm(Reason::Idle, true);
        }
        self.flush(now, false)
    }

    fn flush(&mut self, now: Instant, force: bool) -> Vec<Out> {
        let due = force || self.sent_at.is_none_or(|t| now.saturating_duration_since(t) >= MOVE_INTERVAL);
        match self.pending {
            Some(spot) if due && self.phase == Phase::On => {
                self.pending = None;
                self.sent = Some(spot);
                self.sent_at = Some(now);
                vec![self.pointer_out(spot)]
            }
            _ => Vec::new(),
        }
    }

    pub fn moved(&mut self, geo: &Geometry, wx: f64, wy: f64, now: Instant) -> Vec<Out> {
        if self.phase != Phase::On {
            return Vec::new();
        }
        let Some((x, y)) = geo.locate(wx, wy) else { return Vec::new() };
        let spot = (x, y, geo.picture.0, geo.picture.1);
        self.pending = (self.sent != Some(spot)).then_some(spot);
        self.flush(now, false)
    }

    pub fn button(
        &mut self,
        geo: &Geometry,
        button: MouseButton,
        state: ElementState,
        cursor: (f64, f64),
        now: Instant,
    ) -> Vec<Out> {
        let Some(b) = map_button(button) else { return Vec::new() };
        if self.phase != Phase::On {
            return Vec::new();
        }
        match state {
            ElementState::Pressed => {
                let Some((x, y)) = geo.locate(cursor.0, cursor.1) else { return Vec::new() };
                if self.buttons.contains(&b) || self.buttons.len() >= MAX_HELD {
                    return Vec::new();
                }
                self.pending = Some((x, y, geo.picture.0, geo.picture.1));
                let mut out = self.flush(now, true);
                self.buttons.push(b);
                self.activity = now;
                out.push(self.button_out(b, true));
                out
            }
            ElementState::Released => match self.buttons.iter().position(|h| *h == b) {
                Some(i) => {
                    self.buttons.remove(i);
                    vec![self.button_out(b, false)]
                }
                None => Vec::new(),
            },
        }
    }

    pub fn wheel(&mut self, geo: &Geometry, scroll: Scroll, cursor: (f64, f64), now: Instant) -> Vec<Out> {
        if self.phase != Phase::On || geo.locate(cursor.0, cursor.1).is_none() {
            return Vec::new();
        }
        let (dx, dy) = match scroll {
            Scroll::Lines(x, y) => (-f64::from(x) * f64::from(NOTCH), f64::from(y) * f64::from(NOTCH)),
            Scroll::Pixels(x, y) => (-x / PIXELS_PER_NOTCH * f64::from(NOTCH), y / PIXELS_PER_NOTCH * f64::from(NOTCH)),
        };
        if !dx.is_finite() || !dy.is_finite() {
            return Vec::new();
        }
        let (sx, sy) = (self.rest.0 + dx, self.rest.1 + dy);
        let cap = f64::from(MAX_WHEEL);
        let (ux, uy) = (sx.trunc().clamp(-cap, cap), sy.trunc().clamp(-cap, cap));
        self.rest = (sx.fract(), sy.fract());
        if ux == 0.0 && uy == 0.0 {
            return Vec::new();
        }
        let mut out = self.flush(now, true);
        out.push(Out::Wheel(Wheel { desk: self.desk.clone(), dx: ux as i16, dy: uy as i16 }));
        out
    }

    pub fn commit(&mut self, text: &str, now: Instant) -> Vec<Out> {
        if self.phase != Phase::On {
            return Vec::new();
        }
        let mut out = Vec::new();
        for c in text.chars().take(MAX_COMMIT) {
            if let Some(sym) = unicode_keysym(c) {
                out.push(self.key_out(sym, 0, true));
                out.push(self.key_out(sym, 0, false));
            }
        }
        if !out.is_empty() {
            self.activity = now;
        }
        out
    }

    fn held_class(&self, c: Class) -> bool {
        self.keys.iter().any(|h| h.class == Some(c))
    }

    fn drop_synth(&mut self, mods: ModifiersState, only: Option<Class>) -> Vec<Out> {
        let mut out = Vec::new();
        let mut keep = Vec::new();
        for h in std::mem::take(&mut self.keys) {
            let stale = h.synth && h.class.is_some_and(|c| only == Some(c) || (only.is_none() && !c.down(mods)));
            if stale {
                out.push(self.key_out(h.keysym, h.code, false));
            } else {
                keep.push(h);
            }
        }
        self.keys = keep;
        out
    }

    fn sync_mods(&mut self, mods: ModifiersState) -> Vec<Out> {
        let mut out = Vec::new();
        for c in CLASSES {
            if !c.down(mods) || (c == Class::Super && self.windows) || self.held_class(c) {
                continue;
            }
            let (keysym, code) = c.left();
            self.keys.push(Held { id: Id::Code(code), keysym, code, class: Some(c), synth: true });
            out.push(self.key_out(keysym, code, true));
        }
        out
    }

    pub fn key(&mut self, ctx: &Context, k: &RawKey, claimed: bool, now: Instant) -> Keyed {
        let pressed = k.state == ElementState::Pressed;
        if is_arm_chord(k) && (self.phase != Phase::Off || (ctx.enabled && ctx.focused)) {
            let out = if pressed && !k.repeat { self.toggle(ctx, now) } else { Vec::new() };
            return Keyed { out, consumed: true };
        }
        if self.phase != Phase::On {
            return Keyed::default();
        }
        let class = class_of_key(k);
        if !pressed {
            return self.release(k, class);
        }
        if claimed || window_chord(k, self.windows) {
            return Keyed::default();
        }
        let Some(sym) = keysym(k) else { return Keyed::default() };
        let code = k.code.map_or(0, evdev);
        let id = if code != 0 { Id::Code(code) } else { Id::Sym(sym) };
        let held = self.keys.iter().any(|h| h.id == id);
        if k.repeat {
            if held {
                self.activity = now;
            }
            return Keyed { out: Vec::new(), consumed: held };
        }
        if self.keys.len() >= MAX_HELD && !held {
            return Keyed::default();
        }
        let mut out = self.drop_synth(k.mods, None);
        if class.is_none() {
            out.extend(self.sync_mods(k.mods));
        }
        match self.keys.iter().position(|h| h.id == id) {
            Some(i) => {
                self.keys[i].keysym = sym;
                self.keys[i].synth = false;
            }
            None => self.keys.push(Held { id, keysym: sym, code, class, synth: false }),
        }
        self.activity = now;
        out.push(self.key_out(sym, code, true));
        Keyed { out, consumed: true }
    }

    fn release(&mut self, k: &RawKey, class: Option<Class>) -> Keyed {
        let code = k.code.map_or(0, evdev);
        let at = if code != 0 {
            self.keys.iter().position(|h| h.id == Id::Code(code))
        } else {
            keysym(k).and_then(|sym| self.keys.iter().position(|h| h.id == Id::Sym(sym)))
        };
        let mut out = Vec::new();
        let mut consumed = false;
        if let Some(i) = at {
            let h = self.keys.remove(i);
            out.push(self.key_out(h.keysym, h.code, false));
            consumed = true;
        }
        out.extend(self.drop_synth(k.mods, class));
        Keyed { out, consumed }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::render::canvas::{pack, Canvas};
    use crate::render::image::Scaler;
    use haetty_core::Rgb;
    use haetty_desktop::canvas::Canvas as Picture;

    const CTX: Context = Context { enabled: true, focused: true };

    fn t0() -> Instant {
        Instant::now()
    }

    fn raw(
        code: Option<KeyCode>,
        named: Option<NamedKey>,
        text: Option<&'static str>,
        mods: ModifiersState,
    ) -> RawKey<'static> {
        RawKey { code, named, state: ElementState::Pressed, repeat: false, text, unshifted: None, mods }
    }

    fn letter(code: KeyCode, ch: &'static str, mods: ModifiersState) -> RawKey<'static> {
        let mut k = raw(Some(code), None, Some(ch), mods);
        k.unshifted = ch.chars().next().map(|c| c.to_ascii_lowercase());
        k
    }

    fn up(mut k: RawKey<'static>) -> RawKey<'static> {
        k.state = ElementState::Released;
        k.text = None;
        k
    }

    fn arm_chord() -> RawKey<'static> {
        letter(KeyCode::KeyI, "I", ModifiersState::CONTROL | ModifiersState::SHIFT)
    }

    fn armed(now: Instant) -> DeskInput {
        let mut d = DeskInput::new("d1", false, now);
        assert_eq!(d.toggle(&CTX, now), vec![Out::Arm(Arm { desk: "d1".into(), on: true })]);
        assert!(d.answer(&InputState::Granted, now).is_empty());
        assert!(d.armed());
        d
    }

    fn keys(out: &[Out]) -> Vec<(u32, u16, bool)> {
        out.iter()
            .filter_map(|o| match o {
                Out::Key(k) => Some((k.keysym, k.code, k.down)),
                _ => None,
            })
            .collect()
    }

    fn geo(pane: (u32, u32), at: (i32, i32), picture: (u16, u16)) -> Geometry {
        let s = Scaler::new(u32::from(picture.0), u32::from(picture.1), pane.0, pane.1).unwrap();
        Geometry { origin: at, area: s.area(), picture }
    }

    #[test]
    fn the_chord_arms_asks_the_daemon_and_the_second_press_disarms() {
        let now = t0();
        let mut d = DeskInput::new("d1", false, now);
        let r = d.key(&CTX, &arm_chord(), false, now);
        assert!(r.consumed);
        assert_eq!(r.out, vec![Out::Arm(Arm { desk: "d1".into(), on: true })]);
        assert_eq!(d.phase(), Phase::Asked);
        assert!(d.key(&CTX, &letter(KeyCode::KeyA, "a", ModifiersState::empty()), false, now).out.is_empty());
        d.answer(&InputState::Granted, now);
        assert!(d.armed());
        let mut again = arm_chord();
        again.repeat = true;
        assert!(d.key(&CTX, &again, false, now).out.is_empty() && d.armed(), "a repeat does not toggle");
        let r = d.key(&CTX, &arm_chord(), false, now);
        assert_eq!(r.out, vec![Out::Arm(Arm { desk: "d1".into(), on: false })]);
        assert_eq!(d.phase(), Phase::Off);
        assert_eq!(d.notice(), Some(&Reason::User));
    }

    #[test]
    fn nothing_arms_without_the_setting_or_the_focus() {
        let now = t0();
        let mut d = DeskInput::new("d1", false, now);
        let off = Context { enabled: false, focused: true };
        let r = d.key(&off, &arm_chord(), false, now);
        assert!(!r.consumed && r.out.is_empty() && d.phase() == Phase::Off);
        assert!(d.toggle(&Context { enabled: true, focused: false }, now).is_empty());
        assert_eq!(d.phase(), Phase::Off);
        assert!(d.answer(&InputState::Granted, now).is_empty());
        assert_eq!(d.phase(), Phase::Off, "a grant nobody asked for arms nothing");
    }

    #[test]
    fn a_waiting_answer_keeps_the_ask_open_and_shows_it() {
        let now = t0();
        let mut d = DeskInput::new("d1", false, now);
        d.toggle(&CTX, now);
        d.answer(&InputState::Waiting, now);
        assert!(d.waiting() && d.phase() == Phase::Asked);
        d.answer(&InputState::Granted, now);
        assert!(!d.waiting() && d.armed());
    }

    #[test]
    fn focus_tab_pane_and_setting_changes_release_what_is_held_then_disarm() {
        let now = t0();
        let geo = geo((800, 600), (0, 0), (800, 600));
        for which in 0..4 {
            let mut d = armed(now);
            d.key(&CTX, &letter(KeyCode::KeyA, "a", ModifiersState::empty()), false, now);
            d.button(&geo, MouseButton::Left, ElementState::Pressed, (10.0, 10.0), now);
            let out = match which {
                0 => d.focus_lost(),
                1 => d.tab_changed(),
                2 => d.pane_changed(),
                _ => d.setting_off(),
            };
            let n = out.len();
            assert_eq!(out[n - 1], Out::Arm(Arm { desk: "d1".into(), on: false }));
            assert_eq!(keys(&out), vec![(0x61, 30, false)]);
            assert!(out.contains(&Out::Button(Button { desk: "d1".into(), button: 1, down: false })));
            assert_eq!(n, 3);
            assert_eq!(d.phase(), Phase::Off);
            assert!(d.key(&CTX, &letter(KeyCode::KeyB, "b", ModifiersState::empty()), false, now).out.is_empty());
        }
    }

    #[test]
    fn a_dropped_link_disarms_without_sending_into_it() {
        let now = t0();
        let mut d = armed(now);
        d.key(&CTX, &letter(KeyCode::KeyA, "a", ModifiersState::empty()), false, now);
        assert!(d.link_changed().is_empty());
        assert_eq!((d.phase(), d.notice()), (Phase::Off, Some(&Reason::Link)));
    }

    #[test]
    fn a_refusal_disarms_and_nothing_re_arms_it() {
        let now = t0();
        let mut d = armed(now);
        assert!(d.answer(&InputState::refused("a session asks here"), now).is_empty());
        assert_eq!(d.phase(), Phase::Off);
        assert_eq!(d.strip().as_deref(), Some("input off · a session asks here"));
        d.answer(&InputState::Granted, now);
        assert_eq!(d.phase(), Phase::Off, "a later grant does not turn it back on");
        assert!(d.tick(now + Duration::from_secs(5)).is_empty());
        assert!(d.key(&CTX, &letter(KeyCode::KeyA, "a", ModifiersState::empty()), false, now).out.is_empty());
        assert_eq!(d.phase(), Phase::Off);
    }

    #[test]
    fn ten_minutes_without_a_key_or_a_click_disarm_with_the_idle_text() {
        let now = t0();
        let mut d = armed(now);
        assert!(d.tick(now + IDLE - Duration::from_millis(1)).is_empty() && d.armed());
        let out = d.tick(now + IDLE);
        assert_eq!(out, vec![Out::Arm(Arm { desk: "d1".into(), on: false })]);
        assert_eq!(d.strip().as_deref(), Some("input off · idle"));

        let mut d = armed(now);
        let later = now + Duration::from_secs(400);
        d.key(&CTX, &letter(KeyCode::KeyA, "a", ModifiersState::empty()), false, later);
        assert!(d.tick(now + IDLE).is_empty() && d.armed(), "a key restarts the ten minutes");
        let geo = geo((800, 600), (0, 0), (800, 600));
        d.button(&geo, MouseButton::Left, ElementState::Pressed, (5.0, 5.0), later + Duration::from_secs(500));
        assert!(d.tick(later + Duration::from_secs(900)).is_empty() && d.armed(), "a click restarts it too");
        d.moved(&geo, 9.0, 9.0, later + Duration::from_secs(1100));
        assert!(!d.tick(later + Duration::from_secs(1100)).is_empty() || !d.armed(), "motion alone does not");
        assert_eq!(d.phase(), Phase::Off);
    }

    #[test]
    fn keys_map_to_x_keysyms_and_evdev_codes() {
        let none = ModifiersState::empty();
        let sym = |k: RawKey| keysym(&k);
        assert_eq!(sym(letter(KeyCode::KeyA, "a", none)), Some(0x61));
        assert_eq!(sym(letter(KeyCode::KeyA, "A", ModifiersState::SHIFT)), Some(0x41));
        assert_eq!(sym(raw(Some(KeyCode::Enter), Some(NamedKey::Enter), Some("\r"), none)), Some(0xff0d));
        assert_eq!(sym(raw(Some(KeyCode::F5), Some(NamedKey::F5), None, none)), Some(0xffc2));
        assert_eq!(sym(raw(Some(KeyCode::ArrowLeft), Some(NamedKey::ArrowLeft), None, none)), Some(0xff51));
        assert_eq!(sym(raw(Some(KeyCode::Lang1), Some(NamedKey::HangulMode), None, none)), Some(0xff31));
        assert_eq!(sym(raw(Some(KeyCode::ShiftRight), Some(NamedKey::Shift), None, none)), Some(0xffe2));
        assert_eq!(sym(raw(Some(KeyCode::ControlLeft), Some(NamedKey::Control), None, none)), Some(0xffe3));
        assert_eq!(sym(raw(Some(KeyCode::KeyH), None, Some("\u{314e}"), none)), Some(0x0100_314e));
        assert_eq!(sym(raw(Some(KeyCode::KeyE), None, Some("\u{e9}"), none)), Some(0xe9));
        let mut ctrl_c = raw(Some(KeyCode::KeyC), None, Some("\u{3}"), ModifiersState::CONTROL);
        ctrl_c.unshifted = Some('c');
        assert_eq!(sym(ctrl_c), Some(0x63), "a control character is the key, not the character");
        assert_eq!(sym(raw(Some(KeyCode::KeyC), None, None, ModifiersState::CONTROL)), Some(0x63));
        assert_eq!(sym(raw(Some(KeyCode::Space), None, Some(" "), none)), Some(0x20));
        assert_eq!(sym(raw(Some(KeyCode::Equal), None, None, none)), None, "a dead key sends nothing");
        assert_eq!(sym(raw(Some(KeyCode::F20), None, None, none)), None);
        assert_eq!(evdev(KeyCode::KeyA), 30);
        assert_eq!(evdev(KeyCode::Enter), 28);
        assert_eq!(evdev(KeyCode::ControlLeft), 29);
        assert_eq!(evdev(KeyCode::ArrowUp), 103);
        assert_eq!(evdev(KeyCode::Lang1), 122);
        assert_eq!(evdev(KeyCode::AudioVolumeUp), 0);
    }

    #[test]
    fn the_windows_shortcuts_and_the_chords_of_haetty_are_never_sent() {
        let now = t0();
        let ctrl_shift = ModifiersState::CONTROL | ModifiersState::SHIFT;
        let chords = [
            letter(KeyCode::KeyT, "T", ctrl_shift),
            letter(KeyCode::KeyW, "W", ctrl_shift),
            letter(KeyCode::KeyX, "X", ctrl_shift),
            raw(Some(KeyCode::Digit4), None, Some("$"), ctrl_shift),
            raw(Some(KeyCode::Tab), Some(NamedKey::Tab), None, ModifiersState::CONTROL),
            raw(Some(KeyCode::Tab), Some(NamedKey::Tab), None, ctrl_shift),
            raw(Some(KeyCode::PageUp), Some(NamedKey::PageUp), None, ModifiersState::CONTROL),
            raw(Some(KeyCode::PageDown), Some(NamedKey::PageDown), None, ModifiersState::CONTROL),
            raw(Some(KeyCode::Digit3), None, Some("3"), ModifiersState::ALT),
            raw(Some(KeyCode::Digit9), None, Some("9"), ModifiersState::ALT),
            raw(Some(KeyCode::Comma), None, Some(","), ModifiersState::CONTROL),
            raw(Some(KeyCode::Tab), Some(NamedKey::Tab), None, ModifiersState::ALT),
            raw(Some(KeyCode::F4), Some(NamedKey::F4), None, ModifiersState::ALT),
            raw(Some(KeyCode::Delete), Some(NamedKey::Delete), None, ModifiersState::CONTROL | ModifiersState::ALT),
        ];
        for c in &chords {
            let mut d = armed(now);
            let r = d.key(&CTX, c, false, now);
            assert!(r.out.is_empty() && !r.consumed, "{c:?}");
        }
        let mut d = armed(now);
        let r = d.key(&CTX, &letter(KeyCode::KeyJ, "j", ModifiersState::empty()), true, now);
        assert!(r.out.is_empty() && !r.consumed, "a key the keymap or palette claimed stays with the window");
        for plain in [
            letter(KeyCode::KeyC, "c", ModifiersState::CONTROL),
            letter(KeyCode::KeyV, "v", ModifiersState::CONTROL),
            raw(Some(KeyCode::Digit3), None, Some("3"), ModifiersState::empty()),
            raw(Some(KeyCode::Tab), Some(NamedKey::Tab), None, ModifiersState::empty()),
            raw(Some(KeyCode::Tab), Some(NamedKey::Tab), None, ModifiersState::SHIFT),
            raw(Some(KeyCode::ArrowLeft), Some(NamedKey::ArrowLeft), None, ModifiersState::ALT),
            raw(Some(KeyCode::Comma), None, Some(","), ModifiersState::empty()),
        ] {
            let mut d = armed(now);
            let r = d.key(&CTX, &plain, false, now);
            assert!(r.consumed && keys(&r.out).last().is_some_and(|k| k.2), "{plain:?}");
        }
        let win = raw(Some(KeyCode::SuperLeft), Some(NamedKey::Super), None, ModifiersState::SUPER);
        let mut on_windows = DeskInput::new("d1", true, now);
        on_windows.toggle(&CTX, now);
        on_windows.answer(&InputState::Granted, now);
        assert!(on_windows.key(&CTX, &win, false, now).out.is_empty(), "the Windows key stays with Windows");
        let r = on_windows.key(&CTX, &letter(KeyCode::KeyE, "e", ModifiersState::SUPER), false, now);
        assert!(r.out.is_empty() && !r.consumed, "Windows chords are not sent");
        let mut on_linux = armed(now);
        assert_eq!(keys(&on_linux.key(&CTX, &win, false, now).out), vec![(0xffeb, 125, true)]);
    }

    #[test]
    fn a_release_is_sent_only_for_a_key_that_was_sent() {
        let now = t0();
        let mut d = armed(now);
        let a = letter(KeyCode::KeyA, "a", ModifiersState::empty());
        let r = d.key(&CTX, &up(a.clone()), false, now);
        assert!(r.out.is_empty() && !r.consumed, "never pressed here");
        d.key(&CTX, &a, false, now);
        let mut shifted = up(letter(KeyCode::KeyA, "A", ModifiersState::SHIFT));
        shifted.unshifted = Some('a');
        let r = d.key(&CTX, &shifted, false, now);
        assert_eq!(keys(&r.out), vec![(0x61, 30, false)], "the release repeats the sent keysym");
        assert!(r.consumed);
        assert!(d.key(&CTX, &up(a), false, now).out.is_empty(), "and only once");
        let chord_key = letter(KeyCode::KeyT, "T", ModifiersState::CONTROL | ModifiersState::SHIFT);
        assert!(d.key(&CTX, &chord_key, false, now).out.is_empty());
        assert!(d.key(&CTX, &up(chord_key), false, now).out.is_empty(), "the release of a window chord is not sent");
    }

    #[test]
    fn a_held_key_is_one_press_and_one_release_because_the_display_repeats_it() {
        let now = t0();
        let mut d = armed(now);
        let mut a = letter(KeyCode::KeyA, "a", ModifiersState::empty());
        d.key(&CTX, &a, false, now);
        a.repeat = true;
        let r = d.key(&CTX, &a, false, now + Duration::from_secs(1));
        assert!(r.out.is_empty() && r.consumed, "a repeat is swallowed and sends nothing");
        let r = d.key(&CTX, &up(a), false, now);
        assert_eq!(keys(&r.out), vec![(0x61, 30, false)]);
        assert!(d.focus_lost().len() == 1, "nothing is left to release");
        let mut stray = letter(KeyCode::KeyB, "b", ModifiersState::empty());
        stray.repeat = true;
        let mut d = armed(now);
        let r = d.key(&CTX, &stray, false, now);
        assert!(r.out.is_empty() && !r.consumed, "a repeat of a key that was never sent is not sent");
    }

    #[test]
    fn a_modifier_held_since_before_the_arm_chord_is_sent_before_the_next_key() {
        let now = t0();
        let mut d = armed(now);
        let c = letter(KeyCode::KeyC, "c", ModifiersState::CONTROL);
        let r = d.key(&CTX, &c, false, now);
        assert_eq!(keys(&r.out), vec![(0xffe3, 29, true), (0x63, 46, true)]);
        let r = d.key(&CTX, &up(c.clone()), false, now);
        assert_eq!(keys(&r.out), vec![(0x63, 46, false)]);
        let mut next = letter(KeyCode::KeyV, "v", ModifiersState::CONTROL);
        let r = d.key(&CTX, &next, false, now);
        assert_eq!(keys(&r.out), vec![(0x76, 47, true)], "the synthetic Control is still down");
        let release = up(raw(Some(KeyCode::ControlRight), Some(NamedKey::Control), None, ModifiersState::empty()));
        let r = d.key(&CTX, &release, false, now);
        assert_eq!(keys(&r.out), vec![(0xffe3, 29, false)], "any Control release lets the synthetic one go");
        next.mods = ModifiersState::empty();
        let r = d.key(&CTX, &next, false, now);
        assert_eq!(keys(&r.out), vec![(0x76, 47, true)]);
    }

    #[test]
    fn a_real_modifier_press_is_sent_as_its_own_key_and_not_doubled() {
        let now = t0();
        let mut d = armed(now);
        let ctrl = raw(Some(KeyCode::ControlLeft), Some(NamedKey::Control), None, ModifiersState::CONTROL);
        assert_eq!(keys(&d.key(&CTX, &ctrl, false, now).out), vec![(0xffe3, 29, true)]);
        let r = d.key(&CTX, &letter(KeyCode::KeyC, "c", ModifiersState::CONTROL), false, now);
        assert_eq!(keys(&r.out), vec![(0x63, 46, true)]);
        assert_eq!(keys(&d.key(&CTX, &up(ctrl), false, now).out), vec![(0xffe3, 29, false)]);
    }

    #[test]
    fn committed_text_is_unicode_keysyms_down_then_up_with_no_preedit() {
        let now = t0();
        let mut d = armed(now);
        let out = d.commit("\u{d55c}a\n\u{1f600}", now);
        assert_eq!(
            keys(&out),
            vec![
                (0x0100_d55c, 0, true),
                (0x0100_d55c, 0, false),
                (0x61, 0, true),
                (0x61, 0, false),
                (0x0101_f600, 0, true),
                (0x0101_f600, 0, false)
            ]
        );
        assert_eq!(keys(&d.commit(&"x".repeat(1000), now)).len(), MAX_COMMIT * 2);
        assert!(d.focus_lost().len() == 1);
        assert!(d.commit("a", now).is_empty(), "disarmed");
        let mut off = DeskInput::new("d1", false, now);
        assert!(off.commit("a", now).is_empty());
    }

    #[test]
    fn at_most_sixty_four_keys_are_held() {
        let now = t0();
        let mut d = armed(now);
        for n in 0..70u32 {
            let mut k = raw(None, None, None, ModifiersState::empty());
            k.unshifted = char::from_u32(0x4e00 + n);
            d.key(&CTX, &k, false, now);
        }
        assert_eq!(d.keys.len(), MAX_HELD);
    }

    fn color_picture(w: u16, h: u16) -> Picture {
        let mut p = Picture::new(w, h);
        for y in 0..h {
            for x in 0..w {
                p.pixels[usize::from(y) * usize::from(w) + usize::from(x)] = (u32::from(y) << 12) | u32::from(x);
            }
        }
        p
    }

    #[test]
    fn the_pointer_lands_on_the_pixel_the_scaler_drew_there() {
        let bg = Rgb { r: 1, g: 2, b: 3 };
        for (pw, ph) in [
            (1536u32, 864u32),
            (1200, 700),
            (1000, 1000),
            (900, 500),
            (2000, 1200),
            (3072, 1728),
            (1537, 865),
            (700, 400),
        ] {
            let pic = color_picture(1536, 864);
            let at = (7, 11);
            let g = geo((pw, ph), at, (1536, 864));
            let s = Scaler::new(1536, 864, pw, ph).unwrap();
            let mut c = Canvas::new(pw + 20, ph + 30);
            s.paint(&mut c, &pic, at, bg, (0, pw), (0, ph));
            let exact = s.box_size() == 1;
            let (mut inside, mut border) = (0u32, 0u32);
            for wy in 0..ph + 30 {
                for wx in 0..pw + 20 {
                    let found = g.locate(f64::from(wx) + 0.5, f64::from(wy) + 0.5);
                    let (lx, ly) = (i64::from(wx) - 7, i64::from(wy) - 11);
                    let in_rect = lx >= 0 && ly >= 0 && lx < i64::from(pw) && ly < i64::from(ph);
                    let painted = c.get(wx as i32, wy as i32);
                    match found {
                        Some((x, y)) => {
                            inside += 1;
                            assert!(in_rect && x < 1536 && y < 864);
                            if exact {
                                assert_eq!(painted, (u32::from(y) << 12) | u32::from(x), "{pw}x{ph} at {wx},{wy}");
                            }
                        }
                        None => {
                            border += 1;
                            if in_rect {
                                assert_eq!(painted, pack(bg), "{pw}x{ph} at {wx},{wy}: the margin is background");
                            }
                        }
                    }
                }
            }
            assert!(inside > 0 && border > 0, "{pw}x{ph}");
        }
    }

    #[test]
    fn the_corners_map_to_the_corners_of_the_remote_screen_and_the_margin_to_nothing() {
        let g = geo((1200, 800), (100, 50), (1536, 864));
        let (ox, oy, dw, dh) = g.area;
        assert_eq!((dw, dh), (1200, 675));
        assert_eq!((ox, oy), (0, 62));
        assert_eq!(g.locate(100.0, 50.0 + 62.0), Some((0, 0)));
        assert_eq!(g.locate(100.0 + 1199.9, 50.0 + 62.0 + 674.9), Some((1534, 862)));
        assert_eq!(g.locate(100.0 + 600.0, 50.0 + 62.0 + 337.0), Some((768, 431)));
        assert_eq!(g.locate(100.0, 50.0 + 61.9), None, "the letterbox above");
        assert_eq!(g.locate(100.0, 50.0 + 62.0 + 675.0), None, "the letterbox below");
        assert_eq!(g.locate(99.9, 150.0), None);
        assert_eq!(g.locate(1300.0, 150.0), None);
        assert_eq!(g.locate(-5.0, -5.0), None);
        assert_eq!(g.locate(f64::NAN, 200.0), None);
        assert_eq!(g.locate(200.0, f64::INFINITY), None);
        for scale in [1.0, 1.25, 1.5, 2.0] {
            let pane = ((1536.0 * scale) as u32, (864.0 * scale) as u32);
            let g = geo(pane, (0, 0), (1536, 864));
            let last = g.locate(f64::from(pane.0) - 0.5, f64::from(pane.1) - 0.5).unwrap();
            assert_eq!((g.locate(0.5, 0.5), last), (Some((0, 0)), (1535, 863)), "scale {scale}");
            let mid = g.locate(f64::from(pane.0) / 2.0, f64::from(pane.1) / 2.0).unwrap();
            assert!(mid.0.abs_diff(768) <= 1 && mid.1.abs_diff(432) <= 1, "scale {scale}: {mid:?}");
        }
    }

    #[test]
    fn pointer_motion_is_coalesced_to_the_latest_position_125_times_a_second() {
        let now = t0();
        let g = geo((1536, 864), (0, 0), (1536, 864));
        let mut d = armed(now);
        let first = d.moved(&g, 10.5, 10.5, now);
        assert_eq!(first, vec![Out::Pointer(Pointer { desk: "d1".into(), x: 10, y: 10, w: 1536, h: 864 })]);
        assert!(d.moved(&g, 20.5, 20.5, now + Duration::from_millis(2)).is_empty());
        assert!(d.moved(&g, 30.5, 30.5, now + Duration::from_millis(4)).is_empty());
        assert!(d.tick(now + Duration::from_millis(7)).is_empty());
        let out = d.tick(now + Duration::from_millis(8));
        assert_eq!(out, vec![Out::Pointer(Pointer { desk: "d1".into(), x: 30, y: 30, w: 1536, h: 864 })]);
        assert!(d.tick(now + Duration::from_millis(30)).is_empty(), "nothing pending");
        assert!(d.moved(&g, 30.7, 30.7, now + Duration::from_millis(40)).is_empty(), "the same pixel is not repeated");
        let out = d.moved(&g, 1536.0, 10.0, now + Duration::from_millis(50));
        assert!(out.is_empty(), "outside the picture nothing is sent and nothing is clamped");
        assert!(d.tick(now + Duration::from_millis(70)).is_empty());
        let off = DeskInput::new("d1", false, now);
        assert!(off.pending.is_none());
        let mut off = off;
        assert!(off.moved(&g, 5.0, 5.0, now).is_empty(), "disarmed");
    }

    #[test]
    fn a_click_moves_the_pointer_first_and_a_press_in_the_margin_is_ignored() {
        let now = t0();
        let g = geo((1200, 800), (0, 0), (1536, 864));
        let mut d = armed(now);
        let out = d.button(&g, MouseButton::Left, ElementState::Pressed, (600.0, 400.0), now);
        assert_eq!(out.len(), 2);
        assert!(matches!(out[0], Out::Pointer(_)));
        assert_eq!(out[1], Out::Button(Button { desk: "d1".into(), button: 1, down: true }));
        assert!(d.button(&g, MouseButton::Left, ElementState::Pressed, (600.0, 400.0), now).is_empty());
        let out = d.button(&g, MouseButton::Left, ElementState::Released, (5000.0, 5000.0), now);
        assert_eq!(out, vec![Out::Button(Button { desk: "d1".into(), button: 1, down: false })]);
        assert!(d.button(&g, MouseButton::Left, ElementState::Released, (1.0, 1.0), now).is_empty());
        assert!(d.button(&g, MouseButton::Right, ElementState::Pressed, (600.0, 10.0), now).is_empty(), "margin");
        assert!(d.button(&g, MouseButton::Right, ElementState::Released, (600.0, 10.0), now).is_empty());
        assert!(d.button(&g, MouseButton::Other(7), ElementState::Pressed, (600.0, 400.0), now).is_empty());
        for (b, n) in
            [(MouseButton::Middle, 2), (MouseButton::Right, 3), (MouseButton::Back, 8), (MouseButton::Forward, 9)]
        {
            let out = d.button(&g, b, ElementState::Pressed, (600.0, 400.0), now);
            assert_eq!(out.last(), Some(&Out::Button(Button { desk: "d1".into(), button: n, down: true })));
        }
        let out = d.focus_lost();
        assert_eq!(out.len(), 5, "four buttons and the disarm");
    }

    #[test]
    fn the_wheel_is_in_120ths_of_a_notch_positive_up_and_right() {
        let now = t0();
        let g = geo((1536, 864), (0, 0), (1536, 864));
        let mut d = armed(now);
        let c = (100.0, 100.0);
        let wheel = |out: &[Out]| match out.last() {
            Some(Out::Wheel(w)) => Some((w.dx, w.dy)),
            _ => None,
        };
        assert_eq!(wheel(&d.wheel(&g, Scroll::Lines(0.0, 1.0), c, now)), Some((0, 120)));
        assert_eq!(wheel(&d.wheel(&g, Scroll::Lines(0.0, -2.0), c, now)), Some((0, -240)));
        assert_eq!(
            wheel(&d.wheel(&g, Scroll::Lines(1.0, 0.0), c, now)),
            Some((-120, 0)),
            "winit right is Windows left"
        );
        assert_eq!(wheel(&d.wheel(&g, Scroll::Lines(0.0, 1000.0), c, now)), Some((0, MAX_WHEEL)));
        assert_eq!(wheel(&d.wheel(&g, Scroll::Pixels(0.0, 20.0), c, now)), Some((0, 60)));
        assert_eq!(wheel(&d.wheel(&g, Scroll::Pixels(0.0, 0.1), c, now)), None, "less than a unit waits");
        assert!(d.wheel(&g, Scroll::Lines(0.0, f32::NAN), c, now).is_empty());
        assert!(d.wheel(&g, Scroll::Lines(0.0, 1.0), (1700.0, 100.0), now).is_empty(), "outside the picture");
        let mut off = DeskInput::new("d1", false, now);
        assert!(off.wheel(&g, Scroll::Lines(0.0, 1.0), c, now).is_empty());
    }

    #[test]
    fn only_this_file_builds_desktop_input_payloads() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut stack = vec![dir];
        let mut seen = 0;
        while let Some(d) = stack.pop() {
            for e in std::fs::read_dir(&d).unwrap().flatten() {
                let p = e.path();
                if p.is_dir() {
                    stack.push(p);
                } else if p.extension().is_some_and(|x| x == "rs") && p.file_name().is_some_and(|n| n != "deskinput.rs")
                {
                    let text = std::fs::read_to_string(&p).unwrap();
                    seen += 1;
                    assert!(!text.contains("desktop::input"), "{} names the desktop input payloads", p.display());
                }
            }
        }
        assert!(seen > 50);
    }

    #[test]
    fn the_wake_times_are_the_idle_end_and_the_next_pointer_slot() {
        let now = t0();
        let g = geo((1536, 864), (0, 0), (1536, 864));
        let mut d = DeskInput::new("d1", false, now);
        assert_eq!((d.idle_at(), d.flush_at(), d.asked()), (None, None, false));
        d.toggle(&CTX, now);
        d.answer(&InputState::Granted, now);
        assert_eq!((d.idle_at(), d.asked()), (Some(now + IDLE), true));
        d.moved(&g, 5.5, 5.5, now);
        d.moved(&g, 9.5, 9.5, now + Duration::from_millis(2));
        assert_eq!(d.flush_at(), Some(now + MOVE_INTERVAL));
        d.tick(now + MOVE_INTERVAL);
        assert_eq!(d.flush_at(), None);
    }

    #[test]
    fn every_payload_becomes_its_own_wire_message() {
        let now = t0();
        let mut d = armed(now);
        let g = geo((1536, 864), (0, 0), (1536, 864));
        let mut outs = d.key(&CTX, &letter(KeyCode::KeyA, "a", ModifiersState::empty()), false, now).out;
        outs.extend(d.button(&g, MouseButton::Left, ElementState::Pressed, (10.0, 10.0), now));
        outs.extend(d.wheel(&g, Scroll::Lines(0.0, 1.0), (10.0, 10.0), now));
        outs.extend(d.focus_lost());
        let names: Vec<&str> = outs
            .into_iter()
            .map(|o| match o.message() {
                ClientMsg::DesktopInput(_) => "input",
                ClientMsg::DesktopKey(_) => "key",
                ClientMsg::DesktopPointer(_) => "pointer",
                ClientMsg::DesktopButton(_) => "button",
                ClientMsg::DesktopWheel(_) => "wheel",
                _ => "other",
            })
            .collect();
        assert_eq!(names, ["key", "pointer", "button", "wheel", "key", "button", "input"]);
    }

    #[test]
    fn debug_of_the_state_never_prints_what_is_held() {
        let now = t0();
        let mut d = armed(now);
        d.key(&CTX, &letter(KeyCode::KeyQ, "q", ModifiersState::empty()), false, now);
        let shown = format!("{d:?}");
        assert!(!shown.contains("113") && !shown.contains("0x71") && !shown.contains('q'), "{shown}");
    }
}
