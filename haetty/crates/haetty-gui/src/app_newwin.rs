use super::{TabSpec, Win};

impl Win {
    pub(super) fn new_window(&mut self) {
        let (shell, note) = self.new_tab_shell();
        let cwd = self.new_tab_folder(None, false);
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
