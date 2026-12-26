use std::io;

use x11rb::connection::Connection;
use x11rb::protocol::xproto::{
    ConnectionExt as _, BUTTON_PRESS_EVENT, BUTTON_RELEASE_EVENT, KEY_PRESS_EVENT, KEY_RELEASE_EVENT,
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
    pressed: Vec<Pressed>,
    temp_shift: bool,
    rest: (i32, i32),
}

impl Xtest {
    pub(crate) fn open(display: Option<&str>) -> io::Result<Xtest> {
        let (conn, num) = RustConnection::connect(display).map_err(err)?;
        let (root, size, min, max) = {
            let setup = conn.setup();
            let screen = setup.roots.get(num).ok_or_else(|| err("no screen"))?;
            (screen.root, (screen.width_in_pixels, screen.height_in_pixels), setup.min_keycode, setup.max_keycode)
        };
        conn.xtest_get_version(2, 2).map_err(err)?.reply().map_err(err)?;
        let mut x = Xtest {
            conn,
            root,
            size,
            min,
            max,
            per: 0,
            syms: Vec::new(),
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
        Ok(())
    }

    fn sync_map(&mut self) -> io::Result<()> {
        let mut changed = false;
        while let Some(ev) = self.conn.poll_for_event().map_err(err)? {
            changed |= matches!(ev, Event::MappingNotify(_));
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

    fn lookup(&self, keysym: u32, code: u16) -> Option<(u8, bool)> {
        let physical = u8::try_from(code.saturating_add(8)).ok().filter(|_| code != 0);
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
        let (keycode, shift, spare) = match self.lookup(keysym, code) {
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
            if let Some((sk, _)) = self.lookup(SHIFT_L, 0) {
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
            if let Some((sk, _)) = self.lookup(SHIFT_L, 0) {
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

impl Inject for Xtest {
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
    use haetty_desktop::input::{Arm, Button, Key, Pointer, Wheel};
    use haetty_proto::wire::Role;
    use std::io::{BufRead, BufReader};
    use std::process::{Child, Command, Stdio};
    use std::time::{Duration, Instant};
    use x11rb::protocol::xproto::{CreateWindowAux, EventMask, InputFocus, WindowClass};
    use x11rb::{COPY_DEPTH_FROM_PARENT, COPY_FROM_PARENT};

    struct Server {
        child: Child,
        display: String,
    }

    impl Server {
        fn start() -> Option<Server> {
            let spawned = Command::new("Xvfb")
                .args(["-displayfd", "1", "-nolisten", "tcp", "-screen", "0", "800x600x24"])
                .stdin(Stdio::null())
                .stdout(Stdio::piped())
                .stderr(Stdio::null())
                .spawn();
            let mut child = match spawned {
                Ok(c) => c,
                Err(e) if e.kind() == io::ErrorKind::NotFound => return None,
                Err(e) => panic!("Xvfb did not start: {e}"),
            };
            let mut line = String::new();
            let out = child.stdout.take().expect("piped stdout");
            BufReader::new(out).read_line(&mut line).expect("the display number");
            let n: u32 = line.trim().parse().expect("a display number");
            Some(Server { child, display: format!(":{n}") })
        }
    }

    impl Drop for Server {
        fn drop(&mut self) {
            let _ = Command::new("kill").args(["-TERM", &self.child.id().to_string()]).status();
            let _ = self.child.wait();
        }
    }

    #[derive(Debug, PartialEq, Eq, Clone)]
    enum Seen {
        Key { keycode: u8, down: bool, state: u16 },
        Button { button: u8, down: bool },
        Mapping,
    }

    struct Client {
        conn: RustConnection,
        root: u32,
    }

    impl Client {
        fn new(display: &str) -> Client {
            let (conn, num) = RustConnection::connect(Some(display)).expect("client connection");
            let root = conn.setup().roots[num].root;
            let win = conn.generate_id().expect("id");
            let mask =
                EventMask::KEY_PRESS | EventMask::KEY_RELEASE | EventMask::BUTTON_PRESS | EventMask::BUTTON_RELEASE;
            conn.create_window(
                COPY_DEPTH_FROM_PARENT,
                win,
                root,
                0,
                0,
                800,
                600,
                0,
                WindowClass::INPUT_OUTPUT,
                COPY_FROM_PARENT,
                &CreateWindowAux::new().event_mask(mask),
            )
            .expect("window");
            conn.map_window(win).expect("map");
            conn.set_input_focus(InputFocus::POINTER_ROOT, win, 0u32).expect("focus");
            conn.get_input_focus().expect("sync").reply().expect("sync reply");
            Client { conn, root }
        }

        fn seen(&self, want: usize) -> Vec<Seen> {
            self.collect(want, false)
        }

        fn collect(&self, want: usize, mapping: bool) -> Vec<Seen> {
            let mut out = Vec::new();
            let until = Instant::now() + Duration::from_secs(3);
            let mut quiet = Instant::now();
            while Instant::now() < until {
                match self.conn.poll_for_event().expect("event") {
                    Some(ev) => {
                        quiet = Instant::now();
                        match ev {
                            Event::KeyPress(e) => {
                                out.push(Seen::Key { keycode: e.detail, down: true, state: u16::from(e.state) })
                            }
                            Event::KeyRelease(e) => {
                                out.push(Seen::Key { keycode: e.detail, down: false, state: u16::from(e.state) })
                            }
                            Event::ButtonPress(e) => out.push(Seen::Button { button: e.detail, down: true }),
                            Event::ButtonRelease(e) => out.push(Seen::Button { button: e.detail, down: false }),
                            Event::MappingNotify(_) if mapping => out.push(Seen::Mapping),
                            _ => {}
                        }
                    }
                    None => {
                        if out.len() >= want && quiet.elapsed() > Duration::from_millis(150) {
                            break;
                        }
                        std::thread::sleep(Duration::from_millis(5));
                    }
                }
            }
            out
        }

        fn keysym(&self, keycode: u8, col: usize) -> u32 {
            let r = self.conn.get_keyboard_mapping(keycode, 1).expect("map").reply().expect("map reply");
            r.keysyms.get(col).copied().unwrap_or(0)
        }

        fn keycode_of(&self, keysym: u32) -> u8 {
            let min = self.conn.setup().min_keycode;
            let max = self.conn.setup().max_keycode;
            let r = self.conn.get_keyboard_mapping(min, max - min + 1).expect("map").reply().expect("map reply");
            let per = usize::from(r.keysyms_per_keycode);
            let at = r.keysyms.chunks(per).position(|row| row[0] == keysym).expect("keysym in the map");
            min + at as u8
        }

        fn pointer(&self) -> (i16, i16) {
            let p = self.conn.query_pointer(self.root).expect("pointer").reply().expect("pointer reply");
            (p.root_x, p.root_y)
        }

        fn expect_keysym(&self, keycode: u8, want: u32) {
            let until = Instant::now() + Duration::from_secs(3);
            while self.keysym(keycode, 0) != want && Instant::now() < until {
                std::thread::sleep(Duration::from_millis(5));
            }
            assert_eq!(self.keysym(keycode, 0), want);
        }

        fn expect_pointer(&self, want: (i16, i16)) {
            let until = Instant::now() + Duration::from_secs(3);
            while self.pointer() != want && Instant::now() < until {
                std::thread::sleep(Duration::from_millis(5));
            }
            assert_eq!(self.pointer(), want);
        }

        fn down(&self) -> usize {
            let k = self.conn.query_keymap().expect("keymap").reply().expect("keymap reply");
            k.keys.iter().map(|b| b.count_ones() as usize).sum()
        }
    }

    fn rig() -> Option<(Server, Client, Xtest)> {
        let server = Server::start();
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

    #[test]
    fn opening_a_display_with_nothing_on_it_is_an_error_and_never_the_real_one() {
        let e = Xtest::open(Some("unix:/tmp/rd2-no-such-x-socket"));
        assert!(e.is_err());
    }
}
