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

fn sources(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
    for e in std::fs::read_dir(dir).unwrap() {
        let p = e.unwrap().path();
        if p.is_dir() {
            sources(&p, out);
        } else if p.extension().is_some_and(|x| x == "rs") {
            out.push(p);
        }
    }
}

fn without_test_modules(text: &str) -> Vec<&str> {
    let mut out = vec![];
    let mut lines = text.lines().peekable();
    while let Some(line) = lines.next() {
        let only_for_tests = line == "#[cfg(test)]" || line.starts_with("#[cfg(all(test, ");
        if only_for_tests && lines.peek().is_some_and(|l| l.starts_with("mod ") && l.ends_with(" {")) {
            lines.by_ref().find(|l| *l == "}").expect("the end of a test module");
        } else {
            out.push(line);
        }
    }
    out
}

fn mentions(name: &str) -> Vec<String> {
    let crates = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let mut files = vec![];
    for e in std::fs::read_dir(crates).unwrap() {
        let src = e.unwrap().path().join("src");
        if src.is_dir() {
            sources(&src, &mut files);
        }
    }
    let mut out = vec![];
    for p in files {
        let text = std::fs::read_to_string(&p).unwrap();
        let file = p.strip_prefix(crates).unwrap().to_string_lossy().replace('\\', "/").replace("/src/", "/");
        let mut current = String::new();
        for line in without_test_modules(&text) {
            if let Some((before, rest)) = line.split_once("fn ") {
                let words = ["const", "async", "unsafe", "extern", "\"system\"", "\"C\""];
                if before.split_whitespace().all(|w| w.starts_with("pub") || words.contains(&w)) {
                    current = rest.split(['(', '<']).next().unwrap_or("").to_string();
                }
            }
            let imported = line.trim_start().starts_with("use ") || line.contains("pub use ");
            let name = if imported { name.rsplit("::").next().unwrap() } else { name };
            let used = line.replace(&format!("fn {name}("), "");
            let mut words = used.split(|c: char| !c.is_alphanumeric() && c != '_' && c != ':');
            if words.any(|w| w.strip_suffix(name).is_some_and(|path| path.is_empty() || path.ends_with("::"))) {
                out.push(format!("{file}: {current}"));
            }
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
        ("self.update_effect", vec!["settings_effect"]),
        ("self.settings_effect", vec!["settings_click", "settings_key"]),
    ] {
        assert_eq!(callers(&all, f), want, "{f}");
    }
    for (f, want) in [
        ("back_by_hand", vec!["haetty-gui/app_settings.rs: update_effect"]),
        ("rollback_single", vec!["haetty-gui/updater.rs: roll_back"]),
        ("roll_back", vec!["haetty-gui/updater.rs: back_by_hand", "haetty-gui/updater.rs: back_to"]),
        (
            "back_to",
            vec!["haetty-gui/updater.rs: back_after_a_failed_start", "haetty-gui/updater.rs: back_at_the_start"],
        ),
        ("back_after_a_failed_start", vec!["haetty-gui/updater.rs: restart_after_close"]),
        ("back_at_the_start", vec!["haetty-gui/updater.rs: start_guard"]),
        (
            "layout::activate",
            vec![
                "haetty-gui/updatecli.rs: install_layout",
                "haetty-gui/updater.rs: roll_back",
                "haetty-update/flow.rs: install",
            ],
        ),
    ] {
        assert_eq!(mentions(f), want, "{f}");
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
