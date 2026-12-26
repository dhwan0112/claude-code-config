use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

use haetty_proto::wire::{PreSnapshot, WireHunk};

use crate::json::{obj, s, Json};

const MAX_PENDING_AGENTS: usize = 32;
const MAX_SUBAGENTS: usize = 200;
const MAX_EDIT_BASES: usize = 32;
const TAIL_BYTES: u64 = 256 << 10;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PendingAgent {
    pub call_id: String,
    pub kind: String,
    pub role: String,
    pub model: String,
    pub worktree: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SubMeta {
    pub id: String,
    pub kind: String,
    pub role: String,
    pub model: String,
    pub worktree: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct EditBase {
    pub call_id: String,
    pub path: String,
    pub before: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SessionTrack {
    pub root_id: String,
    pub transcript_path: String,
    pub pending_agents: Vec<PendingAgent>,
    pub subagents: Vec<SubMeta>,
    pub edit_bases: Vec<EditBase>,
}

impl SessionTrack {
    pub fn to_json(&self) -> Json {
        let pending = self
            .pending_agents
            .iter()
            .map(|p| {
                obj([
                    ("call_id", s(&p.call_id)),
                    ("kind", s(&p.kind)),
                    ("role", s(&p.role)),
                    ("model", s(&p.model)),
                    ("worktree", Json::Bool(p.worktree)),
                ])
            })
            .collect();
        let subs = self
            .subagents
            .iter()
            .map(|a| {
                obj([
                    ("id", s(&a.id)),
                    ("kind", s(&a.kind)),
                    ("role", s(&a.role)),
                    ("model", s(&a.model)),
                    ("worktree", Json::Bool(a.worktree)),
                ])
            })
            .collect();
        let bases = self
            .edit_bases
            .iter()
            .map(|b| obj([("call_id", s(&b.call_id)), ("path", s(&b.path)), ("before", s(&b.before))]))
            .collect();
        obj([
            ("root_id", s(&self.root_id)),
            ("transcript_path", s(&self.transcript_path)),
            ("pending_agents", Json::Arr(pending)),
            ("subagents", Json::Arr(subs)),
            ("edit_bases", Json::Arr(bases)),
        ])
    }

    pub fn from_json(j: &Json) -> SessionTrack {
        let str_of = |v: &Json, k: &str| v.get(k).and_then(Json::str).unwrap_or_default().to_string();
        let pending_agents = j
            .get("pending_agents")
            .and_then(Json::arr)
            .map(|a| {
                a.iter()
                    .map(|p| PendingAgent {
                        call_id: str_of(p, "call_id"),
                        kind: str_of(p, "kind"),
                        role: str_of(p, "role"),
                        model: str_of(p, "model"),
                        worktree: p.get("worktree").and_then(Json::bool).unwrap_or(false),
                    })
                    .collect()
            })
            .unwrap_or_default();
        let subagents = j
            .get("subagents")
            .and_then(Json::arr)
            .map(|a| {
                a.iter()
                    .map(|p| SubMeta {
                        id: str_of(p, "id"),
                        kind: str_of(p, "kind"),
                        role: str_of(p, "role"),
                        model: str_of(p, "model"),
                        worktree: p.get("worktree").and_then(Json::bool).unwrap_or(false),
                    })
                    .collect()
            })
            .unwrap_or_default();
        let edit_bases = j
            .get("edit_bases")
            .and_then(Json::arr)
            .map(|a| {
                a.iter()
                    .map(|b| EditBase {
                        call_id: str_of(b, "call_id"),
                        path: str_of(b, "path"),
                        before: str_of(b, "before"),
                    })
                    .collect()
            })
            .unwrap_or_default();
        SessionTrack {
            root_id: str_of(j, "root_id"),
            transcript_path: str_of(j, "transcript_path"),
            pending_agents,
            subagents,
            edit_bases,
        }
    }

    pub fn load(path: &Path) -> SessionTrack {
        std::fs::read_to_string(path)
            .ok()
            .and_then(|t| Json::parse(&t).ok())
            .map(|j| Self::from_json(&j))
            .unwrap_or_default()
    }

    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        let tmp = path.with_extension(format!("tmp-{}", std::process::id()));
        let bytes = self.to_json().to_string();
        write_private(&tmp, bytes.as_bytes())?;
        if let Err(e) = std::fs::rename(&tmp, path) {
            let _ = std::fs::remove_file(&tmp);
            return Err(e);
        }
        Ok(())
    }
}

fn write_private(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    use std::io::Write as _;
    let mut o = std::fs::OpenOptions::new();
    o.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        o.mode(0o600);
    }
    o.open(path)?.write_all(bytes)?;
    #[cfg(windows)]
    let _ = haetty_proto::transport::owner_only(path);
    Ok(())
}

pub type OutHook = (String, Json, Option<PreSnapshot>);

fn text(j: &Json, path: &[&str]) -> String {
    j.at(path).and_then(Json::str).unwrap_or_default().to_string()
}

pub fn edit_path(args: &Json) -> Option<&str> {
    args.get("Path").or_else(|| args.get("path")).and_then(Json::str).filter(|s| !s.is_empty())
}

pub fn is_agy_edit_tool(name: &str) -> bool {
    matches!(name, "edit_file" | "write_file")
}

pub fn pre_snapshot(input: &str) -> Option<PreSnapshot> {
    let j = Json::parse(input).ok()?;
    let tool = j.at(&["toolCall", "name"]).and_then(Json::str)?;
    if !is_agy_edit_tool(tool) {
        return None;
    }
    let args = j.at(&["toolCall", "args"])?;
    let path = edit_path(args)?;
    Some(haetty_cc::edit::snapshot(path))
}

fn translate_edit_tool(tool: &str, args: &Json, before: Option<&str>) -> Option<(&'static str, Json)> {
    let path = edit_path(args)?;
    match tool {
        "write_file" => {
            let content = args.get("Content").or_else(|| args.get("content")).and_then(Json::str)?;
            let append = args.get("Append").or_else(|| args.get("append")).and_then(Json::bool).unwrap_or(false);
            let full = if append { format!("{}{content}", before.unwrap_or_default()) } else { content.to_string() };
            Some(("Write", obj([("file_path", s(path)), ("content", s(full))])))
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

fn ensure_subagent(track: &mut SessionTrack, conv_id: &str, model_hint: &str) -> (SubMeta, Vec<OutHook>) {
    if let Some(existing) = track.subagents.iter().find(|a| a.id == conv_id).cloned() {
        return (existing, vec![]);
    }
    let pending = if !track.pending_agents.is_empty() { Some(track.pending_agents.remove(0)) } else { None };
    let (call_id, kind, role, mut model, worktree) = match pending {
        Some(p) => (p.call_id, p.kind, p.role, p.model, p.worktree),
        None => (String::new(), "subagent".to_string(), String::new(), String::new(), false),
    };
    if model.is_empty() || model == "inherit" || model == "auto" {
        model = model_hint.to_string();
    }
    let display_kind = if !role.is_empty() {
        role.clone()
    } else if !kind.is_empty() {
        kind.clone()
    } else {
        "subagent".to_string()
    };
    let meta = SubMeta {
        id: conv_id.to_string(),
        kind: display_kind.clone(),
        role: role.clone(),
        model: model.clone(),
        worktree,
    };
    if track.subagents.len() >= MAX_SUBAGENTS {
        track.subagents.remove(0);
    }
    track.subagents.push(meta.clone());

    let mut out = vec![(
        "SubagentStart".to_string(),
        obj([("session_id", s(&track.root_id)), ("agent_id", s(conv_id)), ("agent_type", s(&display_kind))]),
        None,
    )];
    if !call_id.is_empty() {
        let mut ti = obj([("subagent_type", s(&display_kind)), ("description", s(&role))]);
        if worktree {
            ti.set("isolation", s("worktree"));
        }
        let mut tr = obj([("agentId", s(conv_id)), ("status", s("async_launched"))]);
        if !model.is_empty() {
            tr.set("resolvedModel", s(&model));
        }
        out.push((
            "PostToolUse".to_string(),
            obj([
                ("session_id", s(&track.root_id)),
                ("tool_name", s("Agent")),
                ("tool_use_id", s(&call_id)),
                ("tool_input", ti),
                ("tool_response", tr),
            ]),
            None,
        ));
    }
    (meta, out)
}

pub fn hook(track: &mut SessionTrack, event: &str, j: &Json, snapshot: Option<PreSnapshot>) -> Vec<OutHook> {
    let conv_id = text(j, &["conversationId"]);
    let tp = text(j, &["transcriptPath"]);
    let model = text(j, &["modelName"]);
    if conv_id.is_empty() {
        return vec![];
    }
    if track.root_id.is_empty()
        || (event == "SessionStart" && track.pending_agents.is_empty() && track.root_id == conv_id)
    {
        track.root_id = conv_id.clone();
        if !tp.is_empty() {
            track.transcript_path = tp.clone();
        }
    }
    let is_root = conv_id == track.root_id;
    if is_root && !tp.is_empty() {
        track.transcript_path = tp.clone();
    }
    let mut out: Vec<OutHook> = vec![];
    let sub_meta = if !is_root {
        let (m, started) = ensure_subagent(track, &conv_id, &model);
        out.extend(started);
        Some(m)
    } else {
        None
    };

    match event {
        "SessionStart" if is_root => {
            track.pending_agents.clear();
            track.subagents.clear();
            track.edit_bases.clear();
            out.push((
                "SessionStart".into(),
                obj([
                    ("session_id", s(&track.root_id)),
                    ("transcript_path", s(&track.transcript_path)),
                    ("source", s("startup")),
                ]),
                None,
            ));
        }
        "SessionStart" => {}
        "PreInvocation" if is_root => {
            let inv = j.get("invocationNum").and_then(Json::num).unwrap_or(0.0) as u64;
            if inv == 0 {
                out.push((
                    "UserPromptSubmit".into(),
                    obj([("session_id", s(&track.root_id)), ("transcript_path", s(&track.transcript_path))]),
                    None,
                ));
            }
        }
        "PreToolUse" => {
            let call_id = text(j, &["toolCall", "id"]);
            let tool = text(j, &["toolCall", "name"]);
            let args = j.at(&["toolCall", "args"]);
            if tool == "invoke_subagent" {
                let role = args.and_then(|a| a.get("Role")).and_then(Json::str).unwrap_or_default().to_string();
                let kind = args.and_then(|a| a.get("TypeName")).and_then(Json::str).unwrap_or("subagent").to_string();
                let sub_model = args.and_then(|a| a.get("Model")).and_then(Json::str).unwrap_or_default().to_string();
                let ws = args.and_then(|a| a.get("Workspace")).and_then(Json::str).unwrap_or_default();
                let worktree = matches!(ws, "branch" | "share");
                if track.pending_agents.len() >= MAX_PENDING_AGENTS {
                    track.pending_agents.remove(0);
                }
                let display_kind = if !role.is_empty() { role.clone() } else { kind.clone() };
                track.pending_agents.push(PendingAgent {
                    call_id: call_id.clone(),
                    kind,
                    role: role.clone(),
                    model: sub_model,
                    worktree,
                });
                let mut ti = obj([("subagent_type", s(&display_kind)), ("description", s(&role))]);
                if worktree {
                    ti.set("isolation", s("worktree"));
                }
                let mut ev = obj([
                    ("session_id", s(&track.root_id)),
                    ("tool_name", s("Agent")),
                    ("tool_use_id", s(&call_id)),
                    ("tool_input", ti),
                ]);
                if let Some(sm) = &sub_meta {
                    ev.set("agent_id", s(&sm.id));
                    ev.set("agent_type", s(&sm.kind));
                }
                out.push(("PreToolUse".into(), ev, None));
            } else if is_agy_edit_tool(&tool) {
                let before = snapshot.as_ref().and_then(haetty_cc::edit::base).map(str::to_string);
                if let (Some(args), Some((cc_tool, ti))) =
                    (args, args.and_then(|a| translate_edit_tool(&tool, a, before.as_deref())))
                {
                    if let (Some(b), Some(p)) = (&before, edit_path(args)) {
                        if !call_id.is_empty() && !haetty_cc::edit::looks_secret(p) {
                            if track.edit_bases.len() >= MAX_EDIT_BASES {
                                track.edit_bases.remove(0);
                            }
                            track.edit_bases.push(EditBase {
                                call_id: call_id.clone(),
                                path: p.to_string(),
                                before: b.clone(),
                            });
                        }
                    }
                    let mut ev = obj([
                        ("session_id", s(&track.root_id)),
                        ("tool_name", s(cc_tool)),
                        ("tool_use_id", s(&call_id)),
                        ("tool_input", ti),
                    ]);
                    if let Some(sm) = &sub_meta {
                        ev.set("agent_id", s(&sm.id));
                        ev.set("agent_type", s(&sm.kind));
                    }
                    out.push(("PreToolUse".into(), ev, snapshot));
                }
            } else {
                let mut ev = obj([
                    ("session_id", s(&track.root_id)),
                    ("tool_name", s(&tool)),
                    ("tool_use_id", s(&call_id)),
                    ("tool_input", generic_tool_input(args)),
                ]);
                if let Some(sm) = &sub_meta {
                    ev.set("agent_id", s(&sm.id));
                    ev.set("agent_type", s(&sm.kind));
                }
                out.push((haetty_cc::settings::PRE_ALL.into(), ev, None));
            }
        }
        "PostToolUse" => {
            let call_id = text(j, &["toolCall", "id"]);
            let tool = text(j, &["toolCall", "name"]);
            let args = j.at(&["toolCall", "args"]);
            let failed = j.get("error").and_then(Json::str).is_some_and(|e| !e.is_empty());
            if tool == "invoke_subagent" {
                if failed {
                    track.pending_agents.retain(|p| p.call_id != call_id);
                    let role = args.and_then(|a| a.get("Role")).and_then(Json::str).unwrap_or("subagent");
                    let mut ev = obj([
                        ("session_id", s(&track.root_id)),
                        ("tool_name", s("Agent")),
                        ("tool_use_id", s(&call_id)),
                        ("tool_input", obj([("subagent_type", s(role)), ("description", s(role))])),
                    ]);
                    if let Some(sm) = &sub_meta {
                        ev.set("agent_id", s(&sm.id));
                        ev.set("agent_type", s(&sm.kind));
                    }
                    out.push(("PostToolUseFailure".into(), ev, None));
                }
            } else if is_agy_edit_tool(&tool) {
                let kept =
                    track.edit_bases.iter().position(|b| b.call_id == call_id).map(|i| track.edit_bases.remove(i));
                if failed {
                    let mut ev = obj([
                        ("session_id", s(&track.root_id)),
                        ("tool_name", s("Edit")),
                        ("tool_use_id", s(&call_id)),
                    ]);
                    if let Some(sm) = &sub_meta {
                        ev.set("agent_id", s(&sm.id));
                        ev.set("agent_type", s(&sm.kind));
                    }
                    out.push(("PostToolUseFailure".into(), ev, None));
                } else if let Some((cc_tool, ti)) =
                    args.and_then(|a| translate_edit_tool(&tool, a, kept.as_ref().map(|b| b.before.as_str())))
                {
                    let mut ev = obj([
                        ("session_id", s(&track.root_id)),
                        ("tool_name", s(cc_tool)),
                        ("tool_use_id", s(&call_id)),
                        ("tool_input", ti.clone()),
                    ]);
                    if let Some(b) = kept {
                        if let Some(after) = haetty_cc::edit::apply_edit(cc_tool, &ti, Some(&b.before)) {
                            let hunks = haetty_cc::patch::hunks_of(&b.before, &after);
                            if !hunks.is_empty() {
                                ev.set("tool_response", obj([("structuredPatch", hunks_json(&hunks))]));
                            }
                        }
                    }
                    if let Some(sm) = &sub_meta {
                        ev.set("agent_id", s(&sm.id));
                        ev.set("agent_type", s(&sm.kind));
                    }
                    out.push(("PostToolUse".into(), ev, None));
                }
            } else {
                let name = if failed { "PostToolUseFailure" } else { "PostToolUse" };
                let mut ev = obj([
                    ("session_id", s(&track.root_id)),
                    ("tool_name", s(&tool)),
                    ("tool_use_id", s(&call_id)),
                    ("tool_input", generic_tool_input(args)),
                ]);
                if let Some(sm) = &sub_meta {
                    ev.set("agent_id", s(&sm.id));
                    ev.set("agent_type", s(&sm.kind));
                }
                out.push((name.into(), ev, None));
            }
        }
        "Stop" if is_root => {
            let reason = text(j, &["terminationReason"]);
            let kind = if reason == "ERROR" { "StopFailure" } else { "Stop" };
            let fully_idle = j.get("fullyIdle").and_then(Json::bool).unwrap_or(true);
            let mut ev = obj([("session_id", s(&track.root_id)), ("transcript_path", s(&track.transcript_path))]);
            if !fully_idle {
                ev.set("background_tasks", Json::Arr(vec![obj([("id", s("bg"))])]));
            }
            if let Some(last) = last_planner_text(Path::new(&track.transcript_path)) {
                ev.set("last_assistant_message", s(last));
            }
            out.push((kind.into(), ev, None));
        }
        "Stop" => {
            if let Some(sm) = sub_meta {
                let mut ev =
                    obj([("session_id", s(&track.root_id)), ("agent_id", s(&sm.id)), ("agent_type", s(&sm.kind))]);
                if !tp.is_empty() {
                    if let Some(last) = last_planner_text(Path::new(&tp)) {
                        ev.set("last_assistant_message", s(last));
                    }
                }
                out.push(("SubagentStop".into(), ev, None));
            }
        }
        _ => {}
    }
    out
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

pub fn statusline(j: &Json, transcript_hint: Option<&Path>) -> Json {
    let sid = text(j, &["session_id"]);
    let raw_model =
        j.at(&["model", "display_name"]).or_else(|| j.at(&["model", "id"])).and_then(Json::str).unwrap_or_default();
    let (model, effort) = split_model_effort(raw_model);
    let mut out = obj([("session_id", s(&sid)), ("model", obj([("display_name", s(&model))]))]);
    if !effort.is_empty() {
        out.set("effort", obj([("level", s(&effort))]));
    }
    if let Some(cw) = j.get("context_window") {
        out.set("context_window", cw.clone());
    }
    if let Some(est) = j.at(&["cost", "estimated"]).or_else(|| j.at(&["cost", "total_cost_usd"])).and_then(Json::num) {
        out.set("cost", obj([("total_cost_usd", Json::Num(est))]));
    }
    if let Some(ratio) = transcript_hint.and_then(latest_cache_hit_ratio) {
        out.set("prompt_cache", obj([("hit_ratio", Json::Num(ratio)), ("warm", Json::Bool(ratio > 0.0))]));
    }
    out
}

pub fn last_planner_text(path: &Path) -> Option<String> {
    let tail = read_tail(path, TAIL_BYTES)?;
    let mut found = None;
    for line in tail.lines() {
        let Ok(j) = Json::parse(line) else { continue };
        if j.get("type").and_then(Json::str) == Some("PLANNER_RESPONSE") {
            if let Some(c) = j.get("content").and_then(Json::str).filter(|c| !c.trim().is_empty()) {
                found = Some(c.to_string());
            }
        }
    }
    found
}

fn latest_cache_hit_ratio(path: &Path) -> Option<f64> {
    let tail = read_tail(path, TAIL_BYTES)?;
    let mut latest = None;
    for line in tail.lines() {
        let Ok(j) = Json::parse(line) else { continue };
        if j.get("type").and_then(Json::str) != Some("PLANNER_RESPONSE") {
            continue;
        }
        let inp = j.get("input_tokens").and_then(Json::num).unwrap_or(0.0);
        let cache = j.get("cache_read_tokens").and_then(Json::num).unwrap_or(0.0);
        let total = inp + cache;
        if total > 0.0 {
            latest = Some(cache / total);
        }
    }
    latest
}

fn read_tail(path: &Path, max: u64) -> Option<String> {
    let mut f = std::fs::File::open(path).ok()?;
    let len = f.metadata().ok()?.len();
    let cut = len > max;
    if cut {
        f.seek(SeekFrom::Start(len - max)).ok()?;
    }
    let mut buf = Vec::new();
    f.take(max).read_to_end(&mut buf).ok()?;
    let s = String::from_utf8_lossy(&buf).into_owned();
    if cut {
        Some(s.split_once('\n').map_or_else(String::new, |(_, r)| r.to_string()))
    } else {
        Some(s)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use haetty_cc::Claude;
    use haetty_proto::wire::{Attention, Secret, SnapStatus};

    fn j(t: &str) -> Json {
        Json::parse(t).unwrap()
    }

    #[test]
    fn drives_claude_state_for_turns_edits_patches_and_subagents() {
        let mut track = SessionTrack::default();
        let mut cl = Claude::default();

        let start =
            j(r#"{"conversationId":"root-1","transcriptPath":"/tmp/t.jsonl","modelName":"Gemini Carbon (Medium)"}"#);
        for (ev, payload, snap) in hook(&mut track, "SessionStart", &start, None) {
            cl.hook(&ev, &payload, 10, snap);
        }
        assert_eq!(cl.info.claude_session, "root-1");

        let pre_inv = j(r#"{"conversationId":"root-1","transcriptPath":"/tmp/t.jsonl","invocationNum":0}"#);
        for (ev, payload, snap) in hook(&mut track, "PreInvocation", &pre_inv, None) {
            cl.hook(&ev, &payload, 20, snap);
        }
        assert!(cl.info.busy);

        let snap = PreSnapshot {
            path: "/repo/src/lib.rs".into(),
            status: SnapStatus::Copied,
            text: Secret(Some("fn a() {\n    1\n}\n".into())),
        };
        let pre_edit = j(
            r#"{"conversationId":"root-1","toolCall":{"id":"call-1","name":"edit_file","args":{"Path":"/repo/src/lib.rs","Target":"    1","Replacement":"    2"}}}"#,
        );
        for (ev, payload, sn) in hook(&mut track, "PreToolUse", &pre_edit, Some(snap)) {
            cl.hook(&ev, &payload, 30, sn);
        }
        assert_eq!(cl.patches().1.len(), 1);
        assert!(!cl.patches().1[0].done);

        let post_edit = j(
            r#"{"conversationId":"root-1","toolCall":{"id":"call-1","name":"edit_file","args":{"Path":"/repo/src/lib.rs","Target":"    1","Replacement":"    2"}}}"#,
        );
        for (ev, payload, sn) in hook(&mut track, "PostToolUse", &post_edit, None) {
            cl.hook(&ev, &payload, 40, sn);
        }
        assert_eq!(cl.info.files.len(), 1);
        assert_eq!((cl.info.files[0].added, cl.info.files[0].removed), (1, 1));
        assert!(cl.patches().1[0].done);
        let edit_view = cl.last_edit().unwrap();
        assert_eq!(edit_view.after.0, "fn a() {\n    2\n}\n");

        let pre_sub = j(
            r#"{"conversationId":"root-1","toolCall":{"id":"sub-call-1","name":"invoke_subagent","args":{"Role":"Crate Reader","TypeName":"research","Model":"flash","Workspace":"branch"}}}"#,
        );
        for (ev, payload, sn) in hook(&mut track, "PreToolUse", &pre_sub, None) {
            cl.hook(&ev, &payload, 50, sn);
        }

        let child_tool = j(
            r#"{"conversationId":"child-1","modelName":"Gemini Helium","toolCall":{"id":"c1","name":"read_file","args":{"Path":"/repo/Cargo.toml"}}}"#,
        );
        for (ev, payload, sn) in hook(&mut track, "PreToolUse", &child_tool, None) {
            cl.hook(&ev, &payload, 60, sn);
        }
        assert_eq!(cl.info.workers.len(), 1);
        assert_eq!(cl.info.workers[0].id, "child-1");
        assert_eq!(cl.info.workers[0].kind, "Crate Reader");
        assert_eq!(cl.info.workers[0].tool, "read_file");
        assert_eq!(cl.info.workers[0].target, "Cargo.toml");
        assert!(cl.info.workers[0].worktree);

        for (ev, payload, sn) in hook(&mut track, "PostToolUse", &child_tool, None) {
            cl.hook(&ev, &payload, 70, sn);
        }
        assert_eq!(cl.info.workers[0].calls, 1);

        let child_stop = j(r#"{"conversationId":"child-1","terminationReason":"NO_TOOL_CALL","fullyIdle":true}"#);
        for (ev, payload, sn) in hook(&mut track, "Stop", &child_stop, None) {
            cl.hook(&ev, &payload, 80, sn);
        }
        assert!(cl.info.workers[0].ended_ms.is_some());

        let root_stop = j(r#"{"conversationId":"root-1","terminationReason":"NO_TOOL_CALL","fullyIdle":true}"#);
        for (ev, payload, sn) in hook(&mut track, "Stop", &root_stop, None) {
            cl.hook(&ev, &payload, 90, sn);
        }
        assert!(!cl.info.busy);
        assert_eq!(cl.info.turns, 1);
        assert_eq!(cl.info.attention, Attention::Wait);
    }

    #[test]
    fn statusline_normalizes_model_effort_context_and_cost() {
        let raw = j(
            r#"{"session_id":"s-9","model":{"display_name":"Gemini Carbon (High)"},"context_window":{"used_percentage":37,"context_window_size":1048576},"cost":{"estimated":0.045}}"#,
        );
        let mapped = statusline(&raw, None);
        let mut cl = Claude::default();
        assert!(cl.statusline(&mapped, 100));
        assert_eq!(cl.info.claude_session, "s-9");
        assert_eq!(cl.info.model, "Gemini Carbon");
        assert_eq!(cl.info.effort, "high");
        assert_eq!(cl.info.context_pct, Some(37.0));
        assert_eq!(cl.info.context_size, Some(1048576));
        assert_eq!(cl.info.cost_usd, Some(0.045));
    }

    #[test]
    fn session_track_round_trips_through_json() {
        let t = SessionTrack {
            root_id: "r1".into(),
            transcript_path: "/x/transcript.jsonl".into(),
            pending_agents: vec![PendingAgent {
                call_id: "c1".into(),
                kind: "research".into(),
                role: "Reader".into(),
                model: "flash".into(),
                worktree: true,
            }],
            subagents: vec![SubMeta {
                id: "s1".into(),
                kind: "Reader".into(),
                role: "Reader".into(),
                model: "flash".into(),
                worktree: false,
            }],
            edit_bases: vec![EditBase { call_id: "e1".into(), path: "/a.rs".into(), before: "hi".into() }],
        };
        assert_eq!(SessionTrack::from_json(&t.to_json()), t);
        let dir = haetty_testkit::run_dir("agy-track-save");
        let p = dir.join("agy-session-s1.json");
        t.save(&p).expect("first save");
        let mut t2 = SessionTrack::load(&p);
        assert_eq!(t2, t);
        t2.edit_bases.push(EditBase { call_id: "e2".into(), path: "/b.rs".into(), before: "line1\nline2\n".into() });
        t2.save(&p).expect("second save overwriting existing file");
        assert_eq!(SessionTrack::load(&p), t2);
        haetty_testkit::remove_dir_all(&dir);
    }
}
