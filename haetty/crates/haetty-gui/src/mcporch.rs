use std::path::Path;
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use haetty_cc::json::Json;
use haetty_orch::model::{ItemId, Limits, State, Status};
use haetty_orch::{decide, peek};

use crate::cli::json_str;
use crate::mcp::Tool;
use crate::{mcporchadd, orchcli};

const POLL: Duration = Duration::from_secs(1);

pub const SHOWN: [&str; 21] = [
    "id", "title", "status", "approved", "version", "held", "after", "needs", "priority", "accept", "start",
    "attempts", "task", "branch", "why", "since_ms", "by", "grade", "repo", "base", "added_ms",
];

pub const TOOLS: &[Tool] = &[
    Tool {
        name: "orch_list",
        about: "The items of haetty's work queue: id, title, status, what they wait for. The briefs are not shown.",
        schema: r#"{"type":"object","properties":{}}"#,
    },
    Tool {
        name: "orch_decisions",
        about: "What in the work queue waits for the person, oldest first, and what the person can do about each.",
        schema: r#"{"type":"object","properties":{}}"#,
    },
    Tool {
        name: "orch_wait",
        about: "Wait (up to timeout s) until an item of the work queue, or any, changes or has one of the statuses.",
        schema: r#"{"type":"object","properties":{"item":{"type":"string","description":"qN or any (default any)"},"until":{"type":"string","description":"statuses, comma-separated; without it any change"},"timeout":{"type":"integer","description":"seconds, default 60, at most 600"}}}"#,
    },
];

static NAME: OnceLock<String> = OnceLock::new();

pub fn enable(name: String) {
    let _ = NAME.set(name);
}

pub fn enabled() -> Option<&'static str> {
    NAME.get().map(String::as_str)
}

pub const WRITING: &[Tool] = &[mcporchadd::ADD, mcporchadd::PAUSE];

pub fn tools() -> impl Iterator<Item = &'static Tool> {
    enabled().into_iter().flat_map(|_| TOOLS.iter().chain(WRITING))
}

pub fn instructions() -> &'static str {
    " The orch_ tools read haetty's work queue; orch_add proposes an item, which never starts before the person approves it, and orch_pause stops new starts. What waits for the person there is the person's to decide."
}

pub fn run(name: &str, a: &Json, max_wait: u64) -> Result<String, String> {
    let Some(who) = enabled() else { return Err(format!("unknown tool: {name}")) };
    let (cfg, _) = crate::config::reread(&[]);
    let dir = orchcli::store_dir();
    if WRITING.iter().any(|t| t.name == name) {
        return mcporchadd::run(name, a, who, &cfg, &dir);
    }
    answer(name, a, &dir, cfg.orch.on, &crate::config::limits_from_config(&cfg), max_wait)
}

fn answer(name: &str, a: &Json, dir: &Path, on: bool, limits: &Limits, max_wait: u64) -> Result<String, String> {
    if !on {
        return Err(orchcli::OFF.to_string());
    }
    let read = || peek::read(dir).map_err(|e| format!("haetty mcp: {e}"));
    match name {
        "orch_list" => list_json(&read()?),
        "orch_decisions" => Ok(orchcli::decisions_json(&decide::list(&read()?, limits, orchcli::now_ms()))),
        "orch_wait" => wait(&Wait::parse(a, max_wait)?, read),
        _ => Err(format!("unknown tool: {name}")),
    }
}

fn list_json(state: &State) -> Result<String, String> {
    let all = Json::parse(&orchcli::list_json(state))?;
    let items = all.arr().unwrap_or_default().iter().map(|i| {
        let shown = SHOWN.iter().filter_map(|k| Some((k.to_string(), i.get(k)?.clone())));
        Json::Obj(shown.collect())
    });
    Ok(Json::Arr(items.collect()).to_string())
}

struct Wait {
    target: Option<ItemId>,
    until: Vec<Status>,
    timeout: Duration,
}

impl Wait {
    fn parse(a: &Json, max_wait: u64) -> Result<Wait, String> {
        let item = crate::mcp::opt_str(a, "item")?.unwrap_or_else(|| "any".into());
        let target = match item.as_str() {
            "any" => None,
            q => Some(ItemId::parse(q).ok_or_else(|| format!("item must be qN or any, not {q:?}"))?),
        };
        let words = crate::mcp::opt_str(a, "until")?.unwrap_or_default();
        let until = words
            .split(',')
            .map(str::trim)
            .filter(|w| !w.is_empty())
            .map(|w| Status::parse(w).ok_or_else(|| format!("until: {w:?} is not a status word")))
            .collect::<Result<Vec<Status>, String>>()?;
        let timeout = Duration::from_secs(crate::mcp::num(a, "timeout")?.unwrap_or(60).clamp(1, max_wait));
        Ok(Wait { target, until, timeout })
    }
}

fn wait(w: &Wait, read: impl Fn() -> Result<State, String>) -> Result<String, String> {
    let t0 = Instant::now();
    let mut seen = Vec::new();
    let mut first = true;
    loop {
        if let Some(line) = orchcli::wait_check(&read()?, w.target, &w.until, &mut seen, first)? {
            return Ok(format!(r#"{{"met":true,"line":{}}}"#, json_str(&line)));
        }
        first = false;
        let left = w.timeout.saturating_sub(t0.elapsed());
        if left.is_zero() {
            let line = format!("timed out after {} s", w.timeout.as_secs());
            return Ok(format!(r#"{{"met":false,"line":{}}}"#, json_str(&line)));
        }
        std::thread::sleep(POLL.min(left));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use haetty_orch::cell::Cell;
    use haetty_orch::model::{Actor, Grade, Op, Spec};
    use std::cell::Cell as Count;

    fn queue(name: &str) -> std::path::PathBuf {
        let d = haetty_testkit::run_dir(&format!("mcporch-{name}"));
        let mut spec = Spec::new("one");
        spec.brief = "the-brief-file".into();
        spec.brief_text = "the-brief-text".into();
        spec.repo = "the-repo".into();
        add(&d, spec);
        d
    }

    fn add(d: &Path, spec: Spec) {
        let by = Actor::Client { grade: Grade::Plan, name: "llm".into() };
        Cell::open(d)
            .unwrap()
            .write(&by, 5, |s| {
                Ok(vec![Op::Add { id: ItemId(s.next_id + 1), spec, by: "llm".into(), grade: Grade::Plan, at_ms: 5 }])
            })
            .unwrap();
    }

    fn ask(d: &Path, name: &str, args: &str) -> Result<String, String> {
        answer(name, &Json::parse(args).unwrap(), d, true, &Limits::default(), 600)
    }

    #[test]
    fn the_list_has_the_item_without_its_brief() {
        let d = queue("list");
        let text = ask(&d, "orch_list", "{}").unwrap();
        let j = Json::parse(&text).unwrap();
        let item = &j.arr().unwrap()[0];
        for k in SHOWN {
            assert!(item.get(k).is_some(), "{k}: {text}");
        }
        assert_eq!(item.get("id").and_then(Json::str), Some("q1"));
        assert_eq!(item.get("repo").and_then(Json::str), Some("the-repo"));
        assert!(!text.contains("the-brief"), "{text}");
        haetty_testkit::remove_dir_all(&d);
    }

    #[test]
    fn the_decisions_name_what_waits_for_the_person() {
        let d = queue("decisions");
        let text = ask(&d, "orch_decisions", "{}").unwrap();
        let j = Json::parse(&text).unwrap();
        let first = &j.arr().unwrap()[0];
        assert_eq!(first.get("what").and_then(Json::str), Some(decide::APPROVE), "{text}");
        assert_eq!(first.get("item").and_then(Json::str), Some("q1"));
        haetty_testkit::remove_dir_all(&d);
    }

    #[test]
    fn with_the_queue_off_nothing_is_read_or_made() {
        let base = haetty_testkit::run_dir("mcporch-off");
        let d = base.join("orch");
        for t in TOOLS {
            let r = answer(t.name, &Json::Obj(vec![]), &d, false, &Limits::default(), 600);
            assert_eq!(r, Err(orchcli::OFF.to_string()), "{}", t.name);
        }
        assert_eq!(ask(&d, "orch_list", "{}").unwrap(), "[]");
        assert!(!d.exists(), "a read makes no folder");
        haetty_testkit::remove_dir_all(&base);
    }

    #[test]
    fn a_wait_ends_on_the_status_on_a_change_and_on_its_time() {
        let d = queue("wait");
        let met = |args: &str| {
            let text = ask(&d, "orch_wait", args).unwrap();
            Json::parse(&text).unwrap().get("met").and_then(Json::bool).unwrap()
        };
        let now = Json::parse(&ask(&d, "orch_list", "{}").unwrap()).unwrap();
        let status = now.arr().unwrap()[0].get("status").and_then(Json::str).unwrap().to_string();
        assert!(met(&format!(r#"{{"item":"q1","until":"{status}"}}"#)));
        assert!(!met(r#"{"item":"q1","until":"done","timeout":1}"#));
        let reads = Count::new(0);
        let w = Wait { target: None, until: vec![], timeout: Duration::from_secs(20) };
        let text = wait(&w, || {
            if reads.replace(reads.get() + 1) == 1 {
                add(&d, Spec::new("two"));
            }
            peek::read(&d)
        })
        .unwrap();
        assert_eq!(reads.get(), 2);
        assert!(text.contains("q2"), "{text}");
        haetty_testkit::remove_dir_all(&d);
    }

    #[test]
    fn a_wrong_argument_is_refused_by_name() {
        let d = queue("args");
        for (args, want) in [
            (r#"{"item":"x1"}"#, "item must be qN or any"),
            (r#"{"item":"q9"}"#, "q9: no such item"),
            (r#"{"until":"sometimes"}"#, "not a status word"),
            (r#"{"timeout":"5"}"#, "timeout must be a whole number"),
        ] {
            let e = ask(&d, "orch_wait", args).unwrap_err();
            assert!(e.contains(want), "{args}: {e}");
        }
        let long = Json::parse(r#"{"timeout":9999}"#).unwrap();
        assert_eq!(Wait::parse(&long, 600).unwrap().timeout, Duration::from_secs(600));
        haetty_testkit::remove_dir_all(&d);
    }

    #[test]
    fn the_tools_only_read_the_queue() {
        let src = include_str!("mcporch.rs").replace("\r\n", "\n");
        let code = &src[..src.find("#[cfg(test)]").unwrap()];
        for word in ["Cell", "Op::", ".write(", "store::", "Client", "Actor"] {
            assert!(!code.contains(word), "mcporch.rs names {word}");
        }
    }
}
