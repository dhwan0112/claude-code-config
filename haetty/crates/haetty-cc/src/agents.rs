use std::collections::HashMap;

use haetty_proto::wire::Worker;

use crate::json::Json;

pub const KEEP_DONE: usize = 200;
const MAX_CALLS: usize = 64;

fn is_agent_tool(name: &str) -> bool {
    matches!(name, "Agent" | "Task")
}

fn text(j: &Json, path: &[&str]) -> String {
    j.at(path).and_then(Json::str).unwrap_or_default().to_string()
}

pub fn target(input: Option<&Json>) -> String {
    let Some(i) = input else { return String::new() };
    for k in ["file_path", "notebook_path", "path"] {
        if let Some(v) = i.get(k).and_then(Json::str).filter(|v| !v.is_empty()) {
            let v = v.trim_end_matches(['/', '\\']);
            return v.rsplit(['/', '\\']).next().unwrap_or(v).chars().take(80).collect();
        }
    }
    if let Some(v) = i.get("pattern").and_then(Json::str) {
        return v.chars().take(80).collect();
    }
    String::new()
}

#[derive(Default)]
pub struct Agents {
    calls: HashMap<String, (bool, String)>,
}

impl Agents {
    pub fn hook(&mut self, w: &mut Vec<Worker>, event: &str, j: &Json, ts_ms: u64) -> bool {
        let before = w.clone();
        let me = text(j, &["agent_id"]);
        let tool = text(j, &["tool_name"]);
        match event {
            "SessionStart" => {
                if matches!(text(j, &["source"]).as_str(), "clear" | "resume" | "startup") {
                    w.clear();
                    self.calls.clear();
                }
            }
            "SubagentStart" => {
                if me.is_empty() {
                    return false;
                }
                let kind = text(j, &["agent_type"]);
                match w.iter_mut().find(|a| a.id == me) {
                    Some(a) => {
                        a.ended_ms = None;
                        if a.kind.is_empty() {
                            a.kind = kind;
                        }
                    }
                    None => w.push(Worker {
                        id: me,
                        fork: kind == "fork",
                        kind,
                        started_ms: ts_ms,
                        depth: 1,
                        ..Default::default()
                    }),
                }
            }
            "SubagentStop" => {
                if let Some(a) = w.iter_mut().find(|a| a.id == me) {
                    a.ended_ms = Some(ts_ms.max(a.started_ms));
                    a.tool.clear();
                    a.target.clear();
                    a.asking = false;
                    if let Some(r) = j
                        .get("last_assistant_message")
                        .and_then(Json::str)
                        .and_then(|m| crate::orch::parse_report(m, ts_ms, false))
                    {
                        a.status = r.status;
                    }
                }
            }
            "PreToolUse" | crate::settings::PRE_ALL => {
                if is_agent_tool(&tool) {
                    if let Some(id) = j.get("tool_use_id").and_then(Json::str) {
                        if self.calls.len() >= MAX_CALLS {
                            self.calls.clear();
                        }
                        let wt = j.at(&["tool_input", "isolation"]).and_then(Json::str) == Some("worktree");
                        let d: String = text(j, &["tool_input", "description"]).chars().take(120).collect();
                        self.calls.insert(id.to_string(), (wt, d));
                    }
                }
                if let Some(a) = w.iter_mut().find(|a| a.id == me) {
                    a.tool = tool;
                    a.target = target(j.get("tool_input"));
                }
            }
            "PostToolUse" | "PostToolUseFailure" => {
                if is_agent_tool(&tool) {
                    self.agent_call(w, j, &me, event == "PostToolUseFailure", ts_ms);
                }
                if let Some(a) = w.iter_mut().find(|a| a.id == me) {
                    a.calls = a.calls.saturating_add(1);
                    a.tool.clear();
                    a.target.clear();
                    a.asking = false;
                }
            }
            "PermissionRequest" => {
                if let Some(a) = w.iter_mut().find(|a| a.id == me) {
                    a.asking = true;
                }
            }
            _ => return false,
        }
        w.sort_by_key(|a| (a.ended_ms.is_some(), std::cmp::Reverse(a.ended_ms.unwrap_or(0)), a.started_ms));
        let running = w.iter().filter(|a| a.ended_ms.is_none()).count();
        w.truncate(running + KEEP_DONE);
        *w != before
    }

    fn agent_call(&mut self, w: &mut Vec<Worker>, j: &Json, parent: &str, failed: bool, ts_ms: u64) {
        let call = j.get("tool_use_id").and_then(Json::str).unwrap_or_default().to_string();
        let (worktree, description) = self.calls.remove(&call).unwrap_or_default();
        let depth = w.iter().find(|a| a.id == parent).map_or(1, |p| p.depth.saturating_add(1));
        let child = text(j, &["tool_response", "agentId"]);
        if failed || child.is_empty() {
            if failed {
                w.push(Worker {
                    id: if call.is_empty() { format!("failed-{ts_ms}") } else { call },
                    kind: text(j, &["tool_input", "subagent_type"]),
                    started_ms: ts_ms,
                    ended_ms: Some(ts_ms),
                    parent: parent.to_string(),
                    depth,
                    worktree,
                    description,
                    failed: true,
                    ..Default::default()
                });
            }
            return;
        }
        let i = match w.iter().position(|a| a.id == child) {
            Some(i) => i,
            None => {
                w.push(Worker {
                    id: child.clone(),
                    kind: text(j, &["tool_input", "subagent_type"]),
                    started_ms: ts_ms,
                    ..Default::default()
                });
                w.len() - 1
            }
        };
        let a = &mut w[i];
        a.parent = parent.to_string();
        a.depth = depth;
        a.worktree |= worktree;
        if !description.is_empty() {
            a.description = description;
        }
        let model = text(j, &["tool_response", "resolvedModel"]);
        if !model.is_empty() {
            a.model = model;
        }
        a.background = text(j, &["tool_response", "status"]) == "async_launched";
        let ids: Vec<(String, u8)> = vec![(child, depth)];
        let mut stack = ids;
        while let Some((id, d)) = stack.pop() {
            for c in w.iter_mut().filter(|c| c.parent == id) {
                c.depth = d.saturating_add(1);
                stack.push((c.id.clone(), c.depth));
            }
        }
    }
}

pub fn tree(w: &[Worker]) -> Vec<&Worker> {
    let mut out = vec![];
    let ids: std::collections::HashSet<&str> = w.iter().map(|a| a.id.as_str()).collect();
    let roots: Vec<&Worker> = w.iter().filter(|a| a.parent.is_empty() || !ids.contains(a.parent.as_str())).collect();
    fn walk<'a>(a: &'a Worker, w: &'a [Worker], out: &mut Vec<&'a Worker>, seen: &mut Vec<&'a str>) {
        if seen.contains(&a.id.as_str()) {
            return;
        }
        seen.push(&a.id);
        out.push(a);
        for c in w.iter().filter(|c| c.parent == a.id) {
            walk(c, w, out, seen);
        }
    }
    let mut seen = vec![];
    for r in roots {
        walk(r, w, &mut out, &mut seen);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn replay(name: &str) -> (Agents, Vec<Worker>, Vec<(u64, String)>) {
        let path = format!("{}/tests/data/{name}", env!("CARGO_MANIFEST_DIR"));
        let text = std::fs::read_to_string(path).unwrap();
        let (mut ag, mut w, mut seen) = (Agents::default(), vec![], vec![]);
        for line in text.lines() {
            let r = Json::parse(line).unwrap();
            if r.get("kind").and_then(Json::str) != Some("hook") {
                continue;
            }
            let i = r.get("input").unwrap();
            let ev = i.get("hook_event_name").and_then(Json::str).unwrap().to_string();
            let t = r.get("t_ms").and_then(Json::num).unwrap() as u64;
            ag.hook(&mut w, &ev, i, t);
            seen.push((t, ev));
        }
        (ag, w, seen)
    }

    #[test]
    fn replays_three_parallel_a_nested_one_and_a_fork() {
        let (_, w, _) = replay("h0-run1.jsonl");
        assert_eq!(w.len(), 5, "{w:#?}");
        assert!(w.iter().all(|a| a.ended_ms.is_some()), "all finished");
        let gp = w.iter().find(|a| a.kind == "general-purpose").unwrap();
        assert_eq!((gp.parent.as_str(), gp.depth, gp.background), ("", 1, true));
        assert_eq!(gp.model, "claude-haiku-5-5");
        let nested: Vec<_> = w.iter().filter(|a| a.parent == gp.id).collect();
        assert_eq!(nested.len(), 1);
        assert_eq!((nested[0].kind.as_str(), nested[0].depth), ("Explore", 2));
        let explore_top = w.iter().filter(|a| a.kind == "Explore" && a.parent.is_empty()).count();
        assert_eq!(explore_top, 2);
        let fork = w.iter().find(|a| a.fork).unwrap();
        assert_eq!(fork.kind, "fork");
        assert!(w.iter().filter(|a| !a.fork).all(|a| a.calls >= 1), "each did tool calls: {w:#?}");
        let t = tree(&w);
        let p = t.iter().position(|a| a.id == gp.id).unwrap();
        assert_eq!(t[p + 1].parent, gp.id);
    }

    #[test]
    fn replays_worktree_isolation() {
        let (_, w, _) = replay("h0-run2.jsonl");
        assert_eq!(w.len(), 1);
        assert!(w[0].worktree && w[0].background && w[0].ended_ms.is_some());
        assert_eq!(w[0].calls, 3, "Read, Bash, SubagentHandback");
    }

    fn j(t: &str) -> Json {
        Json::parse(t).unwrap()
    }

    #[test]
    fn current_tool_questions_failures_and_arrival_order() {
        let (mut ag, mut w) = (Agents::default(), vec![]);
        ag.hook(
            &mut w,
            "PreToolUse",
            &j(r#"{"tool_name":"Agent","tool_use_id":"t1","tool_input":{"subagent_type":"Explore"}}"#),
            1,
        );
        ag.hook(&mut w, "PostToolUse", &j(r#"{"tool_name":"Agent","tool_use_id":"t1","tool_input":{"subagent_type":"Explore"},"tool_response":{"status":"completed","agentId":"a1","resolvedModel":"claude-sonnet-5-5"}}"#), 2);
        ag.hook(&mut w, "SubagentStart", &j(r#"{"agent_id":"a1","agent_type":"Explore"}"#), 3);
        assert_eq!(w.len(), 1);
        assert!(w[0].ended_ms.is_none() && !w[0].background);
        assert_eq!(w[0].model, "claude-sonnet-5-5");
        ag.hook(
            &mut w,
            "PreToolUse",
            &j(r#"{"agent_id":"a1","tool_name":"Read","tool_input":{"file_path":"/x/y/src/app.rs"}}"#),
            4,
        );
        assert_eq!((w[0].tool.as_str(), w[0].target.as_str()), ("Read", "app.rs"));
        ag.hook(&mut w, "SubagentStart", &j(r#"{"agent_id":"a2","agent_type":"Plan"}"#), 5);
        ag.hook(&mut w, "PermissionRequest", &j(r#"{"agent_id":"a1","tool_name":"Bash"}"#), 6);
        ag.hook(&mut w, "PostToolUse", &j(r#"{"agent_id":"a2","tool_name":"Glob"}"#), 7);
        assert!(w.iter().find(|a| a.id == "a1").unwrap().asking);
        ag.hook(&mut w, "PostToolUse", &j(r#"{"agent_id":"a1","tool_name":"Bash"}"#), 8);
        let a1 = w.iter().find(|a| a.id == "a1").unwrap();
        assert!(!a1.asking && a1.tool.is_empty() && a1.calls == 1);
        ag.hook(&mut w, "PreToolUse", &j(r#"{"tool_name":"Agent","tool_use_id":"t5","tool_input":{"subagent_type":"Plan","description":"Plan the port"}}"#), 8);
        ag.hook(&mut w, "PostToolUse", &j(r#"{"tool_name":"Agent","tool_use_id":"t5","tool_response":{"status":"async_launched","agentId":"a5"}}"#), 8);
        ag.hook(&mut w, "SubagentStop", &j(r#"{"agent_id":"a5","agent_type":"Plan","last_assistant_message":"Done.\nSTATUS: blocked\nBLOCKERS: x"}"#), 8);
        let a5 = w.iter().find(|a| a.id == "a5").unwrap();
        assert_eq!((a5.description.as_str(), a5.status.as_str()), ("Plan the port", "blocked"));
        ag.hook(
            &mut w,
            "PostToolUseFailure",
            &j(r#"{"tool_name":"Agent","tool_use_id":"t9","tool_input":{"subagent_type":"Plan"}}"#),
            9,
        );
        assert!(w.iter().any(|a| a.failed && a.kind == "Plan" && a.ended_ms == Some(9)));
        assert!(!ag.hook(&mut w, "SubagentStop", &j(r#"{"agent_id":"zz","agent_type":""}"#), 10));
        ag.hook(&mut w, "SubagentStop", &j(r#"{"agent_id":"a2","agent_type":"Plan"}"#), 11);
        assert_eq!(w.iter().find(|a| a.id == "a2").unwrap().ended_ms, Some(11));
        ag.hook(&mut w, "SubagentStart", &j(r#"{"agent_id":"a2","agent_type":"Plan"}"#), 12);
        assert!(w.iter().find(|a| a.id == "a2").unwrap().ended_ms.is_none());
        assert!(w[0].ended_ms.is_none() && w[1].ended_ms.is_none());
        ag.hook(&mut w, "SessionStart", &j(r#"{"source":"clear"}"#), 13);
        assert!(w.is_empty());
    }

    #[test]
    fn keeps_at_most_200_finished() {
        let (mut ag, mut w) = (Agents::default(), vec![]);
        for n in 0..250u64 {
            let id = format!("a{n}");
            ag.hook(&mut w, "SubagentStart", &j(&format!(r#"{{"agent_id":"{id}","agent_type":"Explore"}}"#)), n * 10);
            ag.hook(&mut w, "SubagentStop", &j(&format!(r#"{{"agent_id":"{id}"}}"#)), n * 10 + 5);
        }
        ag.hook(&mut w, "SubagentStart", &j(r#"{"agent_id":"live","agent_type":"Explore"}"#), 9_999);
        assert_eq!(w.len(), 1 + KEEP_DONE);
        assert_eq!(w[0].id, "live");
        assert_eq!(w[1].id, "a249", "the newest finished next");
    }
}
