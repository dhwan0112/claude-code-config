use haetty_proto::SessionInfo;

use super::Tab;

pub(crate) struct TabAt(usize);

impl TabAt {
    pub(super) fn index(&self) -> usize {
        self.0
    }
}

pub(super) fn tab_of(tabs: &[Tab], host: &Option<String>, session: &str) -> Option<TabAt> {
    tabs.iter().position(|t| t.session.id == session && t.remote.as_ref().map(|r| &r.host) == host.as_ref()).map(TabAt)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct WorkerAt {
    host: Option<String>,
    session: String,
}

impl WorkerAt {
    pub(crate) fn new(host: Option<String>, session: String) -> WorkerAt {
        WorkerAt { host, session }
    }

    pub(super) fn tab(&self, tabs: &[Tab]) -> Option<TabAt> {
        tab_of(tabs, &self.host, &self.session)
    }

    pub(super) fn without_a_tab<'a>(&self, detached: &'a [SessionInfo]) -> Option<&'a SessionInfo> {
        detached.iter().filter(|_| self.host.is_none()).find(|s| s.id == self.session)
    }
}

#[cfg(test)]
mod tests {
    use super::super::app_select::tests::tab_on;
    use super::*;

    #[test]
    fn a_tab_is_found_by_its_host_and_its_session() {
        let tabs = [tab_on(Some("pauli"), "s1"), tab_on(None, "s1"), tab_on(Some("pauli-lan"), "s1")];
        let at = |host: Option<&str>, id: &str| {
            let worker = WorkerAt::new(host.map(String::from), id.into()).tab(&tabs).map(|t| t.index());
            assert_eq!(tab_of(&tabs, &host.map(String::from), id).map(|t| t.index()), worker);
            worker
        };
        for (i, host) in [Some("pauli"), None, Some("pauli-lan")].into_iter().enumerate() {
            assert_eq!(at(host, "s1"), Some(i), "{host:?}");
        }
        assert_eq!(at(Some("other"), "s1"), None, "another host that names the same session");
        assert_eq!(at(None, "s2"), None);
    }

    #[test]
    fn only_a_worker_of_this_computer_is_looked_for_without_a_tab() {
        let detached = [SessionInfo::reduced("s1".into())];
        let found = |host: Option<&str>| {
            WorkerAt::new(host.map(String::from), "s1".into()).without_a_tab(&detached).map(|s| s.id.as_str())
        };
        assert_eq!(found(None), Some("s1"));
        assert_eq!(found(Some("pauli")), None);
    }
}
