use std::collections::HashSet;
use std::io::BufRead;
use std::path::PathBuf;

use haetty_cc::transcript::{Report, ResultSize, Summary, Tokens, NO_TOOL};

use crate::json::Json;

const TARGET_CHARS: usize = 120;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AgentRecord {
    pub prompt: String,
    pub calls: Vec<(String, String, String)>,
    pub errors: Vec<String>,
    pub last: String,
    pub tokens_in: u64,
    pub tokens_out: u64,
}

fn unquote(v: &str) -> &str {
    v.strip_prefix('"').and_then(|s| s.strip_suffix('"')).unwrap_or(v)
}

pub fn tool_target(name: &str, args: Option<&Json>) -> String {
    let Some(args) = args else { return String::new() };
    let field = |k: &str| args.get(k).and_then(Json::str).map(unquote).unwrap_or("");
    let raw = match name {
        "run_command" => {
            let cmd = field("CommandLine");
            if cmd.is_empty() {
                field("toolSummary")
            } else {
                cmd
            }
        }
        "read_file" | "edit_file" | "write_file" => field("Path"),
        "search_web" => field("query"),
        "invoke_subagent" => field("Role"),
        "run_workflow" => field("Description"),
        _ => {
            let p = field("Path");
            if !p.is_empty() {
                p
            } else {
                field("query")
            }
        }
    };
    let flat: String = raw.chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
    if flat.chars().count() > TARGET_CHARS {
        let cut: String = flat.chars().take(TARGET_CHARS).collect();
        format!("{cut}…")
    } else {
        flat
    }
}

pub fn short_tool_target(name: &str, args: Option<&Json>) -> String {
    let full = tool_target(name, args);
    if matches!(name, "read_file" | "edit_file" | "write_file") {
        let t = full.trim_end_matches(['/', '\\']);
        return t.rsplit(['/', '\\']).next().unwrap_or(t).chars().take(80).collect();
    }
    full.chars().take(80).collect()
}

pub fn extract_user_request(content: &str) -> String {
    if let Some((_, after)) = content.split_once("<USER_REQUEST>") {
        if let Some((body, _)) = after.split_once("</USER_REQUEST>") {
            return body.trim().to_string();
        }
    }
    content.trim().to_string()
}

fn time_of(j: &Json) -> String {
    let t = j.get("created_at").and_then(Json::str).unwrap_or("");
    t.get(11..19).unwrap_or("").to_string()
}

fn first_line(s: &str) -> String {
    s.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or("").chars().take(300).collect()
}

#[derive(Default)]
struct Reader {
    report: Report,
    seen_steps: HashSet<u64>,
    pending_tools: Vec<(String, String)>,
    last_tool: Option<String>,
}

impl Reader {
    fn push(&mut self, line: &str) {
        if line.trim().is_empty() {
            return;
        }
        self.report.records += 1;
        let Ok(v) = Json::parse(line) else {
            self.report.bad_lines += 1;
            return;
        };
        let step = v.get("step_index").and_then(Json::num).map(|n| n as u64);
        match v.get("type").and_then(Json::str) {
            Some("USER_INPUT") => {
                self.pending_tools.clear();
                self.last_tool = None;
            }
            Some("PLANNER_RESPONSE") => {
                if let Some(idx) = step {
                    if !self.seen_steps.insert(idx) {
                        return;
                    }
                }
                let n = |k: &str| v.get(k).and_then(Json::num).map(|x| x.max(0.0) as u64).unwrap_or(0);
                let t = Tokens {
                    input: n("input_tokens"),
                    output: n("output_tokens"),
                    cache_write: 0,
                    cache_read: n("cache_read_tokens"),
                };
                if t.sum() > 0 {
                    self.report.responses += 1;
                    self.report.totals.add(&t);
                    self.report.context = t.input.saturating_add(t.cache_read);
                    let key = self.last_tool.clone().unwrap_or_else(|| NO_TOOL.to_string());
                    let entry = self.report.by_tool.entry(key).or_default();
                    entry.responses += 1;
                    entry.tokens.add(&t);
                }
                self.pending_tools.clear();
                if let Some(calls) = v.get("tool_calls").and_then(Json::arr) {
                    for c in calls {
                        let name = c.get("name").and_then(Json::str).unwrap_or("?").to_string();
                        let target = tool_target(&name, c.get("args"));
                        self.report.tool_calls += 1;
                        self.pending_tools.push((name.clone(), target));
                        self.last_tool = Some(name);
                    }
                } else {
                    self.last_tool = None;
                }
            }
            Some("GENERIC") => {
                let bytes = v.get("content").and_then(Json::str).map_or(0, |s| s.len() as u64);
                if !self.pending_tools.is_empty() {
                    let (tool, target) = self.pending_tools.remove(0);
                    self.last_tool = Some(tool.clone());
                    self.report.results.push(ResultSize { tool, target, bytes });
                }
            }
            _ => {}
        }
    }
}

pub fn analyze_str(name: &str, text: &str) -> Report {
    let mut r = Reader::default();
    r.report.name = name.to_string();
    for line in text.lines() {
        r.push(line);
    }
    r.report
}

pub fn analyze_reader(name: &str, mut input: impl BufRead) -> std::io::Result<Report> {
    let mut r = Reader::default();
    r.report.name = name.to_string();
    let mut buf = Vec::new();
    loop {
        buf.clear();
        if input.read_until(b'\n', &mut buf)? == 0 {
            break;
        }
        r.push(String::from_utf8_lossy(&buf).trim_end());
    }
    Ok(r.report)
}

pub struct Tracker {
    path: PathBuf,
    offset: u64,
    reader: Reader,
}

impl Tracker {
    pub fn new(path: impl Into<PathBuf>) -> Tracker {
        Tracker { path: path.into(), offset: 0, reader: Reader::default() }
    }

    pub fn refresh(&mut self) -> std::io::Result<()> {
        use std::io::{Seek, SeekFrom};
        let mut file = match std::fs::File::open(&self.path) {
            Ok(f) => f,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
            Err(e) => return Err(e),
        };
        if file.metadata()?.len() < self.offset {
            self.offset = 0;
            self.reader = Reader::default();
        }
        file.seek(SeekFrom::Start(self.offset))?;
        let mut input = std::io::BufReader::new(file);
        let mut buf = Vec::new();
        loop {
            buf.clear();
            if input.read_until(b'\n', &mut buf)? == 0 || buf.last() != Some(&b'\n') {
                break;
            }
            self.offset += buf.len() as u64;
            self.reader.push(String::from_utf8_lossy(&buf).trim_end());
        }
        Ok(())
    }

    pub fn summary(&self) -> Summary {
        Summary {
            responses: self.reader.report.responses,
            totals: self.reader.report.totals,
            context: self.reader.report.context,
        }
    }
}

pub fn is_agy_jsonl(text: &str) -> bool {
    for line in text.lines().take(5) {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if let Ok(j) = Json::parse(trimmed) {
            return j.get("step_index").is_some()
                || matches!(j.get("type").and_then(Json::str), Some("USER_INPUT" | "PLANNER_RESPONSE" | "GENERIC"));
        }
    }
    false
}

pub fn parse_agent_record(text: &str, cut: bool) -> AgentRecord {
    let mut r = AgentRecord::default();
    for line in text.lines() {
        let Ok(j) = Json::parse(line) else { continue };
        let kind = j.get("type").and_then(Json::str).unwrap_or("");
        match kind {
            "USER_INPUT" => {
                if r.prompt.is_empty() && !cut {
                    if let Some(c) = j.get("content").and_then(Json::str) {
                        r.prompt = first_line(&extract_user_request(c));
                    }
                }
            }
            "PLANNER_RESPONSE" => {
                let n = |k: &str| j.get(k).and_then(Json::num).unwrap_or(0.0).max(0.0) as u64;
                r.tokens_in = r.tokens_in.saturating_add(n("input_tokens") + n("cache_read_tokens"));
                r.tokens_out = r.tokens_out.saturating_add(n("output_tokens"));
                if let Some(calls) = j.get("tool_calls").and_then(Json::arr) {
                    let t = time_of(&j);
                    for c in calls {
                        let name = c.get("name").and_then(Json::str).unwrap_or("").to_string();
                        let target = short_tool_target(&name, c.get("args"));
                        r.calls.push((t.clone(), name, target));
                    }
                }
                if let Some(c) = j.get("content").and_then(Json::str).filter(|s| !s.trim().is_empty()) {
                    r.last = c.trim().chars().take(4000).collect();
                }
            }
            "GENERIC" => {
                let failed = j.get("exit_code").and_then(Json::num).is_some_and(|c| c as i64 != 0)
                    || j.get("status").and_then(Json::str) == Some("ERROR");
                if failed {
                    let msg = j.get("content").and_then(Json::str).map(first_line).unwrap_or_default();
                    r.errors.push(format!("{} {msg}", time_of(&j)));
                }
            }
            _ => {}
        }
    }
    r
}

#[cfg(test)]
mod tests {
    use super::*;

    const AGY_SAMPLE: &str = concat!(
        r#"{"step_index":0,"source":"USER_EXPLICIT","type":"USER_INPUT","status":"DONE","created_at":"2026-12-26T18:02:18Z","content":"<USER_REQUEST>\nRead Cargo.toml\n</USER_REQUEST>"}"#,
        "\n",
        r#"{"step_index":1,"source":"MODEL","type":"PLANNER_RESPONSE","status":"DONE","created_at":"2026-12-26T18:02:20Z","model":"gemini-4-carbon-medium","input_tokens":1000,"cache_read_tokens":4000,"output_tokens":120,"tool_calls":[{"name":"read_file","args":{"Path":"\"C:\\\\repo\\\\Cargo.toml\""}}]}"#,
        "\n",
        r#"{"step_index":2,"source":"MODEL","type":"GENERIC","status":"DONE","created_at":"2026-12-26T18:02:21Z","content":"[package]\nname = \"haetty\""}"#,
        "\n",
        r#"{"step_index":3,"source":"MODEL","type":"PLANNER_RESPONSE","status":"DONE","created_at":"2026-12-26T18:02:25Z","model":"gemini-4-carbon-medium","input_tokens":500,"cache_read_tokens":5000,"output_tokens":80,"content":"All checked."}"#,
        "\n",
    );

    #[test]
    fn analyzes_agy_transcript_tokens_context_and_agent_record() {
        assert!(is_agy_jsonl(AGY_SAMPLE));
        let rep = analyze_str("agy-1", AGY_SAMPLE);
        assert_eq!(rep.responses, 2);
        assert_eq!(rep.tool_calls, 1);
        assert_eq!(rep.totals, Tokens { input: 1500, output: 200, cache_write: 0, cache_read: 9000 });
        assert_eq!(rep.context, 5500);
        assert_eq!(rep.by_tool["read_file"].responses, 1);
        assert_eq!(rep.results.len(), 1);

        let rec = parse_agent_record(AGY_SAMPLE, false);
        assert_eq!(rec.prompt, "Read Cargo.toml");
        assert_eq!(rec.calls, vec![("18:02:20".into(), "read_file".into(), "Cargo.toml".into())]);
        assert_eq!(rec.last, "All checked.");
        assert_eq!((rec.tokens_in, rec.tokens_out), (10500, 200));
    }
}
