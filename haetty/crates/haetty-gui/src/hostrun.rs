//! Work sent to another machine from the command line (stage R7, design/14 §14.10): `haetty task new --host`,
//! `haetty handoff --host` and `haetty wait worker --host` run the remote's own `haetty` over the person's own ssh
//! (`hosts::config_args`, no `-o`, no forwarding). The brief and the summary go on standard input, never as a path;
//! every value a remote shell reads is quoted here. Only on a host with `ssh-host.NAME.daemon = yes`, only when its
//! haetty is this one's version and commit, and only when its repository has the base commit: otherwise nothing is
//! made and the line says what is missing. haetty never pushes, copies a repository or changes a remote's branches;
//! the fetch command it prints is the person's to run. Titles, briefs and command lines are never logged.

use std::time::{Duration, Instant};

use crate::config::SshHost;
use crate::coord::{NewTask, WorkerWait};
use crate::remote_install::{ssh as run_ssh, Answer};

/// The remote repository of a task made from a local repository named NAME, when `--repo` names none.
pub fn default_repo(name: &str) -> String {
    format!("~/projects/{name}")
}

/// A host word as `ssh` takes it (`name`, `user@name`, an address): never an option, never anything a shell reads.
pub fn host_ok(h: &str) -> bool {
    !h.is_empty()
        && !h.starts_with('-')
        && h.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '@' | ':' | '-'))
}

/// `s` as one POSIX shell word, whatever it holds.
pub fn quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "'\\''"))
}

/// A path as one POSIX shell word on the remote: `~` and `~/rest` mean the remote's home.
pub fn path_word(p: &str) -> String {
    let plain = |s: &str| {
        !s.is_empty() && s.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '/' | '.' | '_' | '+' | '-'))
    };
    match p {
        "~" => "\"$HOME\"".into(),
        _ => match p.strip_prefix("~/") {
            Some(rest) if plain(rest) => format!("~/{rest}"),
            Some("") => "\"$HOME\"/".into(),
            Some(rest) => format!("\"$HOME\"/{}", quote(rest)),
            None if plain(p) => p.to_string(),
            None => quote(p),
        },
    }
}

const RUN: &str = "h=\"$HOME/.local/bin/haetty\"; [ -x \"$h\" ] || h=haetty; ";

/// What ssh runs for `haetty WORDS`: the haetty a remote install links (else the one on `PATH`), without a display (as
/// the bridge's command; `remote::remote_bridge`). `words` are shell words already.
pub fn remote_haetty(words: &[String]) -> String {
    format!("{RUN}exec env -u DISPLAY -u WAYLAND_DISPLAY \"$h\" {}", words.join(" "))
}

fn lit(words: &[&str]) -> Vec<String> {
    words.iter().map(|w| w.to_string()).collect()
}

/// The remote words of `task new` for `n`: the same arguments, the brief as `-` (its text goes on standard input).
pub fn task_words(n: &NewTask, repo: &str) -> Vec<String> {
    let mut w = lit(&["task", "new", "--title"]);
    w.push(quote(&n.draft.title));
    for (flag, v) in [
        ("--scope", &n.draft.scope),
        ("--related", &n.draft.related),
        ("--model", &n.draft.model),
        ("--effort", &n.draft.effort),
    ] {
        if !v.is_empty() {
            w.extend([flag.to_string(), quote(v)]);
        }
    }
    if n.brief.is_some() {
        w.extend(lit(&["--brief", "-"]));
    }
    w.extend(["--repo".to_string(), path_word(repo)]);
    if let Some(b) = &n.base {
        w.extend(["--base".to_string(), quote(b)]);
    }
    if n.json {
        w.push("--json".into());
    }
    w
}

/// What the preflight found out about the host.
#[derive(Debug, PartialEq, Eq)]
pub enum Found {
    Ready,
    NoGit,
    NoRepo,
    NoCommit,
}

/// The remote command that prints that haetty's `--version` (first line, when there is one).
pub fn version_command() -> String {
    format!("{RUN}env -u DISPLAY -u WAYLAND_DISPLAY \"$h\" --version 2>/dev/null | head -n 1")
}

/// One remote command: this haetty's `--version` there (first line, when there is one), then whether `repo` is a
/// repository with `base`'s commit (`OK`, `NOGIT`, `NOREPO` or `NOCOMMIT`).
pub fn preflight_command(repo: &str, base: &str) -> String {
    let rev = quote(&format!("{base}^{{commit}}"));
    format!(
        "{}; d={}; \
         if ! command -v git > /dev/null 2>&1; then echo NOGIT; \
         elif ! git -C \"$d\" rev-parse --git-dir > /dev/null 2>&1; then echo NOREPO; \
         elif git -C \"$d\" cat-file -e {rev} 2> /dev/null; then echo OK; else echo NOCOMMIT; fi",
        version_command(),
        path_word(repo)
    )
}

/// The version and commit a `haetty --version` line names.
pub fn parse_version(line: &str) -> Option<(String, String)> {
    let rest = line.trim().strip_prefix("haetty ")?;
    let (version, tail) = rest.split_once(" (commit ")?;
    let commit = tail.split([',', ')']).next()?;
    (!version.is_empty() && !commit.is_empty()).then(|| (version.to_string(), commit.to_string()))
}

/// The refusal for a remote haetty that is not this one, with both numbers and the way out (design/14 §14.8).
pub fn version_refusal(host: &str, remote: Option<&(String, String)>, here: &(String, String)) -> String {
    match remote {
        Some((v, c)) => format!(
            "{host}: remote haetty {v} (commit {c}), here {} (commit {}) · haetty remote install {host}",
            here.0, here.1
        ),
        None => format!(
            "{host}: no haetty answered `haetty --version` there (not installed, or older than 0.8.0) · haetty remote install {host}"
        ),
    }
}

/// `ssh HOST 'git -C PATH fetch origin'`: the person's to run (decision 12).
pub fn fetch_command(host: &str, repo: &str) -> String {
    let inner = format!("git -C {} fetch origin", path_word(repo));
    format!("ssh {host} {}", quote(&inner))
}

/// The line for a repository or commit the host lacks; nothing was made.
pub fn missing_text(host: &str, found: &Found, repo: &str, base: &str) -> Option<String> {
    let fetch = fetch_command(host, repo);
    match found {
        Found::Ready => None,
        Found::NoGit => Some(format!("{host}: git is not installed there; nothing was made")),
        Found::NoRepo => Some(format!(
            "{host}: {repo} is not a git repository there; nothing was made (haetty never copies one; clone it there, then \
             `{fetch}` brings the commits)"
        )),
        Found::NoCommit => Some(format!(
            "{host}: {repo} has no commit {base}; nothing was made. Fetch it there, then try again:\n  {fetch}"
        )),
    }
}

fn this_version() -> (String, String) {
    parse_version(&crate::version_line()).unwrap_or_default()
}

/// What the preflight's output says: the host's version line and the repository's state.
pub fn read_preflight(out: &str) -> (Option<(String, String)>, Option<Found>) {
    let mut version = None;
    let mut found = None;
    for l in out.lines().map(str::trim) {
        match l {
            "OK" => found = Some(Found::Ready),
            "NOGIT" => found = Some(Found::NoGit),
            "NOREPO" => found = Some(Found::NoRepo),
            "NOCOMMIT" => found = Some(Found::NoCommit),
            l if version.is_none() => version = parse_version(l),
            _ => {}
        }
    }
    (version, found)
}

/// Why ssh to `host` is not tried: the host does not have `daemon = yes`, or its ssh config sets a `RemoteCommand`.
pub fn allowed(host: &str, set: &SshHost) -> Result<(), String> {
    if !host_ok(host) {
        return Err(format!("{host}: not a host name"));
    }
    let remote_command = set.daemon && crate::hosts::resolve(host).is_some_and(|r| r.remote_command);
    crate::remote::bridge_command(host, set, false, remote_command).map(|_| ())
}

fn ssh_text(host: &str, a: &Answer) -> String {
    let first = a.err.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or("");
    format!(
        "{host}: ssh failed (exit {}){}",
        a.code,
        if first.is_empty() { String::new() } else { format!(": {first}") }
    )
}

/// The remote command's answer as this process answers: its output on success, its error line otherwise; ssh's own
/// failure (255) names the host.
pub fn relay(host: &str, a: &Answer) -> (String, i32) {
    if a.code == 255 {
        return (ssh_text(host, a), 255);
    }
    let text = if a.code == 0 { a.out.trim_end() } else { a.err.trim_end() };
    let text = if text.is_empty() { a.out.trim_end() } else { text };
    (text.to_string(), a.code)
}

/// Checks the host and its repository, then runs `task new` there with the brief on standard input.
pub fn task_new(n: &NewTask, host: &str) -> (String, i32) {
    match task_new_inner(n, host) {
        Ok(a) => relay(host, &a),
        Err(e) => (e, 1),
    }
}

fn local_repo_name() -> Result<String, String> {
    let cwd = std::env::current_dir().map_err(|e| e.to_string())?;
    let (top, _) =
        crate::gitview::find_top(&cwd).ok_or("not in a git repository here: give --repo PATH (a path on the host)")?;
    top.file_name().map(|n| n.to_string_lossy().into_owned()).ok_or_else(|| "the repository has no name".into())
}

fn task_new_inner(n: &NewTask, host: &str) -> Result<Answer, String> {
    let (cfg, _) = crate::config::reread(&[]);
    allowed(host, &cfg.ssh_host(host))?;
    let repo = match &n.repo {
        Some(r) => r.clone(),
        None => default_repo(&local_repo_name()?),
    };
    let brief = match &n.brief {
        Some(b) => Some(crate::coord::read_brief(b)?),
        None => None,
    };
    let base = n.base.clone().unwrap_or_else(|| "HEAD".into());
    if base.starts_with('-') {
        return Err(format!("{base}: not a branch or commit"));
    }
    preflight(host, &repo, &base)?;
    let cmd = remote_haetty(&task_words(n, &repo));
    log::info!("remote task: task new sent to {host}");
    run_ssh(host, &cmd, Some(brief.unwrap_or_default().as_bytes()))
}

fn check_version(host: &str, a: &Answer) -> Result<Option<Found>, String> {
    if a.code != 0 && a.out.trim().is_empty() {
        return Err(ssh_text(host, a));
    }
    let (version, found) = read_preflight(&a.out);
    let here = this_version();
    if version.as_ref() != Some(&here) {
        return Err(version_refusal(host, version.as_ref(), &here));
    }
    Ok(found)
}

fn preflight(host: &str, repo: &str, base: &str) -> Result<(), String> {
    let a = run_ssh(host, &preflight_command(repo, base), None)?;
    match check_version(host, &a)? {
        Some(f) => missing_text(host, &f, repo, base).map_or(Ok(()), Err),
        None => Err(format!("{host}: the repository check gave no answer")),
    }
}

/// `haetty handoff --summary - …` on the host: the summary on standard input, kept there as `<state>/handoffs/<task>.md`.
pub fn handoff(h: &crate::msgcli::Handoff, host: &str, summary: &str) -> (String, i32) {
    match handoff_inner(h, host, summary) {
        Ok(a) => relay(host, &a),
        Err(e) => (e, 1),
    }
}

/// The remote words of `handoff --summary -` for `h`.
pub fn handoff_words(h: &crate::msgcli::Handoff, repo: &str) -> Vec<String> {
    let mut w = lit(&["handoff", "--summary", "-", "--to"]);
    w.push(crate::msgcli::where_word(h.to).to_string());
    if !h.model.is_empty() {
        w.extend(["--model".to_string(), quote(&h.model)]);
    }
    w.extend(["--repo".to_string(), path_word(repo)]);
    w
}

fn handoff_inner(h: &crate::msgcli::Handoff, host: &str, summary: &str) -> Result<Answer, String> {
    let (cfg, _) = crate::config::reread(&[]);
    allowed(host, &cfg.ssh_host(host))?;
    if h.to == crate::msgcli::Where::NewWindow {
        return Err("--to new-window is for this machine; use new-tab or worktree with --host".into());
    }
    let repo = match &h.repo {
        Some(r) => r.clone(),
        None => default_repo(&local_repo_name()?),
    };
    preflight(host, &repo, "HEAD")?;
    log::info!("remote handoff: the summary sent to {host}");
    run_ssh(host, &remote_haetty(&handoff_words(h, &repo)), Some(summary.as_bytes()))
}

/// `haetty wait worker … --host HOST`: the remote's own wait over ssh, again after each drop (ssh's exit 255) until
/// `timeout` ends; the exit code and the line are the remote's. A state is reported only when the remote read it; a
/// wait for a change starts over after a drop (what changed meanwhile is not claimed).
pub fn wait_worker(w: &WorkerWait, host: &str, timeout: Duration) -> (String, i32) {
    let (cfg, _) = crate::config::reread(&[]);
    if let Err(e) = allowed(host, &cfg.ssh_host(host)) {
        return (e, 1);
    }
    let t0 = Instant::now();
    let mut checked = false;
    loop {
        let left = timeout.saturating_sub(t0.elapsed());
        let cmd = if checked {
            remote_haetty(&wait_words(w, left.as_secs() + u64::from(left.subsec_nanos() > 0)))
        } else {
            version_command()
        };
        match run_ssh(host, &cmd, None) {
            Ok(a) if a.code != 255 && !checked => match check_version(host, &a) {
                Ok(_) => {
                    checked = true;
                    continue;
                }
                Err(e) => return (e, 1),
            },
            Ok(a) if a.code != 255 => return relay(host, &a),
            Ok(a) => {
                if let crate::bridges::Verdict::Stop(why) = crate::bridges::verdict(&a.err) {
                    return (format!("{host}: {why}"), 1);
                }
            }
            Err(e) => return (e, 1),
        }
        let left = timeout.saturating_sub(t0.elapsed());
        if left.is_zero() {
            let line = format!(
                "timed out after {} s: {} ({host} unreachable at the last try)",
                timeout.as_secs(),
                w.describe()
            );
            return (line, crate::wait::EXIT_TIMEOUT);
        }
        std::thread::sleep(Duration::from_secs(1).min(left));
    }
}

/// The remote words of `wait worker` for `w` with `secs` left.
pub fn wait_words(w: &WorkerWait, secs: u64) -> Vec<String> {
    let mut v = lit(&["wait", "worker"]);
    v.push(quote(w.task.as_deref().unwrap_or("any")));
    if !w.until.is_empty() {
        v.extend(["--until".to_string(), quote(&w.until.join(","))]);
    }
    v.extend(["--timeout".to_string(), secs.max(1).to_string()]);
    v
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::coord::NewTask;

    fn n(title: &str) -> NewTask {
        NewTask { draft: crate::tasks::Draft { title: title.into(), ..Default::default() }, ..Default::default() }
    }

    #[test]
    fn quoting_holds_whatever_a_value_contains() {
        assert_eq!(quote("plain"), "'plain'");
        assert_eq!(quote("it's"), "'it'\\''s'");
        for evil in ["a'; touch /tmp/x; '", "$(touch /tmp/x)", "`id`", "a b\nc", "x'$(y)'z", "--flag", ";", "\\"] {
            let q = quote(evil);
            assert!(q.starts_with('\'') && q.ends_with('\''), "{q}");
            let inner = &q[1..q.len() - 1];
            assert_eq!(inner.replace("'\\''", ""), evil.replace('\'', ""), "no quote is left bare: {q}");
        }
    }

    #[test]
    fn a_title_with_a_quote_a_semicolon_and_a_substitution_is_one_word() {
        let t = "it's; rm -rf ~ $(touch /tmp/x) `id`";
        let w = task_words(&n(t), "~/projects/x");
        assert_eq!(&w[..3], ["task", "new", "--title"]);
        assert_eq!(w[3], "'it'\\''s; rm -rf ~ $(touch /tmp/x) `id`'");
        let cmd = remote_haetty(&w);
        assert!(cmd.contains(" 'it'\\''s; rm -rf ~ $(touch /tmp/x) `id`' --repo ~/projects/x"), "{cmd}");
        assert!(!cmd.contains("--title it"), "{cmd}");
    }

    #[test]
    fn a_path_word_expands_only_the_leading_tilde() {
        assert_eq!(path_word("~/projects/x"), "~/projects/x");
        assert_eq!(path_word("~"), "\"$HOME\"");
        assert_eq!(path_word("~/my projects/x"), "\"$HOME\"/'my projects/x'");
        assert_eq!(path_word("~/a;b"), "\"$HOME\"/'a;b'");
        assert_eq!(path_word("/srv/x"), "/srv/x");
        assert_eq!(path_word("/srv/a b"), "'/srv/a b'");
        assert_eq!(path_word("/srv/$(x)"), "'/srv/$(x)'");
        assert_eq!(path_word("~x"), "'~x'");
        assert_eq!(path_word("a'b"), "'a'\\''b'");
    }

    #[test]
    fn the_brief_goes_on_standard_input_and_every_flag_is_kept() {
        let mut t = n("T");
        t.brief = Some("/some/local/path.md".into());
        t.draft.scope = "src/".into();
        t.draft.model = "haiku".into();
        t.base = Some("main".into());
        t.json = true;
        let cmd = remote_haetty(&task_words(&t, "/srv/r"));
        assert!(
            cmd.ends_with(
                "task new --title 'T' --scope 'src/' --model 'haiku' --brief - --repo /srv/r --base 'main' --json"
            ),
            "{cmd}"
        );
        assert!(!cmd.contains("path.md"), "the local path is not sent: {cmd}");
        assert!(cmd.starts_with(
            "h=\"$HOME/.local/bin/haetty\"; [ -x \"$h\" ] || h=haetty; exec env -u DISPLAY -u WAYLAND_DISPLAY \"$h\" "
        ));
    }

    #[test]
    fn a_base_cannot_escape_the_preflight_command() {
        let c = preflight_command("~/projects/x", "main'; touch /tmp/x; '");
        assert!(c.contains("cat-file -e 'main'\\''; touch /tmp/x; '\\''^{commit}'"), "{c}");
        assert!(c.contains("d=~/projects/x;"), "{c}");
    }

    #[test]
    fn the_preflight_output_names_the_version_and_the_repository() {
        let line = "haetty 0.8.0 (commit 1a2b3c4d5e6f, built 2026-12-12, instance dev)";
        assert_eq!(parse_version(line), Some(("0.8.0".into(), "1a2b3c4d5e6f".into())));
        assert_eq!(parse_version("sh: haetty: not found"), None);
        assert_eq!(read_preflight(&format!("{line}\nNOCOMMIT\n")), (parse_version(line), Some(Found::NoCommit)));
        assert_eq!(read_preflight("OK\n"), (None, Some(Found::Ready)));
        assert_eq!(read_preflight(""), (None, None));
    }

    #[test]
    fn a_remote_of_another_version_or_commit_is_refused_with_both_numbers_and_the_install_hint() {
        let here = ("0.9.0".to_string(), "bbbb".to_string());
        let t = version_refusal("pauli", Some(&("0.8.0".to_string(), "aaaa".to_string())), &here);
        assert_eq!(
            t,
            "pauli: remote haetty 0.8.0 (commit aaaa), here 0.9.0 (commit bbbb) · haetty remote install pauli"
        );
        let same_number = version_refusal("pauli", Some(&("0.9.0".to_string(), "aaaa".to_string())), &here);
        assert!(same_number.contains("commit aaaa") && same_number.contains("commit bbbb"), "{same_number}");
        assert!(version_refusal("pauli", None, &here).ends_with("· haetty remote install pauli"));
    }

    #[test]
    fn the_version_check_alone_refuses_another_haetty_before_anything_else_runs() {
        let a = |code, out: &str| Answer { code, out: out.into(), err: String::new() };
        let here = this_version();
        let same = format!("haetty {} (commit {}, built x)\n", here.0, here.1);
        assert_eq!(check_version("p", &a(0, &same)), Ok(None));
        let other = check_version("p", &a(0, "haetty 0.0.1 (commit abcdef0, built x)\n")).unwrap_err();
        assert!(other.starts_with("p: remote haetty 0.0.1 (commit abcdef0), here "), "{other}");
        assert!(other.ends_with("· haetty remote install p"), "{other}");
        assert!(check_version("p", &a(0, "")).unwrap_err().contains("no haetty answered"));
        assert!(check_version("p", &a(127, "")).unwrap_err().contains("ssh failed (exit 127)"));
        assert!(version_command().ends_with("--version 2>/dev/null | head -n 1"));
        assert!(preflight_command("~/r", "main").starts_with(&version_command()));
    }

    #[test]
    fn a_missing_commit_or_repository_names_what_is_missing_and_the_fetch_command() {
        let c = missing_text("pauli", &Found::NoCommit, "~/projects/x", "1a2b3c4").unwrap();
        assert!(c.starts_with("pauli: ~/projects/x has no commit 1a2b3c4; nothing was made"), "{c}");
        assert!(c.ends_with("ssh pauli 'git -C ~/projects/x fetch origin'"), "{c}");
        let r = missing_text("pauli", &Found::NoRepo, "/srv/a b", "main").unwrap();
        assert!(r.contains("/srv/a b is not a git repository there"), "{r}");
        assert!(r.contains("ssh pauli 'git -C '\\''/srv/a b'\\'' fetch origin'"), "{r}");
        assert_eq!(missing_text("pauli", &Found::Ready, "x", "y"), None);
    }

    #[test]
    fn the_host_word_is_never_an_option() {
        for ok in ["pauli", "kim@pauli", "10.0.0.2", "a.b-c_d", "host:22"] {
            assert!(host_ok(ok), "{ok}");
        }
        for bad in ["", "-oProxyCommand=x", "a b", "a;b", "$(x)", "a'b"] {
            assert!(!host_ok(bad), "{bad}");
        }
    }

    #[test]
    fn a_host_without_daemon_yes_is_refused_before_anything_runs() {
        let e = allowed("hpc", &SshHost::default()).unwrap_err();
        assert!(e.contains("ssh-host.hpc.daemon = yes"), "{e}");
        assert!(allowed("-x", &SshHost { daemon: true, ..SshHost::default() }).is_err());
    }

    #[test]
    fn the_wait_words_carry_the_task_the_states_and_the_time_left() {
        let w = WorkerWait {
            task: Some("t3".into()),
            until: vec!["verified".into(), "blocked".into()],
            host: Some("p".into()),
        };
        assert_eq!(
            remote_haetty(&wait_words(&w, 30)).split(" \"$h\" ").last(),
            Some("wait worker 't3' --until 'verified,blocked' --timeout 30")
        );
        let any = WorkerWait { task: None, until: vec![], host: Some("p".into()) };
        assert_eq!(wait_words(&any, 0), ["wait", "worker", "'any'", "--timeout", "1"]);
    }

    #[test]
    fn the_remote_s_answer_is_relayed_as_it_is() {
        let a = |code, out: &str, err: &str| Answer { code, out: out.into(), err: err.into() };
        assert_eq!(relay("p", &a(0, "t1 on b\n", "")), ("t1 on b".into(), 0));
        assert_eq!(relay("p", &a(1, "", "haetty task: x\n")), ("haetty task: x".into(), 1));
        assert_eq!(relay("p", &a(124, "timed out after 5 s: worker t1 is verified\n", "")).1, 124);
        let (t, c) = relay("p", &a(255, "", "ssh: connect to host p port 22: Connection refused\n"));
        assert_eq!(c, 255);
        assert_eq!(t, "p: ssh failed (exit 255): ssh: connect to host p port 22: Connection refused");
    }

    #[test]
    fn handoff_words_keep_the_summary_off_the_command_line() {
        let h = crate::msgcli::Handoff {
            to: crate::msgcli::Where::Worktree,
            model: "it's".into(),
            summary: Some("/local/s.md".into()),
            host: Some("p".into()),
            repo: None,
        };
        let cmd = remote_haetty(&handoff_words(&h, "~/projects/x"));
        assert!(cmd.ends_with("handoff --summary - --to worktree --model 'it'\\''s' --repo ~/projects/x"), "{cmd}");
        assert!(!cmd.contains("s.md"), "{cmd}");
    }
}
