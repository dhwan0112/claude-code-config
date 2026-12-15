fn src(f: &str) -> String {
    std::fs::read_to_string(format!("{}/src/{f}", env!("CARGO_MANIFEST_DIR"))).unwrap()
}

fn callers(text: &str, callee: &str) -> Vec<String> {
    let mut out = vec![];
    let mut current = String::new();
    for line in text.lines() {
        let t = line.trim_start();
        if let Some(rest) =
            t.strip_prefix("fn ").or_else(|| t.strip_prefix("pub fn ")).or_else(|| t.strip_prefix("pub(super) fn "))
        {
            current = rest.split(['(', '<']).next().unwrap_or("").to_string();
        }
        if line.contains(&format!("{callee}("))
            && !t.starts_with("fn ")
            && !t.starts_with("pub")
            && !t.starts_with("//")
        {
            out.push(current.clone());
        }
    }
    out.sort();
    out.dedup();
    out
}

#[test]
fn update_actions_are_reached_only_from_the_persons_input() {
    let glue = src("app_settings.rs");
    let app = src("app.rs");
    let all = format!("{glue}\n{app}");
    for (f, want) in [
        ("self.updater.install", vec!["update_effect"]),
        ("haetty_update::layout::rollback_single", vec!["update_effect"]),
        ("self.update_effect", vec!["settings_effect"]),
        ("self.settings_effect", vec!["settings_click", "settings_key"]),
    ] {
        assert_eq!(callers(&all, f), want, "{f}");
    }
    for f in ["settings_key", "settings_click", "settings_text"] {
        let c = callers(&app, &format!("win.{f}"))
            .into_iter()
            .chain(callers(&app, &format!("self.{f}")))
            .collect::<Vec<_>>();
        assert!(c.iter().all(|c| matches!(c.as_str(), "window_event" | "keyboard" | "ime")), "{f} from {c:?}");
    }
    assert!(glue.matches("self.restart_req = Some").count() == 2 && app.matches("restart_req = Some").count() == 0);
    let wire = std::fs::read_to_string(format!("{}/../haetty-proto/src/wire.rs", env!("CARGO_MANIFEST_DIR"))).unwrap();
    let i = wire.find("pub enum ClientMsg").unwrap();
    let block = &wire[i..i + wire[i..].find("\n}").unwrap()];
    for bad in ["Update", "Install", "Rollback", "RollBack", "Restart"] {
        assert!(!block.contains(&format!("    {bad}")), "the protocol has no {bad} message");
    }
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_haetty")).args(["update", "--apply"]).output().unwrap();
    let text = String::from_utf8_lossy(&out.stdout).to_string() + &String::from_utf8_lossy(&out.stderr);
    assert!(!out.status.success() && text.contains("only from the settings panel"), "{text}");
}
