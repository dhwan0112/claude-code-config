use super::app_lessons::LessonsState;
use super::Win;
use crate::sidebar::GitSummary;
use haetty_cc::convo::Index;
use haetty_cc::toolset::Toolset;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

type Place = (Option<String>, String);

#[derive(Default)]
pub(super) struct Last {
    tools: HashMap<Place, Arc<Toolset>>,
    git: HashMap<Place, (GitSummary, Option<String>)>,
    lessons: HashMap<Place, LessonsState>,
    convos: HashMap<String, (Index, u64)>,
    pub(super) found: crate::tsfind::Found,
}

pub(super) fn convos_file(host: &str) -> PathBuf {
    let name: String =
        host.chars().map(|c| if c.is_ascii_alphanumeric() || "-_.@".contains(c) { c } else { '_' }).collect();
    haetty_proto::paths::state_dir().join(format!("conversations-on-{name}.idx"))
}

impl Win {
    fn last_place(&self, i: usize) -> Option<Place> {
        Some((self.host_of(i), self.tabs.get(i)?.place()?))
    }

    pub(super) fn fill_from_last(&mut self, i: usize) {
        let Some(at) = self.last_place(i) else { return };
        let t = &mut self.tabs[i];
        if t.tools.is_none() {
            t.tools = self.last.tools.get(&at).cloned();
        }
        if t.git_sum.is_none() {
            if let Some((s, b)) = self.last.git.get(&at) {
                t.git_sum = Some(s.clone());
                t.git_branch = b.clone();
            }
        }
    }

    pub(super) fn keep_last_tools(&mut self, i: usize) {
        if let (Some(at), Some(t)) = (self.last_place(i), self.tabs[i].tools.clone()) {
            self.last.tools.insert(at, t);
        }
    }

    pub(super) fn keep_last_git(&mut self, i: usize) {
        if let (Some(at), Some(s)) = (self.last_place(i), self.tabs[i].git_sum.clone()) {
            self.last.git.insert(at, (s, self.tabs[i].git_branch.clone()));
        }
    }

    pub(super) fn last_lessons(&self, i: usize) -> Option<LessonsState> {
        self.last.lessons.get(&self.last_place(i)?).cloned()
    }

    pub(super) fn keep_host_convos(&mut self, host: &str, idx: Index) {
        if let Err(e) = idx.save(&convos_file(host)) {
            log::warn!("sessions: the list of {} not saved: {e}", crate::hosts::short(host));
        }
        self.last.convos.insert(host.to_string(), (idx, super::now_ms()));
    }

    pub(super) fn host_convos(&mut self) -> Vec<(String, Index, u64)> {
        let mut hosts: Vec<String> =
            self.cfg.ssh_hosts.iter().filter(|(_, s)| s.daemon).map(|(h, _)| h.clone()).collect();
        if self.cfg.tailnet_discover {
            let found = self.last.found.shown_hosts();
            let new: Vec<String> = found.into_iter().filter(|h| !hosts.contains(h)).collect();
            hosts.extend(new);
        }
        let mut out = vec![];
        for h in hosts {
            if !self.last.convos.contains_key(&h) {
                let f = convos_file(&h);
                let at = std::fs::metadata(&f).and_then(|m| m.modified()).ok();
                if let Some(at) = at.and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()) {
                    self.last.convos.insert(h.clone(), (Index::load(&f), at.as_millis() as u64));
                }
            }
            if let Some((idx, at)) = self.last.convos.get(&h) {
                out.push((h, idx.clone(), *at));
            }
        }
        out
    }

    pub(super) fn keep_last_lessons(&mut self, i: usize) {
        if let Some(at) = self.last_place(i) {
            self.last.lessons.insert(at, self.lessons.clone());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn places_of_two_machines_are_kept_apart() {
        let mut l = Last::default();
        let s = |n| GitSummary { top: "/r".into(), files: vec![], untracked: n };
        l.git.insert((None, "/r".into()), (s(1), None));
        l.git.insert((Some("pauli".into()), "/r".into()), (s(2), Some("main".into())));
        assert_eq!(l.git[&(None, "/r".to_string())].0.untracked, 1);
        assert_eq!(l.git[&(Some("pauli".to_string()), "/r".to_string())].0.untracked, 2);
    }
}
