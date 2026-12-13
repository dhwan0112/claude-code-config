//! `haetty remote tailnet-setup` (stage TS, decision 33d): a systemd user unit that starts this machine's `haetty
//! daemon` at login, so the tailnet listener (`tailnet-listen`) runs with no window open. It shows what it would do and
//! runs only on a bare Enter, and only what belongs to the person's own user: the unit file under
//! `~/.config/systemd/user/`, `systemctl --user daemon-reload` and `systemctl --user enable --now`. Machine settings
//! such as `loginctl enable-linger` are printed as a step the person runs; haetty never runs them, and it writes
//! nothing into the config file. Windows (a Task Scheduler entry at logon) is not written yet.

use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};
use std::process::Command;

/// The unit's name: one per instance, so a dev instance never touches the stable one's unit.
pub fn unit_name(instance: &str) -> String {
    if instance.is_empty() {
        "haetty-daemon.service".to_string()
    } else {
        format!("haetty-daemon-{instance}.service")
    }
}

/// `~/.config/systemd/user` (`$XDG_CONFIG_HOME/systemd/user` when that is set).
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

/// The unit file's text for the daemon `exe` of `instance`.
pub fn unit_text(exe: &Path, instance: &str) -> String {
    let which = if instance.is_empty() { String::new() } else { format!(" ({instance} instance)") };
    let env = if instance.is_empty() { String::new() } else { format!("Environment=HAETTY_INSTANCE={instance}\n") };
    format!(
        "[Unit]\nDescription=haetty daemon{which}: sessions, and the tailnet listener when tailnet-listen is set\nAfter=network-online.target\n\n[Service]\nType=simple\nExecStart={} daemon\n{env}Environment=PATH=%h/.local/bin:/usr/local/bin:/usr/bin:/bin\nRestart=on-failure\nRestartSec=5\n\n[Install]\nWantedBy=default.target\n",
        quoted(&exe.to_string_lossy())
    )
}

/// What is shown before Enter.
pub fn plan_text(unit: &Path, name: &str, text: &str, existing: Option<&str>) -> String {
    let replaces = match existing {
        None => String::new(),
        Some(old) if old == text => "  (the file is there already, the same)\n".to_string(),
        Some(_) => "  (it replaces the file there; the old one is kept as the same name with .bak)\n".to_string(),
    };
    let body: String = text.lines().map(|l| format!("    {l}\n")).collect();
    format!(
        "haetty remote tailnet-setup\n  writes:  {}\n{replaces}{body}  runs:    systemctl --user daemon-reload\n           systemctl --user enable --now {name}\n  No sudo; nothing in your haetty config is changed.\n",
        unit.display()
    )
}

/// The steps that are the person's own, on each machine; haetty never runs them.
pub fn machine_steps(config: &Path) -> String {
    format!(
        "Steps that are yours (haetty runs none of them):\n  1. Add to {}:\n       tailnet-listen = on\n       tailnet-allow = NODE-NAME ...   (the nodes that may connect; empty accepts nobody)\n  2. So the daemon starts at boot without a login session: loginctl enable-linger $USER\n  3. `haetty status` shows whether it listens and why not.\n",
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

/// Runs the setup against `input` and `out`; returns the exit code.
pub fn run(input: &mut dyn BufRead, out: &mut dyn Write) -> i32 {
    if cfg!(windows) {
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
    let _ = writeln!(out, "done. The steps above that are yours are still to do.");
    0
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
        assert!(plan_text(Path::new("/h/u"), "n", &text, Some("old")).contains(".bak"));
    }
}
