use std::time::{Duration, Instant};

use haetty_core::*;
use haetty_testkit::platform::{os, shell};

#[cfg(unix)]
const PROBE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/helpers/probe.py");

const QUERIES_DONE: Duration = Duration::from_secs(if cfg!(windows) { 30 } else { 20 });
const INPUT_READY: Duration = Duration::from_secs(if cfg!(windows) { 30 } else { 10 });

const PS: &str = "$e = [char]27; $a = [char]7; $st = \"$e\" + [char]92; \
     [Console]::OutputEncoding = [Text.Encoding]::UTF8; function w($t) { [Console]::Write($t) }; \
     function val($n) { $x = [Environment]::GetEnvironmentVariable($n); if ($null -eq $x) { 'unset' } else { $x } }; ";

fn sh(unix: &str, windows: &str) -> Vec<String> {
    let (program, mut args) = shell(os(unix, &format!("{PS}{windows}")));
    args.insert(0, program);
    args
}

fn command<S: AsRef<str>>(args: &[S]) -> CommandSpec {
    CommandSpec::new(args[0].as_ref()).args(args[1..].iter().map(|a| a.as_ref()))
}

fn config(command: CommandSpec) -> SessionConfig {
    let conpty_dir = cfg!(windows).then(|| haetty_testkit::root().join("conpty"));
    SessionConfig { pty: PtyOptions { conpty_dir, ..Default::default() }, ..SessionConfig::new(command) }
}

fn spawn<S: AsRef<str>>(args: &[S], cols: u16, rows: u16) -> Session {
    let mut cfg = config(command(args));
    cfg.size = GridSize::new(cols, rows);
    Session::spawn(cfg).expect("spawn")
}

fn wait_text(s: &Session, text: &str, timeout: Duration) -> Vec<SessionEvent> {
    let end = Instant::now() + timeout;
    let mut seen = vec![];
    loop {
        if s.handle.snapshot().unwrap().contains(text) {
            return seen;
        }
        assert!(
            Instant::now() < end,
            "timed out waiting for {text:?}; screen:\n{}",
            s.handle.snapshot().unwrap().text()
        );
        if let Ok(ev) = s.events.recv_timeout(Duration::from_millis(50)) {
            seen.push(ev);
        }
    }
}

fn screen_lines(s: &Session) -> Vec<String> {
    let snap = s.handle.snapshot().unwrap();
    (0..snap.rows).map(|y| snap.row_text(y)).collect()
}

fn line_with(s: &Session, prefix: &str) -> String {
    screen_lines(s)
        .into_iter()
        .find(|l| l.starts_with(prefix))
        .unwrap_or_else(|| panic!("no line starting with {prefix:?}"))
}

#[cfg(windows)]
const WIN_PROBE: &str = r#"$ErrorActionPreference = 'Stop'
Add-Type -TypeDefinition @'
using System;
using System.Collections.Generic;
using System.Runtime.InteropServices;
using System.Text;
using System.Threading;
public static class HaettyVtProbe {
    [DllImport("kernel32.dll")] static extern IntPtr GetStdHandle(int n);
    [DllImport("kernel32.dll")] static extern bool GetConsoleMode(IntPtr h, out uint m);
    [DllImport("kernel32.dll")] static extern bool SetConsoleMode(IntPtr h, uint m);
    [DllImport("kernel32.dll")] static extern bool WriteFile(IntPtr h, byte[] b, uint n, out uint w, IntPtr o);
    [DllImport("kernel32.dll")] static extern bool ReadFile(IntPtr h, byte[] b, uint n, out uint r, IntPtr o);
    static readonly List<byte> got = new List<byte>();
    public static void Start() {
        IntPtr i = GetStdHandle(-10), o = GetStdHandle(-11);
        uint m;
        GetConsoleMode(i, out m);
        SetConsoleMode(i, (m & ~7u) | 0x200u);
        GetConsoleMode(o, out m);
        SetConsoleMode(o, m | 5u);
        Thread t = new Thread(() => {
            byte[] b = new byte[4096];
            uint r;
            while (ReadFile(i, b, 4096, out r, IntPtr.Zero) && r > 0) {
                lock (got) { for (int k = 0; k < r; k++) got.Add(b[k]); }
            }
        });
        t.IsBackground = true;
        t.Start();
    }
    public static void Raw(string s) {
        byte[] b = Encoding.UTF8.GetBytes(s);
        uint w;
        WriteFile(GetStdHandle(-11), b, (uint)b.Length, out w, IntPtr.Zero);
    }
    public static void Emit(string s) { Raw(s + "\r\n"); }
    public static void Clear() { lock (got) { got.Clear(); } }
    static string Esc(byte[] arr) {
        StringBuilder s = new StringBuilder();
        foreach (byte c in arr) {
            if (c == 0x1b) s.Append("\\e");
            else if (c == 0x0d) s.Append("\\r");
            else if (c == 0x0a) s.Append("\\n");
            else if (c == 0x07) s.Append("\\a");
            else if (c >= 0x20 && c < 0x7f) s.Append((char)c);
            else s.AppendFormat("\\x{0:x2}", c);
        }
        return s.ToString();
    }
    static bool Done(List<byte> b, string end) {
        int n = b.Count;
        if (n == 0) return false;
        if (end == "st") return (n >= 2 && b[n - 2] == 0x1b && b[n - 1] == (byte)'\\') || b[n - 1] == 0x07;
        return b[n - 1] == (byte)end[0];
    }
    public static string Ask(string q, string end, int ms) {
        Clear();
        Raw(q);
        DateTime lim = DateTime.UtcNow.AddMilliseconds(ms);
        while (DateTime.UtcNow < lim) {
            lock (got) { if (Done(got, end)) break; }
            Thread.Sleep(15);
        }
        byte[] snap;
        lock (got) { snap = got.ToArray(); got.Clear(); }
        return Esc(snap);
    }
    public static byte[] NextChunk(int ms) {
        DateTime lim = DateTime.UtcNow.AddMilliseconds(ms);
        while (DateTime.UtcNow < lim) {
            bool any;
            lock (got) { any = got.Count > 0; }
            if (any) {
                Thread.Sleep(25);
                lock (got) { byte[] a = got.ToArray(); got.Clear(); return a; }
            }
            Thread.Sleep(10);
        }
        return new byte[0];
    }
    public static string FormatChunk(byte[] b) { return Esc(b); }
}
'@
[HaettyVtProbe]::Start()
$e = [char]27
$st = "$e\"
if ($args[0] -eq 'queries') {
    foreach ($row in @(
        @('DA1', "$e[c", 'c'),
        @('DA2', "$e[>c", 'c'),
        @('XTVERSION', "$e[>0q", 'st'),
        @('DECRQM_2026', "$e[?2026`$p", 'y'),
        @('DECRQM_2004', "$e[?2004`$p", 'y'),
        @('DECRQM_1006', "$e[?1006`$p", 'y'),
        @('KITTY_Q', "$e[?u", 'u'),
        @('CPR', "$e[6n", 'R'),
        @('SIZE_CELLS', "$e[18t", 't'),
        @('SIZE_PX', "$e[14t", 't'),
        @('CELL_PX', "$e[16t", 't'),
        @('COLOR_SCHEME', "$e[?996n", 'n'),
        @('OSC10_FG', "$e]10;?$st", 'st'),
        @('OSC11_BG', "$e]11;?$st", 'st')
    )) {
        [HaettyVtProbe]::Emit("$($row[0])=$([HaettyVtProbe]::Ask($row[1], $row[2], 1500))")
    }
    [HaettyVtProbe]::Raw("$e[>1u")
    [HaettyVtProbe]::Emit("KITTY_AFTER_PUSH=$([HaettyVtProbe]::Ask("$e[?u", 'u', 1500))")
    [HaettyVtProbe]::Raw("$e[<u")
    [HaettyVtProbe]::Emit('DONE')
} else {
    [HaettyVtProbe]::Raw("$e[?1006h$e[?1003h$e[?2004h$e[?1004h$e[>1u")
    Start-Sleep -Milliseconds 100
    [HaettyVtProbe]::Clear()
    [HaettyVtProbe]::Emit('READY')
    while ($true) {
        $b = [HaettyVtProbe]::NextChunk(20000)
        if ($b.Length -eq 0) { [HaettyVtProbe]::Emit('TIMEOUT'); break }
        $f = [HaettyVtProbe]::FormatChunk($b)
        [HaettyVtProbe]::Emit("GOT $f")
        if ($f -eq 'q' -or $f -eq '\e[113u') { break }
    }
    [HaettyVtProbe]::Emit('DONE')
}
"#;

#[cfg(windows)]
fn spawn_win_probe(mode: &str, cols: u16, rows: u16) -> (Session, std::path::PathBuf) {
    let dir = haetty_testkit::run_dir(&format!("vt-probe-{mode}"));
    let temp = dir.join("temp");
    std::fs::create_dir_all(&temp).unwrap();
    let script = dir.join("probe.ps1");
    std::fs::write(&script, WIN_PROBE).unwrap();
    let ps = haetty_testkit::fake::powershell().to_string_lossy().into_owned();
    let script_arg = script.to_string_lossy().into_owned();
    let args = [
        ps.as_str(),
        "-NoProfile",
        "-NonInteractive",
        "-ExecutionPolicy",
        "Bypass",
        "-File",
        script_arg.as_str(),
        mode,
    ];
    let mut cfg = config(command(&args).env("TEMP", &temp).env("TMP", &temp));
    cfg.pty.conpty_sideload = false;
    cfg.size = GridSize::new(cols, rows);
    let s = Session::spawn(cfg).expect("spawn");
    assert!(s.handle.backend().contains("embedded"), "{}", s.handle.backend());
    (s, dir)
}

#[test]
fn answers_startup_queries() {
    #[cfg(unix)]
    let s = spawn(&["python3", PROBE, "queries"], 100, 30);
    #[cfg(windows)]
    let (s, _dir) = spawn_win_probe("queries", 100, 30);
    wait_text(&s, "DONE", QUERIES_DONE);
    assert_eq!(line_with(&s, "XTVERSION="), format!("XTVERSION=\\eP>|{XTVERSION}\\e\\"));
    assert_eq!(line_with(&s, "DECRQM_2026="), "DECRQM_2026=\\e[?2026;2$y");
    assert_eq!(line_with(&s, "KITTY_Q="), "KITTY_Q=\\e[?0u");
    assert_eq!(line_with(&s, "KITTY_AFTER_PUSH="), "KITTY_AFTER_PUSH=\\e[?1u");
    assert_eq!(line_with(&s, "SIZE_CELLS="), "SIZE_CELLS=\\e[8;30;100t");
    assert_eq!(line_with(&s, "COLOR_SCHEME="), "COLOR_SCHEME=\\e[?997;1n");
    assert_eq!(line_with(&s, "OSC11_BG="), "OSC11_BG=\\e]11;rgb:1414/1414/1414\\e\\");
    assert!(line_with(&s, "DA1=").starts_with("DA1=\\e[?62;"));
    #[cfg(windows)]
    {
        drop(s);
        haetty_testkit::remove_dir_all(&_dir);
    }
}

#[cfg(unix)]
#[test]
fn osc_7501_is_answered_and_reported_only_when_turned_on() {
    for on in [false, true] {
        let mut cfg = config(command(&["python3", PROBE, "status"]));
        cfg.size = GridSize::new(100, 30);
        cfg.program_status = on;
        let s = Session::spawn(cfg).expect("spawn");
        let mut seen = wait_text(&s, "DONE", Duration::from_secs(20));
        let line = line_with(&s, "STATUS=");
        assert_eq!(line.starts_with("STATUS=\\e]7501;?\\e\\\\e[?62;"), on, "{line}");
        assert!(line.contains("\\e[?62;"), "DA1 still answers: {line}");
        while let Ok(ev) = s.events.recv_timeout(Duration::from_millis(300)) {
            seen.push(ev);
        }
        let states: Vec<ProgramStatus> = seen
            .iter()
            .filter_map(|e| match e {
                SessionEvent::ProgramStatus(p) => Some(*p),
                _ => None,
            })
            .collect();
        let want = if on {
            vec![
                ProgramStatus { state: StatusState::Blocked, kind: Some(StatusKind::Permission), app: None },
                ProgramStatus { state: StatusState::Done, kind: None, app: None },
            ]
        } else {
            vec![]
        };
        assert_eq!(states, want);
    }
}

#[cfg(windows)]
#[test]
fn osc_7501_through_the_embedded_console_host_is_answered_and_reported_only_when_turned_on() {
    let helper = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/helpers/osc7501.ps1").replace('/', "\\");
    let powershell = haetty_testkit::fake::powershell().to_string_lossy().into_owned();
    let blocked = b"\x1b]7501;state=blocked:kind=permission:msg=dHJ1c3QgdGhpcyBmb2xkZXI=\x07";
    for on in [false, true] {
        let args = [
            powershell.as_str(),
            "-NoProfile",
            "-NonInteractive",
            "-ExecutionPolicy",
            "Bypass",
            "-File",
            helper.as_str(),
        ];
        let dir = haetty_testkit::run_dir(&format!("osc7501-{on}"));
        let temp = dir.join("temp");
        std::fs::create_dir_all(&temp).unwrap();
        let mut cfg = config(command(&args).env("TEMP", &temp).env("TMP", &temp));
        cfg.pty.conpty_sideload = false;
        cfg.size = GridSize::new(100, 30);
        cfg.program_status = on;
        let raw = dir.join("raw.bin");
        cfg.raw_log = Some(raw.clone());
        let s = Session::spawn(cfg).expect("spawn");
        assert!(s.handle.backend().contains("embedded"), "{}", s.handle.backend());
        let mut seen = wait_text(&s, "DONE", Duration::from_secs(30));
        let line = line_with(&s, "STATUS=");
        assert_eq!(line.starts_with("STATUS=\\e]7501;?\\e\\\\e[?62;"), on, "{line}");
        assert!(line.contains("\\e[?62;"), "DA1 still answers: {line}");
        while let Ok(ev) = s.events.recv_timeout(Duration::from_millis(300)) {
            seen.push(ev);
        }
        let states: Vec<ProgramStatus> = seen
            .iter()
            .filter_map(|e| match e {
                SessionEvent::ProgramStatus(p) => Some(*p),
                _ => None,
            })
            .collect();
        let want = if on {
            vec![
                ProgramStatus { state: StatusState::Blocked, kind: Some(StatusKind::Permission), app: None },
                ProgramStatus { state: StatusState::Working, kind: None, app: Some(StatusApp::Other) },
                ProgramStatus { state: StatusState::Done, kind: None, app: None },
                ProgramStatus { state: StatusState::Clear, kind: None, app: None },
            ]
        } else {
            vec![]
        };
        assert_eq!(states, want);
        drop(s);
        let bytes = std::fs::read(&raw).unwrap();
        assert!(bytes.windows(blocked.len()).any(|w| w == blocked), "the record as the program wrote it");
    }
}

#[test]
fn encodes_keys_mouse_paste_focus() {
    #[cfg(unix)]
    let s = spawn(&["python3", PROBE, "echo-input", "1006", "1003", "2004", "1004", "kitty=1"], 80, 30);
    #[cfg(windows)]
    let (s, _dir) = spawn_win_probe("echo-input", 80, 30);
    wait_text(&s, "READY", INPUT_READY);
    let h = &s.handle;
    let gs = GridSize::new(80, 30);

    h.key(KeyInput::parse("shift+Enter").unwrap());
    wait_text(&s, "GOT \\e[13;2u", Duration::from_secs(5));
    h.key(KeyInput::parse("ctrl+c").unwrap());
    wait_text(&s, "GOT \\e[99;5u", Duration::from_secs(5));
    h.key(KeyInput::press(Key::Unidentified).with_text("한"));
    wait_text(&s, "GOT \\xed\\x95\\x9c", Duration::from_secs(5));

    h.wheel(-2, 10, 5, Mods::empty());
    wait_text(&s, "GOT \\e[<64;11;6M\\e[<64;11;6M", Duration::from_secs(5));

    let press = MouseInput::at_cell(MouseAction::Press, Some(MouseButton::Left), 3, 4, gs);
    h.mouse(press);
    wait_text(&s, "GOT \\e[<0;4;5M", Duration::from_secs(5));

    h.paste("a\nb");
    wait_text(&s, "GOT \\e[200~a", Duration::from_secs(5));

    h.focus(true);
    wait_text(&s, "GOT \\e[I", Duration::from_secs(5));
    h.key(KeyInput::parse("q").unwrap());
    wait_text(&s, "DONE", Duration::from_secs(5));
    #[cfg(windows)]
    {
        drop(s);
        haetty_testkit::remove_dir_all(&_dir);
    }
}

#[cfg(windows)]
#[test]
fn keypad_navigation_keys_reach_a_console_program_as_navigation_keys() {
    let script = r#"'READY'; while ($true) { $k = [Console]::ReadKey($true); "GOT <$($k.Key)>" }"#;
    for engine in [vt::EngineKind::Ghostty, vt::EngineKind::Native] {
        let mut cfg = config(command(&sh("", script)));
        cfg.size = GridSize::new(60, 30);
        cfg.engine = engine;
        let s = Session::spawn(cfg).expect("spawn");
        wait_text(&s, "READY", Duration::from_secs(20));
        for (key, name) in [
            (Key::NumpadDown, "DownArrow"),
            (Key::NumpadUp, "UpArrow"),
            (Key::NumpadLeft, "LeftArrow"),
            (Key::NumpadRight, "RightArrow"),
            (Key::NumpadHome, "Home"),
            (Key::NumpadEnd, "End"),
            (Key::NumpadPageUp, "PageUp"),
            (Key::NumpadPageDown, "PageDown"),
            (Key::NumpadInsert, "Insert"),
            (Key::NumpadDelete, "Delete"),
        ] {
            s.handle.key(KeyInput::press(key));
            wait_text(&s, &format!("GOT <{name}>"), Duration::from_secs(5));
        }
        s.handle.key(KeyInput::press(Key::Numpad2));
        s.handle.key(KeyInput::press(Key::Enter).with_text("\r"));
        wait_text(&s, "GOT <Enter>", Duration::from_secs(5));
        let got = s.handle.snapshot().unwrap().text().matches("GOT <").count();
        assert_eq!(got, 11, "{engine:?}: ten navigation keys and Enter, nothing for the bare keypad digit");
    }
}

#[test]
fn osc_events_title_notification_progress_bell() {
    let script = r#"printf '\033]0;my title\007'; printf '\033]9;needs input\007'; printf '\033]777;notify;T;B\033\\'; printf '\033]9;4;1;40\007'; printf '\007'; echo end"#;
    let windows =
        r#"w "${e}]0;my title${a}${e}]9;needs input${a}${e}]777;notify;T;B${st}${e}]9;4;1;40${a}${a}"; 'end'"#;
    let s = spawn(&sh(script, windows), 40, 5);
    let evs = wait_text(&s, "end", Duration::from_secs(5));
    let mut evs = evs;
    while let Ok(e) = s.events.recv_timeout(Duration::from_millis(200)) {
        evs.push(e);
    }
    let has = |pred: &dyn Fn(&SessionEvent) -> bool| evs.iter().any(pred);
    assert!(has(&|e| matches!(e, SessionEvent::Title(t) if t == "my title")), "{evs:?}");
    assert!(
        has(&|e| matches!(e, SessionEvent::Notification { title: None, body } if body == "needs input")),
        "{evs:?}"
    );
    assert!(
        has(&|e| matches!(e, SessionEvent::Notification { title: Some(t), body } if t == "T" && body == "B")),
        "{evs:?}"
    );
    assert!(has(&|e| matches!(e, SessionEvent::Progress(Progress::Normal(40)))), "{evs:?}");
    assert!(has(&|e| matches!(e, SessionEvent::Bell)), "{evs:?}");
    assert_eq!(s.handle.snapshot().unwrap().title, "my title");
}

#[test]
fn synchronized_output_holds_wakeups() {
    let script = r#"sleep 0.3; printf '\033[?2026hhalf'; sleep 0.4; printf ' done\033[?2026l'; sleep 0.5"#;
    let windows = r#"Start-Sleep -Milliseconds 300; w "${e}[?2026hhalf"; Start-Sleep -Milliseconds 400; w " done${e}[?2026l"; Start-Sleep -Milliseconds 500"#;
    let mut cfg = config(command(&sh(script, windows)));
    cfg.size = GridSize::new(40, 5);
    cfg.sync_timeout = Duration::from_secs(30);
    let s = Session::spawn(cfg).expect("spawn");
    let t0 = Instant::now();
    let mut wakeups = vec![];
    let mut whole = false;
    while !whole && t0.elapsed() < Duration::from_secs(if cfg!(windows) { 20 } else { 10 }) {
        if let Ok(SessionEvent::Wakeup) = s.events.recv_timeout(Duration::from_millis(20)) {
            wakeups.push(t0.elapsed());
            let snap = s.handle.snapshot().unwrap();
            assert!(!(snap.contains("half") && !snap.contains("done")), "half frame exposed at {:?}", t0.elapsed());
            whole = snap.contains("half done");
        }
    }
    assert!(whole || s.handle.snapshot().unwrap().contains("half done"), "no \"half done\" in {:?}", t0.elapsed());
    assert!(!wakeups.is_empty());
}

#[test]
fn sync_timeout_forces_redraw() {
    let script = r#"printf '\033[?2026hstuck'; sleep 2"#;
    let mut cfg = config(command(&sh(script, r#"w "${e}[?2026hstuck"; Start-Sleep 8"#)));
    cfg.size = GridSize::new(40, 5);
    cfg.sync_timeout = Duration::from_millis(200);
    let s = Session::spawn(cfg).unwrap();
    let t0 = Instant::now();
    let mut got = None;
    while t0.elapsed() < Duration::from_millis(if cfg!(windows) { 5000 } else { 1500 }) {
        if let Ok(SessionEvent::Wakeup) = s.events.recv_timeout(Duration::from_millis(20)) {
            if s.handle.snapshot().unwrap().contains("stuck") {
                got = Some(t0.elapsed());
                break;
            }
        }
    }
    let at = got.expect("no redraw while sync output stayed on");
    assert!(at >= Duration::from_millis(150), "redrawn too early: {at:?}");
}

#[test]
fn resize_reaches_child() {
    let windows = r#"$size = { "$([Console]::WindowHeight) $([Console]::WindowWidth)" }; & $size; [void][Console]::ReadLine(); & $size; Start-Sleep -Milliseconds 200"#;
    let s = spawn(&sh("stty size; read x; stty size; sleep 0.2", windows), 50, 10);
    wait_text(&s, "10 50", Duration::from_secs(5));
    s.handle.resize(GridSize::new(70, 20));
    let _ = s.handle.snapshot();
    s.handle.write(b"\r".to_vec());
    wait_text(&s, "20 70", Duration::from_secs(5));
    let snap = s.handle.snapshot().unwrap();
    assert_eq!((snap.cols, snap.rows), (70, 20));
}

#[test]
fn cell_attributes_and_wide_chars() {
    let script = r#"printf '\033[1;38;2;255;0;0mR\033[0m한x\n'; sleep 0.3"#;
    let s = spawn(&sh(script, r#"w "${e}[1;38;2;255;0;0mR${e}[0m한x`n"; Start-Sleep -Milliseconds 300"#), 20, 3);
    wait_text(&s, "R한x", Duration::from_secs(5));
    let snap = s.handle.snapshot().unwrap();
    let r = snap.cell(0, 0).unwrap();
    assert_eq!(r.text, "R");
    assert_eq!(r.fg, Some(Rgb { r: 255, g: 0, b: 0 }));
    assert!(r.flags.has(CellFlags::BOLD));
    assert_eq!(snap.cell(1, 0).unwrap().width, Width::Wide);
    assert_eq!(snap.cell(2, 0).unwrap().width, Width::Spacer);
    assert_eq!(snap.cell(3, 0).unwrap().text, "x");
}

#[test]
fn variation_selectors_stay_in_cell_text() {
    let script = r#"printf 'A\342\217\270\357\270\217B\342\232\240\357\270\216C\n\033[?2027hA\342\217\270\357\270\217B\342\232\240\357\270\216C\nEND\n'; sleep 0.3"#;
    let windows = r#"$t = "A$([char]0x23F8)$([char]0xFE0F)B$([char]0x26A0)$([char]0xFE0E)C"; w "$t`n${e}[?2027h$t`nEND`n"; Start-Sleep -Milliseconds 300"#;
    let s = spawn(&sh(script, windows), 20, 4);
    wait_text(&s, "END", Duration::from_secs(5));
    let snap = s.handle.snapshot().unwrap();
    for y in 0..2 {
        let row: Vec<_> = (0..8).map(|x| snap.cell(x, y).unwrap().clone()).collect();
        eprintln!("row {y}: {:?}", row.iter().map(|c| (c.text.clone(), c.width)).collect::<Vec<_>>());
        let pause = row.iter().find(|c| c.text.starts_with('\u{23f8}')).expect("⏸ cell");
        assert_eq!(pause.text, "\u{23f8}\u{fe0f}");
        assert_eq!(pause.width, if y == 0 { Width::Narrow } else { Width::Wide });
        let warn = row.iter().find(|c| c.text.starts_with('\u{26a0}')).expect("⚠ cell");
        assert_eq!(warn.text, "\u{26a0}\u{fe0e}");
    }
}

#[test]
fn reports_exit_and_strips_tmux_env() {
    let windows = r#""TMUX=$(val TMUX) TERM=$env:TERM"; exit 3"#;
    let spec = command(&sh("echo TMUX=${TMUX-unset} TERM=$TERM; exit 3", windows)).env("TMUX", "/tmp/fake,1,0");
    let mut cfg = config(spec);
    cfg.size = GridSize::new(60, 4);
    let s = Session::spawn(cfg).unwrap();
    let end = Instant::now() + Duration::from_secs(30);
    let mut status = None;
    while Instant::now() < end && status.is_none() {
        if let Ok(SessionEvent::Exited(st)) = s.events.recv_timeout(Duration::from_millis(50)) {
            status = Some(st);
        }
    }
    assert_eq!(status.unwrap().code, Some(3));
    assert!(s.handle.snapshot().unwrap().contains("TMUX=/tmp/fake,1,0 TERM=xterm-256color"));

    std::env::set_var("TMUX", "/tmp/outer,1,0");
    let windows = r#""TMUX=$(val TMUX)"; Start-Sleep -Milliseconds 200"#;
    let s = spawn(&sh("echo TMUX=${TMUX-unset}; sleep 0.2", windows), 60, 4);
    wait_text(&s, "TMUX=unset", Duration::from_secs(5));
}

#[test]
fn child_markers_of_a_claude_code_parent_are_not_passed_on() {
    std::env::set_var("CLAUDE_CODE_CHILD_SESSION", "1");
    std::env::set_var("CLAUDE_PID", "1");
    let windows = r#""M=$(val CLAUDE_CODE_CHILD_SESSION)/$(val CLAUDE_PID)"; Start-Sleep -Milliseconds 200"#;
    let s = spawn(&sh("echo M=${CLAUDE_CODE_CHILD_SESSION-unset}/${CLAUDE_PID-unset}; sleep 0.2", windows), 60, 4);
    wait_text(&s, "M=unset/unset", Duration::from_secs(5));
    std::env::remove_var("CLAUDE_CODE_CHILD_SESSION");
    std::env::remove_var("CLAUDE_PID");
    let windows = r#""M=$(val CLAUDE_CODE_CHILD_SESSION)"; Start-Sleep -Milliseconds 200"#;
    let mut cfg = config(
        command(&sh("echo M=${CLAUDE_CODE_CHILD_SESSION-unset}; sleep 0.2", windows))
            .env("CLAUDE_CODE_CHILD_SESSION", "explicit"),
    );
    cfg.size = GridSize::new(60, 4);
    let s = Session::spawn(cfg).unwrap();
    wait_text(&s, "M=explicit", Duration::from_secs(5));
}

#[test]
fn exit_reported_even_if_pty_stays_open() {
    #[cfg(unix)]
    let s = spawn(&["sh", "-c", "sleep 5 & echo started; exit 7"], 40, 4);
    #[cfg(windows)]
    let s = spawn(&["cmd.exe", "/d", "/c", "start /b ping -n 6 127.0.0.1 >nul & echo started & exit 7"], 40, 4);
    let t0 = Instant::now();
    let mut status = None;
    while t0.elapsed() < Duration::from_secs(3) && status.is_none() {
        if let Ok(SessionEvent::Exited(st)) = s.events.recv_timeout(Duration::from_millis(50)) {
            status = Some(st);
        }
    }
    assert_eq!(status.expect("no exit event").code, Some(7));
}

#[test]
fn theme_answers_colour_queries_and_colours_cells() {
    let t = theme::Theme::builtin("IBM 5153 CGA").unwrap();
    let script = concat!(
        r"stty -echo; ",
        r"printf '\033]4;1;?\033\\\033]4;9;?\033\\\033]4;3;?\033\\\033]4;16;?\033\\\033]4;196;?\033\\\033]4;232;?\033\\\033]4;255;?\033\\'; ",
        r"printf '\033]10;?\033\\\033]11;?\033\\\033]12;?\033\\'; sleep 0.3; ",
        r"printf '\033[31mA\033[91mB\033[38;5;3mC\033[38;5;16mD\033[38;5;196mE\033[38;5;231mF\033[38;5;232mG\033[38;5;255mH\033[0mI|\n'; sleep 1"
    );
    let windows = concat!(
        r#"w "${e}]4;1;?${st}${e}]4;9;?${st}${e}]4;3;?${st}${e}]4;16;?${st}${e}]4;196;?${st}${e}]4;232;?${st}${e}]4;255;?${st}"; "#,
        r#"w "${e}]10;?${st}${e}]11;?${st}${e}]12;?${st}"; Start-Sleep -Milliseconds 300; "#,
        r#"w "${e}[31mA${e}[91mB${e}[38;5;3mC${e}[38;5;16mD${e}[38;5;196mE${e}[38;5;231mF${e}[38;5;232mG${e}[38;5;255mH${e}[0mI|`n"; Start-Sleep 1"#
    );
    let mut cfg = config(command(&sh(script, windows)));
    cfg.size = GridSize::new(40, 5);
    cfg.apply_theme(&t);
    cfg.trace_replies = true;
    let s = Session::spawn(cfg).expect("spawn");
    let events = wait_text(&s, "ABCDEFGHI|", Duration::from_secs(10));
    let mut replies = String::new();
    for ev in events.iter().chain(s.events.try_iter().collect::<Vec<_>>().iter()) {
        if let SessionEvent::Reply(b) = ev {
            replies.push_str(&String::from_utf8_lossy(b));
        }
    }
    for want in [
        "\x1b]4;1;rgb:d0d0/3333/3333",
        "\x1b]4;9;rgb:dcdc/4e4e/4e4e",
        "\x1b]4;3;rgb:d0d0/8c8c/1b1b",
        "\x1b]4;16;rgb:0000/0000/0000",
        "\x1b]4;196;rgb:ffff/0000/0000",
        "\x1b]4;232;rgb:0808/0808/0808",
        "\x1b]4;255;rgb:eeee/eeee/eeee",
        "\x1b]10;rgb:cece/cece/cece",
        "\x1b]11;rgb:1414/1414/1414",
        "\x1b]12;rgb:cece/cece/cece",
    ] {
        assert!(replies.contains(want), "no {want:?} in the replies {replies:?}");
    }
    let snap = s.handle.snapshot().unwrap();
    let y = (0..snap.rows).find(|&y| snap.row_text(y).starts_with("ABCDEFGHI|")).expect("row");
    let fg = |x: u16| snap.cell(x, y).unwrap().fg;
    let rgb = |v: u32| Some(Rgb { r: (v >> 16) as u8, g: (v >> 8) as u8, b: v as u8 });
    assert_eq!(fg(0), rgb(0xd03333), "SGR 31 = theme colour 1");
    assert_eq!(fg(1), rgb(0xdc4e4e), "SGR 91 = theme colour 9");
    assert_eq!(fg(2), rgb(0xd08c1b), "38;5;3 = theme colour 3 (brown)");
    assert_eq!(fg(3), rgb(0x000000), "38;5;16: xterm cube");
    assert_eq!(fg(4), rgb(0xff0000), "38;5;196: xterm cube");
    assert_eq!(fg(5), rgb(0xffffff), "38;5;231: xterm cube");
    assert_eq!(fg(6), rgb(0x080808), "38;5;232: xterm grey ramp");
    assert_eq!(fg(7), rgb(0xeeeeee), "38;5;255: xterm grey ramp");
    assert_eq!(fg(8), None, "default colour");
    assert_eq!((snap.default_fg, snap.default_bg, snap.cursor_color), (t.foreground, t.background, t.cursor_color));
}

#[test]
fn theme_change_while_running() {
    let classic = theme::Theme::builtin("haetty classic").unwrap();
    let cga = theme::Theme::builtin("IBM 5153 CGA").unwrap();
    let script = concat!(
        r"stty -echo; printf '\033[31mRED\033[0m|\n'; read x; ",
        r"printf '\033]4;1;?\033\\\033]11;?\033\\'; printf 'ASKED\n'; sleep 1"
    );
    let windows = concat!(
        r#"w "${e}[31mRED${e}[0m|`n"; [void][Console]::ReadLine(); "#,
        r#"w "${e}]4;1;?${st}${e}]11;?${st}"; w "ASKED`n"; Start-Sleep 1"#
    );
    let mut cfg = config(command(&sh(script, windows)));
    cfg.size = GridSize::new(30, 4);
    cfg.apply_theme(&classic);
    cfg.trace_replies = true;
    let s = Session::spawn(cfg).expect("spawn");
    wait_text(&s, "RED|", Duration::from_secs(10));
    let snap = s.handle.snapshot().unwrap();
    assert_eq!(snap.cell(0, 0).unwrap().fg, Some(classic.palette[1]));
    assert_eq!(snap.default_bg, classic.background);
    s.handle.set_colors(TermColors::of(&cga));
    let end = Instant::now() + Duration::from_secs(5);
    loop {
        let snap = s.handle.snapshot().unwrap();
        if snap.cell(0, 0).unwrap().fg == Some(cga.palette[1]) {
            assert_eq!(
                (snap.default_fg, snap.default_bg, snap.cursor_color),
                (cga.foreground, cga.background, cga.cursor_color)
            );
            break;
        }
        assert!(Instant::now() < end, "text on the screen kept its old colour: {:?}", snap.cell(0, 0).unwrap().fg);
        std::thread::sleep(Duration::from_millis(50));
    }
    s.handle.write(os("\n", "\r").as_bytes().to_vec());
    let events = wait_text(&s, "ASKED", Duration::from_secs(10));
    let mut replies = String::new();
    for ev in events.iter().chain(s.events.try_iter().collect::<Vec<_>>().iter()) {
        if let SessionEvent::Reply(b) = ev {
            replies.push_str(&String::from_utf8_lossy(b));
        }
    }
    assert!(replies.contains("\x1b]4;1;rgb:d0d0/3333/3333"), "{replies:?}");
    assert!(replies.contains("\x1b]11;rgb:1414/1414/1414"), "{replies:?}");
}
