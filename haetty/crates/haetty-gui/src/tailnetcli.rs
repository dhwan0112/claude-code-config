use std::io::{BufRead, Write};
use std::path::Path;

use crate::config_edit::{read_value, ConfigFile};

pub const TAILNET_USAGE: &str = "usage: haetty tailnet allow NAME | deny NAME | list";

const KEY: &str = "tailnet-allow";

#[derive(Debug, PartialEq, Eq)]
pub enum Action {
    Allow(String),
    Deny(String),
    List,
}

pub fn node_name(word: &str) -> Result<String, String> {
    let names = haetty_daemon::tailnet::parse_allow(word);
    match names.as_slice() {
        [one] if !word.contains(|c: char| c == ',' || c.is_whitespace()) => Ok(one.clone()),
        _ => Err(format!("{word:?}: give one node name, as Tailscale shows it")),
    }
}

pub fn parse(args: &[String]) -> Result<Action, String> {
    match args {
        [c] if c == "list" => Ok(Action::List),
        [c, n] if c == "allow" => node_name(n).map(Action::Allow),
        [c, n] if c == "deny" => node_name(n).map(Action::Deny),
        _ => Err(TAILNET_USAGE.into()),
    }
}

pub fn allowed(text: &str) -> Vec<String> {
    haetty_daemon::tailnet::parse_allow(&read_value(text, KEY).unwrap_or_default())
}

pub fn listen_mode(text: &str) -> String {
    read_value(text, "tailnet-listen").unwrap_or_else(|| "off".into())
}

pub fn changed(names: &[String], action: &Action) -> Option<Vec<String>> {
    let mut next = names.to_vec();
    match action {
        Action::Allow(n) => next.push(n.clone()),
        Action::Deny(n) => next.retain(|x| x != n),
        Action::List => return None,
    }
    next.sort();
    next.dedup();
    (next != names).then_some(next)
}

pub fn list_text(text: &str, path: &Path) -> String {
    let names = allowed(text);
    let shown = if names.is_empty() {
        "  (none: nobody may connect)\n".to_string()
    } else {
        names.iter().map(|n| format!("  {n}\n")).collect()
    };
    format!("tailnet-listen: {}\ntailnet-allow ({}):\n{shown}", listen_mode(text), path.display())
}

pub fn applies_note() -> &'static str {
    "The running daemon reads the config again every 30 s and applies the new list to admissions after that; nothing is restarted."
}

fn value_of(names: &[String]) -> String {
    names.join(", ")
}

pub fn run(args: &[String], input: &mut dyn BufRead, out: &mut dyn Write, path: &Path) -> i32 {
    let action = match parse(args) {
        Ok(a) => a,
        Err(e) => {
            let _ = writeln!(out, "{e}");
            return 2;
        }
    };
    let text = match std::fs::read_to_string(path) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(e) => {
            let _ = writeln!(out, "haetty tailnet: {}: {e}", path.display());
            return 1;
        }
    };
    let names = allowed(&text);
    let (verb, name) = match &action {
        Action::List => {
            let _ = write!(out, "{}", list_text(&text, path));
            return 0;
        }
        Action::Allow(n) => ("allow", n),
        Action::Deny(n) => ("deny", n),
    };
    let Some(next) = changed(&names, &action) else {
        let why = if verb == "allow" { "already allowed" } else { "not in the list" };
        let _ = writeln!(out, "haetty tailnet {verb} {name}: {name} is {why}; nothing changed");
        return if verb == "allow" { 0 } else { 1 };
    };
    let shown = if next.is_empty() { "(empty: nobody)".to_string() } else { value_of(&next) };
    let _ = writeln!(
        out,
        "haetty tailnet {verb} {name}\n  file:    {}\n  before:  {}\n  writes:  {KEY} = {shown}\n  Other lines stay as they are; a backup is made once.",
        path.display(),
        if names.is_empty() { "(empty: nobody)".to_string() } else { value_of(&names) }
    );
    let _ = write!(out, "Enter does the above; anything else cancels: ");
    let _ = out.flush();
    let mut line = String::new();
    let n = input.read_line(&mut line).unwrap_or(0);
    if !crate::remote_install::is_enter(&line, n) {
        let _ = writeln!(out, "\ncancelled; nothing was written");
        return 1;
    }
    match ConfigFile::new(path.to_path_buf()).write(KEY, Some(&value_of(&next))) {
        Ok(w) => {
            if let Some(b) = w.backup {
                let _ = writeln!(out, "  backup {}", b.display());
            }
            let _ = writeln!(out, "done. {}", applies_note());
            0
        }
        Err(e) => {
            let _ = writeln!(out, "failed: {e}");
            1
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(a: &[&str]) -> Vec<String> {
        a.iter().map(|s| s.to_string()).collect()
    }

    fn dir(name: &str) -> std::path::PathBuf {
        let base = std::env::var_os("HAETTY_TEST_TMP").map_or_else(std::env::temp_dir, std::path::PathBuf::from);
        let d = base.join(format!("tailnetcli-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn go(a: &[&str], path: &Path, input: &str) -> (i32, String) {
        let mut out = Vec::new();
        let code = run(&args(a), &mut input.as_bytes(), &mut out, path);
        (code, String::from_utf8(out).unwrap())
    }

    #[test]
    fn the_words_are_parsed_and_names_are_lower_cased() {
        assert_eq!(parse(&args(&["allow", "Pauli."])), Ok(Action::Allow("pauli".into())));
        assert_eq!(parse(&args(&["deny", "dirac"])), Ok(Action::Deny("dirac".into())));
        assert_eq!(parse(&args(&["list"])), Ok(Action::List));
        for bad in [
            &["allow"][..],
            &["allow", "a", "b"],
            &["allow", "a,b"],
            &["allow", " "],
            &["list", "x"],
            &["grant", "a"],
            &[],
        ] {
            assert!(parse(&args(bad)).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn allow_adds_the_name_keeps_other_lines_and_sorts_without_duplicates() {
        let d = dir("allow");
        let p = d.join("config");
        std::fs::write(&p, "# mine\ntailnet-listen = on\ntailnet-allow = Pauli, dirac\nfont-size = 11\n").unwrap();
        let (code, shown) = go(&["allow", "Kramers"], &p, "\n");
        assert_eq!(code, 0, "{shown}");
        assert!(shown.contains("writes:  tailnet-allow = dirac, kramers, pauli"), "{shown}");
        assert!(shown.contains("every 30 s"), "{shown}");
        assert_eq!(
            std::fs::read_to_string(&p).unwrap(),
            "# mine\ntailnet-listen = on\ntailnet-allow = dirac, kramers, pauli\nfont-size = 11\n"
        );
        let (code, shown) = go(&["allow", "PAULI"], &p, "\n");
        assert_eq!(code, 0);
        assert!(shown.contains("already allowed"), "{shown}");
        assert_eq!(allowed(&std::fs::read_to_string(&p).unwrap()), ["dirac", "kramers", "pauli"]);
    }

    #[test]
    fn without_a_bare_enter_nothing_is_written() {
        let d = dir("refuse");
        let p = d.join("config");
        let before = "tailnet-allow = dirac\n";
        std::fs::write(&p, before).unwrap();
        for input in ["", "y\n", " \n", "n\n"] {
            let (code, shown) = go(&["allow", "pauli"], &p, input);
            assert_eq!(code, 1, "{input:?}");
            assert!(shown.contains("cancelled"), "{shown}");
            assert_eq!(std::fs::read_to_string(&p).unwrap(), before);
        }
        let (code, _) = go(&["deny", "dirac"], &p, "x\n");
        assert_eq!(code, 1);
        assert_eq!(std::fs::read_to_string(&p).unwrap(), before);
    }

    #[test]
    fn deny_removes_the_name_and_an_empty_list_stays_a_line() {
        let d = dir("deny");
        let p = d.join("config");
        std::fs::write(&p, "a = 1\ntailnet-allow = dirac pauli\nb = 2\n").unwrap();
        let (code, _) = go(&["deny", "Dirac"], &p, "\n");
        assert_eq!(code, 0);
        assert_eq!(std::fs::read_to_string(&p).unwrap(), "a = 1\ntailnet-allow = pauli\nb = 2\n");
        let (code, shown) = go(&["deny", "pauli"], &p, "\n");
        assert_eq!(code, 0);
        assert!(shown.contains("(empty: nobody)"), "{shown}");
        let t = std::fs::read_to_string(&p).unwrap();
        assert!(allowed(&t).is_empty() && t.starts_with("a = 1\n") && t.ends_with("b = 2\n"), "{t}");
    }

    #[test]
    fn deny_of_a_missing_name_changes_nothing_and_says_so() {
        let d = dir("missing");
        let p = d.join("config");
        std::fs::write(&p, "tailnet-allow = dirac\n").unwrap();
        let (code, shown) = go(&["deny", "pauli"], &p, "\n");
        assert_eq!(code, 1);
        assert!(shown.contains("not in the list; nothing changed"), "{shown}");
        assert_eq!(std::fs::read_to_string(&p).unwrap(), "tailnet-allow = dirac\n");
        let none = d.join("absent");
        let (code, _) = go(&["deny", "pauli"], &none, "\n");
        assert_eq!(code, 1);
        assert!(!none.exists());
    }

    #[test]
    fn allow_makes_the_file_when_there_is_none_and_list_shows_the_mode() {
        let d = dir("new");
        let p = d.join("sub").join("config");
        let (code, _) = go(&["allow", "dirac"], &p, "\n");
        assert_eq!(code, 0);
        assert_eq!(std::fs::read_to_string(&p).unwrap(), "tailnet-allow = dirac\n");
        let (code, shown) = go(&["list"], &p, "");
        assert_eq!(code, 0);
        assert!(shown.contains("tailnet-listen: off") && shown.contains("  dirac\n"), "{shown}");
        std::fs::write(&p, "tailnet-listen = observe\n").unwrap();
        let (_, shown) = go(&["list"], &p, "");
        assert!(shown.contains("tailnet-listen: observe") && shown.contains("nobody may connect"), "{shown}");
    }
}
