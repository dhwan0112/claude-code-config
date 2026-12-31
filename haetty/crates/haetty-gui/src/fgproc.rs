#[cfg(any(target_os = "linux", test))]
use std::path::Path;

#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ClaudeKind {
    Integrated,
    Bare(String),
    Outside,
}

#[cfg(any(target_os = "linux", test))]
pub fn tpgid(stat: &str) -> Option<i32> {
    let rest = &stat[stat.rfind(')')? + 1..];
    rest.split_whitespace().nth(5)?.parse().ok()
}

#[cfg(any(target_os = "linux", test))]
fn claude_args(cmdline: &[u8]) -> Option<Vec<String>> {
    let mut words =
        cmdline.split(|b| *b == 0).filter(|w| !w.is_empty()).map(|w| String::from_utf8_lossy(w).into_owned());
    let base = |w: &str| w.rsplit(['/', '\\']).next().unwrap_or(w).to_ascii_lowercase();
    let first = words.next()?;
    if matches!(base(&first).as_str(), "claude" | "claude.exe") {
        return Some(words.collect());
    }
    if base(&first).starts_with("node") && words.next().is_some_and(|w| w.contains("@anthropic-ai/claude-code")) {
        return Some(words.collect());
    }
    None
}

#[cfg(any(target_os = "linux", test))]
pub fn kind_of(cmdline: &[u8], run_dir: Option<&Path>) -> Option<ClaudeKind> {
    let args = claude_args(cmdline)?;
    let ours = |f: &str| {
        let p = Path::new(f);
        let name = p.file_name().and_then(|n| n.to_str()).unwrap_or("");
        name.starts_with("settings-")
            && name.ends_with(".json")
            && run_dir.is_none_or(|d| p.parent().is_some_and(|parent| parent == d))
    };
    if args.first().map(String::as_str) == Some("--settings") && args.get(1).is_some_and(|f| ours(f)) {
        return Some(ClaudeKind::Integrated);
    }
    Some(match haetty_cc::proxy::decide(&args, true, false, true) {
        Err(haetty_cc::proxy::Pass::NonInteractive(w)) if w.starts_with("--print=") => {
            ClaudeKind::Bare("--print".into())
        }
        Err(haetty_cc::proxy::Pass::NonInteractive(w) | haetty_cc::proxy::Pass::Subcommand(w)) => ClaudeKind::Bare(w),
        _ => ClaudeKind::Outside,
    })
}

#[cfg(target_os = "linux")]
fn run_dir() -> Option<&'static Path> {
    static RUN: std::sync::OnceLock<Option<std::path::PathBuf>> = std::sync::OnceLock::new();
    RUN.get_or_init(|| haetty_daemon::Config::default_for_user().ok().map(|c| c.run_dir)).as_deref()
}

#[cfg(target_os = "linux")]
pub fn claude_kind_in_foreground(shell_pid: u32) -> Option<ClaudeKind> {
    let stat = std::fs::read_to_string(format!("/proc/{shell_pid}/stat")).ok()?;
    let fg = tpgid(&stat).filter(|p| *p > 0)?;
    kind_of(&std::fs::read(format!("/proc/{fg}/cmdline")).ok()?, run_dir())
}

#[cfg(target_os = "linux")]
pub fn kinds_of(shells: &[u32]) -> Vec<Option<ClaudeKind>> {
    shells.iter().map(|p| claude_kind_in_foreground(*p)).collect()
}

#[cfg(windows)]
pub fn kinds_of(shells: &[u32]) -> Vec<Option<ClaudeKind>> {
    crate::fgwin::unintegrated_of(shells).into_iter().map(|outside| outside.then_some(ClaudeKind::Outside)).collect()
}

#[cfg(not(any(target_os = "linux", windows)))]
pub fn kinds_of(shells: &[u32]) -> Vec<Option<ClaudeKind>> {
    vec![None; shells.len()]
}

pub fn unintegrated_of(shells: &[u32]) -> Vec<bool> {
    kinds_of(shells).into_iter().map(|k| k == Some(ClaudeKind::Outside)).collect()
}

pub fn kind_word(k: Option<&ClaudeKind>) -> &'static str {
    match k {
        None => "none",
        Some(ClaudeKind::Integrated) => "integrated",
        Some(ClaudeKind::Bare(_)) => "bare",
        Some(ClaudeKind::Outside) => "outside",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_tpgid_and_claude_command_lines() {
        assert_eq!(tpgid("1234 (zsh) S 1200 1234 1234 34817 5678 4194560 0 0"), Some(5678));
        assert_eq!(tpgid("1234 (a (b) c) S 1200 1234 1234 34817 -1 0"), Some(-1));
        assert_eq!(tpgid("garbage"), None);
        assert!(claude_args(b"claude\0--resume\0abc\0").is_some());
        assert!(claude_args(b"/home/u/.local/bin/claude\0").is_some());
        assert!(claude_args(b"/usr/bin/node\0/usr/lib/node_modules/@anthropic-ai/claude-code/cli.js\0").is_some());
        assert!(claude_args(b"vim\0claude.md\0").is_none());
        assert!(claude_args(b"ssh\0host\0claude\0").is_none(), "claude inside ssh is out of scope (P6)");
        assert!(claude_args(b"").is_none());
    }

    #[test]
    fn a_claude_started_with_haetty_s_settings_is_integrated_before_its_first_report() {
        let run = Path::new("/run/user/1000/haetty");
        let k = |c: &[u8]| kind_of(c, Some(run));
        assert_eq!(
            k(b"/opt/claude\0--settings\0/run/user/1000/haetty/settings-1a2c046cc10-1.json\0"),
            Some(ClaudeKind::Integrated)
        );
        assert_eq!(
            k(b"claude\0--settings\0/run/user/1000/haetty/settings-1a2c046cc10-1-p4242.json\0--model\0opus\0"),
            Some(ClaudeKind::Integrated)
        );
        assert_eq!(
            k(b"/usr/bin/node\0/usr/lib/node_modules/@anthropic-ai/claude-code/cli.js\0--settings\0/run/user/1000/haetty/settings-7.json\0"),
            Some(ClaudeKind::Integrated)
        );
        assert_eq!(
            k(b"claude\0--settings\0/home/u/my-settings.json\0"),
            Some(ClaudeKind::Outside),
            "the person's own file"
        );
        assert_eq!(
            k(b"claude\0--settings\0/tmp/elsewhere/settings-1.json\0"),
            Some(ClaudeKind::Outside),
            "another folder"
        );
        assert_eq!(
            k(b"claude\0--model\0opus\0--settings\0/run/user/1000/haetty/settings-1.json\0"),
            Some(ClaudeKind::Outside)
        );
        assert_eq!(kind_of(b"claude\0--settings\0/x/settings-1.json\0", None), Some(ClaudeKind::Integrated));
        assert_eq!(kind_of(b"claude\0--settings\0/x/mine.json\0", None), Some(ClaudeKind::Outside));
    }

    #[test]
    fn a_command_the_proxy_leaves_bare_is_named_by_its_word() {
        let k = |c: &[u8]| kind_of(c, None);
        assert_eq!(k(b"claude\0remote-control\0"), Some(ClaudeKind::Bare("remote-control".into())));
        assert_eq!(k(b"claude\0rc\0--name\0x\0"), Some(ClaudeKind::Bare("rc".into())));
        assert_eq!(k(b"claude\0mcp\0serve\0"), Some(ClaudeKind::Bare("mcp".into())));
        assert_eq!(k(b"claude\0update\0"), Some(ClaudeKind::Bare("update".into())));
        assert_eq!(k(b"claude\0-p\0hi\0"), Some(ClaudeKind::Bare("-p".into())));
        assert_eq!(k(b"claude\0--model\0opus\0--print\0hi\0"), Some(ClaudeKind::Bare("--print".into())));
        assert_eq!(k(b"claude\0--version\0"), Some(ClaudeKind::Bare("--version".into())));
        assert_eq!(k(b"claude\0--print=a secret prompt\0"), Some(ClaudeKind::Bare("--print".into())), "no prompt text");
        assert_eq!(k(b"claude\0--remote-control\0kdh02\0"), Some(ClaudeKind::Outside), "a conversation, not the verb");
    }

    #[test]
    fn anything_else_is_a_claude_started_around_haetty() {
        let k = |c: &[u8]| kind_of(c, None);
        assert_eq!(k(b"/home/u/.local/bin/claude\0"), Some(ClaudeKind::Outside));
        assert_eq!(k(b"claude\0--resume\0abc\0"), Some(ClaudeKind::Outside));
        assert_eq!(k(b"claude\0-c\0sleep 600; true\0"), Some(ClaudeKind::Outside));
        assert_eq!(k(b"claude\0--\0-p\0"), Some(ClaudeKind::Outside), "after -- nothing is a flag");
        assert_eq!(k(b"vim\0claude.md\0"), None);
        assert_eq!(k(b""), None);
    }

    #[test]
    fn the_logged_word_names_the_kind_and_never_the_command() {
        assert_eq!(kind_word(None), "none");
        assert_eq!(kind_word(Some(&ClaudeKind::Integrated)), "integrated");
        assert_eq!(kind_word(Some(&ClaudeKind::Bare("remote-control".into()))), "bare");
        assert_eq!(kind_word(Some(&ClaudeKind::Outside)), "outside");
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn a_process_without_a_terminal_has_no_claude_in_front() {
        assert_eq!(claude_kind_in_foreground(std::process::id()), None);
        assert_eq!(kinds_of(&[std::process::id()]), [None]);
        assert_eq!(unintegrated_of(&[std::process::id()]), [false]);
    }
}
