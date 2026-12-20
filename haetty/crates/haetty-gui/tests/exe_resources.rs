#![cfg(windows)]

use std::ffi::c_void;
use std::os::windows::ffi::OsStrExt;
use std::path::Path;

#[link(name = "kernel32")]
extern "system" {
    fn LoadLibraryExW(name: *const u16, file: *mut c_void, flags: u32) -> *mut c_void;
    fn FindResourceW(module: *mut c_void, name: *const u16, kind: *const u16) -> *mut c_void;
    fn FreeLibrary(module: *mut c_void) -> i32;
}

#[link(name = "version", kind = "raw-dylib")]
extern "system" {
    fn GetFileVersionInfoSizeW(name: *const u16, handle: *mut u32) -> u32;
    fn GetFileVersionInfoW(name: *const u16, handle: u32, len: u32, data: *mut c_void) -> i32;
    fn VerQueryValueW(block: *const c_void, sub: *const u16, out: *mut *mut c_void, len: *mut u32) -> i32;
}

fn wide(s: &std::ffi::OsStr) -> Vec<u16> {
    s.encode_wide().chain(Some(0)).collect()
}

fn has_icon_group_1(exe: &Path) -> bool {
    const LOAD_LIBRARY_AS_DATAFILE: u32 = 0x2;
    const LOAD_LIBRARY_AS_IMAGE_RESOURCE: u32 = 0x20;
    const RT_GROUP_ICON: usize = 14;
    let name = wide(exe.as_os_str());
    // SAFETY: `name` is NUL-terminated; the module is only read as data and freed below.
    let module = unsafe {
        LoadLibraryExW(name.as_ptr(), std::ptr::null_mut(), LOAD_LIBRARY_AS_DATAFILE | LOAD_LIBRARY_AS_IMAGE_RESOURCE)
    };
    assert!(!module.is_null(), "{} could not be opened for its resources", exe.display());
    // SAFETY: integer resource ids are passed as pointers by the API's contract.
    let found =
        unsafe { FindResourceW(module, std::ptr::without_provenance(1), std::ptr::without_provenance(RT_GROUP_ICON)) };
    // SAFETY: `module` came from LoadLibraryExW above.
    unsafe { FreeLibrary(module) };
    !found.is_null()
}

fn version_string(exe: &Path, key: &str) -> Option<String> {
    let name = wide(exe.as_os_str());
    let mut handle = 0u32;
    // SAFETY: `name` is NUL-terminated and `handle` is a valid out pointer.
    let size = unsafe { GetFileVersionInfoSizeW(name.as_ptr(), &mut handle) };
    if size == 0 {
        return None;
    }
    let mut block = vec![0u8; size as usize];
    // SAFETY: `block` holds `size` bytes as the API asked for.
    if unsafe { GetFileVersionInfoW(name.as_ptr(), 0, size, block.as_mut_ptr().cast()) } == 0 {
        return None;
    }
    let sub = wide(std::ffi::OsStr::new(&format!("\\StringFileInfo\\040904b0\\{key}")));
    let mut out: *mut c_void = std::ptr::null_mut();
    let mut len = 0u32;
    // SAFETY: `block` is the version block read above, `sub` is NUL-terminated.
    if unsafe { VerQueryValueW(block.as_ptr().cast(), sub.as_ptr(), &mut out, &mut len) } == 0 || out.is_null() {
        return None;
    }
    // SAFETY: on success `out` points at `len` UTF-16 units inside `block`.
    let text = unsafe { std::slice::from_raw_parts(out.cast::<u16>(), len as usize) };
    Some(String::from_utf16_lossy(text).trim_end_matches('\0').to_string())
}

#[test]
fn the_check_tells_an_exe_without_the_icon_from_one_with_it() {
    let this = std::env::current_exe().unwrap();
    assert!(!has_icon_group_1(&this), "a test binary is linked without the icon resource");
    assert_eq!(version_string(&this, "FileDescription"), None);
}

#[test]
fn haetty_exe_carries_the_icon_and_names_itself_for_the_taskbar() {
    let exe = Path::new(env!("CARGO_BIN_EXE_haetty"));
    assert!(has_icon_group_1(exe), "{} has no icon group 1 (was windres missing?)", exe.display());
    let name = haetty_proto::product::DISPLAY_NAME;
    assert_eq!(version_string(exe, "FileDescription").as_deref(), Some(name));
    assert_eq!(version_string(exe, "ProductName").as_deref(), Some(name));
    assert_eq!(version_string(exe, "OriginalFilename").as_deref(), Some("haetty.exe"));
    assert_eq!(version_string(exe, "ProductVersion").as_deref(), Some(env!("HAETTY_BUILD_VERSION")));
}
