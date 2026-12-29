use std::fs;
use std::io::{self, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::path::Path;
use std::time::Duration;

use super::dbus::{Call, Connection, Value, PORTAL_DEST, PORTAL_PATH};
use super::pipewire::Stream;
use super::source::{Captured, Source};

const TOKEN_FILE: &str = "desktop-portal-token";
const SCREENCAST: &str = "org.freedesktop.portal.ScreenCast";
const CONSENT_WAIT: Duration = Duration::from_secs(120);
const STEP_WAIT: Duration = Duration::from_secs(30);
const NO_CONSENT: &str = "the screen-sharing consent was not given on this machine";
const MAX_TOKEN_BYTES: usize = 512;

const SOURCE_MONITOR: u32 = 1;
const CURSOR_EMBEDDED: u32 = 2;
const CURSOR_METADATA: u32 = 4;
const PERSIST_UNTIL_REVOKED: u32 = 2;

struct Session {
    conn: Connection,
    handle: String,
}

impl Drop for Session {
    fn drop(&mut self) {
        let _ = self.conn.notify(Call {
            dest: PORTAL_DEST,
            path: self.handle.clone(),
            interface: "org.freedesktop.portal.Session",
            member: "Close",
            body: vec![],
        });
    }
}

struct PortalSource {
    stream: Stream,
    _session: Session,
}

impl Source for PortalSource {
    fn wait(&mut self, timeout: Duration) -> io::Result<Option<&Captured>> {
        self.stream.wait(timeout)
    }

    fn current(&self) -> Option<&Captured> {
        self.stream.current()
    }
}

pub(crate) fn open(state_dir: &Path) -> io::Result<Box<dyn Source>> {
    Ok(Box::new(open_within(state_dir, CONSENT_WAIT)?))
}

fn read_token(state_dir: &Path) -> Option<String> {
    let text = fs::read_to_string(state_dir.join(TOKEN_FILE)).ok()?;
    let t = text.trim();
    let sane = !t.is_empty() && t.len() <= MAX_TOKEN_BYTES && t.chars().all(|c| c.is_ascii_graphic());
    sane.then(|| t.to_string())
}

fn save_token(state_dir: &Path, token: &str) -> io::Result<()> {
    fs::create_dir_all(state_dir)?;
    let tmp = state_dir.join(format!("{TOKEN_FILE}.tmp"));
    let mut f = fs::OpenOptions::new().write(true).create(true).truncate(true).mode(0o600).open(&tmp)?;
    f.write_all(token.as_bytes())?;
    f.sync_all()?;
    drop(f);
    fs::rename(&tmp, state_dir.join(TOKEN_FILE))
}

fn refused(step: &str, code: u32) -> io::Error {
    if code == 1 {
        io::Error::new(io::ErrorKind::PermissionDenied, NO_CONSENT)
    } else {
        io::Error::other(format!("the screen-sharing portal refused {step} (code {code})"))
    }
}

fn open_within(state_dir: &Path, consent_wait: Duration) -> io::Result<PortalSource> {
    let mut conn = Connection::connect_session()?;
    let modes = conn.get_property(SCREENCAST, "AvailableCursorModes").map_err(|e| {
        io::Error::new(e.kind(), format!("the screen-sharing portal is not available on this machine: {e}"))
    })?;
    let cursor_mode = match modes.as_u32() {
        Some(m) if m & CURSOR_METADATA != 0 => CURSOR_METADATA,
        _ => CURSOR_EMBEDDED,
    };

    let (code, results) = conn.portal_request(
        "CreateSession",
        vec![],
        vec![("session_handle_token", Value::Str("haetty_session".into()))],
        "haetty_create",
        STEP_WAIT,
    )?;
    if code != 0 {
        return Err(refused("CreateSession", code));
    }
    let handle = results
        .get("session_handle")
        .and_then(Value::as_str)
        .ok_or_else(|| io::Error::other("the screen-sharing portal returned no session"))?
        .to_string();
    let mut session = Session { conn, handle: handle.clone() };

    let mut options = vec![
        ("types", Value::U32(SOURCE_MONITOR)),
        ("multiple", Value::Bool(false)),
        ("cursor_mode", Value::U32(cursor_mode)),
        ("persist_mode", Value::U32(PERSIST_UNTIL_REVOKED)),
    ];
    if let Some(token) = read_token(state_dir) {
        options.push(("restore_token", Value::Str(token)));
    }
    let (code, _) = session.conn.portal_request(
        "SelectSources",
        vec![Value::Path(handle.clone())],
        options,
        "haetty_select",
        STEP_WAIT,
    )?;
    if code != 0 {
        return Err(refused("SelectSources", code));
    }

    let started = session.conn.portal_request(
        "Start",
        vec![Value::Path(handle.clone()), Value::Str(String::new())],
        vec![],
        "haetty_start",
        consent_wait,
    );
    let (code, results) = match started {
        Ok(r) => r,
        Err(e) if e.kind() == io::ErrorKind::TimedOut => {
            return Err(io::Error::new(io::ErrorKind::PermissionDenied, NO_CONSENT));
        }
        Err(e) => return Err(e),
    };
    if code != 0 {
        return Err(refused("Start", code));
    }
    if let Some(fresh) = results.get("restore_token").and_then(Value::as_str) {
        if let Err(e) = save_token(state_dir, fresh) {
            log::warn!("desktop: the portal restore token could not be saved: {e}");
        }
    }
    let node = results
        .get("streams")
        .and_then(Value::as_items)
        .and_then(|streams| streams.first())
        .and_then(Value::as_items)
        .and_then(|stream| stream.first())
        .and_then(Value::as_u32)
        .ok_or_else(|| io::Error::other("the screen-sharing portal returned no stream"))?;

    let mut reply = session.conn.call(
        Call {
            dest: PORTAL_DEST,
            path: PORTAL_PATH.into(),
            interface: SCREENCAST,
            member: "OpenPipeWireRemote",
            body: vec![Value::Path(handle), Value::vardict(vec![])],
        },
        STEP_WAIT,
    )?;
    let fd = match reply.body.first() {
        Some(Value::Fd(i)) => reply.take_fd(*i),
        _ => None,
    }
    .ok_or_else(|| io::Error::other("the screen-sharing portal returned no PipeWire connection"))?;

    let stream = Stream::connect(fd, node)?;
    Ok(PortalSource { stream, _session: session })
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;
    use std::time::Instant;

    use super::*;

    #[test]
    fn the_token_file_is_replaced_whole_and_private() {
        let dir = haetty_testkit::run_dir("portal-token");
        assert!(read_token(&dir).is_none());
        save_token(&dir, "abc-123").unwrap();
        save_token(&dir, "def-456").unwrap();
        assert_eq!(read_token(&dir).as_deref(), Some("def-456"));
        let mode = std::os::unix::fs::PermissionsExt::mode(&fs::metadata(dir.join(TOKEN_FILE)).unwrap().permissions());
        assert_eq!(mode & 0o777, 0o600);
        assert!(!dir.join(format!("{TOKEN_FILE}.tmp")).exists());
        fs::write(dir.join(TOKEN_FILE), "bad token with spaces").unwrap();
        assert!(read_token(&dir).is_none());
        fs::write(dir.join(TOKEN_FILE), "x".repeat(MAX_TOKEN_BYTES + 1)).unwrap();
        assert!(read_token(&dir).is_none());
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_refusal_with_code_one_is_the_consent_message() {
        let e = refused("Start", 1);
        assert_eq!(e.to_string(), NO_CONSENT);
        assert_ne!(refused("Start", 2).to_string(), NO_CONSENT);
    }

    struct Cleanup {
        dir: PathBuf,
        keep: PathBuf,
    }

    impl Drop for Cleanup {
        fn drop(&mut self) {
            if let Some(fresh) = read_token(&self.dir.join("state")) {
                let _ = fs::write(&self.keep, fresh);
            }
            let _ = fs::remove_dir_all(&self.dir);
        }
    }

    #[test]
    #[ignore]
    fn live_frames_from_a_stored_token() {
        let keep = PathBuf::from(
            std::env::var("HAETTY_PORTAL_TOKEN_SRC").expect("HAETTY_PORTAL_TOKEN_SRC names the token file"),
        );
        let dir = haetty_testkit::run_dir("portal-live");
        let _cleanup = Cleanup { dir: dir.clone(), keep: keep.clone() };
        let state = dir.join("state");
        fs::create_dir_all(&state).unwrap();
        fs::copy(&keep, state.join(TOKEN_FILE)).unwrap();

        let t0 = Instant::now();
        let mut source = match open_within(&state, Duration::from_secs(10)) {
            Ok(s) => s,
            Err(e) if e.to_string() == NO_CONSENT => panic!("token rejected, a new consent is needed"),
            Err(e) => panic!("opening the portal source failed: {e}"),
        };
        println!("open took {} ms", t0.elapsed().as_millis());

        let run = Instant::now();
        let mut frames = 0u32;
        let mut known_damage = 0u32;
        let mut cursors = 0u32;
        let mut latencies = Vec::new();
        let mut first_frame_ms = None;
        let mut shape = None;
        while run.elapsed() < Duration::from_secs(5) {
            let got = source.wait(Duration::from_millis(500)).unwrap();
            let Some(c) = got else {
                continue;
            };
            let now = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_millis() as u64)
                .unwrap_or(0);
            latencies.push(now.saturating_sub(c.stamp_ms));
            assert_eq!(c.data.len(), c.stride * c.height as usize);
            frames += 1;
            known_damage += u32::from(c.damage.is_some());
            cursors += u32::from(c.cursor.is_some());
            first_frame_ms.get_or_insert(run.elapsed().as_millis());
            shape = Some((c.width, c.height, c.stride, c.data.len()));
        }
        let secs = run.elapsed().as_secs_f64();
        latencies.sort_unstable();
        println!("frames {frames} in {secs:.2} s = {:.1} fps", f64::from(frames) / secs);
        println!("first frame after {:?} ms", first_frame_ms);
        println!("frames with known damage {known_damage}, with a cursor {cursors}");
        if let (Some(lo), Some(hi)) = (latencies.first(), latencies.last()) {
            println!("dequeue to Captured ms: min {lo} median {} max {hi}", latencies[latencies.len() / 2]);
        }
        println!("size, stride, bytes of the last frame: {shape:?}");
        drop(source);
        assert!(frames >= 1, "no frame within 5 s");
    }
}
