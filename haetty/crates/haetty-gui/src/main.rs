#![cfg_attr(all(windows, not(debug_assertions), not(test)), windows_subsystem = "windows")]

mod agentview;
mod app;
mod asks;
mod balloon;
mod bashdiff;
mod bridges;
mod chrome;
mod cli;
mod clipboard;
mod config;
mod config_edit;
mod connview;
mod convos;
mod coord;
mod damage;
mod deskinput;
mod deskview;
mod devices;
mod devicestore;
mod diffview;
mod dispatch;
mod dispatchrun;
mod dispatchstate;
mod emoji;
mod fgproc;
#[cfg(any(windows, test))]
mod fgwalk;
#[cfg(windows)]
mod fgwin;
mod fleetcli;
mod fleetview;
mod font;
mod forward;
mod geom;
mod gitconflict;
mod gitgraph;
mod githubs;
mod gitops;
mod gitpatch;
mod gitremote;
mod gitrepos;
mod gitscreen;
mod gitstrip;
mod gitview;
mod help;
mod hostrun;
mod hosts;
mod hostview;
mod icon;
mod inline_diff;
mod input;
mod install;
mod keychain;
mod keymap;
mod keysplit;
#[cfg(test)]
mod layoutlook;
mod lessoncli;
mod lessonview;
mod links;
mod mcp;
mod mcptask;
mod mergecli;
mod migrate;
mod mouse_route;
mod msgcli;
mod newtab;
mod orchcli;
mod orchrun;
mod outer_layout;
mod paneldraw;
mod panelprog;
mod paneltail;
mod paneltext;
mod panelview;
mod panes;
mod procview;
mod profiles;
mod programcolour;
mod ps;
#[cfg(test)]
mod reftest;
mod relay;
mod remote;
mod remote_install;
mod remote_install_win;
mod render;
mod run;
mod selection;
mod sessionview;
mod settings;
mod shells;
mod shells_windows;
mod sidebar;
mod sudo;
mod sudocli;
mod syntax;
mod tabnames;
mod tabsets;
mod tabwidth;
mod tailnet;
mod tailnet_setup;
mod tailnetcli;
#[cfg(windows)]
mod taskbar;
mod tasks;
mod titlebar;
mod tokens;
mod transfer;
mod transferrun;
mod transferstore;
mod transferview;
mod tsfind;
mod tsway;
mod ui;
mod updatecli;
mod updater;
mod wait;
mod winplace;
mod workflowgraph;

use std::io::Write;
use std::sync::Mutex;

use haetty_core::CommandSpec;
use winit::event_loop::{ControlFlow, EventLoop};

#[derive(Clone, Debug)]
pub struct Options {
    pub cols: u16,
    pub rows: u16,
    pub size_given: bool,
    pub command: CommandSpec,
    pub explicit_program: bool,
    pub program_after_dashes: bool,
    pub from_terminal: bool,
    pub first_hint: Option<String>,
    pub default_note: Option<String>,
    pub config: config::Config,
    pub theme: haetty_core::theme::Theme,
    pub settings: Vec<(String, String)>,
    pub keymap: keymap::Keymap,
    pub watch_start: bool,
    pub ssh: Option<(String, bool)>,
}

fn default_shell() -> (CommandSpec, Option<String>) {
    let (shell, note) = newtab::this_platform_default();
    (CommandSpec::new(shell.program).args(shell.args), note)
}

pub const SUBCOMMANDS: &[&str] = &[
    "gui",
    "daemon",
    "hook",
    "program-hook",
    "statusline",
    "run",
    "headless",
    "install-desktop",
    "status",
    "events",
    "log",
    "screen",
    "agents",
    "tokens",
    "wait",
    "completions",
    "help",
    "version",
    "update",
    "install-layout",
    "release-manifest",
    "workers",
    "task",
    "send",
    "ask",
    "handoff",
    "merge",
    "lesson",
    "sessions",
    "ps",
    "fleet",
    "hosts",
    "mcp",
    "ssh",
    "bridge",
    "remote",
    "transfer",
    "orch",
    "sudo",
];
pub const IMPLEMENTED: &[&str] = &[
    "gui",
    "daemon",
    "status",
    "install-desktop",
    "hook",
    "program-hook",
    "statusline",
    "events",
    "screen",
    "agents",
    "tokens",
    "run",
    "log",
    "wait",
    "completions",
    "help",
    "version",
    "update",
    "install-layout",
    "release-manifest",
    "workers",
    "task",
    "send",
    "ask",
    "handoff",
    "merge",
    "lesson",
    "sessions",
    "ps",
    "fleet",
    "hosts",
    "mcp",
    "ssh",
    "bridge",
    "remote",
    "transfer",
    "orch",
    "sudo",
];

#[derive(Debug)]
pub enum Command {
    Gui(Box<Options>),
    Bridge { observe: bool },
    RemoteCheck { host: String },
    RemoteInstall { host: String, activate: bool },
    RemoteTailnetSetup { uninstall: bool },
    Tailnet(Vec<String>),
    SshList { json: bool },
    Daemon,
    Status { json: bool },
    Agents { json: bool, tab: Option<String> },
    Screen { id: String },
    InstallDesktop,
    Events { follow: bool, json: bool, since: u64 },
    Observe { id: String, json: bool },
    Wait { cond: wait::Cond, timeout: u64 },
    Run { summary_lines: usize, argv: Vec<String> },
    Log { file: Option<std::path::PathBuf>, grep: Option<String>, lines: Option<(usize, usize)>, tail: Option<usize> },
    Tokens { top: usize, paths: Vec<std::path::PathBuf> },
    Completions { shell: String },
    UpdateCheck { json: bool },
    InstallLayout(Vec<String>),
    ReleaseManifest(Vec<String>),
    Workers { json: bool },
    TaskNew(Box<coord::NewTask>),
    Send(msgcli::Send),
    Ask(msgcli::Ask),
    Handoff(msgcli::Handoff),
    Merge(String),
    Lesson(Vec<String>),
    Sessions { json: bool },
    Ps { json: bool, session: Option<String> },
    Fleet { json: bool, own: bool },
    Hosts(Vec<String>),
    Mcp(Option<String>),
    McpAdmin(mcp::Admin),
    Transfer(transfer::Cli),
    Orch(Box<orchcli::Cmd>),
    Sudo(sudocli::Sudo),
}

fn parse_command(args: Vec<String>) -> Result<Command, String> {
    if let (Some(sub), Some(h)) = (args.first(), args.get(1)) {
        if (h == "--help" || h == "-h") && IMPLEMENTED.contains(&sub.as_str()) {
            return Err(help::sub_help(sub).unwrap_or_else(help::main_help));
        }
    }
    match args.first().map(String::as_str) {
        Some("daemon") => match args.len() {
            1 => Ok(Command::Daemon),
            _ => Err("usage: haetty daemon".into()),
        },
        Some("status") => match &args[1..] {
            [] => Ok(Command::Status { json: false }),
            [j] if j == "--json" => Ok(Command::Status { json: true }),
            [s, id] if s == "--screen" => Ok(Command::Screen { id: id.clone() }),
            _ => Err("usage: haetty status [--json | --screen ID]".into()),
        },
        Some("events") => {
            let (mut follow, mut json, mut since) = (false, false, 0);
            let mut it = args[1..].iter();
            while let Some(a) = it.next() {
                match a.as_str() {
                    "--follow" | "-f" => follow = true,
                    "--json" => json = true,
                    "--since" => {
                        since = it.next().and_then(|v| v.parse().ok()).ok_or("--since needs a number (a seq)")?;
                    }
                    _ => return Err("usage: haetty events [--follow] [--json] [--since CURSOR]".into()),
                }
            }
            Ok(Command::Events { follow, json, since })
        }
        Some("agents") => {
            let mut json = false;
            let mut tab = None;
            for a in &args[1..] {
                match a.as_str() {
                    "--json" => json = true,
                    t if !t.starts_with('-') && tab.is_none() => tab = Some(t.to_string()),
                    _ => return Err("usage: haetty agents [--json] [SESSION]".into()),
                }
            }
            Ok(Command::Agents { json, tab })
        }
        Some("screen") => match &args[1..] {
            [id] if !id.starts_with('-') => Ok(Command::Observe { id: id.clone(), json: false }),
            [j, id] | [id, j] if j == "--json" && !id.starts_with('-') => {
                Ok(Command::Observe { id: id.clone(), json: true })
            }
            _ => Err("usage: haetty screen [--json] SESSION".into()),
        },
        Some("wait") => {
            let mut timeout = 600u64;
            let mut rest: Vec<String> = Vec::new();
            let mut it = args[1..].iter();
            while let Some(a) = it.next() {
                if a.as_str() == "--timeout" {
                    timeout = it
                        .next()
                        .and_then(|v| v.parse::<u64>().ok())
                        .ok_or("error: usage: --timeout needs a number of seconds")?;
                } else {
                    rest.push(a.clone());
                }
            }
            Ok(Command::Wait { cond: wait::parse(&rest)?, timeout })
        }
        Some("run") => {
            let mut summary = run::DEFAULT_SUMMARY_LINES;
            let mut i = 1;
            while i < args.len() && args[i] != "--" {
                match args[i].as_str() {
                    "--summary-lines" => {
                        summary = args
                            .get(i + 1)
                            .and_then(|v| v.parse::<usize>().ok())
                            .ok_or("--summary-lines needs a number")?;
                        i += 2;
                    }
                    _ => return Err(format!("error: {}", run::RUN_USAGE)),
                }
            }
            if args.get(i).map(String::as_str) != Some("--") || i + 1 >= args.len() {
                return Err(format!("error: {}", run::RUN_USAGE));
            }
            Ok(Command::Run { summary_lines: summary, argv: args[i + 1..].to_vec() })
        }
        Some("log") => {
            let (mut file, mut grep, mut lines, mut tail) = (None, None, None, None);
            let mut it = args[1..].iter();
            while let Some(a) = it.next() {
                match a.as_str() {
                    "--grep" => grep = Some(it.next().ok_or("--grep needs text")?.clone()),
                    "--lines" => {
                        let v = it.next().ok_or("--lines needs A:B")?;
                        let (x, y) = v.split_once(':').ok_or("--lines needs A:B")?;
                        let x: usize = x.parse().map_err(|_| "--lines needs A:B")?;
                        let y: usize = y.parse().map_err(|_| "--lines needs A:B")?;
                        lines = Some((x, y));
                    }
                    "--tail" => {
                        tail = Some(it.next().and_then(|v| v.parse::<usize>().ok()).ok_or("--tail needs a number")?);
                    }
                    p if !p.starts_with('-') && file.is_none() => file = Some(std::path::PathBuf::from(p)),
                    _ => return Err(format!("error: {}", run::LOG_USAGE)),
                }
            }
            Ok(Command::Log { file, grep, lines, tail })
        }
        Some("tokens") => {
            let mut top = 10usize;
            let mut paths = Vec::new();
            let mut it = args[1..].iter();
            while let Some(a) = it.next() {
                match a.as_str() {
                    "--top" => {
                        top = it.next().and_then(|v| v.parse().ok()).ok_or("--top needs a number")?;
                    }
                    p if !p.starts_with('-') => paths.push(std::path::PathBuf::from(p)),
                    _ => return Err("usage: haetty tokens [--top N] [PATH...]".into()),
                }
            }
            Ok(Command::Tokens { top, paths })
        }
        Some("completions") => match &args[1..] {
            [sh] if help::SHELLS.contains(&sh.as_str()) => Ok(Command::Completions { shell: sh.clone() }),
            _ => Err(format!("usage: haetty completions {}", help::SHELLS.join("|"))),
        },
        Some("update") => match &args[1..] {
            [c] if c == "--check" => Ok(Command::UpdateCheck { json: false }),
            [c, j] if c == "--check" && j == "--json" => Ok(Command::UpdateCheck { json: true }),
            _ => Err(
                "update: only `haetty update --check [--json]`; an update is installed only from the settings panel"
                    .into(),
            ),
        },
        Some("workers") => match &args[1..] {
            [] => Ok(Command::Workers { json: false }),
            [j] if j == "--json" => Ok(Command::Workers { json: true }),
            _ => Err("usage: haetty workers [--json]".into()),
        },
        Some("sessions") => match &args[1..] {
            [] => Ok(Command::Sessions { json: false }),
            [j] if j == "--json" => Ok(Command::Sessions { json: true }),
            _ => Err("usage: haetty sessions [--json]".into()),
        },
        Some("ps") => {
            let mut json = false;
            let mut session = None;
            for a in &args[1..] {
                match a.as_str() {
                    "--json" if !json => json = true,
                    s if !s.starts_with('-') && session.is_none() => session = Some(s.to_string()),
                    _ => return Err("usage: haetty ps [--json] [SESSION]".into()),
                }
            }
            Ok(Command::Ps { json, session })
        }
        Some("fleet") => match &args[1..] {
            [] => Ok(Command::Fleet { json: false, own: false }),
            [j] if j == "--json" => Ok(Command::Fleet { json: true, own: false }),
            [s] if s == "--self" => Ok(Command::Fleet { json: false, own: true }),
            [a, b] if (a == "--json" && b == "--self") || (a == "--self" && b == "--json") => {
                Ok(Command::Fleet { json: true, own: true })
            }
            _ => Err("usage: haetty fleet [--json] [--self]".into()),
        },
        Some("hosts") => match &args[1..] {
            [] => Ok(Command::Hosts(vec![])),
            [f, h] if f == "--dispatch-again" && !h.starts_with('-') => Ok(Command::Hosts(args[1..].to_vec())),
            _ => Err("usage: haetty hosts [--dispatch-again HOST]".into()),
        },
        Some("ssh") => match &args[1..] {
            [l] if l == "--list" => Ok(Command::SshList { json: false }),
            [l, j] if l == "--list" && j == "--json" => Ok(Command::SshList { json: true }),
            [h] if !h.starts_with('-') => ssh_window(h, false),
            [c, h] if c == "--claude" && !h.starts_with('-') => ssh_window(h, true),
            _ => Err("usage: haetty ssh [--claude] HOST | haetty ssh --list [--json]".into()),
        },
        Some("bridge") => match &args[1..] {
            [] => Ok(Command::Bridge { observe: false }),
            [o] if o == "--observe" => Ok(Command::Bridge { observe: true }),
            _ => Err("usage: haetty bridge [--observe]".into()),
        },
        Some("remote") => match &args[1..] {
            [c, h] if c == "check" && !h.starts_with('-') => Ok(Command::RemoteCheck { host: h.clone() }),
            [c, h] if c == "install" && !h.starts_with('-') => {
                Ok(Command::RemoteInstall { host: h.clone(), activate: false })
            }
            [c, h, a] if c == "install" && !h.starts_with('-') && a == "--activate" => {
                Ok(Command::RemoteInstall { host: h.clone(), activate: true })
            }
            [c, a, h] if c == "install" && a == "--activate" && !h.starts_with('-') => {
                Ok(Command::RemoteInstall { host: h.clone(), activate: true })
            }
            [c] if c == "tailnet-setup" => Ok(Command::RemoteTailnetSetup { uninstall: false }),
            [c, u] if c == "tailnet-setup" && u == "--uninstall" => Ok(Command::RemoteTailnetSetup { uninstall: true }),
            _ => Err("usage: haetty remote check HOST | haetty remote install HOST [--activate] | haetty remote tailnet-setup [--uninstall]"
                .into()),
        },
        Some("transfer") => transfer::parse_cli(&args[1..]).map(Command::Transfer),
        Some("mcp") if args.len() == 1 => Ok(Command::Mcp(None)),
        Some("mcp") if args.len() == 3 && args[1] == "--tasks" && mcptask::name_ok(&args[2]) => {
            Ok(Command::Mcp(Some(args[2].clone())))
        }
        Some("mcp") => mcp::parse_admin(&args[1..]).map(Command::McpAdmin),
        Some("task") => coord::parse_task(&args[1..]).map(|n| Command::TaskNew(Box::new(n))),
        Some("orch") => orchcli::parse(&args[1..]).map(|c| Command::Orch(Box::new(c))),
        Some("send") => msgcli::parse_send(&args[1..]).map(Command::Send),
        Some("ask") => msgcli::parse_ask(&args[1..]).map(Command::Ask),
        Some("handoff") => msgcli::parse_handoff(&args[1..]).map(Command::Handoff),
        Some("merge") => mergecli::parse_merge(&args[1..]).map(Command::Merge),
        Some("tailnet") => tailnetcli::parse(&args[1..]).map(|_| Command::Tailnet(args[1..].to_vec())),
        Some("sudo") => sudocli::parse(&args[1..]).map(Command::Sudo),
        Some("lesson") if args.len() > 1 => Ok(Command::Lesson(args[1..].to_vec())),
        Some("lesson") => Err(lessoncli::LESSON_USAGE.into()),
        Some("install-layout") => Ok(Command::InstallLayout(args[1..].to_vec())),
        Some("release-manifest") => Ok(Command::ReleaseManifest(args[1..].to_vec())),
        Some("install-desktop") => match args.len() {
            1 => Ok(Command::InstallDesktop),
            _ => Err("usage: haetty install-desktop".into()),
        },
        Some("help") => match &args[1..] {
            [] => Err(help::main_help()),
            [sub] => Err(help::sub_help(sub)
                .unwrap_or_else(|| format!("haetty help: '{sub}' is no subcommand (haetty help lists them)"))),
            _ => Err("usage: haetty help [SUBCOMMAND]".into()),
        },
        Some("version") => match args.len() {
            1 => Err(version_line()),
            _ => Err("usage: haetty version".into()),
        },
        Some("gui") => parse_args(args.into_iter().skip(1)).map(|o| Command::Gui(Box::new(o))),
        _ => parse_args(args).map(|o| Command::Gui(Box::new(o))),
    }
}

fn edits(a: &str, b: &str) -> usize {
    let b: Vec<char> = b.chars().collect();
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, ca) in a.chars().enumerate() {
        let mut left = i + 1;
        let mut diagonal = i;
        for (j, cb) in b.iter().enumerate() {
            let here = (diagonal + usize::from(ca != *cb)).min(left + 1).min(row[j + 1] + 1);
            diagonal = row[j + 1];
            row[j + 1] = here;
            left = here;
        }
        row[0] = i + 1;
    }
    row[b.len()]
}

pub fn nearest_subcommand(word: &str) -> Option<&'static str> {
    let word = word.to_ascii_lowercase();
    let far = if word.chars().count() <= 4 { 1 } else { 2 };
    IMPLEMENTED.iter().map(|s| (edits(&word, s), *s)).filter(|(d, _)| *d <= far).min_by_key(|(d, _)| *d).map(|(_, s)| s)
}

pub fn not_a_program(o: &Options, missing: impl Fn(&str) -> bool) -> Option<String> {
    if !o.explicit_program || o.ssh.is_some() {
        return None;
    }
    let word = o.command.program.to_string_lossy().into_owned();
    if !missing(&word) {
        return None;
    }
    if o.program_after_dashes || std::path::Path::new(&word).components().count() > 1 {
        return Some(format!("haetty: no program named '{word}' was found"));
    }
    let near = nearest_subcommand(&word).map(|s| format!("; did you mean 'haetty {s}'?")).unwrap_or_default();
    Some(format!(
        "haetty: '{word}' is no haetty subcommand and no program of that name was found{near}\n\
         (haetty help lists the subcommands; to run a program: haetty -- NAME)"
    ))
}

fn ssh_window(host: &str, claude: bool) -> Result<Command, String> {
    let mut o = parse_args(Vec::<String>::new())?;
    o.ssh = Some((host.to_string(), claude));
    o.explicit_program = true;
    o.default_note = None;
    Ok(Command::Gui(Box::new(o)))
}

fn parse_args(args: impl IntoIterator<Item = String>) -> Result<Options, String> {
    let (command, default_note) = default_shell();
    let mut o = Options {
        cols: 120,
        rows: 36,
        size_given: false,
        command,
        default_note,
        explicit_program: false,
        program_after_dashes: false,
        from_terminal: false,
        first_hint: None,
        config: config::Config::default(),
        theme: haetty_core::theme::Theme::default(),
        settings: vec![],
        keymap: keymap::Keymap::default(),
        watch_start: false,
        ssh: None,
    };
    let mut it = args.into_iter();
    let mut program: Vec<String> = vec![];
    while let Some(a) = it.next() {
        let mut val = |name: &str| it.next().ok_or(format!("{name} needs a value"));
        match a.as_str() {
            "--font" => {
                let v = val("--font")?;
                o.config.set("font-family", &v)?;
                o.settings.push(("font-family".into(), v));
            }
            "--cols" => {
                o.cols = val("--cols")?.parse().map_err(|_| "bad --cols")?;
                o.size_given = true;
            }
            "--rows" => {
                o.rows = val("--rows")?.parse().map_err(|_| "bad --rows")?;
                o.size_given = true;
            }
            "-h" | "--help" => return Err(help::main_help()),
            "--version" | "-V" => return Err(version_line()),
            "--" => {
                program.extend(it.by_ref());
                o.program_after_dashes = true;
                break;
            }
            s if s.starts_with("--") => {
                let (key, inline) = match s[2..].split_once('=') {
                    Some((k, v)) => (k, Some(v.to_owned())),
                    None => (&s[2..], None),
                };
                if !config::is_cli_key(key) {
                    return Err(format!("unknown option {s} (haetty --help lists them)"));
                }
                let value = match inline {
                    Some(v) => v,
                    None => it.next().ok_or(format!("--{key} needs a value"))?,
                };
                o.config.set(key, &value)?;
                o.settings.push((key.to_owned(), value));
            }
            s if IMPLEMENTED.contains(&s) => {
                return Err(format!(
                    "haetty: '{s}' is a subcommand and must come first (haetty {s} ...); \
                     to run a program named {s}, use: haetty -- {s}"
                ));
            }
            s if SUBCOMMANDS.contains(&s) => {
                return Err(format!(
                    "haetty: '{s}' is a subcommand that is not implemented yet; \
                     to run a program named {s}, use: haetty -- {s}"
                ));
            }
            s if s.len() > 1 && s.starts_with('-') => {
                return Err(format!(
                    "unknown option {s} (haetty --help lists them); to run a program named {s}, use: haetty -- {s}"
                ));
            }
            _ => {
                program.push(a);
                program.extend(it.by_ref());
                break;
            }
        }
    }
    if let Some((prog, rest)) = program.split_first() {
        o.command = CommandSpec::new(prog).args(rest);
        o.explicit_program = true;
        o.default_note = None;
    }
    o.cols = o.cols.max(2);
    o.rows = o.rows.max(1);
    Ok(o)
}

fn load_config_file(o: &mut Options) {
    let path = haetty_proto::paths::config_dir().join("config");
    let Ok(text) = std::fs::read_to_string(&path) else { return };
    let mut c = config::Config::default();
    for bad in c.apply_file(&text, &mut o.keymap) {
        log::warn!("{}: {bad} (ignored)", path.display());
    }
    for (k, v) in &o.settings {
        let _ = c.set(k, v);
    }
    log::info!("config: {}", path.display());
    o.config = c;
}

pub fn version_line() -> String {
    let inst = haetty_proto::product::instance();
    format!(
        "haetty {} (commit {}, built {}, protocol {}, instance {})",
        env!("HAETTY_BUILD_VERSION"),
        env!("HAETTY_BUILD_COMMIT"),
        env!("HAETTY_BUILD_DATE"),
        haetty_proto::wire::VERSION,
        if inst.is_empty() { "stable" } else { inst.as_str() }
    )
}

pub fn text_width(c: char) -> usize {
    unicode_width::UnicodeWidthChar::width(c).unwrap_or(0)
}

struct Logger {
    level: log::LevelFilter,
    file: Option<Mutex<std::fs::File>>,
}

impl log::Log for Logger {
    fn enabled(&self, m: &log::Metadata) -> bool {
        m.level() <= self.level && (m.target().starts_with("haetty") || m.level() <= log::Level::Warn)
    }
    fn log(&self, r: &log::Record) {
        if !self.enabled(r.metadata()) {
            return;
        }
        let line = format!("[{}] {}: {}\n", r.level(), r.target(), r.args());
        match &self.file {
            Some(f) => {
                let _ = f.lock().map(|mut f| f.write_all(line.as_bytes()));
            }
            None => {
                let _ = std::io::stderr().write_all(line.as_bytes());
            }
        }
    }
    fn flush(&self) {}
}

fn init_log(default_file: Option<std::path::PathBuf>) {
    let level = match haetty_proto::product::env("LOG").unwrap_or_default().as_str() {
        "error" => log::LevelFilter::Error,
        "info" => log::LevelFilter::Info,
        "debug" => log::LevelFilter::Debug,
        "trace" => log::LevelFilter::Trace,
        "off" => log::LevelFilter::Off,
        _ => log::LevelFilter::Warn,
    };
    let file = haetty_proto::product::env_os("LOG_FILE")
        .map(std::path::PathBuf::from)
        .or(default_file)
        .and_then(|p| std::fs::OpenOptions::new().create(true).append(true).open(p).ok())
        .map(Mutex::new);
    let logger = Box::leak(Box::new(Logger { level, file }));
    if log::set_logger(logger).is_ok() {
        log::set_max_level(level);
    }
}

pub fn fatal(msg: &str) -> ! {
    log::error!("{msg}");
    updater::start_failed();
    #[cfg(windows)]
    {
        if !std_handle_valid(true) {
            message_box(msg);
        }
    }
    #[cfg(not(windows))]
    {
        eprintln!("haetty: {msg}");
    }
    std::process::exit(1);
}

fn exit_with(msg: &str, code: i32) -> ! {
    #[cfg(windows)]
    {
        if !windows_console(code != 0) {
            if !std_handle_valid(code != 0) {
                if remote_install::SSH_COULD_NOT_ASK.load(std::sync::atomic::Ordering::Relaxed) {
                    log::warn!("an ssh that could not ask ended this command (exit {code})");
                } else if no_one_can_see(window_station_flags()) {
                    log::warn!("this command ended where no one can see a message box (exit {code})");
                } else {
                    message_box(msg);
                }
            }
            std::process::exit(code);
        }
    }
    use std::io::Write as _;
    let _ = if code == 0 { writeln!(std::io::stdout(), "{msg}") } else { writeln!(std::io::stderr(), "{msg}") };
    std::process::exit(code);
}

#[cfg(windows)]
fn windows_console(stderr: bool) -> bool {
    if !output_lost(stderr) {
        return true;
    }
    let attached = attach_parent_console();
    if attached && output_lost(stderr) {
        reopen_console_output();
    }
    attached && !output_lost(stderr)
}

#[cfg(windows)]
fn attach_parent_console() -> bool {
    attach_parent(false)
}

#[cfg(windows)]
pub(crate) fn attach_parent_console_for_a_child() {
    attach_parent(true);
}

#[cfg(windows)]
fn attach_parent(every_stream: bool) -> bool {
    #[link(name = "kernel32")]
    extern "system" {
        fn AttachConsole(pid: u32) -> i32;
        fn GetStdHandle(which: u32) -> *mut core::ffi::c_void;
        fn SetStdHandle(which: u32, h: *mut core::ffi::c_void) -> i32;
    }
    const ATTACH_PARENT_PROCESS: u32 = u32::MAX;
    let given = [-10i32 as u32, -11i32 as u32, -12i32 as u32]
        // SAFETY: plain Win32 call without pointer arguments.
        .map(|which| (which, unsafe { GetStdHandle(which) }, !handle_unusable(std_file_type(which))));
    // SAFETY: plain Win32 call without pointer arguments; it fails, harmlessly, when this process has a console.
    let attached = unsafe { AttachConsole(ATTACH_PARENT_PROCESS) } != 0;
    if attached {
        let kept =
            |h: *mut core::ffi::c_void, usable: bool| usable || (every_stream && !h.is_null() && h as isize != -1);
        for (which, handle, _) in given.into_iter().filter(|(_, h, usable)| kept(*h, *usable)) {
            // SAFETY: a standard handle this process was started with, which attaching may have replaced.
            unsafe { SetStdHandle(which, handle) };
        }
    }
    attached
}

#[cfg(windows)]
fn started_from_terminal() -> bool {
    #[link(name = "kernel32")]
    extern "system" {
        fn AttachConsole(pid: u32) -> i32;
        fn FreeConsole() -> i32;
        fn GetConsoleWindow() -> *mut core::ffi::c_void;
        fn GetConsoleProcessList(list: *mut u32, count: u32) -> u32;
    }
    const ATTACH_PARENT_PROCESS: u32 = u32::MAX;
    // SAFETY: plain Win32 calls; `list` outlives the call and its length is the count passed.
    unsafe {
        if !GetConsoleWindow().is_null() {
            let mut list = [0u32; 4];
            return GetConsoleProcessList(list.as_mut_ptr(), list.len() as u32) > 1;
        }
        if AttachConsole(ATTACH_PARENT_PROCESS) == 0 {
            return false;
        }
        FreeConsole();
    }
    true
}

#[cfg(not(windows))]
fn started_from_terminal() -> bool {
    use std::io::IsTerminal as _;
    std::io::stdin().is_terminal() || std::io::stdout().is_terminal() || std::io::stderr().is_terminal()
}

#[cfg(windows)]
pub(crate) static FROM_TAB_TERMINAL: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

#[cfg(windows)]
pub(crate) fn parent_console_line() -> Option<String> {
    use std::io::Read as _;
    use std::os::windows::io::AsRawHandle as _;
    #[link(name = "kernel32")]
    extern "system" {
        fn GetConsoleMode(h: *mut core::ffi::c_void, mode: *mut u32) -> i32;
        fn SetConsoleMode(h: *mut core::ffi::c_void, mode: u32) -> i32;
        fn FlushConsoleInputBuffer(h: *mut core::ffi::c_void) -> i32;
    }
    const PROCESSED_LINE_ECHO: u32 = 0x0007;
    attach_parent_console();
    let mut input = std::fs::OpenOptions::new().read(true).write(true).open("CONIN$").ok()?;
    let handle = input.as_raw_handle().cast();
    let mut mode = 0u32;
    // SAFETY: `handle` is the console input handle opened above and `mode` outlives the call.
    let known = unsafe { GetConsoleMode(handle, &mut mode) } != 0;
    if known {
        // SAFETY: the same handle; the mode is put back below.
        unsafe { SetConsoleMode(handle, PROCESSED_LINE_ECHO) };
    }
    // SAFETY: the same handle; what was typed before the question is not its answer.
    unsafe { FlushConsoleInputBuffer(handle) };
    let mut line = [0u8; 512];
    let read = input.read(&mut line);
    if known {
        // SAFETY: the same handle, the mode it had.
        unsafe { SetConsoleMode(handle, mode) };
    }
    match read {
        Ok(n) if n > 0 => Some(String::from_utf8_lossy(&line[..n]).into_owned()),
        _ => None,
    }
}

#[cfg(windows)]
fn std_input_given() -> bool {
    !handle_unusable(std_file_type(-10i32 as u32))
}

#[cfg(windows)]
fn std_file_type(which: u32) -> Option<(u32, bool)> {
    #[link(name = "kernel32")]
    extern "system" {
        fn GetStdHandle(which: u32) -> *mut core::ffi::c_void;
        fn GetFileType(h: *mut core::ffi::c_void) -> u32;
        fn GetConsoleWindow() -> *mut core::ffi::c_void;
    }
    // SAFETY: plain Win32 calls on this process's own standard handle.
    unsafe {
        let h = GetStdHandle(which);
        (!h.is_null() && h as isize != -1).then(|| (GetFileType(h), GetConsoleWindow().is_null()))
    }
}

#[cfg(windows)]
fn output_lost(stderr: bool) -> bool {
    handle_unusable(std_file_type(if stderr { -12i32 as u32 } else { -11i32 as u32 }))
}

#[cfg(any(windows, test))]
fn handle_unusable(kind: Option<(u32, bool)>) -> bool {
    const FILE_TYPE_UNKNOWN: u32 = 0;
    const FILE_TYPE_CHAR: u32 = 2;
    matches!(kind, None | Some((FILE_TYPE_UNKNOWN, _)) | Some((FILE_TYPE_CHAR, true)))
}

#[cfg(windows)]
fn output_thrown_away() -> bool {
    #[link(name = "kernel32")]
    extern "system" {
        fn GetStdHandle(which: u32) -> *mut core::ffi::c_void;
        fn GetConsoleMode(h: *mut core::ffi::c_void, mode: *mut u32) -> i32;
    }
    const STD_OUTPUT_HANDLE: u32 = -11i32 as u32;
    let mut mode = 0u32;
    // SAFETY: this process's own standard handle; `mode` outlives the call.
    let console = unsafe { GetConsoleMode(GetStdHandle(STD_OUTPUT_HANDLE), &mut mode) } != 0;
    device_without_reader(std_file_type(STD_OUTPUT_HANDLE).map(|(kind, _)| kind), console)
}

#[cfg(any(windows, test))]
fn device_without_reader(kind: Option<u32>, console: bool) -> bool {
    const FILE_TYPE_CHAR: u32 = 2;
    kind == Some(FILE_TYPE_CHAR) && !console
}

#[cfg(windows)]
fn reopen_console_output() {
    use std::os::windows::io::IntoRawHandle as _;
    #[link(name = "kernel32")]
    extern "system" {
        fn SetStdHandle(which: u32, h: *mut core::ffi::c_void) -> i32;
    }
    for which in [-11i32 as u32, -12i32 as u32] {
        if let Ok(f) = std::fs::OpenOptions::new().read(true).write(true).open("CONOUT$") {
            // SAFETY: the handle is a fresh console output handle this process keeps open for its standard stream.
            unsafe { SetStdHandle(which, f.into_raw_handle()) };
        }
    }
}

#[cfg(windows)]
fn std_handle_valid(stderr: bool) -> bool {
    #[link(name = "kernel32")]
    extern "system" {
        fn GetStdHandle(which: u32) -> *mut core::ffi::c_void;
    }
    const STD_OUTPUT_HANDLE: u32 = -11i32 as u32;
    const STD_ERROR_HANDLE: u32 = -12i32 as u32;
    // SAFETY: plain Win32 call without pointer arguments.
    let h = unsafe { GetStdHandle(if stderr { STD_ERROR_HANDLE } else { STD_OUTPUT_HANDLE }) };
    !h.is_null() && h as isize != -1
}

#[cfg(windows)]
fn set_app_user_model_id() {
    #[link(name = "shell32")]
    extern "system" {
        fn SetCurrentProcessExplicitAppUserModelID(id: *const u16) -> i32;
        fn GetCurrentProcessExplicitAppUserModelID(id: *mut *mut u16) -> i32;
    }
    #[link(name = "ole32")]
    extern "system" {
        fn CoTaskMemFree(p: *mut core::ffi::c_void);
    }
    let id = haetty_proto::product::app_id();
    let wide: Vec<u16> = id.encode_utf16().chain(Some(0)).collect();
    // SAFETY: `wide` is NUL-terminated and outlives the call.
    let hr = unsafe { SetCurrentProcessExplicitAppUserModelID(wide.as_ptr()) };
    if hr < 0 {
        log::warn!("AppUserModelID {id}: HRESULT {hr:#x}");
        return;
    }
    let mut out: *mut u16 = std::ptr::null_mut();
    // SAFETY: on success `out` is a NUL-terminated string we free below.
    if unsafe { GetCurrentProcessExplicitAppUserModelID(&mut out) } >= 0 && !out.is_null() {
        let mut n = 0;
        // SAFETY: reading up to the NUL of a string Windows allocated.
        while unsafe { *out.add(n) } != 0 {
            n += 1;
        }
        // SAFETY: `n` u16s were just read.
        let got = String::from_utf16_lossy(unsafe { std::slice::from_raw_parts(out, n) });
        unsafe { CoTaskMemFree(out.cast()) };
        log::info!("AppUserModelID {got}");
    }
}

#[cfg(any(windows, test))]
fn no_one_can_see(station: Option<u32>) -> bool {
    const WSF_VISIBLE: u32 = 1;
    station.is_some_and(|flags| flags & WSF_VISIBLE == 0)
}

#[cfg(windows)]
fn window_station_flags() -> Option<u32> {
    #[repr(C)]
    struct UserObjectFlags {
        inherit: i32,
        reserved: i32,
        flags: u32,
    }
    #[link(name = "user32")]
    extern "system" {
        fn GetProcessWindowStation() -> *mut core::ffi::c_void;
        fn GetUserObjectInformationW(
            object: *mut core::ffi::c_void,
            which: i32,
            to: *mut UserObjectFlags,
            size: u32,
            needed: *mut u32,
        ) -> i32;
    }
    const UOI_FLAGS: i32 = 1;
    let mut read = UserObjectFlags { inherit: 0, reserved: 0, flags: 0 };
    let mut needed = 0;
    let size = std::mem::size_of::<UserObjectFlags>() as u32;
    // SAFETY: the station's handle is this process's own and is not closed; `read` is `size` bytes and outlives the call.
    let known = unsafe {
        let station = GetProcessWindowStation();
        !station.is_null() && GetUserObjectInformationW(station, UOI_FLAGS, &mut read, size, &mut needed) != 0
    };
    known.then_some(read.flags)
}

#[cfg(windows)]
fn message_box(msg: &str) {
    #[link(name = "user32")]
    extern "system" {
        fn MessageBoxW(hwnd: *mut core::ffi::c_void, text: *const u16, caption: *const u16, kind: u32) -> i32;
    }
    let wide = |s: &str| s.encode_utf16().chain(Some(0)).collect::<Vec<u16>>();
    let (text, caption) = (wide(msg), wide("haetty"));
    // SAFETY: both strings are NUL-terminated UTF-16 buffers that outlive the call.
    unsafe {
        MessageBoxW(std::ptr::null_mut(), text.as_ptr(), caption.as_ptr(), 0x10);
    }
}

fn parse_exit_code(args: &[String], msg: &str) -> i32 {
    let asked = args.iter().take_while(|a| *a != "--").any(|a| a == "--help" || a == "-h");
    let help = msg == help::main_help() || args.first().and_then(|s| help::sub_help(s)).as_deref() == Some(msg);
    let by_word = args.first().is_some_and(|a| a == "help")
        && (msg == help::main_help() || args.get(1).and_then(|s| help::sub_help(s)).as_deref() == Some(msg));
    if (asked && help) || by_word || msg == version_line() {
        0
    } else {
        2
    }
}

pub const HOOK_PROGRAMS: &[&str] = haetty_cc::programs::agy::HOOK_PROGRAMS;

#[cfg(test)]
fn hook_event_word(event: &str) -> &str {
    haetty_cc::programs::agy::hook_event_word(event)
}

fn program_hook(program: String, event: String) -> ! {
    haetty_cc::programs::agy::run_program_hook(&program, &event, config::programs_on())
}

fn main() {
    let argv0 = std::env::args_os().next().map(std::path::PathBuf::from).unwrap_or_default();
    if argv0.file_stem().is_some_and(|n| n == "claude") {
        haetty_cc::proxy::main(std::env::args().skip(1).collect());
    }
    let mut argv = std::env::args().skip(1);
    let help = std::env::args().nth(2).is_some_and(|a| a == "--help" || a == "-h");
    if std::env::args().nth(1).as_deref() == Some(haetty_cc::proxy::SUBCOMMAND) {
        haetty_cc::proxy::main(std::env::args().skip(2).collect());
    }
    match argv.next().as_deref() {
        Some(s @ ("hook" | "program-hook" | "statusline")) if help => {
            init_log(None);
            exit_with(&help::sub_help(s).unwrap_or_default(), 0)
        }
        Some("hook") => {
            let first = argv.next().unwrap_or_default();
            if first == "--agy" {
                program_hook("agy".into(), argv.next().unwrap_or_default());
            }
            haetty_cc::report::main(haetty_cc::report::Kind::Hook(first))
        }
        Some("program-hook") => program_hook(argv.next().unwrap_or_default(), argv.next().unwrap_or_default()),
        Some("statusline") => haetty_cc::report::main(haetty_cc::report::Kind::StatusLine),
        _ => {}
    }
    #[cfg(windows)]
    if std::env::var_os(haetty_cc::proxy::CONSOLE_INPUT_ENV).is_some() {
        FROM_TAB_TERMINAL.store(true, std::sync::atomic::Ordering::Relaxed);
        std::env::remove_var(haetty_cc::proxy::CONSOLE_INPUT_ENV);
    }
    let args: Vec<String> = std::env::args().skip(1).collect();
    let cmd = match parse_command(args.clone()) {
        Ok(c) => c,
        Err(msg) => {
            init_log(None);
            exit_with(&msg, parse_exit_code(&args, &msg))
        }
    };
    let opts = match cmd {
        Command::Daemon => {
            let dir = haetty_proto::paths::state_dir();
            let _ = std::fs::create_dir_all(&dir);
            init_log(Some(dir.join("daemon.log")));
            migrate::run();
            std::process::exit(cli::daemon());
        }
        Command::Status { json } => {
            init_log(None);
            let (text, code) = cli::status(json);
            exit_with(&text, code)
        }
        Command::UpdateCheck { json } => {
            init_log(None);
            exit_with(&updatecli::check(json), 0)
        }
        Command::InstallLayout(a) => {
            init_log(None);
            match updatecli::install_layout(&a) {
                Ok(m) => exit_with(&m, 0),
                Err(e) => exit_with(&format!("haetty install-layout: {e}"), 1),
            }
        }
        Command::ReleaseManifest(a) => {
            init_log(None);
            match updatecli::release_manifest(&a) {
                Ok(m) => exit_with(&m, 0),
                Err(e) => exit_with(&format!("haetty release-manifest: {e}"), 1),
            }
        }
        Command::InstallDesktop => {
            init_log(None);
            match install::install_desktop() {
                Ok(msg) => exit_with(&msg, 0),
                Err(e) => exit_with(&format!("haetty install-desktop: {e}"), 1),
            }
        }
        Command::Screen { id } => {
            init_log(None);
            let (text, code) = cli::screen(&id);
            exit_with(&text, code)
        }
        Command::Workers { json } => {
            init_log(None);
            let (text, code) = coord::workers(json);
            exit_with(&text, code)
        }
        Command::Bridge { observe } => {
            init_log(None);
            let ep = match haetty_proto::paths::Endpoint::default_for_user() {
                Ok(ep) => ep,
                Err(e) => exit_with(&format!("haetty bridge: {e}"), 1),
            };
            let env = haetty_proto::bridge::environment();
            let out = std::io::stdout().lock();
            match haetty_proto::bridge::serve(std::io::stdin(), out, &ep, observe, env, true) {
                Ok(haetty_proto::bridge::End::Closed { .. }) => std::process::exit(0),
                Ok(haetty_proto::bridge::End::Refused(_)) => std::process::exit(3),
                Err(e) => exit_with(&format!("haetty bridge: {e}"), 1),
            }
        }
        Command::RemoteCheck { host } => {
            init_log(None);
            let path = haetty_proto::paths::config_dir().join("config");
            let mut c = config::Config::default();
            if let Ok(text) = std::fs::read_to_string(&path) {
                c.apply_file(&text, &mut keymap::Keymap::default());
            }
            let (text, code) = remote::check(&host, &c.ssh_host(&host));
            exit_with(&text, code)
        }
        Command::RemoteInstall { host, activate } => {
            init_log(None);
            let mut input = asks::gate("remote install");
            let path = haetty_proto::paths::config_dir().join("config");
            let mut c = config::Config::default();
            if let Ok(text) = std::fs::read_to_string(&path) {
                c.apply_file(&text, &mut keymap::Keymap::default());
            }
            let code = remote_install::run(
                &host,
                &c.ssh_host(&host),
                &c.update_url,
                activate,
                &mut input,
                &mut std::io::stdout(),
            );
            std::process::exit(code)
        }
        Command::Transfer(t) => {
            init_log(None);
            let path = haetty_proto::paths::config_dir().join("config");
            let mut c = config::Config::default();
            if let Ok(text) = std::fs::read_to_string(&path) {
                c.apply_file(&text, &mut keymap::Keymap::default());
            }
            let mut input = asks::if_answerable();
            std::process::exit(transferrun::cli(&t, &c, input.as_mut().map(|i| i as &mut dyn std::io::BufRead)))
        }
        Command::RemoteTailnetSetup { uninstall } => {
            init_log(None);
            let mut input = asks::gate("remote tailnet-setup");
            std::process::exit(tailnet_setup::run(&mut input, &mut std::io::stdout(), uninstall))
        }
        Command::SshList { json } => {
            init_log(None);
            exit_with(&hosts::list_text(&hosts::read_all(), json), 0)
        }
        Command::Sessions { json } => {
            init_log(None);
            let (text, code) = convos::cli(json);
            exit_with(&text, code)
        }
        Command::Ps { json, session } => {
            init_log(None);
            let (text, code) = ps::cli(json, session.as_deref());
            exit_with(&text, code)
        }
        Command::Fleet { json, own } => {
            init_log(None);
            let (text, code) = fleetcli::cli(json, own);
            exit_with(&text, code)
        }
        Command::Hosts(a) => {
            init_log(None);
            let (text, code) = dispatchstate::cli(&a);
            exit_with(&text, code)
        }
        Command::Mcp(tasks) => {
            init_log(None);
            std::process::exit(mcp::main(tasks))
        }
        Command::McpAdmin(a) => {
            init_log(None);
            let mut input: Box<dyn std::io::BufRead> =
                if a.print { Box::new(std::io::empty()) } else { Box::new(asks::gate("mcp")) };
            match mcp::admin(&a, &mut *input) {
                (text, code) if text.is_empty() => std::process::exit(code),
                (text, code) => exit_with(&text, code),
            }
        }
        Command::TaskNew(n) => {
            init_log(None);
            let (text, code) = coord::task_new(&n);
            exit_with(&text, code)
        }
        Command::Orch(c) => {
            init_log(None);
            #[cfg(windows)]
            windows_console(false);
            match orchcli::run(&c) {
                (text, code) if text.is_empty() => std::process::exit(code),
                (text, code) => exit_with(&text, code),
            }
        }
        Command::Send(c) => {
            init_log(None);
            let (text, code) = msgcli::send(&c);
            exit_with(&text, code)
        }
        Command::Sudo(s) => {
            init_log(None);
            sudocli::run(&s)
        }
        Command::Ask(a) => {
            init_log(None);
            let (text, code) = msgcli::ask(&a);
            exit_with(&text, code)
        }
        Command::Handoff(h) => {
            init_log(None);
            let (text, code) = msgcli::handoff(&h);
            exit_with(&text, code)
        }
        Command::Merge(id) => {
            init_log(None);
            #[cfg(windows)]
            windows_console(false);
            let (text, code) = mergecli::cli(&id);
            exit_with(&text, code)
        }
        Command::Tailnet(a) => {
            init_log(None);
            let mut input: Box<dyn std::io::BufRead> = if a.first().is_some_and(|w| w == "allow" || w == "deny") {
                Box::new(asks::gate("tailnet"))
            } else {
                #[cfg(windows)]
                windows_console(false);
                Box::new(std::io::empty())
            };
            std::process::exit(tailnetcli::run(&a, &mut *input, &mut std::io::stdout(), &config::file_path()))
        }
        Command::Lesson(a) => {
            init_log(None);
            let (text, code) = lessoncli::run(&a);
            exit_with(&text, code)
        }
        Command::Agents { json, tab } => {
            init_log(None);
            let (text, code) = cli::agents(tab.as_deref(), json);
            exit_with(&text, code)
        }
        Command::Wait { cond, timeout } => {
            init_log(None);
            let (text, code) = wait::wait(&cond, std::time::Duration::from_secs(timeout));
            exit_with(&text, code)
        }
        Command::Run { summary_lines, argv } => {
            init_log(None);
            let (text, code) = run::run(summary_lines, &argv);
            exit_with(&text, code)
        }
        Command::Log { file, grep, lines, tail } => {
            init_log(None);
            let (text, code) = run::log(file.as_deref(), grep.as_deref(), lines, tail);
            exit_with(&text, code)
        }
        Command::Tokens { top, paths } => {
            init_log(None);
            let (text, code) = cli::tokens(top, &paths);
            exit_with(&text, code)
        }
        Command::Completions { shell } => {
            init_log(None);
            exit_with(help::completions(&shell).unwrap_or_default().trim_end(), 0)
        }
        Command::Observe { id, json } => {
            init_log(None);
            let (text, code) = cli::observe_screen(&id, json);
            exit_with(&text, code)
        }
        Command::Events { follow, json, since } => {
            init_log(None);
            #[cfg(windows)]
            windows_console(false);
            let mut out = std::io::stdout().lock();
            match cli::events(follow, json, since, &mut out) {
                Ok(()) => std::process::exit(0),
                Err(msg) => exit_with(&msg, 1),
            }
        }
        Command::Gui(o) => {
            init_log(None);
            let sent = || {
                let inherited: Vec<(String, String)> = std::env::vars_os()
                    .filter_map(|(k, v)| Some((k.into_string().ok()?, v.into_string().ok()?)))
                    .collect();
                config::child_env(inherited, false)
            };
            if let Some(msg) = not_a_program(&o, |word| updater::named_program_missing(word, &sent())) {
                exit_with(&msg, 2)
            }
            #[cfg(windows)]
            set_app_user_model_id();
            let mut o = *o;
            o.from_terminal = started_from_terminal();
            #[cfg(windows)]
            updater::hand_over(o.from_terminal);
            o.watch_start = updater::start_guard();
            o.first_hint = migrate::run().hint();
            load_config_file(&mut o);
            if let Some(note) = o.default_note.take().filter(|_| o.config.new_tab_words().is_empty()) {
                log::warn!("{note}");
                o.first_hint = o.first_hint.take().or(Some(note));
            }
            if let Some((host, claude)) = o.ssh.take() {
                let remote = hosts::resolve(&host).is_some_and(|r| r.remote_command);
                let args = hosts::connect_args(&host, &o.config.ssh_host(&host), claude, remote);
                o.command = CommandSpec::new("ssh").args(args);
            }
            let (theme, msgs) = o.config.resolve_theme(&haetty_proto::paths::config_dir());
            for m in msgs {
                log::warn!("{m} (ignored)");
            }
            log::info!("theme: {}", o.config.theme);
            o.theme = theme;
            o
        }
    };
    let fonts = font::Fonts::load(opts.config.font_family.as_deref()).unwrap_or_else(|e| fatal(&e));
    let el =
        EventLoop::<app::UserEvent>::with_user_event().build().unwrap_or_else(|e| fatal(&format!("event loop: {e}")));
    el.set_control_flow(ControlFlow::Wait);
    let mut app = app::App::new(opts, el.create_proxy(), fonts);
    let ran = el.run_app(&mut app);
    let restart = app.restart.take();
    let restarting = restart.is_some();
    let exit_code = app.exit_code;
    drop(app);
    let openings = std::thread::spawn(app::end_openings);
    if let Some(r) = restart {
        updater::restart_after_close(r);
    }
    let _ = openings.join();
    if let Err(e) = ran {
        fatal(&format!("event loop: {e}"));
    }
    if updater::ends_as_meant(exit_code, restarting) {
        updater::quick_end();
    }
    std::process::exit(exit_code);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(s: &[&str]) -> Result<Options, String> {
        parse_args(s.iter().map(|s| s.to_string()))
    }

    #[test]
    fn a_message_box_is_left_out_only_on_a_window_station_known_to_be_unseen() {
        const WSF_VISIBLE: u32 = 1;
        assert!(no_one_can_see(Some(0)));
        assert!(no_one_can_see(Some(WSF_VISIBLE << 1)));
        assert!(!no_one_can_see(Some(WSF_VISIBLE)));
        assert!(!no_one_can_see(None), "not known: the box is shown as before");
    }

    #[test]
    fn parses_options_and_program() {
        let o = args(&["--font", "Iosevka", "--font-size", "13", "--cols", "100", "claude", "--resume"]).unwrap();
        assert_eq!(o.config.font_family.as_deref(), Some("Iosevka"));
        assert_eq!(o.config.font_size, 13.0);
        assert_eq!(o.settings, [("font-family".into(), "Iosevka".into()), ("font-size".into(), "13".into())]);
        assert_eq!(o.cols, 100);
        assert!(o.size_given);
        assert!(args(&["--rows", "20"]).is_ok_and(|o| o.size_given && o.cols == 120));
        assert!(args(&["claude"]).is_ok_and(|o| !o.size_given));
        assert_eq!(o.command.program, "claude");
        assert_eq!(o.command.args, vec!["--resume"]);
        let o = args(&["--", "--weird-program", "-x"]).unwrap();
        assert_eq!(o.command.program, "--weird-program");
        assert!(args(&["--font-size", "1000"]).is_err());
        assert!(args(&["--bogus"]).is_err());
        let o = args(&["--window-padding-color=background", "--window-padding-balance", "false", "sh"]).unwrap();
        assert_eq!(o.config.padding_color, config::PaddingColor::Background);
        assert!(!o.config.padding_balance);
        assert_eq!(o.command.program, "sh");
        assert!(args(&["--window-padding-color", "pink"]).is_err());
        assert_eq!(args(&["--decorations", "none"]).unwrap().config.decorations, config::Decorations::None);
        assert!(args(&["--decorations"]).is_err());

        assert!(!args(&[]).unwrap().command.program.is_empty());
    }

    #[test]
    fn tab_max_width_is_set_on_the_command_line_with_its_range() {
        let o = args(&["--tab-max-width", "60", "sh"]).unwrap();
        assert_eq!(o.config.tab_max_width, 60);
        assert_eq!(o.settings, [("tab-max-width".into(), "60".into())]);
        assert_eq!(o.command.program, "sh");
        assert_eq!(args(&["--tab-max-width=12"]).unwrap().config.tab_max_width, 12);
        assert_eq!(args(&["--tab-max-width=120"]).unwrap().config.tab_max_width, 120);
        for bad in ["11", "121", "wide", "4.5", "-3"] {
            let e = args(&["--tab-max-width", bad]).unwrap_err();
            assert!(e.contains("tab-max-width") && e.contains(bad), "{bad}: {e}");
        }
        assert_eq!(args(&["--tab-max-width"]).unwrap_err(), "--tab-max-width needs a value");
        assert!(config::help_lines().contains("--tab-max-width"));
    }

    #[test]
    fn implemented_subcommands_come_first() {
        assert!(matches!(parse_command(vec!["daemon".into()]), Ok(Command::Daemon)));
        assert!(matches!(parse_command(vec!["status".into()]), Ok(Command::Status { json: false })));
        let setup = |a: &[&str]| parse_command(a.iter().map(|s| s.to_string()).collect());
        assert!(matches!(setup(&["remote", "tailnet-setup"]), Ok(Command::RemoteTailnetSetup { uninstall: false })));
        assert!(matches!(
            setup(&["remote", "tailnet-setup", "--uninstall"]),
            Ok(Command::RemoteTailnetSetup { uninstall: true })
        ));
        assert!(setup(&["remote", "tailnet-setup", "--bogus"]).is_err());
        assert!(parse_command(vec!["wait".into(), "pid".into(), "7".into()]).is_ok());
        let bad_timeout = vec!["wait".into(), "--timeout".into(), "x".into(), "pid".into(), "7".into()];
        assert!(parse_command(bad_timeout).unwrap_err().starts_with("error: usage"));
        let bad_line = vec!["wait".into(), "pid".into()];
        assert!(parse_command(bad_line).unwrap_err().starts_with("error: usage: haetty wait"));
        assert!(parse_command(vec!["run".into(), "x".into()]).unwrap_err().starts_with("error: usage: haetty run"));
        assert!(parse_command(vec!["log".into(), "--bogus".into()])
            .unwrap_err()
            .starts_with("error: usage: haetty log"));
        let v = parse_command(vec!["--version".into()]).unwrap_err();
        assert!(
            v.starts_with("haetty 0.")
                && v.contains("(commit ")
                && v.contains(", built 20")
                && v.contains(&format!(", protocol {}, instance ", haetty_proto::wire::VERSION))
                && !v.rsplit_once(", instance ").unwrap_or_default().1.contains(','),
            "{v}"
        );
        assert_eq!(
            hostrun::parse_version(&v).map(|(_, c)| c),
            Some(env!("HAETTY_BUILD_COMMIT").to_string()),
            "a remote's version check still reads the commit: {v}"
        );
        let c = env!("HAETTY_BUILD_COMMIT");
        assert!(c == "unknown" || (c.len() == 12 && c.chars().all(|x| x.is_ascii_hexdigit())), "{c}");
        assert!(matches!(parse_command(vec!["status".into(), "--json".into()]), Ok(Command::Status { json: true })));
        assert!(parse_command(vec!["status".into(), "--xml".into()]).is_err());
        let asked: Vec<String> = updater::STATUS_ARGS.iter().map(|s| s.to_string()).collect();
        assert!(
            matches!(parse_command(asked), Ok(Command::Status { json: true })),
            "what a new window asks an older one"
        );
        let code = haetty_testkit::source::product(include_str!("main.rs"));
        assert_eq!(code.matches("updater::start_guard()").count(), 1);
        let guard = code.find("updater::start_guard()").unwrap();
        let arm = code[..guard].rfind("Command::").unwrap();
        assert!(code[arm..].starts_with("Command::Gui(o) => {"), "only a window start is counted as a start");
        let v = |s: &[&str]| parse_command(s.iter().map(|s| s.to_string()).collect());
        assert!(matches!(v(&["events"]), Ok(Command::Events { follow: false, json: false, since: 0 })));
        assert!(matches!(
            v(&["events", "--json", "--follow", "--since", "42"]),
            Ok(Command::Events { follow: true, json: true, since: 42 })
        ));
        assert!(v(&["events", "--since", "x"]).is_err() && v(&["events", "--bogus"]).is_err());
        assert!(matches!(v(&["screen", "--json", "a-1"]), Ok(Command::Observe { id, json: true }) if id == "a-1"));
        assert!(matches!(v(&["screen", "a-1"]), Ok(Command::Observe { id, json: false }) if id == "a-1"));
        assert!(v(&["screen"]).is_err() && v(&["screen", "--json"]).is_err());
        assert!(matches!(v(&["completions", "fish"]), Ok(Command::Completions { shell }) if shell == "fish"));
        assert!(v(&["completions", "tcsh"]).is_err());
        for sub in IMPLEMENTED {
            let h = v(&[sub, "--help"]).unwrap_err();
            assert!(h.starts_with("usage: "), "{sub} --help: {h}");
        }
        assert!(v(&["--help"]).unwrap_err().starts_with("usage: haetty"));
        assert!(parse_command(vec!["daemon".into(), "x".into()]).is_err());
        assert!(
            matches!(parse_command(vec!["status".into(), "--screen".into(), "a-1".into()]), Ok(Command::Screen { id }) if id == "a-1")
        );
        match parse_command(vec!["gui".into(), "--cols".into(), "90".into(), "claude".into()]) {
            Ok(Command::Gui(o)) => assert_eq!((o.cols, o.command.program.to_str()), (90, Some("claude"))),
            other => panic!("{other:?}"),
        }
        for name in IMPLEMENTED {
            let e = args(&["--cols", "80", name]).unwrap_err();
            assert!(
                e.starts_with("haetty: ") && e.contains("must come first") && e.contains(&format!("haetty -- {name}")),
                "{e}"
            );
            assert_eq!(args(&["--", name]).unwrap().command.program, *name);
        }
    }

    #[test]
    fn a_command_line_that_cannot_be_used_exits_2_and_asked_help_0() {
        let code = |a: &[&str]| {
            let args: Vec<String> = a.iter().map(|s| s.to_string()).collect();
            let msg = parse_command(args.clone()).map(|_| String::new()).unwrap_or_else(|e| e);
            assert!(!msg.is_empty(), "{a:?} must not parse");
            parse_exit_code(&args, &msg)
        };
        for bad in [
            &["handoff", "--to", "elsewhere"][..],
            &["handoff", "--model"],
            &["send"],
            &["ask"],
            &["task"],
            &["task", "new"],
            &["status", "--bogus"],
            &["sessions", "x"],
            &["ps", "--json", "--json"],
            &["ps", "a", "b"],
            &["fleet", "x"],
            &["fleet", "--json", "--json"],
            &["fleet", "--self", "--self"],
            &["hosts", "x"],
            &["hosts", "--dispatch-again"],
            &["hosts", "--dispatch-again", "-x"],
            &["fleet", "--self", "x"],
            &["ps", "--bogus"],
            &["lesson"],
            &["merge"],
            &["merge", "--gate", "x"],
            &["merge", "t1", "t2"],
            &["orch"],
            &["orch", "bogus"],
            &["orch", "add", "--json"],
            &["daemon", "x"],
            &["--cols", "x"],
        ] {
            assert_eq!(code(bad), 2, "{bad:?}");
        }
        for asked in [
            &["--help"][..],
            &["-h"],
            &["handoff", "--help"],
            &["status", "-h"],
            &["workers", "--help", "x"],
            &["orch", "--help"],
            &["orch", "stop", "--help"],
            &["--cols", "80", "--help"],
        ] {
            assert_eq!(code(asked), 0, "{asked:?}");
        }
        assert_eq!(code(&["--version"]), 0);
    }

    #[test]
    fn a_first_word_that_is_no_program_opens_no_window_and_help_and_version_are_subcommands() {
        let yes = |_: &str| true;
        let no = |_: &str| false;
        let word = args(&["--cols", "90", "stauts", "--json"]).unwrap();
        assert!(word.explicit_program && !word.program_after_dashes);
        let said = not_a_program(&word, yes).unwrap();
        assert!(said.starts_with("haetty: 'stauts' is no haetty subcommand and no program of that name was found"));
        assert!(said.contains("; did you mean 'haetty status'?") && said.contains("haetty -- NAME"), "{said}");
        assert_eq!(not_a_program(&word, no), None, "a word that is a program opens its window");
        let far = not_a_program(&args(&["frobnicate"]).unwrap(), yes).unwrap();
        assert!(!far.contains("did you mean"), "{far}");
        let dashed = args(&["--", "stauts"]).unwrap();
        assert!(dashed.program_after_dashes);
        assert_eq!(not_a_program(&dashed, yes).as_deref(), Some("haetty: no program named 'stauts' was found"));
        let nowhere = if cfg!(windows) { r"C:\nowhere-qz\statu" } else { "/nowhere-qz/statu" };
        let path = args(&[nowhere]).unwrap();
        assert_eq!(
            not_a_program(&path, yes),
            Some(format!("haetty: no program named '{nowhere}' was found")),
            "a path is not taken for a mistyped subcommand"
        );
        assert_eq!(not_a_program(&args(&[]).unwrap(), yes), None, "the shell of a plain start is not asked about");
        let Ok(Command::Gui(ssh)) = ssh_window("box", false) else { panic!() };
        assert_eq!(not_a_program(&ssh, yes), None, "haetty ssh HOST names no program of the person's");
        assert_eq!(nearest_subcommand("statu"), Some("status"));
        assert_eq!(nearest_subcommand("Agents"), Some("agents"));
        assert_eq!(nearest_subcommand("list"), None);
        for program in ["claude", "pwsh", "bash", "cmd", "ssh2", "vim", "top", "git", "node", "codex", "agy"] {
            assert!(nearest_subcommand(program).is_none_or(|s| s == "ssh" && program == "ssh2"), "{program}");
        }
        assert_eq!(
            (edits("", "abc"), edits("abc", ""), edits("kitten", "sitting"), edits("same", "same")),
            (3, 3, 3, 0)
        );

        let unknown = args(&["-x", "claude"]).unwrap_err();
        assert!(unknown.starts_with("unknown option -x ") && unknown.contains("haetty -- -x"), "{unknown}");
        assert_eq!(args(&["--", "-x"]).unwrap().command.program, "-x");
        assert_eq!(args(&["-"]).unwrap().command.program, "-");
        assert_eq!(args(&["claude", "-x"]).unwrap().command.args, vec!["-x"], "a program's own options pass");

        let v = |a: &[&str]| parse_command(a.iter().map(|s| s.to_string()).collect());
        let code = |a: &[&str]| {
            let all: Vec<String> = a.iter().map(|s| s.to_string()).collect();
            parse_exit_code(&all, &v(a).err().unwrap())
        };
        assert_eq!(v(&["help"]).unwrap_err(), help::main_help());
        assert_eq!(v(&["help", "status"]).unwrap_err(), help::sub_help("status").unwrap());
        assert!(v(&["help", "nope"]).unwrap_err().starts_with("haetty help: 'nope' is no subcommand"));
        assert_eq!(v(&["version"]).unwrap_err(), version_line());
        assert_eq!(
            (code(&["help"]), code(&["help", "status"]), code(&["version"]), code(&["help", "--help"])),
            (0, 0, 0, 0)
        );
        assert_eq!(
            (code(&["help", "nope"]), code(&["help", "a", "b"]), code(&["version", "x"]), code(&["-x"])),
            (2, 2, 2, 2)
        );

        let text = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/src/main.rs")).unwrap();
        let text = text.replace("\r\n", "\n");
        let code = &text[..text.find("#[cfg(test)]\nmod tests").unwrap()];
        let arm = &code[code.find("        Command::Gui(o) => {").unwrap()..];
        let asked = arm
            .find("if let Some(msg) = not_a_program(&o, |word| updater::named_program_missing(word, &sent())) {\n                exit_with(&msg, 2)")
            .unwrap();
        assert!(asked < arm.find("updater::hand_over(").unwrap(), "before the start is handed to another version");
        assert!(asked < arm.find("updater::start_guard()").unwrap(), "before the start is counted");
        assert!(arm[..asked].contains("config::child_env(inherited, false)"), "with the environment a session is sent");
        assert_eq!(code.matches("not_a_program(").count(), 2);
    }

    #[test]
    fn reserved_subcommands_are_errors_until_implemented() {
        for name in SUBCOMMANDS.iter().filter(|n| !IMPLEMENTED.contains(n)) {
            let e = args(&[name]).err().unwrap_or_else(|| panic!("{name} must be rejected"));
            assert!(
                e.starts_with("haetty: ") && e.contains("not implemented") && e.contains(&format!("haetty -- {name}")),
                "{e}"
            );
            assert!(args(&["--cols", "80", name, "--json"]).is_err());
            let o = args(&["--rows", "10", "--", name, "x"]).unwrap();
            assert_eq!(o.command.program, *name);
            assert_eq!(o.command.args, vec!["x"]);
        }
        for prog in ["claude", "statusx", "Status", "gui2", "./run"] {
            assert_eq!(args(&[prog]).unwrap().command.program, prog);
        }
        let o = args(&["claude", "status"]).unwrap();
        assert_eq!(o.command.program, "claude");
        assert_eq!(o.command.args, vec!["status"]);
        let e = args(&["hook"]).unwrap_err();
        assert!(!e.starts_with("usage") && !e.starts_with("haetty "));
    }

    #[test]
    fn the_program_hook_word_is_a_plain_event_name() {
        for ok in ["Stop", "PreToolUse", "session.start", "A-b_1", ""] {
            assert_eq!(hook_event_word(ok), ok);
        }
        for bad in ["Stop now", "a:b", "x/y", "ev\n", &"x".repeat(65)] {
            assert_eq!(hook_event_word(bad), "", "{bad:?}");
        }
        assert_eq!(HOOK_PROGRAMS, ["agy", "codex"]);
    }

    #[test]
    fn widths() {
        assert_eq!(text_width('a'), 1);
        assert_eq!(text_width('한'), 2);
        assert_eq!(text_width('\u{0301}'), 0);
    }
}
