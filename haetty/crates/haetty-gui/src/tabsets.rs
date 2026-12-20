use std::io;
use std::path::{Path, PathBuf};

use haetty_proto::wire::{SessionInfo, SessionState};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SavedTab {
    pub name: String,
    pub cwd: String,
    pub program: String,
    pub args: Vec<String>,
    pub claude_session: String,
    pub active: bool,
    pub custom: bool,
    pub claude_args: Vec<String>,
    pub host: String,
    pub remote_id: String,
    pub ts: String,
}

pub const CLOSED: &str = "closed";
pub const CLOSED_MAX: usize = 20;

pub fn push_closed(dir: &Path, mut tab: SavedTab) -> io::Result<()> {
    tab.active = false;
    let mut v = load(dir, CLOSED).unwrap_or_default();
    v.retain(|t| tab.claude_session.is_empty() || t.claude_session != tab.claude_session);
    v.insert(0, tab);
    v.truncate(CLOSED_MAX);
    save(dir, CLOSED, &v)
}

pub fn remove_closed(dir: &Path, tab: &SavedTab) -> io::Result<()> {
    let mut v = load(dir, CLOSED).unwrap_or_default();
    if let Some(i) = v.iter().position(|t| t == tab) {
        v.remove(i);
        save(dir, CLOSED, &v)?;
    }
    Ok(())
}

fn esc(s: &str) -> String {
    s.replace('\\', "\\\\").replace('\t', "\\t").replace('\n', "\\n").replace('\r', "\\r")
}

fn unesc(s: &str) -> String {
    let mut out = String::new();
    let mut it = s.chars();
    while let Some(c) = it.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match it.next() {
            Some('t') => out.push('\t'),
            Some('n') => out.push('\n'),
            Some('r') => out.push('\r'),
            Some(o) => out.push(o),
            None => out.push('\\'),
        }
    }
    out
}

pub fn dir() -> PathBuf {
    haetty_proto::paths::state_dir().join("tabs")
}

pub fn path(dir: &Path, name: &str) -> PathBuf {
    dir.join(format!("{name}.tsv"))
}

pub fn format(name: &str, tabs: &[SavedTab]) -> String {
    let mut s = format!(
        "# haetty tabs \"{name}\": {} tab(s). Columns: name, folder, program, args (U+001F-separated), Claude Code session id, active, custom name, claude's arguments (U+001F-separated), host, remote session, tailnet address\n",
        tabs.len()
    );
    for t in tabs {
        let args: Vec<String> = t.args.iter().map(|a| esc(a)).collect();
        let claude_args: Vec<String> = t.claude_args.iter().map(|a| esc(a)).collect();
        s.push_str(&format!(
            "{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\n",
            esc(&t.name),
            esc(&t.cwd),
            esc(&t.program),
            args.join("\u{1f}"),
            esc(&t.claude_session),
            u8::from(t.active),
            u8::from(t.custom),
            claude_args.join("\u{1f}"),
            esc(&t.host),
            esc(&t.remote_id),
            esc(&t.ts)
        ));
    }
    s
}

pub fn parse(text: &str) -> Vec<SavedTab> {
    text.lines()
        .filter(|l| !l.starts_with('#') && !l.trim().is_empty())
        .filter_map(|l| {
            let f: Vec<&str> = l.split('\t').collect();
            if f.len() < 6 || f[2].is_empty() {
                return None;
            }
            Some(SavedTab {
                name: unesc(f[0]),
                cwd: unesc(f[1]),
                program: unesc(f[2]),
                args: if f[3].is_empty() { vec![] } else { f[3].split('\u{1f}').map(unesc).collect() },
                claude_session: unesc(f[4]),
                active: f[5] == "1",
                custom: f.get(6) == Some(&"1"),
                claude_args: f
                    .get(7)
                    .filter(|a| !a.is_empty())
                    .map(|a| a.split('\u{1f}').map(unesc).collect())
                    .unwrap_or_default(),
                host: f.get(8).map(|h| unesc(h)).unwrap_or_default(),
                remote_id: f.get(9).map(|h| unesc(h)).unwrap_or_default(),
                ts: f.get(10).map(|h| unesc(h)).unwrap_or_default(),
            })
        })
        .collect()
}

pub fn save(dir: &Path, name: &str, tabs: &[SavedTab]) -> io::Result<()> {
    std::fs::create_dir_all(dir)?;
    let p = path(dir, name);
    let text = format(name, tabs);
    if std::fs::read_to_string(&p).is_ok_and(|old| old == text) {
        return Ok(());
    }
    let tmp = dir.join(format!(".{name}.tsv.tmp"));
    let mut o = std::fs::OpenOptions::new();
    o.write(true).create(true).truncate(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut o, 0o600);
    std::io::Write::write_all(&mut o.open(&tmp)?, text.as_bytes())?;
    #[cfg(unix)]
    std::fs::set_permissions(&tmp, std::os::unix::fs::PermissionsExt::from_mode(0o600))?;
    std::fs::rename(&tmp, &p)
}

pub fn load(dir: &Path, name: &str) -> Option<Vec<SavedTab>> {
    std::fs::read_to_string(path(dir, name)).ok().map(|t| parse(&t))
}

fn plain_dir(p: &str) -> String {
    haetty_proto::paths::osc7_folder(p).trim_end_matches('/').to_string()
}

pub fn not_live(saved: &[SavedTab], live: &[SessionInfo]) -> Vec<SavedTab> {
    let mut free: Vec<&SessionInfo> = live.iter().filter(|s| s.state == SessionState::Running).collect();
    let mut out = vec![];
    for t in saved {
        if !t.host.is_empty() {
            out.push(t.clone());
            continue;
        }
        let hit = if !t.claude_session.is_empty() {
            free.iter().position(|s| s.claude_session == t.claude_session)
        } else {
            let args = haetty_cc::resume::without_resume(&t.args);
            free.iter().position(|s| {
                s.program == t.program
                    && haetty_cc::resume::without_resume(&s.args) == args
                    && plain_dir(&s.cwd) == plain_dir(&t.cwd)
            })
        };
        match hit {
            Some(i) => {
                free.remove(i);
            }
            None => out.push(t.clone()),
        }
    }
    out
}

pub fn shell_resume(t: &SavedTab, projects: &Path, with_args: bool) -> Option<(String, String)> {
    let folder = haetty_cc::resume::folder_in(projects, &t.cwd, &t.claude_session)?;
    let args = if with_args { t.claude_args.as_slice() } else { &[] };
    let shell = haetty_cc::launch::LineShell::of(&t.program);
    Some((folder, haetty_cc::launch::resume_line_for(shell, args, &t.claude_session)))
}

pub fn rotate_last(dir: &Path) -> Vec<SavedTab> {
    let Some(tabs) = load(dir, "last") else { return vec![] };
    if !tabs.is_empty() {
        let _ = save(dir, "previous", &tabs);
    }
    let _ = std::fs::remove_file(path(dir, "last"));
    tabs
}

#[cfg(test)]
mod tests {
    use super::*;

    fn t(name: &str, active: bool) -> SavedTab {
        SavedTab {
            name: name.into(),
            cwd: "/tmp/a b\tc".into(),
            program: "claude".into(),
            args: vec!["--model".into(), "x\ty".into()],
            claude_session: "0f0fc5c9-9b5a-4538-81fb-def23b2a894b".into(),
            active,
            custom: name.starts_with("two"),
            claude_args: if name.starts_with("two") {
                vec!["--add-dir".into(), "/w/my dir 한글".into(), "--permission-mode=acceptEdits".into()]
            } else {
                vec![]
            },
            host: if name.starts_with("two") { "me@pauli".into() } else { String::new() },
            remote_id: if name.starts_with("two") { "19aa-3".into() } else { String::new() },
            ts: if name.starts_with("two") { "100.64.0.2".into() } else { String::new() },
        }
    }

    #[test]
    fn a_cmd_tab_whose_claude_ran_in_another_folder_resumes_there() {
        let d = haetty_testkit::run_dir("tabs-resume-folder");
        let projects = d.join("projects");
        let (system, work) = (d.join("system32"), d.join("wt-pw"));
        std::fs::create_dir_all(&system).unwrap();
        std::fs::create_dir_all(&work).unwrap();
        let (system, work) = (system.to_str().unwrap().to_string(), work.to_str().unwrap().to_string());
        let id = "b080398c-82e5-41a0-bb86-53768c4dff6a";
        let key = projects.join(haetty_cc::resume::project_key(&work));
        std::fs::create_dir_all(&key).unwrap();
        let line = format!(r#"{{"type":"user","cwd":"{}","message":{{"content":"hi"}}}}"#, work.replace('\\', "\\\\"));
        std::fs::write(key.join(format!("{id}.jsonl")), line + "\n").unwrap();
        let tab = SavedTab {
            name: "haetty Windows".into(),
            cwd: system.clone(),
            program: r"C:\WINDOWS\system32\cmd.exe".into(),
            args: vec![],
            claude_session: id.into(),
            active: true,
            custom: true,
            claude_args: vec!["--dangerously-skip-permissions".into()],
            host: String::new(),
            remote_id: String::new(),
            ts: String::new(),
        };
        let resume = format!("claude --dangerously-skip-permissions --resume {id}");
        assert_eq!(shell_resume(&tab, &projects, true), Some((work.clone(), resume)));
        assert_eq!(shell_resume(&tab, &projects, false), Some((work.clone(), format!("claude --resume {id}"))));
        std::fs::remove_dir_all(&work).unwrap();
        assert_eq!(shell_resume(&tab, &projects, true), None, "claude's folder is gone: the tab opens as saved");
        haetty_testkit::remove_dir_all(&d);
    }

    #[test]
    fn claude_arguments_survive_a_round_trip_and_old_files_have_none() {
        let tab = t("two-args", false);
        assert_eq!(parse(&format("x", std::slice::from_ref(&tab))), vec![tab.clone()]);
        let old = "a\t/p\tzsh\t\tsid\t0\t0\n";
        assert!(parse(old)[0].claude_args.is_empty(), "a file from before the column");
        let d = haetty_testkit::run_dir("tabs-mode");
        save(&d, "last", &[tab]).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            let mode = std::fs::metadata(path(&d, "last")).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode, 0o600, "the arguments are only the person's to read");
        }
        haetty_testkit::remove_dir_all(&d);
    }

    #[test]
    fn round_trip_escapes_and_rotation() {
        let tabs = vec![
            t("한글 탭", false),
            t("two\\x", true),
            SavedTab { args: vec![], claude_session: String::new(), ..t("three", false) },
        ];
        let text = format("last", &tabs);
        assert!(text.starts_with("# haetty tabs \"last\": 3 tab(s)"));
        assert_eq!(parse(&text), tabs);
        assert!(parse("# x\nbad line\n\t\t\t\t\t1\n").is_empty());
        let old = "n\t/p\tclaude\t\tsid\t1\n";
        assert!(!parse(old)[0].custom);
        assert!(parse(&text)[1].custom);
        let d = haetty_testkit::run_dir("tabsets");
        save(&d, "last", &tabs).unwrap();
        assert_eq!(rotate_last(&d), tabs);
        assert!(load(&d, "last").is_none());
        assert_eq!(load(&d, "previous").unwrap(), tabs);
        assert!(rotate_last(&d).is_empty());
        haetty_testkit::remove_dir_all(&d);
    }

    fn live(program: &str, args: &[&str], cwd: &str, claude: &str, running: bool) -> SessionInfo {
        SessionInfo {
            id: "x".into(),
            program: program.into(),
            title: String::new(),
            cwd: cwd.into(),
            state: if running { SessionState::Running } else { SessionState::Exited { code: Some(0) } },
            created_ms: 0,
            pid: None,
            cols: 80,
            rows: 24,
            args: args.iter().map(|s| s.to_string()).collect(),
            attached: 0,
            claude_session: claude.into(),
            attention: Default::default(),
            busy: false,
            turns: 0,
            background: 0,
            report: None,
            observable: false,
            scrollback: 0,
            messages: Default::default(),
            pty: String::new(),
        }
    }

    #[test]
    fn only_tabs_missing_from_the_daemon_are_restored() {
        let tab = |prog: &str, cwd: &str, sid: &str| SavedTab {
            name: "n".into(),
            cwd: cwd.into(),
            program: prog.into(),
            args: vec![],
            claude_session: sid.into(),
            active: false,
            custom: false,
            claude_args: vec![],
            host: String::new(),
            remote_id: String::new(),
            ts: String::new(),
        };
        let saved = vec![
            tab("claude", "/p", "aaa"),
            tab("claude", "/p", "bbb"),
            tab("bash", "/home", ""),
            tab("bash", "/home", ""),
        ];
        let live = vec![
            live("claude", &["--resume", "aaa"], "file://host/p/", "aaa", true),
            live("bash", &[], "file://host/home", "", true),
            live("bash", &[], "/home", "", false),
        ];
        let missing = not_live(&saved, &live);
        assert_eq!(
            missing.iter().map(|t| (t.program.as_str(), t.claude_session.as_str())).collect::<Vec<_>>(),
            [("claude", "bbb"), ("bash", "")]
        );
        assert_eq!(not_live(&saved, &[]).len(), 4);
    }

    #[test]
    fn closed_tabs_newest_first_twenty_one_per_conversation() {
        let d = haetty_testkit::run_dir("tabsets-closed");
        for i in 0..25 {
            let mut x = t(&format!("t{i}"), true);
            x.claude_session = if i % 2 == 0 { format!("s{i}") } else { String::new() };
            push_closed(&d, x).unwrap();
        }
        let v = load(&d, CLOSED).unwrap();
        assert_eq!(v.len(), CLOSED_MAX);
        assert_eq!((v[0].name.as_str(), v[19].name.as_str()), ("t24", "t5"));
        assert!(v.iter().all(|t| !t.active));
        let mut again = t("t10 again", false);
        again.claude_session = "s10".into();
        push_closed(&d, again.clone()).unwrap();
        let v = load(&d, CLOSED).unwrap();
        assert_eq!(v[0].name, "t10 again");
        assert_eq!(v.iter().filter(|t| t.claude_session == "s10").count(), 1);
        remove_closed(&d, &v[0]).unwrap();
        assert!(load(&d, CLOSED).unwrap().iter().all(|t| t.claude_session != "s10"));
        haetty_testkit::remove_dir_all(&d);
    }
}
