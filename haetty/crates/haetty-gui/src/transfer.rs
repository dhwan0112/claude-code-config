use std::path::{Path, PathBuf};

use crate::config::RemoteShell;
use crate::hostrun::{path_word, quote};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dir {
    Send,
    Get,
}

impl Dir {
    pub fn arrow(self) -> &'static str {
        match self {
            Dir::Send => "↑",
            Dir::Get => "↓",
        }
    }

    pub fn verb(self) -> &'static str {
        match self {
            Dir::Send => "send",
            Dir::Get => "get",
        }
    }

    pub fn done(self) -> &'static str {
        match self {
            Dir::Send => "sent",
            Dir::Get => "got",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tool {
    Rsync,
    Scp,
}

impl Tool {
    pub fn name(self) -> &'static str {
        match self {
            Tool::Rsync => "rsync",
            Tool::Scp => "scp",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum ToolSetting {
    #[default]
    Auto,
    Rsync,
    Scp,
}

impl ToolSetting {
    pub fn parse(s: &str) -> Option<ToolSetting> {
        match s {
            "auto" => Some(ToolSetting::Auto),
            "rsync" => Some(ToolSetting::Rsync),
            "scp" => Some(ToolSetting::Scp),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            ToolSetting::Auto => "auto",
            ToolSetting::Rsync => "rsync",
            ToolSetting::Scp => "scp",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Names {
    Replace,
    Keep(Vec<String>),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Plan {
    pub dir: Dir,
    pub host: String,
    pub from: Vec<String>,
    pub to: String,
    pub tool: Tool,
    pub names: Names,
    pub shell: RemoteShell,
    pub versions: Versions,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Versions {
    pub openssh: Option<(u32, u32)>,
    pub rsync: Option<(u32, u32, u32)>,
}

fn numbers(t: &str) -> impl Iterator<Item = u32> + '_ {
    t.split(|c: char| !c.is_ascii_digit()).filter(|n| !n.is_empty()).filter_map(|n| n.parse().ok())
}

pub fn openssh_version(text: &str) -> Option<(u32, u32)> {
    let rest = &text[text.find("OpenSSH_")? + "OpenSSH_".len()..];
    let rest = rest.strip_prefix("for_Windows_").unwrap_or(rest);
    if !rest.starts_with(|c: char| c.is_ascii_digit()) {
        return None;
    }
    let mut n = numbers(rest.split([' ', ',']).next()?);
    Some((n.next()?, n.next()?))
}

pub fn rsync_version(text: &str) -> Option<(u32, u32, u32)> {
    let first = text.lines().next()?;
    let rest = first.strip_prefix("rsync")?.trim_start().strip_prefix("version")?.trim_start();
    let word = rest.split_whitespace().next()?.trim_start_matches('v');
    let mut n = numbers(word);
    Some((n.next()?, n.next()?, n.next().unwrap_or(0)))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RemoteArg {
    Plain,
    Quoted,
    Checked,
}

pub fn remote_arg(tool: Tool, shell: RemoteShell, v: Versions) -> RemoteArg {
    match (tool, v.rsync, v.openssh) {
        (Tool::Rsync, Some(r), _) if r >= (3, 2, 4) => RemoteArg::Plain,
        (Tool::Rsync, Some(_), _) => RemoteArg::Quoted,
        (Tool::Scp, _, Some(o)) if o >= (8, 7) => RemoteArg::Plain,
        (Tool::Scp, _, Some(_)) if shell == RemoteShell::Posix => RemoteArg::Quoted,
        _ => RemoteArg::Checked,
    }
}

pub fn scp_needs_sftp_flag(v: Versions) -> bool {
    v.openssh.is_some_and(|o| ((8, 7)..(9, 0)).contains(&o))
}

fn shell_sign(c: char, shell: RemoteShell) -> bool {
    c.is_whitespace()
        || match shell {
            RemoteShell::Posix => "'\"\\$`;&|<>()*?[]{}!#^".contains(c),
            RemoteShell::Cmd | RemoteShell::PowerShell => "\"'$`;&|<>()^%".contains(c),
        }
}

pub fn remote_paths(plan: &Plan) -> Vec<String> {
    match plan.dir {
        Dir::Send => vec![plan.to.clone()],
        Dir::Get => sources(plan),
    }
}

pub fn remote_ok(plan: &Plan) -> Result<(), String> {
    if remote_arg(plan.tool, plan.shell, plan.versions) != RemoteArg::Checked {
        return Ok(());
    }
    match remote_paths(plan).into_iter().find(|p| p.chars().any(|c| shell_sign(c, plan.shell))) {
        Some(p) => Err(format!(
            "{}:{p}: this {} hands the name to the shell there, which would split or expand it: \
             rename it, or use OpenSSH 8.7 or rsync 3.2.4 or newer here",
            plan.host,
            plan.tool.name()
        )),
        None => Ok(()),
    }
}

pub const RSYNC_WITH_INFO: (u32, u32, u32) = (3, 1, 0);

pub fn rsync_here(on_path: bool) -> bool {
    on_path && !cfg!(windows)
}

pub fn choose(setting: ToolSetting, local_rsync: bool, shell: RemoteShell, remote_rsync: bool) -> Tool {
    let can = local_rsync && shell == RemoteShell::Posix;
    match setting {
        ToolSetting::Rsync if can => Tool::Rsync,
        ToolSetting::Auto if can && remote_rsync => Tool::Rsync,
        _ => Tool::Scp,
    }
}

pub fn known_before_check(setting: ToolSetting, local_rsync: bool, shell: RemoteShell) -> Option<Tool> {
    let can = local_rsync && shell == RemoteShell::Posix;
    match setting {
        ToolSetting::Auto if can => None,
        _ => Some(choose(setting, local_rsync, shell, false)),
    }
}

pub fn local(p: &str, home: Option<&Path>) -> PathBuf {
    let rest = if p == "~" { Some("") } else { p.strip_prefix("~/").or_else(|| p.strip_prefix("~\\")) };
    match (rest, home) {
        (Some(""), Some(h)) => h.to_path_buf(),
        (Some(r), Some(h)) => h.join(r),
        _ => PathBuf::from(p),
    }
}

pub const USAGE: &str =
    "usage: haetty transfer send|get HOST FROM... TO [--tool auto|rsync|scp] [--keep | --replace] [--create] [--ask]";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Cli {
    pub dir: Dir,
    pub host: String,
    pub from: Vec<String>,
    pub to: String,
    pub tool: Option<ToolSetting>,
    pub keep: bool,
    pub replace: bool,
    pub create: bool,
    pub ask: bool,
}

pub fn parse_cli(args: &[String]) -> Result<Cli, String> {
    let dir = match args.first().map(String::as_str) {
        Some("send") => Dir::Send,
        Some("get") => Dir::Get,
        _ => return Err(USAGE.into()),
    };
    let (mut words, mut tool, mut keep, mut replace, mut create, mut ask) = (vec![], None, false, false, false, false);
    let mut it = args[1..].iter();
    let mut plain = false;
    while let Some(a) = it.next() {
        match a.as_str() {
            _ if plain => words.push(a.clone()),
            "--" => plain = true,
            "--keep" => keep = true,
            "--replace" => replace = true,
            "--create" => create = true,
            "--ask" => ask = true,
            "--tool" => {
                let v = it.next().ok_or("--tool needs auto, rsync or scp")?;
                tool = Some(ToolSetting::parse(v).ok_or_else(|| format!("--tool {v}: auto, rsync or scp"))?);
            }
            o if o.starts_with("--tool=") => {
                let v = &o["--tool=".len()..];
                tool = Some(ToolSetting::parse(v).ok_or_else(|| format!("--tool {v}: auto, rsync or scp"))?);
            }
            o if o.starts_with('-') && o.len() > 1 => return Err(format!("unknown option {o}\n{USAGE}")),
            _ => words.push(a.clone()),
        }
    }
    if keep && replace {
        return Err("--keep and --replace: one of them".into());
    }
    if words.len() < 3 {
        return Err(USAGE.into());
    }
    let host = words.remove(0);
    if !crate::hostrun::host_ok(&host) {
        return Err(format!("{host:?} is not a host name"));
    }
    let to = words.pop().unwrap_or_default();
    Ok(Cli { dir, host, from: words, to, tool, keep, replace, create, ask })
}

pub fn cli_words(plan: &Plan, setting: Option<ToolSetting>, decided: &[&str]) -> Vec<String> {
    let mut w = vec!["transfer".to_string(), plan.dir.verb().into(), "--ask".into()];
    if let Some(t) = setting {
        w.extend(["--tool".to_string(), t.name().into()]);
    }
    w.extend(decided.iter().map(|d| d.to_string()));
    w.push("--".into());
    w.push(plan.host.clone());
    w.extend(plan.from.iter().cloned());
    w.push(plan.to.clone());
    w
}

const WHO_OR_WHERE: &str = "bBFiIJloOpPS";
const WITH_VALUE: &str = "BbcDEeFIiJLlmOoPpQRSWw";

pub fn tab_destination(program: &str, args: &[String]) -> Option<String> {
    let host = crate::hosts::host_of(program, args)?;
    let mut it = args.iter();
    while let Some(a) = it.next() {
        let Some(opts) = a.strip_prefix('-').filter(|o| !o.is_empty() && *a != "--") else { break };
        for (i, c) in opts.char_indices() {
            if WHO_OR_WHERE.contains(c) {
                return None;
            }
            if WITH_VALUE.contains(c) {
                if i + c.len_utf8() == opts.len() {
                    it.next();
                }
                break;
            }
        }
    }
    Some(host)
}

pub fn devices(names: impl IntoIterator<Item = String>) -> Vec<String> {
    let mut out: Vec<String> = vec![];
    for n in names.into_iter().filter(|n| crate::hostrun::host_ok(n)) {
        let short = crate::hosts::short(&n).to_string();
        match out.iter().position(|o| crate::hosts::short(o).eq_ignore_ascii_case(&short)) {
            Some(i) if n.contains('@') && !out[i].contains('@') => out[i] = n,
            Some(_) => {}
            None => out.push(n),
        }
    }
    out
}

pub fn shell_of(cfg: &crate::config::Config, host: &str) -> RemoteShell {
    let name = if cfg.ssh_hosts.contains_key(host) { host } else { crate::hosts::short(host) };
    cfg.ssh_host(name).shell
}

pub fn home() -> Option<PathBuf> {
    std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")).filter(|h| !h.is_empty()).map(PathBuf::from)
}

pub fn parent_text(p: &str) -> Option<String> {
    let t = p.trim_end_matches(['/', '\\']);
    let at = t.rfind(['/', '\\'])?;
    Some(t[..=at].to_string())
}

pub fn name_of(p: &str) -> String {
    let t = p.trim_end_matches(['/', '\\']);
    if t.is_empty() {
        return p.to_string();
    }
    t.rsplit(['/', '\\']).next().unwrap_or(t).to_string()
}

fn trimmed(p: &str) -> &str {
    let t = p.trim_end_matches(['/', '\\']);
    if t.is_empty() && !p.is_empty() {
        &p[..1]
    } else {
        t
    }
}

pub fn local_arg(p: &str) -> String {
    let b = p.as_bytes();
    let drive = cfg!(windows) && b.len() >= 2 && b[1] == b':' && b[0].is_ascii_alphabetic();
    let colon = p.find(':').is_some_and(|c| p.find(['/', '\\']).is_none_or(|s| c < s));
    if colon && !drive && !p.starts_with(['/', '\\']) {
        format!("./{p}")
    } else {
        p.to_string()
    }
}

fn into_dir(p: &str) -> String {
    if p.is_empty() || p.ends_with(['/', '\\']) {
        p.to_string()
    } else {
        format!("{p}/")
    }
}

pub fn sources(plan: &Plan) -> Vec<String> {
    let kept: &[String] = match &plan.names {
        Names::Keep(k) if plan.tool == Tool::Scp => k,
        _ => &[],
    };
    plan.from
        .iter()
        .filter(|f| !kept.iter().any(|k| k.trim_end_matches(['/', '\\']) == name_of(f)))
        .map(|f| trimmed(f).to_string())
        .collect()
}

fn rsync_word(a: &str) -> String {
    let plain = !a.is_empty() && !a.chars().any(|c| c.is_whitespace() || matches!(c, '\'' | '"'));
    if plain {
        a.to_string()
    } else {
        format!("'{}'", a.replace('\'', "''"))
    }
}

pub fn command(plan: &Plan, config: &[String], batch: bool) -> (String, Vec<String>) {
    let srcs = sources(plan);
    let quoted = remote_arg(plan.tool, plan.shell, plan.versions) == RemoteArg::Quoted;
    let remote = |p: &str| format!("{}:{}", plan.host, if quoted && !p.is_empty() { path_word(p) } else { p.into() });
    let (from, to): (Vec<String>, String) = match plan.dir {
        Dir::Send => (srcs.iter().map(|s| local_arg(s)).collect(), remote(&into_dir(&plan.to))),
        Dir::Get => (srcs.iter().map(|s| remote(s)).collect(), local_arg(&into_dir(&plan.to))),
    };
    let mut args: Vec<String> = vec![];
    match plan.tool {
        Tool::Rsync => {
            let mut ssh = vec!["ssh".to_string()];
            ssh.extend(config.iter().map(|a| rsync_word(a)));
            if batch {
                ssh.push("-oBatchMode=yes".into());
            }
            args.extend(["-a", "--info=progress2", "--no-inc-recursive", "-e"].map(String::from));
            args.push(ssh.join(" "));
            if matches!(plan.names, Names::Keep(_)) {
                args.push("--ignore-existing".into());
            }
        }
        Tool::Scp => {
            args.extend(["-r", "-p"].map(String::from));
            if scp_needs_sftp_flag(plan.versions) {
                args.push("-s".into());
            }
            args.extend(config.iter().cloned());
            if batch {
                args.push("-oBatchMode=yes".into());
            }
        }
    }
    args.push("--".into());
    args.extend(from);
    args.push(to);
    (plan.tool.name().to_string(), args)
}

pub fn line(program: &str, args: &[String]) -> String {
    std::iter::once(program.to_string())
        .chain(args.iter().map(|a| {
            if !a.is_empty() && !a.chars().any(|c| c.is_whitespace() || matches!(c, '\'' | '"' | '$' | '`' | '\\')) {
                a.clone()
            } else {
                quote(a)
            }
        }))
        .collect::<Vec<_>>()
        .join(" ")
}

pub fn words(text: &str) -> Result<Vec<String>, String> {
    let mut out = vec![];
    let mut cur = String::new();
    let mut quote: Option<char> = None;
    let mut started = false;
    for c in text.chars() {
        match quote {
            Some(q) if c == q => quote = None,
            Some(_) => cur.push(c),
            None if c == '"' || c == '\'' => {
                quote = Some(c);
                started = true;
            }
            None if c.is_whitespace() => {
                if started {
                    out.push(std::mem::take(&mut cur));
                    started = false;
                }
            }
            None => {
                cur.push(c);
                started = true;
            }
        }
    }
    if quote.is_some() {
        return Err("a quote is not closed".into());
    }
    if started {
        out.push(cur);
    }
    Ok(out)
}

pub fn join_words(paths: &[String]) -> String {
    paths
        .iter()
        .map(|p| {
            if !p.is_empty() && !p.chars().any(|c| c.is_whitespace() || c == '"' || c == '\'') {
                p.clone()
            } else if p.contains('"') {
                format!("'{p}'")
            } else {
                format!("\"{p}\"")
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn cmd_path(p: &str) -> Result<String, String> {
    if p.chars().any(|c| matches!(c, '"' | '%' | '\n' | '\r')) {
        return Err(format!("{p}: a name with \" or % cannot be checked on a cmd host"));
    }
    let p = p.replace('/', "\\");
    Ok(match p.strip_prefix('~') {
        Some(rest) if rest.is_empty() || rest.starts_with('\\') => format!("%USERPROFILE%{rest}"),
        _ => p,
    })
}

fn ps_path(p: &str) -> String {
    let lit = |s: &str| format!("'{}'", s.replace('\'', "''"));
    if p == "~" {
        return "$HOME".into();
    }
    match p.strip_prefix("~/").or_else(|| p.strip_prefix("~\\")) {
        Some(rest) => format!("(Join-Path $HOME {})", lit(rest)),
        None => lit(p),
    }
}

fn no_newline(p: &str) -> Result<(), String> {
    if p.contains(['\n', '\r']) {
        Err("a name with a line break cannot be checked".into())
    } else {
        Ok(())
    }
}

fn joined(base: &str, name: &str) -> String {
    let b = trimmed(base);
    if b.is_empty() {
        name.to_string()
    } else if b.ends_with(['/', '\\']) {
        format!("{b}{name}")
    } else {
        format!("{b}/{name}")
    }
}

pub fn check_command(shell: RemoteShell, base: Option<&str>, paths: &[String]) -> Result<String, String> {
    for p in base.into_iter().chain(paths.iter().map(String::as_str)) {
        no_newline(p)?;
    }
    let base = base.map(|b| if b.is_empty() { "~" } else { b });
    let full: Vec<String> = paths.iter().map(|p| base.map_or_else(|| p.clone(), |b| joined(b, p))).collect();
    match shell {
        RemoteShell::Posix => {
            let mut s = String::new();
            if let Some(b) = base {
                s.push_str(&format!("[ -d {} ] && echo dir; ", path_word(trimmed(b))));
            }
            for (i, p) in full.iter().enumerate() {
                let w = path_word(p);
                s.push_str(&format!("if [ -e {w} ] || [ -L {w} ]; then echo 'have {i}'; fi; "));
            }
            s.push_str("command -v rsync >/dev/null 2>&1 && echo rsync; echo end");
            Ok(format!("sh -c {}", quote(&s)))
        }
        RemoteShell::Cmd => {
            let mut parts = vec![];
            if let Some(b) = base {
                parts.push(format!("(if exist \"{}\\\" echo dir)", cmd_path(trimmed(b))?));
            }
            for (i, p) in full.iter().enumerate() {
                parts.push(format!("(if exist \"{}\" echo have {i})", cmd_path(p)?));
            }
            parts.push("(where rsync >nul 2>nul && echo rsync)".into());
            parts.push("echo end".into());
            Ok(parts.join(" & "))
        }
        RemoteShell::PowerShell => {
            let mut parts = vec![];
            if let Some(b) = base {
                parts
                    .push(format!("if (Test-Path -LiteralPath {} -PathType Container) {{'dir'}}", ps_path(trimmed(b))));
            }
            for (i, p) in full.iter().enumerate() {
                parts.push(format!("if (Test-Path -LiteralPath {}) {{'have {i}'}}", ps_path(p)));
            }
            parts.push("if (Get-Command rsync -ErrorAction SilentlyContinue) {'rsync'}".into());
            parts.push("'end'".into());
            Ok(parts.join("; "))
        }
    }
}

pub fn mkdir_command(shell: RemoteShell, dest: &str) -> Result<String, String> {
    no_newline(dest)?;
    let d = trimmed(dest);
    Ok(match shell {
        RemoteShell::Posix => format!("sh -c {}", quote(&format!("mkdir -p -- {}", path_word(d)))),
        RemoteShell::Cmd => format!("mkdir \"{}\"", cmd_path(d)?),
        RemoteShell::PowerShell => format!("New-Item -ItemType Directory -Force -Path {} | Out-Null", ps_path(d)),
    })
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Answer {
    pub dir: bool,
    pub have: Vec<usize>,
    pub rsync: bool,
}

pub fn parse_answer(out: &str) -> Option<Answer> {
    let mut a = Answer::default();
    let mut end = false;
    for l in out.lines().map(str::trim) {
        match l {
            "dir" => a.dir = true,
            "rsync" => a.rsync = true,
            "end" => end = true,
            _ => {
                if let Some(i) = l.strip_prefix("have ").and_then(|n| n.trim().parse().ok()) {
                    a.have.push(i);
                }
            }
        }
    }
    end.then_some(a)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Next {
    Start,
    Missing(Vec<String>),
    Create,
    Replace { have: Vec<String>, of: usize },
}

pub fn next(dest_exists: bool, have: Vec<String>, of: usize, missing: Vec<String>) -> Next {
    if !missing.is_empty() {
        Next::Missing(missing)
    } else if !dest_exists {
        Next::Create
    } else if !have.is_empty() {
        Next::Replace { have, of }
    } else {
        Next::Start
    }
}

fn shown_name(name: String, folder: bool) -> String {
    if folder {
        format!("{name}/")
    } else {
        name
    }
}

pub fn send_next(answer: &Answer, from: &[String]) -> Next {
    let names: Vec<String> = from.iter().map(|f| shown_name(name_of(f), Path::new(f).is_dir())).collect();
    let have = answer.have.iter().filter_map(|&i| names.get(i).cloned()).collect();
    next(answer.dir, have, names.len(), vec![])
}

pub fn get_next(answer: &Answer, from: &[String], dest: &Path) -> Next {
    let missing = (0..from.len()).filter(|i| !answer.have.contains(i)).map(|i| from[i].clone()).collect();
    let have = from
        .iter()
        .map(|f| dest.join(name_of(f)))
        .filter(|p| std::fs::symlink_metadata(p).is_ok())
        .map(|p| shown_name(name_of(&p.to_string_lossy()), p.is_dir()))
        .collect::<Vec<_>>();
    next(dest.is_dir(), have, from.len(), missing)
}

pub fn missing_local(from: &[String]) -> Vec<String> {
    from.iter().filter(|f| std::fs::symlink_metadata(f).is_err()).cloned().collect()
}

pub fn place(plan: &Plan) -> String {
    let to = trimmed(&plan.to);
    match plan.dir {
        Dir::Send if to.is_empty() => format!("{}:~", plan.host),
        Dir::Send => format!("{}:{to}", plan.host),
        Dir::Get => to.to_string(),
    }
}

pub const REPLACE_KEYS: &str = "y: replace them · n: keep them, copy the rest · Esc: back";
pub const CREATE_KEYS: &str = "y: create it · Esc: back";

fn cut(s: &str, n: usize) -> String {
    if s.chars().count() <= n {
        s.to_string()
    } else {
        let tail: String = s.chars().rev().take(n - 1).collect::<Vec<_>>().into_iter().rev().collect();
        format!("…{tail}")
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Count {
    #[default]
    Unasked,
    Counting,
    Files(usize),
    Unknown,
}

pub fn counts(plan: &Plan, next: &Next) -> bool {
    plan.tool == Tool::Rsync && matches!(next, Next::Replace { have, .. } if have.iter().any(|n| n.ends_with('/')))
}

pub fn dry_command(plan: &Plan, config: &[String]) -> (String, Vec<String>) {
    let (program, args) = command(&Plan { names: Names::Replace, ..plan.clone() }, config, true);
    let end = args.iter().position(|a| a == "--").unwrap_or(args.len());
    let mut out = vec!["--dry-run".to_string(), "--itemize-changes".to_string()];
    out.extend(args.into_iter().enumerate().filter(|(i, a)| *i >= end || a != "--info=progress2").map(|(_, a)| a));
    (program, out)
}

pub fn replaced_line(line: &str) -> bool {
    let item = line.split(' ').next().unwrap_or("").as_bytes();
    item.len() >= 3 && matches!(item[0], b'<' | b'>') && item[1] == b'f' && item[2..].iter().any(|&c| c != b'+')
}

pub fn count_words(count: Count) -> Option<String> {
    match count {
        Count::Counting => Some("counting what y replaces".into()),
        Count::Files(0) => Some("no file in them differs".into()),
        Count::Files(1) => Some("y replaces 1 file".into()),
        Count::Files(n) => Some(format!("y replaces {n} files")),
        Count::Unasked | Count::Unknown => None,
    }
}

pub fn question(next: &Next, place: &str, count: Count) -> Option<(String, &'static str)> {
    let place = cut(place, 40);
    match next {
        Next::Replace { have, of } => {
            let mut list: Vec<String> = have.iter().take(3).map(|n| cut(n, 24)).collect();
            if have.len() > 3 {
                list.push("…".into());
            }
            let counted = count_words(count).map(|w| format!(", {w}")).unwrap_or_default();
            Some((format!("{} of {of} exist in {place}{counted} ({})", have.len(), list.join(", ")), REPLACE_KEYS))
        }
        Next::Create => Some((format!("{place} does not exist"), CREATE_KEYS)),
        _ => None,
    }
}

pub fn escape_tail(text: &str) -> usize {
    let Some(at) = text.rfind('\u{1b}') else { return text.len() };
    let rest = &text[at + 1..];
    let done = match rest.chars().next() {
        None => false,
        Some('[') => rest[1..].chars().any(|d| ('@'..='~').contains(&d)),
        Some(']') => rest.contains('\u{7}'),
        Some(_) => true,
    };
    if done || text.len() - at > 256 {
        text.len()
    } else {
        at
    }
}

pub fn strip_escapes(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut it = text.chars().peekable();
    while let Some(c) = it.next() {
        if c != '\u{1b}' {
            out.push(c);
            continue;
        }
        match it.next() {
            Some('[') => {
                for d in it.by_ref() {
                    if ('@'..='~').contains(&d) {
                        break;
                    }
                }
                out.push('\r');
            }
            Some(']') => {
                while let Some(d) = it.next() {
                    if d == '\u{7}' || (d == '\u{1b}' && it.peek() == Some(&'\\')) {
                        if d == '\u{1b}' {
                            it.next();
                        }
                        break;
                    }
                }
            }
            _ => {}
        }
    }
    out
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Meter {
    pub done: u64,
    pub pct: Option<u8>,
    pub rate: Option<u64>,
    pub file: Option<String>,
}

fn unit_bytes(n: f64, unit: &str) -> Option<u64> {
    let m = match unit.trim_end_matches('B').trim_end_matches('i').to_ascii_uppercase().as_str() {
        "" => 1.0,
        "K" => 1024.0,
        "M" => 1024.0 * 1024.0,
        "G" => 1024.0 * 1024.0 * 1024.0,
        "T" => 1024.0 * 1024.0 * 1024.0 * 1024.0,
        _ => return None,
    };
    Some((n * m) as u64)
}

fn amount(t: &str) -> Option<u64> {
    let t = t.trim_end_matches("/s");
    let at = t.find(|c: char| !(c.is_ascii_digit() || c == '.' || c == ',')).unwrap_or(t.len());
    let n: f64 = t[..at].replace(',', "").parse().ok()?;
    unit_bytes(n, &t[at..])
}

fn pct_of(t: &str) -> Option<u8> {
    t.strip_suffix('%')?.parse::<u8>().ok().filter(|p| *p <= 100)
}

fn is_unit(t: &str) -> bool {
    matches!(t, "B" | "kB" | "KB" | "MB" | "GB" | "TB" | "KiB" | "MiB" | "GiB" | "TiB")
}

pub fn rsync_line(l: &str) -> Option<Meter> {
    let t: Vec<&str> = l.split_whitespace().collect();
    if t.len() < 2 || !t[0].starts_with(|c: char| c.is_ascii_digit()) {
        return None;
    }
    let (done, i) = match t.get(1) {
        Some(u) if is_unit(u) => (unit_bytes(t[0].replace(',', "").parse().ok()?, u)?, 2),
        _ => (amount(t[0])?, 1),
    };
    let pct = pct_of(t.get(i)?)?;
    let rate = t.get(i + 1).filter(|r| r.ends_with("/s")).and_then(|r| amount(r));
    Some(Meter { done, pct: Some(pct), rate, file: None })
}

pub fn scp_line(l: &str) -> Option<(String, u8, u64, Option<u64>)> {
    let t: Vec<&str> = l.split_whitespace().collect();
    let i = (1..t.len()).find(|&i| pct_of(t[i]).is_some())?;
    let pct = pct_of(t[i])?;
    let mut j = i + 1;
    let mut size = t.get(j).and_then(|s| amount(s))?;
    if t.get(j + 1).is_some_and(|u| is_unit(u)) {
        size = unit_bytes(t[j].replace(',', "").parse().ok()?, t[j + 1])?;
        j += 1;
    }
    let rate = t.get(j + 1).filter(|r| r.ends_with("/s")).and_then(|r| amount(r));
    Some((t[..i].join(" "), pct, size, rate))
}

#[derive(Clone, Debug)]
pub struct Reader {
    tool: Tool,
    raw: String,
    pending: String,
    meter: Meter,
    files_done: u64,
    current: Option<(String, u64, u8)>,
    closed: bool,
    last_meter: bool,
    tail: Vec<String>,
}

const TAIL: usize = 20;

impl Reader {
    pub fn new(tool: Tool) -> Reader {
        Reader {
            tool,
            raw: String::new(),
            pending: String::new(),
            meter: Meter::default(),
            files_done: 0,
            current: None,
            closed: false,
            last_meter: false,
            tail: vec![],
        }
    }

    pub fn feed(&mut self, text: &str) -> bool {
        self.raw.push_str(text);
        let at = escape_tail(&self.raw);
        let whole: String = self.raw.drain(..at).collect();
        self.pending.push_str(&strip_escapes(&whole));
        let mut changed = false;
        while let Some(at) = self.pending.find(['\r', '\n']) {
            let seg: String = self.pending[..at].to_string();
            let line_end = self.pending[at..].starts_with('\n');
            self.pending.drain(..=at);
            changed |= self.segment(&seg);
            if line_end && self.last_meter {
                self.closed = true;
            }
        }
        if self.pending.len() > 4096 {
            let seg = std::mem::take(&mut self.pending);
            changed |= self.segment(&seg);
        }
        changed
    }

    pub fn finish(&mut self) -> bool {
        let raw = std::mem::take(&mut self.raw);
        self.pending.push_str(&strip_escapes(&raw));
        let seg = std::mem::take(&mut self.pending);
        self.segment(&seg)
    }

    fn segment(&mut self, seg: &str) -> bool {
        let s = seg.trim();
        if s.is_empty() {
            return false;
        }
        match self.tool {
            Tool::Rsync => {
                if let Some(m) = rsync_line(s) {
                    self.meter = m;
                    return true;
                }
            }
            Tool::Scp => {
                if let Some((file, pct, size, rate)) = scp_line(s) {
                    let next = |(f, n, p): &(String, u64, u8)| *f != file || size < *n || pct < *p;
                    if let Some((_, n, _)) = self.current.as_ref().filter(|c| self.closed || next(c)) {
                        self.files_done += n;
                    }
                    self.closed = false;
                    self.last_meter = true;
                    self.current = Some((file.clone(), size, pct));
                    self.meter =
                        Meter { done: self.files_done + size, pct: Some(pct), rate, file: Some(name_of(&file)) };
                    return true;
                }
            }
        }
        self.last_meter = false;
        if self.tail.len() == TAIL {
            self.tail.remove(0);
        }
        self.tail.push(s.to_string());
        false
    }

    pub fn meter(&self) -> Meter {
        self.meter.clone()
    }

    pub fn tail(&self) -> &[String] {
        &self.tail
    }
}

pub fn failure(code: Option<u32>, tail: &[String]) -> String {
    let text = tail.join("\n");
    if let crate::bridges::Verdict::Stop(why) = crate::bridges::verdict(&text) {
        let said = tail.iter().rev().find(|l| crate::bridges::verdict(l) != crate::bridges::Verdict::Retry);
        return match said {
            Some(l) if l.len() <= 100 && l != &why => format!("{why}: {l}"),
            _ => why,
        };
    }
    let noise = |l: &&String| l.starts_with("rsync error: ") || l.starts_with("rsync: connection unexpectedly closed");
    let line = tail.iter().rev().find(|l| !noise(l)).or(tail.last());
    match (line, code) {
        (Some(l), _) => l.chars().take(160).collect(),
        (None, Some(c)) => format!("exit {c}"),
        (None, None) => "ended by a signal".into(),
    }
}

pub fn size(n: u64) -> String {
    const U: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let mut v = n as f64;
    let mut i = 0;
    while v >= 1024.0 && i < U.len() - 1 {
        v /= 1024.0;
        i += 1;
    }
    if i == 0 || v >= 10.0 {
        format!("{:.0} {}", v.floor(), U[i])
    } else {
        format!("{:.1} {}", (v * 10.0).floor() / 10.0, U[i])
    }
}

pub fn elapsed(secs: u64) -> String {
    if secs >= 3600 {
        format!("{}:{:02}:{:02}", secs / 3600, secs / 60 % 60, secs % 60)
    } else {
        format!("{}:{:02}", secs / 60, secs % 60)
    }
}

pub fn local_size(p: &Path) -> u64 {
    let Ok(m) = std::fs::symlink_metadata(p) else { return 0 };
    if m.is_dir() {
        std::fs::read_dir(p).map_or(0, |d| d.flatten().map(|e| local_size(&e.path())).sum())
    } else {
        m.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plan(dir: Dir, tool: Tool, names: Names) -> Plan {
        Plan {
            dir,
            host: "pauli".into(),
            from: vec!["/data/run-12/".into(), "/notes.md".into()],
            to: "~/runs".into(),
            tool,
            names,
            shell: RemoteShell::Posix,
            versions: modern(),
        }
    }

    fn modern() -> Versions {
        Versions { openssh: Some((10, 2)), rsync: Some((3, 4, 1)) }
    }

    fn cfg() -> Vec<String> {
        vec!["-F".into(), "/run dir/ssh_config".into()]
    }

    #[test]
    fn rsync_and_scp_arguments_carry_the_config_and_batch_mode() {
        let (p, a) = command(&plan(Dir::Send, Tool::Rsync, Names::Replace), &cfg(), true);
        assert_eq!(p, "rsync");
        assert_eq!(
            a,
            [
                "-a",
                "--info=progress2",
                "--no-inc-recursive",
                "-e",
                "ssh -F '/run dir/ssh_config' -oBatchMode=yes",
                "--",
                "/data/run-12",
                "/notes.md",
                "pauli:~/runs/"
            ]
        );
        let (_, a) = command(&plan(Dir::Get, Tool::Rsync, Names::Keep(vec!["notes.md".into()])), &cfg(), false);
        assert_eq!(
            a,
            [
                "-a",
                "--info=progress2",
                "--no-inc-recursive",
                "-e",
                "ssh -F '/run dir/ssh_config'",
                "--ignore-existing",
                "--",
                "pauli:/data/run-12",
                "pauli:/notes.md",
                "~/runs/"
            ]
        );
        let (p, a) = command(&plan(Dir::Send, Tool::Scp, Names::Replace), &cfg(), true);
        assert_eq!(p, "scp");
        assert_eq!(
            a,
            [
                "-r",
                "-p",
                "-F",
                "/run dir/ssh_config",
                "-oBatchMode=yes",
                "--",
                "/data/run-12",
                "/notes.md",
                "pauli:~/runs/"
            ]
        );
        let (_, a) = command(&plan(Dir::Send, Tool::Scp, Names::Keep(vec!["notes.md".into()])), &[], true);
        assert_eq!(a, ["-r", "-p", "-oBatchMode=yes", "--", "/data/run-12", "pauli:~/runs/"], "kept names left out");
        let mut p2 = plan(Dir::Send, Tool::Rsync, Names::Replace);
        p2.to = String::new();
        assert_eq!(command(&p2, &[], true).1.last().unwrap(), "pauli:", "an empty folder is the home folder");
        assert_eq!(rsync_word("it's here"), "'it''s here'");
        assert_eq!(rsync_word("C:\\Users\\O'Neil\\cfg"), "'C:\\Users\\O''Neil\\cfg'");
        assert_eq!(rsync_word("a\"b"), "'a\"b'");
        assert_eq!(rsync_word("C:\\cfg"), "C:\\cfg", "rsync's -e takes a backslash as it is");
    }

    fn rsync_split(cmd: &str) -> Vec<String> {
        let (mut out, mut cur, mut quote, mut started) = (vec![], String::new(), None::<char>, false);
        let mut it = cmd.chars().peekable();
        while let Some(c) = it.next() {
            match quote {
                Some(q) if c == q && it.peek() == Some(&q) => {
                    it.next();
                    cur.push(q);
                }
                Some(q) if c == q => quote = None,
                Some(_) => cur.push(c),
                None if c == '\'' || c == '"' => {
                    quote = Some(c);
                    started = true;
                }
                None if c == ' ' => {
                    if started {
                        out.push(std::mem::take(&mut cur));
                        started = false;
                    }
                }
                None => {
                    cur.push(c);
                    started = true;
                }
            }
        }
        if started {
            out.push(cur);
        }
        out
    }

    #[test]
    fn rsync_s_e_words_split_back_to_the_config_path_as_rsync_splits_them() {
        for path in ["/run dir/ssh_config", "C:\\Users\\O'Neil\\cfg", "a\"b'c\\d", "plain"] {
            let config = vec!["-F".to_string(), path.to_string()];
            let (_, a) = command(&plan(Dir::Send, Tool::Rsync, Names::Replace), &config, true);
            let e = &a[a.iter().position(|x| x == "-e").unwrap() + 1];
            assert_eq!(rsync_split(e), ["ssh", "-F", path, "-oBatchMode=yes"], "{e}");
        }
    }

    #[test]
    fn a_local_name_with_a_colon_is_not_taken_for_a_host() {
        assert_eq!(local_arg("notes:v2.txt"), "./notes:v2.txt");
        assert_eq!(local_arg("/data/a:b"), "/data/a:b");
        assert_eq!(local_arg("dir/a:b"), "dir/a:b");
        assert_eq!(local_arg("plain.txt"), "plain.txt");
        assert_eq!(local_arg("C:\\x\\y.txt"), if cfg!(windows) { "C:\\x\\y.txt" } else { "./C:\\x\\y.txt" });
        let mut p = plan(Dir::Send, Tool::Rsync, Names::Replace);
        p.from = vec!["notes:v2.txt".into()];
        assert_eq!(command(&p, &[], true).1[5..], ["--", "./notes:v2.txt", "pauli:~/runs/"]);
        let mut g = plan(Dir::Get, Tool::Scp, Names::Replace);
        g.to = "in:box".into();
        assert_eq!(command(&g, &[], true).1.last().unwrap(), "./in:box/");
    }

    #[test]
    fn this_machine_s_rsync_is_used_only_off_windows() {
        assert_eq!(rsync_here(true), !cfg!(windows), "Windows paths start with a drive letter rsync reads as a host");
        assert!(!rsync_here(false));
    }

    #[test]
    fn versions_are_read_from_the_tools_own_words() {
        assert_eq!(openssh_version("OpenSSH_10.2p1 Ubuntu-2ubuntu3.8, OpenSSL 3.5.5 27 Jan 2026"), Some((10, 2)));
        assert_eq!(openssh_version("OpenSSH_8.9p1 Ubuntu-3ubuntu0.10, OpenSSL 3.0.2 15 Mar 2022"), Some((8, 9)));
        assert_eq!(openssh_version("OpenSSH_for_Windows_8.1p1, LibreSSL 3.0.2"), Some((8, 1)));
        assert_eq!(openssh_version("Dropbear v2022.83"), None);
        assert_eq!(rsync_version("rsync  version 3.5.2  protocol version 33\nCopyright"), Some((3, 5, 2)));
        assert_eq!(rsync_version("rsync  version v3.2.3  protocol version 31"), Some((3, 2, 3)));
        assert_eq!(rsync_version("openrsync: protocol version 29"), None);
    }

    #[test]
    fn remote_names_are_quoted_for_old_tools_and_refused_where_that_cannot_work() {
        let v = |o: Option<(u32, u32)>, r: Option<(u32, u32, u32)>| Versions { openssh: o, rsync: r };
        use RemoteShell::*;
        assert_eq!(remote_arg(Tool::Rsync, Posix, v(None, Some((3, 2, 4)))), RemoteArg::Plain);
        assert_eq!(remote_arg(Tool::Rsync, Posix, v(None, Some((3, 2, 3)))), RemoteArg::Quoted);
        assert_eq!(remote_arg(Tool::Rsync, Posix, v(None, None)), RemoteArg::Checked);
        assert_eq!(remote_arg(Tool::Scp, Cmd, v(Some((9, 0)), None)), RemoteArg::Plain);
        assert_eq!(remote_arg(Tool::Scp, Posix, v(Some((8, 7)), None)), RemoteArg::Plain);
        assert_eq!(remote_arg(Tool::Scp, Posix, v(Some((8, 6)), None)), RemoteArg::Quoted);
        assert_eq!(remote_arg(Tool::Scp, Cmd, v(Some((8, 1)), None)), RemoteArg::Checked);
        assert_eq!(remote_arg(Tool::Scp, Posix, v(None, None)), RemoteArg::Checked);
        assert!(scp_needs_sftp_flag(v(Some((8, 9)), None)));
        assert!(!scp_needs_sftp_flag(v(Some((9, 0)), None)) && !scp_needs_sftp_flag(v(Some((8, 6)), None)));

        let mut p = plan(Dir::Send, Tool::Scp, Names::Replace);
        p.to = "~/my runs".into();
        assert_eq!(command(&p, &[], true).1.last().unwrap(), "pauli:~/my runs/", "OpenSSH 9 copies over SFTP");
        p.versions = v(Some((8, 9)), None);
        let a = command(&p, &[], true).1;
        assert_eq!((a[2].as_str(), a.last().unwrap().as_str()), ("-s", "pauli:~/my runs/"), "8.9 is asked for SFTP");
        p.versions = v(Some((8, 1)), None);
        assert_eq!(command(&p, &[], true).1.last().unwrap(), "pauli:\"$HOME\"/'my runs/'");
        assert!(remote_ok(&p).is_ok());
        p.shell = Cmd;
        p.to = "C:/Users/Kim Donghwan/in".into();
        let e = remote_ok(&p).unwrap_err();
        assert!(e.starts_with("pauli:C:/Users/Kim Donghwan/in: this scp hands the name to the shell there"), "{e}");
        p.to = "C:\\Users\\kim\\in".into();
        assert!(remote_ok(&p).is_ok(), "a backslash is a plain sign on a Windows host");
        let mut g = plan(Dir::Get, Tool::Rsync, Names::Replace);
        g.from = vec!["~/a b.txt".into(), "/x/$(id)".into()];
        g.versions = v(None, Some((3, 1, 3)));
        assert_eq!(command(&g, &[], true).1[6..8], ["pauli:\"$HOME\"/'a b.txt'", "pauli:'/x/$(id)'"]);
        g.versions = v(None, None);
        assert!(remote_ok(&g).unwrap_err().starts_with("pauli:~/a b.txt: this rsync"));
        g.to = String::new();
        g.dir = Dir::Send;
        g.versions = v(None, Some((3, 1, 3)));
        assert_eq!(command(&g, &[], true).1.last().unwrap(), "pauli:", "the home folder stays empty");
    }

    #[test]
    fn no_argument_list_ever_holds_a_deleting_option() {
        let bad = ["--del", "--remove", "--prune", "--force", "--backup", "--inplace", "--existing"];
        for dir in [Dir::Send, Dir::Get] {
            for tool in [Tool::Rsync, Tool::Scp] {
                for names in [Names::Replace, Names::Keep(vec![]), Names::Keep(vec!["notes.md".into()])] {
                    for batch in [true, false] {
                        for config in [vec![], cfg()] {
                            let (_, args) = command(&plan(dir, tool, names.clone()), &config, batch);
                            for a in &args {
                                assert!(!bad.iter().any(|b| a.contains(b)), "{a} in {args:?}");
                                assert!(!a.starts_with("--delete") && !a.starts_with("--remove-"), "{a}");
                            }
                            let opts: Vec<&String> = args.iter().take_while(|a| *a != "--").collect();
                            let known = [
                                "-a",
                                "--info=progress2",
                                "--no-inc-recursive",
                                "-e",
                                "--ignore-existing",
                                "-r",
                                "-p",
                                "-s",
                                "-F",
                                "-oBatchMode=yes",
                            ];
                            for (i, o) in opts.iter().enumerate() {
                                let value = i > 0 && (opts[i - 1] == "-e" || opts[i - 1] == "-F");
                                assert!(value || known.contains(&o.as_str()), "unexpected option {o}");
                            }
                            assert_eq!(
                                args.iter().filter(|a| *a == "-oBatchMode=yes").count(),
                                usize::from(batch && tool == Tool::Scp)
                            );
                            assert_eq!(args.iter().any(|a| a.contains("BatchMode")), batch);
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn auto_takes_rsync_only_when_both_ends_have_it_on_a_posix_host() {
        use RemoteShell::*;
        assert_eq!(choose(ToolSetting::Auto, true, Posix, true), Tool::Rsync);
        assert_eq!(choose(ToolSetting::Auto, true, Posix, false), Tool::Scp);
        assert_eq!(choose(ToolSetting::Auto, false, Posix, true), Tool::Scp);
        assert_eq!(choose(ToolSetting::Auto, true, Cmd, true), Tool::Scp);
        assert_eq!(choose(ToolSetting::Auto, true, PowerShell, true), Tool::Scp);
        assert_eq!(choose(ToolSetting::Rsync, true, Posix, false), Tool::Rsync);
        assert_eq!(choose(ToolSetting::Rsync, true, Cmd, true), Tool::Scp, "a Windows host always gets scp");
        assert_eq!(choose(ToolSetting::Rsync, false, Posix, true), Tool::Scp);
        assert_eq!(choose(ToolSetting::Scp, true, Posix, true), Tool::Scp);
        assert_eq!(known_before_check(ToolSetting::Auto, true, Posix), None);
        assert_eq!(known_before_check(ToolSetting::Auto, false, Posix), Some(Tool::Scp));
        assert_eq!(known_before_check(ToolSetting::Auto, true, Cmd), Some(Tool::Scp));
        assert_eq!(known_before_check(ToolSetting::Rsync, true, Posix), Some(Tool::Rsync));
        for s in ["auto", "rsync", "scp"] {
            assert_eq!(ToolSetting::parse(s).map(ToolSetting::name), Some(s));
        }
        assert_eq!(ToolSetting::parse("sftp"), None);
    }

    #[test]
    fn the_check_runs_in_sh_on_a_posix_host() {
        let c = check_command(RemoteShell::Posix, Some("~/runs/"), &["run-12".into(), "it's.md".into()]).unwrap();
        let inner = "[ -d ~/runs ] && echo dir; \
             if [ -e ~/runs/run-12 ] || [ -L ~/runs/run-12 ]; then echo 'have 0'; fi; \
             if [ -e \"$HOME\"/'runs/it'\\''s.md' ] || [ -L \"$HOME\"/'runs/it'\\''s.md' ]; then echo 'have 1'; fi; \
             command -v rsync >/dev/null 2>&1 && echo rsync; echo end";
        assert_eq!(c, format!("sh -c {}", quote(inner)));
        if cfg!(unix) {
            let out = std::process::Command::new("sh").args(["-c", &format!("HOME=/nonexistent; {inner}")]).output();
            let out = String::from_utf8_lossy(&out.unwrap().stdout).into_owned();
            assert!(out.ends_with("end\n") && !out.contains("dir") && !out.contains("have"), "{out}");
        }
        let c = check_command(RemoteShell::Posix, None, &["/a b/c".into()]).unwrap();
        assert!(c.contains("[ -e '\\''/a b/c'\\'' ]"), "{c}");
        assert!(check_command(RemoteShell::Posix, Some("x"), &["a\nb".into()]).is_err());
        let c = check_command(RemoteShell::Posix, Some(""), &["a".into()]).unwrap();
        assert!(c.contains("[ -d \"$HOME\" ]") && c.contains("[ -e ~/a ]"), "{c}");
    }

    #[cfg(unix)]
    #[test]
    fn the_check_runs_in_a_real_sh_against_a_folder_of_the_run_dir() {
        let dir = haetty_testkit::run_dir("transfer-check");
        std::fs::create_dir_all(dir.join("dest/run-12")).unwrap();
        std::fs::write(dir.join("dest/a.txt"), "a").unwrap();
        let base = dir.join("dest").to_string_lossy().into_owned();
        let c = check_command(RemoteShell::Posix, Some(&base), &["run-12".into(), "b.bin".into(), "a.txt".into()]);
        let out = std::process::Command::new("sh").args(["-c", &c.unwrap()]).output().unwrap();
        let a = parse_answer(&String::from_utf8_lossy(&out.stdout)).unwrap();
        assert!(a.dir);
        assert_eq!(a.have, [0, 2]);
        assert_eq!(a.rsync, crate::hosts::on_path("rsync"));
        haetty_testkit::remove_dir_all(&dir);
    }

    #[test]
    fn the_check_uses_cmd_and_powershell_words_on_a_windows_host() {
        let c = check_command(RemoteShell::Cmd, Some("C:/Users/kim/"), &["run 12".into()]).unwrap();
        assert_eq!(
            c,
            "(if exist \"C:\\Users\\kim\\\" echo dir) & (if exist \"C:\\Users\\kim\\run 12\" echo have 0) & \
             (where rsync >nul 2>nul && echo rsync) & echo end"
        );
        let c = check_command(RemoteShell::Cmd, Some("~"), &["a".into()]).unwrap();
        assert!(c.starts_with("(if exist \"%USERPROFILE%\\\" echo dir) & (if exist \"%USERPROFILE%\\a\""), "{c}");
        assert!(check_command(RemoteShell::Cmd, Some("C:/x"), &["50%".into()]).is_err());
        let c = check_command(RemoteShell::PowerShell, Some("~/runs"), &["it's".into()]).unwrap();
        assert_eq!(
            c,
            "if (Test-Path -LiteralPath (Join-Path $HOME 'runs') -PathType Container) {'dir'}; \
             if (Test-Path -LiteralPath (Join-Path $HOME 'runs/it''s')) {'have 0'}; \
             if (Get-Command rsync -ErrorAction SilentlyContinue) {'rsync'}; 'end'"
        );
        assert_eq!(
            mkdir_command(RemoteShell::Posix, "~/new dir/").unwrap(),
            format!("sh -c {}", quote("mkdir -p -- \"$HOME\"/'new dir'"))
        );
        assert_eq!(mkdir_command(RemoteShell::Cmd, "C:/new").unwrap(), "mkdir \"C:\\new\"");
        assert_eq!(
            mkdir_command(RemoteShell::PowerShell, "D:/x").unwrap(),
            "New-Item -ItemType Directory -Force -Path 'D:/x' | Out-Null"
        );
    }

    #[test]
    fn answers_are_read_and_turned_into_the_next_step() {
        assert_eq!(
            parse_answer("dir\r\nhave 1 \r\nrsync\r\nend\r\n").unwrap(),
            Answer { dir: true, have: vec![1], rsync: true }
        );
        assert_eq!(parse_answer("dir\nhave 0\n"), None, "no end: the check did not finish");
        let from = vec!["/data/run-12/".to_string(), "/notes.md".into(), "/x".into()];
        let a = Answer { dir: true, have: vec![0, 2], rsync: false };
        assert_eq!(send_next(&a, &from), Next::Replace { have: vec!["run-12".into(), "x".into()], of: 3 });
        assert_eq!(send_next(&Answer { dir: true, ..Answer::default() }, &from), Next::Start);
        assert_eq!(send_next(&Answer::default(), &from), Next::Create);
        let dir = haetty_testkit::run_dir("transfer-next");
        std::fs::write(dir.join("notes.md"), "n").unwrap();
        let all = Answer { dir: false, have: vec![0, 1, 2], rsync: true };
        assert_eq!(get_next(&all, &from, &dir), Next::Replace { have: vec!["notes.md".into()], of: 3 });
        assert_eq!(
            get_next(&Answer { have: vec![1], ..all.clone() }, &from, &dir),
            Next::Missing(vec!["/data/run-12/".into(), "/x".into()])
        );
        assert_eq!(get_next(&all, &from, &dir.join("new")), Next::Create);
        assert_eq!(
            missing_local(&[dir.join("notes.md").to_string_lossy().into_owned(), "/no/such/file".into()]),
            ["/no/such/file"]
        );
        haetty_testkit::remove_dir_all(&dir);
    }

    #[test]
    fn rsync_counts_the_files_a_replace_overwrites_inside_folders() {
        let p = plan(Dir::Send, Tool::Rsync, Names::Keep(vec!["run-12".into()]));
        let folder = Next::Replace { have: vec!["run-12/".into(), "a.txt".into()], of: 3 };
        assert!(counts(&p, &folder));
        assert!(
            !counts(&p, &Next::Replace { have: vec!["a.txt".into()], of: 1 }),
            "top-level names are listed already"
        );
        assert!(!counts(&plan(Dir::Send, Tool::Scp, Names::Replace), &folder), "scp has no dry run");
        assert!(!counts(&p, &Next::Create));
        let (program, args) = dry_command(&p, &["-F".into(), "/c fg".into()]);
        assert_eq!(program, "rsync");
        let end = args.iter().position(|a| a == "--").unwrap();
        assert_eq!(args[..2], ["--dry-run", "--itemize-changes"], "the dry run never depends on another option");
        assert!(!args.iter().any(|a| a == "--info=progress2" || a == "--ignore-existing"), "{args:?}");
        assert!(args[..end].iter().any(|a| a.contains("-oBatchMode=yes")), "{args:?}");
        assert!(!args.iter().any(|a| a.starts_with("--delete") || a == "--remove-source-files"));
        assert_eq!(
            args[end..],
            command(&plan(Dir::Send, Tool::Rsync, Names::Replace), &["-F".into(), "/c fg".into()], true).1[end - 1..]
        );
        for (dir, tool, names) in [
            (Dir::Get, Tool::Rsync, Names::Replace),
            (Dir::Send, Tool::Rsync, Names::Keep(vec![])),
            (Dir::Send, Tool::Scp, Names::Replace),
        ] {
            let a = dry_command(&plan(dir, tool, names), &[]).1;
            assert_eq!(a[0], "--dry-run", "{a:?}");
            assert_eq!(a.iter().filter(|w| *w == "--dry-run").count(), 1, "{a:?}");
        }
        let mut odd = p.clone();
        odd.from = vec!["/data/--info=progress2".into()];
        assert!(dry_command(&odd, &[]).1.iter().any(|a| a.ends_with("--info=progress2")), "a path keeps its name");
        for (line, yes) in [
            ("<f.st...... run-12/in.lmp", true),
            (">f..t...... run-12/log.lammps", true),
            ("<fcs.p..... a b/c.txt", true),
            (">f.st.... old/rsync", true),
            ("<f+++++++++ run-12/new.dat", false),
            ("cd+++++++++ run-12/sub/", false),
            (".f...p..... run-12/mode-only", false),
            (".d..t...... run-12/", false),
            ("cL+++++++++ link -> x", false),
            ("<f", false),
            ("", false),
            ("sending incremental file list", false),
        ] {
            assert_eq!(replaced_line(line), yes, "{line:?}");
        }
    }

    #[test]
    fn a_counted_replace_says_how_many_files_y_overwrites() {
        let next = Next::Replace { have: vec!["run-12/".into()], of: 2 };
        let q = |c| question(&next, "pauli:~/runs", c).unwrap().0;
        assert_eq!(q(Count::Unasked), "1 of 2 exist in pauli:~/runs (run-12/)");
        assert_eq!(q(Count::Unknown), "1 of 2 exist in pauli:~/runs (run-12/)", "a failed count says nothing");
        assert_eq!(q(Count::Counting), "1 of 2 exist in pauli:~/runs, counting what y replaces (run-12/)");
        assert_eq!(q(Count::Files(0)), "1 of 2 exist in pauli:~/runs, no file in them differs (run-12/)");
        assert_eq!(q(Count::Files(1)), "1 of 2 exist in pauli:~/runs, y replaces 1 file (run-12/)");
        assert_eq!(q(Count::Files(14)), "1 of 2 exist in pauli:~/runs, y replaces 14 files (run-12/)");
    }

    #[test]
    fn questions_name_the_place_and_the_keys() {
        let p = plan(Dir::Send, Tool::Rsync, Names::Replace);
        let q = question(
            &Next::Replace { have: vec!["run-12/".into(), "a.txt".into(), "b".into(), "c".into()], of: 5 },
            &place(&p),
            Count::Unasked,
        );
        assert_eq!(q, Some(("4 of 5 exist in pauli:~/runs (run-12/, a.txt, b, …)".into(), REPLACE_KEYS)));
        assert_eq!(
            question(&Next::Create, "pauli:~/runs", Count::Unasked),
            Some(("pauli:~/runs does not exist".into(), CREATE_KEYS))
        );
        let long = format!("{}.dat", "x".repeat(60));
        let (q, _) = question(
            &Next::Replace { have: vec![long], of: 1 },
            &format!("pauli:/{}", "d/".repeat(40)),
            Count::Unasked,
        )
        .unwrap();
        assert!(q.chars().count() < 90, "long names and places are cut from the left: {q}");
        assert!(q.contains("(…xxxxxxx") && q.contains(".dat)"), "{q}");
        assert_eq!(question(&Next::Start, "x", Count::Unasked), None);
        let mut g = plan(Dir::Get, Tool::Scp, Names::Replace);
        g.to = "/home/kim/in/".into();
        assert_eq!(place(&g), "/home/kim/in");
        g.dir = Dir::Send;
        g.to = String::new();
        assert_eq!(place(&g), "pauli:~");
    }

    #[test]
    fn rsync_progress2_is_read_from_recorded_output() {
        let rec = "sending incremental file list\n\r          0   0%    0.00kB/s    0:00:00\r     32,768  12%   31.25MB/s    0:00:01\r    268,435,456 100%  250.00MB/s    0:00:01 (xfr#2, to-chk=0/3)\n";
        let mut r = Reader::new(Tool::Rsync);
        assert!(r.feed(&rec[..71]));
        assert_eq!(r.meter().pct, Some(0));
        assert!(r.feed(&rec[71..]));
        let m = r.meter();
        assert_eq!((m.done, m.pct), (268_435_456, Some(100)));
        assert_eq!(m.rate, Some(250 * 1024 * 1024));
        assert_eq!(r.tail(), ["sending incremental file list"]);
        assert_eq!(rsync_line("total size is 3  speedup is 1.00"), None);
        let mut h = Reader::new(Tool::Rsync);
        h.feed("\r              3 B     60%    0 B/s    0:00:00  \r          5 B    100%    2.00KB/s    0:00:00 (xfr#2, to-chk=0/3)\r");
        assert_eq!(
            (h.meter().done, h.meter().pct, h.meter().rate),
            (5, Some(100), Some(2048)),
            "rsync 3.5 writes units"
        );
        assert_eq!(rsync_line("1.23M  12%  3.00MB/s  0:00:01").map(|m| m.done), Some(1_289_748));
    }

    #[test]
    fn the_scp_meter_is_read_across_files() {
        let rec = "a.bin                                          0%    0     0.0KB/s   --:-- ETA\r\
                   a.bin                                         50%  512KB 512.0KB/s   00:01 ETA\r\
                   a.bin                                        100% 1024KB   1.0MB/s   00:01    \r\n\
                   b file.txt                                   100%   12     0.1KB/s   00:00    \r\n";
        let mut r = Reader::new(Tool::Scp);
        r.feed(rec);
        let m = r.meter();
        assert_eq!(m.file.as_deref(), Some("b file.txt"));
        assert_eq!(m.done, 1024 * 1024 + 12);
        assert_eq!(m.pct, Some(100));
        assert!(r.tail().is_empty(), "{:?}", r.tail());
        assert_eq!(
            scp_line("run.dat   45%  120MB  21.0MB/s   00:07 ETA"),
            Some(("run.dat".into(), 45, 120 << 20, Some(21 << 20)))
        );
        let mut w = Reader::new(Tool::Scp);
        w.feed("\u{1b}[?25l\u{1b}[1;1Hx.bin   7%  70MB  7.0MB/s   01:30 ETA\u{1b}[K\u{1b}]0;scp\u{7}");
        assert_eq!(w.meter().pct, Some(7), "ConPTY's sequences are separators");
    }

    #[test]
    fn files_of_the_same_name_one_after_the_other_are_all_counted() {
        let mut r = Reader::new(Tool::Scp);
        r.feed("OUTCAR   50%  500KB 500.0KB/s   00:01 ETA\rOUTCAR  100% 1000KB   1.0MB/s   00:01    \r\n");
        r.feed("OUTCAR   10%  100KB 100.0KB/s   00:09 ETA\r");
        assert_eq!(r.meter().done, 1100 * 1024, "a line after the end of a file starts the next file");
        r.feed("OUTCAR  100% 1000KB   1.0MB/s   00:01    \r\nOUTCAR  100%   20KB   1.0MB/s   00:00    \r\n");
        assert_eq!(r.meter().done, 2020 * 1024);
        let mut c = Reader::new(Tool::Scp);
        c.feed("\u{1b}[1;1HOUTCAR   90%  900KB  1.0MB/s   00:01 ETA\u{1b}[K");
        c.feed("\u{1b}[1;1HOUTCAR    5%   50KB  1.0MB/s   00:01 ETA\u{1b}[K");
        assert_eq!(c.meter().done, 950 * 1024, "without line ends, a smaller amount is the next file");
        let mut k = Reader::new(Tool::Scp);
        k.feed("Warning: Permanently added 'x' to the list of known hosts.\r\n");
        k.feed("a  50%  5KB  1.0KB/s  00:05 ETA\r");
        k.feed("note\r\na  60%  6KB  1.0KB/s  00:04 ETA\r");
        assert_eq!(k.meter().done, 6 * 1024, "a line between two meters of one file does not end it");
    }

    #[test]
    fn an_escape_split_between_two_reads_is_held_until_it_ends() {
        let mut r = Reader::new(Tool::Scp);
        r.feed("\u{1b}[1;1");
        r.feed("Hx.bin   7%  70MB  7.0MB/s   01:30 ETA\u{1b}]0;sc");
        r.feed("p\u{7}\r");
        assert_eq!(r.meter().file.as_deref(), Some("x.bin"));
        assert!(r.tail().is_empty(), "{:?}", r.tail());
        assert_eq!(escape_tail("ab\u{1b}"), 2);
        assert_eq!(escape_tail("ab\u{1b}[3"), 2);
        assert_eq!(escape_tail("ab\u{1b}[3m"), 6);
        assert_eq!(escape_tail("ab\u{1b}]0;t\u{7}"), 8);
        assert_eq!(escape_tail("ab\u{1b}]0;t\u{1b}"), 7, "the ST's ESC is held");
        assert_eq!(escape_tail("abc"), 3);
        let long = format!("\u{1b}]0;{}", "t".repeat(300));
        assert_eq!(escape_tail(&long), long.len(), "an escape that never ends is not held for ever");
        let mut f = Reader::new(Tool::Rsync);
        f.feed("1,000  10%  1.00MB/s  0:00:01\u{1b}[");
        assert!(f.finish(), "finish reads what was held");
    }

    #[test]
    fn the_failure_line_names_ssh_s_reason_or_the_tool_s_last_line() {
        let t = |l: &[&str]| l.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(
            failure(Some(255), &t(&["kim@127.0.0.1: Permission denied (publickey).", "scp: Connection closed"])),
            "the login was refused: kim@127.0.0.1: Permission denied (publickey)."
        );
        assert_eq!(
            failure(
                Some(23),
                &t(&[
                    "rsync: [sender] change_dir \"/x\" failed: No such file or directory (2)",
                    "rsync error: some files/attrs were not transferred (code 23)"
                ])
            ),
            "rsync: [sender] change_dir \"/x\" failed: No such file or directory (2)"
        );
        assert_eq!(failure(Some(1), &[]), "exit 1");
        assert_eq!(failure(None, &[]), "ended by a signal");
    }

    #[test]
    fn the_command_line_word_reads_its_arguments() {
        let a = |s: &str| s.split(' ').map(String::from).collect::<Vec<_>>();
        assert_eq!(
            parse_cli(&a("send pauli /a /b c d --tool rsync --keep")).unwrap(),
            Cli {
                dir: Dir::Send,
                host: "pauli".into(),
                from: vec!["/a".into(), "/b".into(), "c".into()],
                to: "d".into(),
                tool: Some(ToolSetting::Rsync),
                keep: true,
                replace: false,
                create: false,
                ask: false,
            }
        );
        assert!(parse_cli(&a("get dirac /x /in --ask")).unwrap().ask);
        let g = parse_cli(&a("get dirac /x /in --replace --create --tool=scp")).unwrap();
        assert_eq!(
            (g.dir, g.from.clone(), g.to.as_str(), g.tool, g.replace, g.create),
            (Dir::Get, vec!["/x".to_string()], "/in", Some(ToolSetting::Scp), true, true)
        );
        assert_eq!(parse_cli(&a("send pauli -- -odd /in")).unwrap().from, ["-odd"]);
        assert!(parse_cli(&a("send pauli /a")).is_err());
        assert!(parse_cli(&a("put pauli /a /b")).is_err());
        assert!(parse_cli(&a("send pauli /a /b --keep --replace")).is_err());
        assert!(parse_cli(&a("send pauli /a /b --tool ftp")).is_err());
        assert!(parse_cli(&a("send pauli /a /b --delete")).unwrap_err().starts_with("unknown option --delete"));
        assert!(parse_cli(&a("send -oProxyCommand=x /a /b")).is_err());
    }

    #[test]
    fn try_in_a_tab_runs_the_command_line_word_that_checks_again_and_asks() {
        let mut p = plan(Dir::Get, Tool::Rsync, Names::Replace);
        p.from = vec!["-odd".into(), "~/a b".into()];
        p.to = "/home/kim/in".into();
        let w = cli_words(&p, Some(ToolSetting::Rsync), &["--replace"]);
        assert_eq!(
            w,
            [
                "transfer",
                "get",
                "--ask",
                "--tool",
                "rsync",
                "--replace",
                "--",
                "pauli",
                "-odd",
                "~/a b",
                "/home/kim/in"
            ]
        );
        let c = parse_cli(&w[1..]).unwrap();
        assert_eq!(
            (c.dir, c.host.as_str(), c.from.clone(), c.to.as_str()),
            (Dir::Get, "pauli", p.from.clone(), "/home/kim/in")
        );
        assert!(c.ask && c.replace && !c.keep && c.tool == Some(ToolSetting::Rsync));
        let w = cli_words(&p, None, &[]);
        assert_eq!(w[..4], ["transfer", "get", "--ask", "--"]);
    }

    #[test]
    fn the_device_list_keeps_who_logs_in_and_counts_a_device_once() {
        let v = |s: &[&str]| s.iter().map(|x| x.to_string()).collect::<Vec<_>>();
        assert_eq!(tab_destination("ssh", &v(&["root@box"])).as_deref(), Some("root@box"));
        assert_eq!(
            tab_destination("/usr/bin/ssh", &v(&["-t", "-L", "8080:x:80", "kim@box", "ls"])).as_deref(),
            Some("kim@box")
        );
        assert_eq!(tab_destination("ssh", &v(&["-p", "2222", "box"])), None, "a port of its own: not this device");
        assert_eq!(tab_destination("ssh", &v(&["-l", "alice", "box"])), None);
        assert_eq!(tab_destination("ssh", &v(&["-oUser=alice", "box"])), None);
        assert_eq!(tab_destination("ssh", &v(&["-Jjump", "box"])), None);
        assert_eq!(tab_destination("ssh", &v(&["-A", "--", "box"])).as_deref(), Some("box"));
        assert_eq!(tab_destination("zsh", &v(&[])), None);
        assert_eq!(
            devices(v(&["pauli", "dirac", "kim@pauli", "Dirac", "root@pauli", "box", "-oProxyCommand=x", "a b"])),
            ["kim@pauli", "dirac", "box"]
        );
    }

    #[test]
    fn paths_words_names_and_sizes() {
        assert_eq!(words("~/a \"b c\" 'd\"e' f").unwrap(), ["~/a", "b c", "d\"e", "f"]);
        assert!(words("\"open").is_err());
        assert_eq!(words("  ").unwrap(), Vec::<String>::new());
        assert_eq!(join_words(&["~/a".into(), "b c".into(), "d\"e".into()]), "~/a \"b c\" 'd\"e'");
        assert_eq!(words(&join_words(&["C:\\x y\\z".into()])).unwrap(), ["C:\\x y\\z"]);
        assert_eq!(name_of("/data/run-12/"), "run-12");
        assert_eq!(name_of("C:\\Users\\kim\\a.txt"), "a.txt");
        assert_eq!(name_of("notes"), "notes");
        assert_eq!(name_of("/"), "/");
        assert_eq!(parent_text("~/data/run-12/").as_deref(), Some("~/data/"));
        assert_eq!(parent_text("C:\\x\\y.txt").as_deref(), Some("C:\\x\\"));
        assert_eq!(parent_text("notes.md"), None);
        assert_eq!(local("~/x", Some(Path::new("/h"))), Path::new("/h/x"));
        assert_eq!(local("~", Some(Path::new("/h"))), Path::new("/h"));
        assert_eq!(local("/abs", Some(Path::new("/h"))), Path::new("/abs"));
        assert_eq!(size(512), "512 B");
        assert_eq!(size(12 * 1024 + 100), "12 KB");
        assert_eq!(size(1536 * 1024), "1.5 MB");
        assert_eq!(size(266 << 20), "266 MB");
        assert_eq!(elapsed(7), "0:07");
        assert_eq!(elapsed(3725), "1:02:05");
        assert_eq!(line("scp", &["-r".into(), "a b".into()]), "scp -r 'a b'");
        assert_eq!(strip_escapes("a\u{1b}[2Kb"), "a\rb");
    }
}
