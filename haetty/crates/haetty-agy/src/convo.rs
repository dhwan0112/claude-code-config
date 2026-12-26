use std::collections::HashMap;
use std::io::{BufRead, BufReader, Seek, SeekFrom};
use std::path::Path;
use std::time::UNIX_EPOCH;

use haetty_cc::convo::{rfc3339_ms, Conversation, Index, Refresh};

use crate::json::Json;
use crate::resume::{extract_workspace_cwd, valid_id};
use crate::transcript::extract_user_request;

const PROMPT_CHARS: usize = 80;
const BIG_LINE: usize = 1 << 20;

fn one_line(s: &str, max: usize) -> String {
    let l = s.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or("");
    if l.chars().count() > max {
        let head: String = l.chars().take(max.saturating_sub(1)).collect();
        format!("{head}…")
    } else {
        l.to_string()
    }
}

fn mtime_ms(md: &std::fs::Metadata) -> u64 {
    md.modified().ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map_or(0, |d| d.as_millis() as u64)
}

fn seen_time(c: &mut Conversation, ms: u64) {
    if ms == 0 {
        return;
    }
    if c.first_ms == 0 || ms < c.first_ms {
        c.first_ms = ms;
    }
    if ms > c.last_ms {
        c.last_ms = ms;
    }
}

fn read_agy_line(c: &mut Conversation, line: &str) {
    if line.trim().is_empty() || line.len() > BIG_LINE {
        return;
    }
    let Ok(j) = Json::parse(line) else {
        c.bad_lines = c.bad_lines.saturating_add(1);
        return;
    };
    if let Some(ms) = j.get("created_at").and_then(Json::str).and_then(rfc3339_ms) {
        seen_time(c, ms);
    }
    match j.get("type").and_then(Json::str) {
        Some("USER_INPUT") => {
            if let Some(content) = j.get("content").and_then(Json::str) {
                if c.cwd.is_empty() {
                    if let Some(dir) = extract_workspace_cwd(content) {
                        c.cwd = dir;
                    }
                }
                if c.prompt.is_empty() {
                    let req = extract_user_request(content);
                    if !req.is_empty() && !req.starts_with('<') {
                        c.prompt = one_line(&req, PROMPT_CHARS);
                    }
                }
            }
        }
        Some("PLANNER_RESPONSE") => {
            if let Some(m) = j.get("model").and_then(Json::str).filter(|s| !s.is_empty()) {
                c.model = m.to_string();
            }
            let step_key = j.get("step_index").and_then(Json::num).map(|n| format!("step-{}", n as u64));
            let fresh = match &step_key {
                Some(k) if *k != c.last_message => {
                    c.last_message = k.clone();
                    true
                }
                Some(_) => false,
                None => true,
            };
            if fresh {
                let n = |k: &str| j.get(k).and_then(Json::num).unwrap_or(0.0).max(0.0) as u64;
                let sum = n("input_tokens") + n("output_tokens") + n("cache_read_tokens");
                c.tokens = c.tokens.saturating_add(sum);
            }
            if let Some(calls) = j.get("tool_calls").and_then(Json::arr) {
                for call in calls {
                    if call.get("name").and_then(Json::str) == Some("invoke_subagent") {
                        c.agents = c.agents.saturating_add(1);
                    }
                }
            }
        }
        _ => {}
    }
}

pub fn refresh(idx: &mut Index, brain_dir: &Path) -> Refresh {
    let mut st = Refresh::default();
    let Ok(entries) = std::fs::read_dir(brain_dir) else { return st };
    let mut old_agy: HashMap<String, Conversation> = HashMap::new();
    idx.items.retain(|item| {
        if crate::resume::is_agy_transcript(&item.path) {
            old_agy.insert(item.id.clone(), item.clone());
            false
        } else {
            true
        }
    });

    for entry in entries.flatten() {
        let id = entry.file_name().to_string_lossy().into_owned();
        if !valid_id(&id) {
            continue;
        }
        let path = entry.path().join(".system_generated").join("logs").join("transcript.jsonl");
        let Ok(md) = std::fs::metadata(&path) else { continue };
        if !md.is_file() {
            continue;
        }
        st.files += 1;
        let size = md.len();
        let mtime = mtime_ms(&md);
        let mut conv = match old_agy.remove(&id) {
            Some(prev) if prev.size == size && prev.mtime_ms == mtime => {
                if !prev.prompt.is_empty() || prev.tokens > 0 {
                    idx.items.push(prev);
                }
                continue;
            }
            Some(mut prev) if size >= prev.offset && prev.offset > 0 => {
                st.read += 1;
                prev.size = size;
                prev.mtime_ms = mtime;
                prev
            }
            Some(_) => {
                st.reread += 1;
                Conversation { id: id.clone(), path: path.clone(), size, mtime_ms: mtime, ..Default::default() }
            }
            None => {
                st.read += 1;
                Conversation { id: id.clone(), path: path.clone(), size, mtime_ms: mtime, ..Default::default() }
            }
        };

        let Ok(mut f) = std::fs::File::open(&path) else { continue };
        if f.seek(SeekFrom::Start(conv.offset)).is_err() {
            continue;
        }
        let mut reader = BufReader::new(f);
        let mut buf = Vec::new();
        loop {
            buf.clear();
            let Ok(n) = reader.read_until(b'\n', &mut buf) else { break };
            if n == 0 || buf.last() != Some(&b'\n') {
                break;
            }
            conv.offset += n as u64;
            st.bytes += n as u64;
            read_agy_line(&mut conv, String::from_utf8_lossy(&buf).trim_end());
        }
        if conv.last_ms == 0 {
            conv.last_ms = mtime;
        }
        if !conv.prompt.is_empty() || conv.tokens > 0 {
            idx.items.push(conv);
        }
    }
    st
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn indexes_agy_brain_conversations_incrementally() {
        let dir = haetty_testkit::run_dir("agy-convo");
        let id = "c5d87e54-3006-41f0-9c6e-23e9f12a4379";
        let logs = dir.join("brain").join(id).join(".system_generated").join("logs");
        std::fs::create_dir_all(&logs).unwrap();
        let tp = logs.join("transcript.jsonl");
        std::fs::write(
            &tp,
            concat!(
                r#"{"step_index":0,"type":"USER_INPUT","created_at":"2026-12-26T18:00:00Z","content":"Command Working Directory: /repo/haetty\n<USER_REQUEST>\nBuild haetty-agy sidebar\n</USER_REQUEST>"}"#,
                "\n",
                r#"{"step_index":1,"type":"PLANNER_RESPONSE","created_at":"2026-12-26T18:00:05Z","model":"gemini-4-carbon-medium","input_tokens":100,"cache_read_tokens":400,"output_tokens":50,"tool_calls":[{"name":"invoke_subagent","args":{"Role":"Reader"}}]}"#,
                "\n"
            ),
        )
        .unwrap();

        let mut idx = Index::default();
        let st = refresh(&mut idx, &dir.join("brain"));
        assert_eq!((st.files, st.read, idx.items.len()), (1, 1, 1));
        let c = &idx.items[0];
        assert_eq!(c.id, id);
        assert_eq!(c.prompt, "Build haetty-agy sidebar");
        assert_eq!(c.cwd, "/repo/haetty");
        assert_eq!(c.model, "gemini-4-carbon-medium");
        assert_eq!(c.tokens, 550);
        assert_eq!(c.agents, 1);

        let st2 = refresh(&mut idx, &dir.join("brain"));
        assert_eq!((st2.read, st2.reread, idx.items.len()), (0, 0, 1));
        haetty_testkit::remove_dir_all(&dir);
    }
}
