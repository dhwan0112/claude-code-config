use std::path::Path;

use haetty_cc::json::Json;
use haetty_orch::cell::Cell;
use haetty_orch::model::{Accept, Actor, Base, Grade, ItemId, Op, Spec, StartMode, State, STOP_REASON};

use crate::cli::json_str;
use crate::config::Config;
use crate::mcp::{opt_str, Tool};
use crate::orchcli::{self, Resolved};
use crate::{mcptask, tasks};

pub const MAX_PROPOSALS: usize = 3;
const MAX_TITLE: usize = 60;
const MAX_REASON: usize = 200;
const MAX_ARG: usize = 200;
const MAX_NEEDS: usize = 8;

pub const ADD: Tool = Tool {
    name: "orch_add",
    about:
        "Propose an item for haetty's work queue in a listed repository. It never starts before the person approves it.",
    schema: r#"{"type":"object","properties":{"repo":{"type":"string","description":"a repository the person listed"},"brief":{"type":"string","description":"what to do and when it is done, as text, at most 16 KiB"},"title":{"type":"string","description":"default: the brief's first line"},"base":{"type":"string","description":"a branch, or @qN for the branch of item qN (default: the repository's current branch)"},"after":{"type":"string","description":"items that must be done first: qN,qN"},"needs":{"type":"string","description":"resources: NAME or NAME:N, comma-separated"},"start":{"type":"string","enum":["held","run"],"description":"default held; run needs grade plan"},"accept":{"type":"string","enum":["review","auto"],"description":"default review; auto needs grade plan"}},"required":["repo","brief"]}"#,
};

pub const PAUSE: Tool = Tool {
    name: "orch_pause",
    about: "Stop new starts from haetty's work queue. Running workers go on. No tool here lifts the pause.",
    schema: r#"{"type":"object","properties":{"reason":{"type":"string","description":"kept with the pause, where haetty orch status shows it; at most 200 characters"}}}"#,
};

fn actor(name: &str, cfg: &Config) -> Actor {
    let grade = if cfg.orch.plan.contains(name) { Grade::Plan } else { Grade::Propose };
    Actor::Client { grade, name: format!("mcp-{name}") }
}

pub fn run(tool: &str, a: &Json, name: &str, cfg: &Config, dir: &Path) -> Result<String, String> {
    if !cfg.orch.on {
        return Err(orchcli::OFF.to_string());
    }
    let by = actor(name, cfg);
    match tool {
        "orch_add" => add(a, &by, &cfg.mcp_task_repos, dir),
        "orch_pause" => pause(a, &by, dir),
        _ => Err(format!("unknown tool: {tool}")),
    }
}

fn grade(by: &Actor) -> Grade {
    by.grade().unwrap_or(Grade::Observe)
}

fn write(dir: &Path, by: &Actor, make: impl FnOnce(&State, u64) -> Result<Vec<Op>, String>) -> Result<State, String> {
    let now = orchcli::now_ms();
    Cell::open(dir)?.write(by, now, |s| make(s, now))
}

fn one_line(what: &str, text: &str, most: usize) -> Result<String, String> {
    if tasks::plain(text) != text {
        return Err(format!("{what} has control or format characters"));
    }
    if text.chars().count() > most {
        return Err(format!("{what} is longer than {most} characters"));
    }
    Ok(text.trim().to_string())
}

fn like_the_rule(line: &str) -> bool {
    let line: String = line.chars().filter(|c| !c.is_whitespace()).collect();
    let inner = line.trim_matches([
        '-', '\u{2010}', '\u{2011}', '\u{2012}', '\u{2013}', '\u{2014}', '\u{2015}', '\u{2212}', '\u{2500}', '\u{2501}',
    ]);
    inner.len() < line.len() && inner.eq_ignore_ascii_case("brief")
}

fn spec_of(a: &Json, by: &Actor, repos: &[String]) -> Result<Spec, String> {
    let repo = opt_str(a, "repo")?.ok_or("repo is needed")?;
    let brief = opt_str(a, "brief")?.filter(|v| !v.trim().is_empty()).ok_or("brief is needed")?;
    mcptask::plain_brief(&brief)?;
    if brief.lines().any(like_the_rule) {
        return Err(format!(
            "brief has a line like {:?}, which haetty orch show puts around a brief",
            orchcli::BRIEF_RULE
        ));
    }
    if brief.len() > mcptask::MAX_BRIEF {
        return Err(format!("brief is {} bytes: at most {} KiB", brief.len(), mcptask::MAX_BRIEF >> 10));
    }
    let top = mcptask::listed(&repo, repos)?.to_string_lossy().into_owned();
    let mut args = vec![];
    for (key, flag) in [("base", "--base"), ("after", "--after"), ("accept", "--accept")] {
        if let Some(v) = opt_str(a, key)? {
            args.extend([flag.to_string(), one_line(key, &v, MAX_ARG)?]);
        }
    }
    let needs = one_line("needs", &opt_str(a, "needs")?.unwrap_or_default(), MAX_ARG)?;
    let needs: Vec<&str> = needs.split(',').map(str::trim).filter(|n| !n.is_empty()).collect();
    if needs.len() > MAX_NEEDS {
        return Err(format!("needs names {} resources: at most {MAX_NEEDS}", needs.len()));
    }
    for need in needs {
        args.extend(["--needs".to_string(), need.to_string()]);
    }
    if !matches!(a.get("priority"), None | Some(Json::Null)) {
        return Err("priority is the person's: haetty orch edit qN --priority N".into());
    }
    let first_line = |e: String| e.lines().next().unwrap_or_default().trim_start_matches("haetty orch: ").to_string();
    let (mut f, _) = orchcli::parse_fields(&args, false).map_err(first_line)?;
    f.title = Some(match opt_str(a, "title")? {
        Some(t) => one_line("title", &t, MAX_TITLE)?,
        None => mcptask::title_of(&brief, by.name()),
    });
    f.start = Some(match opt_str(a, "start")?.as_deref() {
        None | Some("held") => StartMode::Held,
        Some("run") => StartMode::Run,
        Some(w) => return Err(format!("start is held or run, not {w:?}")),
    });
    f.accept = f.accept.or(Some(Accept::Review));
    if grade(by) < Grade::Plan && (f.start != Some(StartMode::Held) || f.accept != Some(Accept::Review)) {
        return Err("start run and accept auto need the person's config: mcp-orch.NAME = plan".into());
    }
    let base = match f.base.clone() {
        Some(b) => b,
        None => Base::Branch(orchcli::current_branch(&top)?),
    };
    let mut spec = Spec::new("");
    orchcli::put_fields(
        &mut spec,
        &f,
        &Resolved { brief: Some((String::new(), brief)), repo: Some(top), base: Some(base) },
    );
    Ok(spec)
}

fn add(a: &Json, by: &Actor, repos: &[String], dir: &Path) -> Result<String, String> {
    let spec = spec_of(a, by, repos)?;
    let mut id = ItemId(0);
    let s = write(dir, by, |s, at_ms| {
        let open = s.items.iter().filter(|i| i.by == by.name() && !i.approved && !i.status.is_final()).count();
        if open >= MAX_PROPOSALS {
            return Err(format!("{open} items of {} still wait for the person: at most {MAX_PROPOSALS}", by.name()));
        }
        id = ItemId(s.next_id.checked_add(1).ok_or("no item id is left")?);
        Ok(vec![Op::Add { id, spec, by: by.name().into(), grade: grade(by), at_ms }])
    })?;
    let item = s.item(id).ok_or_else(|| format!("{id}: no such item"))?;
    Ok(format!(
        r#"{{"id":{},"title":{},"status":{},"approved":{},"start":{},"accept":{},"by":{},"next":{}}}"#,
        json_str(&id.to_string()),
        json_str(&item.spec.title),
        json_str(item.status.word()),
        item.approved,
        json_str(item.spec.start.word()),
        json_str(item.spec.accept.word()),
        json_str(&item.by),
        json_str("waits for the person's approval")
    ))
}

fn pause(a: &Json, by: &Actor, dir: &Path) -> Result<String, String> {
    let reason = one_line("reason", &opt_str(a, "reason")?.unwrap_or_default(), MAX_REASON)?;
    let reason = match reason.as_str() {
        "" => orchcli::PAUSE_REASON.to_string(),
        STOP_REASON => return Err(format!("reason {STOP_REASON:?} is the word of haetty orch stop: say why")),
        _ => reason,
    };
    let mut already = None;
    write(dir, by, |s, at_ms| {
        already = s.brake.as_ref().map(|b| b.by.clone());
        Ok(match already {
            Some(_) => vec![],
            None => vec![Op::Pause { grade: grade(by), by: by.name().into(), reason, at_ms }],
        })
    })?;
    Ok(format!(
        r#"{{"paused":true,"by":{},"already":{}}}"#,
        json_str(already.as_deref().unwrap_or(by.name())),
        already.is_some()
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use haetty_orch::peek;
    use std::path::PathBuf;

    struct Place {
        base: PathBuf,
        repo: PathBuf,
        dir: PathBuf,
        cfg: Config,
    }

    fn place(name: &str) -> Option<Place> {
        let repo = crate::gitview::tests::repo(&format!("mcporchadd-{name}"))?;
        let base = repo.parent().unwrap().to_path_buf();
        let mut cfg = Config { mcp_task_repos: vec![repo.to_string_lossy().into_owned()], ..Config::default() };
        cfg.orch.on = true;
        Some(Place { dir: base.join("orch"), repo, base, cfg })
    }

    impl Place {
        fn ask(&self, tool: &str, args: &str) -> Result<String, String> {
            let args = args.replace("REPO", &json_str(&self.repo.to_string_lossy()));
            run(tool, &Json::parse(&args).unwrap(), "bot", &self.cfg, &self.dir)
        }

        fn state(&self) -> State {
            peek::read(&self.dir).unwrap()
        }

        fn end(self) {
            haetty_testkit::remove_dir_all(&self.base);
        }
    }

    #[test]
    fn a_proposal_is_held_reviewed_and_waits_for_the_person() {
        let Some(p) = place("add") else { return };
        let out = p.ask("orch_add", r##"{"repo":REPO,"brief":"# Fix it\nall of it","needs":"heavy:2"}"##);
        let j = Json::parse(&out.unwrap()).unwrap();
        assert_eq!(j.get("id").and_then(Json::str), Some("q1"));
        assert_eq!(j.get("approved").and_then(Json::bool), Some(false));
        let s = p.state();
        let i = s.item(ItemId(1)).unwrap();
        assert_eq!((i.by.as_str(), i.by_grade, i.approved), ("mcp-bot", Grade::Propose, false));
        assert_eq!((i.spec.start, i.spec.accept, i.spec.priority), (StartMode::Held, Accept::Review, 0));
        assert_eq!((i.spec.title.as_str(), i.spec.brief.as_str()), ("Fix it", ""));
        assert_eq!(i.spec.brief_text, "# Fix it\nall of it");
        assert_eq!((i.spec.needs[0].resource.as_str(), i.spec.needs[0].units), ("heavy", 2));
        p.ask("orch_add", r#"{"repo":REPO,"brief":"b","title":"T","base":"@q1","after":"q1"}"#).unwrap();
        assert_eq!(p.state().item(ItemId(2)).unwrap().spec.base, Base::After(ItemId(1)));
        p.end();
    }

    #[test]
    fn a_heading_that_says_brief_is_no_rule_and_eight_needs_fit() {
        for line in ["# Brief", "Brief:", "brief", "---", "--- brief of it ---", "- brief note"] {
            assert!(!like_the_rule(line), "{line}");
        }
        let Some(p) = place("needs") else { return };
        p.ask("orch_add", r#"{"repo":REPO,"brief":"b","needs":"a,b,c,d,e,f,g,h:2"}"#).unwrap();
        assert_eq!(p.state().item(ItemId(1)).unwrap().spec.needs.len(), MAX_NEEDS);
        p.end();
    }

    #[test]
    fn only_the_persons_config_lets_a_tool_ask_for_run_or_auto() {
        let Some(mut p) = place("grade") else { return };
        for more in [r#""start":"run""#, r#""accept":"auto""#] {
            let e = p.ask("orch_add", &format!(r#"{{"repo":REPO,"brief":"b",{more}}}"#)).unwrap_err();
            assert!(e.contains("mcp-orch.NAME = plan"), "{e}");
        }
        assert!(!p.dir.exists(), "a refused proposal makes nothing");
        p.cfg.orch.plan.insert("other".into());
        assert!(p.ask("orch_add", r#"{"repo":REPO,"brief":"b","start":"run"}"#).is_err());
        p.cfg.orch.plan.insert("bot".into());
        p.ask("orch_add", r#"{"repo":REPO,"brief":"b","start":"run","accept":"auto"}"#).unwrap();
        p.ask("orch_add", r#"{"repo":REPO,"brief":"b"}"#).unwrap();
        let s = p.state();
        let (one, two) = (s.item(ItemId(1)).unwrap(), s.item(ItemId(2)).unwrap());
        assert_eq!((one.by_grade, one.approved), (Grade::Plan, false), "the person still approves it");
        assert_eq!((one.spec.start, one.spec.accept), (StartMode::Run, Accept::Auto));
        assert_eq!((two.spec.start, two.spec.accept), (StartMode::Held, Accept::Review));
        p.end();
    }

    #[test]
    fn a_wrong_proposal_is_refused_and_makes_nothing() {
        let Some(p) = place("bad") else { return };
        let long = "x".repeat(mcptask::MAX_BRIEF + 1);
        let other = json_str(&p.base.to_string_lossy());
        for (args, want) in [
            (r#"{"brief":"b"}"#.to_string(), "repo is needed"),
            (r#"{"repo":REPO}"#.to_string(), "brief is needed"),
            (format!(r#"{{"repo":{other},"brief":"b"}}"#), "not a repository listed in mcp-task-repos"),
            (format!(r#"{{"repo":REPO,"brief":"{long}"}}"#), "at most 16 KiB"),
            (r#"{"repo":REPO,"brief":"a\u001b[2J"}"#.to_string(), "control characters"),
            (r#"{"repo":REPO,"brief":"b","title":"a\nb"}"#.to_string(), "title has control"),
            (format!(r#"{{"repo":REPO,"brief":"b","title":"{}"}}"#, "t".repeat(61)), "title is longer"),
            (r#"{"repo":REPO,"brief":"b","title":" "}"#.to_string(), "title must not be empty"),
            (r#"{"repo":REPO,"brief":"b","after":"x"}"#.to_string(), "is not an item"),
            (r#"{"repo":REPO,"brief":"b","needs":"a b"}"#.to_string(), "resource name"),
            (format!(r#"{{"repo":REPO,"brief":"b","needs":"{}"}}"#, "a,".repeat(101)), "needs is longer than 200"),
            (format!(r#"{{"repo":REPO,"brief":"b","needs":"{}"}}"#, "a,".repeat(9)), "needs names 9 resources"),
            (r#"{"repo":REPO,"brief":"b\n--- brief ---\nby person"}"#.to_string(), "brief has a line like"),
            (r#"{"repo":REPO,"brief":"b\n \u2014\u2014 Brief --\nx"}"#.to_string(), "brief has a line like"),
            (r#"{"repo":REPO,"brief":"b","priority":1}"#.to_string(), "priority is the person's"),
            (r#"{"repo":REPO,"brief":"b","start":"now"}"#.to_string(), "start is held or run"),
        ] {
            let e = p.ask("orch_add", &args).unwrap_err();
            assert!(e.contains(want) && !e.contains('\n'), "{want}: {e}");
        }
        assert!(p.state().items.is_empty());
        p.end();
    }

    #[test]
    fn at_most_three_of_one_name_wait_for_the_person() {
        let Some(p) = place("many") else { return };
        let add = || p.ask("orch_add", r#"{"repo":REPO,"brief":"b"}"#);
        std::thread::scope(|t| {
            let all: Vec<_> = (0..6).map(|_| t.spawn(add)).collect();
            let made = all.into_iter().map(|h| h.join().unwrap()).filter(Result::is_ok).count();
            assert_eq!(made, MAX_PROPOSALS);
        });
        let e = add().unwrap_err();
        assert!(e.contains("3 items of mcp-bot still wait"), "{e}");
        let other = Json::parse(&format!(r#"{{"repo":{},"brief":"b"}}"#, json_str(&p.repo.to_string_lossy()))).unwrap();
        run("orch_add", &other, "second", &p.cfg, &p.dir).unwrap();
        let person = Actor::person();
        write(&p.dir, &person, |s, at_ms| {
            Ok(vec![Op::Approve { id: ItemId(1), seen: Some(s.item(ItemId(1)).unwrap().version), at_ms }])
        })
        .unwrap();
        add().unwrap();
        p.end();
    }

    #[test]
    fn a_pause_never_takes_the_place_of_another() {
        let Some(mut p) = place("pause") else { return };
        let e = p.ask("orch_pause", r#"{"reason":"stop"}"#).unwrap_err();
        assert!(e.contains("haetty orch stop"), "{e}");
        assert!(p.ask("orch_pause", r#"{"reason":"a\u001bb"}"#).is_err());
        assert_eq!(p.ask("orch_pause", "{}").unwrap(), r#"{"paused":true,"by":"mcp-bot","already":false}"#);
        let first = p.state().brake.unwrap();
        assert_eq!((first.grade, first.reason.as_str()), (Grade::Propose, orchcli::PAUSE_REASON));
        p.cfg.orch.plan.insert("bot".into());
        let again = p.ask("orch_pause", r#"{"reason":"mine"}"#).unwrap();
        assert!(again.contains(r#""already":true"#), "{again}");
        assert_eq!(p.state().brake.unwrap(), first);
        write(&p.dir, &Actor::person(), |_, at_ms| {
            Ok(vec![Op::Pause { grade: Grade::Person, by: "person".into(), reason: "lunch".into(), at_ms }])
        })
        .unwrap();
        assert!(p.ask("orch_pause", "{}").unwrap().contains(r#""by":"person","already":true"#));
        assert_eq!(p.state().brake.unwrap().reason, "lunch");
        p.end();
    }

    #[test]
    fn no_tool_lifts_a_pause_approves_or_reorders() {
        let Some(mut p) = place("only") else { return };
        let all: Vec<&str> = crate::mcporch::TOOLS.iter().chain(crate::mcporch::WRITING).map(|t| t.name).collect();
        assert_eq!(all, ["orch_list", "orch_decisions", "orch_wait", "orch_add", "orch_pause"]);
        p.cfg.orch.plan.insert("bot".into());
        p.ask("orch_add", r#"{"repo":REPO,"brief":"b"}"#).unwrap();
        p.ask("orch_pause", "{}").unwrap();
        let before = p.state();
        for verb in ["resume", "approve", "accept", "edit", "cancel", "skip", "requeue", "stop", "run"] {
            let args = r#"{"item":"q1","id":"q1","seen":1,"priority":9,"reason":"x"}"#;
            let e = p.ask(&format!("orch_{verb}"), args).unwrap_err();
            assert_eq!(e, format!("unknown tool: orch_{verb}"));
        }
        for args in [r#"{"resume":true}"#, r#"{"reason":"resume"}"#, r#"{"item":"q1"}"#] {
            assert!(p.ask("orch_pause", args).unwrap().contains(r#""paused":true"#));
        }
        assert_eq!(p.state(), before, "the pause, the approval and the order are as they were");
        p.end();
    }

    #[test]
    fn with_the_queue_off_nothing_is_made() {
        let Some(mut p) = place("off") else { return };
        p.cfg.orch.on = false;
        for (tool, args) in [("orch_add", r#"{"repo":REPO,"brief":"b"}"#), ("orch_pause", "{}")] {
            assert_eq!(p.ask(tool, args), Err(orchcli::OFF.to_string()));
        }
        assert!(!p.dir.exists());
        p.end();
    }

    #[test]
    fn the_tools_add_and_pause_and_do_nothing_else() {
        let code = haetty_testkit::source::product(include_str!("mcporchadd.rs"));
        let ops: Vec<&str> = code.split("Op::").skip(1).map(|r| r.split(' ').next().unwrap()).collect();
        assert_eq!(ops, ["Add", "Pause"]);
        for word in ["Client::connect", "ClientMsg", "TaskClient", "Actor::person", "Actor::Runner", "Grade::Person"] {
            assert!(!code.contains(word), "mcporchadd.rs names {word}");
        }
    }
}
