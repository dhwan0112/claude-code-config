use std::ffi::OsString;
use std::io::Write;

use super::{Row, Step};
use haetty_json::Json;
use haetty_proto::wire::ProgramState;

pub const HOOK_PROGRAMS: &[&str] = &["agy", "codex"];
pub const ENTRYPOINT_ENV: &str = "CLAUDE_CODE_ENTRYPOINT";

pub fn hook_event_word(event: &str) -> &str {
    if event.len() <= 64 && event.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-')) {
        event
    } else {
        ""
    }
}

pub fn inside_claude_env(mut get: impl FnMut(&str) -> Option<OsString>) -> bool {
    haetty_core::CHILD_MARKERS
        .iter()
        .copied()
        .chain(std::iter::once(ENTRYPOINT_ENV))
        .any(|k| get(k).is_some_and(|v| !v.is_empty()))
}

pub fn config_programs_on() -> bool {
    let path = haetty_proto::paths::config_dir().join("config");
    let Ok(text) = std::fs::read_to_string(path) else { return false };
    programs_on_in(&text)
}

pub fn programs_on_in(text: &str) -> bool {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut on = false;
    for (_, kv) in haetty_core::theme::lines(text) {
        if let Ok(("programs", v)) = kv {
            match v {
                "on" => on = true,
                "off" => on = false,
                _ => {}
            }
        }
    }
    on
}

pub fn run_program_hook(program: &str, event: &str, programs_on: bool) -> ! {
    std::panic::set_hook(Box::new(|_| {}));
    if program == "agy" {
        let mut out = std::io::stdout().lock();
        let _ = out.write_all(b"{}\n");
        let _ = out.flush();
    }
    if !HOOK_PROGRAMS.contains(&program) || !programs_on {
        std::process::exit(0);
    }
    if program == "agy" && inside_claude_env(|k| std::env::var_os(k)) {
        std::process::exit(0);
    }
    let what = format!("{program}:{}", hook_event_word(event));
    crate::report::main(crate::report::Kind::Hook(what))
}

pub const EVENTS: &[&str] = &["SessionStart", "PreInvocation", "PreToolUse", "PostToolUse", "PostInvocation", "Stop"];

pub const ROWS: &[Row] = &[
    ("SessionStart", "", "Waiting"),
    ("PreInvocation", "", "Working"),
    ("PreToolUse", "", "Working"),
    ("PostToolUse", "", "Working"),
    ("PostInvocation", "", "Working"),
    ("Stop", "error is a non-empty value", "Error"),
    ("Stop", "fullyIdle is true", "Done"),
    ("Stop", "otherwise (continuationActive)", "Working"),
];

fn non_empty(v: Option<&Json>) -> bool {
    match v {
        None | Some(Json::Null) | Some(Json::Bool(false)) => false,
        Some(Json::Str(s)) => !s.is_empty(),
        Some(Json::Arr(a)) => !a.is_empty(),
        Some(Json::Obj(o)) => !o.is_empty(),
        Some(_) => true,
    }
}

pub fn step(_prev: Option<ProgramState>, event: &str, json: &Json) -> Step {
    match event {
        "SessionStart" => Step::Set(ProgramState::Waiting),
        "PreInvocation" | "PreToolUse" | "PostToolUse" | "PostInvocation" => Step::Set(ProgramState::Working),
        "Stop" => {
            if non_empty(json.get("error")) {
                Step::Set(ProgramState::Error)
            } else if json.get("fullyIdle").and_then(Json::bool) == Some(true) {
                Step::Set(ProgramState::Done)
            } else {
                Step::Set(ProgramState::Working)
            }
        }
        _ => Step::Keep,
    }
}

pub const CONVERSATION_MAX: usize = 128;

pub fn is_agy(program: &str) -> bool {
    let base = program.rsplit(['/', '\\']).next().unwrap_or("").to_ascii_lowercase();
    matches!(base.as_str(), "agy" | "agy.exe" | "agy.cmd")
}

pub fn valid_conversation(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= CONVERSATION_MAX
        && !id.starts_with('-')
        && id.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'))
}

struct Words<'a> {
    kept: Vec<String>,
    rest: &'a [String],
    once: bool,
    named: bool,
}

const RESUME: &[&str] = &["-c", "--continue", "-r", "--resume", "--conversation"];
const FIRST: &[&str] = &["--new-project", "-i", "--prompt-interactive"];

fn has_value(a: &str, flags: &[&str]) -> bool {
    flags.iter().any(|f| a.strip_prefix(f).is_some_and(|v| v.starts_with('=')))
}

fn named_id(a: &str) -> Option<&str> {
    ["-r", "--resume", "--conversation"].iter().find_map(|f| a.strip_prefix(f)?.strip_prefix('='))
}

#[derive(Clone, Copy)]
enum Ids<'a> {
    Keep,
    Drop,
    KeepBut(&'a [&'a str]),
}

impl Ids<'_> {
    fn keeps(self, id: &str) -> bool {
        match self {
            Ids::Keep => valid_conversation(id),
            Ids::Drop => false,
            Ids::KeepBut(own) => valid_conversation(id) && !own.contains(&id),
        }
    }
}

fn words<'a>(args: &'a [String], first: bool, ids: Ids<'_>) -> Words<'a> {
    let mut kept = vec![];
    let mut once = false;
    let mut named = false;
    let mut i = 0;
    while i < args.len() {
        let a = args[i].as_str();
        if a == "--" {
            return Words { kept, rest: &args[i..], once, named };
        }
        i += 1;
        let word = usize::from(args.get(i).is_some_and(|v| !v.starts_with('-')));
        match a {
            "-c" | "--continue" => {}
            "-r" | "--resume" | "--conversation" => {
                if word == 1 && ids.keeps(&args[i]) {
                    named = true;
                    kept.extend([a.to_string(), args[i].clone()]);
                }
                i += word;
            }
            "--new-project" if first => {}
            "-i" | "--prompt-interactive" if first => i += word,
            _ if named_id(a).is_some_and(|id| ids.keeps(id)) => {
                named = true;
                kept.push(a.to_string());
            }
            _ if has_value(a, RESUME) || (first && has_value(a, FIRST)) => {}
            _ => {
                once |= matches!(a, "-p" | "--print" | "--prompt") || has_value(a, &["-p", "--print", "--prompt"]);
                kept.push(a.to_string());
                if super::activity::AGY_VALUE_FLAGS.contains(&a) && i < args.len() {
                    kept.push(args[i].clone());
                    i += 1;
                }
            }
        }
    }
    Words { kept, rest: &[], once, named }
}

fn resume_words(id: Option<&str>) -> Vec<String> {
    match id.filter(|i| valid_conversation(i)) {
        Some(i) => vec!["--conversation".into(), i.into()],
        None => vec!["--continue".into()],
    }
}

pub fn resume_args(args: &[String], id: Option<&str>) -> Vec<String> {
    let id = id.filter(|i| valid_conversation(i));
    let w = words(args, true, if id.is_none() { Ids::Keep } else { Ids::Drop });
    if w.once {
        return args.to_vec();
    }
    let mut out = w.kept;
    if !w.named {
        out.extend(resume_words(id));
    }
    out.extend(w.rest.iter().cloned());
    out
}

pub fn saved_args(args: &[String]) -> Vec<String> {
    saved_args_but(args, &[])
}

pub fn saved_args_but(args: &[String], own: &[&str]) -> Vec<String> {
    let w = words(args, false, Ids::KeepBut(own));
    if w.once {
        return args.to_vec();
    }
    let mut out = w.kept;
    out.extend(w.rest.iter().cloned());
    out
}

pub fn without_resume(args: &[String]) -> Vec<String> {
    let w = words(args, false, Ids::Drop);
    let mut out = w.kept;
    out.extend(w.rest.iter().cloned());
    out
}

pub fn named_conversation(args: &[String]) -> Option<String> {
    let mut i = 0;
    while i < args.len() {
        let a = args[i].as_str();
        if a == "--" {
            return None;
        }
        i += 1;
        let value = args.get(i).filter(|v| !v.starts_with('-'));
        match a {
            "-r" | "--resume" | "--conversation" => {
                if let Some(id) = value.filter(|v| valid_conversation(v)) {
                    return Some(id.clone());
                }
                i += usize::from(value.is_some());
            }
            _ => {
                if let Some(id) = named_id(a).filter(|v| valid_conversation(v)) {
                    return Some(id.to_string());
                }
                if super::activity::AGY_VALUE_FLAGS.contains(&a) && i < args.len() {
                    i += 1;
                }
            }
        }
    }
    None
}

pub fn resume_line(id: Option<&str>) -> String {
    format!("agy {}", resume_words(id).join(" "))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn list(words: &[&str]) -> Vec<String> {
        words.iter().map(|w| w.to_string()).collect()
    }

    #[test]
    fn agy_is_known_by_its_file_name_in_any_case_and_wrapper() {
        for program in ["agy", "/usr/local/bin/AGY", r"C:\bin\agy.EXE", r"C:\npm\Agy.Cmd"] {
            assert!(is_agy(program), "{program}");
        }
        for program in ["", "agy-helper", "bash", r"C:\agy\pwsh.exe", "claude"] {
            assert!(!is_agy(program), "{program}");
        }
    }

    #[test]
    fn a_conversation_id_is_plain_words_only() {
        let (longest, too_long) = ("a".repeat(CONVERSATION_MAX), "a".repeat(CONVERSATION_MAX + 1));
        for id in ["c1", "0f0f-1a2b_3", longest.as_str()] {
            assert!(valid_conversation(id), "{id}");
        }
        for id in ["", "-r", "a b", "a;b", "a\"b", "$(x)", "a/b", "한", too_long.as_str()] {
            assert!(!valid_conversation(id), "{id:?}");
        }
    }

    #[test]
    fn resumed_agy_continues_the_last_conversation_and_keeps_its_other_arguments() {
        let none: Option<&str> = None;
        assert_eq!(resume_args(&[], none), list(&["--continue"]));
        assert_eq!(
            resume_args(&list(&["--model", "Gemini Carbon", "--mode", "plan"]), none),
            list(&["--model", "Gemini Carbon", "--mode", "plan", "--continue"])
        );
        let earlier: [&[&str]; 9] = [
            &["-c"],
            &["--continue"],
            &["-r"],
            &["--conversation"],
            &["--continue=true"],
            &["-r", "not an id"],
            &["--conversation=$(x)"],
            &["--resume="],
            &["-c", "--continue", "--resume", "a;b"],
        ];
        for e in earlier {
            let mut args = list(&["--mode", "plan"]);
            args.extend(list(e));
            args.push("--model=x".into());
            assert_eq!(resume_args(&args, none), list(&["--mode", "plan", "--model=x", "--continue"]), "{e:?}");
        }
    }

    #[test]
    fn a_conversation_the_person_named_is_kept_and_nothing_is_added_to_it() {
        let named: [&[&str]; 7] = [
            &["-r", "old"],
            &["--resume", "old"],
            &["--conversation", "old"],
            &["--resume=old"],
            &["--conversation=old"],
            &["-r=old"],
            &["-r", "a", "--conversation", "b"],
        ];
        for n in named {
            let mut args = list(&["--mode", "plan"]);
            args.extend(list(n));
            args.push("--model=x".into());
            assert_eq!(resume_args(&args, None), args, "{n:?}");
            assert_eq!(saved_args(&args), args, "{n:?}");
            let mut with_continue = list(&["-c"]);
            with_continue.extend(args.iter().cloned());
            with_continue.push("--continue".into());
            assert_eq!(resume_args(&with_continue, None), args, "{n:?} with -c");
            assert_eq!(saved_args(&with_continue), args, "{n:?} with -c");
            assert_eq!(
                resume_args(&args, Some("c1")),
                list(&["--mode", "plan", "--model=x", "--conversation", "c1"]),
                "{n:?}: the id haetty knows wins"
            );
        }
        assert_eq!(
            resume_args(&list(&["-i", "again", "--new-project", "--conversation", "old"]), None),
            list(&["--conversation", "old"])
        );
    }

    #[test]
    fn resumed_agy_names_a_known_conversation_and_never_an_unsafe_one() {
        assert_eq!(resume_args(&list(&["-c"]), Some("c1")), list(&["--conversation", "c1"]));
        assert_eq!(resume_args(&list(&["-r", "old"]), Some("c1")), list(&["--conversation", "c1"]));
        for bad in ["", "a b", "$(x)", "-c"] {
            assert_eq!(resume_args(&[], Some(bad)), list(&["--continue"]), "{bad:?}");
            assert_eq!(resume_line(Some(bad)), "agy --continue", "{bad:?}");
        }
        assert_eq!(resume_line(None), "agy --continue");
        assert_eq!(resume_line(Some("0f0f-1")), "agy --conversation 0f0f-1");
    }

    #[test]
    fn resumed_agy_leaves_a_flag_value_and_what_follows_two_dashes_alone() {
        let none: Option<&str> = None;
        assert_eq!(
            resume_args(&list(&["--agent", "-c", "--add-dir", "-r", "--project", "--new-project"]), none),
            list(&["--agent", "-c", "--add-dir", "-r", "--project", "--new-project", "--continue"])
        );
        assert_eq!(
            resume_args(&list(&["--mode", "plan", "--", "-c", "-r", "x", "-p"]), none),
            list(&["--mode", "plan", "--continue", "--", "-c", "-r", "x", "-p"])
        );
    }

    #[test]
    fn resumed_agy_does_not_make_a_new_project() {
        assert_eq!(
            resume_args(&list(&["--new-project", "--project", "p1", "--sandbox"]), None),
            list(&["--project", "p1", "--sandbox", "--continue"])
        );
    }

    #[test]
    fn an_agy_that_runs_one_prompt_and_ends_is_started_as_it_was() {
        for flag in ["-p", "--print", "--prompt", "--print=hi", "--prompt=hi"] {
            let args = list(&["--model", "x", flag, "hi", "-c", "--new-project"]);
            assert_eq!(resume_args(&args, None), args, "{flag}");
            assert_eq!(resume_args(&args, Some("c1")), args, "{flag}");
        }
        assert_eq!(resume_args(&list(&["--agent", "-p"]), None), list(&["--agent", "-p", "--continue"]));
    }

    #[test]
    fn resumed_agy_does_not_send_its_first_prompt_again() {
        let forms: [&[&str]; 5] = [
            &["-i", "fix the bug"],
            &["--prompt-interactive", "fix the bug"],
            &["--prompt-interactive=fix the bug"],
            &["-i=fix"],
            &["-i", "-c"],
        ];
        for prompt in forms {
            let mut args = list(&["--mode", "plan"]);
            args.extend(list(prompt));
            args.push("--sandbox".into());
            assert_eq!(resume_args(&args, None), list(&["--mode", "plan", "--sandbox", "--continue"]), "{prompt:?}");
        }
        assert_eq!(resume_args(&list(&["--sandbox", "-i"]), None), list(&["--sandbox", "--continue"]));
        assert_eq!(
            resume_args(&list(&["-i", "--sandbox", "x"]), None),
            list(&["--sandbox", "x", "--continue"]),
            "a flag after -i stays: dropping it could widen what agy may do"
        );
        assert_eq!(
            resume_args(&list(&["--prompt-interactive", "--mode", "plan"]), None),
            list(&["--mode", "plan", "--continue"])
        );
        let once = list(&["-p", "-i", "x"]);
        assert_eq!(resume_args(&once, None), once);
    }

    #[test]
    fn a_saved_agy_tab_loses_only_the_words_that_continue_a_conversation() {
        assert_eq!(saved_args(&list(&["--mode", "plan", "--continue"])), list(&["--mode", "plan"]));
        assert_eq!(
            saved_args(&list(&["-c", "--sandbox", "-r", "a b", "--conversation=", "--resume", "--agent", "a"])),
            list(&["--sandbox", "--agent", "a"])
        );
        assert_eq!(
            saved_args(&list(&["--new-project", "-i", "do it", "--continue"])),
            list(&["--new-project", "-i", "do it"]),
            "what the person started it with stays; only the restore leaves the first prompt out"
        );
        let once = list(&["-p", "x", "-c"]);
        assert_eq!(saved_args(&once), once, "print mode is left as it was");
        assert_eq!(saved_args(&list(&["--continue", "--", "-c"])), list(&["--", "-c"]));
        let plain = list(&["--mode", "plan"]);
        assert_eq!(saved_args(&resume_args(&plain, None)), plain);
        assert_eq!(saved_args(&resume_args(&plain, Some("id-1"))), list(&["--mode", "plan", "--conversation", "id-1"]));
        assert_eq!(saved_args(&[]), list(&[]));
    }

    #[test]
    fn a_saved_agy_tab_loses_the_id_haetty_holds_for_it_and_keeps_one_the_person_named() {
        for spelled in
            [&["-r", "mine"][..], &["--resume", "mine"], &["--conversation", "mine"], &["--conversation=mine"]]
        {
            let mut args = list(&["--mode", "plan"]);
            args.extend(list(spelled));
            args.push("--sandbox".into());
            assert_eq!(saved_args_but(&args, &["mine"]), list(&["--mode", "plan", "--sandbox"]), "{spelled:?}");
            assert_eq!(saved_args_but(&args, &["other"]), args, "{spelled:?}: not the one haetty holds");
            assert_eq!(saved_args_but(&args, &[]), args, "{spelled:?}");
        }
        let two = list(&["-r", "mine", "--conversation", "theirs"]);
        assert_eq!(saved_args_but(&two, &["mine"]), list(&["--conversation", "theirs"]));
        assert_eq!(
            saved_args_but(&two, &["mine", "theirs"]),
            list(&[]),
            "the id held and the one added at the restore"
        );
        let plain = list(&["--mode", "plan"]);
        let restored = resume_args(&plain, Some("id-1"));
        assert_eq!(saved_args_but(&restored, &["id-1"]), plain, "restored and saved again, nothing piles up");
        assert_eq!(resume_args(&saved_args_but(&restored, &["id-1"]), Some("id-2")), resume_args(&plain, Some("id-2")));
        let once = list(&["-p", "x", "-r", "mine"]);
        assert_eq!(saved_args_but(&once, &["mine"]), once, "print mode is left as it was");
        assert_eq!(saved_args_but(&list(&["--", "-r", "mine"]), &["mine"]), list(&["--", "-r", "mine"]));
    }

    #[test]
    fn the_conversation_an_agy_command_line_names_is_read_in_every_spelling_and_left_out_of_the_rest() {
        for spelled in
            [&["-r", "c-1"][..], &["--resume", "c-1"], &["--conversation", "c-1"], &["--resume=c-1"], &["-r=c-1"]]
        {
            let mut args = list(&["--model", "Gemini Carbon"]);
            args.extend(list(spelled));
            args.push("--sandbox".into());
            assert_eq!(named_conversation(&args).as_deref(), Some("c-1"), "{spelled:?}");
            assert_eq!(without_resume(&args), list(&["--model", "Gemini Carbon", "--sandbox"]), "{spelled:?}");
        }
        for none in [&[][..], &["--sandbox"], &["-c"], &["--continue"], &["-r"], &["-r", "--sandbox"], &["-r", "a b"]] {
            assert_eq!(named_conversation(&list(none)), None, "{none:?}");
        }
        assert_eq!(named_conversation(&list(&["--", "-r", "c-1"])), None, "after -- it is the program's own text");
        assert_eq!(named_conversation(&list(&["--agent", "-r", "c-1"])), None, "-r is the agent's word, as it is kept");
        assert_eq!(without_resume(&list(&["--agent", "-r", "c-1"])), list(&["--agent", "-r", "c-1"]));
        assert_eq!(named_conversation(&list(&["--add-dir", "x", "-r", "c-1"])).as_deref(), Some("c-1"));
        assert_eq!(named_conversation(&list(&["-r", "one", "-r", "two"])).as_deref(), Some("one"), "the first one");
        assert_eq!(without_resume(&list(&["-c", "--sandbox", "--continue"])), list(&["--sandbox"]));
        assert_eq!(without_resume(&list(&["-p", "x", "-r", "c-1"])), list(&["-p", "x"]), "print mode too, to compare");
        assert_eq!(without_resume(&list(&["--mode", "plan", "--", "-c"])), list(&["--mode", "plan", "--", "-c"]));
    }

    fn run(prev: Option<ProgramState>, event: &str, payload: &str) -> Step {
        step(prev, event, &Json::parse(payload).unwrap())
    }

    #[test]
    fn every_documented_event_has_a_row_and_a_step() {
        for event in EVENTS {
            assert!(ROWS.iter().any(|(e, _, _)| e == event), "{event}");
            let payload = format!(r#"{{"hookEventName":"{event}","conversationId":"c1","fullyIdle":true}}"#);
            assert_ne!(run(None, event, &payload), Step::Keep, "{event}");
        }
        for (event, _, _) in ROWS {
            assert!(EVENTS.contains(event), "{event}");
        }
    }

    #[test]
    fn session_start_waits() {
        let p = r#"{"hookEventName":"SessionStart","conversationId":"c1","cwd":"/w"}"#;
        assert_eq!(run(None, "SessionStart", p), Step::Set(ProgramState::Waiting));
    }

    #[test]
    fn invocations_and_tools_work() {
        let pre = r#"{"hookEventName":"PreInvocation","invocationNum":1,"initialNumSteps":0}"#;
        let post = r#"{"hookEventName":"PostInvocation","invocationNum":1}"#;
        let tool = r#"{"hookEventName":"PreToolUse","toolCall":{"id":"t","name":"run_command","args":{}},"stepIdx":2}"#;
        let done = r#"{"hookEventName":"PostToolUse","toolCall":{"id":"t","name":"run_command","args":{}},"result":"ok","error":""}"#;
        for (event, payload) in
            [("PreInvocation", pre), ("PostInvocation", post), ("PreToolUse", tool), ("PostToolUse", done)]
        {
            for prev in [None, Some(ProgramState::Waiting), Some(ProgramState::Done)] {
                assert_eq!(run(prev, event, payload), Step::Set(ProgramState::Working), "{event}");
            }
        }
    }

    #[test]
    fn a_tool_error_in_post_tool_use_is_not_a_program_error() {
        let p = r#"{"hookEventName":"PostToolUse","error":"exit 1"}"#;
        assert_eq!(run(Some(ProgramState::Working), "PostToolUse", p), Step::Set(ProgramState::Working));
    }

    #[test]
    fn stop_with_an_error_is_an_error() {
        for e in [r#""boom""#, r#"{"message":"x"}"#, "true", "1"] {
            let p = format!(r#"{{"hookEventName":"Stop","error":{e},"fullyIdle":true}}"#);
            assert_eq!(run(Some(ProgramState::Working), "Stop", &p), Step::Set(ProgramState::Error), "{e}");
        }
    }

    #[test]
    fn stop_with_an_empty_error_is_not_an_error() {
        for e in [r#""""#, "null", "false", "{}", "[]"] {
            let p = format!(r#"{{"hookEventName":"Stop","error":{e},"fullyIdle":true}}"#);
            assert_eq!(run(Some(ProgramState::Working), "Stop", &p), Step::Set(ProgramState::Done), "{e}");
        }
    }

    #[test]
    fn stop_fully_idle_is_done() {
        let p = r#"{"hookEventName":"Stop","executionNum":3,"terminationReason":"completed","fullyIdle":true,"continuationActive":false}"#;
        assert_eq!(run(Some(ProgramState::Working), "Stop", p), Step::Set(ProgramState::Done));
    }

    #[test]
    fn stop_not_fully_idle_keeps_working() {
        let p = r#"{"hookEventName":"Stop","fullyIdle":false,"continuationActive":true}"#;
        assert_eq!(run(Some(ProgramState::Working), "Stop", p), Step::Set(ProgramState::Working));
        let bare = r#"{"hookEventName":"Stop"}"#;
        assert_eq!(run(Some(ProgramState::Done), "Stop", bare), Step::Set(ProgramState::Working));
        let text = r#"{"hookEventName":"Stop","fullyIdle":"true"}"#;
        assert_eq!(run(None, "Stop", text), Step::Set(ProgramState::Working));
    }

    #[test]
    fn unknown_events_keep_the_state() {
        for event in ["UserPromptSubmit", "Notification", "PermissionRequest", "SessionEnd", ""] {
            assert_eq!(run(Some(ProgramState::Working), event, "{}"), Step::Keep, "{event}");
        }
    }

    #[test]
    fn agy_never_asks() {
        let payloads = [
            r#"{"tool_confirmation_pending":true,"agent_state":"tool_use"}"#,
            r#"{"toolCall":{"name":"run_command"},"fullyIdle":false}"#,
        ];
        for event in EVENTS {
            for p in payloads {
                assert_ne!(run(None, event, p), Step::Set(ProgramState::Asking), "{event}");
            }
        }
    }

    #[test]
    fn claude_child_markers_include_entrypoint_and_empty_values_are_ignored() {
        assert!(!inside_claude_env(|_| None));
        assert!(!inside_claude_env(|k| (k == "CLAUDECODE").then(|| OsString::from(""))));
        for key in haetty_core::CHILD_MARKERS.iter().copied().chain(std::iter::once(ENTRYPOINT_ENV)) {
            assert!(inside_claude_env(|k| (k == key).then(|| OsString::from("1"))), "{key}");
        }
    }

    #[test]
    fn programs_setting_parser_matches_config_choice_and_skips_leading_bom() {
        assert!(!programs_on_in(""));
        assert!(programs_on_in("\u{feff}programs = on\n"));
        assert!(programs_on_in("# note\nprograms = \"on\"\n"));
        assert!(!programs_on_in("programs = on\nprograms = off\n"));
        for rejected in ["true", "yes", "1", "ON", "'on'"] {
            assert!(!programs_on_in(&format!("programs = {rejected}\n")), "{rejected}");
        }
        assert!(
            programs_on_in("programs = on\nprograms = false\n"),
            "an invalid value is ignored, leaving the prior valid setting"
        );
    }
}
