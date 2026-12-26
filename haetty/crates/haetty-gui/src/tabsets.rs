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
    pub pane: u8,
    pub width: Option<u16>,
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

#[cfg(test)]
pub fn format(name: &str, tabs: &[SavedTab]) -> String {
    format_with(name, tabs, None)
}

pub fn format_with(name: &str, tabs: &[SavedTab], layout: Option<&str>) -> String {
    let mut s = format!(
        "# haetty tabs \"{name}\": {} tab(s). Columns: name, folder, program, args (U+001F-separated), Claude Code session id, active, custom name, claude's arguments (U+001F-separated), host, remote session, tailnet address, pane (0 or 1), width (empty: automatic)\n",
        tabs.len()
    );
    if let Some(l) = layout {
        s.push_str(&format!("#layout {l}\n"));
    }
    for t in tabs {
        let args: Vec<String> = t.args.iter().map(|a| esc(a)).collect();
        let claude_args: Vec<String> = t.claude_args.iter().map(|a| esc(a)).collect();
        s.push_str(&format!(
            "{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\n",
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
            esc(&t.ts),
            u8::from(t.pane == 1),
            t.width.map(|w| w.to_string()).unwrap_or_default()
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
                pane: f.get(11).and_then(|p| p.trim().parse::<u8>().ok()).filter(|p| *p <= 1).unwrap_or(0),
                width: f.get(12).and_then(|w| parse_width(w)),
            })
        })
        .collect()
}

fn parse_width(w: &str) -> Option<u16> {
    w.trim().parse::<u16>().ok().filter(|w| usize::from(*w) >= crate::tabwidth::MIN)
}

pub fn layout_of(text: &str) -> Option<String> {
    text.lines().find_map(|l| l.strip_prefix("#layout ")).map(str::to_string)
}

pub fn save(dir: &Path, name: &str, tabs: &[SavedTab]) -> io::Result<()> {
    save_with(dir, name, tabs, None)
}

pub fn save_with(dir: &Path, name: &str, tabs: &[SavedTab], layout: Option<&str>) -> io::Result<()> {
    std::fs::create_dir_all(dir)?;
    let p = path(dir, name);
    let text = format_with(name, tabs, layout);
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

pub fn load_with(dir: &Path, name: &str) -> (Vec<SavedTab>, Option<String>) {
    match std::fs::read_to_string(path(dir, name)) {
        Ok(t) => (parse(&t), layout_of(&t)),
        Err(_) => (vec![], None),
    }
}

fn plain_dir(p: &str) -> String {
    haetty_proto::paths::osc7_folder(p).trim_end_matches('/').to_string()
}

pub fn not_live(saved: &[SavedTab], live: &[SessionInfo]) -> Vec<SavedTab> {
    saved.iter().zip(matched(saved, live)).filter(|(_, m)| m.is_none()).map(|(t, _)| t.clone()).collect()
}

pub fn matched(saved: &[SavedTab], live: &[SessionInfo]) -> Vec<Option<String>> {
    let mut free: Vec<&SessionInfo> = live.iter().filter(|s| s.state == SessionState::Running).collect();
    let mut out = vec![];
    for t in saved {
        if !t.host.is_empty() {
            out.push(None);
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
        out.push(hit.map(|i| free.remove(i).id.clone()));
    }
    out
}

pub fn shell_resume(t: &SavedTab, projects: &Path, with_args: bool) -> Option<(String, String)> {
    let folder = haetty_cc::resume::folder_in(projects, &t.cwd, &t.claude_session)?;
    let args = if with_args { t.claude_args.as_slice() } else { &[] };
    let shell = haetty_cc::launch::LineShell::of(&t.program);
    Some((folder, haetty_cc::launch::resume_line_for(shell, args, &t.claude_session)))
}

pub fn rotate_last(dir: &Path) -> (Vec<SavedTab>, Option<String>) {
    let (tabs, layout) = load_with(dir, "last");
    if !tabs.is_empty() {
        let _ = save_with(dir, "previous", &tabs, layout.as_deref());
    }
    let _ = std::fs::remove_file(path(dir, "last"));
    (tabs, layout)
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
            pane: u8::from(name.starts_with("two")),
            width: name.starts_with("two").then_some(44),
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
            pane: 0,
            width: None,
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
        assert_eq!(rotate_last(&d), (tabs.clone(), None));
        assert!(load(&d, "last").is_none());
        assert_eq!(load(&d, "previous").unwrap(), tabs);
        assert!(rotate_last(&d).0.is_empty());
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
            pane: 0,
            width: None,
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
    fn each_saved_row_names_the_running_session_it_matched_once() {
        let row = |prog: &str, sid: &str, pane: u8| SavedTab {
            cwd: "/home".into(),
            program: prog.into(),
            claude_session: sid.into(),
            pane,
            ..SavedTab::default()
        };
        let saved = vec![row("bash", "", 0), row("claude", "aaa", 1), row("bash", "", 1), row("bash", "", 0)];
        let with_id = |id: &str, s: SessionInfo| SessionInfo { id: id.into(), ..s };
        let live = vec![
            with_id("s1", live("bash", &[], "/home", "", true)),
            with_id("s2", live("claude", &[], "/p", "aaa", true)),
            with_id("s3", live("bash", &[], "/home", "", true)),
            with_id("s4", live("bash", &[], "/home", "", false)),
        ];
        let m = matched(&saved, &live);
        assert_eq!(m, [Some("s1".into()), Some("s2".into()), Some("s3".into()), None]);
        assert_eq!(not_live(&saved, &live), [saved[3].clone()]);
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

    const LAYOUT: &str = "cols=0,0.5,1 rows=0,1 cells=0,0,1,1;1,0,2,1 focus=1";

    #[test]
    fn the_pane_column_round_trips_and_the_header_names_it() {
        let tabs = vec![t("one", false), t("two", true), SavedTab { pane: 1, ..t("three", false) }];
        let text = format("last", &tabs);
        assert!(text.lines().next().unwrap().ends_with("tailnet address, pane (0 or 1), width (empty: automatic)"));
        assert!(text.lines().nth(1).unwrap().ends_with("\t0\t"));
        assert_eq!(parse(&text).iter().map(|t| t.pane).collect::<Vec<_>>(), [0, 1, 1]);
        assert_eq!(parse(&text), tabs);
    }

    #[test]
    fn old_files_load_with_pane_zero_and_bad_values_too() {
        let eleven = "n\t/p\tclaude\t\tsid\t1\t0\t\tme@h\tr1\t100.64.0.2\n";
        assert_eq!(parse(eleven)[0].pane, 0);
        assert_eq!(parse(eleven)[0].host, "me@h");
        assert_eq!(parse("n\t/p\tclaude\t\tsid\t1\t0\n")[0].pane, 0);
        for bad in ["2", "x", "", "-1", "300"] {
            assert_eq!(parse(&eleven.replace('\n', &format!("\t{bad}\n")))[0].pane, 0, "{bad:?}");
        }
        assert_eq!(parse(&eleven.replace('\n', "\t1\n"))[0].pane, 1);
    }

    #[test]
    fn manual_widths_round_trip_and_automatic_ones_stay_empty() {
        let tabs = vec![
            t("one", false),
            SavedTab { width: Some(30), ..t("two", true) },
            SavedTab { width: Some(u16::MAX), ..t("three", false) },
        ];
        let text = format("last", &tabs);
        let lines: Vec<&str> = text.lines().skip(1).collect();
        assert!(lines.iter().all(|l| l.split('\t').count() == 13), "{text}");
        assert!(lines[0].ends_with("\t0\t") && lines[1].ends_with("\t1\t30"), "{text}");
        assert_eq!(parse(&text), tabs);
        assert_eq!(parse(&text).iter().map(|t| t.width).collect::<Vec<_>>(), [None, Some(30), Some(u16::MAX)]);
        let d = haetty_testkit::run_dir("tabsets-width");
        save_with(&d, "last", &tabs, Some(LAYOUT)).unwrap();
        assert_eq!(rotate_last(&d), (tabs.clone(), Some(LAYOUT.to_string())));
        assert_eq!(load(&d, "previous").unwrap(), tabs);
        push_closed(&d, tabs[1].clone()).unwrap();
        assert_eq!(load(&d, CLOSED).unwrap()[0].width, Some(30), "a closed tab keeps its width");
        haetty_testkit::remove_dir_all(&d);
    }

    #[test]
    fn a_file_without_the_width_column_reads_as_automatic_and_garbage_too() {
        let twelve = "n\t/p\tclaude\t\tsid\t1\t0\t\tme@h\tr1\t100.64.0.2\t1\n";
        let old = parse(twelve);
        assert_eq!((old[0].width, old[0].pane, old[0].host.as_str()), (None, 1, "me@h"));
        assert_eq!(parse("n\t/p\tclaude\t\tsid\t1\n")[0].width, None);
        for bad in ["", "x", "-1", "0", "5", "70000", "3.5", "1e2"] {
            assert_eq!(parse(&twelve.replace('\n', &format!("\t{bad}\n")))[0].width, None, "{bad:?}");
        }
        assert_eq!(parse(&twelve.replace('\n', "\t6\n"))[0].width, Some(6));
        assert_eq!(parse(&twelve.replace('\n', "\t 40 \n"))[0].width, Some(40));
        let later = parse(&twelve.replace('\n', "\t40\tfuture\n"));
        assert_eq!((later[0].width, later[0].pane), (Some(40), 1), "a column after it is ignored");
    }

    #[test]
    fn an_older_reader_by_position_sees_the_same_twelve_columns() {
        let tabs = vec![SavedTab { width: Some(30), ..t("two", true) }];
        let text = format("last", &tabs);
        let line = text.lines().nth(1).unwrap();
        let f: Vec<&str> = line.split('\t').collect();
        let auto = format("last", &[SavedTab { width: None, ..tabs[0].clone() }]);
        let g: Vec<&str> = auto.lines().nth(1).unwrap().split('\t').collect();
        assert_eq!(f[..12], g[..12], "the first twelve columns do not depend on the width");
        assert_eq!((f[11], f[12], g[12]), ("1", "30", ""));
    }

    #[test]
    fn a_layout_line_is_skipped_by_parse_and_read_by_layout_of() {
        let tabs = vec![t("one", false), SavedTab { pane: 1, ..t("two", true) }];
        let text = format_with("last", &tabs, Some(LAYOUT));
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines[1], format!("#layout {LAYOUT}"));
        assert_eq!(layout_of(&text).as_deref(), Some(LAYOUT));
        assert_eq!(parse(&text), tabs);
        assert_eq!(layout_of(&format("last", &tabs)), None);
        assert_eq!(format_with("last", &tabs, None), format("last", &tabs));
    }

    #[test]
    fn a_new_file_loads_every_tab_the_way_an_older_reader_does() {
        let text = "# haetty tabs \"last\": 3 tab(s). Columns: x\n\
                    #layout cols=0,1 rows=0,0.5,1 cells=0,0,1,1;0,1,1,2 focus=0\n\
                    a\t/p\tzsh\t\t\t1\t0\t\t\t\t\t0\n\
                    b\t/q\tzsh\t\t\t0\t0\t\t\t\t\t1\n\
                    c\t/r\tzsh\t\t\t0\t0\t\t\t\t\t1\n";
        let tabs = parse(text);
        assert_eq!(tabs.iter().map(|t| t.name.as_str()).collect::<Vec<_>>(), ["a", "b", "c"]);
        assert!(tabs[0].active && !tabs[1].active);
        assert_eq!(tabs.iter().map(|t| t.cwd.as_str()).collect::<Vec<_>>(), ["/p", "/q", "/r"]);
    }

    #[test]
    fn rotation_keeps_the_layout_line_in_previous() {
        let d = haetty_testkit::run_dir("tabsets-layout");
        let tabs = vec![t("one", false), SavedTab { pane: 1, ..t("two", true) }];
        save_with(&d, "last", &tabs, Some(LAYOUT)).unwrap();
        assert_eq!(load_with(&d, "last"), (tabs.clone(), Some(LAYOUT.to_string())));
        assert_eq!(rotate_last(&d), (tabs.clone(), Some(LAYOUT.to_string())));
        assert!(load(&d, "last").is_none());
        assert_eq!(load_with(&d, "previous"), (tabs, Some(LAYOUT.to_string())));
        assert_eq!(rotate_last(&d), (vec![], None));
        assert_eq!(load_with(&d, "last"), (vec![], None));
        haetty_testkit::remove_dir_all(&d);
    }

    #[test]
    fn saving_the_same_tabs_and_layout_twice_does_not_rewrite() {
        let d = haetty_testkit::run_dir("tabsets-stable");
        let tabs = vec![t("one", false), SavedTab { pane: 1, ..t("two", true) }];
        save_with(&d, "last", &tabs, Some(LAYOUT)).unwrap();
        let p = path(&d, "last");
        let first = std::fs::read(&p).unwrap();
        let stamp = std::fs::metadata(&p).unwrap().modified().unwrap();
        std::thread::sleep(std::time::Duration::from_millis(30));
        save_with(&d, "last", &tabs, Some(LAYOUT)).unwrap();
        assert_eq!(std::fs::read(&p).unwrap(), first);
        assert_eq!(std::fs::metadata(&p).unwrap().modified().unwrap(), stamp);
        save_with(&d, "last", &tabs, None).unwrap();
        assert_ne!(std::fs::read(&p).unwrap(), first);
        haetty_testkit::remove_dir_all(&d);
    }
}
