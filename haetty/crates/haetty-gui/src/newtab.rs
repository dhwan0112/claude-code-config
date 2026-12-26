use std::path::Path;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Shell {
    pub program: String,
    pub args: Vec<String>,
}

impl Shell {
    pub fn new(program: impl Into<String>) -> Shell {
        Shell { program: program.into(), args: vec![] }
    }
}

pub const WINDOWS_POWERSHELL: &str = "powershell.exe";

pub fn platform_default(
    windows: bool,
    shell_env: Option<&str>,
    comspec: Option<&str>,
    found: impl Fn(&str) -> bool,
) -> (Shell, Option<String>) {
    if !windows {
        return (Shell::new(shell_env.filter(|s| !s.is_empty()).unwrap_or("/bin/sh")), None);
    }
    if found(WINDOWS_POWERSHELL) {
        return (Shell { program: WINDOWS_POWERSHELL.to_string(), args: vec!["-NoLogo".to_string()] }, None);
    }
    let fallback = comspec.unwrap_or("cmd.exe");
    let note = format!(
        "new-tab-program: the default shell \"{WINDOWS_POWERSHELL}\" is not on the search path; {fallback} opened instead"
    );
    (Shell::new(fallback), Some(note))
}

pub fn this_platform_default() -> (Shell, Option<String>) {
    let var = |name: &str| std::env::var_os(name).map(|v| v.to_string_lossy().into_owned());
    platform_default(cfg!(windows), var("SHELL").as_deref(), var("COMSPEC").as_deref(), program_found)
}

pub fn words_problem(words: &[String]) -> Option<String> {
    match words.first() {
        Some(w) if w.trim().is_empty() => {
            Some("new-tab-program: the program name is empty; leave the value empty for the default shell".to_string())
        }
        _ => None,
    }
}

pub fn choose(words: &[String], platform: &Shell, found: impl Fn(&str) -> bool) -> (Shell, Option<String>) {
    choose_for("new-tab-program", words, platform, found)
}

pub fn choose_for(
    what: &str,
    words: &[String],
    platform: &Shell,
    found: impl Fn(&str) -> bool,
) -> (Shell, Option<String>) {
    let Some((program, args)) = words.split_first() else { return (platform.clone(), None) };
    if found(program) {
        return (Shell { program: program.clone(), args: args.to_vec() }, None);
    }
    let quotes = if program.contains([' ', '\t']) {
        "; its quotes go around the whole value, so the line is one program name: write it without them and quote only a path with a space"
    } else {
        ""
    };
    let note = format!(
        "{what}: \"{program}\" is not a file and not on the search path{quotes}; the default shell ({}) opened instead",
        platform.program
    );
    (platform.clone(), Some(note))
}

pub fn program_found(program: &str) -> bool {
    let has_dir = program.contains(['/', '\\']);
    let with_ext = |p: &Path| {
        p.is_file()
            || (cfg!(windows)
                && ["exe", "cmd", "bat"].iter().any(|e| {
                    let mut s = p.as_os_str().to_os_string();
                    s.push(format!(".{e}"));
                    Path::new(&s).is_file()
                }))
    };
    if has_dir {
        return with_ext(Path::new(program));
    }
    let Some(path) = std::env::var_os("PATH") else { return false };
    std::env::split_paths(&path).any(|d| with_ext(&d.join(program)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(s: &[&str]) -> Vec<String> {
        s.iter().map(|w| w.to_string()).collect()
    }

    fn nothing_found(_: &str) -> bool {
        false
    }

    #[test]
    fn the_unix_default_is_the_login_shell_or_bin_sh() {
        let unix =
            |shell: Option<&str>| platform_default(false, shell, Some(r"C:\Windows\cmd.exe"), |_| panic!("no lookup"));
        assert_eq!(unix(Some("/usr/bin/zsh")), (Shell::new("/usr/bin/zsh"), None));
        assert_eq!(unix(None), (Shell::new("/bin/sh"), None));
        assert_eq!(unix(Some("")), (Shell::new("/bin/sh"), None), "an empty SHELL is none");
    }

    #[test]
    fn the_windows_default_is_windows_powershell_without_its_banner() {
        let ps = Shell { program: "powershell.exe".into(), args: words(&["-NoLogo"]) };
        let asked = std::cell::RefCell::new(vec![]);
        let seen = |p: &str| {
            asked.borrow_mut().push(p.to_string());
            true
        };
        assert_eq!(
            platform_default(true, Some("/usr/bin/zsh"), Some(r"C:\Windows\System32\cmd.exe"), seen),
            (ps.clone(), None)
        );
        assert_eq!(asked.into_inner(), vec!["powershell.exe".to_string()]);
        assert_eq!(
            platform_default(true, None, None, |_| true),
            (ps, None),
            "COMSPEC does not matter when PowerShell is found"
        );
    }

    #[test]
    fn without_powershell_the_windows_default_is_comspec_or_cmd_with_a_note() {
        let (shell, note) = platform_default(true, None, Some(r"C:\Windows\System32\cmd.exe"), nothing_found);
        assert_eq!(shell, Shell::new(r"C:\Windows\System32\cmd.exe"));
        let note = note.expect("a note");
        assert!(
            note.contains("powershell.exe")
                && note.contains(r"C:\Windows\System32\cmd.exe")
                && note.contains("new-tab-program"),
            "{note}"
        );
        assert_eq!(platform_default(true, Some("/bin/bash"), None, nothing_found).0, Shell::new("cmd.exe"));
        assert_eq!(
            platform_default(true, None, Some(""), nothing_found).0,
            Shell::new(""),
            "COMSPEC as it is, as before"
        );
    }

    #[test]
    fn cmd_as_the_setting_gives_the_old_windows_behaviour() {
        let platform = platform_default(true, None, Some(r"C:\Windows\System32\cmd.exe"), |_| true).0;
        let (shell, note) = choose(&words(&["cmd.exe"]), &platform, |p| p == "cmd.exe");
        assert_eq!((shell, note), (Shell::new("cmd.exe"), None));
    }

    #[test]
    fn an_unset_setting_gives_the_platform_default_and_no_note() {
        let platform = Shell::new("/usr/bin/zsh");
        let seen = std::cell::Cell::new(false);
        let (shell, note) = choose(&[], &platform, |_| {
            seen.set(true);
            false
        });
        assert_eq!((shell, note), (platform, None));
        assert!(!seen.get(), "nothing is looked up when the setting is empty");
    }

    #[test]
    fn a_set_program_keeps_its_arguments() {
        let (shell, note) = choose(&words(&["pwsh", "-NoLogo", "-NoProfile"]), &Shell::new("cmd.exe"), |p| p == "pwsh");
        assert_eq!(shell, Shell { program: "pwsh".into(), args: words(&["-NoLogo", "-NoProfile"]) });
        assert_eq!(note, None);
    }

    #[test]
    fn a_program_that_is_not_found_falls_back_with_a_note_that_names_both() {
        let (shell, note) = choose(&words(&["nosuchsh", "-l"]), &Shell::new("/bin/bash"), |_| false);
        assert_eq!(shell, Shell::new("/bin/bash"), "no dead tab: the default shell opens");
        let note = note.expect("a note");
        assert!(
            note.contains("\"nosuchsh\"") && note.contains("/bin/bash") && note.contains("new-tab-program"),
            "{note}"
        );
        assert!(!note.contains("quotes"), "{note}");
    }

    #[test]
    fn a_profile_that_is_not_found_names_itself_in_the_note() {
        let (shell, note) = choose_for("profile dev", &words(&["/gone/sh", "-l"]), &Shell::new("/bin/bash"), |_| false);
        assert_eq!(shell, Shell::new("/bin/bash"));
        let note = note.expect("a note");
        assert!(note.starts_with("profile dev: \"/gone/sh\" is not a file"), "{note}");
        assert!(note.contains("the default shell (/bin/bash) opened instead"), "{note}");
    }

    #[test]
    fn a_quoted_whole_value_is_explained() {
        let (_, note) = choose(&words(&["pwsh -NoLogo"]), &Shell::new("cmd.exe"), |_| false);
        assert!(note.expect("a note").contains("without them"));
    }

    #[test]
    fn an_empty_first_word_is_a_bad_value() {
        assert!(words_problem(&words(&[""])).is_some());
        assert!(words_problem(&words(&["sh"])).is_none());
        assert!(words_problem(&[]).is_none());
    }

    #[test]
    fn program_found_looks_at_files_and_the_search_path() {
        let dir = haetty_testkit::run_dir("newtab-found");
        let prog = dir.join("mysh");
        std::fs::write(&prog, "x").unwrap();
        assert!(program_found(prog.to_str().unwrap()));
        assert!(!program_found(dir.join("none").to_str().unwrap()));
        assert!(!program_found("haetty-no-such-program-anywhere"));
        assert!(!program_found(dir.to_str().unwrap()), "a folder is no program");
    }
}
