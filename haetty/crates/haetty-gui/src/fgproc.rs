#[cfg(any(target_os = "linux", test))]
pub fn tpgid(stat: &str) -> Option<i32> {
    let rest = &stat[stat.rfind(')')? + 1..];
    rest.split_whitespace().nth(5)?.parse().ok()
}

#[cfg(any(target_os = "linux", test))]
pub fn is_claude_cmdline(cmdline: &[u8]) -> bool {
    let mut words = cmdline.split(|b| *b == 0).filter(|w| !w.is_empty()).map(String::from_utf8_lossy);
    let base = |w: &str| w.rsplit(['/', '\\']).next().unwrap_or(w).to_ascii_lowercase();
    let Some(first) = words.next() else { return false };
    if matches!(base(&first).as_str(), "claude" | "claude.exe") {
        return true;
    }
    base(&first).starts_with("node") && words.next().is_some_and(|w| w.contains("@anthropic-ai/claude-code"))
}

#[cfg(target_os = "linux")]
fn claude_in_foreground(shell_pid: u32) -> bool {
    let Ok(stat) = std::fs::read_to_string(format!("/proc/{shell_pid}/stat")) else { return false };
    let Some(fg) = tpgid(&stat).filter(|p| *p > 0) else { return false };
    std::fs::read(format!("/proc/{fg}/cmdline")).is_ok_and(|c| is_claude_cmdline(&c))
}

#[cfg(target_os = "linux")]
pub fn unintegrated_of(shells: &[u32]) -> Vec<bool> {
    shells.iter().map(|p| claude_in_foreground(*p)).collect()
}

#[cfg(windows)]
pub fn unintegrated_of(shells: &[u32]) -> Vec<bool> {
    crate::fgwin::unintegrated_of(shells)
}

#[cfg(not(any(target_os = "linux", windows)))]
pub fn unintegrated_of(shells: &[u32]) -> Vec<bool> {
    vec![false; shells.len()]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_tpgid_and_claude_command_lines() {
        assert_eq!(tpgid("1234 (zsh) S 1200 1234 1234 34817 5678 4194560 0 0"), Some(5678));
        assert_eq!(tpgid("1234 (a (b) c) S 1200 1234 1234 34817 -1 0"), Some(-1));
        assert_eq!(tpgid("garbage"), None);
        assert!(is_claude_cmdline(b"claude\0--resume\0abc\0"));
        assert!(is_claude_cmdline(b"/home/u/.local/bin/claude\0"));
        assert!(is_claude_cmdline(b"/usr/bin/node\0/usr/lib/node_modules/@anthropic-ai/claude-code/cli.js\0"));
        assert!(!is_claude_cmdline(b"vim\0claude.md\0"));
        assert!(!is_claude_cmdline(b"ssh\0host\0claude\0"), "claude inside ssh is out of scope (P6)");
        assert!(!is_claude_cmdline(b""));
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn a_process_without_a_terminal_has_no_claude_in_front() {
        assert!(!claude_in_foreground(std::process::id()));
    }
}
