use std::time::{Duration, Instant};

use haetty_core::SessionEvent;
use haetty_proto::paths::Endpoint;
use haetty_proto::wire::{CreateSpec, Grid};
use haetty_proto::{Client, Role};

fn main() {
    let mut socket = None;
    let mut secs = 10u64;
    let mut command = vec![];
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        match a.as_str() {
            "--socket" => socket = args.next(),
            "--secs" => secs = args.next().and_then(|s| s.parse().ok()).unwrap_or(secs),
            "--" => {
                command = args.by_ref().collect();
            }
            other => panic!("unknown argument {other}"),
        }
    }
    let ep = Endpoint(socket.expect("--socket PATH").into());
    assert!(!command.is_empty(), "-- PROGRAM [ARGS...]");
    let c = Client::connect(&ep, Role::Control, "attach").expect("connect");
    let id = c
        .create(CreateSpec {
            program: command.remove(0),
            args: command,
            cwd: None,
            env: vec![("PS1".into(), "$ ".into())],
            size: Grid { cols: 120, rows: 36, cell_width: 9, cell_height: 18 },
            scrollback_limit: 12_000_000,
            default_fg: [220, 220, 220],
            default_bg: [30, 30, 30],
            palette: vec![],
            cursor_color: None,
            claude_integration: false,
            shell_integration: false,
            ide_integration: false,
            program_status: false,
            engine: std::env::var("HAETTY_ENGINE").unwrap_or_default(),
        })
        .expect("create");
    let s = c.attach(&id, None).expect("attach");
    let end = Instant::now() + Duration::from_secs(secs);
    let mut frames = 0u64;
    while Instant::now() < end {
        if let Ok(SessionEvent::Wakeup) = s.events.recv_timeout(Duration::from_millis(100)) {
            s.handle.snapshot();
            frames += 1;
        }
    }
    println!("attach: {secs} s, {frames} wakeups");
    let _ = c.close(&id);
}
