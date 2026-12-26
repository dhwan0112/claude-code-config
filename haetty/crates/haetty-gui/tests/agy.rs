mod common;

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use common::*;
use haetty_proto::paths::Endpoint;
use haetty_proto::query::{Answer, Query};
use haetty_proto::wire::{Attention, CreateSpec, Grid, SessionInfo};
use haetty_proto::Client;

const T: Duration = Duration::from_secs(15);
const AGY: &str = if cfg!(windows) { "agy.exe" } else { "agy" };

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

fn make_fake_agy(dir: &Path, out_file: &Path) -> PathBuf {
    let fake_dir = dir.join("fake-bin");
    std::fs::create_dir_all(&fake_dir).unwrap();
    #[cfg(unix)]
    {
        let exe = fake_dir.join(AGY);
        let script = format!(
            "#!/bin/sh\n{{ echo \"proxied=${{HAETTY_AGY_PROXIED-}}\"; for a in \"$@\"; do echo \"arg=$a\"; done; }} > '{}'\nexec sleep 60\n",
            out_file.display()
        );
        haetty_testkit::executable_script(&exe, script);
        exe
    }
    #[cfg(windows)]
    {
        let exe = fake_dir.join(AGY);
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

#[test]
fn agy_hooks_statusline_diffs_subagents_tokens_toolset_and_conversations_work_end_to_end() {
    let dir = haetty_testkit::run_dir("agy-e2e");
    let ws = dir.join("workspace");
    std::fs::create_dir_all(ws.join("src")).unwrap();
    std::fs::create_dir_all(ws.join(".agents").join("skills").join("demo-skill")).unwrap();
    std::fs::write(ws.join(".agents").join("skills").join("demo-skill").join("SKILL.md"), "---\nname: demo\n---\n")
        .unwrap();
    std::fs::create_dir_all(dir.join("claude")).unwrap();

    let print_out = Command::new(bin())
        .args(["hook", "--agy-hooks", "--print"])
        .env("CLAUDE_CONFIG_DIR", dir.join("claude"))
        .output()
        .unwrap();
    assert!(print_out.status.success(), "{print_out:?}");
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
    let hooks_path = dir.join(".gemini").join("config").join("hooks.json");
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
    let sid = gui
        .create(CreateSpec {
            program: fake_agy.to_string_lossy().into_owned(),
            args: vec!["--model".into(), "carbon".into()],
            cwd: Some(ws.to_string_lossy().into_owned()),
            env: vec![],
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
        })
        .unwrap();

    let lines = wait_for_args(&recorded);
    let args: Vec<&str> = lines.iter().filter_map(|l| l.strip_prefix("arg=")).collect();
    assert_eq!(args.first().copied(), Some("--settings"), "daemon injected --settings: {args:?}");
    let settings_file = PathBuf::from(args[1]);
    let settings_text = std::fs::read_to_string(&settings_file).unwrap();
    assert!(settings_text.contains("statusline") && settings_text.contains("--agy"), "{settings_text}");

    let root_id = "c5d87e54-3006-41f0-9c6e-23e9f12a4379";
    let child_id = "a1b2c3d4-1111-4222-8333-444455556666";
    let brain = dir.join(".gemini").join("antigravity-cli").join("brain");
    let root_tp = brain.join(root_id).join(".system_generated").join("logs").join("transcript.jsonl");
    let child_tp = brain.join(child_id).join(".system_generated").join("logs").join("transcript.jsonl");
    std::fs::create_dir_all(root_tp.parent().unwrap()).unwrap();
    std::fs::create_dir_all(child_tp.parent().unwrap()).unwrap();
    std::fs::write(
        &root_tp,
        format!(
            "{{\"step_index\":0,\"type\":\"USER_INPUT\",\"created_at\":\"2026-12-27T04:00:00Z\",\"content\":\"Command Working Directory: {}\\n<USER_REQUEST>\\nUpdate lib.rs\\n</USER_REQUEST>\"}}\n\
             {{\"step_index\":1,\"type\":\"PLANNER_RESPONSE\",\"created_at\":\"2026-12-27T04:00:03Z\",\"model\":\"gemini-4-carbon-high\",\"input_tokens\":1000,\"cache_read_tokens\":4000,\"output_tokens\":200,\"tool_calls\":[{{\"name\":\"invoke_subagent\",\"args\":{{\"Role\":\"Researcher\"}}}}]}}\n\
             {{\"step_index\":2,\"type\":\"PLANNER_RESPONSE\",\"created_at\":\"2026-12-27T04:00:10Z\",\"model\":\"gemini-4-carbon-high\",\"input_tokens\":600,\"cache_read_tokens\":5000,\"output_tokens\":90,\"content\":\"Done.\\nSTATUS: verified\\nARTIFACT: src/lib.rs\\nEVIDENCE: tests green\"}}\n",
            json_esc(&ws)
        ),
    )
    .unwrap();
    std::fs::write(
        &child_tp,
        "{\"step_index\":0,\"type\":\"USER_INPUT\",\"created_at\":\"2026-12-27T04:00:04Z\",\"content\":\"<USER_REQUEST>Inspect Cargo.toml</USER_REQUEST>\"}\n\
         {\"step_index\":1,\"type\":\"PLANNER_RESPONSE\",\"created_at\":\"2026-12-27T04:00:06Z\",\"model\":\"gemini-4-flash\",\"input_tokens\":300,\"cache_read_tokens\":700,\"output_tokens\":60,\"content\":\"Checked Cargo.toml.\"}\n",
    )
    .unwrap();

    agy_hook(
        &dir,
        &ep,
        &sid,
        "SessionStart",
        &format!(
            r#"{{"conversationId":"{root_id}","transcriptPath":"{}","cwd":"{}","modelName":"Gemini Carbon (High)"}}"#,
            json_esc(&root_tp),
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
            r#"{{"conversationId":"{root_id}","transcriptPath":"{}","cwd":"{}","invocationNum":0}}"#,
            json_esc(&root_tp),
            json_esc(&ws)
        ),
    );
    assert!(info(&gui, &sid).busy);
    assert_eq!(info(&gui, &sid).turns, 0);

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
        if s.context_pct == Some(37.0) && info(&gui, &sid).attention == Attention::Ask {
            break s;
        }
        assert!(Instant::now() < end, "statusline update did not arrive: {s:?}");
        std::thread::sleep(Duration::from_millis(30));
    };
    assert_eq!(st.cost_usd, Some(0.0425));
    assert!(!st.model.is_empty());

    let src_file = ws.join("src").join("lib.rs");
    std::fs::write(&src_file, "pub fn answer() -> i32 {\n    1\n}\n").unwrap();
    agy_hook(
        &dir,
        &ep,
        &sid,
        "PreToolUse",
        &format!(
            r#"{{"conversationId":"{root_id}","transcriptPath":"{}","cwd":"{}","toolCall":{{"id":"call-edit-1","name":"edit_file","args":{{"Path":"{}","Target":"    1","Replacement":"    42"}}}}}}"#,
            json_esc(&root_tp),
            json_esc(&ws),
            json_esc(&src_file)
        ),
    );
    std::fs::write(&src_file, "pub fn answer() -> i32 {\n    42\n}\n").unwrap();
    agy_hook(
        &dir,
        &ep,
        &sid,
        "PostToolUse",
        &format!(
            r#"{{"conversationId":"{root_id}","transcriptPath":"{}","cwd":"{}","toolCall":{{"id":"call-edit-1","name":"edit_file","args":{{"Path":"{}","Target":"    1","Replacement":"    42"}}}}}}"#,
            json_esc(&root_tp),
            json_esc(&ws),
            json_esc(&src_file)
        ),
    );

    let edit = gui.get_edit(&sid).unwrap().expect("edit recorded");
    assert!(edit.before.0.contains("    1") && edit.after.0.contains("    42"), "{edit:?}");
    let (_, patches) = gui.patches(&sid).unwrap();
    assert_eq!(patches.len(), 1);

    agy_hook(
        &dir,
        &ep,
        &sid,
        "PreToolUse",
        &format!(
            r#"{{"conversationId":"{root_id}","transcriptPath":"{}","cwd":"{}","toolCall":{{"id":"call-sub-1","name":"invoke_subagent","args":{{"TypeName":"research","Role":"Codebase Researcher","Model":"flash"}}}}}}"#,
            json_esc(&root_tp),
            json_esc(&ws)
        ),
    );
    let cargo_toml = ws.join("Cargo.toml");
    let child_read_json = format!(
        r#"{{"conversationId":"{child_id}","transcriptPath":"{}","cwd":"{}","modelName":"Gemini Flash","toolCall":{{"id":"child-read-1","name":"read_file","args":{{"Path":"{}"}}}}}}"#,
        json_esc(&child_tp),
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
            r#"{{"conversationId":"{child_id}","transcriptPath":"{}","cwd":"{}","fullyIdle":true}}"#,
            json_esc(&child_tp),
            json_esc(&ws)
        ),
    );

    let claude = gui.claude_state(&sid).unwrap();
    assert!(!claude.files.is_empty(), "edited file listed in sidebar: {claude:?}");
    let sub = claude.workers.iter().find(|w| w.id == child_id).expect("subagent tracked in workers");
    assert!(sub.calls >= 1 && sub.ended_ms.is_some(), "{sub:?}");

    agy_hook(
        &dir,
        &ep,
        &sid,
        "Stop",
        &format!(
            r#"{{"conversationId":"{root_id}","transcriptPath":"{}","cwd":"{}","fullyIdle":true}}"#,
            json_esc(&root_tp),
            json_esc(&ws)
        ),
    );
    let s_after = info(&gui, &sid);
    assert_eq!(s_after.attention, Attention::Wait);
    assert!(!s_after.busy);
    assert_eq!(s_after.turns, 1);
    assert_eq!(s_after.report.as_ref().map(|r| r.status.as_str()), Some("verified"));

    match gui.ask(Query::GetTokens { session: sid.clone() }, T).unwrap() {
        Answer::Tokens { tokens: Some(tok), .. } => {
            assert_eq!(tok.responses, 2);
            assert_eq!((tok.input, tok.cache_read, tok.output), (1600, 9000, 290));
        }
        other => panic!("GetTokens: {other:?}"),
    }
    match gui.ask(Query::GetToolset { session: sid.clone() }, T).unwrap() {
        Answer::Toolset { toolset, .. } => assert!(toolset.skills >= 1, "{toolset:?}"),
        other => panic!("GetToolset: {other:?}"),
    }
    match gui.ask(Query::ListConversations { since: 0 }, T).unwrap() {
        Answer::Conversations { index, .. } => {
            assert!(index.0.contains(root_id) && index.0.contains("Update lib.rs"), "{}", index.0);
        }
        other => panic!("ListConversations: {other:?}"),
    }

    let tok_cli = Command::new(bin()).args(["tokens", root_tp.to_str().unwrap()]).output().unwrap();
    assert!(tok_cli.status.success(), "{tok_cli:?}");
    let tok_txt = String::from_utf8_lossy(&tok_cli.stdout);
    assert!(tok_txt.contains(root_id), "{tok_txt}");

    close_sessions(&gui);
    haetty_testkit::remove_dir_all(&dir);
}

#[test]
fn shell_proxy_for_agy_injects_settings_only_on_interactive_conversations() {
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

    let run = |args: &[&str], tty: bool| -> (i32, Vec<String>) {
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
            c.env("PATH", &path_env)
                .env("HAETTY_PROXY_DIR", &proxy)
                .env("HAETTY_AGY_SETTINGS", &settings)
                .env_remove("HAETTY_AGY_PROXIED");
            let child = c.current_dir(&dir).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
            haetty_testkit::output_within(child, Duration::from_secs(60), &line).status.code().unwrap_or(-1)
        };
        #[cfg(windows)]
        let code = {
            let exe = proxy.join(AGY);
            if !tty {
                Command::new(&exe)
                    .args(args)
                    .env("PATH", &path_env)
                    .env("HAETTY_PROXY_DIR", &proxy)
                    .env("HAETTY_AGY_SETTINGS", &settings)
                    .env_remove("HAETTY_AGY_PROXIED")
                    .current_dir(&dir)
                    .output()
                    .unwrap()
                    .status
                    .code()
                    .unwrap_or(-1)
            } else {
                let spec = haetty_core::CommandSpec::new(&exe)
                    .args(args.iter().copied())
                    .cwd(&dir)
                    .env("PATH", &path_env)
                    .env("HAETTY_PROXY_DIR", &proxy)
                    .env("HAETTY_AGY_SETTINGS", &settings)
                    .env_remove("HAETTY_AGY_PROXIED");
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

    let (code, rec) = run(&["--model", "carbon"], true);
    assert_eq!(code, 7, "{rec:?}");
    let got: Vec<&str> = rec.iter().filter_map(|l| l.strip_prefix("arg=")).collect();
    assert_eq!(got, ["--settings", settings.to_string_lossy().as_ref(), "--model", "carbon"]);
    assert!(rec.iter().any(|l| l == "proxied=1"), "{rec:?}");

    for non_conv in [&["--version"][..], &["models"][..], &["-p", "hi"][..]] {
        let (code, rec) = run(non_conv, true);
        assert_eq!(code, 7, "{non_conv:?}: {rec:?}");
        let got: Vec<&str> = rec.iter().filter_map(|l| l.strip_prefix("arg=")).collect();
        assert_eq!(got, non_conv, "{non_conv:?} must not receive --settings");
    }

    let (code, rec) = run(&["--model", "carbon"], false);
    assert_eq!(code, 7, "{rec:?}");
    let got: Vec<&str> = rec.iter().filter_map(|l| l.strip_prefix("arg=")).collect();
    assert_eq!(got, ["--model", "carbon"], "non-tty run must not receive --settings");

    haetty_testkit::remove_dir_all(&dir);
}
