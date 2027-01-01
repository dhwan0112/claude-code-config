use std::time::{Duration, Instant};

use crate::config::{RemoteShell, SshHost};
use crate::coord::{NewTask, WorkerWait};
use crate::remote_install::{Answer, FIRST_LIMIT};

fn run_ssh(host: &str, cmd: &str, input: Option<&[u8]>) -> Result<Answer, String> {
    crate::asks::attach_tab();
    crate::remote_install::ssh(host, cmd, input)
}

fn run_first_ssh(host: &str, cmd: &str, limit: Duration) -> Result<Answer, String> {
    crate::asks::attach_tab();
    crate::remote_install::ssh_first(host, cmd, limit)
}

pub fn default_repo(name: &str) -> String {
    format!("~/projects/{name}")
}

pub fn host_ok(h: &str) -> bool {
    !h.is_empty()
        && !h.starts_with('-')
        && h.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '@' | ':' | '-'))
}

pub fn quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "'\\''"))
}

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

pub(crate) const RUN: &str = "h=\"$HOME/.local/bin/haetty\"; [ -x \"$h\" ] || h=haetty; ";

pub fn remote_haetty(words: &[String]) -> String {
    format!("{RUN}exec env -u DISPLAY -u WAYLAND_DISPLAY \"$h\" {}", words.join(" "))
}

fn lit(words: &[&str]) -> Vec<String> {
    words.iter().map(|w| w.to_string()).collect()
}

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
    if let Some(c) = &n.coordinator {
        w.extend(["--coordinator".to_string(), quote(c)]);
    }
    if let Some(b) = &n.base {
        w.extend(["--base".to_string(), quote(b)]);
    }
    if n.json {
        w.push("--json".into());
    }
    w
}

#[derive(Debug, PartialEq, Eq)]
pub enum Found {
    Ready,
    NoGit,
    NoRepo,
    NoCommit,
}

pub fn version_command() -> String {
    format!("{RUN}env -u DISPLAY -u WAYLAND_DISPLAY \"$h\" --version 2>/dev/null | head -n 1")
}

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

pub fn parse_version(line: &str) -> Option<(String, String)> {
    let rest = line.trim().strip_prefix("haetty ")?;
    let (version, tail) = rest.split_once(" (commit ")?;
    let commit = tail.split([',', ')']).next()?;
    (!version.is_empty() && !commit.is_empty()).then(|| (version.to_string(), commit.to_string()))
}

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

pub fn fetch_command(host: &str, repo: &str) -> String {
    let inner = format!("git -C {} fetch origin", path_word(repo));
    format!("ssh {host} {}", quote(&inner))
}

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

pub(crate) fn this_version() -> (String, String) {
    parse_version(&crate::version_line()).unwrap_or_default()
}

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

pub fn allowed(host: &str, set: &SshHost) -> Result<(), String> {
    allowed_with(host, set, &|h| crate::hosts::resolve(h).is_some_and(|r| r.remote_command))
}

pub fn allowed_with(host: &str, set: &SshHost, remote_command: &dyn Fn(&str) -> bool) -> Result<(), String> {
    if !host_ok(host) {
        return Err(format!("{host}: not a host name"));
    }
    if set.daemon {
        posix_shell(host, set.shell)?;
    }
    let rc = set.daemon && remote_command(host);
    crate::remote::bridge_command(host, set, false, rc).map(|_| ())
}

fn posix_shell(host: &str, shell: RemoteShell) -> Result<(), String> {
    let name = match shell {
        RemoteShell::Posix => return Ok(()),
        RemoteShell::Cmd => "cmd",
        RemoteShell::PowerShell => "powershell",
    };
    let host = crate::tasks::plain(host);
    Err(format!(
        "{host}: set as a Windows host (ssh-host.{host}.shell = {name}); haetty cannot start tasks, hand over or wait for \
         workers on one yet, and nothing was sent"
    ))
}

const NEW_KEY: &str = "Host key verification failed";
const CHANGED_KEY: &str = "REMOTE HOST IDENTIFICATION HAS CHANGED";
const REFUSED: [&str; 2] = ["Permission denied", "Too many authentication failures"];

pub(crate) fn unasked_line(a: &Answer) -> Option<&str> {
    let named = |l: &&str| l.contains(NEW_KEY) || REFUSED.iter().any(|r| l.contains(r));
    a.err.lines().map(str::trim).find(named).filter(|_| a.unasked && a.code == 255)
}

pub(crate) fn unasked_advice(host: &str, a: &Answer, file: &str) -> String {
    let Some(line) = unasked_line(a) else { return String::new() };
    if a.err.contains(CHANGED_KEY) {
        return format!(
            "\nA key has CHANGED, that of {host} or of a host on the way to it: it is not the machine ssh knows by that name, \
             or it was set up anew. \
             Find out which before you log in there."
        );
    }
    let what = if line.contains(NEW_KEY) {
        format!("Connect once with `ssh {host}` in a tab and check the key it asks about.")
    } else if file.is_empty() {
        "Log in with a key in ssh-agent, or run this in the shell of a haetty tab.".into()
    } else {
        format!(
            "Log in with a key in ssh-agent, or run this in the shell of a haetty tab with `{file}` in place of the pipe."
        )
    };
    format!("\nssh could not ask here (no terminal). {what}")
}

pub(crate) fn ssh_text(host: &str, a: &Answer, file: &str) -> String {
    let first = a.err.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or("");
    let said = unasked_line(a).unwrap_or(first);
    format!(
        "{host}: ssh failed (exit {}){}{}",
        a.code,
        if said.is_empty() { String::new() } else { format!(": {said}") },
        unasked_advice(host, a, file)
    )
}

fn instead_of_pipe(given: Option<&str>, option: &'static str) -> &'static str {
    if given == Some("-") {
        option
    } else {
        ""
    }
}

pub fn relay(host: &str, a: &Answer, file: &str) -> (String, i32) {
    if a.code == 255 {
        return (ssh_text(host, a, file), 255);
    }
    let text = if a.code == 0 { a.out.trim_end() } else { a.err.trim_end() };
    let text = if text.is_empty() { a.out.trim_end() } else { text };
    (text.to_string(), a.code)
}

pub fn task_new(n: &NewTask, host: &str) -> (String, i32) {
    if let Some(pool) = crate::dispatch::pool(host) {
        return crate::dispatchrun::dispatch(
            pool.as_deref(),
            n.repo.as_deref(),
            n.base.as_deref(),
            n.dry_run,
            &mut |h| task_new_on(n, h, true),
        );
    }
    task_new_on(n, host, false)
}

fn task_new_on(n: &NewTask, host: &str, preflighted: bool) -> (String, i32) {
    let file = instead_of_pipe(n.brief.as_deref(), "--brief FILE");
    match task_new_inner(n, host, preflighted, file) {
        Ok(a) => relay(host, &a, file),
        Err(e) => (e, 1),
    }
}

pub(crate) fn local_repo_name() -> Result<String, String> {
    let cwd = std::env::current_dir().map_err(|e| e.to_string())?;
    let (top, _) =
        crate::gitview::find_top(&cwd).ok_or("not in a git repository here: give --repo PATH (a path on the host)")?;
    top.file_name().map(|n| n.to_string_lossy().into_owned()).ok_or_else(|| "the repository has no name".into())
}

fn task_new_inner(n: &NewTask, host: &str, preflighted: bool, file: &str) -> Result<Answer, String> {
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
    if !preflighted {
        preflight(host, &repo, &base, file)?;
    }
    let mut n = n.clone();
    n.coordinator = coordinator_here(&cfg, host);
    let cmd = remote_haetty(&task_words(&n, &repo));
    log::info!("remote task: task new sent to {host}");
    run_ssh(host, &cmd, Some(brief.unwrap_or_default().as_bytes()))
}

fn check_version(host: &str, a: &Answer, file: &str) -> Result<Option<Found>, String> {
    if a.code != 0 && a.out.trim().is_empty() {
        return Err(ssh_text(host, a, file));
    }
    let (version, found) = read_preflight(&a.out);
    let here = this_version();
    if version.as_ref() != Some(&here) {
        return Err(version_refusal(host, version.as_ref(), &here));
    }
    Ok(found)
}

fn preflight(host: &str, repo: &str, base: &str, file: &str) -> Result<(), String> {
    let a = run_first_ssh(host, &preflight_command(repo, base), FIRST_LIMIT)?;
    match check_version(host, &a, file)? {
        Some(f) => missing_text(host, &f, repo, base).map_or(Ok(()), Err),
        None => Err(format!("{host}: the repository check gave no answer")),
    }
}

const NEW_WINDOW_HERE: &str = "--to new-window is for this machine; use new-tab or worktree with --host";

pub fn handoff(h: &crate::msgcli::Handoff, host: &str, summary: &str) -> (String, i32) {
    if let Some(pool) = crate::dispatch::pool(host) {
        if h.to == crate::msgcli::Where::NewWindow {
            return (NEW_WINDOW_HERE.into(), 1);
        }
        return crate::dispatchrun::dispatch(pool.as_deref(), h.repo.as_deref(), None, false, &mut |n| {
            handoff_on(h, n, summary, true)
        });
    }
    handoff_on(h, host, summary, false)
}

pub fn handoff_dry_run(h: &crate::msgcli::Handoff, pool: Option<&[String]>) -> (String, i32) {
    if h.to == crate::msgcli::Where::NewWindow {
        return (NEW_WINDOW_HERE.into(), 1);
    }
    crate::dispatchrun::dispatch(pool, h.repo.as_deref(), None, true, &mut |_| (String::new(), 0))
}

fn handoff_on(h: &crate::msgcli::Handoff, host: &str, summary: &str, preflighted: bool) -> (String, i32) {
    let file = instead_of_pipe(h.summary.as_deref(), "--summary FILE");
    match handoff_inner(h, host, summary, preflighted, file) {
        Ok(a) => relay(host, &a, file),
        Err(e) => (e, 1),
    }
}

pub fn handoff_words(h: &crate::msgcli::Handoff, repo: &str) -> Vec<String> {
    let mut w = lit(&["handoff", "--summary", "-", "--to"]);
    w.push(crate::msgcli::where_word(h.to).to_string());
    if !h.model.is_empty() {
        w.extend(["--model".to_string(), quote(&h.model)]);
    }
    w.extend(["--repo".to_string(), path_word(repo)]);
    if let Some(c) = &h.coordinator {
        w.extend(["--coordinator".to_string(), quote(c)]);
    }
    w
}

pub fn coordinator_here(cfg: &crate::config::Config, host: &str) -> Option<String> {
    coordinator_of(cfg, host, std::env::var(haetty_proto::product::SESSION_ENV).ok())
}

fn coordinator_of(cfg: &crate::config::Config, host: &str, own: Option<String>) -> Option<String> {
    if !cfg.ssh_host(host).messages.receives() {
        return None;
    }
    let own = own.filter(|s| !s.is_empty())?;
    Some(format!("{}:{own}", cfg.machine_name()))
}

fn handoff_inner(
    h: &crate::msgcli::Handoff,
    host: &str,
    summary: &str,
    preflighted: bool,
    file: &str,
) -> Result<Answer, String> {
    let (cfg, _) = crate::config::reread(&[]);
    allowed(host, &cfg.ssh_host(host))?;
    if h.to == crate::msgcli::Where::NewWindow {
        return Err(NEW_WINDOW_HERE.into());
    }
    let repo = match &h.repo {
        Some(r) => r.clone(),
        None => default_repo(&local_repo_name()?),
    };
    if !preflighted {
        preflight(host, &repo, "HEAD", file)?;
    }
    log::info!("remote handoff: the summary sent to {host}");
    let mut h = h.clone();
    h.coordinator = coordinator_here(&cfg, host);
    run_ssh(host, &remote_haetty(&handoff_words(&h, &repo)), Some(summary.as_bytes()))
}

pub fn wait_worker(w: &WorkerWait, host: &str, timeout: Duration) -> (String, i32) {
    let (cfg, _) = crate::config::reread(&[]);
    if let Err(e) = allowed(host, &cfg.ssh_host(host)) {
        return (e, 1);
    }
    let t0 = Instant::now();
    let mut checked = false;
    loop {
        let left = timeout.saturating_sub(t0.elapsed());
        let answer = if checked {
            let secs = left.as_secs() + u64::from(left.subsec_nanos() > 0);
            run_ssh(host, &remote_haetty(&wait_words(w, secs)), None)
        } else {
            run_first_ssh(host, &version_command(), first_limit(left))
        };
        match answer {
            Ok(a) if a.code != 255 && !checked => match check_version(host, &a, "") {
                Ok(_) => {
                    checked = true;
                    continue;
                }
                Err(e) => return (e, 1),
            },
            Ok(a) if a.code != 255 => return relay(host, &a, ""),
            Ok(a) => {
                if let crate::bridges::Verdict::Stop(why) = crate::bridges::verdict(&a.err) {
                    return (format!("{host}: {why}{}", unasked_advice(host, &a, "")), 1);
                }
            }
            Err(_) if !checked && timeout.saturating_sub(t0.elapsed()).is_zero() => {}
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

fn first_limit(left: Duration) -> Duration {
    left.clamp(Duration::from_secs(1), FIRST_LIMIT)
}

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
    #[test]
    fn a_remote_worker_gets_a_coordinator_only_where_this_machine_takes_its_messages() {
        let mut cfg = crate::config::Config::default();
        let mut keys = crate::keymap::Keymap::default();
        let bad = cfg.apply_file(
            "machine-name = kramers\nssh-host.on.messages = both\nssh-host.rx.messages = receive\n\
             ssh-host.tx.messages = send\nssh-host.off.messages = off\n",
            &mut keys,
        );
        assert!(bad.is_empty(), "{bad:?}");
        let own = || Some("s5".to_string());
        assert_eq!(coordinator_of(&cfg, "on", own()).as_deref(), Some("kramers:s5"));
        assert_eq!(coordinator_of(&cfg, "rx", own()).as_deref(), Some("kramers:s5"));
        for host in ["tx", "off", "unlisted"] {
            assert_eq!(coordinator_of(&cfg, host, own()), None, "{host}: a plain `haetty ask` there asks the person");
        }
        assert_eq!(coordinator_of(&cfg, "on", None), None);
        assert_eq!(coordinator_of(&cfg, "on", Some(String::new())), None);
    }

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
        let a = |code, out: &str| Answer { code, out: out.into(), err: String::new(), unasked: false };
        let check_version = |host, a: &Answer| check_version(host, a, "");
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
    fn a_windows_host_is_refused_before_even_its_ssh_config_is_read() {
        let set = |daemon, shell| SshHost { daemon, shell, ..SshHost::default() };
        for (shell, name) in [(RemoteShell::Cmd, "cmd"), (RemoteShell::PowerShell, "powershell")] {
            let e = allowed_with("w", &set(true, shell), &|_| panic!("ssh -G was asked")).unwrap_err();
            assert_eq!(
                e,
                format!(
                    "w: set as a Windows host (ssh-host.w.shell = {name}); haetty cannot start tasks, hand over or wait \
                     for workers on one yet, and nothing was sent"
                )
            );
            let closed = allowed_with("w", &set(false, shell), &|_| false).unwrap_err();
            assert!(closed.contains("ssh-host.w.daemon = yes"), "{closed}");
        }
        assert_eq!(allowed_with("p", &set(true, RemoteShell::Posix), &|_| false), Ok(()));
        let own = allowed_with("p", &set(true, RemoteShell::Posix), &|_| true).unwrap_err();
        assert!(own.contains("RemoteCommand"), "{own}");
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
        let a = |code, out: &str, err: &str| Answer { code, out: out.into(), err: err.into(), unasked: false };
        let relay = |host, a: &Answer| relay(host, a, "");
        assert_eq!(relay("p", &a(0, "t1 on b\n", "")), ("t1 on b".into(), 0));
        assert_eq!(relay("p", &a(1, "", "haetty task: x\n")), ("haetty task: x".into(), 1));
        assert_eq!(relay("p", &a(124, "timed out after 5 s: worker t1 is verified\n", "")).1, 124);
        let (t, c) = relay("p", &a(255, "", "ssh: connect to host p port 22: Connection refused\n"));
        assert_eq!(c, 255);
        assert_eq!(t, "p: ssh failed (exit 255): ssh: connect to host p port 22: Connection refused");
    }

    #[test]
    fn an_ssh_that_could_not_ask_says_what_to_do() {
        let a = |unasked, err: &str| Answer { code: 255, out: String::new(), err: err.into(), unasked };
        let refused = "me@p: Permission denied (publickey,password).\n";
        assert_eq!(
            ssh_text("p", &a(true, refused), ""),
            "p: ssh failed (exit 255): me@p: Permission denied (publickey,password).\nssh could not ask here (no \
             terminal). Log in with a key in ssh-agent, or run this in the shell of a haetty tab."
        );
        let piped = ssh_text("p", &a(true, refused), instead_of_pipe(Some("-"), "--brief FILE"));
        assert!(piped.ends_with("in the shell of a haetty tab with `--brief FILE` in place of the pipe."), "{piped}");
        assert_eq!(instead_of_pipe(Some("b.md"), "--brief FILE"), "");
        let changed = "@@@@@@@@\n@ WARNING: REMOTE HOST IDENTIFICATION HAS CHANGED! @\nHost key verification failed.\n";
        assert_eq!(
            ssh_text("p", &a(true, changed), ""),
            "p: ssh failed (exit 255): Host key verification failed.\nA key has CHANGED, that of p or of a host on \
             the way to it: it is not the machine ssh knows by that name, or it was set up anew. Find out which before you log in there."
        );
        assert_eq!(
            ssh_text("p", &a(true, "Host key verification failed.\n"), ""),
            "p: ssh failed (exit 255): Host key verification failed.\nssh could not ask here (no terminal). Connect \
             once with `ssh p` in a tab and check the key it asks about."
        );
        assert!(!ssh_text("p", &a(false, refused), "").contains('\n'), "ssh could ask: only its own line");
        assert!(!ssh_text("p", &a(true, "ssh: connect to host p port 22: Connection refused\n"), "").contains('\n'));
        let ran = Answer { code: 1, ..a(true, "x: Permission denied\n") };
        assert_eq!(unasked_advice("p", &ran, ""), "", "a command there that was refused something is not a login");
    }

    #[test]
    fn the_first_ssh_of_a_wait_gets_no_more_than_the_time_left() {
        assert_eq!(first_limit(Duration::from_secs(600)), FIRST_LIMIT);
        assert_eq!(first_limit(Duration::from_secs(5)), Duration::from_secs(5));
        assert_eq!(first_limit(Duration::ZERO), Duration::from_secs(1));
    }

    #[test]
    fn a_hand_over_to_a_new_window_is_refused_for_a_pool_before_any_host_is_asked() {
        let h = crate::msgcli::Handoff {
            to: crate::msgcli::Where::NewWindow,
            model: String::new(),
            summary: Some("/s.md".into()),
            host: Some("any:a,b".into()),
            repo: None,
            coordinator: None,
            dry_run: false,
        };
        let refused = ("--to new-window is for this machine; use new-tab or worktree with --host".to_string(), 1);
        assert_eq!(handoff(&h, "any:a,b", "text"), refused);
        assert_eq!(handoff(&h, "auto", "text"), refused);
        assert_eq!(handoff_dry_run(&h, Some(&["a".to_string()])), refused);
    }

    #[test]
    fn handoff_words_keep_the_summary_off_the_command_line() {
        let h = crate::msgcli::Handoff {
            to: crate::msgcli::Where::Worktree,
            model: "it's".into(),
            summary: Some("/local/s.md".into()),
            host: Some("p".into()),
            repo: None,
            coordinator: None,
            dry_run: false,
        };
        let with = crate::msgcli::Handoff { coordinator: Some("kramers:s5".into()), ..h.clone() };
        assert!(remote_haetty(&handoff_words(&with, "r")).ends_with("--repo r --coordinator 'kramers:s5'"));
        let cmd = remote_haetty(&handoff_words(&h, "~/projects/x"));
        assert!(cmd.ends_with("handoff --summary - --to worktree --model 'it'\\''s' --repo ~/projects/x"), "{cmd}");
        assert!(!cmd.contains("s.md"), "{cmd}");
    }
}
