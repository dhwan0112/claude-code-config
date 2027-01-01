use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use haetty_cc::msg::Mode;
use haetty_daemon::{Config, HostPolicy};
use haetty_proto::paths::Endpoint;
use haetty_proto::wire::{ClientMsg, CreateSpec, Grid, MessageState, Origin, Secret, SessionInfo, WireMessage};
use haetty_proto::{Client, Role};
use haetty_testkit::platform::{os, shell};
use haetty_testkit::wait_for;

type Table = Arc<Mutex<HashMap<String, HostPolicy>>>;

fn tmp(name: &str) -> PathBuf {
    haetty_testkit::run_dir(&format!("deliver-{name}"))
}

fn start(dir: &Path, table: &Table) -> Endpoint {
    let ep = Endpoint(haetty_testkit::platform::endpoint_path(dir));
    let cfg = Config {
        endpoint: ep.clone(),
        state_dir: dir.join("state"),
        run_dir: dir.join("rt"),
        idle_exit: Some(Duration::from_secs(30)),
        health_every: haetty_daemon::HEALTH_EVERY,
    };
    let t = table.clone();
    let policy: haetty_daemon::Policy = Box::new(move |h| t.lock().unwrap().get(h).copied().unwrap_or_default());
    let _ = haetty_daemon::spawn_full(cfg, None, Some(policy));
    let end = Instant::now() + Duration::from_secs(30);
    while Client::connect(&ep, Role::Observe, "probe").is_err() {
        assert!(Instant::now() < end, "daemon did not come up");
        std::thread::sleep(Duration::from_millis(20));
    }
    ep
}

fn table(pairs: &[(&str, Mode, bool)]) -> Table {
    Arc::new(Mutex::new(pairs.iter().map(|(h, m, b)| (h.to_string(), HostPolicy { mode: *m, bypass: *b })).collect()))
}

fn sleeper() -> CreateSpec {
    let (program, args) = shell(os("sleep 30", "Start-Sleep 30"));
    CreateSpec {
        program,
        args,
        cwd: None,
        env: vec![],
        size: Grid { cols: 40, rows: 8, cell_width: 9, cell_height: 18 },
        scrollback_limit: 1_000_000,
        default_fg: [200, 200, 200],
        default_bg: [20, 20, 20],
        palette: vec![],
        cursor_color: None,
        claude_integration: false,
        shell_integration: false,
        ide_integration: false,
        program_status: false,
        engine: String::new(),
    }
}

fn relay(ep: &Endpoint, host: &str) -> (Client, crossbeam_channel::Receiver<WireMessage>) {
    let c = Client::connect(ep, Role::Control, "relay").unwrap();
    let (tx, rx) = crossbeam_channel::unbounded();
    c.on_outgoing(move |m| {
        let _ = tx.send(m);
    });
    c.relay(host, true).unwrap();
    assert!(c.sync(Duration::from_secs(5)));
    (c, rx)
}

fn state_of(c: &Client, id: u64) -> WireMessage {
    c.messages(None).unwrap().into_iter().find(|m| m.id == id).unwrap()
}

fn fake_claude(dir: &Path, args: &[&str]) -> CreateSpec {
    let bin = dir.join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    #[cfg(unix)]
    let exe = {
        let exe = bin.join("claude");
        haetty_testkit::executable_script(&exe, "#!/bin/sh\nexec sleep 60\n");
        exe
    };
    #[cfg(windows)]
    let exe = {
        let exe = bin.join("claude.exe");
        if !exe.is_file() {
            haetty_testkit::fake::named(&exe, "Start-Sleep 60\n");
        }
        exe
    };
    let mut sp = sleeper();
    sp.program = exe.to_string_lossy().into_owned();
    sp.args = args.iter().map(|a| a.to_string()).collect();
    sp.claude_integration = true;
    sp
}

fn now_ms() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() as u64
}

fn hook(rep: &Client, id: &str, event: &str, json: &str) {
    send_hook(rep, id, event, json, now_ms());
}

fn send_hook(rep: &Client, id: &str, event: &str, json: &str, ts_ms: u64) {
    rep.send(&ClientMsg::Hook {
        session: Some(id.to_string()),
        event: event.into(),
        json: Secret(json.into()),
        ts_ms,
        snapshot: None,
    })
    .unwrap();
    assert!(rep.sync(Duration::from_secs(5)));
}

fn until_state(c: &Client, id: u64, want: MessageState) {
    let end = Instant::now() + Duration::from_secs(30);
    while state_of(c, id).state != want {
        assert!(Instant::now() < end, "message {id} is {:?}, not {want:?}", state_of(c, id).state);
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn info(c: &Client, id: &str) -> SessionInfo {
    c.list_sessions().unwrap().into_iter().find(|s| s.id == id).unwrap()
}

const NOTE: &str = "# a note for the claude of this tab";
const LIMIT: Duration = Duration::from_secs(40);
const TWO_STEPS_OF_THE_WATCH: Duration = Duration::from_secs(5);
const STANDIN: &str = "HAETTY_DELIVER_CHECK_STANDIN";
const HELPER: &str = "standin";

fn ran_in_a_copy(test: &str) -> bool {
    #[cfg(windows)]
    return haetty_testkit::beside::ran_beside_console(test, Duration::from_secs(180));
    #[cfg(unix)]
    {
        let _ = test;
        false
    }
}

#[test]
fn standin() {
    let Some(plan) = std::env::var_os(STANDIN).map(PathBuf::from) else { return };
    let text = std::fs::read_to_string(&plan).unwrap();
    let mut lines = text.lines();
    let ep = Endpoint(PathBuf::from(lines.next().unwrap()));
    let args: Vec<String> = lines.map(str::to_string).collect();
    let session = std::env::var(haetty_proto::product::SESSION_ENV).unwrap();
    let until = |what: &str| {
        let file = plan.with_extension(what);
        while !file.is_file() {
            std::thread::sleep(Duration::from_millis(50));
        }
    };
    std::fs::write(plan.with_extension("started"), std::process::id().to_string()).unwrap();
    until("report");
    let proxy = Client::connect(&ep, Role::Report, "claude-proxy").unwrap();
    proxy.send(&ClientMsg::ClaudeArgs { session, args: Secret(args) }).unwrap();
    assert!(proxy.sync(Duration::from_secs(5)));
    std::fs::write(plan.with_extension("sent"), "1").unwrap();
    until("heard");
    drop(proxy);
    until("stop");
}

const ALONE: &str = "$above = (Get-CimInstance Win32_Process -Filter \"ProcessId = $PID\").ParentProcessId; \
     while (Get-Process -Id $above -ErrorAction SilentlyContinue) { Start-Sleep -Milliseconds 50 }; ";

fn on_the_same_console(file: &Path) -> String {
    format!(
        "Start-Process -NoNewWindow -FilePath (Get-Process -Id $PID).Path -ArgumentList \
         '-NoProfile','-NonInteractive','-ExecutionPolicy','Bypass','-File','\"{}\"'; ",
        file.display()
    )
}

#[cfg(windows)]
fn on_a_console_of_its_own(file: &Path) -> String {
    format!(
        "$own = [Diagnostics.ProcessStartInfo]::new((Get-Process -Id $PID).Path, \
         '-NoProfile -NonInteractive -ExecutionPolicy Bypass -File \"{}\"'); \
         $own.UseShellExecute = $false; $own.CreateNoWindow = $true; \
         [Diagnostics.Process]::Start($own).Dispose(); ",
        file.display()
    )
}

struct Stand {
    plan: PathBuf,
}

impl Stand {
    fn new(dir: &Path, ep: &Endpoint, tag: &str, args: &[&str]) -> Stand {
        let plan = dir.join(format!("{tag}.plan"));
        let mut text = format!("{}\n", ep.0.display());
        for a in args {
            text.push_str(a);
            text.push('\n');
        }
        std::fs::write(&plan, text).unwrap();
        Stand { plan }
    }

    fn file(&self, what: &str) -> PathBuf {
        self.plan.with_extension(what)
    }

    fn words(&self) -> String {
        self.started_with("")
    }

    fn started_with(&self, more: &str) -> String {
        let exe = std::env::current_exe().unwrap();
        let (exe, plan, ended) = (exe.display(), self.plan.display(), self.file("ended"));
        let ended = ended.display();
        if cfg!(windows) {
            format!(
                "$env:{STANDIN} = '{plan}'; & '{exe}' {HELPER} --exact --nocapture {more}; \
                 Set-Content -LiteralPath '{ended}' -Value 1; "
            )
        } else {
            format!("{STANDIN}='{plan}' '{exe}' {HELPER} --exact --nocapture {more}; : > '{ended}'; ")
        }
    }

    fn behind(&self) -> String {
        let words = self.words();
        if cfg!(windows) {
            let script = self.file("ps1");
            std::fs::write(&script, &words).unwrap();
            format!(
                "Start-Process -NoNewWindow -FilePath (Get-Process -Id $PID).Path -ArgumentList \
                 '-NoProfile','-NonInteractive','-ExecutionPolicy','Bypass','-File','\"{}\"'; ",
                script.display()
            )
        } else {
            format!("( {words}) & ")
        }
    }

    fn apart(&self) -> String {
        let words = self.words();
        if cfg!(windows) {
            let script = self.file("ps1");
            std::fs::write(&script, &words).unwrap();
            format!(
                "$own = [Diagnostics.ProcessStartInfo]::new((Get-Process -Id $PID).Path, \
                 '-NoProfile -NonInteractive -ExecutionPolicy Bypass -File \"{}\"'); \
                 $own.UseShellExecute = $false; $own.CreateNoWindow = $true; \
                 [void][Diagnostics.Process]::Start($own); ",
                script.display()
            )
        } else {
            let alone =
                if cfg!(target_os = "macos") { "perl -MPOSIX -e 'POSIX::setsid(); exec @ARGV'" } else { "setsid -w" };
            format!("{alone} sh -c \"{words}\" & ")
        }
    }

    fn orphaned(&self) -> String {
        let words = self.words();
        if cfg!(windows) {
            let (script, middle) = (self.file("ps1"), self.file("middle.ps1"));
            std::fs::write(&script, format!("{ALONE}{words}")).unwrap();
            std::fs::write(&middle, on_the_same_console(&script)).unwrap();
            on_the_same_console(&middle)
        } else {
            format!("sh -c \"( {words}) &\"; ")
        }
    }

    #[cfg(windows)]
    fn orphaned_apart(&self) -> String {
        let (script, middle, outer) = (self.file("ps1"), self.file("middle.ps1"), self.file("outer.ps1"));
        std::fs::write(&script, format!("{ALONE}{}", self.words())).unwrap();
        std::fs::write(&middle, on_the_same_console(&script)).unwrap();
        std::fs::write(&outer, on_the_same_console(&middle)).unwrap();
        on_a_console_of_its_own(&outer)
    }

    fn through(&self) -> String {
        let exe = std::env::current_exe().unwrap();
        let (exe, plan, ended) = (exe.display(), self.plan.display(), self.file("ended"));
        let ended = ended.display();
        if cfg!(windows) {
            let script = self.file("cmd");
            let lines = format!("@set \"{STANDIN}={plan}\"\r\n@\"{exe}\" {HELPER} --exact --nocapture\r\n");
            std::fs::write(&script, lines).unwrap();
            format!("& '{}'; Set-Content -LiteralPath '{ended}' -Value 1; ", script.display())
        } else {
            format!("sh -c \"{STANDIN}='{plan}' '{exe}' {HELPER} --exact --nocapture\"; : > '{ended}'; ")
        }
    }

    fn gate(&self) -> String {
        let go = self.file("go");
        let go = go.display();
        if cfg!(windows) {
            format!("while (-not (Test-Path -LiteralPath '{go}')) {{ Start-Sleep -Milliseconds 100 }}; ")
        } else {
            format!("while [ ! -e '{go}' ]; do sleep 0.1; done; ")
        }
    }

    fn go(&self) {
        std::fs::write(self.file("go"), "1").unwrap();
    }

    fn runs(&self) -> u32 {
        let started = self.file("started");
        wait_for("the stand-in claude to run", LIMIT, || std::fs::read_to_string(&started).ok()?.parse().ok())
    }

    fn reports(&self, gui: &Client) {
        self.runs();
        std::fs::write(self.file("report"), "1").unwrap();
        let sent = self.file("sent");
        wait_for("the stand-in claude to have reported its arguments", LIMIT, || sent.is_file().then_some(()));
        assert!(gui.sync(Duration::from_secs(5)));
        std::fs::write(self.file("heard"), "1").unwrap();
    }

    fn ends_without_its_end_hook(&self) {
        std::fs::write(self.file("stop"), "1").unwrap();
        let ended = self.file("ended");
        wait_for("the stand-in claude to be gone", LIMIT, || ended.is_file().then_some(()));
    }
}

fn shell_tab(words: &str) -> CreateSpec {
    let (program, args) = shell(&format!("{words}{}", os("exec sleep 60", "Start-Sleep 60")));
    let mut sp = sleeper();
    sp.program = program;
    sp.args = args;
    sp.claude_integration = true;
    sp
}

fn one_turn(gui: &Client, rep: &Client, tab: &str) {
    hook(rep, tab, "SessionStart", r#"{"source":"startup"}"#);
    hook(rep, tab, "UserPromptSubmit", r#"{"permission_mode":"default"}"#);
    hook(rep, tab, "Stop", r#"{"permission_mode":"default"}"#);
    let i = info(gui, tab);
    assert_eq!(
        (i.turns, i.busy),
        (1, false),
        "SETUP, not the finding: the daemon does not take this tab for a shell tab with a claude \
         (on Windows it needs haetty-headless.exe beside the test program)"
    );
}

fn delivered_within(c: &Client, ids: &[u64], wait: Duration) -> Vec<bool> {
    let end = Instant::now() + wait;
    let mut seen = vec![false; ids.len()];
    while Instant::now() < end {
        for (s, id) in seen.iter_mut().zip(ids) {
            *s |= state_of(c, *id).state == MessageState::Delivered;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    seen
}

#[test]
fn a_message_waits_in_a_shell_tab_whose_claude_ended_without_its_end_hook() {
    if ran_in_a_copy("a_message_waits_in_a_shell_tab_whose_claude_ended_without_its_end_hook") {
        return;
    }
    let dir = tmp("gone-idle");
    let ep = start(&dir, &table(&[("kramers", Mode::Both, false)]));
    let gui = Client::connect(&ep, Role::Control, "gui").unwrap();
    let rep = Client::connect(&ep, Role::Report, "hook").unwrap();
    let (k, _rx) = relay(&ep, "kramers");
    let near_claude = Stand::new(&dir, &ep, "near", &[]);
    let far_claude = Stand::new(&dir, &ep, "far", &[]);
    let near = gui.create(shell_tab(&near_claude.words())).unwrap();
    let far = gui.create(shell_tab(&far_claude.words())).unwrap();
    near_claude.reports(&gui);
    far_claude.reports(&gui);
    one_turn(&gui, &rep, &near);
    one_turn(&gui, &rep, &far);

    std::thread::sleep(TWO_STEPS_OF_THE_WATCH);
    let alive = gui.send_message(None, "a tab", Some(&near), false, NOTE).unwrap().unwrap();
    let from_host = k.relay_in("kramers", "t3", &far, false, 1, NOTE).unwrap().unwrap();
    until_state(&gui, alive, MessageState::Delivered);
    until_state(&gui, from_host, MessageState::Delivered);
    for tab in [&near, &far] {
        hook(&rep, tab, "UserPromptSubmit", r#"{"permission_mode":"default"}"#);
        hook(&rep, tab, "Stop", r#"{"permission_mode":"default"}"#);
        assert_eq!(
            (info(&gui, tab).turns, info(&gui, tab).busy),
            (2, false),
            "SETUP: the claude that lives is idle again"
        );
    }

    near_claude.ends_without_its_end_hook();
    far_claude.ends_without_its_end_hook();
    let local = gui.send_message(None, "a tab", Some(&near), false, NOTE).unwrap().unwrap();
    let remote = k.relay_in("kramers", "t3", &far, false, 1, NOTE).unwrap().unwrap();
    let seen = delivered_within(&gui, &[local, remote], Duration::from_secs(3));
    assert_eq!(
        (seen[0], seen[1]),
        (false, false),
        "(local, from a host) delivered into a tab where no claude runs any more: only the shell gets the text"
    );
}

#[test]
fn the_windows_own_send_to_a_worker_finds_no_claude_after_it_ended_without_its_end_hook() {
    if ran_in_a_copy("the_windows_own_send_to_a_worker_finds_no_claude_after_it_ended_without_its_end_hook") {
        return;
    }
    let dir = tmp("gone-worker");
    let ep = start(&dir, &table(&[]));
    let gui = Client::connect(&ep, Role::Control, "gui").unwrap();
    let rep = Client::connect(&ep, Role::Report, "hook").unwrap();
    let claude = Stand::new(&dir, &ep, "worker", &[]);
    let tab = gui.create(shell_tab(&claude.words())).unwrap();
    let attached = gui.attach(&tab, None).unwrap();
    claude.reports(&gui);
    one_turn(&gui, &rep, &tab);
    let ready = || haetty_cc::orch::ready(attached.handle.claude().as_deref());
    wait_for("the window to know the turn", LIMIT, || ready().ok());
    std::thread::sleep(TWO_STEPS_OF_THE_WATCH);
    assert!(gui.sync(Duration::from_secs(5)));
    assert_eq!(ready(), Ok(()), "a claude that lives and is idle stays known to the window");

    claude.ends_without_its_end_hook();
    let end = Instant::now() + Duration::from_secs(20);
    while ready().is_ok() && Instant::now() < end {
        std::thread::sleep(Duration::from_millis(100));
    }
    let sent = haetty_cc::orch::send(&attached.handle, attached.handle.claude().as_deref(), NOTE);
    assert!(sent.is_err(), "20 s after its claude ended the window still pasted its line and Enter into the tab");
}

#[test]
fn a_new_claude_in_the_same_tab_is_not_judged_by_the_mode_of_the_one_before() {
    if ran_in_a_copy("a_new_claude_in_the_same_tab_is_not_judged_by_the_mode_of_the_one_before") {
        return;
    }
    let dir = tmp("gone-busy");
    let ep = start(&dir, &table(&[("kramers", Mode::Both, false)]));
    let gui = Client::connect(&ep, Role::Control, "gui").unwrap();
    let rep = Client::connect(&ep, Role::Report, "hook").unwrap();
    let (k, _rx) = relay(&ep, "kramers");
    let story = |tag: &str| {
        let first = Stand::new(&dir, &ep, &format!("{tag}-first"), &[]);
        let second = Stand::new(&dir, &ep, &format!("{tag}-second"), &["--dangerously-skip-permissions"]);
        let tab = gui.create(shell_tab(&format!("{}{}{}", first.words(), second.gate(), second.words()))).unwrap();
        first.reports(&gui);
        one_turn(&gui, &rep, &tab);
        hook(&rep, &tab, "UserPromptSubmit", r#"{"permission_mode":"default"}"#);
        assert!(info(&gui, &tab).busy, "SETUP: the first claude is in the middle of a turn");
        let waiting = k.relay_in("kramers", "t3", &tab, false, 1, NOTE).unwrap().unwrap();
        assert_eq!(state_of(&gui, waiting).state, MessageState::Queued, "SETUP: taken, and it waits for the turn");
        first.ends_without_its_end_hook();
        let typing = gui.attach(&tab, None).unwrap();
        typing.handle.write(Origin::Human, b" ".to_vec());
        assert!(gui.sync(Duration::from_secs(5)));
        second.go();
        second.reports(&gui);
        hook(&rep, &tab, "SessionStart", r#"{"source":"startup"}"#);
        (tab, waiting, typing)
    };
    let (asks, to_asks, _a) = story("asks");
    let (free, to_free, _f) = story("free");
    let seen = delivered_within(&gui, &[to_asks, to_free], Duration::from_secs(3));
    assert_eq!(
        (seen[0], seen[1]),
        (false, false),
        "a host's message was delivered to a claude that has only just started: nothing has told how it runs, \
         and what the daemon went by is the claude before it"
    );
    for (tab, mode) in [(&asks, "default"), (&free, "bypassPermissions")] {
        let told = format!(r#"{{"permission_mode":"{mode}"}}"#);
        hook(&rep, tab, "UserPromptSubmit", &told);
        hook(&rep, tab, "Stop", &told);
    }
    until_state(&gui, to_asks, MessageState::Delivered);
    until_state(&gui, to_free, MessageState::Cancelled);
}

#[test]
fn a_hosts_message_is_pasted_only_after_a_hook_told_the_mode_of_this_claude() {
    if ran_in_a_copy("a_hosts_message_is_pasted_only_after_a_hook_told_the_mode_of_this_claude") {
        return;
    }
    let dir = tmp("mode-known");
    let ep = start(&dir, &table(&[("kramers", Mode::Both, false)]));
    let gui = Client::connect(&ep, Role::Control, "gui").unwrap();
    let rep = Client::connect(&ep, Role::Report, "hook").unwrap();
    let (k, _rx) = relay(&ep, "kramers");
    let near = gui.create(fake_claude(&dir, &[])).unwrap();
    let far = gui.create(fake_claude(&dir, &[])).unwrap();
    for tab in [&near, &far] {
        hook(&rep, tab, "UserPromptSubmit", "{}");
        hook(&rep, tab, "Stop", "{}");
        assert_eq!((info(&gui, tab).turns, info(&gui, tab).busy), (1, false), "SETUP: one turn without a mode in it");
    }
    let local = gui.send_message(None, "a tab", Some(&near), false, NOTE).unwrap().unwrap();
    until_state(&gui, local, MessageState::Delivered);
    let remote = k.relay_in("kramers", "t3", &far, false, 1, NOTE).unwrap().unwrap();
    let seen = delivered_within(&gui, &[remote], Duration::from_secs(2));
    assert!(!seen[0], "a host's message was pasted although no hook has told whether this claude asks");
    assert_eq!(state_of(&gui, remote).state, MessageState::Queued, "it waits; it is not withdrawn");
    hook(&rep, &far, "UserPromptSubmit", r#"{"permission_mode":"default"}"#);
    hook(&rep, &far, "Stop", r#"{"permission_mode":"default"}"#);
    until_state(&gui, remote, MessageState::Delivered);
}

#[test]
fn a_report_that_comes_late_holds_a_message_only_until_the_next_finished_turn() {
    if ran_in_a_copy("a_report_that_comes_late_holds_a_message_only_until_the_next_finished_turn") {
        return;
    }
    let dir = tmp("late-report");
    let ep = start(&dir, &table(&[]));
    let gui = Client::connect(&ep, Role::Control, "gui").unwrap();
    let rep = Client::connect(&ep, Role::Report, "hook").unwrap();
    let claude = Stand::new(&dir, &ep, "late", &[]);
    let tab = gui.create(shell_tab(&claude.words())).unwrap();
    claude.runs();
    one_turn(&gui, &rep, &tab);
    let early = gui.send_message(None, "a tab", Some(&tab), false, NOTE).unwrap().unwrap();
    let seen = delivered_within(&gui, &[early], Duration::from_secs(2));
    assert!(!seen[0], "delivered before any report said which process this tab's claude is");
    claude.reports(&gui);
    let seen = delivered_within(&gui, &[early], Duration::from_secs(2));
    assert!(!seen[0], "delivered on the report alone; the turn before it may be another claude's");
    hook(&rep, &tab, "UserPromptSubmit", r#"{"permission_mode":"default"}"#);
    hook(&rep, &tab, "Stop", r#"{"permission_mode":"default"}"#);
    until_state(&gui, early, MessageState::Delivered);
}

#[test]
fn a_claude_that_ended_with_its_end_hook_leaves_no_process_to_judge_the_next_one_by() {
    if ran_in_a_copy("a_claude_that_ended_with_its_end_hook_leaves_no_process_to_judge_the_next_one_by") {
        return;
    }
    let dir = tmp("after-end");
    let ep = start(&dir, &table(&[]));
    let gui = Client::connect(&ep, Role::Control, "gui").unwrap();
    let rep = Client::connect(&ep, Role::Report, "hook").unwrap();
    let first = Stand::new(&dir, &ep, "first", &[]);
    let second = Stand::new(&dir, &ep, "second", &[]);
    let tab = gui.create(shell_tab(&format!("{}{}{}", first.words(), second.gate(), second.words()))).unwrap();
    first.reports(&gui);
    one_turn(&gui, &rep, &tab);
    hook(&rep, &tab, "SessionEnd", "{}");
    assert_eq!(info(&gui, &tab).turns, 0, "SETUP: the end hook of a shell tab's claude forgets it");
    first.ends_without_its_end_hook();
    second.go();
    second.runs();
    one_turn(&gui, &rep, &tab);
    std::thread::sleep(TWO_STEPS_OF_THE_WATCH + Duration::from_secs(1));
    assert_eq!(
        info(&gui, &tab).turns,
        1,
        "a living claude whose report has not come was forgotten, judged by the process of the one before"
    );
    let note = gui.send_message(None, "a tab", Some(&tab), false, NOTE).unwrap().unwrap();
    second.reports(&gui);
    hook(&rep, &tab, "UserPromptSubmit", r#"{"permission_mode":"default"}"#);
    hook(&rep, &tab, "Stop", r#"{"permission_mode":"default"}"#);
    until_state(&gui, note, MessageState::Delivered);
}

#[test]
fn a_hosts_message_that_waits_for_the_mode_holds_the_local_one_behind_it_and_both_go_in_order() {
    if ran_in_a_copy("a_hosts_message_that_waits_for_the_mode_holds_the_local_one_behind_it_and_both_go_in_order") {
        return;
    }
    let dir = tmp("order");
    let ep = start(&dir, &table(&[("kramers", Mode::Both, false)]));
    let gui = Client::connect(&ep, Role::Control, "gui").unwrap();
    let rep = Client::connect(&ep, Role::Report, "hook").unwrap();
    let (k, _rx) = relay(&ep, "kramers");
    let tab = gui.create(fake_claude(&dir, &[])).unwrap();
    hook(&rep, &tab, "SessionStart", r#"{"source":"startup"}"#);
    hook(&rep, &tab, "UserPromptSubmit", "{}");
    hook(&rep, &tab, "Stop", "{}");
    let far = k.relay_in("kramers", "t3", &tab, false, 1, NOTE).unwrap().unwrap();
    let near = gui.send_message(None, "a tab", Some(&tab), false, NOTE).unwrap().unwrap();
    let seen = delivered_within(&gui, &[far, near], Duration::from_secs(2));
    assert_eq!((seen[0], seen[1]), (false, false), "(the host's, the local one behind it) while no hook told the mode");
    hook(&rep, &tab, "UserPromptSubmit", r#"{"permission_mode":"default"}"#);
    hook(&rep, &tab, "Stop", r#"{"permission_mode":"default"}"#);
    until_state(&gui, far, MessageState::Delivered);
    assert_eq!(state_of(&gui, near).state, MessageState::Queued, "one message a turn, in the order they came");
    hook(&rep, &tab, "UserPromptSubmit", r#"{"permission_mode":"default"}"#);
    hook(&rep, &tab, "Stop", r#"{"permission_mode":"default"}"#);
    until_state(&gui, near, MessageState::Delivered);
}

#[test]
fn clear_and_resume_inside_a_claude_keep_its_process_and_messages_go_on() {
    if ran_in_a_copy("clear_and_resume_inside_a_claude_keep_its_process_and_messages_go_on") {
        return;
    }
    let dir = tmp("goes-on");
    let ep = start(&dir, &table(&[]));
    let gui = Client::connect(&ep, Role::Control, "gui").unwrap();
    let rep = Client::connect(&ep, Role::Report, "hook").unwrap();
    let claude = Stand::new(&dir, &ep, "one", &[]);
    let tab = gui.create(shell_tab(&claude.words())).unwrap();
    claude.reports(&gui);
    one_turn(&gui, &rep, &tab);
    for reason in ["clear", "resume"] {
        hook(&rep, &tab, "SessionEnd", &format!(r#"{{"reason":"{reason}"}}"#));
        hook(&rep, &tab, "SessionStart", &format!(r#"{{"source":"{reason}"}}"#));
        let note = gui.send_message(None, "a tab", Some(&tab), false, NOTE).unwrap().unwrap();
        hook(&rep, &tab, "UserPromptSubmit", r#"{"permission_mode":"default"}"#);
        hook(&rep, &tab, "Stop", r#"{"permission_mode":"default"}"#);
        until_state(&gui, note, MessageState::Delivered);
        hook(&rep, &tab, "UserPromptSubmit", r#"{"permission_mode":"default"}"#);
        hook(&rep, &tab, "Stop", r#"{"permission_mode":"default"}"#);
    }
}

#[test]
fn late_hooks_of_the_claude_before_are_not_taken_for_the_new_one() {
    if ran_in_a_copy("late_hooks_of_the_claude_before_are_not_taken_for_the_new_one") {
        return;
    }
    let dir = tmp("late-hooks");
    let ep = start(&dir, &table(&[("kramers", Mode::Both, false)]));
    let gui = Client::connect(&ep, Role::Control, "gui").unwrap();
    let rep = Client::connect(&ep, Role::Report, "hook").unwrap();
    let (k, _rx) = relay(&ep, "kramers");
    let first = Stand::new(&dir, &ep, "first", &[]);
    let second = Stand::new(&dir, &ep, "second", &["--dangerously-skip-permissions"]);
    let tab = gui.create(shell_tab(&format!("{}{}{}", first.words(), second.gate(), second.words()))).unwrap();
    first.reports(&gui);
    one_turn(&gui, &rep, &tab);
    hook(&rep, &tab, "UserPromptSubmit", r#"{"permission_mode":"default"}"#);
    let far = k.relay_in("kramers", "t3", &tab, false, 1, NOTE).unwrap().unwrap();
    let before = now_ms();
    first.ends_without_its_end_hook();
    std::thread::sleep(Duration::from_millis(20));
    second.go();
    second.reports(&gui);
    send_hook(&rep, &tab, "Stop", r#"{"permission_mode":"default"}"#, before);
    let seen = delivered_within(&gui, &[far], Duration::from_secs(2));
    assert!(!seen[0], "a late Stop of the claude before ended a turn of the new one and told its mode");
    send_hook(&rep, &tab, "SessionEnd", r#"{"reason":"other"}"#, before);
    hook(&rep, &tab, "SessionStart", r#"{"source":"startup"}"#);
    hook(&rep, &tab, "UserPromptSubmit", r#"{"permission_mode":"bypassPermissions"}"#);
    hook(&rep, &tab, "Stop", r#"{"permission_mode":"bypassPermissions"}"#);
    until_state(&gui, far, MessageState::Cancelled);
    let near = gui.send_message(None, "a tab", Some(&tab), false, NOTE).unwrap().unwrap();
    hook(&rep, &tab, "UserPromptSubmit", r#"{"permission_mode":"bypassPermissions"}"#);
    hook(&rep, &tab, "Stop", r#"{"permission_mode":"bypassPermissions"}"#);
    until_state(&gui, near, MessageState::Delivered);
}

#[test]
fn a_stop_that_comes_after_the_end_hook_makes_no_claude_without_a_process() {
    if ran_in_a_copy("a_stop_that_comes_after_the_end_hook_makes_no_claude_without_a_process") {
        return;
    }
    let dir = tmp("stop-after-end");
    let ep = start(&dir, &table(&[]));
    let gui = Client::connect(&ep, Role::Control, "gui").unwrap();
    let rep = Client::connect(&ep, Role::Report, "hook").unwrap();
    let claude = Stand::new(&dir, &ep, "one", &[]);
    let tab = gui.create(shell_tab(&claude.words())).unwrap();
    claude.reports(&gui);
    one_turn(&gui, &rep, &tab);
    assert_eq!(info(&gui, &tab).turns, 1, "SETUP: one turn of the claude");
    let before = now_ms();
    std::thread::sleep(Duration::from_millis(20));
    send_hook(&rep, &tab, "SessionEnd", r#"{"reason":"other"}"#, now_ms());
    send_hook(&rep, &tab, "Stop", "{}", before);
    std::thread::sleep(Duration::from_millis(500));
    assert_eq!(
        info(&gui, &tab).turns,
        0,
        "a Stop made before the end hook counted as a turn of a claude that is not there"
    );
}

fn waits(dir: &Path, why: &str) -> usize {
    std::fs::read_to_string(dir.join("state/events.log"))
        .unwrap_or_default()
        .lines()
        .filter(|l| l.split('\t').nth(2) == Some("message_waits") && l.contains(why))
        .count()
}

#[test]
fn a_message_that_waits_says_why_once() {
    if ran_in_a_copy("a_message_that_waits_says_why_once") {
        return;
    }
    let dir = tmp("says-why");
    let ep = start(&dir, &table(&[("kramers", Mode::Both, false)]));
    let gui = Client::connect(&ep, Role::Control, "gui").unwrap();
    let rep = Client::connect(&ep, Role::Report, "hook").unwrap();
    let (k, _rx) = relay(&ep, "kramers");
    let claude = Stand::new(&dir, &ep, "one", &[]);
    let tab = gui.create(shell_tab(&claude.words())).unwrap();
    claude.runs();
    one_turn(&gui, &rep, &tab);
    let note = gui.send_message(None, "a tab", Some(&tab), false, NOTE).unwrap().unwrap();
    hook(&rep, &tab, "UserPromptSubmit", r#"{"permission_mode":"default"}"#);
    hook(&rep, &tab, "Stop", r#"{"permission_mode":"default"}"#);
    assert_eq!(waits(&dir, "process_unknown"), 1, "told once, not at every hook");
    claude.reports(&gui);
    hook(&rep, &tab, "SessionStart", r#"{"source":"startup"}"#);
    assert_eq!(waits(&dir, "no_turn_since_start"), 1);
    hook(&rep, &tab, "UserPromptSubmit", r#"{"permission_mode":"default"}"#);
    hook(&rep, &tab, "Stop", r#"{"permission_mode":"default"}"#);
    until_state(&gui, note, MessageState::Delivered);
    hook(&rep, &tab, "UserPromptSubmit", r#"{"permission_mode":"default"}"#);
    hook(&rep, &tab, "Stop", r#"{"permission_mode":"default"}"#);
    claude.ends_without_its_end_hook();
    let late = gui.send_message(None, "a tab", Some(&tab), false, NOTE).unwrap().unwrap();
    assert_eq!(state_of(&gui, late).state, MessageState::Queued);
    assert_eq!(waits(&dir, "not_running"), 1);
    let other = gui.create(fake_claude(&dir, &[])).unwrap();
    hook(&rep, &other, "UserPromptSubmit", "{}");
    hook(&rep, &other, "Stop", "{}");
    let far = k.relay_in("kramers", "t3", &other, false, 1, NOTE).unwrap().unwrap();
    assert_eq!(state_of(&gui, far).state, MessageState::Queued);
    assert_eq!(waits(&dir, "mode_unknown"), 1);
}

#[test]
fn two_claudes_that_live_in_one_tab_get_no_message_and_one_started_alone_later_gets_it() {
    if ran_in_a_copy("two_claudes_that_live_in_one_tab_get_no_message_and_one_started_alone_later_gets_it") {
        return;
    }
    let dir = tmp("two-live");
    let ep = start(&dir, &table(&[("kramers", Mode::Both, false)]));
    let gui = Client::connect(&ep, Role::Control, "gui").unwrap();
    let rep = Client::connect(&ep, Role::Report, "hook").unwrap();
    let behind = Stand::new(&dir, &ep, "behind", &[]);
    let front = Stand::new(&dir, &ep, "front", &[]);
    let anew = Stand::new(&dir, &ep, "anew", &[]);
    let words = format!("{}{}{}{}{}", behind.behind(), front.gate(), front.words(), anew.gate(), anew.words());
    let tab = gui.create(shell_tab(&words)).unwrap();
    behind.reports(&gui);
    front.go();
    front.reports(&gui);
    let turn = || {
        hook(&rep, &tab, "UserPromptSubmit", r#"{"permission_mode":"default"}"#);
        hook(&rep, &tab, "Stop", r#"{"permission_mode":"default"}"#);
    };
    one_turn(&gui, &rep, &tab);
    let note = gui.send_message(None, "a tab", Some(&tab), false, NOTE).unwrap().unwrap();
    turn();
    assert_eq!(
        delivered_within(&gui, &[note], Duration::from_secs(3)),
        [false],
        "delivered into a tab where two claudes live: a hook does not say which of them ended its turn"
    );
    assert_eq!(waits(&dir, "process_unknown"), 1);
    behind.ends_without_its_end_hook();
    turn();
    assert_eq!(
        delivered_within(&gui, &[note], Duration::from_secs(3)),
        [false],
        "the claude that is left was kept again by itself: what the tab's record says may be the other's"
    );
    front.ends_without_its_end_hook();
    anew.go();
    anew.reports(&gui);
    hook(&rep, &tab, "SessionStart", r#"{"source":"startup"}"#);
    turn();
    until_state(&gui, note, MessageState::Delivered);
}

#[test]
fn a_claude_on_another_terminal_than_the_tabs_gets_no_message_and_counts_beside_one_in_the_tab() {
    if ran_in_a_copy("a_claude_on_another_terminal_than_the_tabs_gets_no_message_and_counts_beside_one_in_the_tab") {
        return;
    }
    let dir = tmp("apart");
    let ep = start(&dir, &table(&[("kramers", Mode::Both, false)]));
    let gui = Client::connect(&ep, Role::Control, "gui").unwrap();
    let rep = Client::connect(&ep, Role::Report, "hook").unwrap();
    let apart = Stand::new(&dir, &ep, "apart", &[]);
    let front = Stand::new(&dir, &ep, "front", &[]);
    let anew = Stand::new(&dir, &ep, "anew", &[]);
    let words = format!("{}{}{}{}{}", apart.apart(), front.gate(), front.words(), anew.gate(), anew.words());
    let tab = gui.create(shell_tab(&words)).unwrap();
    apart.reports(&gui);
    let turn = || {
        hook(&rep, &tab, "UserPromptSubmit", r#"{"permission_mode":"default"}"#);
        hook(&rep, &tab, "Stop", r#"{"permission_mode":"default"}"#);
    };
    one_turn(&gui, &rep, &tab);
    let note = gui.send_message(None, "a tab", Some(&tab), false, NOTE).unwrap().unwrap();
    turn();
    assert_eq!(
        delivered_within(&gui, &[note], Duration::from_secs(3)),
        [false],
        "a claude that reads another terminal gets no message"
    );
    assert_eq!(waits(&dir, "other_terminal"), 1);
    front.go();
    front.reports(&gui);
    hook(&rep, &tab, "SessionStart", r#"{"source":"startup"}"#);
    turn();
    assert_eq!(
        delivered_within(&gui, &[note], Duration::from_secs(3)),
        [false],
        "delivered to a claude in the tab while one on another terminal lives: the hooks of both reach the tab"
    );
    apart.ends_without_its_end_hook();
    front.ends_without_its_end_hook();
    anew.go();
    anew.reports(&gui);
    hook(&rep, &tab, "SessionStart", r#"{"source":"startup"}"#);
    turn();
    until_state(&gui, note, MessageState::Delivered);
}

#[test]
fn a_claude_started_for_one_printed_answer_gets_no_message() {
    if ran_in_a_copy("a_claude_started_for_one_printed_answer_gets_no_message") {
        return;
    }
    let dir = tmp("print");
    let ep = start(&dir, &table(&[("kramers", Mode::Both, false)]));
    let gui = Client::connect(&ep, Role::Control, "gui").unwrap();
    let rep = Client::connect(&ep, Role::Report, "hook").unwrap();
    let claude = Stand::new(&dir, &ep, "print", &[]);
    let tab = gui.create(shell_tab(&claude.started_with("--skip -cp"))).unwrap();
    claude.reports(&gui);
    one_turn(&gui, &rep, &tab);
    let note = gui.send_message(None, "a tab", Some(&tab), false, NOTE).unwrap().unwrap();
    hook(&rep, &tab, "UserPromptSubmit", r#"{"permission_mode":"default"}"#);
    hook(&rep, &tab, "Stop", r#"{"permission_mode":"default"}"#);
    assert_eq!(
        delivered_within(&gui, &[note], Duration::from_secs(3)),
        [false],
        "a claude started for one printed answer gets no message"
    );
    assert_eq!(waits(&dir, "print_mode"), 1);
}

#[test]
fn a_claude_started_through_another_shell_in_the_tab_gets_its_message() {
    if ran_in_a_copy("a_claude_started_through_another_shell_in_the_tab_gets_its_message") {
        return;
    }
    let dir = tmp("through");
    let ep = start(&dir, &table(&[]));
    let gui = Client::connect(&ep, Role::Control, "gui").unwrap();
    let rep = Client::connect(&ep, Role::Report, "hook").unwrap();
    let claude = Stand::new(&dir, &ep, "through", &[]);
    let tab = gui.create(shell_tab(&claude.through())).unwrap();
    claude.reports(&gui);
    one_turn(&gui, &rep, &tab);
    let note = gui.send_message(None, "a tab", Some(&tab), false, NOTE).unwrap().unwrap();
    hook(&rep, &tab, "UserPromptSubmit", r#"{"permission_mode":"default"}"#);
    hook(&rep, &tab, "Stop", r#"{"permission_mode":"default"}"#);
    until_state(&gui, note, MessageState::Delivered);
}

#[cfg(unix)]
#[test]
fn a_claude_whose_starter_ended_gets_no_message_and_the_reason_is_told() {
    let dir = tmp("no-starter");
    let ep = start(&dir, &table(&[]));
    let gui = Client::connect(&ep, Role::Control, "gui").unwrap();
    let rep = Client::connect(&ep, Role::Report, "hook").unwrap();
    let claude = Stand::new(&dir, &ep, "no-starter", &[]);
    let tab = gui.create(shell_tab(&claude.orphaned())).unwrap();
    claude.reports(&gui);
    one_turn(&gui, &rep, &tab);
    let note = gui.send_message(None, "a tab", Some(&tab), false, NOTE).unwrap().unwrap();
    hook(&rep, &tab, "UserPromptSubmit", r#"{"permission_mode":"default"}"#);
    hook(&rep, &tab, "Stop", r#"{"permission_mode":"default"}"#);
    assert_eq!(
        delivered_within(&gui, &[note], Duration::from_secs(3)),
        [false],
        "a claude that is not below the tab's program gets no message"
    );
    assert_eq!(waits(&dir, "process_unknown"), 1);
}

#[cfg(windows)]
#[test]
fn a_claude_whose_starter_ended_gets_its_message_in_a_tab_without_another_console() {
    if ran_in_a_copy("a_claude_whose_starter_ended_gets_its_message_in_a_tab_without_another_console") {
        return;
    }
    let dir = tmp("orphaned");
    let ep = start(&dir, &table(&[]));
    let gui = Client::connect(&ep, Role::Control, "gui").unwrap();
    let rep = Client::connect(&ep, Role::Report, "hook").unwrap();
    let claude = Stand::new(&dir, &ep, "orphaned", &[]);
    let tab = gui.create(shell_tab(&claude.orphaned())).unwrap();
    claude.reports(&gui);
    one_turn(&gui, &rep, &tab);
    let note = gui.send_message(None, "a tab", Some(&tab), false, NOTE).unwrap().unwrap();
    hook(&rep, &tab, "UserPromptSubmit", r#"{"permission_mode":"default"}"#);
    hook(&rep, &tab, "Stop", r#"{"permission_mode":"default"}"#);
    until_state(&gui, note, MessageState::Delivered);
}

#[cfg(windows)]
const A_CONSOLE_OF_ITS_OWN_BESIDE: &str = "$own = [Diagnostics.ProcessStartInfo]::new((Get-Process -Id $PID).Path, \
     '-NoProfile -NonInteractive -Command \"Start-Sleep -Seconds 120\"'); \
     $own.UseShellExecute = $false; $own.CreateNoWindow = $true; \
     [void][Diagnostics.Process]::Start($own); Start-Sleep -Milliseconds 1500; ";

#[cfg(windows)]
#[test]
fn a_claude_whose_starter_ended_gets_its_message_while_another_program_of_the_tab_has_a_console_of_its_own() {
    if ran_in_a_copy(
        "a_claude_whose_starter_ended_gets_its_message_while_another_program_of_the_tab_has_a_console_of_its_own",
    ) {
        return;
    }
    let dir = tmp("orphaned-beside");
    let ep = start(&dir, &table(&[]));
    let gui = Client::connect(&ep, Role::Control, "gui").unwrap();
    let rep = Client::connect(&ep, Role::Report, "hook").unwrap();
    let claude = Stand::new(&dir, &ep, "orphaned-beside", &[]);
    let words = format!("{A_CONSOLE_OF_ITS_OWN_BESIDE}{}", claude.orphaned());
    let tab = gui.create(shell_tab(&words)).unwrap();
    claude.reports(&gui);
    one_turn(&gui, &rep, &tab);
    let note = gui.send_message(None, "a tab", Some(&tab), false, NOTE).unwrap().unwrap();
    hook(&rep, &tab, "UserPromptSubmit", r#"{"permission_mode":"default"}"#);
    hook(&rep, &tab, "Stop", r#"{"permission_mode":"default"}"#);
    until_state(&gui, note, MessageState::Delivered);
}

#[cfg(windows)]
#[test]
fn a_claude_on_a_console_of_its_own_whose_starter_ended_gets_no_message() {
    if ran_in_a_copy("a_claude_on_a_console_of_its_own_whose_starter_ended_gets_no_message") {
        return;
    }
    let dir = tmp("orphaned-apart");
    let ep = start(&dir, &table(&[]));
    let gui = Client::connect(&ep, Role::Control, "gui").unwrap();
    let rep = Client::connect(&ep, Role::Report, "hook").unwrap();
    let claude = Stand::new(&dir, &ep, "orphaned-apart", &[]);
    let tab = gui.create(shell_tab(&claude.orphaned_apart())).unwrap();
    claude.reports(&gui);
    one_turn(&gui, &rep, &tab);
    let note = gui.send_message(None, "a tab", Some(&tab), false, NOTE).unwrap().unwrap();
    hook(&rep, &tab, "UserPromptSubmit", r#"{"permission_mode":"default"}"#);
    hook(&rep, &tab, "Stop", r#"{"permission_mode":"default"}"#);
    assert_eq!(
        delivered_within(&gui, &[note], Duration::from_secs(3)),
        [false],
        "a claude on a console of its own gets no message"
    );
    assert_eq!(waits(&dir, "other_terminal"), 1);
}

#[test]
fn a_programs_paste_is_refused_only_from_the_moment_a_known_claude_is_gone() {
    if ran_in_a_copy("a_programs_paste_is_refused_only_from_the_moment_a_known_claude_is_gone") {
        return;
    }
    let dir = tmp("refused-paste");
    let ep = start(&dir, &table(&[]));
    let gui = Client::connect(&ep, Role::Control, "gui").unwrap();
    let rep = Client::connect(&ep, Role::Report, "hook").unwrap();
    let claude = Stand::new(&dir, &ep, "worker", &[]);
    let tab = gui.create(shell_tab(&claude.words())).unwrap();
    let attached = gui.attach(&tab, None).unwrap();
    claude.reports(&gui);
    one_turn(&gui, &rep, &tab);
    let unknown = Stand::new(&dir, &ep, "unknown", &[]);
    let other = gui.create(shell_tab(&unknown.words())).unwrap();
    let there = gui.attach(&other, None).unwrap();
    unknown.runs();
    one_turn(&gui, &rep, &other);
    for tab in [&there, &attached] {
        tab.handle.paste(Origin::Program, NOTE.to_string());
        tab.handle.write(Origin::Program, NOTE.as_bytes().to_vec());
    }
    assert_eq!(
        refusals(&gui, Duration::from_secs(2)),
        Vec::<String>::new(),
        "a claude that runs, and one whose process no report told, take a program's paste and write as before"
    );
    claude.ends_without_its_end_hook();
    attached.handle.paste(Origin::Program, NOTE.to_string());
    attached.handle.write(Origin::Program, NOTE.as_bytes().to_vec());
    assert_eq!(
        refusals(&gui, Duration::from_secs(3)),
        vec![haetty_cc::orch::NOT_RUNNING.to_string(); 2],
        "a program's paste and its write right after the claude ended are each refused with the fixed text"
    );
    wait_for("the watch to forget the claude that is gone", Duration::from_secs(20), || {
        (info(&gui, &tab).turns == 0).then_some(())
    });
    while gui.next_reply(Duration::from_millis(300)).is_some() {}
    let plain = gui.create(shell_tab("")).unwrap();
    let bare = gui.attach(&plain, None).unwrap();
    for tab in [&attached, &bare] {
        tab.handle.paste(Origin::Program, NOTE.to_string());
        tab.handle.write(Origin::Program, NOTE.as_bytes().to_vec());
    }
    assert_eq!(
        refusals(&gui, Duration::from_secs(2)),
        Vec::<String>::new(),
        "a tab whose claude was forgotten, and a shell tab that never had one, take a program's paste and write as before"
    );
}

fn refusals(gui: &Client, within: Duration) -> Vec<String> {
    let end = Instant::now() + within;
    let mut found = Vec::new();
    while let Some(left) = end.checked_duration_since(Instant::now()) {
        if let Some(haetty_proto::wire::DaemonMsg::Denied { what }) = gui.next_reply(left) {
            found.push(what);
        }
    }
    found
}
