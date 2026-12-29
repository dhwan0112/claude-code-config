use std::collections::HashMap;
use std::io;
use std::path::PathBuf;
use std::time::{Duration, Instant, SystemTime};

use haetty_desktop::input::{Arm, Button, Key, Pointer, Wheel};
use haetty_desktop::wire::DeskId;
use haetty_proto::wire::Role;

pub(crate) const MAX_PER_SECOND: u32 = 2000;
pub(crate) const MAX_HELD: usize = 64;

pub(crate) trait Inject {
    fn ready(&mut self) -> io::Result<()>;
    fn key(&mut self, keysym: u32, code: u16, down: bool) -> io::Result<bool>;
    fn motion(&mut self, x: u16, y: u16) -> io::Result<()>;
    fn button(&mut self, button: u8, down: bool) -> io::Result<()>;
    fn wheel(&mut self, dx: i16, dy: i16) -> io::Result<()>;
    fn screen(&self) -> (u16, u16);
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Hold {
    Asking,
    Working,
}

pub(crate) trait Holding {
    fn hold(&self) -> Option<Hold>;
}

impl<F: Fn() -> Option<Hold>> Holding for F {
    fn hold(&self) -> Option<Hold> {
        self()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Refusal {
    Setting,
    Hold(Hold),
    Rate,
    Injector,
}

impl Refusal {
    pub(crate) fn reason(self) -> &'static str {
        match self {
            Refusal::Setting => "desktop-input is off on this machine",
            Refusal::Hold(Hold::Asking) => "a session asks here",
            Refusal::Hold(Hold::Working) => "a session is working here",
            Refusal::Rate => "too many",
            Refusal::Injector => "the desktop does not take input",
        }
    }

    pub(crate) fn denied(self) -> Option<&'static str> {
        match self {
            Refusal::Hold(Hold::Asking) => {
                Some("desktop key while a permission dialog is open or was answered and its turn has not ended")
            }
            Refusal::Hold(Hold::Working) => Some("desktop key while Claude is working in a session of this machine"),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Verdict {
    Done,
    Granted,
    Refused(Refusal),
    Denied(&'static str),
    Dropped,
}

#[derive(Clone, PartialEq, Eq)]
pub(crate) enum Msg {
    Arm(Arm),
    Key(Key),
    Pointer(Pointer),
    Button(Button),
    Wheel(Wheel),
}

impl std::fmt::Debug for Msg {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Msg::Arm(m) => m.fmt(f),
            Msg::Key(m) => m.fmt(f),
            Msg::Pointer(m) => m.fmt(f),
            Msg::Button(m) => m.fmt(f),
            Msg::Wheel(m) => m.fmt(f),
        }
    }
}

impl Msg {
    pub(crate) fn desk(&self) -> &str {
        match self {
            Msg::Arm(m) => &m.desk,
            Msg::Key(m) => &m.desk,
            Msg::Pointer(m) => &m.desk,
            Msg::Button(m) => &m.desk,
            Msg::Wheel(m) => &m.desk,
        }
    }
}

pub(crate) struct Ctx<'a> {
    pub(crate) client: u64,
    pub(crate) role: Role,
    pub(crate) setting_on: bool,
    pub(crate) hold: &'a dyn Holding,
    pub(crate) now: Instant,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Notice {
    pub(crate) desk: DeskId,
    pub(crate) client: u64,
    pub(crate) refusal: Refusal,
}

struct Desk {
    client: u64,
    keys: Vec<(u32, u16)>,
    buttons: Vec<u8>,
    second: Instant,
    count: u32,
}

pub(crate) const SETTING_EVERY: Duration = Duration::from_secs(2);
const SETTING_CAP: u64 = 1 << 20;

pub(crate) fn parse_setting(text: &str) -> bool {
    let mut on = false;
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with('#') {
            continue;
        }
        let Some((key, value)) = line.split_once('=') else { continue };
        if key.trim() == "desktop-input" {
            on = value.trim().trim_matches('"') == "on";
        }
    }
    on
}

pub(crate) struct SettingFile {
    path: PathBuf,
    seen: Option<(SystemTime, u64)>,
    checked: Option<Instant>,
    on: bool,
}

impl SettingFile {
    pub(crate) fn new(path: PathBuf) -> SettingFile {
        SettingFile { path, seen: None, checked: None, on: false }
    }

    pub(crate) fn on(&mut self, now: Instant, force: bool) -> bool {
        let fresh = self.checked.is_some_and(|t| now.saturating_duration_since(t) < SETTING_EVERY);
        if fresh && !force {
            return self.on;
        }
        self.checked = Some(now);
        let stamp = std::fs::metadata(&self.path).ok().and_then(|m| Some((m.modified().ok()?, m.len())));
        if stamp.is_none() {
            self.seen = None;
            self.on = false;
        } else if stamp != self.seen {
            self.seen = stamp;
            self.on = stamp.is_some_and(|(_, len)| len <= SETTING_CAP)
                && std::fs::read_to_string(&self.path).is_ok_and(|t| parse_setting(&t));
        }
        self.on
    }
}

#[cfg(target_os = "linux")]
pub(crate) use super::xtest::Display;

#[cfg(not(target_os = "linux"))]
pub(crate) struct Display;

#[cfg(not(target_os = "linux"))]
impl Display {
    pub(crate) fn new(_target: Option<String>) -> Display {
        Display
    }
}

#[cfg(not(target_os = "linux"))]
impl Inject for Display {
    fn ready(&mut self) -> io::Result<()> {
        Err(io::Error::other("desktop input needs an X11 desktop on Linux"))
    }

    fn key(&mut self, _keysym: u32, _code: u16, _down: bool) -> io::Result<bool> {
        Err(io::Error::other("no desktop"))
    }

    fn motion(&mut self, _x: u16, _y: u16) -> io::Result<()> {
        Err(io::Error::other("no desktop"))
    }

    fn button(&mut self, _button: u8, _down: bool) -> io::Result<()> {
        Err(io::Error::other("no desktop"))
    }

    fn wheel(&mut self, _dx: i16, _dy: i16) -> io::Result<()> {
        Err(io::Error::other("no desktop"))
    }

    fn screen(&self) -> (u16, u16) {
        (0, 0)
    }
}

pub(crate) struct Gate<I: Inject> {
    inj: I,
    desks: HashMap<DeskId, Desk>,
    events: u64,
    refusals: u64,
    dropped: u64,
}

impl<I: Inject> Gate<I> {
    pub(crate) fn new(inj: I) -> Gate<I> {
        Gate { inj, desks: HashMap::new(), events: 0, refusals: 0, dropped: 0 }
    }

    #[cfg(test)]
    pub(crate) fn injector(&self) -> &I {
        &self.inj
    }

    #[cfg(test)]
    pub(crate) fn armed(&self, desk: &str) -> bool {
        self.desks.contains_key(desk)
    }

    pub(crate) fn any_armed(&self) -> bool {
        !self.desks.is_empty()
    }

    pub(crate) fn take_counts(&mut self) -> (u64, u64, u64) {
        (std::mem::take(&mut self.events), std::mem::take(&mut self.refusals), std::mem::take(&mut self.dropped))
    }

    fn release(&mut self, desk: &str) {
        let Some(d) = self.desks.remove(desk) else { return };
        for (keysym, code) in d.keys.into_iter().rev() {
            let _ = self.inj.key(keysym, code, false);
        }
        for b in d.buttons.into_iter().rev() {
            let _ = self.inj.button(b, false);
        }
    }

    fn refuse(&mut self, desk: &str, why: Refusal) -> Verdict {
        self.release(desk);
        self.refusals += 1;
        Verdict::Refused(why)
    }

    fn sweep(&mut self, why: impl Fn(u64) -> Option<Refusal>) -> Vec<Notice> {
        let mut gone: Vec<(DeskId, u64, Refusal)> = Vec::new();
        for (desk, d) in &self.desks {
            if let Some(refusal) = why(d.client) {
                gone.push((desk.clone(), d.client, refusal));
            }
        }
        gone.sort_by(|a, b| a.0.cmp(&b.0));
        let mut notices = Vec::new();
        for (desk, client, refusal) in gone {
            self.release(&desk);
            self.refusals += 1;
            notices.push(Notice { desk, client, refusal });
        }
        notices
    }

    pub(crate) fn hold_changed(&mut self, hold: &dyn Holding) -> Vec<Notice> {
        match hold.hold() {
            Some(h) => self.sweep(|_| Some(Refusal::Hold(h))),
            None => Vec::new(),
        }
    }

    pub(crate) fn setting_changed(&mut self, on: bool) -> Vec<Notice> {
        if on {
            return Vec::new();
        }
        self.sweep(|_| Some(Refusal::Setting))
    }

    pub(crate) fn client_gone(&mut self, client: u64) {
        let gone: Vec<DeskId> = self.desks.iter().filter(|(_, d)| d.client == client).map(|(k, _)| k.clone()).collect();
        for desk in gone {
            self.release(&desk);
        }
    }

    pub(crate) fn close_desk(&mut self, desk: &str) {
        self.release(desk);
    }

    pub(crate) fn handle(&mut self, ctx: &Ctx, msg: &Msg) -> Verdict {
        if ctx.role != Role::Control {
            return Verdict::Denied("desktop input is for Control clients only");
        }
        let desk = msg.desk().to_string();
        if let Msg::Arm(a) = msg {
            return self.arm(ctx, &desk, a.on);
        }
        match self.desks.get(&desk) {
            Some(d) if d.client == ctx.client => {}
            _ => return Verdict::Denied("desktop input is not on for this desk"),
        }
        if self.over_rate(&desk, ctx.now) {
            return self.refuse(&desk, Refusal::Rate);
        }
        if !ctx.setting_on {
            return self.refuse(&desk, Refusal::Setting);
        }
        if let Some(h) = ctx.hold.hold() {
            return self.refuse(&desk, Refusal::Hold(h));
        }
        self.events += 1;
        match self.deliver(&desk, msg) {
            Ok(v) => v,
            Err(_) => self.refuse(&desk, Refusal::Injector),
        }
    }

    fn arm(&mut self, ctx: &Ctx, desk: &str, on: bool) -> Verdict {
        if !on {
            if self.desks.get(desk).is_some_and(|d| d.client == ctx.client) {
                self.release(desk);
            }
            return Verdict::Done;
        }
        if self.desks.get(desk).is_some_and(|d| d.client != ctx.client) {
            return Verdict::Denied("desktop input is on for this desk in another window");
        }
        if !ctx.setting_on {
            self.refusals += 1;
            return Verdict::Refused(Refusal::Setting);
        }
        if let Some(h) = ctx.hold.hold() {
            self.refusals += 1;
            return Verdict::Refused(Refusal::Hold(h));
        }
        if self.inj.ready().is_err() {
            self.refusals += 1;
            return Verdict::Refused(Refusal::Injector);
        }
        self.release(desk);
        self.desks.insert(
            desk.to_string(),
            Desk { client: ctx.client, keys: Vec::new(), buttons: Vec::new(), second: ctx.now, count: 0 },
        );
        Verdict::Granted
    }

    fn over_rate(&mut self, desk: &str, now: Instant) -> bool {
        let Some(d) = self.desks.get_mut(desk) else { return false };
        if now.saturating_duration_since(d.second) >= Duration::from_secs(1) {
            d.second = now;
            d.count = 0;
        }
        d.count += 1;
        d.count > MAX_PER_SECOND
    }

    fn deliver(&mut self, desk: &str, msg: &Msg) -> io::Result<Verdict> {
        let Some(d) = self.desks.get_mut(desk) else { return Ok(Verdict::Dropped) };
        match msg {
            Msg::Arm(_) => Ok(Verdict::Dropped),
            Msg::Key(k) => {
                if !k.valid() {
                    return Ok(Verdict::Dropped);
                }
                let at = d.keys.iter().position(|h| *h == (k.keysym, k.code));
                match (k.down, at) {
                    (true, None) if d.keys.len() >= MAX_HELD => return Ok(Verdict::Dropped),
                    (true, None) => d.keys.push((k.keysym, k.code)),
                    (false, Some(i)) => {
                        d.keys.remove(i);
                    }
                    (false, None) => return Ok(Verdict::Dropped),
                    (true, Some(_)) => {}
                }
                if !self.inj.key(k.keysym, k.code, k.down)? {
                    self.dropped += 1;
                    return Ok(Verdict::Dropped);
                }
                Ok(Verdict::Done)
            }
            Msg::Pointer(p) => {
                if !p.valid() || (p.w, p.h) != self.inj.screen() {
                    return Ok(Verdict::Dropped);
                }
                self.inj.motion(p.x, p.y)?;
                Ok(Verdict::Done)
            }
            Msg::Button(b) => {
                if !b.valid() {
                    return Ok(Verdict::Dropped);
                }
                let at = d.buttons.iter().position(|h| *h == b.button);
                match (b.down, at) {
                    (true, None) if d.buttons.len() >= MAX_HELD => return Ok(Verdict::Dropped),
                    (true, None) => d.buttons.push(b.button),
                    (false, Some(i)) => {
                        d.buttons.remove(i);
                    }
                    (false, None) => return Ok(Verdict::Dropped),
                    (true, Some(_)) => return Ok(Verdict::Dropped),
                }
                self.inj.button(b.button, b.down)?;
                Ok(Verdict::Done)
            }
            Msg::Wheel(w) => {
                if !w.valid() {
                    return Ok(Verdict::Dropped);
                }
                self.inj.wheel(w.dx, w.dy)?;
                Ok(Verdict::Done)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;
    use std::rc::Rc;

    #[derive(Default)]
    struct Fake {
        log: Vec<String>,
        fail: bool,
        refuse_ready: bool,
    }

    impl Inject for Fake {
        fn ready(&mut self) -> io::Result<()> {
            if self.refuse_ready {
                return Err(io::Error::other("no xtest"));
            }
            Ok(())
        }

        fn key(&mut self, keysym: u32, code: u16, down: bool) -> io::Result<bool> {
            if self.fail {
                return Err(io::Error::other("gone"));
            }
            if keysym == 0x7a {
                return Ok(false);
            }
            self.log.push(format!("key {keysym:x} {code} {}", u8::from(down)));
            Ok(true)
        }

        fn motion(&mut self, x: u16, y: u16) -> io::Result<()> {
            self.log.push(format!("motion {x} {y}"));
            Ok(())
        }

        fn button(&mut self, button: u8, down: bool) -> io::Result<()> {
            self.log.push(format!("button {button} {}", u8::from(down)));
            Ok(())
        }

        fn wheel(&mut self, dx: i16, dy: i16) -> io::Result<()> {
            self.log.push(format!("wheel {dx} {dy}"));
            Ok(())
        }

        fn screen(&self) -> (u16, u16) {
            (1536, 864)
        }
    }

    struct Env {
        gate: Gate<Fake>,
        setting: bool,
        asking: Rc<Cell<bool>>,
        working: Rc<Cell<bool>>,
        now: Instant,
    }

    impl Env {
        fn new() -> Env {
            Env {
                gate: Gate::new(Fake::default()),
                setting: true,
                asking: Rc::new(Cell::new(false)),
                working: Rc::new(Cell::new(false)),
                now: Instant::now(),
            }
        }

        fn state(&self) -> impl Fn() -> Option<Hold> {
            let (asking, working) = (self.asking.clone(), self.working.clone());
            move || {
                if asking.get() {
                    Some(Hold::Asking)
                } else if working.get() {
                    Some(Hold::Working)
                } else {
                    None
                }
            }
        }

        fn send_as(&mut self, client: u64, role: Role, msg: Msg) -> Verdict {
            let hold = self.state();
            let ctx = Ctx { client, role, setting_on: self.setting, hold: &hold, now: self.now };
            self.gate.handle(&ctx, &msg)
        }

        fn send(&mut self, msg: Msg) -> Verdict {
            self.send_as(1, Role::Control, msg)
        }

        fn arm(&mut self) -> Verdict {
            self.send(Msg::Arm(Arm { desk: "d".into(), on: true }))
        }

        fn key(&mut self, keysym: u32, code: u16, down: bool) -> Verdict {
            self.send(Msg::Key(Key { desk: "d".into(), keysym, code, down }))
        }

        fn take_dropped(&mut self) -> u64 {
            self.gate.take_counts().2
        }

        fn log(&self) -> Vec<String> {
            self.gate.injector().log.clone()
        }
    }

    fn pointer(x: u16, y: u16, w: u16, h: u16) -> Msg {
        Msg::Pointer(Pointer { desk: "d".into(), x, y, w, h })
    }

    fn button(b: u8, down: bool) -> Msg {
        Msg::Button(Button { desk: "d".into(), button: b, down })
    }

    #[test]
    fn only_a_control_client_gets_anything_through() {
        for role in [Role::Observe, Role::Report, Role::Task, Role::View] {
            let mut e = Env::new();
            let a = e.send_as(1, role, Msg::Arm(Arm { desk: "d".into(), on: true }));
            assert!(matches!(a, Verdict::Denied(_)), "{role:?}");
            let k = e.send_as(1, role, Msg::Key(Key { desk: "d".into(), keysym: 0x61, code: 30, down: true }));
            assert!(matches!(k, Verdict::Denied(_)), "{role:?}");
            assert!(e.log().is_empty() && !e.gate.armed("d"));
        }
        let mut e = Env::new();
        assert_eq!(e.arm(), Verdict::Granted);
        assert_eq!(e.key(0x61, 30, true), Verdict::Done);
        assert_eq!(e.log(), vec!["key 61 30 1"]);
    }

    #[test]
    fn nothing_passes_before_the_desk_is_armed_or_from_another_client() {
        let mut e = Env::new();
        assert!(matches!(e.key(0x61, 30, true), Verdict::Denied(_)));
        assert!(matches!(e.send(pointer(1, 1, 1536, 864)), Verdict::Denied(_)));
        assert_eq!(e.arm(), Verdict::Granted);
        let other = e.send_as(2, Role::Control, Msg::Key(Key { desk: "d".into(), keysym: 0x61, code: 30, down: true }));
        assert!(matches!(other, Verdict::Denied(_)));
        let steal = e.send_as(2, Role::Control, Msg::Arm(Arm { desk: "d".into(), on: true }));
        assert!(matches!(steal, Verdict::Denied(_)));
        let off = e.send_as(2, Role::Control, Msg::Arm(Arm { desk: "d".into(), on: false }));
        assert_eq!(off, Verdict::Done);
        assert!(e.gate.armed("d"), "another client cannot disarm it");
        assert!(e.log().is_empty());
    }

    #[test]
    fn the_machines_setting_is_checked_at_arm_and_at_every_message() {
        let mut e = Env::new();
        e.setting = false;
        assert_eq!(e.arm(), Verdict::Refused(Refusal::Setting));
        assert!(!e.gate.armed("d"));
        e.setting = true;
        assert_eq!(e.arm(), Verdict::Granted);
        e.key(0x61, 30, true);
        e.setting = false;
        assert_eq!(e.key(0x62, 48, true), Verdict::Refused(Refusal::Setting));
        assert_eq!(e.log(), vec!["key 61 30 1", "key 61 30 0"], "the held key is let go");
        assert!(!e.gate.armed("d"));
        e.setting = true;
        assert!(matches!(e.key(0x62, 48, true), Verdict::Denied(_)), "turning it back on arms nothing");
    }

    #[test]
    fn a_permission_question_or_a_working_claude_refuses_arming() {
        let mut e = Env::new();
        e.asking.set(true);
        assert_eq!(e.arm(), Verdict::Refused(Refusal::Hold(Hold::Asking)));
        e.asking.set(false);
        e.working.set(true);
        assert_eq!(e.arm(), Verdict::Refused(Refusal::Hold(Hold::Working)));
        e.working.set(false);
        assert_eq!(e.arm(), Verdict::Granted);
    }

    #[test]
    fn a_question_that_opens_while_armed_refuses_releases_and_needs_a_new_arm() {
        let mut e = Env::new();
        e.arm();
        e.key(0xffe3, 29, true);
        e.send(button(1, true));
        e.asking.set(true);
        let v = e.key(0x63, 46, true);
        assert_eq!(v, Verdict::Refused(Refusal::Hold(Hold::Asking)));
        assert_eq!(e.log(), vec!["key ffe3 29 1", "button 1 1", "key ffe3 29 0", "button 1 0"]);
        assert!(!e.gate.armed("d"));
        e.asking.set(false);
        assert!(matches!(e.key(0x63, 46, true), Verdict::Denied(_)), "no re-arm by itself when the question ends");
        assert_eq!(e.arm(), Verdict::Granted);
        assert_eq!(e.key(0x63, 46, true), Verdict::Done);
    }

    #[test]
    fn the_hold_is_checked_for_every_kind_of_message() {
        for which in 0..4 {
            let mut e = Env::new();
            e.arm();
            e.working.set(true);
            let msg = match which {
                0 => pointer(1, 1, 1536, 864),
                1 => button(1, true),
                2 => Msg::Wheel(Wheel { desk: "d".into(), dx: 0, dy: 120 }),
                _ => Msg::Key(Key { desk: "d".into(), keysym: 0x61, code: 30, down: false }),
            };
            assert_eq!(e.send(msg), Verdict::Refused(Refusal::Hold(Hold::Working)), "{which}");
            assert!(e.log().is_empty());
        }
    }

    #[test]
    fn a_question_that_opens_is_noticed_at_once_without_a_key_in_flight() {
        let mut e = Env::new();
        e.arm();
        e.key(0x61, 30, true);
        e.asking.set(true);
        let hold = e.state();
        let notices = e.gate.hold_changed(&hold);
        assert_eq!(notices, vec![Notice { desk: "d".into(), client: 1, refusal: Refusal::Hold(Hold::Asking) }]);
        assert_eq!(e.log(), vec!["key 61 30 1", "key 61 30 0"]);
        let quiet = || -> Option<Hold> { None };
        assert!(e.gate.hold_changed(&quiet).is_empty());
        assert!(!e.gate.armed("d"));
    }

    #[test]
    fn the_setting_turning_off_and_a_client_leaving_release_everything() {
        let mut e = Env::new();
        e.arm();
        e.key(0x61, 30, true);
        assert!(e.gate.setting_changed(true).is_empty());
        let n = e.gate.setting_changed(false);
        assert_eq!(n.len(), 1);
        assert_eq!(n[0].refusal, Refusal::Setting);
        assert_eq!(e.log(), vec!["key 61 30 1", "key 61 30 0"]);
        e.arm();
        e.send(button(3, true));
        e.gate.client_gone(2);
        assert!(e.gate.armed("d"));
        e.gate.client_gone(1);
        assert!(!e.gate.armed("d"));
        assert_eq!(e.log().last().map(String::as_str), Some("button 3 0"));
        e.arm();
        e.key(0x62, 48, true);
        e.gate.close_desk("d");
        assert_eq!(e.log().last().map(String::as_str), Some("key 62 48 0"));
    }

    #[test]
    fn disarming_releases_keys_and_buttons_and_a_release_needs_a_press() {
        let mut e = Env::new();
        e.arm();
        assert_eq!(e.key(0x61, 30, false), Verdict::Dropped, "a release of a key that is not down is ignored");
        assert_eq!(e.send(button(1, false)), Verdict::Dropped);
        e.key(0x61, 30, true);
        e.key(0x61, 30, true);
        e.key(0x62, 48, true);
        e.send(button(1, true));
        assert_eq!(e.send(button(1, true)), Verdict::Dropped, "a second press of a held button");
        assert_eq!(e.key(0x62, 48, false), Verdict::Done);
        let off = e.send(Msg::Arm(Arm { desk: "d".into(), on: false }));
        assert_eq!(off, Verdict::Done);
        assert_eq!(
            e.log(),
            vec!["key 61 30 1", "key 61 30 1", "key 62 48 1", "button 1 1", "key 62 48 0", "key 61 30 0", "button 1 0"]
        );
        assert!(!e.gate.armed("d"));
    }

    #[test]
    fn no_more_than_sixty_four_keys_are_held() {
        let mut e = Env::new();
        e.arm();
        for n in 0..70u32 {
            e.key(0x4e00 + 0x0100_0000 + n, 0, true);
        }
        assert_eq!(e.log().len(), MAX_HELD);
    }

    #[test]
    fn a_malformed_or_stale_event_is_dropped_and_good_ones_pass_exactly() {
        let mut e = Env::new();
        e.arm();
        assert_eq!(e.key(0, 30, true), Verdict::Dropped);
        assert_eq!(e.key(0x61, 0x3000, true), Verdict::Dropped);
        assert_eq!(e.send(pointer(10, 10, 1920, 1080)), Verdict::Dropped, "another picture size");
        assert_eq!(e.send(pointer(1536, 0, 1536, 864)), Verdict::Dropped);
        assert_eq!(e.send(button(4, true)), Verdict::Dropped);
        assert_eq!(e.send(Msg::Wheel(Wheel { desk: "d".into(), dx: 0, dy: i16::MIN })), Verdict::Dropped);
        assert!(e.log().is_empty());
        assert_eq!(e.send(pointer(1535, 863, 1536, 864)), Verdict::Done);
        assert_eq!(e.send(pointer(0, 0, 1536, 864)), Verdict::Done);
        assert_eq!(e.send(Msg::Wheel(Wheel { desk: "d".into(), dx: -120, dy: 240 })), Verdict::Done);
        assert_eq!(e.log(), vec!["motion 1535 863", "motion 0 0", "wheel -120 240"]);
        assert!(e.gate.armed("d"), "a dropped event does not disarm");
    }

    #[test]
    fn more_than_two_thousand_messages_in_a_second_refuse_and_disarm() {
        let mut e = Env::new();
        e.arm();
        for _ in 0..MAX_PER_SECOND {
            assert_eq!(e.send(pointer(5, 5, 1536, 864)), Verdict::Done);
        }
        assert_eq!(e.send(pointer(5, 5, 1536, 864)), Verdict::Refused(Refusal::Rate));
        assert_eq!(Refusal::Rate.reason(), "too many");
        assert!(!e.gate.armed("d"));
        e.arm();
        e.now += Duration::from_millis(999);
        assert_eq!(e.send(pointer(5, 5, 1536, 864)), Verdict::Done);
        e.now += Duration::from_secs(1);
        for _ in 0..MAX_PER_SECOND {
            assert_eq!(e.send(pointer(5, 5, 1536, 864)), Verdict::Done);
        }
        let counts = e.gate.take_counts();
        assert_eq!(counts, (u64::from(MAX_PER_SECOND) * 2 + 1, 1, 0));
        assert_eq!(e.gate.take_counts(), (0, 0, 0));
    }

    #[test]
    fn a_desktop_that_cannot_take_input_refuses_the_arm_and_holds_nothing() {
        let mut e = Env::new();
        e.gate.inj.refuse_ready = true;
        assert_eq!(e.arm(), Verdict::Refused(Refusal::Injector));
        assert!(!e.gate.armed("d") && !e.gate.any_armed());
        e.gate.inj.refuse_ready = false;
        assert_eq!(e.arm(), Verdict::Granted);
    }

    #[test]
    fn the_setting_file_is_read_by_its_change_time_every_two_seconds_and_at_once_on_force() {
        let dir = haetty_testkit::run_dir("rd2-setting");
        let path = dir.join("config");
        let mut f = SettingFile::new(path.clone());
        let t0 = Instant::now();
        assert!(!f.on(t0, true), "no file means off");
        std::fs::write(&path, "font-size = 12\n# desktop-input = on\ndesktop-input = on\n").unwrap();
        assert!(!f.on(t0 + Duration::from_millis(500), false), "not read again within two seconds");
        assert!(f.on(t0 + SETTING_EVERY, false), "read after two seconds");
        std::fs::write(&path, "desktop-input = off\n").unwrap();
        assert!(f.on(t0 + SETTING_EVERY + Duration::from_millis(100), false), "cached");
        assert!(!f.on(t0 + SETTING_EVERY + Duration::from_millis(200), true), "an arm request reads at once");
        std::fs::write(&path, "desktop-input = \"on\"\ndesktop-input = yes\n").unwrap();
        assert!(!f.on(t0 + SETTING_EVERY * 3, false), "the last line wins and only on is on");
        std::fs::remove_file(&path).unwrap();
        assert!(!f.on(t0 + SETTING_EVERY * 6, false), "a removed file is off");
        haetty_testkit::remove_dir_all(&dir);
    }

    #[test]
    fn the_setting_parser_takes_only_the_exact_key() {
        assert!(parse_setting("desktop-input = on"));
        assert!(parse_setting("  desktop-input=on  "));
        assert!(!parse_setting("desktop-input-x = on"));
        assert!(!parse_setting("ssh-host.a.desktop-input = on"));
        assert!(!parse_setting("desktop-input = ON"));
        assert!(!parse_setting("# desktop-input = on"));
        assert!(!parse_setting(""));
    }

    #[test]
    fn a_key_the_desktop_cannot_make_is_dropped_and_counted() {
        let mut e = Env::new();
        e.arm();
        assert_eq!(e.key(0x7a, 44, true), Verdict::Dropped);
        assert_eq!(e.take_dropped(), 1);
        assert!(e.gate.armed("d"));
    }

    #[test]
    fn an_injector_that_fails_ends_the_desk_instead_of_leaving_keys_down() {
        let mut e = Env::new();
        e.arm();
        e.key(0x61, 30, true);
        e.gate.inj.fail = true;
        assert_eq!(e.key(0x62, 48, true), Verdict::Refused(Refusal::Injector));
        assert!(!e.gate.armed("d"));
    }

    #[test]
    fn the_refusal_wording_for_a_question_is_the_one_the_design_names() {
        assert_eq!(
            Refusal::Hold(Hold::Asking).denied(),
            Some("desktop key while a permission dialog is open or was answered and its turn has not ended")
        );
        assert_eq!(Refusal::Hold(Hold::Asking).reason(), "a session asks here");
        assert!(Refusal::Hold(Hold::Working).denied().is_some());
        assert_eq!(Refusal::Setting.denied(), None);
    }

    #[test]
    fn debug_never_prints_a_keysym_or_a_coordinate() {
        let k = Msg::Key(Key { desk: "d".into(), keysym: 0x0100_c548, code: 33, down: true });
        let p = pointer(731, 412, 1536, 864);
        let shown = format!("{k:?} {p:?} {:?}", Verdict::Done);
        for secret in ["c548", "731", "412", "33"] {
            assert!(!shown.contains(secret), "{shown}");
        }
    }

    #[test]
    fn no_module_but_input_calls_the_injector() {
        let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut stack = vec![src];
        let mut seen = 0;
        while let Some(dir) = stack.pop() {
            for entry in std::fs::read_dir(&dir).unwrap().flatten() {
                let path = entry.path();
                if path.is_dir() {
                    stack.push(path);
                    continue;
                }
                let name = path.file_name().and_then(|n| n.to_str()).unwrap_or_default().to_string();
                if path.extension().is_none_or(|x| x != "rs") || name == "input.rs" || name == "xtest.rs" {
                    continue;
                }
                seen += 1;
                let text = std::fs::read_to_string(&path).unwrap();
                for (n, line) in text.lines().enumerate() {
                    let declares = name == "desktop.rs" && line.trim() == "pub(crate) mod xtest;";
                    assert!(
                        declares || (!line.contains("xtest") && !line.contains("Inject")),
                        "{}:{} reaches the injector",
                        path.display(),
                        n + 1
                    );
                }
            }
        }
        assert!(seen > 10);
    }
}
