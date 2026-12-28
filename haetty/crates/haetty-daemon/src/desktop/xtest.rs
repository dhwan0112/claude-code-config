use std::io;

use x11rb::connection::Connection;
use x11rb::protocol::xkb::{ConnectionExt as _, EventType, KeySymMap, KeyType, MapPart, SelectEventsAux, ID};
use x11rb::protocol::xproto::{
    ConnectionExt as _, ModMask, BUTTON_PRESS_EVENT, BUTTON_RELEASE_EVENT, KEY_PRESS_EVENT, KEY_RELEASE_EVENT,
    MOTION_NOTIFY_EVENT,
};
use x11rb::protocol::xtest::ConnectionExt as _;
use x11rb::protocol::Event;
use x11rb::rust_connection::RustConnection;

use super::input::Inject;

const SHIFT_L: u32 = 0xffe1;
const SHIFT_R: u32 = 0xffe2;
const MAX_NOTCHES: i32 = 16;

fn err<E: std::fmt::Display>(e: E) -> io::Error {
    io::Error::other(e.to_string())
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct XkbKey {
    info: u8,
    groups: Vec<Vec<(u32, Option<bool>)>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct XkbMap {
    first: u8,
    keys: Vec<XkbKey>,
}

fn level_needs_shift(t: &KeyType, level: u8) -> Option<bool> {
    if level == 0 {
        return Some(false);
    }
    let shift = u16::from(ModMask::SHIFT);
    t.map.iter().any(|e| e.active && e.level == level && u16::from(e.mods_mask) == shift).then_some(true)
}

fn xkb_keys(types: &[KeyType], syms: &[KeySymMap]) -> Vec<XkbKey> {
    syms.iter()
        .map(|k| {
            let width = usize::from(k.width);
            let n = usize::from(k.group_info & 0x0f).min(4);
            let groups = (0..n)
                .map(|g| {
                    let t = types.get(usize::from(k.kt_index[g]));
                    (0..width)
                        .map(|l| {
                            let sym = k.syms.get(g * width + l).copied().unwrap_or(0);
                            let shift = t.and_then(|t| {
                                let level = u8::try_from(l).ok()?;
                                (level < t.num_levels).then(|| level_needs_shift(t, level)).flatten()
                            });
                            (sym, shift)
                        })
                        .collect()
                })
                .collect();
            XkbKey { info: k.group_info, groups }
        })
        .collect()
}

fn effective_group(info: u8, group: u8) -> Option<usize> {
    let n = info & 0x0f;
    if n == 0 {
        return None;
    }
    let g = if group < n {
        group
    } else {
        match info & 0xc0 {
            0x40 => n - 1,
            0x80 => Some((info >> 4) & 0x03).filter(|r| *r < n).unwrap_or(0),
            _ => group % n,
        }
    };
    Some(usize::from(g))
}

impl XkbMap {
    fn key(&self, keycode: u8) -> Option<&XkbKey> {
        self.keys.get(usize::from(keycode.checked_sub(self.first)?))
    }

    fn on(&self, keycode: u8, group: u8, keysym: u32) -> Option<bool> {
        let k = self.key(keycode)?;
        let levels = k.groups.get(effective_group(k.info, group)?)?;
        let plain = levels.iter().find(|(s, shift)| *s == keysym && *shift == Some(false));
        let any = plain.or_else(|| levels.iter().find(|(s, shift)| *s == keysym && shift.is_some()));
        any.and_then(|(_, shift)| *shift)
    }

    fn lookup(&self, group: u8, keysym: u32, physical: Option<u8>) -> Option<(u8, bool)> {
        if let Some(kc) = physical {
            if let Some(shift) = self.on(kc, group, keysym) {
                return Some((kc, shift));
            }
        }
        let codes = || (0..self.keys.len()).filter_map(|i| u8::try_from(i).ok()?.checked_add(self.first));
        codes()
            .find(|kc| self.on(*kc, group, keysym) == Some(false))
            .map(|kc| (kc, false))
            .or_else(|| codes().find(|kc| self.on(*kc, group, keysym) == Some(true)).map(|kc| (kc, true)))
    }
}

struct Pressed {
    keysym: u32,
    code: u16,
    keycode: u8,
    temp_shift: bool,
    spare: bool,
}

pub(crate) struct Xtest {
    conn: RustConnection,
    root: u32,
    size: (u16, u16),
    min: u8,
    max: u8,
    per: usize,
    syms: Vec<u32>,
    xkb: Option<XkbMap>,
    pressed: Vec<Pressed>,
    temp_shift: bool,
    rest: (i32, i32),
}

impl Xtest {
    pub(crate) fn open(display: Option<&str>) -> io::Result<Xtest> {
        let name = super::x11::choose_display(display)?;
        let (conn, num) = RustConnection::connect(Some(&name)).map_err(err)?;
        let (root, size, min, max) = {
            let setup = conn.setup();
            let screen = setup.roots.get(num).ok_or_else(|| err("no screen"))?;
            (screen.root, (screen.width_in_pixels, screen.height_in_pixels), setup.min_keycode, setup.max_keycode)
        };
        conn.xtest_get_version(2, 2).map_err(err)?.reply().map_err(err)?;
        let with_xkb = conn.xkb_use_extension(1, 0).ok().and_then(|c| c.reply().ok()).is_some_and(|r| r.supported);
        if with_xkb {
            let parts = MapPart::KEY_TYPES | MapPart::KEY_SYMS;
            let events = EventType::NEW_KEYBOARD_NOTIFY | EventType::MAP_NOTIFY;
            conn.xkb_select_events(
                ID::USE_CORE_KBD.into(),
                EventType::from(0u16),
                events,
                parts,
                parts,
                &SelectEventsAux::new(),
            )
            .map_err(err)?;
        }
        let mut x = Xtest {
            conn,
            root,
            size,
            min,
            max,
            per: 0,
            syms: Vec::new(),
            xkb: with_xkb.then(|| XkbMap { first: 0, keys: Vec::new() }),
            pressed: Vec::new(),
            temp_shift: false,
            rest: (0, 0),
        };
        x.reload()?;
        Ok(x)
    }

    fn reload(&mut self) -> io::Result<()> {
        let count = self.max - self.min + 1;
        let reply = self.conn.get_keyboard_mapping(self.min, count).map_err(err)?.reply().map_err(err)?;
        self.per = usize::from(reply.keysyms_per_keycode);
        self.syms = reply.keysyms;
        if self.xkb.is_some() {
            self.xkb = Some(self.read_xkb()?);
        }
        Ok(())
    }

    fn read_xkb(&self) -> io::Result<XkbMap> {
        let parts = MapPart::KEY_TYPES | MapPart::KEY_SYMS;
        let none = MapPart::from(0u16);
        let r = self
            .conn
            .xkb_get_map(ID::USE_CORE_KBD.into(), parts, none, 0, 0, 0, 0, 0, 0, 0, 0, 0u16.into(), 0, 0, 0, 0, 0, 0)
            .map_err(err)?
            .reply()
            .map_err(err)?;
        let types = r.map.types_rtrn.unwrap_or_default();
        let syms = r.map.syms_rtrn.unwrap_or_default();
        Ok(XkbMap { first: r.first_key_sym, keys: xkb_keys(&types, &syms) })
    }

    fn group(&self) -> io::Result<u8> {
        if self.xkb.is_none() {
            return Ok(0);
        }
        let r = self.conn.xkb_get_state(ID::USE_CORE_KBD.into()).map_err(err)?.reply().map_err(err)?;
        Ok(u8::from(r.group))
    }

    fn sync_map(&mut self) -> io::Result<()> {
        let mut changed = false;
        while let Some(ev) = self.conn.poll_for_event().map_err(err)? {
            changed |= matches!(ev, Event::MappingNotify(_) | Event::XkbMapNotify(_) | Event::XkbNewKeyboardNotify(_));
        }
        if changed {
            self.reload()?;
        }
        Ok(())
    }

    fn at(&self, keycode: u8, col: usize) -> u32 {
        if keycode < self.min || keycode > self.max || col >= self.per {
            return 0;
        }
        self.syms.get(usize::from(keycode - self.min) * self.per + col).copied().unwrap_or(0)
    }

    fn lookup(&self, keysym: u32, code: u16, group: u8) -> Option<(u8, bool)> {
        let physical = u8::try_from(code.saturating_add(8)).ok().filter(|_| code != 0);
        if let Some(map) = &self.xkb {
            return map.lookup(group, keysym, physical);
        }
        if let Some(kc) = physical {
            if self.at(kc, 0) == keysym {
                return Some((kc, false));
            }
            if self.at(kc, 1) == keysym {
                return Some((kc, true));
            }
        }
        (self.min..=self.max)
            .find(|kc| self.at(*kc, 0) == keysym)
            .map(|kc| (kc, false))
            .or_else(|| (self.min..=self.max).find(|kc| self.at(*kc, 1) == keysym).map(|kc| (kc, true)))
    }

    fn spare(&self) -> Option<u8> {
        (self.min..=self.max).rev().find(|kc| {
            !self.pressed.iter().any(|p| p.keycode == *kc) && (0..self.per).all(|col| self.at(*kc, col) == 0)
        })
    }

    fn bind(&mut self, keycode: u8, keysym: u32) -> io::Result<()> {
        let row = vec![keysym; self.per];
        self.conn.change_keyboard_mapping(1, keycode, self.per as u8, &row).map_err(err)?;
        let at = usize::from(keycode - self.min) * self.per;
        if let Some(cells) = self.syms.get_mut(at..at + self.per) {
            cells.fill(keysym);
        }
        Ok(())
    }

    fn fake(&self, kind: u8, detail: u8, x: i16, y: i16) -> io::Result<()> {
        self.conn.xtest_fake_input(kind, detail, 0, self.root, x, y, 0).map_err(err)?;
        Ok(())
    }

    fn shift_held(&self) -> bool {
        self.pressed.iter().any(|p| p.keysym == SHIFT_L || p.keysym == SHIFT_R)
    }

    fn press(&mut self, keysym: u32, code: u16) -> io::Result<bool> {
        if let Some(p) = self.pressed.iter().find(|p| p.keysym == keysym && p.code == code) {
            self.fake(KEY_PRESS_EVENT, p.keycode, 0, 0)?;
            return Ok(true);
        }
        let group = self.group()?;
        let (keycode, shift, spare) = match self.lookup(keysym, code, group) {
            Some((kc, shift)) => (kc, shift, false),
            None => match self.spare() {
                Some(kc) => {
                    self.bind(kc, keysym)?;
                    (kc, false, true)
                }
                None => return Ok(false),
            },
        };
        let mut temp = false;
        if shift && !self.shift_held() && !self.temp_shift {
            if let Some((sk, _)) = self.lookup(SHIFT_L, 0, group) {
                self.fake(KEY_PRESS_EVENT, sk, 0, 0)?;
                self.temp_shift = true;
                temp = true;
            }
        } else if shift && self.temp_shift {
            temp = true;
        }
        self.fake(KEY_PRESS_EVENT, keycode, 0, 0)?;
        self.pressed.push(Pressed { keysym, code, keycode, temp_shift: temp, spare });
        Ok(true)
    }

    fn release(&mut self, keysym: u32, code: u16) -> io::Result<bool> {
        let Some(i) = self.pressed.iter().position(|p| p.keysym == keysym && p.code == code) else {
            return Ok(false);
        };
        let p = self.pressed.remove(i);
        self.fake(KEY_RELEASE_EVENT, p.keycode, 0, 0)?;
        if p.temp_shift && self.temp_shift && !self.pressed.iter().any(|q| q.temp_shift) {
            let group = self.group()?;
            if let Some((sk, _)) = self.lookup(SHIFT_L, 0, group) {
                self.fake(KEY_RELEASE_EVENT, sk, 0, 0)?;
            }
            self.temp_shift = false;
        }
        if p.spare {
            self.bind(p.keycode, 0)?;
        }
        Ok(true)
    }

    fn click(&self, button: u8) -> io::Result<()> {
        self.fake(BUTTON_PRESS_EVENT, button, 0, 0)?;
        self.fake(BUTTON_RELEASE_EVENT, button, 0, 0)
    }
}

pub(crate) struct Display {
    target: Option<String>,
    x: Option<Xtest>,
}

impl Display {
    pub(crate) fn new(target: Option<String>) -> Display {
        Display { target, x: None }
    }

    fn open(&mut self) -> io::Result<&mut Xtest> {
        if self.x.is_none() {
            self.x = Some(Xtest::open(self.target.as_deref())?);
        }
        self.x.as_mut().ok_or_else(|| err("no display"))
    }

    fn run<R>(&mut self, f: impl FnOnce(&mut Xtest) -> io::Result<R>) -> io::Result<R> {
        let out = f(self.open()?);
        if out.is_err() {
            self.x = None;
        }
        out
    }
}

impl Inject for Display {
    fn ready(&mut self) -> io::Result<()> {
        self.open().map(|_| ())
    }

    fn key(&mut self, keysym: u32, code: u16, down: bool) -> io::Result<bool> {
        self.run(|x| x.key(keysym, code, down))
    }

    fn motion(&mut self, x: u16, y: u16) -> io::Result<()> {
        self.run(|d| d.motion(x, y))
    }

    fn button(&mut self, button: u8, down: bool) -> io::Result<()> {
        self.run(|d| d.button(button, down))
    }

    fn wheel(&mut self, dx: i16, dy: i16) -> io::Result<()> {
        self.run(|d| d.wheel(dx, dy))
    }

    fn screen(&self) -> (u16, u16) {
        self.x.as_ref().map_or((0, 0), |x| x.screen())
    }
}

impl Inject for Xtest {
    fn ready(&mut self) -> io::Result<()> {
        Ok(())
    }

    fn key(&mut self, keysym: u32, code: u16, down: bool) -> io::Result<bool> {
        self.sync_map()?;
        let done = if down { self.press(keysym, code)? } else { self.release(keysym, code)? };
        self.conn.flush().map_err(err)?;
        Ok(done)
    }

    fn motion(&mut self, x: u16, y: u16) -> io::Result<()> {
        let (x, y) = (i16::try_from(x).map_err(err)?, i16::try_from(y).map_err(err)?);
        self.fake(MOTION_NOTIFY_EVENT, 0, x, y)?;
        self.conn.flush().map_err(err)
    }

    fn button(&mut self, button: u8, down: bool) -> io::Result<()> {
        self.fake(if down { BUTTON_PRESS_EVENT } else { BUTTON_RELEASE_EVENT }, button, 0, 0)?;
        self.conn.flush().map_err(err)
    }

    fn wheel(&mut self, dx: i16, dy: i16) -> io::Result<()> {
        self.rest.0 += i32::from(dx);
        self.rest.1 += i32::from(dy);
        let notch = i32::from(haetty_desktop::input::NOTCH);
        let (nx, ny) = (
            (self.rest.0 / notch).clamp(-MAX_NOTCHES, MAX_NOTCHES),
            (self.rest.1 / notch).clamp(-MAX_NOTCHES, MAX_NOTCHES),
        );
        self.rest = (self.rest.0 - nx * notch, self.rest.1 - ny * notch);
        for _ in 0..ny.abs() {
            self.click(if ny > 0 { 4 } else { 5 })?;
        }
        for _ in 0..nx.abs() {
            self.click(if nx > 0 { 7 } else { 6 })?;
        }
        self.conn.flush().map_err(err)
    }

    fn screen(&self) -> (u16, u16) {
        self.size
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::desktop::input::{Ctx, Gate, Hold, Msg, Verdict};
    use crate::desktop::testx::{Client, Seen, Server};
    use haetty_desktop::input::{Arm, Button, Key, Pointer, Wheel};
    use haetty_proto::wire::Role;
    use std::process::Command;
    use std::time::{Duration, Instant};

    fn rig() -> Option<(Server, Client, Xtest)> {
        let server = Server::start("800x600x24");
        if server.is_none() {
            eprintln!("skipped: Xvfb is not installed");
        }
        let server = server?;
        let client = Client::new(&server.display);
        let x = Xtest::open(Some(&server.display)).expect("xtest");
        client.seen(0);
        Some((server, client, x))
    }

    fn key_pair(x: &mut Xtest, keysym: u32, code: u16) {
        assert!(x.key(keysym, code, true).expect("press"));
        assert!(x.key(keysym, code, false).expect("release"));
    }

    #[test]
    fn a_letter_goes_to_its_physical_key_and_a_shifted_letter_holds_shift_around_it() {
        let Some((_server, c, mut x)) = rig() else { return };
        let a = c.keycode_of(0x61);
        assert_eq!(a, 38, "evdev 30 plus 8");
        key_pair(&mut x, 0x61, 30);
        assert_eq!(
            c.seen(2),
            vec![Seen::Key { keycode: a, down: true, state: 0 }, Seen::Key { keycode: a, down: false, state: 0 }]
        );
        let shift = c.keycode_of(0xffe1);
        key_pair(&mut x, 0x41, 30);
        assert_eq!(
            c.seen(4),
            vec![
                Seen::Key { keycode: shift, down: true, state: 0 },
                Seen::Key { keycode: a, down: true, state: 1 },
                Seen::Key { keycode: a, down: false, state: 1 },
                Seen::Key { keycode: shift, down: false, state: 1 },
            ]
        );
        assert_eq!(c.down(), 0);
        key_pair(&mut x, 0x41, 0);
        assert_eq!(c.seen(4).len(), 4, "found by keysym when the physical code is unknown");
        key_pair(&mut x, 0x21, 2);
        let seen = c.seen(4);
        assert_eq!(seen[1], Seen::Key { keycode: 10, down: true, state: 1 }, "exclamation mark is shift plus 1");
        assert_eq!(c.down(), 0);
    }

    #[test]
    fn a_shift_the_person_holds_is_theirs_and_is_not_pressed_twice() {
        let Some((_server, c, mut x)) = rig() else { return };
        let shift = c.keycode_of(0xffe1);
        assert!(x.key(0xffe1, 42, true).expect("shift"));
        assert!(x.key(0x41, 30, true).expect("A"));
        assert!(x.key(0x41, 30, false).expect("A up"));
        assert!(x.key(0xffe1, 42, false).expect("shift up"));
        assert_eq!(
            c.seen(4),
            vec![
                Seen::Key { keycode: shift, down: true, state: 0 },
                Seen::Key { keycode: 38, down: true, state: 1 },
                Seen::Key { keycode: 38, down: false, state: 1 },
                Seen::Key { keycode: shift, down: false, state: 1 },
            ]
        );
    }

    #[test]
    fn a_modifier_chord_presses_the_modifier_then_the_key() {
        let Some((_server, c, mut x)) = rig() else { return };
        assert!(x.key(0xffe3, 29, true).expect("ctrl"));
        key_pair(&mut x, 0x63, 46);
        assert!(x.key(0xffe3, 29, false).expect("ctrl up"));
        let seen = c.seen(4);
        assert_eq!(seen[0], Seen::Key { keycode: 37, down: true, state: 0 });
        assert_eq!(seen[1], Seen::Key { keycode: 54, down: true, state: 4 });
        assert_eq!(seen[2], Seen::Key { keycode: 54, down: false, state: 4 });
        assert_eq!(seen[3], Seen::Key { keycode: 37, down: false, state: 4 });
        assert_eq!(c.down(), 0);
    }

    #[test]
    fn a_key_the_layout_lacks_borrows_a_spare_keycode_and_gives_it_back() {
        let Some((_server, c, mut x)) = rig() else { return };
        let hangul = 0x0100_d55c;
        assert!(x.key(hangul, 0, true).expect("press"));
        let seen = c.collect(2, true);
        let Some(Seen::Key { keycode, down: true, .. }) = seen.iter().find(|s| matches!(s, Seen::Key { .. })).cloned()
        else {
            panic!("no key press in {seen:?}");
        };
        assert!(seen.contains(&Seen::Mapping), "clients are told about the new binding");
        assert_eq!(c.keysym(keycode, 0), hangul, "while it is down the keycode means the syllable");
        assert!(x.key(hangul, 0, false).expect("release"));
        let seen = c.seen(2);
        assert!(seen.contains(&Seen::Key { keycode, down: false, state: 0 }));
        c.expect_keysym(keycode, 0);
        assert_eq!(c.down(), 0);
        let again = 0x0101_f600;
        key_pair(&mut x, again, 0);
        let seen = c.seen(2);
        assert!(seen.iter().any(|s| matches!(s, Seen::Key { down: true, .. })));
        c.expect_keysym(keycode, 0);
    }

    #[test]
    fn a_wheel_notch_is_one_press_and_a_release_and_small_steps_add_up() {
        let Some((_server, c, mut x)) = rig() else { return };
        x.wheel(0, 120).expect("up");
        assert_eq!(c.seen(2), vec![Seen::Button { button: 4, down: true }, Seen::Button { button: 4, down: false }]);
        x.wheel(0, -240).expect("down twice");
        assert_eq!(c.seen(4).iter().filter(|s| matches!(s, Seen::Button { button: 5, down: true })).count(), 2);
        x.wheel(120, 0).expect("right");
        assert_eq!(c.seen(2)[0], Seen::Button { button: 7, down: true });
        x.wheel(-120, 0).expect("left");
        assert_eq!(c.seen(2)[0], Seen::Button { button: 6, down: true });
        x.wheel(0, 60).expect("half");
        assert!(c.seen(0).is_empty(), "half a notch waits");
        x.wheel(0, 60).expect("other half");
        assert_eq!(c.seen(2)[0], Seen::Button { button: 4, down: true });
    }

    #[test]
    fn buttons_and_pointer_positions_arrive_exactly() {
        let Some((_server, c, mut x)) = rig() else { return };
        assert_eq!(x.screen(), (800, 600));
        for (px, py) in [(0u16, 0u16), (799, 599), (0, 599), (799, 0), (400, 300), (1, 1)] {
            x.motion(px, py).expect("motion");
            c.expect_pointer((px as i16, py as i16));
        }
        for b in [1u8, 2, 3, 8, 9] {
            x.button(b, true).expect("down");
            x.button(b, false).expect("up");
        }
        let seen = c.seen(10);
        for (i, b) in [1u8, 2, 3, 8, 9].into_iter().enumerate() {
            assert_eq!(seen[2 * i], Seen::Button { button: b, down: true });
            assert_eq!(seen[2 * i + 1], Seen::Button { button: b, down: false });
        }
    }

    fn arm(g: &mut Gate<Xtest>, on: bool) -> Verdict {
        let none = || -> Option<Hold> { None };
        let ctx = Ctx { client: 1, role: Role::Control, setting_on: true, hold: &none, now: Instant::now() };
        g.handle(&ctx, &Msg::Arm(Arm { desk: "d".into(), on }))
    }

    fn send(g: &mut Gate<Xtest>, msg: Msg) -> Verdict {
        let none = || -> Option<Hold> { None };
        let ctx = Ctx { client: 1, role: Role::Control, setting_on: true, hold: &none, now: Instant::now() };
        g.handle(&ctx, &msg)
    }

    #[test]
    fn through_the_gate_a_disarm_leaves_nothing_down_and_a_stale_size_moves_nothing() {
        let Some((_server, c, x)) = rig() else { return };
        let mut g = Gate::new(x);
        assert_eq!(arm(&mut g, true), Verdict::Granted);
        let key = |keysym, code, down| Msg::Key(Key { desk: "d".into(), keysym, code, down });
        assert_eq!(send(&mut g, key(0xffe3, 29, true)), Verdict::Done);
        assert_eq!(send(&mut g, key(0x61, 30, true)), Verdict::Done);
        assert_eq!(send(&mut g, key(0x0100_d55c, 0, true)), Verdict::Done);
        assert_eq!(send(&mut g, Msg::Button(Button { desk: "d".into(), button: 1, down: true })), Verdict::Done);
        c.seen(4);
        assert!(c.down() >= 3);
        assert_eq!(arm(&mut g, false), Verdict::Done);
        c.seen(1);
        assert_eq!(c.down(), 0, "every key is up");
        assert_eq!(arm(&mut g, true), Verdict::Granted);
        send(&mut g, Msg::Pointer(Pointer { desk: "d".into(), x: 10, y: 10, w: 800, h: 600 }));
        c.expect_pointer((10, 10));
        let v = send(&mut g, Msg::Pointer(Pointer { desk: "d".into(), x: 500, y: 500, w: 1536, h: 864 }));
        assert_eq!(v, Verdict::Dropped);
        std::thread::sleep(Duration::from_millis(200));
        assert_eq!(c.pointer(), (10, 10), "a position for another picture size moves nothing");
        assert_eq!(send(&mut g, Msg::Wheel(Wheel { desk: "d".into(), dx: 0, dy: 120 })), Verdict::Done);
        assert_eq!(c.seen(2).len(), 2);
    }

    fn kt(levels: u8, entries: &[(u16, u8)]) -> KeyType {
        KeyType {
            mods_mask: ModMask::from(0u16),
            mods_mods: ModMask::from(0u16),
            mods_vmods: 0u16.into(),
            num_levels: levels,
            has_preserve: false,
            map: entries
                .iter()
                .map(|(mask, level)| x11rb::protocol::xkb::KTMapEntry {
                    active: true,
                    mods_mask: ModMask::from(*mask),
                    level: *level,
                    mods_mods: ModMask::from(*mask),
                    mods_vmods: 0u16.into(),
                })
                .collect(),
            preserve: Vec::new(),
        }
    }

    fn ksm(types: [u8; 4], info: u8, width: u8, syms: &[u32]) -> KeySymMap {
        KeySymMap { kt_index: types, group_info: info, width, syms: syms.to_vec() }
    }

    fn us_ru() -> XkbMap {
        let types = [kt(1, &[]), kt(2, &[(1, 1)]), kt(4, &[(1, 1), (0x80, 2), (0x81, 3)])];
        let syms = [
            ksm([1, 1, 0, 0], 2, 2, &[0x71, 0x51, 0x6ca, 0x6ea]),
            ksm([0, 0, 0, 0], 1, 1, &[0xffe1]),
            ksm([2, 0, 0, 0], 1, 4, &[0x65, 0x45, 0x20ac, 0]),
            ksm([1, 0, 0, 0], 0x41, 2, &[0x31, 0x21]),
        ];
        XkbMap { first: 24, keys: xkb_keys(&types, &syms) }
    }

    #[test]
    fn the_xkb_lookup_reads_the_current_group_and_never_its_first_by_mistake() {
        let m = us_ru();
        assert_eq!(m.lookup(0, 0x71, Some(24)), Some((24, false)));
        assert_eq!(m.lookup(0, 0x51, None), Some((24, true)));
        assert_eq!(m.lookup(1, 0x6ca, Some(24)), Some((24, false)));
        assert_eq!(m.lookup(1, 0x6ea, None), Some((24, true)));
        assert_eq!(
            m.lookup(1, 0x71, Some(24)),
            None,
            "q is not on any key in the second group: a spare keycode types it"
        );
        assert_eq!(m.lookup(0, 0x6ca, Some(24)), None);
    }

    #[test]
    fn a_key_with_fewer_groups_follows_its_out_of_range_rule() {
        let m = us_ru();
        assert_eq!(m.lookup(1, 0xffe1, None), Some((25, false)), "one group wraps");
        assert_eq!(m.lookup(3, 0x31, None), Some((27, false)), "clamped into its one group");
        assert_eq!(effective_group(0x02, 3), Some(1));
        assert_eq!(effective_group(0x42, 3), Some(1));
        assert_eq!(effective_group(0x80 | 0x10 | 0x03, 3), Some(1));
        assert_eq!(effective_group(0x80 | 0x30 | 0x02, 2), Some(0), "a redirect outside the groups goes to the first");
        assert_eq!(effective_group(0x00, 0), None);
    }

    #[test]
    fn a_level_that_needs_more_than_shift_is_not_pressed_from_the_layout() {
        let m = us_ru();
        assert_eq!(m.lookup(0, 0x45, Some(26)), Some((26, true)));
        assert_eq!(m.lookup(0, 0x20ac, Some(26)), None, "the euro sign needs AltGr: a spare keycode types it");
    }

    #[test]
    fn with_a_second_layout_group_locked_keys_follow_that_group() {
        let Some((server, c, mut x)) = rig() else { return };
        let layout = Command::new("setxkbmap")
            .env_remove("DISPLAY")
            .args(["-display", &server.display, "-layout", "us,ru"])
            .status();
        let Ok(st) = layout else {
            eprintln!("skipped: setxkbmap is not installed");
            return;
        };
        assert!(st.success(), "setxkbmap us,ru");
        c.collect(0, true);
        let lock = |g: u8| {
            let none = ModMask::from(0u16);
            c.conn.xkb_use_extension(1, 0).expect("xkb").reply().expect("xkb reply");
            c.conn
                .xkb_latch_lock_state(ID::USE_CORE_KBD.into(), none, none, true, g.into(), none, false, 0)
                .expect("lock group");
            c.conn.get_input_focus().expect("sync").reply().expect("sync reply");
        };
        lock(1);
        key_pair(&mut x, 0x6ca, 16);
        let seen = c.seen(2);
        assert!(
            matches!(seen[0], Seen::Key { keycode: 24, down: true, .. }),
            "short i is the Q key in group 2: {seen:?}"
        );
        key_pair(&mut x, 0x71, 16);
        let seen = c.collect(2, false);
        let pressed: Vec<u8> = seen
            .iter()
            .filter_map(|s| match s {
                Seen::Key { keycode, down: true, .. } => Some(*keycode),
                _ => None,
            })
            .collect();
        assert_eq!(pressed.len(), 1, "{seen:?}");
        assert_ne!(pressed[0], 24, "in group 2 the Q key types short i, so q goes through a spare keycode");
        lock(0);
        key_pair(&mut x, 0x71, 16);
        let seen = c.seen(2);
        assert!(matches!(seen[0], Seen::Key { keycode: 24, down: true, .. }), "back in group 1: {seen:?}");
        assert_eq!(c.down(), 0);
    }

    #[test]
    fn opening_a_display_with_nothing_on_it_is_an_error_and_never_the_real_one() {
        let e = Xtest::open(Some("unix:/tmp/rd2-no-such-x-socket"));
        assert!(e.is_err());
    }
}
