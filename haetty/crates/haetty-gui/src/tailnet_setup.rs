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

const TASK_NS: &str = "http://schemas.microsoft.com/windows/2004/02/mit/task";

pub struct Machine {
    pub exe: PathBuf,
    pub instance: String,
    pub sid: String,
    pub schtasks: PathBuf,
    pub temp: PathBuf,
    pub backups: PathBuf,
    pub config: PathBuf,
}

pub fn task_name(instance: &str) -> String {
    if instance.is_empty() {
        "haetty-daemon".to_string()
    } else {
        format!("haetty-daemon-{instance}")
    }
}

fn xml_escape(text: &str) -> String {
    text.chars()
        .map(|c| match c {
            '&' => "&amp;".to_string(),
            '<' => "&lt;".to_string(),
            '>' => "&gt;".to_string(),
            '"' => "&quot;".to_string(),
            '\'' => "&apos;".to_string(),
            c => c.to_string(),
        })
        .collect()
}

pub fn task_action(exe: &Path, instance: &str) -> Result<(String, String), String> {
    let exe = exe.to_string_lossy();
    if instance.is_empty() {
        return Ok((exe.into_owned(), "daemon".to_string()));
    }
    if !instance.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
        return Err(format!("the instance name {instance:?} has characters a task cannot carry"));
    }
    if exe.chars().any(|c| matches!(c, '%' | '"' | '^' | '!' | '&' | '|' | '<' | '>')) {
        return Err("this haetty's path has a character that cmd.exe would read (% \" ^ ! & | < >)".to_string());
    }
    Ok(("cmd.exe".to_string(), format!("/d /s /c \"set HAETTY_INSTANCE={instance}&& \"{exe}\" daemon\"")))
}

pub fn task_xml(exe: &Path, instance: &str, sid: &str) -> Result<String, String> {
    if sid.is_empty() || !sid.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
        return Err("this user's SID is not what a task can name".to_string());
    }
    let (command, arguments) = task_action(exe, instance)?;
    let which = if instance.is_empty() { String::new() } else { format!(" ({instance} instance)") };
    let sid = xml_escape(sid);
    Ok(format!(
        "<?xml version=\"1.0\" encoding=\"UTF-16\"?>\n<Task version=\"1.2\" xmlns=\"{TASK_NS}\">\n  <RegistrationInfo>\n    <Description>haetty daemon{which}: sessions, and the tailnet listener when tailnet-listen is set</Description>\n  </RegistrationInfo>\n  <Triggers>\n    <LogonTrigger>\n      <Enabled>true</Enabled>\n      <UserId>{sid}</UserId>\n    </LogonTrigger>\n  </Triggers>\n  <Principals>\n    <Principal id=\"Author\">\n      <UserId>{sid}</UserId>\n      <LogonType>InteractiveToken</LogonType>\n      <RunLevel>LeastPrivilege</RunLevel>\n    </Principal>\n  </Principals>\n  <Settings>\n    <MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy>\n    <DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>\n    <StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>\n    <AllowHardTerminate>true</AllowHardTerminate>\n    <StartWhenAvailable>true</StartWhenAvailable>\n    <AllowStartOnDemand>true</AllowStartOnDemand>\n    <Enabled>true</Enabled>\n    <Hidden>false</Hidden>\n    <ExecutionTimeLimit>PT0S</ExecutionTimeLimit>\n    <Priority>7</Priority>\n    <RestartOnFailure>\n      <Interval>PT1M</Interval>\n      <Count>3</Count>\n    </RestartOnFailure>\n  </Settings>\n  <Actions Context=\"Author\">\n    <Exec>\n      <Command>{}</Command>\n      <Arguments>{}</Arguments>\n    </Exec>\n  </Actions>\n</Task>\n",
        xml_escape(&command),
        xml_escape(&arguments)
    ))
}

pub fn utf16_file(text: &str) -> Vec<u8> {
    let mut bytes = vec![0xFF, 0xFE];
    for unit in text.replace("\r\n", "\n").replace('\n', "\r\n").encode_utf16() {
        bytes.extend_from_slice(&unit.to_le_bytes());
    }
    bytes
}

pub fn create_args(name: &str, xml: &Path) -> Vec<String> {
    ["/Create", "/TN", name, "/XML", &xml.to_string_lossy(), "/F"].map(str::to_string).to_vec()
}

pub fn run_args(name: &str) -> Vec<String> {
    ["/Run", "/TN", name].map(str::to_string).to_vec()
}

pub fn delete_args(name: &str) -> Vec<String> {
    ["/Delete", "/TN", name, "/F"].map(str::to_string).to_vec()
}

pub fn query_args(name: &str) -> Vec<String> {
    ["/Query", "/TN", name, "/XML"].map(str::to_string).to_vec()
}

fn shown(args: &[String]) -> String {
    let words: Vec<String> =
        args.iter().map(|a| if a.contains(' ') { format!("\"{a}\"") } else { a.clone() }).collect();
    format!("schtasks {}", words.join(" "))
}

pub fn task_plan_text(name: &str, xml_path: &Path, xml: &str, existing: Option<&Path>) -> String {
    let replaces = match existing {
        None => String::new(),
        Some(backup) => format!(
            "  (a task of this name is there; it is replaced, and its present definition is kept in {})\n",
            backup.display()
        ),
    };
    let body: String = xml.lines().map(|l| format!("    {l}\n")).collect();
    format!(
        "haetty remote tailnet-setup\n  creates: Task Scheduler task \"{name}\", at this user's logon\n  imports: {}\n{replaces}{body}  runs:    {}\n           {}\n  No elevation; your haetty config changes only if you answer the device question after this, on its own Enter.\n",
        xml_path.display(),
        shown(&create_args(name, xml_path)),
        shown(&run_args(name))
    )
}

pub fn task_removal_text(name: &str) -> String {
    format!(
        "haetty remote tailnet-setup --uninstall\n  removes: Task Scheduler task \"{name}\"\n  runs:    {}\n  No elevation. A daemon that runs now is not stopped; nothing in your haetty config is changed.\n",
        shown(&delete_args(name))
    )
}

pub fn task_machine_steps(config: &Path) -> String {
    format!(
        "Steps that are yours (haetty runs none of them):\n  1. Add to {}:\n       tailnet-listen = on\n       tailnet-allow: the device question below writes it, or `haetty tailnet allow NAME` later (empty accepts nobody)\n  2. The daemon must run as the Windows user who uses Tailscale here: Tailscale refuses another Windows user's\n     program on its pipe, and then the listener says why in `haetty status`. It starts at this user's logon, so\n     there is none before you sign in.\n  3. The first time it listens on the Tailscale address, Windows Defender Firewall may ask about haetty.exe: allow\n     it for the network Tailscale uses. haetty never changes the firewall.\n  4. `haetty status` shows whether it listens and why not.\n",
        config.display()
    )
}

fn run_schtasks(m: &Machine, args: &[String], out: &mut dyn Write, quiet: bool) -> Option<String> {
    let line = shown(args);
    let mut c = Command::new(&m.schtasks);
    c.args(args).stdin(std::process::Stdio::null());
    crate::hosts::without_console_window(&mut c);
    match c.output() {
        Ok(o) if o.status.success() => {
            if !quiet {
                let _ = writeln!(out, "  ran: {line}");
            }
            Some(String::from_utf8_lossy(&o.stdout).into_owned())
        }
        Ok(o) => {
            if !quiet {
                let _ = writeln!(out, "  failed: {line} ({})", o.status);
                let err = String::from_utf8_lossy(&o.stderr);
                if let Some(last) = err.lines().rfind(|l| !l.trim().is_empty()) {
                    let _ = writeln!(out, "    {}", last.trim());
                }
            }
            None
        }
        Err(e) => {
            let _ = writeln!(out, "  failed: {line} ({e})");
            None
        }
    }
}

pub fn run_task(
    input: &mut dyn BufRead,
    out: &mut dyn Write,
    uninstall: bool,
    m: &Machine,
    status: &dyn Fn() -> Option<String>,
) -> i32 {
    let name = task_name(&m.instance);
    let present = run_schtasks(m, &query_args(&name), out, true);
    if uninstall {
        if present.is_none() {
            let _ =
                writeln!(out, "haetty remote tailnet-setup --uninstall: there is no task \"{name}\"; nothing to do");
            return 0;
        }
        let _ = write!(out, "{}", task_removal_text(&name));
        let _ = write!(out, "Enter does the above; anything else cancels: ");
        let _ = out.flush();
        let mut line = String::new();
        let n = input.read_line(&mut line).unwrap_or(0);
        if !crate::remote_install::is_enter(&line, n) {
            let _ = writeln!(out, "\ncancelled; nothing was removed or run");
            return 1;
        }
        return if run_schtasks(m, &delete_args(&name), out, false).is_some() {
            let _ = writeln!(out, "done.");
            0
        } else {
            1
        };
    }
    let xml = match task_xml(&m.exe, &m.instance, &m.sid) {
        Ok(x) => x,
        Err(e) => {
            let _ = writeln!(out, "haetty remote tailnet-setup: {e}");
            return 1;
        }
    };
    let xml_path = m.temp.join(format!("haetty-{name}-{}.xml", std::process::id()));
    let backup = m.backups.join(format!("{name}.task.bak.xml"));
    let _ = write!(out, "{}", task_plan_text(&name, &xml_path, &xml, present.as_ref().map(|_| backup.as_path())));
    let _ = writeln!(out, "{}", task_machine_steps(&m.config));
    let _ = write!(out, "Enter does the above; anything else cancels: ");
    let _ = out.flush();
    let mut line = String::new();
    let n = input.read_line(&mut line).unwrap_or(0);
    if !crate::remote_install::is_enter(&line, n) {
        let _ = writeln!(out, "\ncancelled; nothing was written or run");
        return 1;
    }
    if let Some(old) = &present {
        let kept = std::fs::create_dir_all(&m.backups).and_then(|_| std::fs::write(&backup, old));
        if let Err(e) = kept {
            let _ = writeln!(out, "failed: {}: {e}", backup.display());
            return 1;
        }
        let _ = writeln!(out, "  kept the old definition in {}", backup.display());
    }
    let written = std::fs::create_dir_all(&m.temp).and_then(|_| {
        let mut f = std::fs::OpenOptions::new().write(true).create_new(true).open(&xml_path)?;
        f.write_all(&utf16_file(&xml))
    });
    if let Err(e) = written {
        let _ = writeln!(out, "failed: {}: {e}", xml_path.display());
        return 1;
    }
    let created = run_schtasks(m, &create_args(&name, &xml_path), out, false).is_some();
    let _ = std::fs::remove_file(&xml_path);
    if !created || run_schtasks(m, &run_args(&name), out, false).is_none() {
        return 1;
    }
    let code = device_step(input, out, &m.config, status);
    let _ = writeln!(out, "done. The steps above that are yours are still to do.");
    code
}

fn current_sid() -> Result<String, String> {
    #[cfg(windows)]
    {
        haetty_proto::transport::current_user_sid().map_err(|e| format!("this user's SID: {e}"))
    }
    #[cfg(not(windows))]
    {
        Err("this user's SID is read on Windows only".to_string())
    }
}

fn schtasks_program() -> PathBuf {
    let test = std::env::var_os("HAETTY_TEST_TMP")
        .and_then(|_| std::env::var_os("HAETTY_TEST_SCHTASKS"))
        .filter(|p| !p.is_empty());
    if let Some(p) = test {
        return PathBuf::from(p);
    }
    std::env::var_os("SystemRoot")
        .filter(|r| !r.is_empty())
        .map_or_else(|| PathBuf::from("schtasks.exe"), |r| PathBuf::from(r).join("System32").join("schtasks.exe"))
}

fn machine() -> Result<Machine, String> {
    Ok(Machine {
        exe: haetty_proto::product::exe_path(),
        instance: haetty_proto::product::instance(),
        sid: current_sid()?,
        schtasks: schtasks_program(),
        temp: std::env::temp_dir(),
        backups: haetty_proto::paths::state_dir(),
        config: crate::config::file_path(),
    })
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

pub fn run(input: &mut dyn BufRead, out: &mut dyn Write, uninstall: bool) -> i32 {
    if cfg!(windows) {
        return match machine() {
            Ok(m) => run_task(input, out, uninstall, &m, &crate::tsfind::read_status),
            Err(e) => {
                let _ = writeln!(out, "haetty remote tailnet-setup: {e}");
                1
            }
        };
    }
    if uninstall {
        let name = unit_name(&haetty_proto::product::instance());
        let _ = writeln!(
            out,
            "haetty remote tailnet-setup --uninstall: only on Windows; here: systemctl --user disable --now {name}, then delete {name} under ~/.config/systemd/user/"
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

    const SID: &str = "S-1-5-21-111-222-333-1001";

    #[test]
    fn the_task_starts_this_haetty_s_daemon_at_this_user_s_logon_without_elevation() {
        let x = task_xml(Path::new(r"C:\Users\u\AppData\Local\haetty\haetty.exe"), "", SID).unwrap();
        assert!(x.starts_with("<?xml version=\"1.0\" encoding=\"UTF-16\"?>\n<Task version=\"1.2\" xmlns=\""), "{x}");
        assert!(x.contains(
            "<LogonTrigger>\n      <Enabled>true</Enabled>\n      <UserId>S-1-5-21-111-222-333-1001</UserId>"
        ));
        assert!(
            x.contains("<RunLevel>LeastPrivilege</RunLevel>") && x.contains("<LogonType>InteractiveToken</LogonType>")
        );
        assert!(!x.contains("HighestAvailable") && !x.contains("S4U") && !x.contains("<Password>"));
        assert!(x.contains("<Command>C:\\Users\\u\\AppData\\Local\\haetty\\haetty.exe</Command>"), "{x}");
        assert!(x.contains("<Arguments>daemon</Arguments>") && !x.contains("HAETTY_INSTANCE"), "{x}");
        assert!(x.contains("<MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy>"));
        assert!(x.contains("<ExecutionTimeLimit>PT0S</ExecutionTimeLimit>") && x.contains("<Count>3</Count>"));
        assert!(x.contains("<DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>"));
        assert_eq!(x.matches('<').count(), x.matches('>').count());
        for tag in ["Task", "Triggers", "Principals", "Settings", "Actions", "Exec", "RestartOnFailure"] {
            let opened = x.matches(&format!("<{tag}>")).count() + x.matches(&format!("<{tag} ")).count();
            assert_eq!(opened, x.matches(&format!("</{tag}>")).count(), "{tag}");
        }
        assert_eq!(task_name(""), "haetty-daemon");
        assert_eq!(task_name("dev"), "haetty-daemon-dev");
    }

    #[test]
    fn an_instance_is_set_through_cmd_exe_and_a_path_cmd_would_read_is_refused() {
        let exe = Path::new(r"C:\Program Files\haetty\haetty.exe");
        let (command, args) = task_action(exe, "dev").unwrap();
        assert_eq!(command, "cmd.exe");
        assert_eq!(args, "/d /s /c \"set HAETTY_INSTANCE=dev&& \"C:\\Program Files\\haetty\\haetty.exe\" daemon\"");
        let x = task_xml(exe, "dev", SID).unwrap();
        assert!(
            x.contains("&amp;&amp; &quot;C:\\Program Files\\haetty\\haetty.exe&quot; daemon&quot;</Arguments>"),
            "{x}"
        );
        assert!(x.contains("haetty daemon (dev instance)"));
        for bad in [r"C:\50%\haetty.exe", r"C:\a&b\haetty.exe", r"C:\a^b\haetty.exe", "C:\\a\"b\\haetty.exe"] {
            assert!(task_action(Path::new(bad), "dev").is_err(), "{bad}");
            assert!(task_action(Path::new(bad), "").is_ok(), "{bad}: without an instance cmd.exe is not used");
        }
        assert!(task_action(exe, "a b").is_err() && task_action(exe, "x\"y").is_err());
        assert!(task_xml(exe, "", "").is_err() && task_xml(exe, "", "S-1<x").is_err());
        let amp = task_xml(Path::new(r"C:\a&b\h<x>.exe"), "", SID).unwrap();
        assert!(amp.contains("<Command>C:\\a&amp;b\\h&lt;x&gt;.exe</Command>"), "{amp}");
    }

    #[test]
    fn the_task_file_is_utf_16_with_a_byte_order_mark_and_windows_line_ends() {
        let b = utf16_file("<a>\n한</a>\n");
        assert_eq!(&b[..2], [0xFF, 0xFE]);
        let units: Vec<u16> = b[2..].chunks(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
        assert_eq!(String::from_utf16(&units).unwrap(), "<a>\r\n한</a>\r\n");
    }

    #[test]
    fn the_schtasks_command_lines_are_the_four_the_plan_names() {
        let xml = Path::new(r"C:\Users\a b\t.xml");
        assert_eq!(
            create_args("haetty-daemon", xml),
            ["/Create", "/TN", "haetty-daemon", "/XML", r"C:\Users\a b\t.xml", "/F"]
        );
        assert_eq!(run_args("n"), ["/Run", "/TN", "n"]);
        assert_eq!(delete_args("n"), ["/Delete", "/TN", "n", "/F"]);
        assert_eq!(query_args("n"), ["/Query", "/TN", "n", "/XML"]);
        let plan = task_plan_text("haetty-daemon", xml, "<Task>\n</Task>\n", None);
        assert!(plan.contains("schtasks /Create /TN haetty-daemon /XML \"C:\\Users\\a b\\t.xml\" /F"), "{plan}");
        assert!(plan.contains("schtasks /Run /TN haetty-daemon") && plan.contains("No elevation"), "{plan}");
        assert!(!plan.contains("replaced"));
        assert!(task_plan_text("n", xml, "x", Some(Path::new(r"C:\s\n.task.bak.xml"))).contains("is replaced"));
        assert!(
            task_removal_text("n").contains("schtasks /Delete /TN n /F")
                && task_removal_text("n").contains("not stopped")
        );
        let steps = task_machine_steps(Path::new(r"C:\c\config"));
        assert!(steps.contains("tailnet-listen = on"));
        assert!(steps.contains("Windows user who uses Tailscale") && steps.contains("Firewall"), "{steps}");
        assert!(!plan.contains("netsh") && !steps.contains("netsh "));
    }

    #[cfg(unix)]
    fn machine_in(dir: &Path, exit: &str, instance: &str) -> Machine {
        let fake = dir.join("fakebin").join("schtasks");
        let log = dir.join("schtasks.log");
        let body = format!(
            "#!/bin/sh\necho \"$@\" >> '{}'\ncase \"$1\" in /Query) {} ;; esac\nexit {exit}\n",
            log.display(),
            if dir.join("present").exists() { "echo '<Task>old</Task>'; exit 0" } else { "exit 1" }
        );
        std::fs::create_dir_all(fake.parent().unwrap()).unwrap();
        haetty_testkit::executable_script(&fake, body);
        Machine {
            exe: PathBuf::from(r"C:\h\haetty.exe"),
            instance: instance.to_string(),
            sid: SID.to_string(),
            schtasks: fake,
            temp: dir.join("temp"),
            backups: dir.join("state"),
            config: dir.join("config"),
        }
    }

    #[cfg(unix)]
    fn asked(dir: &Path) -> Vec<String> {
        std::fs::read_to_string(dir.join("schtasks.log"))
            .map(|t| t.lines().map(str::to_string).collect())
            .unwrap_or_default()
    }

    #[cfg(unix)]
    fn go(m: &Machine, input: &str, uninstall: bool) -> (i32, String) {
        let mut out = vec![];
        let status = || Some(STATUS.to_string());
        let code = run_task(&mut std::io::Cursor::new(input.as_bytes().to_vec()), &mut out, uninstall, m, &status);
        (code, String::from_utf8_lossy(&out).into_owned())
    }

    #[cfg(unix)]
    #[test]
    fn without_a_bare_enter_the_task_flow_writes_and_runs_nothing_but_the_query() {
        let dir = haetty_testkit::run_dir("tsetup-task-cancel");
        let m = machine_in(&dir, "0", "");
        for input in ["", "y\n", " \n"] {
            let (code, out) = go(&m, input, false);
            assert_eq!(code, 1, "{out}");
            assert!(out.contains("cancelled; nothing was written or run") && out.contains("schtasks /Create"), "{out}");
            assert!(asked(&dir).iter().all(|l| l.starts_with("/Query")), "{:?}", asked(&dir));
            assert!(!m.temp.exists() && !m.backups.exists());
        }
        let (code, _) = go(&m, "x\n", true);
        assert_eq!(code, 0, "no task: nothing to remove");
        haetty_testkit::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[test]
    fn enter_imports_the_utf_16_file_runs_the_task_removes_the_file_and_keeps_an_old_definition() {
        let dir = haetty_testkit::run_dir("tsetup-task-enter");
        std::fs::write(dir.join("present"), "").unwrap();
        let m = machine_in(&dir, "0", "dev");
        let (code, out) = go(&m, "\n", false);
        assert_eq!(code, 0, "{out}");
        let calls = asked(&dir);
        assert_eq!(calls.len(), 3, "{calls:?}");
        assert_eq!(calls[0], "/Query /TN haetty-daemon-dev /XML");
        assert!(calls[1].starts_with("/Create /TN haetty-daemon-dev /XML ") && calls[1].ends_with(" /F"), "{calls:?}");
        assert_eq!(calls[2], "/Run /TN haetty-daemon-dev");
        assert!(std::fs::read_dir(&m.temp).unwrap().next().is_none(), "the imported file is removed");
        assert_eq!(
            std::fs::read_to_string(m.backups.join("haetty-daemon-dev.task.bak.xml")).unwrap(),
            "<Task>old</Task>\n"
        );
        assert!(out.contains("is replaced") && out.contains("cmd.exe"), "{out}");
        assert!(out.contains("skipped; no device was allowed") && !m.config.exists(), "{out}");
        haetty_testkit::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[test]
    fn after_the_task_the_device_question_writes_the_pinned_line_on_its_own_enter() {
        let dir = haetty_testkit::run_dir("tsetup-task-device");
        let m = machine_in(&dir, "0", "");
        let (code, out) = go(&m, "\nPauli\nview\n\n", false);
        assert_eq!(code, 0, "{out}");
        assert_eq!(std::fs::read_to_string(&m.config).unwrap(), "tailnet-allow = pauli=nPauli1CNTRL/view\n");
        haetty_testkit::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[test]
    fn a_schtasks_that_fails_is_reported_and_the_run_is_not_attempted() {
        let dir = haetty_testkit::run_dir("tsetup-task-fail");
        let m = machine_in(&dir, "1", "");
        let (code, out) = go(&m, "\n", false);
        assert_eq!(code, 1, "{out}");
        assert!(out.contains("failed: schtasks /Create /TN haetty-daemon /XML "), "{out}");
        assert!(asked(&dir).iter().all(|l| !l.starts_with("/Run")), "{:?}", asked(&dir));
        assert!(std::fs::read_dir(&m.temp).unwrap().next().is_none(), "the file is removed after a failure too");
        haetty_testkit::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[test]
    fn uninstall_asks_first_deletes_only_the_task_and_stops_nothing() {
        let dir = haetty_testkit::run_dir("tsetup-task-uninstall");
        std::fs::write(dir.join("present"), "").unwrap();
        let m = machine_in(&dir, "0", "");
        let (code, out) = go(&m, "n\n", true);
        assert_eq!(code, 1, "{out}");
        assert!(out.contains("cancelled; nothing was removed or run"), "{out}");
        assert!(asked(&dir).iter().all(|l| l.starts_with("/Query")));
        let (code, out) = go(&m, "\n", true);
        assert_eq!(code, 0, "{out}");
        assert_eq!(asked(&dir).last().unwrap(), "/Delete /TN haetty-daemon /F");
        assert!(asked(&dir)
            .iter()
            .all(|l| !l.starts_with("/End") && !l.starts_with("/Create") && !l.starts_with("/Run")));
        haetty_testkit::remove_dir_all(&dir);
    }
}
