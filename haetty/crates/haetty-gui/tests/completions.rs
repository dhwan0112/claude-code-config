mod common;

use std::process::Command;

fn script(shell: &str) -> String {
    let out = Command::new(common::bin()).args(["completions", shell]).env("HAETTY_INSTANCE", "dev").output().unwrap();
    assert!(out.status.success(), "{out:?}");
    String::from_utf8(out.stdout).unwrap()
}

const CASES: &[(&str, &str)] = &[
    ("haetty ev", "events"),
    ("haetty events --f", "--follow"),
    ("haetty completions ", "bash zsh fish powershell"),
    ("haetty --observe-n", "--observe-new-tabs"),
    ("haetty --observe-w", "--observe-workers"),
    ("haetty wor", "workers"),
    ("haetty status --", "--json --screen --help"),
    ("haetty gui --font-s", "--font-size"),
    ("haetty --tab-m", "--tab-max-width"),
];

fn bash_program() -> Option<std::path::PathBuf> {
    #[cfg(unix)]
    {
        Some(std::path::PathBuf::from("bash"))
    }
    #[cfg(windows)]
    {
        haetty_testkit::fake::git_bash()
    }
}

fn posix_path(p: &std::path::Path) -> String {
    let s = p.to_string_lossy().into_owned();
    if cfg!(windows) {
        if let Some((drive, rest)) = s.split_once(':') {
            return format!("/{}{}", drive.to_ascii_lowercase(), rest.replace('\\', "/"));
        }
    }
    s
}

#[test]
fn bash_completes() {
    let dir = haetty_testkit::run_dir("completions-bash");
    let Some(bash) = bash_program() else {
        eprintln!("SKIP: no bash");
        haetty_testkit::remove_dir_all(&dir);
        return;
    };
    if haetty_testkit::isolated(&mut Command::new(&bash), &dir).arg("-c").arg("true").status().is_err() {
        eprintln!("SKIP: no bash");
        haetty_testkit::remove_dir_all(&dir);
        return;
    }
    let f = dir.join("haetty.bash");
    std::fs::write(&f, script("bash").replace("\r\n", "\n")).unwrap();
    let fp = posix_path(&f);
    for (line, want) in CASES {
        let mut words: Vec<&str> = line.split(' ').collect();
        if line.ends_with(' ') {
            words.pop();
            words.push("");
        }
        let arr: Vec<String> = words.iter().map(|w| format!("'{w}'")).collect();
        let prog = format!(
            ". '{fp}'; COMP_WORDS=({}); COMP_CWORD={}; _haetty; echo \"${{COMPREPLY[*]}}\"",
            arr.join(" "),
            words.len() - 1
        );
        let out = haetty_testkit::isolated(&mut Command::new(&bash), &dir).arg("-c").arg(&prog).output().unwrap();
        assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), *want, "{line:?}: {out:?}");
    }
    haetty_testkit::remove_dir_all(&dir);
}

#[cfg(windows)]
#[test]
fn powershell_completes() {
    let dir = haetty_testkit::run_dir("completions-ps");
    let f = dir.join("haetty.ps1");
    std::fs::write(&f, script("powershell")).unwrap();
    let pwsh = Command::new("pwsh").args(["-NoProfile", "-Command", "exit 0"]).status().is_ok_and(|s| s.success());
    let exe = if pwsh { "pwsh" } else { "powershell.exe" };
    for (line, want) in CASES {
        if !pwsh && line.ends_with(" --") {
            continue;
        }
        let cmd = format!(
            ". '{}'; $r = TabExpansion2 -inputScript '{line}' -cursorColumn {}; ($r.CompletionMatches | ForEach-Object CompletionText) -join ' '",
            f.display(),
            line.len()
        );
        let out = match Command::new(exe).args(["-NoProfile", "-NonInteractive", "-Command", &cmd]).output() {
            Ok(o) => o,
            Err(_) => {
                eprintln!("SKIP: no powershell");
                return;
            }
        };
        assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), *want, "{line:?}: {out:?}");
    }
    haetty_testkit::remove_dir_all(&dir);
}
