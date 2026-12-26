use super::{osc7_path, Tab, TabSpec, Win};

pub(super) fn window_folder(
    active: Option<String>,
    new_tab_home: bool,
    start: Option<String>,
    home: Option<String>,
) -> Option<String> {
    crate::config::tab_folder(None, false, new_tab_home, active, start, home)
}

impl Win {
    pub(super) fn new_window(&mut self) {
        let (shell, note) = self.new_tab_shell();
        let active = if self.focused_empty() { None } else { self.tabs.get(self.active).and_then(Tab::folder) };
        let cwd = window_folder(active, self.cfg.new_tab_home, self.start_cwd(), crate::config::home_folder())
            .map(|p| osc7_path(&p));
        let spec = TabSpec {
            program: shell.program,
            args: shell.args,
            cwd: cwd.clone(),
            name: None,
            custom: false,
            once: vec![],
            plain: false,
        };
        let size = self.grid_for_new(self.is_integrated(&spec.program));
        let sid = match self.client.create(self.create_spec(&spec, cwd, size)) {
            Ok(id) => id,
            Err(e) => {
                log::error!("new window: {e}");
                self.show_hint(format!("new window failed: {e}"));
                return;
            }
        };
        if self.observe_new_tabs {
            if let Err(e) = self.client.set_observable(&sid, true) {
                log::warn!("observable {sid}: {e}");
            }
        }
        match crate::coord::open_window(&sid) {
            Ok(()) => {
                log::info!("new window for session {sid} ({})", spec.program);
                match note {
                    Some(n) => {
                        log::warn!("{n}");
                        self.show_hint(format!("opened a new window; {n}"));
                    }
                    None => self.show_hint("opened a new window".into()),
                }
            }
            Err(e) => {
                log::error!("new window: {e}");
                if let Err(c) = self.client.close(&sid) {
                    log::warn!("close session {sid}: {c}");
                }
                self.show_hint(e);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::window_folder;

    #[test]
    fn a_new_window_starts_where_a_new_tab_would() {
        let s = |p: &str| Some(p.to_string());
        assert_eq!(window_folder(s("/work/a"), false, s("/start"), s("/home/u")), s("/work/a"));
        assert_eq!(window_folder(None, false, s("/start"), s("/home/u")), s("/start"), "remote tab or empty pane");
        assert_eq!(window_folder(s("/work/a"), true, s("/start"), s("/home/u")), s("/home/u"));
        assert_eq!(window_folder(s("/work/a"), true, s("/start"), None), s("/start"));
        assert_eq!(window_folder(None, false, None, s("/home/u")), None);
    }
}
