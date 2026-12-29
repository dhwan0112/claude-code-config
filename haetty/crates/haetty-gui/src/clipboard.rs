use copypasta::ClipboardProvider;
use winit::window::Window;

type Provider = Option<Box<dyn ClipboardProvider>>;
type Failure = Box<dyn std::error::Error + Send + Sync + 'static>;

pub struct Clipboard {
    inner: Provider,
    primary: Provider,
}

#[derive(Default)]
struct Memory(String);

impl ClipboardProvider for Memory {
    fn get_contents(&mut self) -> Result<String, Failure> {
        Ok(self.0.clone())
    }

    fn set_contents(&mut self, text: String) -> Result<(), Failure> {
        self.0 = text;
        Ok(())
    }
}

fn kept_in_memory(get: impl Fn(&str) -> Option<std::ffi::OsString>) -> bool {
    get("HAETTY_TEST_TMP").is_some_and(|v| !v.is_empty()) && get("HAETTY_TEST_CLIPBOARD").is_some_and(|v| v == "memory")
}

impl Clipboard {
    pub fn new(window: &Window) -> Self {
        if kept_in_memory(|k| std::env::var_os(k)) {
            log::info!("clipboard: this window's memory (a test)");
            let primary: Provider = if cfg!(windows) { None } else { Some(Box::<Memory>::default()) };
            return Clipboard { inner: Some(Box::<Memory>::default()), primary };
        }
        let (inner, primary) = Self::open(window);
        if inner.is_none() {
            log::warn!("clipboard unavailable");
        }
        if primary.is_none() {
            log::info!("no primary selection");
        }
        Clipboard { inner, primary }
    }

    #[cfg(all(unix, not(target_os = "macos")))]
    fn open(window: &Window) -> (Provider, Provider) {
        use copypasta::x11_clipboard::{Clipboard as X11Clipboard, Primary, X11ClipboardContext};
        use winit::raw_window_handle::{HasDisplayHandle, RawDisplayHandle};
        if let Ok(handle) = window.display_handle() {
            if let RawDisplayHandle::Wayland(wl) = handle.as_raw() {
                // SAFETY: the display pointer comes from the live winit window,
                // and the clipboard is dropped together with the window state.
                let (primary, clip) =
                    unsafe { copypasta::wayland_clipboard::create_clipboards_from_external(wl.display.as_ptr()) };
                log::info!("clipboard: wayland");
                return (Some(Box::new(clip)), Some(Box::new(primary)));
            }
        }
        let clip: Provider = match X11ClipboardContext::<X11Clipboard>::new() {
            Ok(c) => {
                log::info!("clipboard: x11");
                Some(Box::new(c))
            }
            Err(e) => {
                log::warn!("x11 clipboard: {e}");
                None
            }
        };
        let primary: Provider = match X11ClipboardContext::<Primary>::new() {
            Ok(c) => Some(Box::new(c)),
            Err(e) => {
                log::warn!("x11 primary selection: {e}");
                None
            }
        };
        (clip, primary)
    }

    #[cfg(not(all(unix, not(target_os = "macos"))))]
    fn open(_window: &Window) -> (Provider, Provider) {
        match copypasta::ClipboardContext::new() {
            Ok(c) => (Some(Box::new(c)), None),
            Err(e) => {
                log::warn!("clipboard: {e}");
                (None, None)
            }
        }
    }

    pub fn set(&mut self, text: String) {
        write(&mut self.inner, text, "clipboard");
    }

    pub fn get(&mut self) -> Option<String> {
        read(&mut self.inner, "clipboard")
    }

    pub fn set_primary(&mut self, text: String) {
        write(&mut self.primary, text, "primary selection");
    }

    pub fn get_primary(&mut self) -> Option<String> {
        read(&mut self.primary, "primary selection")
    }
}

fn write(p: &mut Provider, text: String, what: &str) {
    if let Some(c) = p.as_mut() {
        if let Err(e) = c.set_contents(text) {
            log::warn!("{what} write: {e}");
        }
    }
}

fn read(p: &mut Provider, what: &str) -> Option<String> {
    match p.as_mut()?.get_contents() {
        Ok(s) => Some(s),
        Err(e) => {
            log::warn!("{what} read: {e}");
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_test_run_keeps_the_clipboard_in_memory() {
        let with = |vars: &'static [(&str, &str)]| {
            kept_in_memory(move |k| vars.iter().find(|(n, _)| *n == k).map(|(_, v)| v.into()))
        };
        assert!(with(&[("HAETTY_TEST_TMP", "t"), ("HAETTY_TEST_CLIPBOARD", "memory")]));
        assert!(!with(&[("HAETTY_TEST_CLIPBOARD", "memory")]));
        assert!(!with(&[("HAETTY_TEST_TMP", ""), ("HAETTY_TEST_CLIPBOARD", "memory")]));
        assert!(!with(&[("HAETTY_TEST_TMP", "t")]));
        assert!(!with(&[("HAETTY_TEST_TMP", "t"), ("HAETTY_TEST_CLIPBOARD", "1")]));
        let mut c = Clipboard { inner: Some(Box::<Memory>::default()), primary: None };
        c.set("alpha".into());
        assert_eq!(c.get().as_deref(), Some("alpha"));
        assert_eq!(c.get_primary(), None);
    }
}
