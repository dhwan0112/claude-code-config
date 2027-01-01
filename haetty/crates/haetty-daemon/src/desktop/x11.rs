use std::io;
use std::os::fd::AsRawFd;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use haetty_proto::desktop::{CursorPos, Rect};
use x11rb::connection::Connection;
use x11rb::protocol::damage::{self, ConnectionExt as _, ReportLevel};
use x11rb::protocol::shm::{self, ConnectionExt as _};
use x11rb::protocol::xproto::{
    ChangeWindowAttributesAux, ConnectionExt as _, EventMask, ImageFormat, ImageOrder, VisualClass,
};
use x11rb::protocol::Event;
use x11rb::rust_connection::RustConnection;
use x11rb::NONE;

use super::source::{Captured, Source};

const SETTLE: Duration = Duration::from_millis(2);
const SLICE: Duration = Duration::from_millis(100);
const BAND_BYTES: usize = 4 << 20;
const MAX_RECTS: usize = 24;

fn fail<E: std::error::Error + Send + Sync + 'static>(e: E) -> io::Error {
    io::Error::other(e)
}

fn refuse(reason: String) -> io::Error {
    io::Error::new(io::ErrorKind::Unsupported, reason)
}

struct ShmBuf {
    seg: u32,
    addr: *mut u8,
    size: usize,
}

// SAFETY: the mapping is private to this struct, which is only used from the thread that owns the source.
unsafe impl Send for ShmBuf {}

impl ShmBuf {
    fn rows(&self, len: usize) -> &[u8] {
        let n = len.min(self.size);
        // SAFETY: addr maps size bytes for as long as self lives and n never exceeds size.
        unsafe { std::slice::from_raw_parts(self.addr, n) }
    }
}

impl Drop for ShmBuf {
    fn drop(&mut self) {
        // SAFETY: addr came from shmat and is detached exactly once here.
        unsafe {
            libc::shmdt(self.addr as *const libc::c_void);
        }
    }
}

struct X11Source {
    conn: RustConnection,
    root: u32,
    damage: u32,
    shm: Option<ShmBuf>,
    cap: Captured,
    first: bool,
    dirty: Vec<Rect>,
    resized: bool,
}

pub(crate) fn open(display: Option<&str>) -> io::Result<Box<dyn Source>> {
    open_with(display, true)
}

pub(super) fn choose_display(display: Option<&str>) -> io::Result<String> {
    let var = |k: &str| std::env::var(k).ok().filter(|v| !v.is_empty());
    pick_display(Displays {
        given: display.filter(|d| !d.is_empty()).map(str::to_string),
        under_test: var("HAETTY_TEST_TMP").is_some(),
        private_xvfb: var("HAETTY_XVFB"),
        env_display: var("DISPLAY"),
        x0_exists: std::path::Path::new("/tmp/.X11-unix/X0").exists(),
    })
}

struct Displays {
    given: Option<String>,
    under_test: bool,
    private_xvfb: Option<String>,
    env_display: Option<String>,
    x0_exists: bool,
}

fn pick_display(d: Displays) -> io::Result<String> {
    if let Some(given) = d.given {
        return Ok(given);
    }
    if d.under_test {
        return d.private_xvfb.ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::PermissionDenied,
                "under a test (HAETTY_TEST_TMP) only a named display or the private Xvfb of scripts/e2e/xvfb.sh \
                 (HAETTY_XVFB) is captured, never DISPLAY or :0",
            )
        });
    }
    if let Some(env_display) = d.env_display {
        return Ok(env_display);
    }
    if d.x0_exists {
        return Ok(":0".to_string());
    }
    Err(io::Error::new(
        io::ErrorKind::NotFound,
        "no X display: none given, DISPLAY is unset and /tmp/.X11-unix/X0 does not exist",
    ))
}

fn open_with(display: Option<&str>, use_shm: bool) -> io::Result<Box<dyn Source>> {
    Ok(Box::new(connect(display, use_shm)?))
}

fn connect(display: Option<&str>, use_shm: bool) -> io::Result<X11Source> {
    let name = choose_display(display)?;
    log::info!("desktop x11: display {name}");
    let (conn, screen_num) = RustConnection::connect(Some(&name))
        .map_err(|e| io::Error::new(io::ErrorKind::ConnectionRefused, format!("X display {name}: {e}")))?;
    let setup = conn.setup();
    let screen =
        setup.roots.get(screen_num).ok_or_else(|| refuse(format!("X display {name}: no screen {screen_num}")))?;
    if setup.image_byte_order != ImageOrder::LSB_FIRST {
        return Err(refuse("X server is big-endian; only little-endian BGRx is supported".into()));
    }
    let depth = screen
        .allowed_depths
        .iter()
        .find(|d| d.depth == screen.root_depth)
        .ok_or_else(|| refuse("root depth is not listed by the server".into()))?;
    let visual = depth
        .visuals
        .iter()
        .find(|v| v.visual_id == screen.root_visual)
        .ok_or_else(|| refuse("root visual is not listed by the server".into()))?;
    if !(screen.root_depth == 24 || screen.root_depth == 32)
        || visual.class != VisualClass::TRUE_COLOR
        || visual.red_mask != 0xff_0000
        || visual.green_mask != 0xff00
        || visual.blue_mask != 0xff
    {
        return Err(refuse(format!(
            "root visual is depth {} class {:?} masks {:x}/{:x}/{:x}; only 24 or 32 bit TrueColor BGRx is supported",
            screen.root_depth, visual.class, visual.red_mask, visual.green_mask, visual.blue_mask
        )));
    }
    let format = setup
        .pixmap_formats
        .iter()
        .find(|f| f.depth == screen.root_depth)
        .ok_or_else(|| refuse("no pixmap format for the root depth".into()))?;
    if format.bits_per_pixel != 32 {
        return Err(refuse(format!("pixmap format has {} bits per pixel, not 32", format.bits_per_pixel)));
    }
    let root = screen.root;

    let dv = conn
        .damage_query_version(1, 1)
        .map_err(fail)?
        .reply()
        .map_err(|e| refuse(format!("X server has no usable DAMAGE extension: {e}")))?;
    log::debug!("desktop x11: damage {}.{}", dv.major_version, dv.minor_version);
    conn.change_window_attributes(root, &ChangeWindowAttributesAux::new().event_mask(EventMask::STRUCTURE_NOTIFY))
        .map_err(fail)?;
    let damage = conn.generate_id().map_err(fail)?;
    damage::create(&conn, damage, root, ReportLevel::RAW_RECTANGLES).map_err(fail)?.check().map_err(fail)?;

    let mut src = X11Source {
        conn,
        root,
        damage,
        shm: None,
        cap: Captured { width: 0, height: 0, stride: 0, data: Vec::new(), damage: None, cursor: None, stamp_ms: 0 },
        first: true,
        dirty: Vec::new(),
        resized: false,
    };
    src.resize(use_shm)?;
    Ok(src)
}

fn now_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

fn touches(a: &Rect, b: &Rect) -> bool {
    let (ax2, ay2) = (a.x as u32 + a.w as u32, a.y as u32 + a.h as u32);
    let (bx2, by2) = (b.x as u32 + b.w as u32, b.y as u32 + b.h as u32);
    (a.x as u32) <= bx2 && (b.x as u32) <= ax2 && (a.y as u32) <= by2 && (b.y as u32) <= ay2
}

fn union(a: &Rect, b: &Rect) -> Rect {
    let x = a.x.min(b.x);
    let y = a.y.min(b.y);
    let x2 = (a.x as u32 + a.w as u32).max(b.x as u32 + b.w as u32);
    let y2 = (a.y as u32 + a.h as u32).max(b.y as u32 + b.h as u32);
    Rect { x, y, w: (x2 - x as u32) as u16, h: (y2 - y as u32) as u16 }
}

fn coalesce(mut rects: Vec<Rect>) -> Vec<Rect> {
    loop {
        let mut merged = false;
        let mut i = 0;
        while i < rects.len() {
            let mut j = i + 1;
            while j < rects.len() {
                if touches(&rects[i], &rects[j]) {
                    rects[i] = union(&rects[i], &rects[j]);
                    rects.swap_remove(j);
                    merged = true;
                } else {
                    j += 1;
                }
            }
            i += 1;
        }
        if !merged {
            break;
        }
    }
    if rects.len() > MAX_RECTS {
        if let Some(first) = rects.first().copied() {
            let all = rects.iter().fold(first, |acc, r| union(&acc, r));
            return vec![all];
        }
    }
    rects.sort_by_key(|r| (r.y, r.x));
    rects
}

fn clip(x: i32, y: i32, w: i32, h: i32, fw: u32, fh: u32) -> Option<Rect> {
    let x1 = x.max(0);
    let y1 = y.max(0);
    let x2 = (x + w).min(fw as i32);
    let y2 = (y + h).min(fh as i32);
    if x2 <= x1 || y2 <= y1 {
        return None;
    }
    Some(Rect { x: x1 as u16, y: y1 as u16, w: (x2 - x1) as u16, h: (y2 - y1) as u16 })
}

impl X11Source {
    fn make_shm(&self, size: usize) -> Option<ShmBuf> {
        if self.conn.shm_query_version().ok()?.reply().is_err() {
            return None;
        }
        // SAFETY: plain shmget call with a private key and our own size.
        let id = unsafe { libc::shmget(libc::IPC_PRIVATE, size, libc::IPC_CREAT | 0o600) };
        if id < 0 {
            return None;
        }
        // SAFETY: id was just created; a null address lets the kernel choose the mapping.
        let addr = unsafe { libc::shmat(id, std::ptr::null(), 0) };
        if addr as isize == -1 {
            // SAFETY: id is our own segment and is removed once.
            unsafe {
                libc::shmctl(id, libc::IPC_RMID, std::ptr::null_mut());
            }
            return None;
        }
        let mut buf = ShmBuf { seg: 0, addr: addr as *mut u8, size };
        let seg = self.conn.generate_id().ok()?;
        let attached = shm::attach(&self.conn, seg, id as u32, false).ok().and_then(|c| c.check().ok());
        // SAFETY: id is our own segment; the server has attached (or failed), the mapping lives until the last detach.
        unsafe {
            libc::shmctl(id, libc::IPC_RMID, std::ptr::null_mut());
        }
        attached?;
        buf.seg = seg;
        Some(buf)
    }

    fn drop_shm(&mut self) {
        if let Some(b) = self.shm.take() {
            let _ = self.conn.shm_detach(b.seg).map(|c| c.ignore_error());
            let _ = self.conn.flush();
        }
    }

    fn resize(&mut self, use_shm: bool) -> io::Result<()> {
        let g = self.conn.get_geometry(self.root).map_err(fail)?.reply().map_err(fail)?;
        self.drop_shm();
        let (w, h) = (g.width as u32, g.height as u32);
        self.cap.width = w;
        self.cap.height = h;
        self.cap.stride = w as usize * 4;
        self.cap.data = vec![0; self.cap.stride * h as usize];
        if use_shm && w > 0 && h > 0 {
            self.shm = self.make_shm(self.cap.stride * h as usize);
            if self.shm.is_some() {
                let probe = Rect { x: 0, y: 0, w: 1, h: 1 };
                if self.grab(&probe).is_err() {
                    self.drop_shm();
                }
            }
        }
        log::info!("desktop x11: {}x{} root, {}", w, h, if self.shm.is_some() { "MIT-SHM" } else { "plain GetImage" });
        self.dirty.clear();
        self.resized = false;
        self.first = true;
        Ok(())
    }

    fn grab(&mut self, r: &Rect) -> io::Result<()> {
        let stride = self.cap.stride;
        let rw = r.w as usize * 4;
        if let Some(b) = &self.shm {
            self.conn
                .shm_get_image(self.root, r.x as i16, r.y as i16, r.w, r.h, !0, ImageFormat::Z_PIXMAP.into(), b.seg, 0)
                .map_err(fail)?
                .reply()
                .map_err(fail)?;
            let src = b.rows(rw * r.h as usize);
            if src.len() < rw * r.h as usize {
                return Err(io::Error::other("shared segment smaller than the captured rectangle"));
            }
            for row in 0..r.h as usize {
                let d = (r.y as usize + row) * stride + r.x as usize * 4;
                self.cap.data[d..d + rw].copy_from_slice(&src[row * rw..row * rw + rw]);
            }
            return Ok(());
        }
        let band = (BAND_BYTES / rw.max(1)).clamp(1, r.h as usize);
        let mut row = 0usize;
        while row < r.h as usize {
            let bh = band.min(r.h as usize - row);
            let reply = self
                .conn
                .get_image(
                    ImageFormat::Z_PIXMAP,
                    self.root,
                    r.x as i16,
                    (r.y as usize + row) as i16,
                    r.w,
                    bh as u16,
                    !0,
                )
                .map_err(fail)?
                .reply()
                .map_err(fail)?;
            if reply.data.len() < rw * bh {
                return Err(io::Error::other("GetImage returned fewer bytes than requested"));
            }
            for k in 0..bh {
                let d = (r.y as usize + row + k) * stride + r.x as usize * 4;
                self.cap.data[d..d + rw].copy_from_slice(&reply.data[k * rw..k * rw + rw]);
            }
            row += bh;
        }
        Ok(())
    }

    fn full(&self) -> Rect {
        Rect { x: 0, y: 0, w: self.cap.width as u16, h: self.cap.height as u16 }
    }

    fn pointer(&self) -> Option<CursorPos> {
        let q = self.conn.query_pointer(self.root).ok()?.reply().ok()?;
        Some(CursorPos { x: q.root_x as i32, y: q.root_y as i32, visible: q.same_screen })
    }

    fn drain(&mut self) -> io::Result<bool> {
        let mut got = false;
        while let Some(ev) = self.conn.poll_for_event().map_err(fail)? {
            match ev {
                Event::DamageNotify(d) if d.drawable == self.root => {
                    if let Some(r) = clip(
                        d.area.x as i32,
                        d.area.y as i32,
                        d.area.width as i32,
                        d.area.height as i32,
                        self.cap.width,
                        self.cap.height,
                    ) {
                        self.dirty.push(r);
                    }
                    got = true;
                }
                Event::ConfigureNotify(c)
                    if c.window == self.root
                        && (c.width as u32 != self.cap.width || c.height as u32 != self.cap.height) =>
                {
                    self.resized = true;
                    got = true;
                }
                _ => {}
            }
        }
        Ok(got)
    }

    fn pause(&self, d: Duration) -> io::Result<()> {
        let mut fds = libc::pollfd { fd: self.conn.stream().as_raw_fd(), events: libc::POLLIN, revents: 0 };
        let ms = d.as_millis().clamp(1, i32::MAX as u128) as i32;
        // SAFETY: fds is one valid pollfd that lives across the call.
        let n = unsafe { libc::poll(&mut fds, 1, ms) };
        if n < 0 {
            let e = io::Error::last_os_error();
            if e.kind() != io::ErrorKind::Interrupted {
                return Err(e);
            }
        }
        Ok(())
    }

    fn deliver(&mut self) -> io::Result<()> {
        if self.resized {
            self.resize(self.shm.is_some())?;
            return self.deliver_full();
        }
        let _ = damage::subtract(&self.conn, self.damage, NONE, NONE).map_err(fail)?;
        self.conn.flush().map_err(fail)?;
        let rects = coalesce(std::mem::take(&mut self.dirty));
        for r in &rects {
            self.grab(r)?;
        }
        self.cap.damage = Some(rects);
        self.cap.cursor = self.pointer();
        self.cap.stamp_ms = now_ms();
        Ok(())
    }

    fn deliver_full(&mut self) -> io::Result<()> {
        let _ = damage::subtract(&self.conn, self.damage, NONE, NONE).map_err(fail)?;
        self.conn.flush().map_err(fail)?;
        self.dirty.clear();
        if self.cap.width > 0 && self.cap.height > 0 {
            let f = self.full();
            self.grab(&f)?;
        }
        self.cap.damage = None;
        self.cap.cursor = self.pointer();
        self.cap.stamp_ms = now_ms();
        self.first = false;
        Ok(())
    }
}

impl X11Source {
    fn ready(&mut self) -> io::Result<bool> {
        if !self.drain()? {
            return Ok(false);
        }
        if !self.resized {
            self.pause(SETTLE)?;
            self.drain()?;
        }
        Ok(true)
    }
}

impl Source for X11Source {
    fn current(&self) -> Option<&Captured> {
        (!self.first).then_some(&self.cap)
    }

    fn wait(&mut self, timeout: Duration) -> io::Result<Option<&Captured>> {
        if self.first {
            self.deliver_full()?;
            return Ok(Some(&self.cap));
        }
        let deadline = Instant::now() + timeout;
        loop {
            if self.ready()? {
                self.deliver()?;
                return Ok(Some(&self.cap));
            }
            let now = Instant::now();
            if now >= deadline {
                return Ok(None);
            }
            self.pause((deadline - now).min(SLICE))?;
            if self.ready()? {
                self.deliver()?;
                return Ok(Some(&self.cap));
            }
            let p = self.pointer();
            if p != self.cap.cursor {
                self.cap.cursor = p;
                self.cap.damage = Some(Vec::new());
                self.cap.stamp_ms = now_ms();
                return Ok(Some(&self.cap));
            }
        }
    }
}

impl Drop for X11Source {
    fn drop(&mut self) {
        self.drop_shm();
        let _ = damage::destroy(&self.conn, self.damage).map(|c| c.ignore_error());
        let _ = self.conn.flush();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use x11rb::protocol::xproto::{CreateGCAux, Rectangle};

    fn px(c: &Captured, x: u32, y: u32) -> [u8; 3] {
        let o = y as usize * c.stride + x as usize * 4;
        [c.data[o], c.data[o + 1], c.data[o + 2]]
    }

    fn bgr(rgb: u32) -> [u8; 3] {
        [(rgb & 0xff) as u8, ((rgb >> 8) & 0xff) as u8, ((rgb >> 16) & 0xff) as u8]
    }

    fn median(v: &mut [f64]) -> f64 {
        v.sort_by(|a, b| a.total_cmp(b));
        v[v.len() / 2]
    }

    fn covers(damage: &[Rect], x: u16, y: u16, w: u16, h: u16) -> bool {
        damage.iter().any(|r| {
            r.x <= x
                && r.y <= y
                && r.x as u32 + r.w as u32 >= x as u32 + w as u32
                && r.y as u32 + r.h as u32 >= y as u32 + h as u32
        })
    }

    fn quiet(src: &mut X11Source) {
        while matches!(src.wait(Duration::from_millis(100)), Ok(Some(_))) {}
    }

    #[test]
    #[ignore]
    fn xvfb_capture() {
        let private = std::env::var("HAETTY_XVFB").ok().filter(|v| !v.is_empty());
        if private.is_none() || private != std::env::var("DISPLAY").ok() {
            eprintln!("skipped: run it under scripts/e2e/xvfb.sh, which exports HAETTY_XVFB");
            return;
        }
        let mut src = connect(None, true).expect("open");
        let draw_conn = RustConnection::connect(None).expect("second connection").0;
        let root = src.root;
        let gc = draw_conn.generate_id().expect("gc id");
        draw_conn.create_gc(gc, root, &CreateGCAux::new().foreground(0)).expect("create gc").check().expect("gc");
        let fill = |x: i16, y: i16, w: u16, h: u16, rgb: u32| {
            draw_conn.change_gc(gc, &x11rb::protocol::xproto::ChangeGCAux::new().foreground(rgb)).expect("change gc");
            draw_conn.poly_fill_rectangle(root, gc, &[Rectangle { x, y, width: w, height: h }]).expect("fill");
            draw_conn.flush().expect("flush");
        };

        assert!(src.shm.is_some(), "the Xvfb run must use MIT-SHM");
        let first = src.wait(Duration::from_secs(1)).expect("first").expect("first frame");
        assert!(first.damage.is_none());
        assert_eq!((first.width, first.height), (1600, 1000));
        assert_eq!(first.data.len(), 1600 * 1000 * 4);
        quiet(&mut src);

        fill(100, 120, 200, 150, 0x112233);
        let c = src.wait(Duration::from_secs(2)).expect("wait").expect("damage frame");
        let d = c.damage.clone().expect("damage rects");
        assert!(covers(&d, 100, 120, 200, 150), "damage {d:?}");
        assert_eq!(px(c, 100, 120), bgr(0x112233));
        assert_eq!(px(c, 299, 269), bgr(0x112233));
        assert_ne!(px(c, 300, 270), bgr(0x112233));
        assert!(c.stamp_ms > 0);
        assert!(c.cursor.is_some());
        quiet(&mut src);

        fill(10, 10, 20, 20, 0xaa0000);
        fill(1000, 800, 30, 30, 0x00bb00);
        let c = src.wait(Duration::from_secs(2)).expect("wait").expect("two rects");
        let d = c.damage.clone().expect("rects");
        assert!(covers(&d, 10, 10, 20, 20) && covers(&d, 1000, 800, 30, 30), "damage {d:?}");
        assert_eq!(px(c, 15, 15), bgr(0xaa0000));
        assert_eq!(px(c, 1010, 810), bgr(0x00bb00));
        quiet(&mut src);

        let t = Instant::now();
        let none = src.wait(Duration::from_millis(250)).expect("idle wait").is_none();
        println!("idle wait 250 ms: none={none}, took {:?}", t.elapsed());

        let mut lat = Vec::new();
        for i in 0..50u32 {
            let rgb = 0x010203 * (i + 1);
            let x = 50 + (i as i16 % 10) * 120;
            let y = 400 + (i as i16 / 10) * 90;
            let t0 = Instant::now();
            fill(x, y, 64, 64, rgb);
            let c = src.wait(Duration::from_secs(2)).expect("wait").expect("frame");
            lat.push(t0.elapsed().as_secs_f64() * 1000.0);
            assert_eq!(px(c, x as u32 + 5, y as u32 + 5), bgr(rgb & 0xffffff), "iteration {i}");
            quiet(&mut src);
        }
        let mut sorted = lat.clone();
        println!(
            "draw->wait latency ms: median {:.2} min {:.2} max {:.2} (50 samples, 64x64 fill)",
            median(&mut sorted),
            lat.iter().cloned().fold(f64::MAX, f64::min),
            lat.iter().cloned().fold(0.0, f64::max)
        );

        let full = src.full();
        let mut t_full = Vec::new();
        for _ in 0..30 {
            let t0 = Instant::now();
            src.grab(&full).expect("grab full");
            t_full.push(t0.elapsed().as_secs_f64() * 1000.0);
        }
        let small = Rect { x: 100, y: 100, w: 256, h: 256 };
        let mut t_small = Vec::new();
        for _ in 0..30 {
            let t0 = Instant::now();
            src.grab(&small).expect("grab small");
            t_small.push(t0.elapsed().as_secs_f64() * 1000.0);
        }
        println!("SHM full frame 1600x1000: median {:.2} ms", median(&mut t_full));
        println!("SHM damage 256x256: median {:.2} ms", median(&mut t_small));

        let shm_copy = src.cap.data.clone();
        src.drop_shm();
        let mut t_plain = Vec::new();
        for _ in 0..10 {
            let t0 = Instant::now();
            src.grab(&full).expect("plain full");
            t_plain.push(t0.elapsed().as_secs_f64() * 1000.0);
        }
        println!("plain GetImage full frame: median {:.2} ms", median(&mut t_plain));
        assert!(shm_copy == src.cap.data, "plain GetImage and MIT-SHM captures differ");
        fill(5, 5, 8, 8, 0x445566);
        let c = src.wait(Duration::from_secs(2)).expect("plain wait").expect("plain frame");
        assert_eq!(px(c, 6, 6), bgr(0x445566));

        draw_conn.free_gc(gc).expect("free gc");
    }

    #[test]
    #[ignore]
    fn xvfb_refuses_missing_display() {
        let e = open(Some(":9999")).err().expect("no such display");
        println!("refusal: {e}");
    }

    #[test]
    fn a_test_never_falls_back_to_the_real_display() {
        let d = |given: Option<&str>, under_test, xvfb: Option<&str>| Displays {
            given: given.map(str::to_string),
            under_test,
            private_xvfb: xvfb.map(str::to_string),
            env_display: Some(":0".into()),
            x0_exists: true,
        };
        assert_eq!(pick_display(d(None, false, None)).unwrap(), ":0");
        assert_eq!(pick_display(d(None, true, Some(":7"))).unwrap(), ":7");
        assert_eq!(pick_display(d(Some(":9"), true, None)).unwrap(), ":9");
        let refused = pick_display(d(None, true, None)).unwrap_err();
        assert_eq!(refused.kind(), io::ErrorKind::PermissionDenied);
        let no_env = Displays { env_display: None, ..d(None, false, None) };
        assert_eq!(pick_display(no_env).unwrap(), ":0");
    }

    #[test]
    fn coalesce_merges_touching_and_overlapping() {
        let r = |x, y, w, h| Rect { x, y, w, h };
        let out = coalesce(vec![r(0, 0, 10, 10), r(10, 0, 10, 10), r(100, 100, 5, 5), r(5, 5, 10, 10)]);
        assert_eq!(out, vec![r(0, 0, 20, 15), r(100, 100, 5, 5)]);
        let many: Vec<Rect> = (0..40).map(|i| r(i * 20, 0, 5, 5)).collect();
        assert_eq!(coalesce(many), vec![r(0, 0, 785, 5)]);
    }

    #[test]
    fn clip_stays_inside() {
        assert_eq!(clip(-5, -5, 10, 10, 100, 100), Some(Rect { x: 0, y: 0, w: 5, h: 5 }));
        assert_eq!(clip(95, 95, 10, 10, 100, 100), Some(Rect { x: 95, y: 95, w: 5, h: 5 }));
        assert_eq!(clip(100, 0, 10, 10, 100, 100), None);
    }
}
