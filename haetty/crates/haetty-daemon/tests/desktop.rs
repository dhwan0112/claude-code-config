#![cfg(target_os = "linux")]

use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use crossbeam_channel::unbounded;
use haetty_daemon::Config;
use haetty_proto::desktop::Source;
use haetty_proto::paths::Endpoint;
use haetty_proto::wire::{ClientMsg, DaemonMsg};
use haetty_proto::{Client, DesktopState, Role};
use x11rb::connection::Connection;
use x11rb::protocol::xproto::{ConnectionExt as _, CreateGCAux, Rectangle};
use x11rb::rust_connection::RustConnection;

const SQUARE: u16 = 16;
const ORIGIN: u16 = 64;
const STAMPS: u32 = 200;
const PERIOD: Duration = Duration::from_micros(33_333);

fn start(name: &str) -> (Endpoint, PathBuf) {
    let dir = haetty_testkit::run_dir(&format!("desktop-{name}"));
    let ep = Endpoint(haetty_testkit::platform::endpoint_path(&dir));
    let cfg = Config {
        endpoint: ep.clone(),
        state_dir: dir.join("state"),
        run_dir: dir.join("rt"),
        idle_exit: Some(Duration::from_secs(2)),
        health_every: haetty_daemon::HEALTH_EVERY,
    };
    haetty_daemon::spawn(cfg);
    let end = Instant::now() + Duration::from_secs(30);
    while Client::connect(&ep, Role::Observe, "probe").is_err() {
        assert!(Instant::now() < end, "daemon did not come up");
        std::thread::sleep(Duration::from_millis(20));
    }
    (ep, dir)
}

fn micros() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_micros() as u64).unwrap_or(0)
}

fn draw(conn: &RustConnection, root: u32, black: u32, white: u32, counter: u32, at: u32) {
    let bits = (u64::from(counter) << 32) | u64::from(at);
    let mut dark = Vec::new();
    let mut light = Vec::new();
    for i in 0..64u16 {
        let r = Rectangle {
            x: (ORIGIN + (i % 8) * SQUARE) as i16,
            y: (ORIGIN + (i / 8) * SQUARE) as i16,
            width: SQUARE,
            height: SQUARE,
        };
        if bits >> i & 1 == 1 {
            light.push(r);
        } else {
            dark.push(r);
        }
    }
    let _ = conn.poly_fill_rectangle(root, black, &dark);
    let _ = conn.poly_fill_rectangle(root, white, &light);
    let _ = conn.flush();
}

fn read(canvas: &haetty_desktop::canvas::Canvas) -> (u32, u32) {
    let mut bits = 0u64;
    for i in 0..64usize {
        let x = usize::from(ORIGIN) + (i % 8) * usize::from(SQUARE) + usize::from(SQUARE) / 2;
        let y = usize::from(ORIGIN) + (i / 8) * usize::from(SQUARE) + usize::from(SQUARE) / 2;
        let px = canvas.pixels[y * usize::from(canvas.width) + x];
        if (px >> 8) & 0xff > 128 {
            bits |= 1 << i;
        }
    }
    ((bits >> 32) as u32, bits as u32)
}

fn percentile(sorted: &[f64], p: f64) -> f64 {
    sorted[((sorted.len() - 1) as f64 * p).round() as usize]
}

fn closed_totals(state: &std::path::Path) -> Option<(u64, u64)> {
    let text = std::fs::read_to_string(state.join("events.log")).ok()?;
    let line = text.lines().find(|l| l.contains("desktop_closed"))?;
    let field = |k: &str| line.split('\t').find_map(|f| f.strip_prefix(k)).and_then(|v| v.parse::<u64>().ok());
    Some((field("frames=")?, field("bytes=")?))
}

#[test]
#[ignore = "needs a private Xvfb: scripts/e2e/xvfb.sh tools/heavy.sh --label rd1-integ -- cargo test -p haetty-daemon --test desktop -- --ignored --nocapture"]
fn stamps_drawn_on_an_xvfb_reach_the_client_canvas_within_a_tenth_of_a_second() {
    let private = std::env::var("HAETTY_XVFB").ok().filter(|v| !v.is_empty());
    if private.is_none() || private != std::env::var("DISPLAY").ok() {
        eprintln!("skipped: run it under scripts/e2e/xvfb.sh, which exports HAETTY_XVFB");
        return;
    }
    let (ep, dir) = start("xvfb");
    let control = Client::connect(&ep, Role::Control, "ctl").unwrap();
    let observer = Client::connect(&ep, Role::Observe, "obs").unwrap();

    let (wtx, wrx) = unbounded();
    let desktop = control
        .open_desktop(
            Source::X11,
            Arc::new(move || {
                let _ = wtx.send(());
            }),
        )
        .unwrap();
    let end = Instant::now() + Duration::from_secs(20);
    while desktop.state() == DesktopState::Opening {
        assert!(Instant::now() < end, "the desktop did not open");
        let _ = wrx.recv_timeout(Duration::from_millis(50));
    }
    assert_eq!(desktop.state(), DesktopState::Open);
    let (w, h) = desktop.size();
    assert!(w >= 1000 && h >= 700, "{w}x{h}");

    let (conn, screen) = RustConnection::connect(None).unwrap();
    let root = conn.setup().roots[screen].root;
    let (black, white) = (conn.generate_id().unwrap(), conn.generate_id().unwrap());
    conn.create_gc(black, root, &CreateGCAux::new().foreground(0x000000)).unwrap();
    conn.create_gc(white, root, &CreateGCAux::new().foreground(0x00ff_ffff)).unwrap();
    conn.flush().unwrap();

    let drawn_at = Arc::new(std::sync::Mutex::new(vec![0u64; STAMPS as usize + 1]));
    let done = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let painter = {
        let (drawn_at, done) = (drawn_at.clone(), done.clone());
        std::thread::spawn(move || {
            let t0 = Instant::now();
            for n in 1..=STAMPS {
                let due = t0 + PERIOD * n;
                if let Some(d) = due.checked_duration_since(Instant::now()) {
                    std::thread::sleep(d);
                }
                let now = micros();
                drawn_at.lock().unwrap()[n as usize] = now;
                draw(&conn, root, black, white, n, now as u32);
            }
            std::thread::sleep(Duration::from_millis(500));
            done.store(true, std::sync::atomic::Ordering::SeqCst);
        })
    };

    let (mut draw_to_decoded, mut capture_to_decoded) = (Vec::new(), Vec::new());
    let mut last = 0u32;
    let mut updates = 0u32;
    let deadline = Instant::now() + Duration::from_secs(60);
    while !done.load(std::sync::atomic::Ordering::SeqCst) && Instant::now() < deadline {
        if wrx.recv_timeout(Duration::from_millis(20)).is_err() {
            continue;
        }
        while let Some(t) = desktop.take() {
            let now = micros();
            let (counter, at) = desktop.with_canvas(read);
            updates += 1;
            if counter > last && counter <= STAMPS {
                let drawn = drawn_at.lock().unwrap()[counter as usize];
                if drawn as u32 == at {
                    draw_to_decoded.push(now.saturating_sub(drawn) as f64 / 1000.0);
                    capture_to_decoded.push((now / 1000).saturating_sub(t.stamp_ms) as f64);
                }
                last = counter;
            }
            desktop.drawn(t.seq);
        }
    }
    painter.join().unwrap();
    assert_eq!(desktop.state(), DesktopState::Open);
    assert_eq!(last, STAMPS, "the last stamp arrived");
    assert!(draw_to_decoded.len() >= 20, "{} stamps seen of {STAMPS}", draw_to_decoded.len());

    let observed = observer.send(&ClientMsg::DesktopOpen { req: 1, source: Source::X11 });
    assert!(observed.is_ok());
    match observer.next_reply(Duration::from_secs(5)) {
        Some(DaemonMsg::Denied { what }) => assert!(what.starts_with("DesktopOpen"), "{what}"),
        other => panic!("an Observe client was not denied: {other:?}"),
    }

    drop(desktop);
    let totals = haetty_testkit::wait_for("the desktop_closed event", Duration::from_secs(10), || {
        closed_totals(&dir.join("state"))
    });

    draw_to_decoded.sort_by(f64::total_cmp);
    capture_to_decoded.sort_by(f64::total_cmp);
    let p95 = percentile(&draw_to_decoded, 0.95);
    println!(
        "desktop {w}x{h}: stamps seen {} of {STAMPS}, client updates {updates}, daemon frames {} bytes {} ({} per frame)",
        draw_to_decoded.len(),
        totals.0,
        totals.1,
        totals.1 / totals.0.max(1)
    );
    println!(
        "draw to decoded ms: p50 {:.1} p95 {:.1} max {:.1}",
        percentile(&draw_to_decoded, 0.5),
        p95,
        draw_to_decoded[draw_to_decoded.len() - 1]
    );
    println!(
        "capture to decoded ms: p50 {:.1} p95 {:.1} max {:.1}",
        percentile(&capture_to_decoded, 0.5),
        percentile(&capture_to_decoded, 0.95),
        capture_to_decoded[capture_to_decoded.len() - 1]
    );
    assert!(p95 < 100.0, "p95 draw to decoded {p95:.1} ms");
    drop(control);
    drop(observer);
    haetty_testkit::remove_dir_all(&dir);
}

#[test]
fn an_observe_client_is_denied_all_three_desktop_messages_on_a_real_daemon() {
    let (ep, dir) = start("denied");
    let observer = Client::connect(&ep, Role::Observe, "obs").unwrap();
    for m in [
        ClientMsg::DesktopOpen { req: 1, source: Source::Auto },
        ClientMsg::DesktopNext { desk: "d".into(), seq: 1 },
        ClientMsg::DesktopClose { desk: "d".into() },
    ] {
        observer.send(&m).unwrap();
        match observer.next_reply(Duration::from_secs(5)) {
            Some(DaemonMsg::Denied { what }) => assert!(what.starts_with("Desktop"), "{what}"),
            other => panic!("{other:?}"),
        }
    }
    drop(observer);
    haetty_testkit::remove_dir_all(&dir);
}
