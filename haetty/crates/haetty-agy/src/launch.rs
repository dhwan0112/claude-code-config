pub use haetty_cc::launch::LineShell;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Takes {
    None,
    One,
    Maybe,
}

const OPTIONS: &[(&str, Takes)] = &[
    ("--add-dir", Takes::One),
    ("--agent", Takes::One),
    ("--dangerously-skip-permissions", Takes::None),
    ("--disable-slash-commands", Takes::None),
    ("--effort", Takes::One),
    ("--input-format", Takes::One),
    ("--json-schema", Takes::One),
    ("--log-file", Takes::One),
    ("--mode", Takes::One),
    ("--model", Takes::One),
    ("--new-project", Takes::None),
    ("--no-server", Takes::None),
    ("--output-format", Takes::One),
    ("--project", Takes::One),
    ("--remote-agent", Takes::None),
    ("--remote-control", Takes::None),
    ("--sandbox", Takes::None),
    ("--server", Takes::None),
];

const DROPPED: &[(&str, Takes)] = &[
    ("--resume", Takes::One),
    ("-r", Takes::One),
    ("--conversation", Takes::One),
    ("--continue", Takes::None),
    ("-c", Takes::None),
    ("--settings", Takes::One),
    ("--print", Takes::None),
    ("-p", Takes::None),
    ("--prompt", Takes::None),
    ("--prompt-interactive", Takes::One),
    ("-i", Takes::One),
    ("--print-timeout", Takes::One),
    ("--hub", Takes::None),
    ("--hub-port", Takes::One),
];

fn takes(table: &[(&str, Takes)], name: &str) -> Option<Takes> {
    table.iter().find(|(n, _)| *n == name).map(|(_, t)| *t)
}

pub fn kept(args: &[String]) -> Vec<String> {
    let mut out = vec![];
    let mut k = 0;
    while k < args.len() {
        let a = &args[k];
        k += 1;
        if a == "--" {
            break;
        }
        if !a.starts_with('-') || a == "-" {
            continue;
        }
        let (name, inline) = match a.split_once('=') {
            Some((n, v)) if n.starts_with("--") => (n, Some(v)),
            _ => (a.as_str(), None),
        };
        let (drop, how) = match (takes(DROPPED, name), takes(OPTIONS, name)) {
            (Some(t), _) => (true, t),
            (None, Some(t)) => (false, t),
            (None, None) => (false, Takes::Maybe),
        };
        let mut values: Vec<&String> = vec![];
        if inline.is_none() {
            let more = |k: usize| args.get(k).is_some_and(|v| !v.starts_with('-'));
            match how {
                Takes::None => {}
                Takes::One => {
                    if k < args.len() {
                        values.push(&args[k]);
                        k += 1;
                    }
                }
                Takes::Maybe => {
                    if more(k) {
                        values.push(&args[k]);
                        k += 1;
                    }
                }
            }
        }
        let secret = inline.is_some_and(haetty_cc::launch::looks_secret)
            || values.iter().any(|v| haetty_cc::launch::looks_secret(v));
        if drop || secret {
            continue;
        }
        out.push(a.clone());
        out.extend(values.into_iter().cloned());
    }
    out
}

pub const PROGRAM: &str = "agy";

pub fn reported(args: &[String]) -> Vec<String> {
    let mut out = vec![PROGRAM.to_string()];
    out.extend(kept(args));
    out
}

pub fn reported_args(saved: &[String]) -> Option<&[String]> {
    saved.split_first().filter(|(first, _)| *first == PROGRAM).map(|(_, rest)| rest)
}

pub fn resume_line(args: &[String], id: &str) -> String {
    resume_line_for(LineShell::Posix, args, id)
}

pub fn resume_line_for(shell: LineShell, args: &[String], id: &str) -> String {
    let claude_line = haetty_cc::launch::resume_line_for(shell, args, id);
    match claude_line.strip_prefix("claude ") {
        Some(rest) => format!("agy {rest}"),
        None => format!("agy --resume {id}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_session_flags_and_drops_one_shot_or_secret_args() {
        let args: Vec<String> = [
            "--model",
            "Gemini Carbon (Medium)",
            "--effort",
            "high",
            "--settings",
            "/tmp/s.json",
            "--resume",
            "old-id",
            "--api-key=sk-1234567890abcdef1234567890abcdef",
            "initial prompt",
        ]
        .into_iter()
        .map(String::from)
        .collect();
        assert_eq!(kept(&args), ["--model", "Gemini Carbon (Medium)", "--effort", "high"]);
        assert_eq!(
            resume_line(&kept(&args), "abc-123"),
            "agy --model 'Gemini Carbon (Medium)' --effort high --resume abc-123"
        );
        assert_eq!(reported_args(&reported(&args)), Some(kept(&args).as_slice()));
        assert_eq!(reported_args(&kept(&args)), None, "claude's arguments never start with a program");
    }
}
