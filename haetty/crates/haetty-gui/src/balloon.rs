#[cfg(any(windows, test))]
use std::time::{Duration, Instant};

use haetty_proto::wire::Attention;

#[cfg(any(windows, test))]
pub(crate) const SHOWN_FOR: Duration = Duration::from_secs(8);

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Notice {
    pub title: String,
    pub body: String,
}

impl Notice {
    pub(crate) fn of(tab: &str, body: &str) -> Notice {
        Notice { title: format!("{} — {tab}", haetty_proto::product::display_name()), body: body.into() }
    }
}

pub(crate) fn notice(notifications: bool, focused: bool, now: Attention, tab: &str) -> Option<Notice> {
    if !notifications || focused {
        return None;
    }
    let body = match now {
        Attention::Ask => "Claude Code asks you something",
        Attention::Wait => "Claude Code is waiting for you",
        Attention::None => return None,
    };
    Some(Notice::of(tab, body))
}

#[cfg(any(windows, test))]
pub(crate) fn fit(text: &str, units: usize) -> Vec<u16> {
    let room = units - 1;
    let all: Vec<u16> = text.encode_utf16().collect();
    if all.len() <= room {
        return all;
    }
    let mut out = Vec::with_capacity(room);
    for c in text.chars() {
        if out.len() + c.len_utf16() + 1 > room {
            break;
        }
        let mut b = [0u16; 2];
        out.extend_from_slice(c.encode_utf16(&mut b));
    }
    out.push(0x2026);
    out
}

#[cfg(any(windows, test))]
#[derive(Debug, Default)]
pub(crate) struct Lifetime {
    until: Option<Instant>,
}

#[cfg(any(windows, test))]
impl Lifetime {
    pub(crate) fn show(&mut self, now: Instant) -> bool {
        let add = self.until.is_none();
        self.until = Some(now + SHOWN_FOR);
        add
    }

    pub(crate) fn clear(&mut self) -> bool {
        self.until.take().is_some()
    }

    pub(crate) fn expire(&mut self, now: Instant) -> bool {
        if self.until.is_some_and(|t| now >= t) {
            self.until = None;
            return true;
        }
        false
    }

    pub(crate) fn next(&self) -> Option<Instant> {
        self.until
    }
}

#[cfg(windows)]
pub(crate) use tray::Tray;

#[cfg(windows)]
mod tray {
    use std::mem::{size_of, zeroed};
    use std::time::Instant;

    use windows_sys::Win32::Foundation::HWND;
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::UI::Shell::{
        Shell_NotifyIconW, NIF_ICON, NIF_INFO, NIF_TIP, NIIF_INFO, NIIF_RESPECT_QUIET_TIME, NIM_ADD, NIM_DELETE,
        NIM_MODIFY, NOTIFYICONDATAW,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{LoadIconW, IDI_APPLICATION};
    use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use winit::window::Window;

    use super::{fit, Lifetime, Notice};

    const ID: u32 = 1;

    pub(crate) struct Tray {
        hwnd: HWND,
        life: Lifetime,
    }

    fn data(hwnd: HWND) -> NOTIFYICONDATAW {
        let mut d: NOTIFYICONDATAW = unsafe { zeroed() };
        d.cbSize = size_of::<NOTIFYICONDATAW>() as u32;
        d.hWnd = hwnd;
        d.uID = ID;
        d
    }

    fn copy<const N: usize>(into: &mut [u16; N], text: &str) {
        let units = fit(text, N);
        into[..units.len()].copy_from_slice(&units);
    }

    impl Tray {
        pub(crate) fn new(window: &Window) -> Option<Self> {
            let hwnd = match window.window_handle().ok()?.as_raw() {
                RawWindowHandle::Win32(h) => h.hwnd.get() as HWND,
                _ => return None,
            };
            Some(Tray { hwnd, life: Lifetime::default() })
        }

        pub(crate) fn show(&mut self, n: &Notice, now: Instant) {
            if self.life.show(now) && !self.add() {
                self.life.clear();
                return;
            }
            let mut d = data(self.hwnd);
            d.uFlags = NIF_INFO;
            copy(&mut d.szInfoTitle, &n.title);
            copy(&mut d.szInfo, &n.body);
            d.dwInfoFlags = NIIF_INFO | NIIF_RESPECT_QUIET_TIME;
            if unsafe { Shell_NotifyIconW(NIM_MODIFY, &d) } == 0 {
                log::debug!("tray balloon: NIM_MODIFY failed");
                self.clear();
            }
        }

        fn add(&self) -> bool {
            let mut d = data(self.hwnd);
            d.uFlags = NIF_ICON | NIF_TIP;
            d.hIcon = unsafe {
                let module = GetModuleHandleW(std::ptr::null());
                let own = LoadIconW(module, std::ptr::without_provenance::<u16>(1));
                if own.is_null() {
                    LoadIconW(std::ptr::null_mut(), IDI_APPLICATION)
                } else {
                    own
                }
            };
            copy(&mut d.szTip, &haetty_proto::product::display_name());
            let ok = unsafe { Shell_NotifyIconW(NIM_ADD, &d) } != 0;
            if !ok {
                log::debug!("tray balloon: NIM_ADD failed");
            }
            ok
        }

        pub(crate) fn clear(&mut self) {
            if self.life.clear() {
                let d = data(self.hwnd);
                unsafe { Shell_NotifyIconW(NIM_DELETE, &d) };
            }
        }

        pub(crate) fn tick(&mut self, now: Instant) -> Option<Instant> {
            if self.life.expire(now) {
                let d = data(self.hwnd);
                unsafe { Shell_NotifyIconW(NIM_DELETE, &d) };
            }
            self.life.next()
        }
    }

    impl Drop for Tray {
        fn drop(&mut self) {
            self.clear();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TITLE_UNITS: usize = 64;
    const BODY_UNITS: usize = 256;

    fn at(s: u64) -> Instant {
        static BASE: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
        *BASE.get_or_init(Instant::now) + Duration::from_secs(s)
    }

    #[test]
    fn the_texts_are_the_linux_notifications() {
        let a = notice(true, false, Attention::Ask, "api").unwrap();
        assert_eq!(a.body, "Claude Code asks you something");
        assert_eq!(a.title, format!("{} — api", haetty_proto::product::display_name()));
        let w = notice(true, false, Attention::Wait, "api").unwrap();
        assert_eq!(w.body, "Claude Code is waiting for you");
        assert_eq!(w.title, a.title);
    }

    #[test]
    fn nothing_is_shown_when_off_focused_or_without_attention() {
        assert_eq!(notice(false, false, Attention::Ask, "t"), None);
        assert_eq!(notice(true, true, Attention::Ask, "t"), None);
        assert_eq!(notice(true, true, Attention::Wait, "t"), None);
        assert_eq!(notice(true, false, Attention::None, "t"), None);
    }

    #[test]
    fn text_that_fits_is_kept_and_long_text_is_cut_with_room_for_the_end() {
        assert_eq!(fit("abc", 8), "abc".encode_utf16().collect::<Vec<_>>());
        let long = "x".repeat(300);
        let cut = fit(&long, BODY_UNITS);
        assert_eq!(cut.len(), BODY_UNITS - 1);
        assert_eq!(*cut.last().unwrap(), 0x2026);
        assert!(fit(&long, TITLE_UNITS).len() < TITLE_UNITS);
    }

    #[test]
    fn a_cut_never_splits_a_surrogate_pair_or_leaves_a_lone_half() {
        let text = "😀".repeat(40);
        for units in [8usize, 9, 10, 64] {
            let cut = fit(&text, units);
            assert!(cut.len() < units);
            let s = String::from_utf16(&cut).unwrap();
            assert!(s.ends_with('…'), "{s}");
        }
    }

    #[test]
    fn the_icon_is_added_once_and_a_second_notice_only_renews_it() {
        let mut l = Lifetime::default();
        assert!(l.show(at(0)));
        assert!(!l.show(at(3)));
        assert_eq!(l.next(), Some(at(3) + SHOWN_FOR));
    }

    #[test]
    fn the_icon_goes_when_its_time_is_up_and_not_before() {
        let mut l = Lifetime::default();
        l.show(at(0));
        assert!(!l.expire(at(0) + SHOWN_FOR - Duration::from_millis(1)));
        assert!(l.expire(at(0) + SHOWN_FOR));
        assert_eq!(l.next(), None);
        assert!(!l.expire(at(100)));
    }

    #[test]
    fn focus_removes_it_once_and_a_later_notice_adds_it_again() {
        let mut l = Lifetime::default();
        assert!(!l.clear());
        l.show(at(0));
        assert!(l.clear());
        assert!(!l.clear());
        assert!(l.show(at(1)));
    }
}
