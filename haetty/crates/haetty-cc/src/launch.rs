//! The arguments a `claude` typed in a shell tab was started with, as far as they belong to the conversation and not
//! to one run of it: kept with the tab set and given again when the conversation is resumed (`claude ARGS --resume
//! ID`). Dropped: the first prompt (positional arguments, `-p`), the resume and continue requests and the session id
//! (a new `--resume ID` replaces them), `--settings` (haetty injects its own and merges the user's), and an argument
//! whose value looks like a key or a token. An argument this table does not know is kept, its value too.

/// How Claude Code (`claude --help`, 2.1.332) reads an option's value.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Takes {
    None,
    One,
    Maybe,
    Many,
}

const OPTIONS: &[(&str, Takes)] = &[
    ("--add-dir", Takes::Many),
    ("--agent", Takes::One),
    ("--agents", Takes::One),
    ("--allow-dangerously-skip-permissions", Takes::None),
    ("--allowedTools", Takes::Many),
    ("--allowed-tools", Takes::Many),
    ("--append-system-prompt", Takes::One),
    ("--autocompact", Takes::One),
    ("--ax-screen-reader", Takes::None),
    ("--bare", Takes::None),
    ("--betas", Takes::Many),
    ("--brief", Takes::None),
    ("--chrome", Takes::None),
    ("--cloud", Takes::Maybe),
    ("--dangerously-skip-permissions", Takes::None),
    ("--debug", Takes::Maybe),
    ("-d", Takes::Maybe),
    ("--debug-file", Takes::One),
    ("--disable-slash-commands", Takes::None),
    ("--disallowedTools", Takes::Many),
    ("--disallowed-tools", Takes::Many),
    ("--effort", Takes::One),
    ("--environment", Takes::One),
    ("--exclude-dynamic-system-prompt-sections", Takes::None),
    ("--fallback-model", Takes::One),
    ("--file", Takes::Many),
    ("--forward-subagent-text", Takes::None),
    ("--ide", Takes::None),
    ("--include-hook-events", Takes::None),
    ("--include-partial-messages", Takes::None),
    ("--input-format", Takes::One),
    ("--json-schema", Takes::One),
    ("--max-budget-usd", Takes::One),
    ("--mcp-config", Takes::Many),
    ("--model", Takes::One),
    ("--name", Takes::One),
    ("-n", Takes::One),
    ("--no-chrome", Takes::None),
    ("--no-session-persistence", Takes::None),
    ("--output-format", Takes::One),
    ("--permission-mode", Takes::One),
    ("--permission-prompts", Takes::One),
    ("--plugin-dir", Takes::One),
    ("--plugin-url", Takes::One),
    ("--prompt-suggestions", Takes::Maybe),
    ("--remote-control", Takes::Maybe),
    ("--remote-control-session-name-prefix", Takes::One),
    ("--replay-user-messages", Takes::None),
    ("--restricted", Takes::None),
    ("--safe-mode", Takes::None),
    ("--setting-sources", Takes::One),
    ("--strict-mcp-config", Takes::None),
    ("--system-prompt", Takes::One),
    ("--system-prompt-snapshot", Takes::One),
    ("--tmux", Takes::None),
    ("--tools", Takes::Many),
    ("--verbose", Takes::None),
    ("--worktree", Takes::Maybe),
    ("-w", Takes::Maybe),
];

/// Options that belong to one run, not to the conversation: dropped with their values.
const DROPPED: &[(&str, Takes)] = &[
    ("--resume", Takes::Maybe),
    ("-r", Takes::Maybe),
    ("--continue", Takes::None),
    ("-c", Takes::None),
    ("--session-id", Takes::One),
    ("--fork-session", Takes::None),
    ("--from-pr", Takes::Maybe),
    ("--teleport", Takes::Maybe),
    ("--settings", Takes::One),
    ("--print", Takes::None),
    ("-p", Takes::None),
    ("--bg", Takes::None),
    ("--background", Takes::None),
];

fn takes(table: &[(&str, Takes)], name: &str) -> Option<Takes> {
    table.iter().find(|(n, _)| *n == name).map(|(_, t)| *t)
}

/// A value shaped like a key, a token or a password.
pub fn looks_secret(v: &str) -> bool {
    let low = v.to_ascii_lowercase();
    let prefixes = ["sk-", "ghp_", "gho_", "ghs_", "github_pat_", "glpat-", "xoxb-", "xoxp-", "akia", "aiza"];
    let words = ["token", "secret", "password", "passwd", "apikey", "api_key", "api-key", "bearer ", "authorization"];
    if prefixes.iter().any(|p| low.starts_with(p)) || words.iter().any(|w| low.contains(w)) {
        return true;
    }
    let long = v.len() >= 32 && v.chars().all(|c| c.is_ascii_alphanumeric() || "-_+/=".contains(c));
    long && v.chars().any(|c| c.is_ascii_digit()) && v.chars().any(|c| c.is_ascii_alphabetic())
}

/// The arguments kept for resuming the conversation, in their order.
pub fn kept(args: &[String]) -> Vec<String> {
    let mut out = vec![];
    let mut k = 0;
    while k < args.len() {
        let a = &args[k];
        k += 1;
        if a == "--" {
            break;
        }
        if !a.starts_with('-') || a == "-" {
            continue;
        }
        let (name, inline) = match a.split_once('=') {
            Some((n, v)) if n.starts_with("--") => (n, Some(v)),
            _ => (a.as_str(), None),
        };
        let (drop, how) = match (takes(DROPPED, name), takes(OPTIONS, name)) {
            (Some(t), _) => (true, t),
            (None, Some(t)) => (false, t),
            (None, None) => (false, Takes::Maybe),
        };
        let mut values: Vec<&String> = vec![];
        if inline.is_none() {
            let more = |k: usize| args.get(k).is_some_and(|v| !v.starts_with('-'));
            match how {
                Takes::None => {}
                Takes::One => {
                    if k < args.len() {
                        values.push(&args[k]);
                        k += 1;
                    }
                }
                Takes::Maybe => {
                    if more(k) {
                        values.push(&args[k]);
                        k += 1;
                    }
                }
                Takes::Many => {
                    while more(k) {
                        values.push(&args[k]);
                        k += 1;
                    }
                }
            }
        }
        let secret = inline.is_some_and(looks_secret) || values.iter().any(|v| looks_secret(v));
        if drop || secret {
            continue;
        }
        out.push(a.clone());
        out.extend(values.into_iter().cloned());
    }
    out
}

/// The arguments turn permission checks off (`--dangerously-skip-permissions`, `--permission-mode bypassPermissions`).
pub fn bypasses(args: &[String]) -> bool {
    args.iter().enumerate().any(|(k, a)| {
        a == "--dangerously-skip-permissions"
            || a == "--permission-mode=bypassPermissions"
            || a == "--permission-mode" && args.get(k + 1).is_some_and(|v| v == "bypassPermissions")
    })
}

/// One word for a POSIX shell, fish included: plain when it is safe, else in single quotes.
pub fn quote(s: &str) -> String {
    let plain = !s.is_empty() && s.chars().all(|c| c.is_ascii_alphanumeric() || "-_./=:,@%+".contains(c));
    if plain {
        s.to_string()
    } else {
        format!("'{}'", s.replace('\'', r"'\''"))
    }
}

/// One word of a line shown on Windows for the person to paste into cmd, PowerShell or Git Bash: plain when it is safe
/// in all three, else in double quotes, which the three read alike for a path with spaces, `\` or Hangul (single
/// quotes mean nothing to cmd; Git Bash drops a `\` outside quotes; PowerShell splits a bare `a,b` and reads a bare
/// `@x` as a variable). A `%NAME%` is still expanded by cmd and a `$name` by the other two: Windows allows both in
/// a file name, and no spelling is common to the three then.
pub fn quote_windows(s: &str) -> String {
    let plain = !s.is_empty() && s.chars().all(|c| c.is_ascii_alphanumeric() || "-_./=:+".contains(c));
    if plain {
        return s.to_string();
    }
    let tail = s.len() - s.trim_end_matches('\\').len();
    format!("\"{s}{}\"", "\\".repeat(tail))
}

/// The line typed into a restored shell tab: `claude ARGS --resume ID`, quoted for a POSIX shell.
pub fn resume_line(args: &[String], id: &str) -> String {
    resume_line_for(LineShell::Posix, args, id)
}

/// The shell a restored tab's line is typed into, by its program.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LineShell {
    Posix,
    /// `cmd.exe`, which expands `%NAME%` in the line it reads, even inside quotes.
    Cmd,
    /// Windows PowerShell 5.1, whose way of passing arguments to a program loses a `"` inside one and a `\` at the
    /// end of one that has spaces.
    PowerShell,
    /// PowerShell 7 (`pwsh`).
    Pwsh,
}

impl LineShell {
    pub fn of(program: &str) -> LineShell {
        let name = program.rsplit(['/', '\\']).next().unwrap_or(program).to_ascii_lowercase();
        match name.strip_suffix(".exe").unwrap_or(&name) {
            "cmd" => LineShell::Cmd,
            "powershell" => LineShell::PowerShell,
            "pwsh" => LineShell::Pwsh,
            _ => LineShell::Posix,
        }
    }
}

/// [`resume_line`] for `shell`. When a saved argument cannot be typed into that shell whole (see [`LineShell`]; a
/// control character anywhere), the line carries none of them: the conversation still resumes.
pub fn resume_line_for(shell: LineShell, args: &[String], id: &str) -> String {
    let q = |s: &str| match shell {
        LineShell::Posix => Some(quote(s)),
        LineShell::Cmd => quote_cmd(s),
        LineShell::PowerShell => quote_powershell(s, false),
        LineShell::Pwsh => quote_powershell(s, true),
    };
    let mut line = String::from("claude");
    for a in args.iter().map(|a| q(a)).collect::<Option<Vec<_>>>().unwrap_or_default() {
        line.push(' ');
        line.push_str(&a);
    }
    line.push_str(" --resume ");
    line.push_str(&q(id).unwrap_or_else(|| id.to_string()));
    line
}

fn quote_cmd(s: &str) -> Option<String> {
    if s.contains(['"', '%']) || s.chars().any(char::is_control) {
        return None;
    }
    if !s.is_empty() && s.chars().all(|c| c.is_ascii_alphanumeric() || "-_./=:\\+@".contains(c)) {
        return Some(s.to_string());
    }
    let tail = s.len() - s.trim_end_matches('\\').len();
    Some(format!("\"{s}{}\"", "\\".repeat(tail)))
}

fn quote_powershell(s: &str, pwsh: bool) -> Option<String> {
    let lossy = s.contains('"') || s.contains(char::is_whitespace) && s.ends_with('\\');
    if s.chars().any(char::is_control) || !pwsh && lossy {
        return None;
    }
    if !s.is_empty() && s.chars().all(|c| c.is_ascii_alphanumeric() || "-_./=:\\+".contains(c)) {
        return Some(s.to_string());
    }
    Some(format!("'{}'", s.replace('\'', "''")))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(a: &[&str]) -> Vec<String> {
        a.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn options_keep_their_order_and_values_and_the_prompt_goes() {
        let a = v(&[
            "--model",
            "opus",
            "--add-dir",
            "/w/one",
            "/w/my dir 한글",
            "--permission-mode=acceptEdits",
            "--dangerously-skip-permissions",
            "-d",
            "fix the parser",
        ]);
        assert_eq!(
            kept(&a),
            v(&[
                "--model",
                "opus",
                "--add-dir",
                "/w/one",
                "/w/my dir 한글",
                "--permission-mode=acceptEdits",
                "--dangerously-skip-permissions",
                "-d",
                "fix the parser"
            ]),
            "-d takes an optional value: what Claude Code reads as its value stays with it"
        );
        assert_eq!(kept(&v(&["--verbose", "fix the parser"])), v(&["--verbose"]), "the first prompt goes");
        assert_eq!(kept(&v(&["--model", "opus", "--", "-x prompt"])), v(&["--model", "opus"]));
    }

    #[test]
    fn resume_continue_session_settings_and_print_go_with_their_values() {
        let a = v(&[
            "--resume",
            "old",
            "-c",
            "--session-id",
            "u-1",
            "--settings",
            "/u/s.json",
            "--fork-session",
            "--from-pr",
            "12",
            "--model",
            "haiku",
            "-r",
            "--resume=x",
            "--settings={\"a\":1}",
        ]);
        assert_eq!(kept(&a), v(&["--model", "haiku"]));
    }

    #[test]
    fn unknown_options_stay_with_their_values_and_secrets_go() {
        assert_eq!(kept(&v(&["--advisor", "opus", "--new-flag"])), v(&["--advisor", "opus", "--new-flag"]));
        let a =
            v(&["--mcp-config", "{\"headers\":{\"Authorization\":\"x\"}}", "--api-key=sk-ant-abc", "--model", "opus"]);
        assert_eq!(kept(&a), v(&["--model", "opus"]));
        assert!(looks_secret("ghp_0123456789abcdefghijklmnopqrstuvwxyzAB"));
        assert!(looks_secret("a1B2c3D4e5F6g7H8i9J0k1L2m3N4o5P6q7"));
        assert!(!looks_secret("/home/me/projects/very-long-folder-name-for-tests"));
        assert!(!looks_secret("acceptEdits"));
    }

    #[test]
    fn a_word_for_cmd_powershell_and_git_bash_alike() {
        for plain in ["mcp", "--", "--scope", "haetty-dev", "HAETTY_INSTANCE=dev"] {
            assert_eq!(quote_windows(plain), plain);
        }
        assert_eq!(quote_windows(r"C:\tools\haetty.exe"), r#""C:\tools\haetty.exe""#, "Git Bash drops a bare \\");
        assert_eq!(quote_windows(r"C:\새 폴더 a\haetty.exe"), r#""C:\새 폴더 a\haetty.exe""#);
        assert_eq!(quote_windows(r"C:\my dir\"), r#""C:\my dir\\""#, "a \\ before the closing quote is doubled");
        assert_eq!(quote_windows(""), "\"\"");
        assert_eq!((quote_windows("a,b"), quote_windows("@x")), ("\"a,b\"".into(), "\"@x\"".into()), "PowerShell");
    }

    #[test]
    fn the_resume_line_quotes_for_the_shell_and_bypass_is_seen() {
        let a = v(&["--add-dir", "/w/my dir 한글", "--name", "it's", "--model", "opus"]);
        assert_eq!(
            resume_line(&a, "0f0f-1"),
            "claude --add-dir '/w/my dir 한글' --name 'it'\\''s' --model opus --resume 0f0f-1"
        );
        let w = v(&["--name", "my dir 한글", "--x", "it's", "--v", "a&b", "--t", "c:\\dir\\", "--q", "c:\\my dir\\"]);
        assert_eq!(
            resume_line_for(LineShell::Cmd, &w, "0f0f-1"),
            r#"claude --name "my dir 한글" --x "it's" --v "a&b" --t c:\dir\ --q "c:\my dir\\" --resume 0f0f-1"#
        );
        let ps = v(&["--name", "my dir 한글", "--x", "it's", "--v", "a&b", "--t", "c:\\dir\\", "--p", "100%"]);
        assert_eq!(
            resume_line_for(LineShell::PowerShell, &ps, "0f0f-1"),
            r"claude --name 'my dir 한글' --x 'it''s' --v 'a&b' --t c:\dir\ --p '100%' --resume 0f0f-1"
        );
        let pw = v(&["--name", "my dir 한글", "--v", "a&b", "--q", "c:\\my dir\\", "--y", "a\"b"]);
        assert_eq!(
            resume_line_for(LineShell::Pwsh, &pw, "0f0f-1"),
            r#"claude --name 'my dir 한글' --v 'a&b' --q 'c:\my dir\' --y 'a"b' --resume 0f0f-1"#
        );
        let none = "claude --resume 0f0f-1";
        for (shell, bad) in [
            (LineShell::Cmd, "%PATH%"),
            (LineShell::Cmd, "a\"b"),
            (LineShell::PowerShell, "a\"b"),
            (LineShell::PowerShell, "c:\\my dir\\"),
            (LineShell::Pwsh, "two\nlines"),
        ] {
            let a = v(&["--model", "opus", "--name", bad]);
            assert_eq!(resume_line_for(shell, &a, "0f0f-1"), none, "{shell:?} {bad}");
        }
        assert_eq!(resume_line_for(LineShell::Posix, &a, "0f0f-1"), resume_line(&a, "0f0f-1"));
        assert_eq!(LineShell::of(r"C:\Windows\System32\cmd.exe"), LineShell::Cmd);
        assert_eq!(LineShell::of("pwsh.exe"), LineShell::Pwsh);
        assert_eq!(LineShell::of("powershell"), LineShell::PowerShell);
        assert_eq!(LineShell::of(r"C:\Program Files\Git\bin\bash.exe"), LineShell::Posix);
        assert_eq!(LineShell::of("/usr/bin/zsh"), LineShell::Posix);
        assert!(bypasses(&v(&["--dangerously-skip-permissions"])));
        assert!(bypasses(&v(&["--permission-mode", "bypassPermissions"])));
        assert!(bypasses(&v(&["--permission-mode=bypassPermissions"])));
        assert!(!bypasses(&v(&["--permission-mode", "plan", "--allow-dangerously-skip-permissions"])));
    }
}
