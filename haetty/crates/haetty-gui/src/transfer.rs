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
    "usage: haetty transfer send|get HOST FROM... TO [--tool auto|rsync|scp] [--keep | --replace] [--create]";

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
}

pub fn parse_cli(args: &[String]) -> Result<Cli, String> {
    let dir = match args.first().map(String::as_str) {
        Some("send") => Dir::Send,
        Some("get") => Dir::Get,
        _ => return Err(USAGE.into()),
    };
    let (mut words, mut tool, mut keep, mut replace, mut create) = (vec![], None, false, false, false);
    let mut it = args[1..].iter();
    let mut plain = false;
    while let Some(a) = it.next() {
        match a.as_str() {
            _ if plain => words.push(a.clone()),
            "--" => plain = true,
            "--keep" => keep = true,
            "--replace" => replace = true,
            "--create" => create = true,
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
    Ok(Cli { dir, host, from: words, to, tool, keep, replace, create })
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
    plan.from.iter().filter(|f| !kept.contains(&name_of(f))).map(|f| trimmed(f).to_string()).collect()
}

fn rsync_word(a: &str) -> String {
    let plain = !a.is_empty() && !a.chars().any(|c| c.is_whitespace() || matches!(c, '\'' | '"' | '\\'));
    if plain {
        a.to_string()
    } else if !a.contains('\'') {
        format!("'{a}'")
    } else {
        format!("\"{}\"", a.replace('\\', "\\\\").replace('"', "\\\""))
    }
}

pub fn command(plan: &Plan, config: &[String], batch: bool) -> (String, Vec<String>) {
    let srcs = sources(plan);
    let remote = |p: &str| format!("{}:{p}", plan.host);
    let (from, to): (Vec<String>, String) = match plan.dir {
        Dir::Send => (srcs, remote(&into_dir(&plan.to))),
        Dir::Get => (srcs.iter().map(|s| remote(s)).collect(), into_dir(&plan.to)),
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

pub fn send_next(answer: &Answer, from: &[String]) -> Next {
    let names: Vec<String> = from.iter().map(|f| name_of(f)).collect();
    let have = answer.have.iter().filter_map(|&i| names.get(i).cloned()).collect();
    next(answer.dir, have, names.len(), vec![])
}

pub fn get_next(answer: &Answer, from: &[String], dest: &Path) -> Next {
    let missing = (0..from.len()).filter(|i| !answer.have.contains(i)).map(|i| from[i].clone()).collect();
    let names: Vec<String> = from.iter().map(|f| name_of(f)).collect();
    let have = names.iter().filter(|n| std::fs::symlink_metadata(dest.join(n)).is_ok()).cloned().collect();
    next(dest.is_dir(), have, names.len(), missing)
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

pub fn question(next: &Next, place: &str) -> Option<String> {
    match next {
        Next::Replace { have, of } => {
            let mut list: Vec<String> = have.iter().take(3).cloned().collect();
            if have.len() > 3 {
                list.push("…".into());
            }
            Some(format!(
                "{} of {of} exist in {place} ({}) · y: replace them · n: keep them, copy the rest · Esc: back",
                have.len(),
                list.join(", ")
            ))
        }
        Next::Create => Some(format!("{place} does not exist · y: create it · Esc: back")),
        _ => None,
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
    pending: String,
    meter: Meter,
    files_done: u64,
    current: Option<(String, u64)>,
    tail: Vec<String>,
}

const TAIL: usize = 20;

impl Reader {
    pub fn new(tool: Tool) -> Reader {
        Reader { tool, pending: String::new(), meter: Meter::default(), files_done: 0, current: None, tail: vec![] }
    }

    pub fn feed(&mut self, text: &str) -> bool {
        self.pending.push_str(&strip_escapes(text));
        let mut changed = false;
        while let Some(at) = self.pending.find(['\r', '\n']) {
            let seg: String = self.pending[..at].to_string();
            self.pending.drain(..=at);
            changed |= self.segment(&seg);
        }
        if self.pending.len() > 4096 {
            let seg = std::mem::take(&mut self.pending);
            changed |= self.segment(&seg);
        }
        changed
    }

    pub fn finish(&mut self) -> bool {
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
                    if let Some((_, n)) = self.current.as_ref().filter(|(f, _)| *f != file) {
                        self.files_done += n;
                    }
                    self.current = Some((file.clone(), size));
                    self.meter =
                        Meter { done: self.files_done + size, pct: Some(pct), rate, file: Some(name_of(&file)) };
                    return true;
                }
            }
        }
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
        }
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
        assert_eq!(rsync_word("it's here"), "\"it's here\"");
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
    fn questions_name_the_place_and_the_keys() {
        let p = plan(Dir::Send, Tool::Rsync, Names::Replace);
        let q = question(
            &Next::Replace { have: vec!["run-12".into(), "a.txt".into(), "b".into(), "c".into()], of: 5 },
            &place(&p),
        );
        assert_eq!(
            q.as_deref(),
            Some("4 of 5 exist in pauli:~/runs (run-12, a.txt, b, …) · y: replace them · n: keep them, copy the rest · Esc: back")
        );
        assert_eq!(
            question(&Next::Create, "pauli:~/runs").as_deref(),
            Some("pauli:~/runs does not exist · y: create it · Esc: back")
        );
        assert_eq!(question(&Next::Start, "x"), None);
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
            }
        );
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
