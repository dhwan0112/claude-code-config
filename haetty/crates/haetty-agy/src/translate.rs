use haetty_cc::Claude;
use haetty_proto::wire::{PreSnapshot, WireHunk};

use crate::json::{obj, s, Json};

const MARK: &str = "haetty_agy";

pub type OutHook = (String, Json, Option<PreSnapshot>);

struct Speaker {
    root: String,
    sub: Option<String>,
}

impl Speaker {
    fn of(j: &Json) -> Option<Speaker> {
        let id = text(j, &["conversationId"]);
        if id.is_empty() {
            return None;
        }
        let root = text(j, &["rootConversationId"]);
        if root.is_empty() || root == id {
            return Some(Speaker { root: id, sub: None });
        }
        Some(Speaker { root, sub: Some(id) })
    }

    fn event(&self) -> Json {
        let mut ev = obj([(MARK, Json::Bool(true))]);
        match &self.sub {
            Some(id) => ev.set("agent_id", s(id)),
            None => ev.set("session_id", s(&self.root)),
        }
        ev
    }

    fn tool(&self, tool: &str, call_id: &str, input: Json) -> Json {
        let mut ev = self.event();
        ev.set("tool_name", s(tool));
        ev.set("tool_use_id", s(call_id));
        ev.set("tool_input", input);
        ev
    }
}

pub fn is_ours(j: &Json) -> bool {
    j.get(MARK).and_then(Json::bool) == Some(true)
}

pub fn complete(event: &str, j: &mut Json, cl: &Claude) {
    if !is_ours(j) {
        return;
    }
    let agent = text(j, &["agent_id"]);
    if !agent.is_empty() && j.get("agent_type").is_none() {
        if let Some(w) = cl.info.workers.iter().find(|w| w.id == agent) {
            j.set("agent_type", s(&w.kind));
        }
    }
    if event == "PostToolUse" && haetty_cc::edit::is_edit_tool(&text(j, &["tool_name"])) {
        let id = text(j, &["tool_use_id"]);
        if let Some(p) = cl.patches().1.iter().find(|p| !id.is_empty() && p.id == id) {
            j.set("tool_response", obj([("structuredPatch", hunks_json(&p.hunks))]));
        }
    }
}

fn text(j: &Json, path: &[&str]) -> String {
    j.at(path).and_then(Json::str).unwrap_or_default().to_string()
}

pub fn edit_path(args: &Json) -> Option<&str> {
    args.get("Path").or_else(|| args.get("path")).and_then(Json::str).filter(|s| !s.is_empty())
}

pub fn is_agy_edit_tool(name: &str) -> bool {
    matches!(name, "edit_file" | "write_file")
}

fn appends(args: &Json) -> bool {
    args.get("Append").or_else(|| args.get("append")).and_then(Json::bool).unwrap_or(false)
}

pub fn snapshot_for(event: &str, input: &str) -> Option<PreSnapshot> {
    let j = Json::parse(input).ok()?;
    let tool = j.at(&["toolCall", "name"]).and_then(Json::str)?;
    if !is_agy_edit_tool(tool) {
        return None;
    }
    let args = j.at(&["toolCall", "args"])?;
    let wanted = event == "PreToolUse" || (event == "PostToolUse" && tool == "write_file" && appends(args));
    if !wanted {
        return None;
    }
    Some(haetty_cc::edit::snapshot(edit_path(args)?))
}

fn translate_edit_tool(event: &str, tool: &str, args: &Json, on_disk: Option<&str>) -> Option<(&'static str, Json)> {
    let path = edit_path(args)?;
    match tool {
        "write_file" => {
            let content = args.get("Content").or_else(|| args.get("content")).and_then(Json::str)?;
            let full = match (appends(args), event) {
                (false, _) => Some(content.to_string()),
                (true, "PreToolUse") => on_disk.map(|b| format!("{b}{content}")),
                (true, _) => on_disk.filter(|now| now.ends_with(content)).map(str::to_string),
            };
            let mut input = obj([("file_path", s(path))]);
            if let Some(full) = full {
                input.set("content", s(full));
            }
            Some(("Write", input))
        }
        "edit_file" => {
            if let Some(edits) = args.get("Edits").or_else(|| args.get("edits")).and_then(Json::arr) {
                let mut list = Vec::with_capacity(edits.len());
                for e in edits {
                    let old = e.get("Target").or_else(|| e.get("target")).and_then(Json::str)?;
                    let new = e.get("Replacement").or_else(|| e.get("replacement")).and_then(Json::str)?;
                    list.push(obj([("old_string", s(old)), ("new_string", s(new)), ("replace_all", Json::Bool(true))]));
                }
                return Some(("MultiEdit", obj([("file_path", s(path)), ("edits", Json::Arr(list))])));
            }
            let old = args.get("Target").or_else(|| args.get("target")).and_then(Json::str)?;
            let new = args.get("Replacement").or_else(|| args.get("replacement")).and_then(Json::str)?;
            Some((
                "Edit",
                obj([
                    ("file_path", s(path)),
                    ("old_string", s(old)),
                    ("new_string", s(new)),
                    ("replace_all", Json::Bool(true)),
                ]),
            ))
        }
        _ => None,
    }
}

fn hunks_json(hunks: &[WireHunk]) -> Json {
    Json::Arr(
        hunks
            .iter()
            .map(|h| {
                obj([
                    ("oldStart", Json::Num(h.old_start as f64)),
                    ("newStart", Json::Num(h.new_start as f64)),
                    ("lines", Json::Arr(h.lines.iter().map(|l| s(l.as_str())).collect())),
                ])
            })
            .collect(),
    )
}

fn generic_tool_input(args: Option<&Json>) -> Json {
    let Some(args) = args else { return obj([]) };
    if let Some(p) = edit_path(args).or_else(|| args.get("ScriptPath").and_then(Json::str)).filter(|v| !v.is_empty()) {
        return obj([("file_path", s(p))]);
    }
    for key in ["CommandLine", "query", "toolSummary", "Recipient", "Action"] {
        if let Some(v) = args.get(key).and_then(Json::str).filter(|v| !v.is_empty()) {
            return obj([("pattern", s(v))]);
        }
    }
    obj([])
}

fn agent_input(args: Option<&Json>) -> Json {
    let arg = |k: &str| args.and_then(|a| a.get(k)).and_then(Json::str).unwrap_or_default();
    let role = arg("Role");
    let kind = [role, arg("TypeName"), "subagent"].into_iter().find(|v| !v.is_empty()).unwrap_or_default();
    let mut input = obj([("subagent_type", s(kind)), ("description", s(role))]);
    if matches!(arg("Workspace"), "branch" | "share") {
        input.set("isolation", s("worktree"));
    }
    input
}

fn launched_ids(result: &str) -> Vec<String> {
    result
        .split("\"conversationId\"")
        .skip(1)
        .filter_map(|rest| rest.trim_start().strip_prefix(':')?.trim_start().strip_prefix('"')?.split('"').next())
        .filter(|id| crate::resume::valid_id(id))
        .map(str::to_string)
        .collect()
}

fn launched(who: &Speaker, call_id: &str, j: &Json, args: Option<&Json>) -> Vec<OutHook> {
    let input = agent_input(args);
    let asked = args.and_then(|a| a.get("Model")).and_then(Json::str).unwrap_or_default();
    let model = if matches!(asked, "" | "inherit" | "auto") { text(j, &["modelName"]) } else { asked.to_string() };
    let mut out = vec![];
    for id in launched_ids(&text(j, &["result"])) {
        let start =
            obj([(MARK, Json::Bool(true)), ("agent_id", s(&id)), ("agent_type", s(text(&input, &["subagent_type"])))]);
        out.push(("SubagentStart".to_string(), start, None));
        let mut response = obj([("agentId", s(&id)), ("status", s("async_launched"))]);
        if !model.is_empty() {
            response.set("resolvedModel", s(&model));
        }
        let mut ev = who.tool("Agent", call_id, input.clone());
        ev.set("tool_response", response);
        out.push(("PostToolUse".to_string(), ev, None));
    }
    out
}

pub fn hook(event: &str, j: &Json, snapshot: Option<PreSnapshot>) -> Vec<OutHook> {
    let Some(who) = Speaker::of(j) else { return vec![] };
    let call_id = text(j, &["toolCall", "id"]);
    let tool = text(j, &["toolCall", "name"]);
    let args = j.at(&["toolCall", "args"]);
    let failed = j.get("error").and_then(Json::str).is_some_and(|e| !e.is_empty());
    let turn_starts = event == "PreInvocation" && j.get("invocationNum").and_then(Json::num).unwrap_or(0.0) == 0.0;
    let on_disk = snapshot.as_ref().and_then(haetty_cc::edit::base);
    let one = |name: &str, ev: Json| vec![(name.to_string(), ev, None)];

    match (event, &who.sub) {
        ("SessionStart", None) => {
            let mut ev = who.event();
            ev.set("source", s("startup"));
            one("SessionStart", ev)
        }
        ("PreInvocation", None) if turn_starts => one("UserPromptSubmit", who.event()),
        ("SessionStart", Some(_)) => one("SubagentStart", subagent_event(&who)),
        ("PreInvocation", Some(_)) if turn_starts => one("SubagentStart", subagent_event(&who)),
        ("Stop", Some(_)) => one("SubagentStop", who.event()),
        ("Stop", None) => {
            let mut ev = who.event();
            if j.get("fullyIdle").and_then(Json::bool) == Some(false) {
                ev.set("background_tasks", Json::Arr(vec![obj([("id", s("bg"))])]));
            }
            one(if text(j, &["terminationReason"]) == "ERROR" { "StopFailure" } else { "Stop" }, ev)
        }
        ("PreToolUse", _) if tool == "invoke_subagent" => {
            one("PreToolUse", who.tool("Agent", &call_id, agent_input(args)))
        }
        ("PreToolUse", _) if is_agy_edit_tool(&tool) => {
            let Some((name, input)) = args.and_then(|a| translate_edit_tool(event, &tool, a, on_disk)) else {
                return vec![];
            };
            vec![("PreToolUse".to_string(), who.tool(name, &call_id, input), snapshot)]
        }
        ("PreToolUse", _) => one(haetty_cc::settings::PRE_ALL, who.tool(&tool, &call_id, generic_tool_input(args))),
        ("PostToolUse", _) if tool == "invoke_subagent" => {
            if failed {
                one("PostToolUseFailure", who.tool("Agent", &call_id, agent_input(args)))
            } else {
                launched(&who, &call_id, j, args)
            }
        }
        ("PostToolUse", _) if is_agy_edit_tool(&tool) => {
            if failed {
                return one("PostToolUseFailure", who.tool("Edit", &call_id, obj([])));
            }
            match args.and_then(|a| translate_edit_tool(event, &tool, a, on_disk)) {
                Some((name, input)) => one("PostToolUse", who.tool(name, &call_id, input)),
                None => vec![],
            }
        }
        ("PostToolUse", _) => {
            let name = if failed { "PostToolUseFailure" } else { "PostToolUse" };
            one(name, who.tool(&tool, &call_id, generic_tool_input(args)))
        }
        _ => vec![],
    }
}

fn subagent_event(who: &Speaker) -> Json {
    let mut ev = who.event();
    ev.set("agent_type", s("subagent"));
    ev
}

pub fn split_model_effort(display: &str) -> (String, String) {
    let trimmed = display.trim();
    if let Some((head, tail)) = trimmed.rsplit_once('(') {
        if let Some(level) = tail.strip_suffix(')') {
            let low = level.trim().to_ascii_lowercase();
            if matches!(low.as_str(), "none" | "low" | "medium" | "high" | "xhigh" | "extra" | "max") {
                return (head.trim().to_string(), low);
            }
        }
    }
    for suf in ["-none", "-low", "-medium", "-high", "-xhigh", "-max"] {
        if let Some(head) = trimmed.strip_suffix(suf) {
            return (head.to_string(), suf.trim_start_matches('-').to_string());
        }
    }
    (trimmed.to_string(), String::new())
}

pub fn statusline(j: &Json) -> Json {
    let sid = text(j, &["session_id"]);
    let raw_model =
        j.at(&["model", "display_name"]).or_else(|| j.at(&["model", "id"])).and_then(Json::str).unwrap_or_default();
    let (model, effort) = split_model_effort(raw_model);
    let mut out =
        obj([(MARK, Json::Bool(true)), ("session_id", s(&sid)), ("model", obj([("display_name", s(&model))]))]);
    if !effort.is_empty() {
        out.set("effort", obj([("level", s(&effort))]));
    }
    if let Some(cw) = j.get("context_window") {
        out.set("context_window", cw.clone());
    }
    if let Some(est) = j.at(&["cost", "estimated"]).or_else(|| j.at(&["cost", "total_cost_usd"])).and_then(Json::num) {
        out.set("cost", obj([("total_cost_usd", Json::Num(est))]));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use haetty_proto::wire::Attention;

    const KID: &str = "6d1b7a52-0c1e-4e0f-9f55-3b1f0a7c2d11";
    const KID2: &str = "6d1b7a52-0c1e-4e0f-9f55-3b1f0a7c2d12";

    fn j(t: &str) -> Json {
        Json::parse(t).unwrap()
    }

    fn feed(cl: &mut Claude, event: &str, input: &str, ts: u64) {
        for (ev, mut payload, snap) in hook(event, &j(input), snapshot_for(event, input)) {
            complete(&ev, &mut payload, cl);
            cl.hook(&ev, &payload, ts, snap);
        }
    }

    fn of(id: &str, root: &str, rest: &str) -> String {
        format!(
            r#"{{"conversationId":"{id}","rootConversationId":"{root}","transcriptPath":"/t/transcript_full.jsonl","modelName":"carbon"{rest}}}"#
        )
    }

    #[test]
    fn a_second_top_level_conversation_is_a_new_session_not_a_subagent() {
        let mut cl = Claude::default();
        feed(&mut cl, "SessionStart", &of("a-1", "a-1", ""), 10);
        feed(&mut cl, "PreInvocation", &of("a-1", "a-1", r#","invocationNum":0"#), 20);
        feed(&mut cl, "Stop", &of("a-1", "a-1", r#","fullyIdle":true"#), 30);
        assert_eq!((cl.info.claude_session.as_str(), cl.info.turns), ("a-1", 1));

        feed(&mut cl, "SessionStart", &of("b-2", "b-2", ""), 40);
        assert_eq!(cl.info.claude_session, "b-2");
        assert!(cl.info.workers.is_empty());
        feed(&mut cl, "PreInvocation", &of("b-2", "b-2", r#","invocationNum":0"#), 50);
        assert!(cl.info.busy);
        feed(&mut cl, "Stop", &of("b-2", "b-2", r#","fullyIdle":true"#), 60);
        assert_eq!((cl.info.busy, cl.info.turns, cl.info.attention), (false, 2, Attention::Wait));
        assert!(cl.info.workers.is_empty());
    }

    #[test]
    fn a_child_conversation_is_a_subagent_of_the_call_that_started_it() {
        let mut cl = Claude::default();
        feed(&mut cl, "SessionStart", &of("a-1", "a-1", ""), 10);
        let call = r#","toolCall":{"id":"c1","name":"invoke_subagent","args":{"Prompt":"p","Role":"Note Reader","TypeName":"research","Workspace":"branch"}}"#;
        feed(&mut cl, "PreToolUse", &of("a-1", "a-1", call), 20);
        let done = format!(
            r#"{call},"error":"","result":"Created the following subagent:\n{{\n  \"conversationId\":  \"{KID}\",\n  \"logAbsoluteUri\":  \"file:///x\"\n}}\nWait.""#
        );
        feed(&mut cl, "PostToolUse", &of("a-1", "a-1", &done), 30);
        feed(&mut cl, "SessionStart", &of(KID, "a-1", ""), 40);
        let w = &cl.info.workers[0];
        assert_eq!((cl.info.workers.len(), w.id.as_str(), w.kind.as_str()), (1, KID, "Note Reader"));
        assert_eq!((w.model.as_str(), w.worktree, w.background), ("carbon", true, true));
        assert_eq!(cl.info.claude_session, "a-1");

        let read = r#","toolCall":{"id":"c2","name":"read_file","args":{"Path":"/repo/Cargo.toml"}}"#;
        feed(&mut cl, "PreToolUse", &of(KID, "a-1", read), 50);
        assert_eq!((cl.info.workers[0].tool.as_str(), cl.info.workers[0].target.as_str()), ("read_file", "Cargo.toml"));
        feed(&mut cl, "PostToolUse", &of(KID, "a-1", read), 60);
        assert_eq!(cl.info.workers[0].calls, 1);
        feed(&mut cl, "Stop", &of(KID, "a-1", r#","fullyIdle":true"#), 70);
        assert_eq!((cl.info.workers[0].ended_ms, cl.info.turns), (Some(70), 0));

        feed(&mut cl, "SessionStart", &of("b-2", "b-2", ""), 80);
        feed(&mut cl, "Stop", &of(KID, "a-1", r#","fullyIdle":true"#), 90);
        assert_eq!(cl.info.claude_session, "b-2", "a late event of an old child does not switch back");
        assert!(cl.info.workers.is_empty());
    }

    #[test]
    fn every_id_in_the_launch_result_is_taken() {
        let two = format!(
            r#"Created: [{{"conversationId": "{KID}"}}, {{"conversationId":"{KID2}"}}] {{"conversationId": 3}} {{"conversationId":"--x"}}"#
        );
        assert_eq!(launched_ids(&two), [KID, KID2]);
        assert!(launched_ids("nothing").is_empty());
    }

    #[test]
    fn edits_and_appends_get_their_diff_from_the_daemon_memory() {
        let dir = haetty_testkit::run_dir("agy-edit");
        let file = dir.join("lib.rs");
        let path = s(file.to_str().unwrap()).to_string();
        std::fs::write(&file, "a\n1\n").unwrap();
        let mut cl = Claude::default();
        feed(&mut cl, "SessionStart", &of("a-1", "a-1", ""), 10);

        let edit = format!(
            r#","toolCall":{{"id":"e1","name":"edit_file","args":{{"Path":{path},"Target":"1","Replacement":"2"}}}}"#
        );
        feed(&mut cl, "PreToolUse", &of("a-1", "a-1", &edit), 20);
        assert!(!cl.patches().1[0].done);
        std::fs::write(&file, "a\n2\n").unwrap();
        for (_, payload, _) in hook("PostToolUse", &j(&of("a-1", "a-1", &edit)), None) {
            assert!(payload.get("tool_response").is_none(), "the reporter has no earlier content to send");
        }
        feed(&mut cl, "PostToolUse", &of("a-1", "a-1", &edit), 30);
        let patch = cl.patches().1[0].clone();
        assert!(patch.done);
        assert_eq!(patch.hunks[0].lines, [" a", "-1", "+2"]);
        assert_eq!(cl.last_edit().unwrap().after.0, "a\n2\n");

        let more = format!(
            r#","toolCall":{{"id":"e2","name":"write_file","args":{{"Path":{path},"Content":"3\n","Append":true}}}}"#
        );
        feed(&mut cl, "PreToolUse", &of("a-1", "a-1", &more), 40);
        std::fs::write(&file, "a\n2\n3\n").unwrap();
        feed(&mut cl, "PostToolUse", &of("a-1", "a-1", &more), 50);
        let v = cl.last_edit().unwrap();
        assert_eq!((v.before.0.as_str(), v.after.0.as_str()), ("a\n2\n", "a\n2\n3\n"));
        assert_eq!((v.meta.added, v.meta.removed), (1, 0));
        haetty_testkit::remove_dir_all(&dir);
    }

    #[test]
    fn no_event_names_a_transcript() {
        for event in ["SessionStart", "PreInvocation", "PreToolUse", "PostToolUse", "Stop"] {
            for id in ["a-1", KID] {
                let input = of(id, "a-1", r#","invocationNum":0,"toolCall":{"id":"c","name":"run_command","args":{}}"#);
                for (_, payload, _) in hook(event, &j(&input), None) {
                    assert!(!payload.to_string().contains("transcript"), "{event} {id}");
                }
            }
        }
    }

    #[test]
    fn statusline_normalizes_model_effort_context_and_cost() {
        let raw = j(
            r#"{"session_id":"s-9","model":{"display_name":"Gemini Carbon (High)"},"context_window":{"used_percentage":37,"context_window_size":1048576},"cost":{"estimated":0.045}}"#,
        );
        let mapped = statusline(&raw);
        let mut cl = Claude::default();
        assert!(cl.statusline(&mapped, 100));
        assert_eq!(cl.info.claude_session, "s-9");
        assert_eq!(cl.info.model, "Gemini Carbon");
        assert_eq!(cl.info.effort, "high");
        assert_eq!(cl.info.context_pct, Some(37.0));
        assert_eq!(cl.info.context_size, Some(1048576));
        assert_eq!(cl.info.cost_usd, Some(0.045));
    }
}
