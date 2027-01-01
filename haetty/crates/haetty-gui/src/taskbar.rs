use core::ffi::c_void;

use haetty_update::layout::Form;

const RELAUNCH_COMMAND: u32 = 2;
const RELAUNCH_ICON: u32 = 3;
const RELAUNCH_NAME: u32 = 4;
const APP_ID: u32 = 5;
const VT_EMPTY: u16 = 0;
const VT_LPWSTR: u16 = 31;

#[repr(C)]
struct Guid(u32, u16, u16, [u8; 8]);

#[repr(C)]
struct Key {
    set: Guid,
    id: u32,
}

#[repr(C)]
struct Value {
    kind: u16,
    reserved: [u16; 3],
    text: *mut u16,
    rest: *mut c_void,
}

type Method = unsafe extern "system" fn(*mut Store) -> i32;

#[repr(C)]
struct Methods {
    query_interface: Method,
    add_ref: Method,
    release: Method,
    get_count: Method,
    get_at: Method,
    get_value: unsafe extern "system" fn(*mut Store, *const Key, *mut Value) -> i32,
    set_value: unsafe extern "system" fn(*mut Store, *const Key, *const Value) -> i32,
    commit: Method,
}

#[repr(C)]
struct Store {
    methods: *const Methods,
}

const STORE: Guid = Guid(0x886d_8eeb, 0x8cf2, 0x4446, [0x8d, 0x02, 0xcd, 0xba, 0x1d, 0xbd, 0xcf, 0x99]);

fn key(id: u32) -> Key {
    Key { set: Guid(0x9f4c_2855, 0x9f79, 0x4b39, [0xa8, 0xd0, 0xe1, 0xd4, 0x2d, 0xe1, 0xd5, 0xf3]), id }
}

#[link(name = "shell32")]
extern "system" {
    fn SHGetPropertyStoreForWindow(window: *mut c_void, interface: *const Guid, store: *mut *mut Store) -> i32;
}

fn with_store<T>(window: isize, f: impl FnOnce(*mut Store, &Methods) -> T) -> Result<T, i32> {
    let mut store: *mut Store = std::ptr::null_mut();
    // SAFETY: `STORE` and `store` outlive the call; a window handle that is gone gives an error.
    let hr = unsafe { SHGetPropertyStoreForWindow(window as *mut c_void, &STORE, &mut store) };
    if hr < 0 || store.is_null() {
        return Err(hr);
    }
    // SAFETY: on success `store` is an IPropertyStore whose first field is its method table; it is released once, after the last use.
    unsafe {
        let methods = &*(*store).methods;
        let out = f(store, methods);
        (methods.release)(store);
        Ok(out)
    }
}

fn put(window: isize, id: u32, text: Option<&str>) -> Result<(), i32> {
    let mut wide: Vec<u16> = text.unwrap_or_default().encode_utf16().chain(Some(0)).collect();
    let value = Value {
        kind: if text.is_some() { VT_LPWSTR } else { VT_EMPTY },
        reserved: [0; 3],
        text: if text.is_some() { wide.as_mut_ptr() } else { std::ptr::null_mut() },
        rest: std::ptr::null_mut(),
    };
    // SAFETY: the key, the value and its NUL-terminated text outlive the call, which copies them.
    let hr = with_store(window, |store, m| unsafe { (m.set_value)(store, &key(id), &value) })?;
    if hr < 0 {
        return Err(hr);
    }
    Ok(())
}

pub fn properties(form: &Form, app_id: &str, name: &str) -> Option<[(u32, String); 4]> {
    let Form::Versioned { .. } = form else { return None };
    let exe = crate::updater::plain_launcher(form).display().to_string();
    Some([
        (RELAUNCH_COMMAND, format!("\"{exe}\"")),
        (RELAUNCH_NAME, name.to_string()),
        (RELAUNCH_ICON, format!("{exe},-{}", crate::icon::RESOURCE)),
        (APP_ID, app_id.to_string()),
    ])
}

pub struct Pinned {
    window: isize,
}

impl Pinned {
    pub fn set(window: isize, properties: &[(u32, String)]) -> Option<Pinned> {
        let pinned = Pinned { window };
        for (id, text) in properties {
            if let Err(hr) = put(window, *id, Some(text)) {
                log::warn!("taskbar: window property {id}: HRESULT {hr:#x}");
                return None;
            }
        }
        Some(pinned)
    }

    pub fn of(window: &winit::window::Window, form: &Form) -> Option<Pinned> {
        use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
        let id = haetty_proto::product::app_id();
        let properties = properties(form, &id, &haetty_proto::product::display_name())?;
        let RawWindowHandle::Win32(handle) = window.window_handle().ok()?.as_raw() else { return None };
        Pinned::set(handle.hwnd.get(), &properties)
    }
}

impl Drop for Pinned {
    fn drop(&mut self) {
        for id in [APP_ID, RELAUNCH_COMMAND, RELAUNCH_NAME, RELAUNCH_ICON] {
            let _ = put(self.window, id, None);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use haetty_update::layout;
    use std::path::PathBuf;

    #[link(name = "user32")]
    extern "system" {
        fn CreateWindowExW(
            ex: u32,
            class: *const u16,
            name: *const u16,
            style: u32,
            x: i32,
            y: i32,
            w: i32,
            h: i32,
            parent: *mut c_void,
            menu: *mut c_void,
            instance: *mut c_void,
            param: *mut c_void,
        ) -> *mut c_void;
        fn DestroyWindow(window: *mut c_void) -> i32;
        fn IsWindowVisible(window: *mut c_void) -> i32;
    }

    #[link(name = "ole32")]
    extern "system" {
        fn PropVariantClear(value: *mut Value) -> i32;
    }

    fn get(window: isize, id: u32) -> Option<String> {
        let mut v = Value { kind: 0, reserved: [0; 3], text: std::ptr::null_mut(), rest: std::ptr::null_mut() };
        // SAFETY: the key and the value outlive the call.
        let hr = with_store(window, |store, m| unsafe { (m.get_value)(store, &key(id), &mut v) }).expect("store");
        assert!(hr >= 0, "GetValue {id}: {hr:#x}");
        if v.kind != VT_LPWSTR {
            return None;
        }
        // SAFETY: a VT_LPWSTR value holds a NUL-terminated string, read before the value is cleared once.
        unsafe {
            let n = (0..).take_while(|&i| *v.text.add(i) != 0).count();
            let text = String::from_utf16_lossy(std::slice::from_raw_parts(v.text, n));
            PropVariantClear(&mut v);
            Some(text)
        }
    }

    fn versioned() -> Form {
        let opt = PathBuf::from(r"C:\Users\me\AppData\Local\Programs\haetty");
        Form::Versioned { link: opt.join("current"), opt, current: "0.14.0-aaaaaaaaaaaa".into() }
    }

    #[test]
    fn an_installed_window_is_started_again_through_current() {
        let p = properties(&versioned(), "io.example.app", "haetty").expect("properties");
        let exe = r"C:\Users\me\AppData\Local\Programs\haetty\current\haetty.exe";
        assert_eq!(
            p,
            [
                (RELAUNCH_COMMAND, format!("\"{exe}\"")),
                (RELAUNCH_NAME, "haetty".into()),
                (RELAUNCH_ICON, format!("{exe},-1")),
                (APP_ID, "io.example.app".into()),
            ]
        );
        for other in [Form::Dev("x".into()), Form::NoWrite("x".into()), Form::Single { exe: r"C:\t\haetty.exe".into() }]
        {
            assert_eq!(properties(&other, "io.example.app", "haetty"), None, "{other:?}");
        }
    }

    #[test]
    fn a_window_carries_the_properties_until_they_are_dropped() {
        let class: Vec<u16> = "STATIC\0".encode_utf16().collect();
        let null = std::ptr::null_mut();
        // SAFETY: the class name is NUL-terminated and outlives the call; a window without WS_VISIBLE is never shown.
        let window =
            unsafe { CreateWindowExW(0, class.as_ptr(), class.as_ptr(), 0, 0, 0, 10, 10, null, null, null, null) };
        assert!(!window.is_null());
        // SAFETY: `window` was made above by this thread.
        assert_eq!(unsafe { IsWindowVisible(window) }, 0);
        let root = haetty_testkit::run_dir("taskbar-installed");
        let opt = root.join("Programs").join("haetty");
        let version = "0.14.0-aaaaaaaaaaaa";
        std::fs::create_dir_all(opt.join(version)).unwrap();
        std::fs::write(opt.join(version).join("INSTALLED"), "version=0.14.0\n").unwrap();
        std::fs::write(opt.join(version).join(layout::exe_name()), "").unwrap();
        let link = opt.join("current");
        layout::activate(&opt, &link, version).unwrap();
        let form = layout::detect(&link.join(layout::exe_name()), "");
        let exe = link.join(layout::exe_name()).display().to_string();
        let p = properties(&form, "io.example.haetty.test", "haetty").expect("an installed form");
        let pinned = Pinned::set(window as isize, &p).expect("set");
        let mut read = vec![];
        for (id, text) in &p {
            read.extend(get(window as isize, *id));
            assert_eq!(read.last(), Some(text), "property {id}");
        }
        assert_eq!(read[0], format!("\"{exe}\""), "a plain path, as the taskbar writes it");
        assert_eq!(read[2], format!("{exe},-1"));
        drop(pinned);
        for (id, _) in &p {
            assert_eq!(get(window as isize, *id), None, "property {id} after the drop");
        }
        // SAFETY: `window` was made above by this thread and is destroyed once.
        assert_ne!(unsafe { DestroyWindow(window) }, 0);
        assert!(Pinned::set(window as isize, &p).is_none(), "a window that is gone");
        std::fs::remove_dir(&link).unwrap();
        haetty_testkit::remove_dir_all(&root);
    }
}
