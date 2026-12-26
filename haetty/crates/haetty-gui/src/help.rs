use crate::config::SETTINGS;

pub struct Sub {
    pub name: &'static str,
    pub usage: &'static str,
    pub about: &'static str,
    pub options: &'static [(&'static str, &'static str)],
}

pub const GUI_OPTIONS: &[(&str, &str)] = &[
    ("--font FAMILY", "short for --font-family"),
    ("--cols N", "columns of the first window (default 120)"),
    ("--rows N", "rows of the first window (default 36)"),
    ("--version, -V", "version, commit, build date, protocol and instance"),
    ("--help, -h", "this help"),
];

pub const SUBS: &[Sub] = &[
    Sub {
        name: "gui",
        usage: "haetty [gui] [OPTIONS] [--] [PROGRAM [ARGS...]]",
        about: "open a window running PROGRAM (default: your shell); `gui` may be left out",
        options: &[],
    },
    Sub {
        name: "daemon",
        usage: "haetty daemon",
        about: "serve the sessions (the window starts it on demand; it exits 10 s after the last session and window)",
        options: &[],
    },
    Sub {
        name: "status",
        usage: "haetty status [--json | --screen ID]",
        about: "list the daemon's sessions, read-only (never starts a daemon)",
        options: &[
            ("--json", "as JSON, with the orchestrator's workers"),
            ("--screen ID", "one session's screen as text"),
        ],
    },
    Sub {
        name: "tailnet",
        usage: "haetty tailnet allow NAME [--view | --input] | deny NAME | list",
        about: "change or show which Tailscale nodes may connect to this machine's daemon (the `tailnet-allow` line of this instance's config; allow and deny show the new line and act on a bare Enter)",
        options: &[
            ("allow NAME", "add a node name; --view lets it watch only, --input (the default) lets it type too"),
            ("deny NAME", "remove a node name"),
            ("list", "the names and whether tailnet-listen is on"),
        ],
    },
    Sub {
        name: "events",
        usage: "haetty events [--follow] [--json] [--since CURSOR]",
        about: "the event log of observable tabs, read-only (DESIGN.md §6.1)",
        options: &[
            ("--follow, -f", "keep printing new events until the daemon ends"),
            ("--json", "one JSON object per line"),
            ("--since CURSOR", "only events after this seq"),
        ],
    },
    Sub {
        name: "agents",
        usage: "haetty agents [--json] [SESSION]",
        about: "the agents (subagents) of observable Claude Code tabs, as the sidebar shows them: type, model, state, current tool (exit 3 when SESSION is not observable)",
        options: &[("--json", "one JSON object: sessions and their agents"), ("SESSION", "one session (an id or its start)")],
    },
    Sub {
        name: "screen",
        usage: "haetty screen [--json] SESSION",
        about: "an observable tab's screen and state, read-only (exit 3 when not observable)",
        options: &[("--json", "as JSON")],
    },
    Sub {
        name: "wait",
        usage: "haetty wait pid PID | file PATH (--contains TEXT | --changed) | screen SESSION --contains TEXT | event SESSION (--stop | --permission) | worker (ID | any) [--until STATE,...] [--host HOST] [--timeout SECONDS]",
        about: "wait for one thing and print one line: a process ends, a file has text or changes, an observable tab shows text, its turn ends or waits for a permission answer, or a worker's state changes (exit 124 on timeout, 3 when not observable)",
        options: &[
            ("--contains TEXT", "the text to wait for (files and screens)"),
            ("--changed", "the file appears or its size or time changes"),
            ("--stop", "the tab's turn ends after the wait starts (Stop or StopFailure)"),
            ("--permission", "the tab asks for a permission answer (at once when it is asking now)"),
            ("--until STATE,...", "worker: one of these states (now or later) instead of any change; the words of haetty workers"),
            ("--host HOST", "worker: wait on that machine (ssh, again after a drop until the time ends)"),
            ("--timeout SECONDS", "give up after this long (default 600)"),
        ],
    },
    Sub {
        name: "workers",
        usage: "haetty workers [--json]",
        about: "one line per orchestrator task: id, state (running, verified, blocked, needs_review, no_report, background, asks), session, title",
        options: &[("--json", "a JSON array")],
    },
    Sub {
        name: "sessions",
        usage: "haetty sessions [--json]",
        about: "Claude Code's conversations from their transcripts, newest first: id, last activity, state (open, detached, closed, integration off), project, name; the transcripts are only read, and a conversation open in a session that does not allow observing shows only its id and state",
        options: &[("--json", "one JSON object with every conversation, hidden ones included")],
    },
    Sub {
        name: "ps",
        usage: "haetty ps [--json] [SESSION]",
        about: "the processes of the running sessions: pid, parent, cpu time, memory and the command line; a process that left the session's tree is marked * (found by the session's HAETTY_SESSION_ID in its environment; one that cleared its environment is not listed); read only when the command runs, command lines are printed and never logged",
        options: &[("--json", "one JSON object with every process of every session, command lines included"), ("SESSION", "a session id or its start; without it every running session")],
    },
    Sub {
        name: "fleet",
        usage: "haetty fleet [--json] [--self]",
        about: "every machine's sessions and workers in one list: this machine live from its daemon, each other machine from the last list its daemon gave the window (with its as_of time in ms); state is one of asks, needs_review, blocked, running, background, no_report, verified, ended; the \"waiting\" array names what waits for the person; read only, observable tabs only, no command lines; a machine the window never reached is not listed",
        options: &[
            ("--json", "one JSON object: hosts (name, host, state, as_of, protocol, workers, more) and waiting"),
            ("--self", "only this machine's load for `--host any:…`: the 1-minute load average, CPUs, available memory (Linux; null elsewhere) and the state of each task; with --json one JSON object"),
        ],
    },
    Sub {
        name: "hosts",
        usage: "haetty hosts [--dispatch-again HOST]",
        about: "the hosts with ssh-host.NAME.daemon = yes: max-workers, priority and whether dispatch (`--host any:…`) has put a \"not now\" mark on it because a worker it started sent no report for 10 minutes; only this command or the palette's \"Dispatch to HOST again\" lifts a mark, haetty never does",
        options: &[("--dispatch-again HOST", "lift the \"not now\" mark of HOST")],
    },
    Sub {
        name: "ssh",
        usage: "haetty ssh [--claude] HOST | haetty ssh --list [--json]",
        about: "a window whose tab is the system's ssh to HOST (a name of ~/.ssh/config or a Tailscale device), with COLORTERM and TERM_PROGRAM passed through the remote command; --claude runs ssh-host.HOST.command (default claude) there; --list prints the Hosts screen's rows",
        options: &[
            ("--claude", "run Claude Code (or ssh-host.HOST.command) on the host"),
            ("--list", "the hosts of ~/.ssh/config and tailscale status, one per line"),
            ("--json", "with --list: one JSON array"),
        ],
    },
    Sub {
        name: "bridge",
        usage: "haetty bridge [--observe]",
        about: "what `ssh HOST haetty bridge` runs on a remote machine: the daemon protocol on standard input and output to that machine's daemon (started when none runs), with the remote login's environment for new sessions; a client of another protocol version is refused with both versions; Report is never carried",
        options: &[("--observe", "carry Observe only (for a restricted key of another tool)")],
    },
    Sub {
        name: "remote",
        usage: "haetty remote check HOST | haetty remote install HOST [--activate] | haetty remote tailnet-setup",
        about: "check: through `ssh HOST haetty bridge --observe`, the remote daemon's protocol and how many sessions it has. install: after you press Enter, copies this haetty's own release (version and commit; signature checked here) to `~/.local/opt/haetty/` on a Linux x86_64 host and links `~/.local/bin/haetty` there when none is linked yet; no sudo, no daemon stopped. Both only for a host with `ssh-host.HOST.daemon = yes` in the config file. tailnet-setup: on this machine, shows a systemd user unit that starts `haetty daemon` at login (for `tailnet-listen`), and after you press Enter writes it under `~/.config/systemd/user/` and runs `systemctl --user daemon-reload` and `systemctl --user enable --now` for it, then asks which device may connect (empty skips) and what it may do (input on a bare Enter, or view) and shows the `tailnet-allow` line (pinned to its StableID when Tailscale lists it) that a further bare Enter writes; it prints the steps that are yours (`loginctl enable-linger $USER`, `tailnet-listen = on`) and runs none of them; not on Windows yet",
        options: &[("--activate", "install: move `~/.local/bin/haetty` to the copied version even when a haetty is linked")],
    },
    Sub {
        name: "transfer",
        usage: "haetty transfer send|get HOST FROM... TO [--tool auto|rsync|scp] [--keep | --replace] [--create] [--ask]",
        about: "moves files and folders to (send) or from (get) HOST with the system's rsync or scp, as the window's transfer form does: one `ssh -oBatchMode=yes HOST` first checks whether TO is a folder, which of the names exist there and whether rsync is on the host's PATH; existing names are never replaced without --replace or --keep (it prints them and exits 3), a missing TO is created only with --create (exit 3 otherwise); then rsync (`-a --info=progress2`, both ends have it and `ssh-host.HOST.shell` is posix) or scp (`-r -p`) runs with BatchMode, under a terminal of its own, printing a progress line up to four times a second and the result; no option that deletes is ever passed; a remote name with a space or a shell sign is quoted for an rsync older than 3.2.4 or an scp older than OpenSSH 8.7 (scp 8.7 to 8.9 gets `-s`), and refused where that cannot work; exit 0 when done, 1 when failed, 143 when ended by SIGTERM or SIGINT, also during the check (the tool is ended first)",
        options: &[
            ("--tool", "auto (default: the transfer-tool setting), rsync or scp"),
            ("--keep", "keep the names that exist; copy the rest (rsync --ignore-existing; scp leaves those names out)"),
            ("--replace", "replace the files whose names exist (folders are merged; nothing is removed)"),
            ("--create", "create TO when it does not exist (mkdir -p)"),
            (
                "--ask",
                "for a terminal (the window's `t: try in a tab`): ssh runs without BatchMode, so it may ask for a password or a host key; existing names and a missing TO are asked about on the terminal; the tool runs on the terminal with its own meter",
            ),
        ],
    },
    Sub {
        name: "mcp",
        usage: "haetty mcp [install | uninstall] [--scope user|local|project] [--print]",
        about: "an MCP server on standard input and output for Claude Code and other tools: read-only tools over the tabs that allow observing (sessions, screen, events, wait, workers, agents, run_log); install and uninstall show Claude Code's own registration command and run it after Enter",
        options: &[
            ("install", "register haetty in Claude Code (claude mcp add)"),
            ("uninstall", "remove it (claude mcp remove)"),
            ("--scope SCOPE", "user (default: every project), local (this folder, private) or project (.mcp.json)"),
            ("--print", "only show the command"),
        ],
    },
    Sub {
        name: "task",
        usage: "haetty task new --title TEXT [--brief FILE|-] [--scope TEXT] [--related TEXT] [--model MODEL] [--effort LEVEL] [--repo DIR] [--base BRANCH] [--host HOST|any:HOST,HOST|auto] [--dry-run] [--json]",
        about: "make an orchestrator task and its worker, as the palette's New task does; the worker session stays detached until the person opens it in the window",
        options: &[
            ("--title TEXT", "the task's title (needed)"),
            ("--brief FILE", "the task and when it is done, from a file (- for standard input; at most 64 KiB)"),
            ("--scope TEXT", "what the worker may touch"),
            ("--related TEXT", "files to start from"),
            ("--model MODEL", "Claude Code's --model for the worker"),
            ("--effort LEVEL", "Claude Code's --effort for the worker"),
            ("--repo DIR", "the repository (default: the current folder; with --host a path on that machine)"),
            ("--host HOST", "make the task on that machine (ssh-host.HOST.daemon = yes): its own haetty runs task new there, the brief on standard input; default repository there: ~/projects/NAME. `any:HOST,HOST` lets haetty choose among the listed hosts (each with daemon = yes) and `auto` among all hosts with ssh-host.NAME.dispatch = yes: fewest running workers first, then the lowest load, then ssh-host.NAME.priority, then the name; a host at ssh-host.NAME.max-workers, one whose repository, commit or haetty version does not match, one that asks a question over ssh and one with a \"not now\" mark are left out, each with its reason; no queue, no retry, nothing moves later"),
            ("--dry-run", "with --host any:… or auto: choose and print the choice, start nothing"),
            ("--base BRANCH", "the base branch (default: the repository's current branch)"),
            ("--json", "print the task as JSON"),
        ],
    },
    Sub {
        name: "send",
        usage: "haetty send SESSION|TASK TEXT | --file FILE [--wait [--timeout S]] | --cancel ID | --list [--json]",
        about: "queue a message for a Claude Code tab: pasted as a program when its turn ends, never during a permission question; a message to a tab that waits in `haetty ask` is its answer",
        options: &[
            ("--file FILE", "the text from a file (- for standard input; at most 32 KiB)"),
            ("--wait", "return when it is delivered or answered (exit 0), 124 after the time limit, 1 when withdrawn"),
            ("--timeout S", "with --wait: seconds (default 110, under Claude Code's 120 s for a command)"),
            ("--cancel ID", "withdraw a message that was not delivered yet"),
            ("--list", "the messages and questions waiting"),
            ("--json", "with --list: a JSON array"),
        ],
    },
    Sub {
        name: "ask",
        usage: "haetty ask [--to SESSION|TASK] [--timeout SECONDS] QUESTION",
        about: "ask the coordinating session (or --to, or only the person) and wait: the answer is printed (exit 0); 124 at the time limit, 1 when withdrawn",
        options: &[
            ("--to SESSION|TASK", "who gets the question (default: the session that made this worker, else the person)"),
            ("--timeout SECONDS", "give up after this long (default 110, under the 120 s Claude Code gives a Bash command; for longer, also raise the tool's timeout or run it in the background)"),
        ],
    },
    Sub {
        name: "handoff",
        usage: "haetty handoff [--to new-tab|new-window|worktree] [--model MODEL] [--summary FILE] [--host HOST|any:HOST,HOST|auto] [--repo DIR] [--dry-run]",
        about: "hand this session's work to a new one: it writes a summary (what was done, what is left, the files, the end condition), and a new session starts with it; its report: haetty wait worker ID",
        options: &[
            ("--to WHERE", "new-tab (default; detached until opened from the sidebar), new-window, or worktree (a task on a new branch)"),
            ("--model MODEL", "Claude Code's --model for the new session"),
            ("--summary FILE", "the summary is written: start the new session now"),
            ("--host HOST", "start it on that machine: the summary is sent on standard input to its haetty (new-tab or worktree)"),
            ("--repo DIR", "the folder to start from (with --host a path on that machine; default ~/projects/NAME)"),
            ("--dry-run", "with --host any:HOST,HOST or auto: choose and print the choice, start nothing (the rule is that of task new)"),
        ],
    },
    Sub {
        name: "merge",
        usage: "haetty merge TASK",
        about: "bring a finished task's branch into its base branch: rebase it onto the base (a conflict aborts the rebase and changes nothing), run the config file's `merge-gate` in the task's worktree when one is set, then fast-forward the base; a failed gate leaves the base where it was; never pushes, forces or deletes a branch or worktree; refused while the base checkout or the task's worktree has uncommitted changes or the worker is still running",
        options: &[],
    },
    Sub {
        name: "lesson",
        usage: "haetty lesson add TEXT [--group NAME] [--incident] [--at FILE[:A-B]] [--commit HASH] | list [--json] | show ID | drop ID | move ID GROUP | encode GROUP [--model MODEL] | encoded GROUP --by CHECK [--rule N]",
        about: "notes on corrections, kept in the repository's .haetty/lessons.tsv: add one (the tab's correction candidate is attached), list them by group, hand a group to a worker that makes its check (encode), or record a check made by hand (encoded)",
        options: &[
            ("--group NAME", "the group the note belongs to; two open notes in a group ask for a check"),
            ("--incident", "an incident that cannot be undone or touched the real environment: one note asks for a check"),
            ("--at FILE[:A-B]", "where it happened, when no candidate gives it"),
            ("--commit HASH", "the commit that shows it"),
            ("--by CHECK", "encoded: the check's name (a script, a test or a lint)"),
            ("--rule N", "encoded: the docs/RULES.md row it enforces; a row that says none is changed to name the check"),
        ],
    },
    Sub {
        name: "run",
        usage: "haetty run [--summary-lines N] -- COMMAND [ARGS...]",
        about: "run a command quietly: its output goes to a run log; the terminal gets the exit code, the error lines and the last lines",
        options: &[("--summary-lines N", "how many last lines to show (default 10)")],
    },
    Sub {
        name: "log",
        usage: "haetty log [FILE] [--grep TEXT] [--lines A:B] [--tail N]",
        about: "read a run log in parts (no FILE: the saved runs, newest first; by default the last 50 lines)",
        options: &[
            ("--grep TEXT", "only the lines containing TEXT"),
            ("--lines A:B", "only the lines A to B (1-based, inclusive)"),
            ("--tail N", "only the last N of the selected lines"),
        ],
    },
    Sub {
        name: "tokens",
        usage: "haetty tokens [--top N] [PATH...]",
        about: "token use of Claude Code sessions from their transcripts, read-only; PATH is a .jsonl file or a folder to search (default: the newest under ~/.claude/projects)",
        options: &[
            ("--top N", "how many of the largest tool results to list (default 10)"),
        ],
    },
    Sub {
        name: "install-desktop",
        usage: "haetty install-desktop",
        about: "install the desktop entry and icons (Linux; nothing to do on Windows)",
        options: &[],
    },
    Sub {
        name: "update",
        usage: "haetty update --check [--json]",
        about: "ask the release server once whether a newer version is out (README \"Updates\"); installing is done in the settings panel only",
        options: &[("--check", "ask, print what was found"), ("--json", "as JSON")],
    },
    Sub {
        name: "install-layout",
        usage: "haetty install-layout put|activate NAME|list|prune --opt DIR [--name V --ref R --commit C --source S -- FILE...] [--keep N]",
        about: "the installed layout's operations for tools/install-stable.sh: put a read-only version folder, activate one, list, prune (it downloads nothing)",
        options: &[("--opt DIR", "the versions folder (~/.local/opt/haetty)"), ("--keep N", "prune: older versions kept")],
    },
    Sub {
        name: "release-manifest",
        usage: "haetty release-manifest --version V --commit C --built DATE --protocol N [--min-update-from V] [--notes FILE] --asset TARGET=PATH:FILES ...",
        about: "write a release's manifest.json, for tools/release.sh",
        options: &[],
    },
    Sub {
        name: "completions",
        usage: "haetty completions bash|zsh|fish|powershell",
        about: "print a shell completion script",
        options: &[],
    },
    Sub {
        name: "hook",
        usage: "haetty hook EVENT",
        about: "run by Claude Code for its hooks (reads stdin, never prints)",
        options: &[],
    },
    Sub {
        name: "statusline",
        usage: "haetty statusline",
        about: "run by Claude Code for its status line (never prints)",
        options: &[],
    },
];

pub const RESERVED: &[&str] = &["run", "headless"];
pub const SHELLS: &[&str] = &["bash", "zsh", "fish", "powershell"];

fn opt_lines(opts: &[(&str, &str)]) -> String {
    let w = opts.iter().map(|(o, _)| o.chars().count()).max().unwrap_or(0);
    opts.iter().map(|(o, d)| format!("  {o:<w$}  {d}\n")).collect()
}

pub fn main_help() -> String {
    let w = SUBS.iter().map(|s| s.name.len()).max().unwrap_or(0);
    let subs: String = SUBS.iter().map(|s| format!("  {:<w$}  {}\n", s.name, s.about.replace('`', ""))).collect();
    format!(
        "usage: haetty [gui] [OPTIONS] [--] [PROGRAM [ARGS...]]\n       haetty SUBCOMMAND [ARGS...]   (haetty SUBCOMMAND --help)\n\n\
         Open a haetty window running PROGRAM (default: your shell).\n\n\
         options:\n{}\n\
         settings (--KEY VALUE or --KEY=VALUE; the same keys go in the config file):\n{}\n\
         subcommands:\n{subs}  reserved: {}\n\n\
         To run a program named like a subcommand: haetty [OPTIONS] -- NAME [ARGS...]",
        opt_lines(GUI_OPTIONS),
        crate::config::help_lines(),
        RESERVED.join(", ")
    )
}

pub fn sub_help(name: &str) -> Option<String> {
    if name == "gui" {
        return Some(main_help());
    }
    let s = SUBS.iter().find(|s| s.name == name)?;
    let mut opts = s.options.to_vec();
    opts.push(("--help, -h", "this help"));
    let t = format!("usage: {}\n\n{}.\n\noptions:\n{}", s.usage, capital(&s.about.replace('`', "")), opt_lines(&opts));
    Some(t)
}

fn capital(s: &str) -> String {
    let mut c = s.chars();
    c.next().map(|f| f.to_uppercase().chain(c).collect()).unwrap_or_default()
}

fn words(opts: &[(&str, &str)]) -> Vec<String> {
    opts.iter()
        .flat_map(|(o, _)| o.split(", ").map(|w| w.split(' ').next().unwrap_or("").to_string()))
        .filter(|w| !w.is_empty())
        .collect()
}

fn top_words() -> Vec<String> {
    let mut v: Vec<String> = SUBS.iter().map(|s| s.name.to_string()).collect();
    v.extend(words(GUI_OPTIONS));
    v.extend(SETTINGS.iter().filter(|r| r.cli).map(|r| format!("--{}", r.key)));
    v
}

fn gui_words() -> Vec<String> {
    top_words().into_iter().filter(|w| w.starts_with('-')).collect()
}

fn sub_words(s: &Sub) -> Vec<String> {
    if s.name == "completions" {
        return SHELLS.iter().map(|x| x.to_string()).collect();
    }
    let mut v = words(s.options);
    v.extend(["--help".to_string(), "-h".to_string()]);
    v
}

pub fn completions(shell: &str) -> Option<String> {
    let subs: Vec<&Sub> = SUBS.iter().filter(|s| s.name != "gui").collect();
    Some(match shell {
        "bash" => {
            let mut cases = String::new();
            for s in &subs {
                cases.push_str(&format!("        {}) words=\"{}\" ;;\n", s.name, sub_words(s).join(" ")));
            }
            format!(
                "# haetty completion for bash. Load it with\n#   eval \"$(haetty completions bash)\"\n\
                 # (e.g. in ~/.bashrc), or save it as ~/.local/share/bash-completion/completions/haetty.\n\
                 _haetty() {{\n    local cur=${{COMP_WORDS[COMP_CWORD]}} words\n    if [ \"$COMP_CWORD\" -eq 1 ]; then\n        words=\"{}\"\n    else\n        case \"${{COMP_WORDS[1]}}\" in\n{cases}        *) words=\"{}\" ;;\n        esac\n    fi\n    COMPREPLY=($(compgen -W \"$words\" -- \"$cur\"))\n}}\ncomplete -o default -F _haetty haetty\n",
                top_words().join(" "),
                gui_words().join(" ")
            )
        }
        "zsh" => {
            let mut cases = String::new();
            for s in &subs {
                cases.push_str(&format!("    {}) w=({}) ;;\n", s.name, sub_words(s).join(" ")));
            }
            format!(
                "#compdef haetty\n# haetty completion for zsh. Save it as _haetty in a folder of $fpath, or load it with\n\
                 #   eval \"$(haetty completions zsh)\"   (after compinit, e.g. in ~/.zshrc)\n\
                 _haetty() {{\n  local -a w\n  if (( CURRENT == 2 )); then\n    w=({})\n  else\n    case $words[2] in\n{cases}    *) w=({}) ;;\n    esac\n  fi\n  compadd -- $w\n  [[ $words[2] == (completions|status|events|screen|daemon|install-desktop|hook|statusline) ]] || _files\n}}\n\
                 if [[ $zsh_eval_context[-1] == loadautofunc ]]; then\n  _haetty \"$@\"\nelse\n  compdef _haetty haetty\nfi\n",
                top_words().join(" "),
                gui_words().join(" ")
            )
        }
        "fish" => {
            let mut t = String::from(
                "# haetty completion for fish. Save it as ~/.config/fish/completions/haetty.fish, or load it with\n#   haetty completions fish | source\n",
            );
            for s in &subs {
                t.push_str(&format!(
                    "complete -c haetty -n __fish_use_subcommand -f -a {} -d '{}'\n",
                    s.name,
                    s.about.replace(['`', '\''], "")
                ));
            }
            for w in gui_words() {
                if let Some(l) = w.strip_prefix("--") {
                    t.push_str(&format!("complete -c haetty -n __fish_use_subcommand -l {l}\n"));
                } else if let Some(sh) = w.strip_prefix('-') {
                    t.push_str(&format!("complete -c haetty -n __fish_use_subcommand -s {sh}\n"));
                }
            }
            for s in &subs {
                for w in sub_words(s) {
                    let n = format!("'__fish_seen_subcommand_from {}'", s.name);
                    if s.name == "completions" {
                        t.push_str(&format!("complete -c haetty -n {n} -f -a {w}\n"));
                    } else if let Some(l) = w.strip_prefix("--") {
                        t.push_str(&format!("complete -c haetty -n {n} -l {l}\n"));
                    } else if let Some(sh) = w.strip_prefix('-') {
                        t.push_str(&format!("complete -c haetty -n {n} -s {sh}\n"));
                    }
                }
            }
            t
        }
        "powershell" => {
            let q = |v: Vec<String>| v.iter().map(|w| format!("'{w}'")).collect::<Vec<_>>().join(", ");
            let mut cases = String::new();
            for s in &subs {
                cases.push_str(&format!("            '{}' {{ @({}) }}\n", s.name, q(sub_words(s))));
            }
            format!(
                "# haetty completion for PowerShell. Load it with\n#   haetty completions powershell | Out-String | Invoke-Expression\n# (e.g. in $PROFILE).\n\
                 Register-ArgumentCompleter -Native -CommandName haetty, haetty.exe -ScriptBlock {{\n    param($wordToComplete, $commandAst, $cursorPosition)\n    $w = @($commandAst.CommandElements | ForEach-Object {{ $_.ToString() }})\n    $n = $w.Count\n    if ($wordToComplete -eq '') {{ $n++ }}\n    $c = if ($n -le 2) {{ @({}) }} else {{\n        switch ($w[1]) {{\n{cases}            default {{ @({}) }}\n        }}\n    }}\n    $c | Where-Object {{ $_ -like \"$wordToComplete*\" }} | ForEach-Object {{\n        [System.Management.Automation.CompletionResult]::new($_, $_, 'ParameterValue', $_)\n    }}\n}}\n",
                q(top_words()),
                q(gui_words())
            )
        }
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn help_names_every_subcommand_and_setting() {
        let h = main_help();
        assert!(h.starts_with("usage: haetty"));
        for s in SUBS {
            assert!(h.contains(&format!("  {} ", s.name)), "{} missing from --help", s.name);
            let sh = sub_help(s.name).unwrap();
            assert!(sh.starts_with("usage: ") && sh.contains("--help"), "{sh}");
            for (o, _) in s.options {
                assert!(sh.contains(o), "{o} missing from {} --help", s.name);
            }
        }
        for r in SETTINGS {
            assert!(h.contains(r.key), "setting {} missing from --help", r.key);
        }
        assert!(sub_help("nope").is_none());
    }

    #[test]
    fn completions_know_every_subcommand_option_and_setting() {
        for sh in SHELLS {
            let c = completions(sh).unwrap();
            for s in SUBS.iter().filter(|s| s.name != "gui") {
                assert!(c.contains(s.name), "{sh}: {}", s.name);
                for w in words(s.options) {
                    let w = w.trim_start_matches('-');
                    assert!(c.contains(w), "{sh}: {} {w}", s.name);
                }
            }
            for k in ["font-size", "worker-command", "observe-new-tabs", "minimum-contrast"] {
                assert!(c.contains(k), "{sh}: --{k}");
            }
        }
        assert!(completions("tcsh").is_none());
    }
}
