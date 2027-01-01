use std::time::{Duration, Instant};

use haetty_proto::query::{Answer, Collected, GitAnswer, GitScope, Query, Task};
use haetty_proto::Client;
use winit::event_loop::EventLoopProxy;

use super::app_tabat::{tab_of, TabAt};
use super::{UserEvent, Win};

const ASK_WAIT: Duration = Duration::from_secs(8);
pub(super) const TOKENS_EVERY: Duration = Duration::from_secs(2);

pub(super) fn answers_to(client: &Client, proxy: &EventLoopProxy<UserEvent>, host: Option<String>) {
    super::app_sudo::asks_to(client, proxy, host.clone());
    let proxy = proxy.clone();
    let refusals = proxy.clone();
    client.on_answer(move |_, a| {
        let _ = proxy.send_event(UserEvent::Answer(host.clone(), Box::new(a)));
    });
    client.on_denied(move |what| {
        let taken = refusal_hint(what).is_some();
        if taken {
            let _ = refusals.send_event(UserEvent::Refused(what.to_string()));
        }
        taken
    });
}

pub(super) fn refusal_hint(what: &str) -> Option<String> {
    (what == haetty_cc::orch::NOT_RUNNING).then(|| format!("not sent: {what}"))
}

impl Win {
    pub(super) fn host_of(&self, i: usize) -> Option<String> {
        self.tabs.get(i)?.remote.as_ref().map(|r| r.host.clone())
    }

    pub(super) fn local_tasks(&self) -> Vec<Task> {
        match self.client.ask(Query::ListTasks, ASK_WAIT) {
            Ok(Answer::Tasks(v)) => v,
            Ok(other) => {
                log::warn!("tasks: no list ({})", answer_name(&other));
                vec![]
            }
            Err(e) => {
                log::warn!("tasks: {e}");
                vec![]
            }
        }
    }

    pub(super) fn ask_tab(&self, i: usize, q: Query) -> bool {
        self.client_of(i).is_some_and(|c| c.query(q).is_ok())
    }

    pub(super) fn git_files(&self, i: usize, scope: GitScope) -> Result<Collected, String> {
        let session = self.tabs[i].session.id.clone();
        let c = self.client_of(i).ok_or("the tab's machine is not connected")?;
        match c.ask(Query::GetGitDiff { session, scope }, ASK_WAIT).map_err(|e| e.to_string())? {
            Answer::GitDiff { result, .. } => match result? {
                GitAnswer::Files(c) => Ok(*c),
                GitAnswer::Summary { .. } => Err("no files in the answer".into()),
            },
            Answer::Refused { why, .. } => Err(why),
            other => Err(format!("unexpected answer {}", answer_name(&other))),
        }
    }

    fn tab_at(&self, host: &Option<String>, session: &str) -> Option<usize> {
        tab_of(&self.tabs, host, session).as_ref().map(TabAt::index)
    }

    pub(super) fn ask_tokens(&mut self, now: Instant) {
        if self.tokens_at.is_some_and(|t| now.duration_since(t) < TOKENS_EVERY) {
            return;
        }
        self.tokens_at = Some(now);
        let mut want = vec![self.active];
        for t in &self.tasks {
            if let Some(i) = self.tabs.iter().position(|x| x.task.as_ref().is_some_and(|(id, _)| *id == t.id)) {
                if !want.contains(&i) {
                    want.push(i);
                }
            }
        }
        for i in want {
            let claude = self.tabs[i].claude.as_ref().is_some_and(|c| !c.claude_session.is_empty());
            if claude {
                self.ask_tab(i, Query::GetTokens { session: self.tabs[i].session.id.clone() });
            }
        }
    }

    pub(super) fn answered(&mut self, host: Option<String>, a: Answer) {
        match a {
            Answer::Tasks(v) => {
                if let Some(h) = host {
                    if self.host_tasks.get(&h) != Some(&v) {
                        log::info!("remote {}: {} task record(s)", crate::hosts::short(&h), v.len());
                        self.host_tasks.insert(h.clone(), v);
                        self.note_host_states(&h);
                        self.recompose();
                    }
                    self.fleet_host_changed(&h, crate::fleetview::What::Tasks);
                }
            }
            Answer::Conversations { index, read, .. } => {
                if let Some(h) = &host {
                    self.host_sessions_read(h, haetty_cc::convo::Index::from_text(&index.0));
                } else {
                    let idx = haetty_cc::convo::Index::from_text(&index.0);
                    let st = haetty_cc::convo::Refresh {
                        files: read.files as usize,
                        read: read.read as usize,
                        reread: read.reread as usize,
                        bytes: read.bytes,
                    };
                    self.sessions_read(idx, st, Duration::from_millis(read.took_ms));
                }
            }
            Answer::Toolset { session, folder, toolset } => {
                if let Some(at) = tab_of(&self.tabs, &host, &session) {
                    if let Some(h) = &host {
                        log::info!(
                            "remote {}: the tab's tools came from there: {} MCP server(s), {} skill(s)",
                            crate::hosts::short(h),
                            toolset.servers.len(),
                            toolset.skills
                        );
                    }
                    self.tools_read(at, &folder, *toolset);
                    self.recompose();
                }
            }
            Answer::GitDiff { session, scope, result } if scope != GitScope::Summary => {
                if let Some(i) = self.tab_at(&host, &session) {
                    self.dock_answer(i, scope, result);
                }
            }
            Answer::GitDiff { session, result, .. } => {
                let Some(i) = self.tab_at(&host, &session) else { return };
                let t = &mut self.tabs[i];
                t.git_sum_busy = false;
                if let Ok(GitAnswer::Summary { summary, branch }) = result {
                    if t.git_sum.as_ref() != Some(&summary) || t.git_branch != branch {
                        let on =
                            host.as_deref().map(|h| format!(" (on {})", crate::hosts::short(h))).unwrap_or_default();
                        log::info!("git{on}: {} changed, {} new", summary.files.len(), summary.untracked);
                        t.git_sum = Some(summary);
                        t.git_branch = branch;
                        self.keep_last_git(i);
                        self.recompose();
                    }
                }
            }
            Answer::Lessons { session, lessons } => {
                if self.tab_at(&host, &session) == Some(self.active) {
                    let changed = self.lessons_answered(&session, lessons);
                    self.keep_last_lessons(self.active);
                    if changed {
                        self.recompose();
                    }
                }
            }
            Answer::Tokens { session, tokens } => {
                let Some(i) = self.tab_at(&host, &session) else { return };
                let key = self.tabs[i].key();
                let new = tokens.map(haetty_cc::transcript::Summary::from);
                let old = match new {
                    Some(s) => self.token_totals.insert(key, s),
                    None => self.token_totals.remove(&key),
                };
                if old != new {
                    self.recompose();
                }
            }
            Answer::Processes { session, rows, .. } if self.fleet_view.is_some() => {
                self.fleet_procs(&host, &session, Some(rows.len() as u32));
            }
            Answer::Processes { session, top, rows } => self.procs_answered(host, session, top, rows),
            Answer::Git { .. } => log::info!("git screen: unexpected answer dropped"),
            Answer::Refused { query, why } => {
                log::info!("query {}: refused ({why})", query.name());
                if let (Query::ListTasks, Some(h)) = (&query, host.as_deref()) {
                    self.fleet_refused(h, crate::fleetview::What::Tasks);
                    return;
                }
                if let (Query::ListProcesses { session }, true) = (&query, self.fleet_view.is_some()) {
                    self.fleet_procs(&host, session, None);
                    return;
                }
                if let Query::ListProcesses { session } = &query {
                    self.procs_refused(&host, session, &why);
                    return;
                }
                let Some(i) = query.session().and_then(|s| self.tab_at(&host, s)) else { return };
                match query {
                    Query::GetToolset { .. } => self.tabs[i].tools_busy = false,
                    Query::GetGitDiff { .. } => self.tabs[i].git_sum_busy = false,
                    _ => {}
                }
            }
        }
    }
}

fn answer_name(a: &Answer) -> &'static str {
    match a {
        Answer::Tasks(_) => "Tasks",
        Answer::Conversations { .. } => "Conversations",
        Answer::Toolset { .. } => "Toolset",
        Answer::GitDiff { .. } => "GitDiff",
        Answer::Lessons { .. } => "Lessons",
        Answer::Tokens { .. } => "Tokens",
        Answer::Processes { .. } => "Processes",
        Answer::Refused { .. } => "Refused",
        Answer::Git { .. } => "Git",
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn only_the_refusal_for_a_claude_that_is_not_running_becomes_a_hint() {
        assert_eq!(
            super::refusal_hint(haetty_cc::orch::NOT_RUNNING).as_deref(),
            Some("not sent: claude is not running in that tab")
        );
        assert_eq!(super::refusal_hint("Write while the turn runs"), None);
    }
}
