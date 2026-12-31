use std::ffi::{c_char, c_int, c_void, CStr};
use std::io;
use std::os::fd::{IntoRawFd, OwnedFd};
use std::ptr;
use std::sync::atomic::{AtomicPtr, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use haetty_proto::desktop::{CursorPos, Rect};
use libloading::{Library, Symbol};

use super::source::{Captured, Source};

const LIBRARY: &str = "libpipewire-0.3.so.0";

const POD_ID: u32 = 3;
const POD_INT: u32 = 4;
const POD_RECTANGLE: u32 = 10;
const POD_FRACTION: u32 = 11;
const POD_OBJECT: u32 = 15;
const POD_CHOICE: u32 = 19;

const CHOICE_RANGE: u32 = 1;
const CHOICE_ENUM: u32 = 3;
const CHOICE_FLAGS: u32 = 4;

const OBJECT_FORMAT: u32 = 0x40003;
const OBJECT_PARAM_BUFFERS: u32 = 0x40004;
const OBJECT_PARAM_META: u32 = 0x40005;

const PARAM_ENUM_FORMAT: u32 = 3;
const PARAM_FORMAT: u32 = 4;
const PARAM_BUFFERS: u32 = 5;
const PARAM_META: u32 = 6;

const KEY_MEDIA_TYPE: u32 = 1;
const KEY_MEDIA_SUBTYPE: u32 = 2;
const KEY_VIDEO_FORMAT: u32 = 0x20001;
const KEY_VIDEO_SIZE: u32 = 0x20003;
const KEY_VIDEO_FRAMERATE: u32 = 0x20004;
const KEY_BUFFERS_DATA_TYPE: u32 = 6;
const KEY_META_TYPE: u32 = 1;
const KEY_META_SIZE: u32 = 2;

const MEDIA_TYPE_VIDEO: u32 = 2;
const MEDIA_SUBTYPE_RAW: u32 = 1;

const FORMAT_RGBX: u32 = 7;
const FORMAT_BGRX: u32 = 8;
const FORMAT_RGBA: u32 = 11;
const FORMAT_BGRA: u32 = 12;

const DATA_MEM_PTR: u32 = 1;
const DATA_MEM_FD: u32 = 2;
const DATA_DMA_BUF: u32 = 3;

const META_HEADER: u32 = 1;
const META_VIDEO_DAMAGE: u32 = 3;
const META_CURSOR: u32 = 5;

const HEADER_SIZE: i32 = 32;
const REGION_SIZE: usize = 16;
const CURSOR_FIXED_SIZE: i32 = 28 + 20;

const STATE_ERROR: c_int = -1;
const STATE_UNCONNECTED: c_int = 0;
const STATE_PAUSED: c_int = 2;

const DIRECTION_INPUT: c_int = 0;
const FLAG_AUTOCONNECT: u32 = 1;
const FLAG_MAP_BUFFERS: u32 = 4;

const MAX_DEQUEUE: usize = 64;
const MAX_METAS: u32 = 32;
const MAX_DAMAGE_RECTS: usize = 64;
const MAX_FRAME_BYTES: usize = 256 << 20;
const MAX_POD_BYTES: usize = 1 << 16;

fn pod(kind: u32, body: &[u8]) -> Vec<u8> {
    let mut v = Vec::with_capacity(8 + body.len() + 7);
    v.extend_from_slice(&(body.len() as u32).to_ne_bytes());
    v.extend_from_slice(&kind.to_ne_bytes());
    v.extend_from_slice(body);
    while v.len() % 8 != 0 {
        v.push(0);
    }
    v
}

fn pod_id(v: u32) -> Vec<u8> {
    pod(POD_ID, &v.to_ne_bytes())
}

fn pod_int(v: i32) -> Vec<u8> {
    pod(POD_INT, &v.to_ne_bytes())
}

fn words(values: &[u32]) -> Vec<u8> {
    values.iter().flat_map(|v| v.to_ne_bytes()).collect()
}

fn choice(kind: u32, child_type: u32, child_size: u32, values: &[u32]) -> Vec<u8> {
    let mut body = words(&[kind, 0, child_size, child_type]);
    body.extend_from_slice(&words(values));
    pod(POD_CHOICE, &body)
}

fn property(key: u32, value: Vec<u8>) -> Vec<u8> {
    let mut v = words(&[key, 0]);
    v.extend_from_slice(&value);
    v
}

fn object(kind: u32, id: u32, props: Vec<Vec<u8>>) -> Vec<u8> {
    let mut body = words(&[kind, id]);
    for p in props {
        body.extend_from_slice(&p);
    }
    pod(POD_OBJECT, &body)
}

fn enum_format() -> Vec<u8> {
    object(
        OBJECT_FORMAT,
        PARAM_ENUM_FORMAT,
        vec![
            property(KEY_MEDIA_TYPE, pod_id(MEDIA_TYPE_VIDEO)),
            property(KEY_MEDIA_SUBTYPE, pod_id(MEDIA_SUBTYPE_RAW)),
            property(
                KEY_VIDEO_FORMAT,
                choice(CHOICE_ENUM, POD_ID, 4, &[FORMAT_BGRX, FORMAT_BGRX, FORMAT_BGRA, FORMAT_RGBX, FORMAT_RGBA]),
            ),
            property(KEY_VIDEO_SIZE, choice(CHOICE_RANGE, POD_RECTANGLE, 8, &[1920, 1080, 1, 1, 16384, 16384])),
            property(KEY_VIDEO_FRAMERATE, choice(CHOICE_RANGE, POD_FRACTION, 8, &[60, 1, 0, 1, 240, 1])),
        ],
    )
}

fn buffers_param() -> Vec<u8> {
    let mask = (1u32 << DATA_MEM_PTR) | (1u32 << DATA_MEM_FD);
    object(
        OBJECT_PARAM_BUFFERS,
        PARAM_BUFFERS,
        vec![property(KEY_BUFFERS_DATA_TYPE, choice(CHOICE_FLAGS, POD_INT, 4, &[mask]))],
    )
}

fn meta_param(kind: u32, size: i32) -> Vec<u8> {
    object(
        OBJECT_PARAM_META,
        PARAM_META,
        vec![property(KEY_META_TYPE, pod_id(kind)), property(KEY_META_SIZE, pod_int(size))],
    )
}

fn meta_range_param(kind: u32, default: i32, min: i32, max: i32) -> Vec<u8> {
    let sizes = [default as u32, min as u32, max as u32];
    object(
        OBJECT_PARAM_META,
        PARAM_META,
        vec![property(KEY_META_TYPE, pod_id(kind)), property(KEY_META_SIZE, choice(CHOICE_RANGE, POD_INT, 4, &sizes))],
    )
}

fn after_format_params() -> Vec<Vec<u8>> {
    let region = REGION_SIZE as i32;
    let cursor = |side: i32| CURSOR_FIXED_SIZE + side * side * 4;
    vec![
        buffers_param(),
        meta_param(META_HEADER, HEADER_SIZE),
        meta_range_param(META_VIDEO_DAMAGE, region * 16, region, region * 16),
        meta_range_param(META_CURSOR, cursor(64), cursor(1), cursor(1024)),
    ]
}

fn aligned(bytes: &[u8]) -> Vec<u64> {
    bytes
        .chunks(8)
        .map(|c| {
            let mut a = [0u8; 8];
            a[..c.len()].copy_from_slice(c);
            u64::from_ne_bytes(a)
        })
        .collect()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Negotiated {
    format: u32,
    width: u32,
    height: u32,
}

fn rd32(b: &[u8], at: usize) -> Option<u32> {
    let s = b.get(at..at.checked_add(4)?)?;
    Some(u32::from_ne_bytes([s[0], s[1], s[2], s[3]]))
}

fn parse_format(pod_bytes: &[u8]) -> Option<Negotiated> {
    let size = rd32(pod_bytes, 0)? as usize;
    if rd32(pod_bytes, 4)? != POD_OBJECT || size < 8 {
        return None;
    }
    let body = pod_bytes.get(8..8usize.checked_add(size)?)?;
    let mut at = 8;
    let mut format = None;
    let mut dims = None;
    while at + 16 <= body.len() {
        let key = rd32(body, at)?;
        let psize = rd32(body, at + 8)? as usize;
        let ptype = rd32(body, at + 12)?;
        let value = body.get(at + 16..at.checked_add(16)?.checked_add(psize)?)?;
        match (key, ptype) {
            (KEY_VIDEO_FORMAT, POD_ID) => format = rd32(value, 0),
            (KEY_VIDEO_SIZE, POD_RECTANGLE) => dims = Some((rd32(value, 0)?, rd32(value, 4)?)),
            _ => {}
        }
        at += 16 + psize.div_ceil(8) * 8;
    }
    let (width, height) = dims?;
    Some(Negotiated { format: format?, width, height })
}

fn copy_rows(n: Negotiated, src: &[u8], src_stride: usize, dst: &mut Vec<u8>) -> bool {
    let (w, h) = (n.width as usize, n.height as usize);
    let row = w.saturating_mul(4);
    if w == 0 || h == 0 || row.checked_mul(h).is_none_or(|t| t > MAX_FRAME_BYTES) || src_stride < row {
        return false;
    }
    let swap = match n.format {
        FORMAT_BGRX | FORMAT_BGRA => false,
        FORMAT_RGBX | FORMAT_RGBA => true,
        _ => return false,
    };
    if src.len() < (h - 1) * src_stride + row {
        return false;
    }
    dst.clear();
    dst.reserve(row * h);
    for y in 0..h {
        let line = &src[y * src_stride..y * src_stride + row];
        let at = dst.len();
        dst.extend_from_slice(line);
        if swap {
            let (pixels, _) = dst[at..].as_chunks_mut::<4>();
            for px in pixels {
                px.swap(0, 2);
            }
        }
    }
    true
}

fn regions(bytes: &[u8], width: u32, height: u32) -> Option<Vec<Rect>> {
    let mut out = Vec::new();
    for r in bytes.as_chunks::<REGION_SIZE>().0 {
        let x = i64::from(rd32(r, 0)? as i32);
        let y = i64::from(rd32(r, 4)? as i32);
        let w = i64::from(rd32(r, 8)?);
        let h = i64::from(rd32(r, 12)?);
        if w == 0 || h == 0 {
            break;
        }
        let x0 = x.max(0);
        let y0 = y.max(0);
        let x1 = (x + w).min(i64::from(width));
        let y1 = (y + h).min(i64::from(height));
        if x1 > x0 && y1 > y0 {
            out.push(Rect { x: x0 as u16, y: y0 as u16, w: (x1 - x0) as u16, h: (y1 - y0) as u16 });
        }
        if out.len() > MAX_DAMAGE_RECTS {
            return None;
        }
    }
    if out.is_empty() {
        None
    } else {
        Some(out)
    }
}

fn merge_damage(a: Option<Vec<Rect>>, b: Option<Vec<Rect>>) -> Option<Vec<Rect>> {
    let mut a = a?;
    a.extend(b?);
    if a.len() > MAX_DAMAGE_RECTS {
        None
    } else {
        Some(a)
    }
}

fn cursor_from(bytes: &[u8]) -> Option<CursorPos> {
    let id = rd32(bytes, 0)?;
    if id == 0 {
        return Some(CursorPos { x: 0, y: 0, visible: false });
    }
    Some(CursorPos { x: rd32(bytes, 8)? as i32, y: rd32(bytes, 12)? as i32, visible: true })
}

#[repr(C)]
struct SpaChunk {
    offset: u32,
    size: u32,
    stride: i32,
    flags: i32,
}

#[repr(C)]
struct SpaData {
    kind: u32,
    _flags: u32,
    _fd: i64,
    _mapoffset: u32,
    maxsize: u32,
    data: *mut c_void,
    chunk: *mut SpaChunk,
}

#[repr(C)]
struct SpaMeta {
    kind: u32,
    size: u32,
    data: *mut c_void,
}

#[repr(C)]
struct SpaBuffer {
    n_metas: u32,
    n_datas: u32,
    metas: *mut SpaMeta,
    datas: *mut SpaData,
}

#[repr(C)]
struct PwBuffer {
    buffer: *mut SpaBuffer,
}

type VoidFn = Option<unsafe extern "C" fn(*mut c_void)>;

#[repr(C)]
struct StreamEvents {
    version: u32,
    _destroy: VoidFn,
    state_changed: Option<unsafe extern "C" fn(*mut c_void, c_int, c_int, *const c_char)>,
    _control_info: Option<unsafe extern "C" fn(*mut c_void, u32, *const c_void)>,
    _io_changed: Option<unsafe extern "C" fn(*mut c_void, u32, *mut c_void, u32)>,
    param_changed: Option<unsafe extern "C" fn(*mut c_void, u32, *const c_void)>,
    _add_buffer: Option<unsafe extern "C" fn(*mut c_void, *mut c_void)>,
    _remove_buffer: Option<unsafe extern "C" fn(*mut c_void, *mut c_void)>,
    process: VoidFn,
    _drained: VoidFn,
    _command: Option<unsafe extern "C" fn(*mut c_void, *const c_void)>,
    _trigger_done: VoidFn,
}

#[derive(Clone, Copy)]
struct Api {
    init: unsafe extern "C" fn(*mut c_int, *mut c_void),
    loop_new: unsafe extern "C" fn(*const c_char, *const c_void) -> *mut c_void,
    loop_get: unsafe extern "C" fn(*mut c_void) -> *mut c_void,
    loop_start: unsafe extern "C" fn(*mut c_void) -> c_int,
    loop_stop: unsafe extern "C" fn(*mut c_void),
    loop_lock: unsafe extern "C" fn(*mut c_void),
    loop_unlock: unsafe extern "C" fn(*mut c_void),
    loop_destroy: unsafe extern "C" fn(*mut c_void),
    context_new: unsafe extern "C" fn(*mut c_void, *mut c_void, usize) -> *mut c_void,
    context_connect_fd: unsafe extern "C" fn(*mut c_void, c_int, *mut c_void, usize) -> *mut c_void,
    context_destroy: unsafe extern "C" fn(*mut c_void),
    core_disconnect: unsafe extern "C" fn(*mut c_void) -> c_int,
    properties_new: unsafe extern "C" fn(*const c_char, ...) -> *mut c_void,
    properties_set: unsafe extern "C" fn(*mut c_void, *const c_char, *const c_char) -> c_int,
    stream_new: unsafe extern "C" fn(*mut c_void, *const c_char, *mut c_void) -> *mut c_void,
    stream_add_listener: unsafe extern "C" fn(*mut c_void, *mut c_void, *const StreamEvents, *mut c_void),
    stream_connect: unsafe extern "C" fn(*mut c_void, c_int, u32, u32, *mut *const c_void, u32) -> c_int,
    stream_destroy: unsafe extern "C" fn(*mut c_void),
    stream_dequeue: unsafe extern "C" fn(*mut c_void) -> *mut PwBuffer,
    stream_queue: unsafe extern "C" fn(*mut c_void, *mut PwBuffer) -> c_int,
    stream_update_params: unsafe extern "C" fn(*mut c_void, *mut *const c_void, u32) -> c_int,
}

unsafe fn load<T: Copy>(lib: &Library, name: &'static [u8]) -> io::Result<T> {
    // SAFETY: the caller names a C function whose signature is T, and T is copied out while lib is alive.
    let sym: Symbol<T> = unsafe { lib.get(name) }.map_err(|e| {
        io::Error::new(
            io::ErrorKind::Unsupported,
            format!("{LIBRARY} lacks {}: {e}", String::from_utf8_lossy(&name[..name.len() - 1])),
        )
    })?;
    Ok(*sym)
}

impl Api {
    fn load_from(name: &str) -> io::Result<(Library, Api)> {
        // SAFETY: loading libpipewire runs its initialisers, which are written for exactly this use.
        let lib = unsafe { Library::new(name) }.map_err(|e| {
            io::Error::new(io::ErrorKind::NotFound, format!("PipeWire is not available on this machine ({name}): {e}"))
        })?;
        // SAFETY: each type below is the documented C signature of the named PipeWire 0.3 function.
        let api = unsafe {
            Api {
                init: load(&lib, b"pw_init\0")?,
                loop_new: load(&lib, b"pw_thread_loop_new\0")?,
                loop_get: load(&lib, b"pw_thread_loop_get_loop\0")?,
                loop_start: load(&lib, b"pw_thread_loop_start\0")?,
                loop_stop: load(&lib, b"pw_thread_loop_stop\0")?,
                loop_lock: load(&lib, b"pw_thread_loop_lock\0")?,
                loop_unlock: load(&lib, b"pw_thread_loop_unlock\0")?,
                loop_destroy: load(&lib, b"pw_thread_loop_destroy\0")?,
                context_new: load(&lib, b"pw_context_new\0")?,
                context_connect_fd: load(&lib, b"pw_context_connect_fd\0")?,
                context_destroy: load(&lib, b"pw_context_destroy\0")?,
                core_disconnect: load(&lib, b"pw_core_disconnect\0")?,
                properties_new: load(&lib, b"pw_properties_new\0")?,
                properties_set: load(&lib, b"pw_properties_set\0")?,
                stream_new: load(&lib, b"pw_stream_new\0")?,
                stream_add_listener: load(&lib, b"pw_stream_add_listener\0")?,
                stream_connect: load(&lib, b"pw_stream_connect\0")?,
                stream_destroy: load(&lib, b"pw_stream_destroy\0")?,
                stream_dequeue: load(&lib, b"pw_stream_dequeue_buffer\0")?,
                stream_queue: load(&lib, b"pw_stream_queue_buffer\0")?,
                stream_update_params: load(&lib, b"pw_stream_update_params\0")?,
            }
        };
        Ok((lib, api))
    }
}

fn now_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

struct State {
    pending: Option<Captured>,
    spare: Vec<u8>,
    format: Option<Negotiated>,
    cursor_update: Option<Option<CursorPos>>,
    last_cursor: Option<CursorPos>,
    carry: Option<Vec<Rect>>,
    error: Option<String>,
    seen_paused: bool,
}

struct Shared {
    state: Mutex<State>,
    cv: Condvar,
    stream: AtomicPtr<c_void>,
    api: Api,
}

fn lock_state(shared: &Shared) -> MutexGuard<'_, State> {
    shared.state.lock().unwrap_or_else(|p| p.into_inner())
}

fn meta_bytes(buf: &SpaBuffer, kind: u32) -> Option<&[u8]> {
    if buf.metas.is_null() || buf.n_metas == 0 {
        return None;
    }
    // SAFETY: PipeWire guarantees metas points at n_metas entries for as long as the buffer is dequeued.
    let metas = unsafe { std::slice::from_raw_parts(buf.metas, buf.n_metas.min(MAX_METAS) as usize) };
    let m = metas.iter().find(|m| m.kind == kind && !m.data.is_null())?;
    // SAFETY: a meta's data points at size bytes owned by the buffer.
    Some(unsafe { std::slice::from_raw_parts(m.data as *const u8, m.size as usize) })
}

struct Grabbed {
    data: Option<Vec<u8>>,
    damage: Option<Vec<Rect>>,
    cursor: Option<CursorPos>,
}

fn publish_into(st: &mut State, fmt: Negotiated, g: Grabbed, skipped: Option<Vec<Rect>>, stamp: u64) -> bool {
    match g.data {
        Some(data) => {
            let mut damage = merge_damage(skipped, g.damage);
            if let Some(old) = st.pending.take() {
                damage = merge_damage(damage, old.damage);
                st.spare = old.data;
            }
            let cursor = g.cursor.or(st.last_cursor.clone());
            st.last_cursor = cursor.clone();
            st.cursor_update = None;
            st.pending = Some(Captured {
                width: fmt.width,
                height: fmt.height,
                stride: fmt.width as usize * 4,
                data,
                damage,
                cursor,
                stamp_ms: stamp,
            });
            true
        }
        None => {
            st.carry = merge_damage(skipped, g.damage);
            let Some(c) = g.cursor else {
                return false;
            };
            if st.last_cursor.as_ref() == Some(&c) {
                return false;
            }
            st.last_cursor = Some(c.clone());
            match st.pending.as_mut() {
                Some(p) => p.cursor = Some(c),
                None => st.cursor_update = Some(Some(c)),
            }
            true
        }
    }
}

impl Shared {
    fn fail(&self, st: &mut State, why: String) {
        if st.error.is_none() {
            st.error = Some(why);
        }
        self.cv.notify_all();
    }

    fn grab(&self, st: &mut State, fmt: Negotiated, b: *mut PwBuffer, want_pixels: bool) -> Option<Grabbed> {
        // SAFETY: b came from pw_stream_dequeue_buffer and stays valid until it is queued again.
        let sb = unsafe { b.as_ref()?.buffer.as_ref()? };
        let cursor = meta_bytes(sb, META_CURSOR).and_then(cursor_from);
        let damage = meta_bytes(sb, META_VIDEO_DAMAGE).and_then(|m| regions(m, fmt.width, fmt.height));
        let nothing = Grabbed { data: None, damage: Some(Vec::new()), cursor };
        if sb.n_datas == 0 || sb.datas.is_null() {
            return Some(nothing);
        }
        // SAFETY: datas points at n_datas (at least one) entries while the buffer is dequeued.
        let d = unsafe { &*sb.datas };
        if d.kind == DATA_DMA_BUF {
            self.fail(st, "the screen-sharing stream sent a DMA-BUF although only shared memory was asked for".into());
            return None;
        }
        // SAFETY: a non-null chunk points at the buffer's spa_chunk.
        let Some(chunk) = (unsafe { d.chunk.as_ref() }) else {
            return Some(nothing);
        };
        if chunk.size == 0 {
            return Some(nothing);
        }
        if chunk.flags & 1 != 0 {
            return Some(Grabbed { data: None, damage, cursor: nothing.cursor });
        }
        if !want_pixels {
            return Some(Grabbed { data: None, damage, cursor: nothing.cursor });
        }
        if d.data.is_null() {
            self.fail(st, "the screen-sharing buffer is not mapped".into());
            return None;
        }
        let stride = if chunk.stride > 0 { chunk.stride as usize } else { fmt.width as usize * 4 };
        let offset = chunk.offset as usize;
        let need = (fmt.height as usize)
            .checked_sub(1)
            .and_then(|rows| stride.checked_mul(rows))
            .and_then(|n| n.checked_add(fmt.width as usize * 4))
            .filter(|n| offset.checked_add(*n).is_some_and(|e| e <= d.maxsize as usize));
        let Some(need) = need else {
            log::warn!("desktop: a screen-sharing buffer is smaller than its picture, frame skipped");
            return Some(Grabbed { data: None, damage, cursor: nothing.cursor });
        };
        // SAFETY: the mapping holds maxsize bytes and offset + need was checked against it above.
        let src = unsafe { std::slice::from_raw_parts((d.data as *const u8).add(offset), need) };
        let mut out = std::mem::take(&mut st.spare);
        if !copy_rows(fmt, src, stride, &mut out) {
            self.fail(st, "the screen-sharing stream uses a picture layout this build cannot read".into());
            return None;
        }
        Some(Grabbed { data: Some(out), damage, cursor: nothing.cursor })
    }

    fn process(&self) {
        let stream = self.stream.load(Ordering::Acquire);
        if stream.is_null() {
            return;
        }
        let mut st = lock_state(self);
        let fmt = st.format;
        let mut newest: *mut PwBuffer = ptr::null_mut();
        let mut stamp = now_ms();
        let mut skipped: Option<Vec<Rect>> = st.carry.replace(Vec::new());
        for _ in 0..MAX_DEQUEUE {
            // SAFETY: stream is the live pw_stream and process runs on its loop thread.
            let b = unsafe { (self.api.stream_dequeue)(stream) };
            if b.is_null() {
                break;
            }
            stamp = now_ms();
            if !newest.is_null() {
                if let Some(fmt) = fmt {
                    match self.grab(&mut st, fmt, newest, false) {
                        Some(older) => {
                            skipped = merge_damage(skipped, older.damage);
                            if older.cursor.is_some() {
                                st.last_cursor = older.cursor;
                            }
                        }
                        None => skipped = None,
                    }
                }
                // SAFETY: newest was dequeued from this stream and is queued exactly once.
                unsafe { (self.api.stream_queue)(stream, newest) };
            }
            newest = b;
        }
        if newest.is_null() {
            return;
        }
        if fmt.is_none() {
            st.carry = None;
        }
        if let Some(fmt) = fmt {
            if let Some(g) = self.grab(&mut st, fmt, newest, true) {
                self.publish(&mut st, fmt, g, skipped, stamp);
            }
        }
        // SAFETY: newest was dequeued from this stream and is queued exactly once.
        unsafe { (self.api.stream_queue)(stream, newest) };
    }

    fn publish(&self, st: &mut State, fmt: Negotiated, g: Grabbed, skipped: Option<Vec<Rect>>, stamp: u64) {
        if publish_into(st, fmt, g, skipped, stamp) {
            self.cv.notify_all();
        }
    }

    fn format_changed(&self, param: *const c_void) {
        let stream = self.stream.load(Ordering::Acquire);
        if param.is_null() {
            lock_state(self).format = None;
            return;
        }
        // SAFETY: PipeWire passes a valid spa_pod whose first 8 bytes are its size and type.
        let size = unsafe { ptr::read_unaligned(param as *const u32) } as usize;
        if size > MAX_POD_BYTES {
            return;
        }
        // SAFETY: the pod occupies 8 + size bytes starting at param.
        let bytes = unsafe { std::slice::from_raw_parts(param as *const u8, 8 + size) };
        let Some(n) = parse_format(bytes) else {
            let mut st = lock_state(self);
            self.fail(&mut st, "the screen-sharing stream announced a format this build cannot read".into());
            return;
        };
        {
            let mut st = lock_state(self);
            st.format = Some(n);
            st.carry = None;
        }
        if stream.is_null() {
            return;
        }
        let pods: Vec<Vec<u64>> = after_format_params().iter().map(|p| aligned(p)).collect();
        let mut ptrs: Vec<*const c_void> = pods.iter().map(|p| p.as_ptr() as *const c_void).collect();
        // SAFETY: stream is live, ptrs holds pods.len() pointers to 8-byte aligned pods that outlive the call.
        unsafe { (self.api.stream_update_params)(stream, ptrs.as_mut_ptr(), ptrs.len() as u32) };
    }

    fn state_changed(&self, state: c_int, error: *const c_char) {
        let mut st = lock_state(self);
        if state >= STATE_PAUSED {
            st.seen_paused = true;
        }
        if state == STATE_ERROR {
            let msg = if error.is_null() {
                String::new()
            } else {
                // SAFETY: PipeWire passes a NUL-terminated message for the error state.
                unsafe { CStr::from_ptr(error) }.to_string_lossy().into_owned()
            };
            self.fail(&mut st, format!("the screen-sharing stream failed: {msg}"));
        } else if state == STATE_UNCONNECTED && st.seen_paused {
            self.fail(&mut st, "the screen-sharing stream ended".into());
        }
    }
}

unsafe extern "C" fn on_process(data: *mut c_void) {
    // SAFETY: data is the Shared pointer given to pw_stream_add_listener; Stream keeps it alive until the stream is destroyed.
    let shared = unsafe { &*(data as *const Shared) };
    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| shared.process()));
}

unsafe extern "C" fn on_param_changed(data: *mut c_void, id: u32, param: *const c_void) {
    if id != PARAM_FORMAT {
        return;
    }
    // SAFETY: data is the Shared pointer given to pw_stream_add_listener; Stream keeps it alive until the stream is destroyed.
    let shared = unsafe { &*(data as *const Shared) };
    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| shared.format_changed(param)));
}

unsafe extern "C" fn on_state_changed(data: *mut c_void, _old: c_int, state: c_int, error: *const c_char) {
    // SAFETY: data is the Shared pointer given to pw_stream_add_listener; Stream keeps it alive until the stream is destroyed.
    let shared = unsafe { &*(data as *const Shared) };
    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| shared.state_changed(state, error)));
}

pub(crate) struct Stream {
    api: Api,
    thread_loop: *mut c_void,
    context: *mut c_void,
    core: *mut c_void,
    stream: *mut c_void,
    shared: Arc<Shared>,
    current: Option<Captured>,
    hook: Box<[u64; 8]>,
    events: Box<StreamEvents>,
}

// SAFETY: the raw pointers are PipeWire objects touched only through the thread-loop API, from the one thread that owns the Stream and from PipeWire's own loop thread.
unsafe impl Send for Stream {}

fn process_api() -> io::Result<Api> {
    static LOADED: Mutex<Option<Api>> = Mutex::new(None);
    let mut slot = LOADED.lock().unwrap_or_else(|p| p.into_inner());
    if let Some(api) = *slot {
        return Ok(api);
    }
    let (library, api) = Api::load_from(LIBRARY)?;
    // SAFETY: pw_init accepts two null pointers and is called once, right after the library is loaded.
    unsafe { (api.init)(ptr::null_mut(), ptr::null_mut()) };
    std::mem::forget(library);
    *slot = Some(api);
    Ok(api)
}

impl Stream {
    pub(crate) fn connect(fd: OwnedFd, node: u32) -> io::Result<Stream> {
        let api = process_api()?;
        let shared = Arc::new(Shared {
            state: Mutex::new(State {
                pending: None,
                spare: Vec::new(),
                format: None,
                cursor_update: None,
                last_cursor: None,
                carry: Some(Vec::new()),
                error: None,
                seen_paused: false,
            }),
            cv: Condvar::new(),
            stream: AtomicPtr::new(ptr::null_mut()),
            api,
        });
        let events = Box::new(StreamEvents {
            version: 1,
            _destroy: None,
            state_changed: Some(on_state_changed),
            _control_info: None,
            _io_changed: None,
            param_changed: Some(on_param_changed),
            _add_buffer: None,
            _remove_buffer: None,
            process: Some(on_process),
            _drained: None,
            _command: None,
            _trigger_done: None,
        });
        let mut s = Stream {
            api,
            thread_loop: ptr::null_mut(),
            context: ptr::null_mut(),
            core: ptr::null_mut(),
            stream: ptr::null_mut(),
            shared,
            current: None,
            hook: Box::new([0; 8]),
            events,
        };
        s.start(fd, node)?;
        Ok(s)
    }

    fn start(&mut self, fd: OwnedFd, node: u32) -> io::Result<()> {
        let api = self.api;
        // SAFETY: a null properties pointer is allowed and the name is NUL-terminated.
        self.thread_loop = unsafe { (api.loop_new)(c"haetty-desktop".as_ptr(), ptr::null()) };
        if self.thread_loop.is_null() {
            return Err(io::Error::other("PipeWire: cannot create the thread loop"));
        }
        // SAFETY: thread_loop is the live loop just created.
        let lp = unsafe { (api.loop_get)(self.thread_loop) };
        // SAFETY: lp is that loop's pw_loop and null properties are allowed.
        self.context = unsafe { (api.context_new)(lp, ptr::null_mut(), 0) };
        if self.context.is_null() {
            return Err(io::Error::other("PipeWire: cannot create the context"));
        }
        // SAFETY: thread_loop is live and not yet started.
        if unsafe { (api.loop_start)(self.thread_loop) } < 0 {
            return Err(io::Error::other("PipeWire: cannot start the thread loop"));
        }
        // SAFETY: thread_loop is live and running.
        unsafe { (api.loop_lock)(self.thread_loop) };
        let outcome = self.attach(fd, node);
        // SAFETY: thread_loop is live and locked by this thread.
        unsafe { (api.loop_unlock)(self.thread_loop) };
        outcome
    }

    fn attach(&mut self, fd: OwnedFd, node: u32) -> io::Result<()> {
        let api = self.api;
        // SAFETY: context is live; the descriptor's ownership passes to the core, which closes it.
        self.core = unsafe { (api.context_connect_fd)(self.context, fd.into_raw_fd(), ptr::null_mut(), 0) };
        if self.core.is_null() {
            return Err(io::Error::other("PipeWire: cannot connect to the portal's remote"));
        }
        // SAFETY: pw_properties_new takes a NULL-terminated key/value list; an empty list is valid.
        let props = unsafe { (api.properties_new)(ptr::null::<c_char>()) };
        if props.is_null() {
            return Err(io::Error::other("PipeWire: cannot allocate properties"));
        }
        for (k, v) in [(c"media.type", c"Video"), (c"media.category", c"Capture"), (c"media.role", c"Screen")] {
            // SAFETY: props is a live pw_properties and both strings are NUL-terminated (they are copied).
            unsafe { (api.properties_set)(props, k.as_ptr(), v.as_ptr()) };
        }
        // SAFETY: core is live; the stream takes ownership of props.
        self.stream = unsafe { (api.stream_new)(self.core, c"haetty-desktop".as_ptr(), props) };
        if self.stream.is_null() {
            return Err(io::Error::other("PipeWire: cannot create the stream"));
        }
        self.shared.stream.store(self.stream, Ordering::Release);
        let data = Arc::as_ptr(&self.shared) as *mut c_void;
        // SAFETY: the hook and events boxes and the Shared allocation outlive the stream, which Drop destroys first.
        unsafe { (api.stream_add_listener)(self.stream, self.hook.as_mut_ptr() as *mut c_void, &*self.events, data) };
        let format = aligned(&enum_format());
        let mut params: [*const c_void; 1] = [format.as_ptr() as *const c_void];
        // SAFETY: stream is live and params holds one pointer to an 8-byte aligned EnumFormat pod.
        let rc = unsafe {
            (api.stream_connect)(
                self.stream,
                DIRECTION_INPUT,
                node,
                FLAG_AUTOCONNECT | FLAG_MAP_BUFFERS,
                params.as_mut_ptr(),
                1,
            )
        };
        if rc < 0 {
            return Err(io::Error::other(format!("PipeWire: connecting the stream failed ({rc})")));
        }
        Ok(())
    }
}

impl Drop for Stream {
    fn drop(&mut self) {
        let api = self.api;
        if !self.thread_loop.is_null() {
            // SAFETY: thread_loop is live; stopping joins its thread so no callback runs afterwards.
            unsafe { (api.loop_stop)(self.thread_loop) };
        }
        self.shared.stream.store(ptr::null_mut(), Ordering::Release);
        if !self.stream.is_null() {
            // SAFETY: stream is live, its loop thread is stopped, and it is destroyed exactly once.
            unsafe { (api.stream_destroy)(self.stream) };
        }
        if !self.core.is_null() {
            // SAFETY: core is live and disconnected exactly once.
            unsafe { (api.core_disconnect)(self.core) };
        }
        if !self.context.is_null() {
            // SAFETY: context is live and destroyed exactly once, after its core.
            unsafe { (api.context_destroy)(self.context) };
        }
        if !self.thread_loop.is_null() {
            // SAFETY: thread_loop is stopped and nothing uses it any more.
            unsafe { (api.loop_destroy)(self.thread_loop) };
        }
    }
}

impl Source for Stream {
    fn current(&self) -> Option<&Captured> {
        self.current.as_ref()
    }

    fn wait(&mut self, timeout: Duration) -> io::Result<Option<&Captured>> {
        let shared = Arc::clone(&self.shared);
        let deadline = Instant::now() + timeout;
        let mut st = lock_state(&shared);
        loop {
            if let Some(mut frame) = st.pending.take() {
                if let Some(c) = st.cursor_update.take() {
                    frame.cursor = c;
                }
                if let Some(old) = self.current.take() {
                    st.spare = old.data;
                }
                self.current = Some(frame);
                return Ok(self.current.as_ref());
            }
            if let Some(c) = st.cursor_update.take() {
                if let Some(cur) = self.current.as_mut() {
                    cur.cursor = c;
                    cur.damage = Some(Vec::new());
                    cur.stamp_ms = now_ms();
                    return Ok(self.current.as_ref());
                }
            }
            if let Some(why) = st.error.clone() {
                return Err(io::Error::new(io::ErrorKind::ConnectionAborted, why));
            }
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return Ok(None);
            }
            st = shared.cv.wait_timeout(st, left).unwrap_or_else(|p| p.into_inner()).0;
        }
    }
}

#[cfg(test)]
mod tests {
    fn empty_state() -> State {
        State {
            pending: None,
            spare: Vec::new(),
            format: None,
            cursor_update: None,
            last_cursor: None,
            carry: Some(Vec::new()),
            error: None,
            seen_paused: false,
        }
    }

    fn r(x: u16) -> Rect {
        Rect { x, y: 0, w: 4, h: 4 }
    }

    const FMT: Negotiated = Negotiated { format: FORMAT_BGRX, width: 4, height: 4 };

    #[test]
    fn the_damage_of_a_buffer_without_pixels_reaches_the_next_picture() {
        let mut st = empty_state();
        let nothing = Grabbed { data: None, damage: Some(vec![r(1)]), cursor: None };
        assert!(!publish_into(&mut st, FMT, nothing, Some(Vec::new()), 1));
        assert_eq!(st.carry, Some(vec![r(1)]));
        let skipped = st.carry.replace(Vec::new());
        let picture = Grabbed { data: Some(vec![0; 64]), damage: Some(vec![r(2)]), cursor: None };
        assert!(publish_into(&mut st, FMT, picture, skipped, 2));
        let p = st.pending.as_ref().map(|p| p.damage.clone());
        assert_eq!(p, Some(Some(vec![r(1), r(2)])));
    }

    #[test]
    fn unknown_damage_anywhere_makes_the_next_picture_unknown() {
        let mut st = empty_state();
        let nothing = Grabbed { data: None, damage: None, cursor: None };
        publish_into(&mut st, FMT, nothing, Some(Vec::new()), 1);
        assert_eq!(st.carry, None);
        let skipped = st.carry.take();
        let picture = Grabbed { data: Some(vec![0; 64]), damage: Some(vec![r(2)]), cursor: None };
        publish_into(&mut st, FMT, picture, skipped, 2);
        assert_eq!(st.pending.as_ref().map(|p| p.damage.clone()), Some(None));
    }

    #[test]
    fn a_picture_not_yet_taken_is_merged_into_the_next_and_its_memory_reused() {
        let mut st = empty_state();
        let first = Grabbed { data: Some(vec![1; 64]), damage: Some(vec![r(1)]), cursor: None };
        publish_into(&mut st, FMT, first, Some(Vec::new()), 1);
        let second = Grabbed { data: Some(vec![2; 64]), damage: Some(vec![r(2)]), cursor: None };
        publish_into(&mut st, FMT, second, Some(Vec::new()), 2);
        let p = st.pending.as_ref().map(|p| (p.damage.clone(), p.data[0], p.stamp_ms));
        assert_eq!(p, Some((Some(vec![r(2), r(1)]), 2, 2)));
        assert_eq!(st.spare, vec![1; 64]);
    }

    #[test]
    fn a_cursor_move_alone_wakes_once_and_the_same_place_again_does_not() {
        let mut st = empty_state();
        let here = CursorPos { x: 3, y: 2, visible: true };
        let moved = || Grabbed { data: None, damage: Some(Vec::new()), cursor: Some(here.clone()) };
        assert!(publish_into(&mut st, FMT, moved(), Some(Vec::new()), 1));
        assert_eq!(st.cursor_update, Some(Some(here.clone())));
        assert!(!publish_into(&mut st, FMT, moved(), Some(Vec::new()), 2));
    }

    use super::*;

    fn u32s(bytes: &[u8]) -> Vec<u32> {
        bytes.as_chunks::<4>().0.iter().map(|c| u32::from_ne_bytes(*c)).collect()
    }

    #[test]
    fn video_format_constants_follow_the_spa_numbering() {
        assert_eq!((FORMAT_RGBX, FORMAT_BGRX, FORMAT_RGBA, FORMAT_BGRA), (7, 8, 11, 12));
    }

    #[test]
    fn struct_layouts_match_the_c_headers() {
        assert_eq!(std::mem::size_of::<SpaChunk>(), 16);
        assert_eq!(std::mem::size_of::<SpaData>(), 40);
        assert_eq!(std::mem::size_of::<SpaMeta>(), 16);
        assert_eq!(std::mem::size_of::<SpaBuffer>(), 24);
        assert_eq!(std::mem::size_of::<StreamEvents>(), 8 + 11 * 8);
        assert_eq!(std::mem::offset_of!(SpaData, maxsize), 20);
        assert_eq!(std::mem::offset_of!(SpaData, data), 24);
        assert_eq!(std::mem::offset_of!(SpaData, chunk), 32);
    }

    #[test]
    fn primitive_pods_have_the_documented_bytes() {
        assert_eq!(u32s(&pod_int(5)), vec![4, 4, 5, 0]);
        assert_eq!(u32s(&pod_id(8)), vec![4, 3, 8, 0]);
        let c = choice(CHOICE_RANGE, POD_RECTANGLE, 8, &[1920, 1080, 1, 1, 4096, 4096]);
        assert_eq!(u32s(&c), vec![8 + 8 + 24, 19, 1, 0, 8, 10, 1920, 1080, 1, 1, 4096, 4096]);
        let c = choice(CHOICE_FLAGS, POD_INT, 4, &[6]);
        assert_eq!(c.len(), 8 + 8 + 8 + 8);
        assert_eq!(u32s(&c)[..7], [8 + 4 + 4 + 4, 19, 4, 0, 4, 4, 6]);
    }

    #[test]
    fn enum_format_is_one_well_formed_object() {
        let f = enum_format();
        assert_eq!(f.len() % 8, 0);
        let w = u32s(&f);
        assert_eq!(w[0] as usize, f.len() - 8);
        assert_eq!(&w[1..4], &[POD_OBJECT, OBJECT_FORMAT, PARAM_ENUM_FORMAT]);
        assert_eq!(&w[4..9], &[KEY_MEDIA_TYPE, 0, 4, POD_ID, MEDIA_TYPE_VIDEO]);
        let mut at = 16;
        let mut keys = Vec::new();
        while at < f.len() {
            keys.push(rd32(&f, at).unwrap());
            let psize = rd32(&f, at + 8).unwrap() as usize;
            at += 16 + psize.div_ceil(8) * 8;
        }
        assert_eq!(at, f.len());
        assert_eq!(
            keys,
            vec![KEY_MEDIA_TYPE, KEY_MEDIA_SUBTYPE, KEY_VIDEO_FORMAT, KEY_VIDEO_SIZE, KEY_VIDEO_FRAMERATE]
        );
    }

    #[test]
    fn buffers_param_excludes_dma_buf() {
        let w = u32s(&buffers_param());
        assert_eq!(&w[1..4], &[POD_OBJECT, OBJECT_PARAM_BUFFERS, PARAM_BUFFERS]);
        let mask = w[w.len() - 2];
        assert_eq!(mask, (1 << DATA_MEM_PTR) | (1 << DATA_MEM_FD));
        assert_eq!(mask & (1 << DATA_DMA_BUF), 0);
    }

    #[test]
    fn after_format_params_are_aligned_pods() {
        for p in after_format_params() {
            assert_eq!(p.len() % 8, 0);
            assert_eq!(rd32(&p, 0).unwrap() as usize, p.len() - 8);
            assert_eq!(aligned(&p).len() * 8, p.len());
        }
    }

    fn format_pod(format: u32, w: u32, h: u32) -> Vec<u8> {
        let size = pod(POD_RECTANGLE, &words(&[w, h]));
        object(
            OBJECT_FORMAT,
            PARAM_FORMAT,
            vec![
                property(KEY_MEDIA_TYPE, pod_id(MEDIA_TYPE_VIDEO)),
                property(KEY_VIDEO_FORMAT, pod_id(format)),
                property(KEY_VIDEO_SIZE, size),
            ],
        )
    }

    #[test]
    fn a_negotiated_format_is_parsed() {
        let full = format_pod(FORMAT_BGRX, 1536, 864);
        let n = parse_format(&full).unwrap();
        assert_eq!(n, Negotiated { format: FORMAT_BGRX, width: 1536, height: 864 });
        for cut in 0..full.len() - 1 {
            let _ = parse_format(&full[..cut]);
        }
        assert!(parse_format(&pod_int(3)).is_none());
        assert!(parse_format(&[]).is_none());
    }

    #[test]
    fn rows_are_copied_and_swapped() {
        let n = Negotiated { format: FORMAT_BGRX, width: 2, height: 2 };
        let src: Vec<u8> = vec![1, 2, 3, 0, 4, 5, 6, 0, 9, 9, 9, 9, 7, 8, 9, 0, 10, 11, 12, 0, 9, 9, 9, 9];
        let mut out = Vec::new();
        assert!(copy_rows(n, &src, 12, &mut out));
        assert_eq!(out, vec![1, 2, 3, 0, 4, 5, 6, 0, 7, 8, 9, 0, 10, 11, 12, 0]);
        let rgb = Negotiated { format: FORMAT_RGBA, ..n };
        assert!(copy_rows(rgb, &src, 12, &mut out));
        assert_eq!(out, vec![3, 2, 1, 0, 6, 5, 4, 0, 9, 8, 7, 0, 12, 11, 10, 0]);
        assert!(!copy_rows(n, &src[..10], 12, &mut out));
        assert!(!copy_rows(n, &src, 4, &mut out));
        assert!(!copy_rows(Negotiated { format: 99, ..n }, &src, 12, &mut out));
        assert!(!copy_rows(Negotiated { width: 0, ..n }, &src, 12, &mut out));
        let huge = Negotiated { width: u32::MAX, height: u32::MAX, format: FORMAT_BGRX };
        assert!(!copy_rows(huge, &src, 12, &mut out));
    }

    fn region(x: i32, y: i32, w: u32, h: u32) -> Vec<u8> {
        let mut v = Vec::new();
        v.extend_from_slice(&x.to_ne_bytes());
        v.extend_from_slice(&y.to_ne_bytes());
        v.extend_from_slice(&w.to_ne_bytes());
        v.extend_from_slice(&h.to_ne_bytes());
        v
    }

    #[test]
    fn damage_regions_are_clipped_and_end_at_an_empty_one() {
        let mut bytes = region(-5, 10, 20, 20);
        bytes.extend(region(90, 90, 50, 50));
        bytes.extend(region(500, 500, 5, 5));
        bytes.extend(region(0, 0, 0, 0));
        bytes.extend(region(1, 1, 1, 1));
        let r = regions(&bytes, 100, 100).unwrap();
        assert_eq!(r, vec![Rect { x: 0, y: 10, w: 15, h: 20 }, Rect { x: 90, y: 90, w: 10, h: 10 }]);
        assert!(regions(&region(0, 0, 0, 0), 100, 100).is_none());
        assert!(regions(&[1, 2, 3], 100, 100).is_none());
        let many: Vec<u8> = (0..70).flat_map(|i| region(i, 0, 1, 1)).collect();
        assert!(regions(&many, 100, 100).is_none());
    }

    #[test]
    fn damage_merging_keeps_unknown_unknown() {
        let a = Some(vec![Rect { x: 0, y: 0, w: 1, h: 1 }]);
        assert_eq!(merge_damage(a.clone(), a.clone()).unwrap().len(), 2);
        assert!(merge_damage(a.clone(), None).is_none());
        assert!(merge_damage(None, a).is_none());
        assert_eq!(merge_damage(Some(vec![]), Some(vec![])), Some(vec![]));
    }

    #[test]
    fn cursor_metadata_is_read() {
        let mut m = Vec::new();
        for v in [3u32, 0, 120, 340, 0, 0, 0] {
            m.extend_from_slice(&v.to_ne_bytes());
        }
        assert_eq!(cursor_from(&m), Some(CursorPos { x: 120, y: 340, visible: true }));
        m[..4].copy_from_slice(&0u32.to_ne_bytes());
        assert_eq!(cursor_from(&m), Some(CursorPos { x: 0, y: 0, visible: false }));
        assert!(cursor_from(&m[..2]).is_none());
    }

    #[test]
    fn a_missing_library_is_an_error_not_a_panic() {
        let e = Api::load_from("libhaetty-no-such-library.so.9").err().unwrap();
        assert_eq!(e.kind(), io::ErrorKind::NotFound);
    }

    #[test]
    fn the_installed_library_exports_every_function_used() {
        match Api::load_from(LIBRARY) {
            Ok(_) => {}
            Err(e) => assert_eq!(e.kind(), io::ErrorKind::NotFound, "{e}"),
        }
    }
}
