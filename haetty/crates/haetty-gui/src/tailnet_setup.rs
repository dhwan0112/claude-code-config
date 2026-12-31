use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};
use std::process::Command;

pub fn unit_name(instance: &str) -> String {
    if instance.is_empty() {
        "haetty-daemon.service".to_string()
    } else {
        format!("haetty-daemon-{instance}.service")
    }
}

pub fn unit_dir(home: &Path, xdg_config: Option<&Path>) -> PathBuf {
    xdg_config.map_or_else(|| home.join(".config"), Path::to_path_buf).join("systemd").join("user")
}

fn quoted(word: &str) -> String {
    let escaped: String = word
        .chars()
        .map(|c| match c {
            '"' => "\\\"".to_string(),
            '\\' => "\\\\".to_string(),
            '%' => "%%".to_string(),
            '$' => "$$".to_string(),
            c => c.to_string(),
        })
        .collect();
    format!("\"{escaped}\"")
}

pub fn unit_text(exe: &Path, instance: &str) -> String {
    let which = if instance.is_empty() { String::new() } else { format!(" ({instance} instance)") };
    let env = if instance.is_empty() { String::new() } else { format!("Environment=HAETTY_INSTANCE={instance}\n") };
    format!(
        "[Unit]\nDescription=haetty daemon{which}: sessions, and the tailnet listener when tailnet-listen is set\nAfter=network-online.target\n\n[Service]\nType=simple\nExecStart={} daemon\n{env}Environment=PATH=%h/.local/bin:/usr/local/bin:/usr/bin:/bin\nRestart=on-failure\nRestartSec=5\n\n[Install]\nWantedBy=default.target\n",
        quoted(&exe.to_string_lossy())
    )
}

pub fn plan_text(unit: &Path, name: &str, text: &str, existing: Option<&str>) -> String {
    let replaces = match existing {
        None => String::new(),
        Some(old) if old == text => "  (the file is there already, the same)\n".to_string(),
        Some(_) => "  (it replaces the file there; the old one is kept as the same name with .bak)\n".to_string(),
    };
    let body: String = text.lines().map(|l| format!("    {l}\n")).collect();
    format!(
        "haetty remote tailnet-setup\n  writes:  {}\n{replaces}{body}  runs:    systemctl --user daemon-reload\n           systemctl --user enable --now {name}\n  No sudo; your haetty config changes only if you answer the device question after this, on its own Enter.\n",
        unit.display()
    )
}

pub fn machine_steps(config: &Path) -> String {
    format!(
        "Steps that are yours (haetty runs none of them):\n  1. Add to {}:\n       tailnet-listen = on\n       tailnet-allow: the device question below writes it, or `haetty tailnet allow NAME` later (empty accepts nobody)\n  2. So the daemon starts at boot without a login session: loginctl enable-linger $USER\n  3. `haetty status` shows whether it listens and why not.\n",
        config.display()
    )
}

fn run_systemctl(args: &[&str], out: &mut dyn Write) -> bool {
    let shown = format!("systemctl --user {}", args.join(" "));
    match Command::new("systemctl").arg("--user").args(args).output() {
        Ok(o) if o.status.success() => {
            let _ = writeln!(out, "  ran: {shown}");
            true
        }
        Ok(o) => {
            let _ = writeln!(out, "  failed: {shown} ({})", o.status);
            let err = String::from_utf8_lossy(&o.stderr);
            if let Some(last) = err.lines().rfind(|l| !l.trim().is_empty()) {
                let _ = writeln!(out, "    {}", last.trim());
            }
            false
        }
        Err(e) => {
            let _ = writeln!(out, "  failed: {shown} ({e})");
            false
        }
    }
}

pub fn device_step(
    input: &mut dyn BufRead,
    out: &mut dyn Write,
    config: &Path,
    status: &dyn Fn() -> Option<String>,
) -> i32 {
    let _ = write!(out, "Which device may connect? Its name as Tailscale shows it (empty skips this step): ");
    let _ = out.flush();
    let mut line = String::new();
    let n = input.read_line(&mut line).unwrap_or(0);
    let word = line.trim();
    if n == 0 || word.is_empty() {
        let _ = writeln!(out, "\nskipped; no device was allowed (`haetty tailnet allow NAME` does it later)");
        return 0;
    }
    let name = match crate::tailnetcli::node_name(word) {
        Ok(name) => name,
        Err(e) => {
            let _ = writeln!(out, "haetty remote tailnet-setup: {e}");
            return 1;
        }
    };
    let _ = write!(out, "What may {name} do? input: type, answer, open and close sessions (Enter); view: watch only: ");
    let _ = out.flush();
    let mut right = String::new();
    let _ = input.read_line(&mut right);
    let flag = match right.trim() {
        "" | "input" | "i" => "--input",
        "view" | "v" => "--view",
        other => {
            let _ =
                writeln!(out, "haetty remote tailnet-setup: {other:?} is neither input nor view; nothing was written");
            return 1;
        }
    };
    crate::tailnetcli::run_with(&["allow".to_string(), name, flag.to_string()], input, out, config, status)
}

pub const SUPPORTED: bool = !cfg!(windows);

pub fn run(input: &mut dyn BufRead, out: &mut dyn Write) -> i32 {
    if !SUPPORTED {
        let _ = writeln!(
            out,
            "haetty remote tailnet-setup: not on Windows yet (a Task Scheduler entry at logon is to come)"
        );
        return 2;
    }
    let Some(home) = std::env::var_os("HOME").filter(|h| !h.is_empty()).map(PathBuf::from) else {
        let _ = writeln!(out, "haetty remote tailnet-setup: HOME is not set");
        return 1;
    };
    let exe = match std::env::current_exe() {
        Ok(e) => e,
        Err(e) => {
            let _ = writeln!(out, "haetty remote tailnet-setup: this haetty's path: {e}");
            return 1;
        }
    };
    let instance = haetty_proto::product::instance();
    let xdg = std::env::var_os("XDG_CONFIG_HOME").filter(|v| !v.is_empty()).map(PathBuf::from);
    let name = unit_name(&instance);
    let unit = unit_dir(&home, xdg.as_deref()).join(&name);
    let text = unit_text(&exe, &instance);
    let existing = std::fs::read_to_string(&unit).ok();
    let _ = write!(out, "{}", plan_text(&unit, &name, &text, existing.as_deref()));
    let _ = writeln!(out, "{}", machine_steps(&crate::config::file_path()));
    let _ = write!(out, "Enter does the above; anything else cancels: ");
    let _ = out.flush();
    let mut line = String::new();
    let n = input.read_line(&mut line).unwrap_or(0);
    if !crate::remote_install::is_enter(&line, n) {
        let _ = writeln!(out, "\ncancelled; nothing was written or run");
        return 1;
    }
    if existing.as_deref() != Some(text.as_str()) {
        if let Some(old) = &existing {
            let _ = std::fs::write(unit.with_extension("service.bak"), old);
        }
        let written = unit.parent().map_or(Ok(()), std::fs::create_dir_all).and_then(|_| std::fs::write(&unit, &text));
        if let Err(e) = written {
            let _ = writeln!(out, "failed: {}: {e}", unit.display());
            return 1;
        }
        let _ = writeln!(out, "  wrote {}", unit.display());
    }
    if !run_systemctl(&["daemon-reload"], out) || !run_systemctl(&["enable", "--now", &name], out) {
        return 1;
    }
    let code = device_step(input, out, &crate::config::file_path(), &crate::tsfind::read_status);
    let _ = writeln!(out, "done. The steps above that are yours are still to do.");
    code
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_unit_runs_this_haetty_s_daemon_and_names_its_instance() {
        let t = unit_text(Path::new("/home/u/.local/bin/haetty"), "");
        assert!(t.contains("ExecStart=\"/home/u/.local/bin/haetty\" daemon\n"), "{t}");
        assert!(t.contains("WantedBy=default.target") && t.contains("PATH=%h/.local/bin:"), "{t}");
        assert!(!t.contains("HAETTY_INSTANCE"));
        assert_eq!(unit_name(""), "haetty-daemon.service");
        let d = unit_text(Path::new("/x/haetty"), "dev");
        assert!(d.contains("Environment=HAETTY_INSTANCE=dev\n"), "{d}");
        assert_eq!(unit_name("dev"), "haetty-daemon-dev.service");
    }

    #[test]
    fn a_path_with_a_space_a_quote_or_a_percent_is_quoted_for_systemd() {
        assert_eq!(quoted("/a b/c\"d%e$f"), "\"/a b/c\\\"d%%e$$f\"");
    }

    #[test]
    fn the_unit_folder_follows_the_config_home() {
        assert_eq!(unit_dir(Path::new("/h"), None), Path::new("/h/.config/systemd/user"));
        assert_eq!(unit_dir(Path::new("/h"), Some(Path::new("/c"))), Path::new("/c/systemd/user"));
    }

    #[test]
    fn the_plan_says_what_is_written_run_and_left_to_the_person() {
        let text = unit_text(Path::new("/x/haetty"), "");
        let plan = plan_text(Path::new("/h/u.service"), "haetty-daemon.service", &text, None);
        assert!(
            plan.contains("writes:  /h/u.service")
                && plan.contains("systemctl --user enable --now haetty-daemon.service")
        );
        assert!(!plan.contains("loginctl"), "the machine steps are separate");
        assert!(machine_steps(Path::new("/h/c")).contains("loginctl enable-linger $USER"));
        assert!(plan.contains("config changes only if you answer the device question"), "{plan}");
        assert!(!machine_steps(Path::new("/h/c")).contains("NODE-NAME"), "the device question writes the allow line");
        assert!(plan_text(Path::new("/h/u"), "n", &text, Some("old")).contains(".bak"));
    }

    const STATUS: &str = r#"{"Peer":{"k":{"ID":"nPauli1CNTRL","HostName":"Pauli","DNSName":"pauli.tail1.ts.net."}}}"#;

    fn step(input: &str, config: &Path, status: Option<&str>) -> (i32, String) {
        let mut out = Vec::new();
        let code = device_step(&mut input.as_bytes(), &mut out, config, &|| status.map(str::to_string));
        (code, String::from_utf8(out).unwrap())
    }

    fn config(name: &str, text: Option<&str>) -> PathBuf {
        let base = std::env::var_os("HAETTY_TEST_TMP").map_or_else(std::env::temp_dir, PathBuf::from);
        let d = base.join(format!("tailnet-setup-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let p = d.join("config");
        if let Some(t) = text {
            std::fs::write(&p, t).unwrap();
        }
        p
    }

    #[test]
    fn an_empty_answer_skips_the_device_step_and_writes_nothing() {
        let p = config("skip", Some("font-size = 11\n"));
        for input in ["\n", "  \n", ""] {
            let (code, shown) = step(input, &p, Some(STATUS));
            assert_eq!(code, 0, "{shown}");
            assert!(shown.contains("skipped"), "{shown}");
            assert_eq!(std::fs::read_to_string(&p).unwrap(), "font-size = 11\n");
        }
    }

    #[test]
    fn without_a_bare_enter_the_device_is_not_written() {
        let p = config("refuse", Some("font-size = 11\n"));
        for input in ["pauli\n\n", "pauli\n\ny\n", "pauli\n\n n\n"] {
            let (code, shown) = step(input, &p, Some(STATUS));
            assert_eq!(code, 1, "{input:?} {shown}");
            assert!(shown.contains("pauli=nPauli1CNTRL") && shown.contains("cancelled"), "{shown}");
            assert_eq!(std::fs::read_to_string(&p).unwrap(), "font-size = 11\n");
        }
    }

    #[test]
    fn the_pinned_line_is_shown_and_written_on_a_bare_enter() {
        let p = config("pinned", Some("tailnet-allow = dirac\nfont-size = 11\n"));
        let (code, shown) = step("Pauli\n\n\n", &p, Some(STATUS));
        assert_eq!(code, 0, "{shown}");
        assert!(shown.contains("writes:  tailnet-allow = dirac, pauli=nPauli1CNTRL"), "{shown}");
        assert!(!shown.contains("NOT pinned"), "{shown}");
        assert_eq!(std::fs::read_to_string(&p).unwrap(), "tailnet-allow = dirac, pauli=nPauli1CNTRL\nfont-size = 11\n");
    }

    #[test]
    fn an_unknown_device_gets_the_unpinned_warning_and_is_written_bare_on_enter() {
        let p = config("unpinned", None);
        let (code, shown) = step("phone\n\n\n", &p, None);
        assert_eq!(code, 0, "{shown}");
        assert!(shown.contains("NOT pinned"), "{shown}");
        assert_eq!(std::fs::read_to_string(&p).unwrap(), "tailnet-allow = phone\n");
    }

    #[test]
    fn a_word_that_is_not_one_node_name_is_refused_before_anything_is_written() {
        let p = config("bad", None);
        let (code, shown) = step("a,b\n\n", &p, None);
        assert_eq!(code, 1, "{shown}");
        assert!(shown.contains("give one node name"), "{shown}");
        assert!(!p.exists());
        let (code, shown) = step("pauli/view\n\n\n", &p, Some(STATUS));
        assert_eq!(code, 1, "{shown}");
        assert!(shown.contains("give one node name"), "{shown}");
        assert!(!p.exists());
    }

    #[test]
    fn the_right_is_input_on_a_bare_enter_and_view_only_when_asked() {
        let p = config("right", None);
        let (code, shown) = step("Pauli\nview\n\n", &p, Some(STATUS));
        assert_eq!(code, 0, "{shown}");
        assert!(shown.contains("input: type, answer, open and close sessions (Enter)"), "{shown}");
        assert_eq!(std::fs::read_to_string(&p).unwrap(), "tailnet-allow = pauli=nPauli1CNTRL/view\n");
        let (code, shown) = step("Pauli\ninput\n\n", &p, Some(STATUS));
        assert_eq!(code, 0, "{shown}");
        assert_eq!(std::fs::read_to_string(&p).unwrap(), "tailnet-allow = pauli=nPauli1CNTRL\n");
        let (code, shown) = step("Pauli\nwrite\n\n", &p, Some(STATUS));
        assert_eq!(code, 1, "{shown}");
        assert!(shown.contains("neither input nor view"), "{shown}");
        assert_eq!(std::fs::read_to_string(&p).unwrap(), "tailnet-allow = pauli=nPauli1CNTRL\n");
    }
}
