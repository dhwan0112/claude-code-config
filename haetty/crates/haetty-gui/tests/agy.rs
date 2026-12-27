mod common;

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use common::*;
use haetty_proto::paths::Endpoint;
use haetty_proto::query::{Answer, Query};
use haetty_proto::wire::{Attention, ClientMsg, CreateSpec, Grid, MessageState, Secret, SessionInfo};
use haetty_proto::{Client, Role};

const T: Duration = Duration::from_secs(15);
const AGY: &str = if cfg!(windows) { "agy.exe" } else { "agy" };
const CLAUDE: &str = if cfg!(windows) { "claude.exe" } else { "claude" };

fn json_esc(p: &Path) -> String {
    p.to_string_lossy().replace('\\', r"\\")
}

fn info(c: &Client, id: &str) -> SessionInfo {
    c.list_sessions().unwrap().into_iter().find(|s| s.id == id).unwrap()
}

fn agy_hook(dir: &Path, ep: &Endpoint, session: &str, event: &str, json: &str) {
    let mut c = Command::new(bin());
    c.args(["hook", "--agy", event])
        .env("HAETTY_INSTANCE", "dev")
        .env("HAETTY_SOCKET", &ep.0)
        .env("HAETTY_STATE_DIR", dir.join("state"))
        .env("HAETTY_SESSION_ID", session)
        .env("CLAUDE_CONFIG_DIR", dir.join("claude"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(unix)]
    c.env("XDG_RUNTIME_DIR", dir.join("rt"));
    let mut child = c.spawn().unwrap();
    child.stdin.take().unwrap().write_all(json.as_bytes()).unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(
        out.status.success() && out.stdout == b"{}\n" && out.stderr.is_empty(),
        "agy hook {event} must exit 0 with empty JSON object on stdout: {out:?}"
    );
}

fn agy_statusline(dir: &Path, ep: &Endpoint, session: &str, json: &str) {
    let mut c = Command::new(bin());
    c.args(["statusline", "--agy"])
        .env("HAETTY_INSTANCE", "dev")
        .env("HAETTY_SOCKET", &ep.0)
        .env("HAETTY_STATE_DIR", dir.join("state"))
        .env("HAETTY_SESSION_ID", session)
        .env("CLAUDE_CONFIG_DIR", dir.join("claude"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(unix)]
    c.env("XDG_RUNTIME_DIR", dir.join("rt"));
    let mut child = c.spawn().unwrap();
    child.stdin.take().unwrap().write_all(json.as_bytes()).unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success() && out.stderr.is_empty(), "statusline --agy: {out:?}");
}

fn make_fake_bin(dir: &Path, sub: &str, name: &str, out_file: &Path) -> PathBuf {
    let fake_dir = dir.join(sub);
    std::fs::create_dir_all(&fake_dir).unwrap();
    #[cfg(unix)]
    {
        let exe = fake_dir.join(name);
        let script = format!(
            "#!/bin/sh\n{{ echo \"proxied=${{HAETTY_AGY_PROXIED-}}\"; for a in \"$@\"; do echo \"arg=$a\"; done; }} > '{}'\nexec sleep 60\n",
            out_file.display()
        );
        haetty_testkit::executable_script(&exe, script);
        exe
    }
    #[cfg(windows)]
    {
        let exe = fake_dir.join(name);
        let script = format!(
            "$o = @(\"proxied=$env:HAETTY_AGY_PROXIED\")\n\
             foreach ($a in $args) {{ $o += \"arg=$a\" }}\n\
             [IO.File]::WriteAllLines('{}', [string[]]$o)\n\
             Start-Sleep 60\n",
            out_file.display()
        );
        haetty_testkit::fake::named(&exe, &script);
        exe
    }
}

fn make_fake_agy(dir: &Path, out_file: &Path) -> PathBuf {
    make_fake_bin(dir, "fake-bin", AGY, out_file)
}

fn wait_for_args(out_file: &Path) -> Vec<String> {
    let end = Instant::now() + T;
    loop {
        if let Ok(text) = std::fs::read_to_string(out_file) {
            let lines: Vec<String> = text.lines().map(str::to_string).collect();
            if lines.iter().any(|l| l.starts_with("arg=")) {
                return lines;
            }
        }
        assert!(Instant::now() < end, "{} was not written in time", out_file.display());
        std::thread::sleep(Duration::from_millis(40));
    }
}

fn spec_for(program: &Path, cwd: &Path, env: Vec<(String, String)>) -> CreateSpec {
    CreateSpec {
        program: program.to_string_lossy().into_owned(),
        args: vec!["--model".into(), "carbon".into()],
        cwd: Some(cwd.to_string_lossy().into_owned()),
        env,
        size: Grid { cols: 80, rows: 24, cell_width: 9, cell_height: 18 },
        scrollback_limit: 10_000,
        default_fg: [200, 200, 200],
        default_bg: [20, 20, 20],
        palette: vec![],
        cursor_color: None,
        claude_integration: true,
        shell_integration: false,
        ide_integration: false,
        program_status: false,
        engine: String::new(),
    }
}

#[test]
fn agy_hooks_statusline_switch_diffs_subagents_toolset_and_message_refusal_work_end_to_end() {
    let dir = haetty_testkit::run_dir("agy-e2e");
    let ws = dir.join("workspace");
    std::fs::create_dir_all(ws.join("src")).unwrap();
    std::fs::create_dir_all(ws.join(".agents").join("skills").join("demo-skill")).unwrap();
    std::fs::write(ws.join(".agents").join("skills").join("demo-skill").join("SKILL.md"), "---\nname: demo\n---\n")
        .unwrap();
    std::fs::create_dir_all(dir.join(".gemini").join("skills").join("ignored-gemini")).unwrap();
    std::fs::write(dir.join(".gemini").join("skills").join("ignored-gemini").join("SKILL.md"), "---\nname: ig\n---\n")
        .unwrap();
    std::fs::create_dir_all(dir.join(".agents").join("skills").join("ignored-home")).unwrap();
    std::fs::write(dir.join(".agents").join("skills").join("ignored-home").join("SKILL.md"), "---\nname: ih\n---\n")
        .unwrap();
    std::fs::create_dir_all(dir.join("claude")).unwrap();

    let hooks_path = dir.join(".gemini").join("config").join("hooks.json");
    let print_out = Command::new(bin())
        .args(["hook", "--agy-hooks", "--print"])
        .env("CLAUDE_CONFIG_DIR", dir.join("claude"))
        .output()
        .unwrap();
    assert!(print_out.status.success(), "{print_out:?}");
    assert!(!hooks_path.exists(), "--print writes nothing to disk");
    let printed = String::from_utf8_lossy(&print_out.stdout);
    assert!(
        printed.contains("\"SessionStart\"")
            && printed.contains("\"PreToolUse\"")
            && printed.contains("\"PostToolUse\"")
            && printed.contains("\"Stop\""),
        "{printed}"
    );
    let inst_out = Command::new(bin())
        .args(["hook", "--agy-hooks", "--install"])
        .env("CLAUDE_CONFIG_DIR", dir.join("claude"))
        .output()
        .unwrap();
    assert!(inst_out.status.success(), "{inst_out:?}");
    assert!(hooks_path.is_file(), "hooks.json written inside isolated test home");
    let uninst_out = Command::new(bin())
        .args(["hook", "--agy-hooks", "--uninstall"])
        .env("CLAUDE_CONFIG_DIR", dir.join("claude"))
        .output()
        .unwrap();
    assert!(uninst_out.status.success(), "{uninst_out:?}");

    let ep = endpoint(&dir, "agy-e2e");
    let _daemon = daemon_env(&dir, &ep, &[], &[("CLAUDE_CONFIG_DIR", dir.join("claude").as_os_str())]);
    let gui = connect(&ep, "gui");

    let recorded = dir.join("agy-args.txt");
    let fake_agy = make_fake_agy(&dir, &recorded);

    let _sid_off = gui.create(spec_for(&fake_agy, &ws, vec![])).unwrap();
    let lines_off = wait_for_args(&recorded);
    let args_off: Vec<&str> = lines_off.iter().filter_map(|l| l.strip_prefix("arg=")).collect();
    assert_eq!(args_off, ["--model", "carbon"], "without agy-status-line no --settings is added: {args_off:?}");
    close_sessions(&gui);
    let _ = std::fs::remove_file(&recorded);

    let sid =
        gui.create(spec_for(&fake_agy, &ws, vec![(haetty_agy::settings::STATUS_LINE_ENV.into(), "1".into())])).unwrap();
    let lines = wait_for_args(&recorded);
    let args: Vec<&str> = lines.iter().filter_map(|l| l.strip_prefix("arg=")).collect();
    assert_eq!(args.first().copied(), Some("--settings"), "agy-status-line injects --settings: {args:?}");
    let settings_file = PathBuf::from(args[1]);
    let settings_text = std::fs::read_to_string(&settings_file).unwrap();
    assert!(settings_text.contains("statusline") && settings_text.contains("--agy"), "{settings_text}");

    let root_id = "c5d87e54-3006-41f0-9c6e-23e9f12a4379";
    let root_id_2 = "c5d87e54-3006-41f0-9c6e-23e9f12a4380";
    let child_id = "a1b2c3d4-1111-4222-8333-444455556666";

    agy_statusline(
        &dir,
        &ep,
        &sid,
        &format!(
            r#"{{"session_id":"{root_id}","cwd":"{}","tool_confirmation_pending":true,"model":{{"id":"Gemini Carbon (High)","display_name":"Gemini Carbon (High)"}},"context_window":{{"used_percentage":37,"total_input_tokens":5000,"context_window_size":524288}},"cost":{{"estimated":0.0425}}}}"#,
            json_esc(&ws)
        ),
    );
    let end = Instant::now() + Duration::from_secs(5);
    let st = loop {
        let s = gui.claude_state(&sid).unwrap();
        if s.context_pct == Some(37.0) {
            break s;
        }
        assert!(Instant::now() < end, "statusline update did not arrive: {s:?}");
        std::thread::sleep(Duration::from_millis(30));
    };
    assert_eq!(info(&gui, &sid).attention, Attention::None, "a statusLine-only run never sets asks");
    assert_eq!(st.cost_usd, Some(0.0425));
    assert_eq!((st.model.as_str(), st.effort.as_str()), ("Gemini Carbon", "high"));

    agy_hook(
        &dir,
        &ep,
        &sid,
        "SessionStart",
        &format!(
            r#"{{"conversationId":"{root_id}","rootConversationId":"{root_id}","cwd":"{}","modelName":"Gemini Carbon (High)"}}"#,
            json_esc(&ws)
        ),
    );
    assert_eq!(info(&gui, &sid).claude_session, root_id);

    agy_hook(
        &dir,
        &ep,
        &sid,
        "PreInvocation",
        &format!(
            r#"{{"conversationId":"{root_id}","rootConversationId":"{root_id}","cwd":"{}","invocationNum":0}}"#,
            json_esc(&ws)
        ),
    );
    assert!(info(&gui, &sid).busy);
    assert_eq!(info(&gui, &sid).turns, 0);
    assert_eq!(info(&gui, &sid).attention, Attention::None);

    let src_file = ws.join("src").join("lib.rs");
    std::fs::write(&src_file, "pub fn answer() -> i32 {\n    1\n}\n").unwrap();
    let edit_json = format!(
        r#"{{"conversationId":"{root_id}","rootConversationId":"{root_id}","cwd":"{}","toolCall":{{"id":"call-edit-1","name":"edit_file","args":{{"Path":"{}","Target":"    1","Replacement":"    42"}}}}}}"#,
        json_esc(&ws),
        json_esc(&src_file)
    );
    agy_hook(&dir, &ep, &sid, "PreToolUse", &edit_json);
    std::fs::write(&src_file, "pub fn answer() -> i32 {\n    42\n}\n").unwrap();
    agy_hook(&dir, &ep, &sid, "PostToolUse", &edit_json);

    let edit = gui.get_edit(&sid).unwrap().expect("edit recorded in daemon memory");
    assert!(edit.before.0.contains("    1") && edit.after.0.contains("    42"), "{edit:?}");
    let (_, patches) = gui.patches(&sid).unwrap();
    assert_eq!(patches.len(), 1);
    for entry in std::fs::read_dir(settings_file.parent().unwrap()).unwrap().flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        assert!(!name.starts_with("agy-session-"), "no file contents or session state on disk: {name}");
    }

    let sub_call = r#""toolCall":{"id":"call-sub-1","name":"invoke_subagent","args":{"TypeName":"research","Role":"Codebase Researcher","Model":"flash","Workspace":"branch"}}"#;
    agy_hook(
        &dir,
        &ep,
        &sid,
        "PreToolUse",
        &format!(
            r#"{{"conversationId":"{root_id}","rootConversationId":"{root_id}","cwd":"{}","modelName":"Gemini Carbon",{sub_call}}}"#,
            json_esc(&ws)
        ),
    );
    agy_hook(
        &dir,
        &ep,
        &sid,
        "PostToolUse",
        &format!(
            r#"{{"conversationId":"{root_id}","rootConversationId":"{root_id}","cwd":"{}","modelName":"Gemini Carbon",{sub_call},"error":"","result":"Created: {{\"conversationId\":\"{child_id}\"}}"}}"#,
            json_esc(&ws)
        ),
    );
    agy_hook(
        &dir,
        &ep,
        &sid,
        "SessionStart",
        &format!(
            r#"{{"conversationId":"{child_id}","rootConversationId":"{root_id}","cwd":"{}","modelName":"Gemini Flash"}}"#,
            json_esc(&ws)
        ),
    );
    let cargo_toml = ws.join("Cargo.toml");
    let child_read_json = format!(
        r#"{{"conversationId":"{child_id}","rootConversationId":"{root_id}","cwd":"{}","modelName":"Gemini Flash","toolCall":{{"id":"child-read-1","name":"read_file","args":{{"Path":"{}"}}}}}}"#,
        json_esc(&ws),
        json_esc(&cargo_toml)
    );
    agy_hook(&dir, &ep, &sid, "PreToolUse", &child_read_json);
    agy_hook(&dir, &ep, &sid, "PostToolUse", &child_read_json);
    agy_hook(
        &dir,
        &ep,
        &sid,
        "Stop",
        &format!(
            r#"{{"conversationId":"{child_id}","rootConversationId":"{root_id}","cwd":"{}","fullyIdle":true}}"#,
            json_esc(&ws)
        ),
    );

    let claude = gui.claude_state(&sid).unwrap();
    assert!(!claude.files.is_empty(), "edited file listed in sidebar: {claude:?}");
    let sub = claude.workers.iter().find(|w| w.id == child_id).expect("subagent tracked in workers");
    assert_eq!(sub.kind, "Codebase Researcher");
    assert!(sub.worktree && sub.calls == 1 && sub.ended_ms.is_some(), "{sub:?}");

    agy_hook(
        &dir,
        &ep,
        &sid,
        "Stop",
        &format!(
            r#"{{"conversationId":"{root_id}","rootConversationId":"{root_id}","cwd":"{}","fullyIdle":true}}"#,
            json_esc(&ws)
        ),
    );
    let s_after = info(&gui, &sid);
    assert_eq!(s_after.attention, Attention::Wait);
    assert!(!s_after.busy);
    assert_eq!(s_after.turns, 1);

    gui.set_receive(&sid, true).unwrap();
    assert!(gui.sync(T));
    let refused = gui.send_message(None, "", Some(&sid), false, "continue").unwrap();
    assert!(
        refused.as_ref().is_err_and(|e| e.contains("runs agy, and haetty types messages only into Claude Code")),
        "{refused:?}"
    );

    agy_hook(
        &dir,
        &ep,
        &sid,
        "SessionStart",
        &format!(
            r#"{{"conversationId":"{root_id_2}","rootConversationId":"{root_id_2}","cwd":"{}","modelName":"Gemini Carbon"}}"#,
            json_esc(&ws)
        ),
    );
    assert_eq!(info(&gui, &sid).claude_session, root_id_2);
    assert!(gui.claude_state(&sid).unwrap().workers.is_empty(), "new top-level conversation is not a subagent");

    match gui.ask(Query::GetToolset { session: sid.clone() }, T).unwrap() {
        Answer::Toolset { toolset, .. } => {
            assert_eq!(toolset.skills, 1, "only project .agents is scanned, not ~/.gemini or ~/.agents: {toolset:?}");
        }
        other => panic!("GetToolset: {other:?}"),
    }

    close_sessions(&gui);
    haetty_testkit::remove_dir_all(&dir);
}

#[test]
fn shell_proxy_for_agy_injects_settings_only_on_interactive_conversations_when_enabled() {
    let dir = haetty_testkit::run_dir("agy-proxy");
    let proxy = dir.join("rt").join("bin");
    let real = dir.join("real");
    std::fs::create_dir_all(&proxy).unwrap();
    std::fs::create_dir_all(&real).unwrap();
    let out = dir.join("proxy-out.txt");

    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(bin(), proxy.join(AGY)).unwrap();
        let fake = format!(
            "#!/bin/sh\n{{ echo \"proxied=${{HAETTY_AGY_PROXIED-}}\"; for a in \"$@\"; do echo \"arg=$a\"; done; }} > '{}'\nexit 7\n",
            out.display()
        );
        haetty_testkit::executable_script(real.join(AGY), fake);
    }
    #[cfg(windows)]
    {
        if std::fs::hard_link(bin(), proxy.join(AGY)).is_err() {
            std::fs::copy(bin(), proxy.join(AGY)).unwrap();
        }
        let fake = format!(
            "$o = @(\"proxied=$env:HAETTY_AGY_PROXIED\")\n\
             foreach ($a in $args) {{ $o += \"arg=$a\" }}\n\
             [IO.File]::WriteAllLines('{}', [string[]]$o)\nexit 7\n",
            out.display()
        );
        haetty_testkit::fake::named(&real.join(AGY), &fake);
    }

    let settings = dir.join("rt").join("agy-settings-s1.json");
    std::fs::write(&settings, r#"{"statusLine":{"type":"command","command":"x","enabled":true}}"#).unwrap();
    let path_env = if cfg!(windows) {
        let root = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
        format!(r"{};{};{root}\System32;{root}", proxy.display(), real.display())
    } else {
        format!("{}:{}:/usr/bin:/bin", proxy.display(), real.display())
    };

    let run = |args: &[&str], tty: bool, with_settings: bool| -> (i32, Vec<String>) {
        let _ = std::fs::remove_file(&out);
        #[cfg(unix)]
        let code = {
            let quoted: Vec<String> = args.iter().map(|a| format!("'{}'", a.replace('\'', "'\\''"))).collect();
            let line = format!("agy {}", quoted.join(" "));
            let mut c = if tty {
                let mut c = Command::new("script");
                c.args(["-qec", &line, "/dev/null"]);
                c
            } else {
                let mut c = Command::new("/bin/sh");
                c.args(["-c", &line]);
                c
            };
            haetty_testkit::isolated(&mut c, &dir);
            c.env("PATH", &path_env).env("HAETTY_PROXY_DIR", &proxy).env_remove("HAETTY_AGY_PROXIED");
            if with_settings {
                c.env("HAETTY_AGY_SETTINGS", &settings);
            } else {
                c.env_remove("HAETTY_AGY_SETTINGS");
            }
            let child = c.current_dir(&dir).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
            haetty_testkit::output_within(child, Duration::from_secs(60), &line).status.code().unwrap_or(-1)
        };
        #[cfg(windows)]
        let code = {
            let exe = proxy.join(AGY);
            if !tty {
                let mut c = Command::new(&exe);
                c.args(args)
                    .env("PATH", &path_env)
                    .env("HAETTY_PROXY_DIR", &proxy)
                    .env_remove("HAETTY_AGY_PROXIED")
                    .current_dir(&dir);
                if with_settings {
                    c.env("HAETTY_AGY_SETTINGS", &settings);
                } else {
                    c.env_remove("HAETTY_AGY_SETTINGS");
                }
                c.output().unwrap().status.code().unwrap_or(-1)
            } else {
                let mut spec = haetty_core::CommandSpec::new(&exe)
                    .args(args.iter().copied())
                    .cwd(&dir)
                    .env("PATH", &path_env)
                    .env("HAETTY_PROXY_DIR", &proxy)
                    .env_remove("HAETTY_AGY_PROXIED");
                if with_settings {
                    spec = spec.env("HAETTY_AGY_SETTINGS", &settings);
                } else {
                    spec = spec.env_remove("HAETTY_AGY_SETTINGS");
                }
                let mut cfg = haetty_core::SessionConfig::new(spec);
                cfg.pty.conpty_dir = Some(dir.join("conpty"));
                let s = haetty_core::Session::spawn(cfg).expect("pty for agy proxy");
                let end = Instant::now() + Duration::from_secs(60);
                loop {
                    if let Ok(haetty_core::SessionEvent::Exited(st)) = s.events.recv_timeout(Duration::from_millis(50))
                    {
                        break st.code.map_or(-1, |c| c as i32);
                    }
                    assert!(Instant::now() < end, "agy proxy did not end");
                }
            }
        };
        let rec = std::fs::read_to_string(&out).unwrap_or_default().lines().map(str::to_string).collect();
        (code, rec)
    };

    let (code, rec) = run(&["--model", "carbon"], true, false);
    assert_eq!(code, 7, "{rec:?}");
    let got: Vec<&str> = rec.iter().filter_map(|l| l.strip_prefix("arg=")).collect();
    assert_eq!(got, ["--model", "carbon"], "switch off passes args unchanged: {got:?}");
    assert!(rec.iter().any(|l| l == "proxied=1"), "{rec:?}");

    let (code, rec) = run(&["--model", "carbon"], true, true);
    assert_eq!(code, 7, "{rec:?}");
    let got: Vec<&str> = rec.iter().filter_map(|l| l.strip_prefix("arg=")).collect();
    assert_eq!(got, ["--settings", settings.to_string_lossy().as_ref(), "--model", "carbon"]);
    assert!(rec.iter().any(|l| l == "proxied=1"), "{rec:?}");

    for non_conv in [&["--version"][..], &["models"][..], &["-p", "hi"][..]] {
        let (code, rec) = run(non_conv, true, true);
        assert_eq!(code, 7, "{non_conv:?}: {rec:?}");
        let got: Vec<&str> = rec.iter().filter_map(|l| l.strip_prefix("arg=")).collect();
        assert_eq!(got, non_conv, "{non_conv:?} must not receive --settings");
    }

    let (code, rec) = run(&["--model", "carbon"], false, true);
    assert_eq!(code, 7, "{rec:?}");
    let got: Vec<&str> = rec.iter().filter_map(|l| l.strip_prefix("arg=")).collect();
    assert_eq!(got, ["--model", "carbon"], "non-tty run must not receive --settings");

    haetty_testkit::remove_dir_all(&dir);
}

fn agy_hook_with_env(dir: &Path, ep: &Endpoint, session: &str, event: &str, json: &str, extra: &[(&str, &str)]) {
    let mut c = Command::new(bin());
    c.args(["hook", "--agy", event])
        .env("HAETTY_INSTANCE", "dev")
        .env("HAETTY_SOCKET", &ep.0)
        .env("HAETTY_STATE_DIR", dir.join("state"))
        .env("HAETTY_SESSION_ID", session)
        .env("CLAUDE_CONFIG_DIR", dir.join("claude"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    for (k, v) in extra {
        c.env(k, v);
    }
    #[cfg(unix)]
    c.env("XDG_RUNTIME_DIR", dir.join("rt"));
    let mut child = c.spawn().unwrap();
    child.stdin.take().unwrap().write_all(json.as_bytes()).unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success() && out.stdout == b"{}\n" && out.stderr.is_empty(), "{out:?}");
}

fn agy_statusline_with_env(dir: &Path, ep: &Endpoint, session: &str, json: &str, extra: &[(&str, &str)]) {
    let mut c = Command::new(bin());
    c.args(["statusline", "--agy"])
        .env("HAETTY_INSTANCE", "dev")
        .env("HAETTY_SOCKET", &ep.0)
        .env("HAETTY_STATE_DIR", dir.join("state"))
        .env("HAETTY_SESSION_ID", session)
        .env("CLAUDE_CONFIG_DIR", dir.join("claude"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    for (k, v) in extra {
        c.env(k, v);
    }
    #[cfg(unix)]
    c.env("XDG_RUNTIME_DIR", dir.join("rt"));
    let mut child = c.spawn().unwrap();
    child.stdin.take().unwrap().write_all(json.as_bytes()).unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success() && out.stderr.is_empty(), "{out:?}");
}

#[test]
fn agy_inside_a_claude_tab_never_alters_claude_state_and_toolset_isolates_tabs_and_home() {
    let dir = haetty_testkit::run_dir("agy-isolation");
    let home = dir.join("home");
    let claude_cfg = home.join(".claude");
    let ws = dir.join("workspace");
    std::fs::create_dir_all(home.join(".agents").join("skills").join("home-skill")).unwrap();
    std::fs::write(home.join(".agents").join("skills").join("home-skill").join("SKILL.md"), "# home\n").unwrap();
    std::fs::create_dir_all(&claude_cfg).unwrap();
    std::fs::create_dir_all(ws.join(".agents").join("skills").join("proj-skill")).unwrap();
    std::fs::write(ws.join(".agents").join("skills").join("proj-skill").join("SKILL.md"), "# proj\n").unwrap();

    let ep = endpoint(&dir, "agy-iso");
    let _daemon = daemon_env(
        &dir,
        &ep,
        &[],
        &[("HOME", home.as_os_str()), ("USERPROFILE", home.as_os_str()), ("CLAUDE_CONFIG_DIR", claude_cfg.as_os_str())],
    );
    let gui = connect(&ep, "gui");

    let cc_out = dir.join("cc-args.txt");
    let fake_claude = make_fake_bin(&dir, "fake-cc", CLAUDE, &cc_out);
    let claude_sid = gui.create(spec_for(&fake_claude, &ws, vec![])).unwrap();
    let _ = wait_for_args(&cc_out);

    let rep = Client::connect(&ep, Role::Report, "cc-hook").unwrap();
    for (i, (ev, body)) in [
        ("SessionStart", r#"{"session_id":"cc-root-1","source":"startup"}"#),
        ("UserPromptSubmit", r#"{"session_id":"cc-root-1"}"#),
        ("PermissionRequest", r#"{"session_id":"cc-root-1","tool_name":"Bash"}"#),
    ]
    .into_iter()
    .enumerate()
    {
        rep.send(&ClientMsg::Hook {
            session: Some(claude_sid.clone()),
            event: ev.into(),
            json: Secret(body.into()),
            ts_ms: 100 + i as u64,
            snapshot: None,
        })
        .unwrap();
    }
    assert!(rep.sync(T));
    assert!(gui.sync(T));
    assert_eq!(info(&gui, &claude_sid).claude_session, "cc-root-1");
    assert_eq!(info(&gui, &claude_sid).attention, Attention::Ask);

    gui.set_receive(&claude_sid, true).unwrap();
    assert!(gui.sync(T));
    let msg_id = gui.send_message(None, "", Some(&claude_sid), false, "queued-for-claude").unwrap().unwrap();
    let before_msgs = gui.messages(Some(&claude_sid)).unwrap();
    assert_eq!(before_msgs.iter().find(|m| m.id == msg_id).map(|m| m.state), Some(MessageState::Queued));

    let agy_id = "dddddddd-1111-4222-8333-eeeeeeeeeeee";
    let agy_start = format!(
        r#"{{"conversationId":"{agy_id}","rootConversationId":"{agy_id}","cwd":"{}","modelName":"Gemini Carbon"}}"#,
        json_esc(&ws)
    );
    let agy_turn = format!(
        r#"{{"conversationId":"{agy_id}","rootConversationId":"{agy_id}","cwd":"{}","invocationNum":0}}"#,
        json_esc(&ws)
    );
    let agy_stop = format!(
        r#"{{"conversationId":"{agy_id}","rootConversationId":"{agy_id}","cwd":"{}","fullyIdle":true}}"#,
        json_esc(&ws)
    );
    let agy_sl = format!(
        r#"{{"session_id":"{agy_id}","cwd":"{}","model":{{"display_name":"Gemini Carbon (High)"}}}}"#,
        json_esc(&ws)
    );

    for extra in [&[("CLAUDECODE", "1")][..], &[][..]] {
        agy_hook_with_env(&dir, &ep, &claude_sid, "SessionStart", &agy_start, extra);
        agy_hook_with_env(&dir, &ep, &claude_sid, "PreInvocation", &agy_turn, extra);
        agy_statusline_with_env(&dir, &ep, &claude_sid, &agy_sl, extra);
        agy_hook_with_env(&dir, &ep, &claude_sid, "Stop", &agy_stop, extra);
        assert!(gui.sync(T));
        let now = info(&gui, &claude_sid);
        assert_eq!(now.claude_session, "cc-root-1", "extra={extra:?}");
        assert_eq!(now.attention, Attention::Ask, "agy Stop inside Claude tab never clears asking: extra={extra:?}");
        assert_ne!(gui.claude_state(&claude_sid).unwrap().model, "Gemini Carbon", "extra={extra:?}");
        let msgs = gui.messages(Some(&claude_sid)).unwrap();
        assert_eq!(
            msgs.iter().find(|m| m.id == msg_id).map(|m| m.state),
            Some(MessageState::Queued),
            "queued message never pasted into Claude permission card: extra={extra:?}"
        );
    }

    match gui.ask(Query::GetToolset { session: claude_sid.clone() }, T).unwrap() {
        Answer::Toolset { toolset, .. } => {
            assert_eq!(toolset.skills, 0, "Claude tab never receives agy .agents counts: {toolset:?}");
        }
        other => panic!("Claude GetToolset: {other:?}"),
    }

    let agy_ws_out = dir.join("agy-ws-args.txt");
    let fake_agy_ws = make_fake_bin(&dir, "fake-agy-ws", AGY, &agy_ws_out);
    let agy_ws_sid = gui.create(spec_for(&fake_agy_ws, &ws, vec![])).unwrap();
    let _ = wait_for_args(&agy_ws_out);
    match gui.ask(Query::GetToolset { session: agy_ws_sid }, T).unwrap() {
        Answer::Toolset { toolset, .. } => {
            assert_eq!(toolset.skills, 1, "agy tab in project reads project .agents: {toolset:?}");
        }
        other => panic!("agy project GetToolset: {other:?}"),
    }

    let agy_home_out = dir.join("agy-home-args.txt");
    let fake_agy_home = make_fake_bin(&dir, "fake-agy-home", AGY, &agy_home_out);
    let agy_home_sid = gui.create(spec_for(&fake_agy_home, &home, vec![])).unwrap();
    let _ = wait_for_args(&agy_home_out);
    match gui.ask(Query::GetToolset { session: agy_home_sid }, T).unwrap() {
        Answer::Toolset { toolset, .. } => {
            assert_eq!(toolset.skills, 0, "agy tab opened in home folder does not read ~/.agents: {toolset:?}");
        }
        other => panic!("agy home GetToolset: {other:?}"),
    }

    close_sessions(&gui);
    haetty_testkit::remove_dir_all(&dir);
}
