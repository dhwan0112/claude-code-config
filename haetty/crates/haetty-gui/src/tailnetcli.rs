use std::io::{BufRead, Write};
use std::path::Path;

use haetty_cc::json::Json;
use haetty_daemon::tailnet::{entry_right, entry_text, split_entry, Right};

use crate::config_edit::{read_value, ConfigFile};

pub const TAILNET_USAGE: &str = "usage: haetty tailnet allow NAME [--view | --input] | deny NAME | list";

const KEY: &str = "tailnet-allow";

#[derive(Debug, PartialEq, Eq)]
pub enum Action {
    Allow(String, Right),
    Deny(String),
    List,
}

pub fn node_name(word: &str) -> Result<String, String> {
    if word.starts_with('-') {
        return Err(format!("{word:?}: give one node name, as Tailscale shows it"));
    }
    let names = haetty_daemon::tailnet::parse_allow(word);
    match names.as_slice() {
        [one] if !word.contains(|c: char| c == ',' || c == '=' || c == '/' || c.is_whitespace()) => Ok(one.clone()),
        _ => Err(format!("{word:?}: give one node name, as Tailscale shows it")),
    }
}

fn right_flag(word: &str) -> Option<Right> {
    match word {
        "--view" => Some(Right::View),
        "--input" => Some(Right::Input),
        _ => None,
    }
}

pub fn parse(args: &[String]) -> Result<Action, String> {
    match args {
        [c] if c == "list" => Ok(Action::List),
        [c, n] if c == "allow" => node_name(n).map(|n| Action::Allow(n, Right::Input)),
        [c, n, f] | [c, f, n] if c == "allow" && right_flag(f).is_some() && right_flag(n).is_none() => {
            node_name(n).map(|n| Action::Allow(n, right_flag(f).unwrap_or(Right::Input)))
        }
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

pub enum Found {
    One(String),
    NotThere,
    Several,
}

pub fn lookup(status: &str, name: &str) -> Found {
    let Ok(j) = Json::parse(status) else { return Found::NotThere };
    let Some(Json::Obj(peers)) = j.get("Peer") else { return Found::NotThere };
    let mut ids: Vec<String> = peers
        .iter()
        .filter(|(_, p)| {
            let dns = p.get("DNSName").and_then(Json::str).unwrap_or_default().trim_end_matches('.').to_lowercase();
            let host = p.get("HostName").and_then(Json::str).unwrap_or_default().to_lowercase();
            dns == name || (!dns.is_empty() && dns.split('.').next() == Some(name)) || (dns.is_empty() && host == name)
        })
        .filter_map(|(_, p)| p.get("ID").and_then(Json::str).filter(|i| !i.is_empty()).map(str::to_string))
        .collect();
    ids.sort();
    ids.dedup();
    match ids.len() {
        0 => Found::NotThere,
        1 => Found::One(ids.remove(0)),
        _ => Found::Several,
    }
}

pub fn entry_name(entry: &str) -> &str {
    split_entry(entry).0
}

pub fn pin_of(entry: &str) -> Option<&str> {
    split_entry(entry).1
}

pub fn changed(names: &[String], action: &Action, entry: &str) -> Option<Vec<String>> {
    let mut next = names.to_vec();
    match action {
        Action::Allow(n, _) => {
            next.retain(|x| entry_name(x) != n);
            next.push(entry.to_string());
        }
        Action::Deny(n) => next.retain(|x| entry_name(x) != n),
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
        names
            .iter()
            .map(|n| {
                let right = entry_right(n).word();
                match pin_of(n) {
                    Some(id) => format!("  {}  {right}  pinned to StableID {id}\n", entry_name(n)),
                    None => {
                        format!("  {}  {right}  not pinned: any device of your own with this name\n", entry_name(n))
                    }
                }
            })
            .collect()
    };
    format!("tailnet-listen: {}\ntailnet-allow ({}):\n{shown}", listen_mode(text), path.display())
}

pub fn applies_note() -> &'static str {
    "The running daemon reads the config again every 30 s and applies the new list to admissions after that; nothing is restarted."
}

pub fn deny_note() -> &'static str {
    "Connections of this device that are open now end within 30 s."
}

fn value_of(names: &[String]) -> String {
    names.join(", ")
}

pub fn run(args: &[String], input: &mut dyn BufRead, out: &mut dyn Write, path: &Path) -> i32 {
    run_with(args, input, out, path, &crate::tsfind::read_status)
}

pub fn run_with(
    args: &[String],
    input: &mut dyn BufRead,
    out: &mut dyn Write,
    path: &Path,
    status: &dyn Fn() -> Option<String>,
) -> i32 {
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
        Action::Allow(n, _) => ("allow", n),
        Action::Deny(n) => ("deny", n),
    };
    let mut note = String::new();
    let entry = match &action {
        Action::Allow(n, right) => {
            let held = names.iter().find(|x| entry_name(x) == n);
            let pin = match (status().map_or(Found::NotThere, |t| lookup(&t, n)), held) {
                (Found::Several, _) => {
                    let _ = writeln!(out, "haetty tailnet allow {n}: more than one device in `tailscale status` has this name; remove the old one in the Tailscale admin console first");
                    return 1;
                }
                (Found::One(id), Some(h)) if pin_of(h).is_some_and(|p| p != id) => {
                    let _ = writeln!(out, "haetty tailnet allow {n}: {n} is allowed with another StableID than the device that has this name now; if the old device is gone, `haetty tailnet deny {n}` first");
                    return 1;
                }
                (Found::One(id), _) => Some(id),
                (Found::NotThere, Some(h)) => pin_of(h).map(str::to_string),
                (Found::NotThere, None) => {
                    note = format!("\n  {n} is not in `tailscale status` on this machine (offline or unknown), so the entry is NOT pinned: any device of your own that gets this name would be accepted. Run this again when {n} is online to pin it.");
                    None
                }
            };
            entry_text(n, pin.as_deref(), *right)
        }
        Action::Deny(n) => n.clone(),
        Action::List => String::new(),
    };
    let Some(next) = changed(&names, &action, &entry) else {
        let why = if verb == "allow" { "already allowed" } else { "not in the list" };
        let _ = writeln!(out, "haetty tailnet {verb} {name}: {name} is {why}; nothing changed");
        return if verb == "allow" { 0 } else { 1 };
    };
    let shown = if next.is_empty() { "(empty: nobody)".to_string() } else { value_of(&next) };
    let _ = writeln!(
        out,
        "haetty tailnet {verb} {name}\n  file:    {}\n  before:  {}\n  writes:  {KEY} = {shown}{note}\n  Other lines stay as they are; a backup is made once.",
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
            if verb == "deny" {
                let _ = writeln!(out, "{}", deny_note());
            }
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
        go_with(a, path, input, None)
    }

    fn go_with(a: &[&str], path: &Path, input: &str, status: Option<&str>) -> (i32, String) {
        let mut out = Vec::new();
        let code = run_with(&args(a), &mut input.as_bytes(), &mut out, path, &|| status.map(str::to_string));
        (code, String::from_utf8(out).unwrap())
    }

    const STATUS: &str = r#"{"Self":{"ID":"nSELFCNTRL","DNSName":"kramers.tail1.ts.net.","HostName":"kramers"},"Peer":{
        "nodekey:a":{"ID":"nPauli1CNTRL","HostName":"Pauli","DNSName":"pauli.tail1.ts.net.","Online":true},
        "nodekey:b":{"ID":"nDiracCNTRL","HostName":"dirac","DNSName":"dirac.tail1.ts.net.","Online":false},
        "nodekey:c":{"ID":"nOldCNTRL","HostName":"twin","DNSName":"twin.tail1.ts.net."},
        "nodekey:d":{"ID":"nNewCNTRL","HostName":"twin","DNSName":"twin.tail1.ts.net."}}}"#;

    #[test]
    fn the_words_are_parsed_and_names_are_lower_cased() {
        assert_eq!(parse(&args(&["allow", "Pauli."])), Ok(Action::Allow("pauli".into(), Right::Input)));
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
        assert!(shown.contains("open now end within 30 s"), "{shown}");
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
        assert!(shown.contains("tailnet-listen: off") && shown.contains("  dirac  input  not pinned"), "{shown}");
        std::fs::write(&p, "tailnet-listen = observe\n").unwrap();
        let (_, shown) = go(&["list"], &p, "");
        assert!(shown.contains("tailnet-listen: observe") && shown.contains("nobody may connect"), "{shown}");
    }

    #[test]
    fn allow_pins_the_stable_id_of_the_device_in_the_status_and_says_which_field_it_used() {
        let d = dir("pin");
        let p = d.join("config");
        std::fs::write(&p, "tailnet-allow = dirac\nfont-size = 11\n").unwrap();
        let (code, shown) = go_with(&["allow", "Pauli"], &p, "\n", Some(STATUS));
        assert_eq!(code, 0, "{shown}");
        assert!(shown.contains("writes:  tailnet-allow = dirac, pauli=nPauli1CNTRL"), "{shown}");
        assert!(!shown.contains("NOT pinned"), "{shown}");
        assert_eq!(std::fs::read_to_string(&p).unwrap(), "tailnet-allow = dirac, pauli=nPauli1CNTRL\nfont-size = 11\n");
        let (code, shown) = go_with(&["allow", "pauli"], &p, "\n", Some(STATUS));
        assert_eq!(code, 0);
        assert!(shown.contains("already allowed"), "{shown}");
    }

    #[test]
    fn a_bare_entry_is_pinned_when_the_device_is_found_and_stays_bare_when_it_is_not() {
        let d = dir("upgrade");
        let p = d.join("config");
        std::fs::write(&p, "tailnet-allow = dirac, pauli\n").unwrap();
        let (code, _) = go_with(&["allow", "dirac"], &p, "\n", Some(STATUS));
        assert_eq!(code, 0);
        assert_eq!(allowed(&std::fs::read_to_string(&p).unwrap()), ["dirac=nDiracCNTRL", "pauli"]);
        let (code, shown) = go_with(&["allow", "pauli"], &p, "\n", None);
        assert_eq!(code, 0);
        assert!(shown.contains("already allowed"), "{shown}");
        assert_eq!(allowed(&std::fs::read_to_string(&p).unwrap()), ["dirac=nDiracCNTRL", "pauli"]);
    }

    #[test]
    fn a_device_that_is_not_in_the_status_is_written_bare_only_after_enter_and_the_text_says_it_is_not_pinned() {
        let d = dir("unpinned");
        let p = d.join("config");
        std::fs::write(&p, "tailnet-allow = dirac\n").unwrap();
        for status in [None, Some(STATUS)] {
            let (code, shown) = go_with(&["allow", "phone"], &p, "n\n", status);
            assert_eq!(code, 1, "{shown}");
            assert!(shown.contains("NOT pinned") && shown.contains("not in `tailscale status`"), "{shown}");
            assert_eq!(std::fs::read_to_string(&p).unwrap(), "tailnet-allow = dirac\n");
        }
        let (code, shown) = go_with(&["allow", "phone"], &p, "\n", Some(STATUS));
        assert_eq!(code, 0, "{shown}");
        assert_eq!(std::fs::read_to_string(&p).unwrap(), "tailnet-allow = dirac, phone\n");
    }

    #[test]
    fn a_name_of_two_devices_is_not_pinned_and_a_changed_stable_id_needs_a_deny_first() {
        let d = dir("twice");
        let p = d.join("config");
        std::fs::write(&p, "tailnet-allow = pauli=nOldPauliCNTRL\n").unwrap();
        let (code, shown) = go_with(&["allow", "twin"], &p, "\n", Some(STATUS));
        assert_eq!(code, 1);
        assert!(shown.contains("more than one device"), "{shown}");
        let (code, shown) = go_with(&["allow", "pauli"], &p, "\n", Some(STATUS));
        assert_eq!(code, 1);
        assert!(shown.contains("another StableID") && shown.contains("deny pauli"), "{shown}");
        assert_eq!(std::fs::read_to_string(&p).unwrap(), "tailnet-allow = pauli=nOldPauliCNTRL\n");
    }

    #[test]
    fn deny_removes_a_pinned_or_a_bare_entry_by_its_name_and_a_pin_is_no_node_name() {
        let d = dir("denypin");
        let p = d.join("config");
        std::fs::write(&p, "tailnet-allow = dirac, pauli=nPauli1CNTRL, phone\n").unwrap();
        let (code, _) = go(&["deny", "Pauli"], &p, "\n");
        assert_eq!(code, 0);
        assert_eq!(allowed(&std::fs::read_to_string(&p).unwrap()), ["dirac", "phone"]);
        assert!(parse(&args(&["deny", "pauli=nPauli1CNTRL"])).is_err());
        assert!(parse(&args(&["allow", "pauli=nPauli1CNTRL"])).is_err());
    }

    #[test]
    fn list_shows_which_entries_are_pinned() {
        let d = dir("listpin");
        let p = d.join("config");
        std::fs::write(&p, "tailnet-allow = dirac, pauli=nPauli1CNTRL\n").unwrap();
        let (code, shown) = go(&["list"], &p, "");
        assert_eq!(code, 0);
        assert!(shown.contains("  dirac  input  not pinned"), "{shown}");
        assert!(shown.contains("  pauli  input  pinned to StableID nPauli1CNTRL\n"), "{shown}");
    }

    #[test]
    fn the_right_is_a_flag_before_or_after_the_name_and_without_one_it_is_input() {
        assert_eq!(parse(&args(&["allow", "Pauli", "--view"])), Ok(Action::Allow("pauli".into(), Right::View)));
        assert_eq!(parse(&args(&["allow", "--view", "pauli"])), Ok(Action::Allow("pauli".into(), Right::View)));
        assert_eq!(parse(&args(&["allow", "pauli", "--input"])), Ok(Action::Allow("pauli".into(), Right::Input)));
        assert_eq!(parse(&args(&["allow", "--input", "pauli"])), Ok(Action::Allow("pauli".into(), Right::Input)));
        assert_eq!(parse(&args(&["allow", "pauli"])), Ok(Action::Allow("pauli".into(), Right::Input)));
        for bad in [
            &["allow", "pauli", "--edit"][..],
            &["allow", "--view", "--input"],
            &["allow", "--view"],
            &["allow", "pauli", "--view", "--input"],
            &["deny", "pauli", "--view"],
            &["list", "--view"],
            &["allow", "pauli/view"],
            &["allow", "pauli/view", "--input"],
            &["allow", "--view", "pauli/input"],
            &["deny", "pauli/view"],
        ] {
            assert!(parse(&args(bad)).is_err(), "{bad:?}");
        }
        assert!(TAILNET_USAGE.contains("[--view | --input]"));
    }

    #[test]
    fn allow_with_view_writes_the_pinned_view_entry_and_list_shows_the_right() {
        let d = dir("view");
        let p = d.join("config");
        std::fs::write(
            &p,
            "tailnet-allow = dirac
",
        )
        .unwrap();
        let (code, shown) = go_with(&["allow", "pauli", "--view"], &p, "\n", Some(STATUS));
        assert_eq!(code, 0, "{shown}");
        assert!(shown.contains("writes:  tailnet-allow = dirac, pauli=nPauli1CNTRL/view"), "{shown}");
        assert_eq!(std::fs::read_to_string(&p).unwrap(), "tailnet-allow = dirac, pauli=nPauli1CNTRL/view\n");
        let (_, shown) = go(&["list"], &p, "");
        assert!(shown.contains("  dirac  input  not pinned"), "{shown}");
        assert!(shown.contains("  pauli  view  pinned to StableID nPauli1CNTRL\n"), "{shown}");
        let (code, shown) = go_with(&["allow", "pauli", "--view"], &p, "\n", Some(STATUS));
        assert_eq!(code, 0);
        assert!(shown.contains("already allowed"), "{shown}");
    }

    #[test]
    fn allow_with_input_replaces_a_view_entry_and_keeps_its_pin() {
        let d = dir("upgrade-right");
        let p = d.join("config");
        std::fs::write(&p, "tailnet-allow = pauli=nPauli1CNTRL/view\n").unwrap();
        let (code, shown) = go_with(&["allow", "pauli", "--input"], &p, "\n", None);
        assert_eq!(code, 0, "{shown}");
        assert_eq!(std::fs::read_to_string(&p).unwrap(), "tailnet-allow = pauli=nPauli1CNTRL\n");
        let (code, _) = go_with(&["allow", "pauli", "--view"], &p, "\n", None);
        assert_eq!(code, 0);
        assert_eq!(std::fs::read_to_string(&p).unwrap(), "tailnet-allow = pauli=nPauli1CNTRL/view\n");
    }

    #[test]
    fn an_unpinned_view_entry_is_written_with_the_note_and_deny_removes_a_view_entry_by_name() {
        let d = dir("view-unpinned");
        let p = d.join("config");
        let (code, shown) = go_with(&["allow", "phone", "--view"], &p, "\n", None);
        assert_eq!(code, 0, "{shown}");
        assert!(shown.contains("NOT pinned"), "{shown}");
        assert_eq!(std::fs::read_to_string(&p).unwrap(), "tailnet-allow = phone/view\n");
        let (code, _) = go(&["deny", "phone"], &p, "\n");
        assert_eq!(code, 0);
        assert!(allowed(&std::fs::read_to_string(&p).unwrap()).is_empty());
    }

    #[test]
    fn a_cancelled_view_allow_writes_nothing() {
        let d = dir("view-cancel");
        let p = d.join("config");
        std::fs::write(&p, "tailnet-allow = dirac\n").unwrap();
        let (code, shown) = go_with(&["allow", "pauli", "--view"], &p, "n\n", Some(STATUS));
        assert_eq!(code, 1);
        assert!(shown.contains("cancelled"), "{shown}");
        assert_eq!(std::fs::read_to_string(&p).unwrap(), "tailnet-allow = dirac\n");
    }

    #[test]
    fn the_stable_id_is_the_id_field_of_a_peer_found_by_its_dns_label_or_host_name() {
        assert!(matches!(lookup(STATUS, "pauli"), Found::One(i) if i == "nPauli1CNTRL"));
        assert!(matches!(lookup(STATUS, "pauli.tail1.ts.net"), Found::One(_)));
        assert!(matches!(lookup(STATUS, "kramers"), Found::NotThere), "this machine is not a peer");
        assert!(matches!(lookup("not json", "pauli"), Found::NotThere));
        let no_dns = r#"{"Peer":{"k":{"ID":"nHostCNTRL","HostName":"Phone","DNSName":""}}}"#;
        assert!(matches!(lookup(no_dns, "phone"), Found::One(i) if i == "nHostCNTRL"));
    }
}
