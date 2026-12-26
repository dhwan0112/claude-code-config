use std::time::Duration;

use crate::newtab::Shell;
use crate::shells::{slug, valid_name, Facts, Found};

pub const POWERSHELL: &str = "powershell";
pub const WSL_LIMIT: Duration = Duration::from_secs(3);

const GIT_BASH_FOLDERS: [(&str, &str); 4] = [
    ("ProgramFiles", r"\Git\bin\bash.exe"),
    ("ProgramW6432", r"\Git\bin\bash.exe"),
    ("ProgramFiles(x86)", r"\Git\bin\bash.exe"),
    ("LocalAppData", r"\Programs\Git\bin\bash.exe"),
];

const MSYS2_BASH: &str = r"C:\msys64\usr\bin\bash.exe";
const CYGWIN_BASH: &str = r"C:\cygwin64\bin\bash.exe";

pub fn windows_extra(facts: &dyn Facts) -> Vec<Found> {
    let mut all = vec![];
    all.extend(powershell(facts));
    all.extend(pwsh(facts));
    all.extend(git_bash(facts));
    all.extend(wsl(facts));
    all.extend(login_bash(facts, "msys2", "MSYS2", MSYS2_BASH));
    all.extend(login_bash(facts, "cygwin", "Cygwin", CYGWIN_BASH));
    all
}

fn found(name: &str, title: &str, program: String, args: &[&str]) -> Found {
    Found {
        name: name.to_string(),
        title: title.to_string(),
        shell: Shell { program, args: args.iter().map(|a| a.to_string()).collect() },
        default: false,
    }
}

fn env_dir(facts: &dyn Facts, name: &str) -> Option<String> {
    facts.env(name).map(|v| v.trim().trim_end_matches('\\').to_string()).filter(|v| !v.is_empty())
}

pub fn powershell(facts: &dyn Facts) -> Option<Found> {
    let root = env_dir(facts, "SystemRoot").or_else(|| env_dir(facts, "windir"));
    let standard = root.map(|r| format!(r"{r}\System32\WindowsPowerShell\v1.0\powershell.exe"));
    let program = standard.filter(|p| facts.is_file(p)).or_else(|| facts.which(crate::newtab::WINDOWS_POWERSHELL))?;
    Some(found(POWERSHELL, "Windows PowerShell", program, &["-NoLogo"]))
}

pub fn pwsh(facts: &dyn Facts) -> Option<Found> {
    let installed =
        env_dir(facts, "ProgramFiles").map(|d| format!(r"{d}\PowerShell\7\pwsh.exe")).filter(|p| facts.is_file(p));
    let program = facts.which("pwsh").or(installed)?;
    Some(found("pwsh", "PowerShell 7", program, &["-NoLogo"]))
}

pub fn git_bash(facts: &dyn Facts) -> Option<Found> {
    let program = GIT_BASH_FOLDERS
        .iter()
        .filter_map(|(var, tail)| env_dir(facts, var).map(|d| format!("{d}{tail}")))
        .find(|p| facts.is_file(p))?;
    Some(found("git-bash", "Git Bash", program, &["--login", "-i"]))
}

pub fn login_bash(facts: &dyn Facts, name: &str, title: &str, program: &str) -> Option<Found> {
    facts.is_file(program).then(|| found(name, title, program.to_string(), &["--login", "-i"]))
}

pub fn decode_list(bytes: &[u8]) -> String {
    let text = if bytes.contains(&0) {
        let units: Vec<u16> = bytes
            .iter()
            .step_by(2)
            .zip(bytes.iter().skip(1).step_by(2))
            .map(|(l, h)| u16::from_le_bytes([*l, *h]))
            .collect();
        String::from_utf16_lossy(&units)
    } else {
        String::from_utf8_lossy(bytes).into_owned()
    };
    text.replace('\0', "")
}

pub fn distributions(output: &[u8]) -> Vec<String> {
    let mut out: Vec<String> = vec![];
    for line in decode_list(output).lines() {
        let name = line.trim_matches(|c: char| c.is_whitespace() || c == '\u{feff}');
        let helper = name.to_ascii_lowercase().starts_with("docker-desktop");
        if name.is_empty() || helper || !valid_name(name) || out.iter().any(|n| n.eq_ignore_ascii_case(name)) {
            continue;
        }
        out.push(name.to_string());
    }
    out
}

pub fn wsl(facts: &dyn Facts) -> Vec<Found> {
    let root = env_dir(facts, "SystemRoot").or_else(|| env_dir(facts, "windir"));
    let standard = root.map(|r| format!(r"{r}\System32\wsl.exe")).filter(|p| facts.is_file(p));
    let Some(program) = standard.or_else(|| facts.which("wsl")) else { return vec![] };
    let Some(output) = facts.run(&program, &["-l", "-q"], WSL_LIMIT) else { return vec![] };
    distributions(&output)
        .into_iter()
        .filter_map(|d| {
            let id = slug(&d);
            (!id.is_empty()).then(|| found(&format!("wsl-{id}"), &format!("WSL: {d}"), program.clone(), &["-d", &d]))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::collections::{HashMap, HashSet};

    #[derive(Default)]
    pub struct Fake {
        pub env: HashMap<&'static str, &'static str>,
        pub files: HashSet<&'static str>,
        pub path: Vec<(&'static str, &'static str)>,
        pub runs: HashMap<&'static str, Option<Vec<u8>>>,
        pub asked: RefCell<Vec<(String, Vec<String>, Duration)>>,
    }

    impl Facts for Fake {
        fn env(&self, name: &str) -> Option<String> {
            self.env.get(name).map(|v| v.to_string())
        }
        fn read(&self, _: &str) -> Option<String> {
            None
        }
        fn is_file(&self, path: &str) -> bool {
            self.files.contains(path)
        }
        fn canonical(&self, path: &str) -> Option<String> {
            self.is_file(path).then(|| path.to_string())
        }
        fn which(&self, name: &str) -> Option<String> {
            self.path.iter().find(|(n, _)| *n == name).map(|(_, p)| p.to_string())
        }
        fn run(&self, program: &str, args: &[&str], limit: Duration) -> Option<Vec<u8>> {
            self.asked.borrow_mut().push((program.to_string(), args.iter().map(|a| a.to_string()).collect(), limit));
            self.runs.get(program).cloned().flatten()
        }
    }

    fn utf16(text: &str) -> Vec<u8> {
        let mut bytes = vec![0xff, 0xfe];
        bytes.extend(text.encode_utf16().flat_map(|u| u.to_le_bytes()));
        bytes
    }

    fn pc() -> Fake {
        Fake {
            env: HashMap::from([
                ("SystemRoot", r"C:\Windows"),
                ("ProgramFiles", r"C:\Program Files"),
                ("ProgramFiles(x86)", r"C:\Program Files (x86)"),
                ("LocalAppData", r"C:\Users\a\AppData\Local"),
            ]),
            files: HashSet::from([
                r"C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe",
                r"C:\Windows\System32\wsl.exe",
            ]),
            path: vec![("powershell.exe", r"C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe")],
            runs: HashMap::new(),
            asked: RefCell::new(vec![]),
        }
    }

    fn names(v: &[Found]) -> Vec<&str> {
        v.iter().map(|f| f.name.as_str()).collect()
    }

    #[test]
    fn windows_powershell_is_found_by_its_standard_place_or_the_search_path() {
        let f = pc();
        let ps = powershell(&f).expect("found");
        assert_eq!(ps.shell.program, r"C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe");
        assert_eq!(ps.shell.args, ["-NoLogo"]);
        assert_eq!((ps.name.as_str(), ps.title.as_str()), ("powershell", "Windows PowerShell"));

        let mut g = pc();
        g.files.clear();
        assert_eq!(powershell(&g).expect("by PATH").shell.program, g.path[0].1);

        g.path.clear();
        assert!(powershell(&g).is_none());

        let mut h = pc();
        h.env.remove("SystemRoot");
        h.env.insert("windir", r"C:\Windows\");
        assert!(powershell(&h).is_some(), "windir when SystemRoot is unset, a trailing backslash ignored");
    }

    #[test]
    fn pwsh_comes_from_the_search_path_then_the_install_folder() {
        let mut f = pc();
        assert!(pwsh(&f).is_none());
        f.files.insert(r"C:\Program Files\PowerShell\7\pwsh.exe");
        assert_eq!(pwsh(&f).expect("install folder").shell.program, r"C:\Program Files\PowerShell\7\pwsh.exe");
        f.path.push(("pwsh", r"D:\tools\pwsh.exe"));
        let p = pwsh(&f).expect("search path first");
        assert_eq!(p.shell.program, r"D:\tools\pwsh.exe");
        assert_eq!((p.name.as_str(), p.shell.args.as_slice()), ("pwsh", ["-NoLogo".to_string()].as_slice()));
        f.env.remove("ProgramFiles");
        f.path.clear();
        assert!(pwsh(&f).is_none(), "no ProgramFiles, nothing on the path");
    }

    #[test]
    fn git_bash_is_found_in_each_of_its_install_places_in_order() {
        let mut f = pc();
        assert!(git_bash(&f).is_none());
        f.files.insert(r"C:\Users\a\AppData\Local\Programs\Git\bin\bash.exe");
        assert_eq!(git_bash(&f).unwrap().shell.program, r"C:\Users\a\AppData\Local\Programs\Git\bin\bash.exe");
        f.files.insert(r"C:\Program Files (x86)\Git\bin\bash.exe");
        assert_eq!(git_bash(&f).unwrap().shell.program, r"C:\Program Files (x86)\Git\bin\bash.exe");
        f.files.insert(r"C:\Program Files\Git\bin\bash.exe");
        let g = git_bash(&f).unwrap();
        assert_eq!(g.shell.program, r"C:\Program Files\Git\bin\bash.exe");
        assert_eq!(g.shell.args, ["--login", "-i"]);
        assert_eq!((g.name.as_str(), g.title.as_str()), ("git-bash", "Git Bash"));
        f.env.clear();
        assert!(git_bash(&f).is_none(), "no environment, no guess");
    }

    #[test]
    fn msys2_and_cygwin_need_their_folders() {
        let mut f = pc();
        assert!(login_bash(&f, "msys2", "MSYS2", MSYS2_BASH).is_none());
        f.files.insert(MSYS2_BASH);
        f.files.insert(CYGWIN_BASH);
        let all = windows_extra(&f);
        assert_eq!(names(&all), ["powershell", "msys2", "cygwin"]);
        assert_eq!(all[1].shell, Shell { program: MSYS2_BASH.into(), args: vec!["--login".into(), "-i".into()] });
        assert_eq!(all[2].shell.program, CYGWIN_BASH);
    }

    #[test]
    fn the_distribution_list_is_decoded_cleaned_and_filtered() {
        let out =
            utf16("Ubuntu-22.04\r\n\r\ndocker-desktop\r\ndocker-desktop-data\r\nDebian\r\nUbuntu-22.04\r\n  \r\n");
        assert_eq!(distributions(&out), ["Ubuntu-22.04", "Debian"]);
        assert_eq!(distributions(b"Ubuntu\nkali-linux\n"), ["Ubuntu", "kali-linux"], "UTF-8 when WSL_UTF8 is set");
        assert!(distributions(b"").is_empty());
        assert!(distributions(&[0xff, 0xfe, 0x00]).is_empty(), "an odd byte count");
        let message = utf16(
            "Windows Subsystem for Linux has no installed distributions.\r\nInstall one with wsl.exe --install\r\n",
        );
        assert!(distributions(&message).is_empty(), "a help text is no distribution");
        assert!(distributions(&[0x41, 0x00, 0x00, 0xd8, 0x0a, 0x00]).len() <= 1, "a lone surrogate does not panic");
    }

    #[test]
    fn each_wsl_distribution_is_a_profile_and_the_command_is_bounded() {
        let mut f = pc();
        f.runs.insert(r"C:\Windows\System32\wsl.exe", Some(utf16("Ubuntu-22.04\r\nDebian\r\ndocker-desktop\r\n")));
        let all = wsl(&f);
        assert_eq!(names(&all), ["wsl-ubuntu-22.04", "wsl-debian"]);
        assert_eq!(all[0].title, "WSL: Ubuntu-22.04");
        assert_eq!(all[0].shell.args, ["-d", "Ubuntu-22.04"]);
        assert_eq!(all[0].shell.program, r"C:\Windows\System32\wsl.exe");
        assert_eq!(
            f.asked.into_inner(),
            vec![(r"C:\Windows\System32\wsl.exe".to_string(), vec!["-l".to_string(), "-q".to_string()], WSL_LIMIT)]
        );
    }

    #[test]
    fn wsl_gives_nothing_when_missing_failing_or_slow() {
        let mut f = pc();
        f.files.clear();
        f.path.clear();
        assert!(wsl(&f).is_empty());
        assert!(f.asked.borrow().is_empty(), "no wsl.exe: nothing is run");

        let mut g = pc();
        g.runs.insert(r"C:\Windows\System32\wsl.exe", None);
        assert!(wsl(&g).is_empty(), "a failed or timed out command");
        assert_eq!(g.asked.borrow().len(), 1);

        let mut h = pc();
        h.files.clear();
        h.path.push(("wsl", r"D:\w\wsl.exe"));
        h.runs.insert(r"D:\w\wsl.exe", Some(utf16("Alpine\r\n")));
        assert_eq!(names(&wsl(&h)), ["wsl-alpine"], "wsl.exe from the search path");

        let mut k = pc();
        k.runs.insert(r"C:\Windows\System32\wsl.exe", Some(utf16("\r\n\r\n")));
        assert!(wsl(&k).is_empty(), "no distribution");
    }

    #[test]
    fn a_pc_with_everything_lists_every_shell_once_and_powershell_is_the_default() {
        let mut f = pc();
        f.env.insert("COMSPEC", r"C:\Windows\System32\cmd.exe");
        f.files.insert(r"C:\Program Files\Git\bin\bash.exe");
        f.files.insert(MSYS2_BASH);
        f.path.push(("pwsh", r"C:\Program Files\PowerShell\7\pwsh.exe"));
        f.runs.insert(r"C:\Windows\System32\wsl.exe", Some(utf16("Ubuntu\r\nUbuntu\r\nubuntu\r\n")));
        let all = crate::shells::detect(crate::shells::Os::Windows, &f);
        assert_eq!(names(&all), ["cmd", "powershell", "pwsh", "git-bash", "wsl-ubuntu", "msys2"], "{all:?}");
        assert_eq!(all.iter().filter(|s| s.default).map(|s| s.name.as_str()).collect::<Vec<_>>(), ["powershell"]);
    }

    #[test]
    fn without_powershell_on_the_search_path_cmd_keeps_the_default_mark() {
        let mut f = pc();
        f.path.clear();
        let all = crate::shells::detect(crate::shells::Os::Windows, &f);
        assert_eq!(names(&all), ["cmd", "powershell"]);
        assert_eq!(all.iter().filter(|s| s.default).map(|s| s.name.as_str()).collect::<Vec<_>>(), ["cmd"]);
        let bare = crate::shells::detect(crate::shells::Os::Windows, &Fake::default());
        assert_eq!(names(&bare), ["cmd"]);
        assert!(bare[0].default);
    }
}
