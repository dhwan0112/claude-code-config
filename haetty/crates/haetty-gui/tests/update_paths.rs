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

fn mentions(name: &str) -> Vec<String> {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut files = vec![];
    sources(&root, &mut files);
    let mut out = vec![];
    for p in files {
        let text = std::fs::read_to_string(&p).unwrap().replace("\r\n", "\n");
        let end = text.find("\n#[cfg(test)]\nmod tests {").unwrap_or(text.len());
        let file = p.strip_prefix(&root).unwrap().to_string_lossy().replace('\\', "/");
        let mut current = String::new();
        for line in text[..end].lines() {
            if let Some((before, rest)) = line.split_once("fn ") {
                let words = ["const", "async", "unsafe", "extern", "\"system\"", "\"C\""];
                if before.split_whitespace().all(|w| w.starts_with("pub") || words.contains(&w)) {
                    current = rest.split(['(', '<']).next().unwrap_or("").to_string();
                }
            }
            let called = line.replace(&format!("fn {name}("), "");
            if called.split(|c: char| !c.is_alphanumeric() && c != '_').any(|w| w == name) {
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
        ("back_by_hand", vec!["app_settings.rs: update_effect"]),
        ("rollback_single", vec!["updater.rs: roll_back"]),
        ("roll_back", vec!["updater.rs: back_by_hand", "updater.rs: back_to"]),
        ("back_to", vec!["updater.rs: back_after_a_failed_start", "updater.rs: back_at_the_start"]),
        ("back_after_a_failed_start", vec!["updater.rs: restart_after_close"]),
        ("back_at_the_start", vec!["updater.rs: start_guard"]),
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
