use std::time::{Duration, Instant};

use haetty_core::{Cell, TermColors};
use winit::event::KeyEvent;

use super::{padding_style, Win};
use crate::config::{self, Config, SettingsButton};
use crate::font::Fonts;
use crate::geom::Layout;
use crate::keymap::{Action, Chord};
use crate::render::paint::Look;
use crate::render::Renderer;
use crate::settings::{Effect, SettingsPanel, Source, UpdateCmd, UpdateView};
use crate::ui;

pub const RESIZE_QUIET: Duration = Duration::from_millis(150);

struct PanelSource<'a> {
    cfg: &'a Config,
    cli: &'a [(String, String)],
    fonts: &'a mut Option<Vec<String>>,
    renderer: &'a mut dyn Renderer,
    profiles: &'a [crate::profiles::Profile],
}

impl Source for PanelSource<'_> {
    fn value(&self, key: &str) -> String {
        self.cfg.value(key).unwrap_or_default()
    }
    fn on_command_line(&self, key: &str) -> bool {
        self.cli.iter().any(|(k, _)| k == key || (k == "window-padding" && key.starts_with("window-padding-")))
    }
    fn themes(&self) -> Vec<String> {
        let mut v: Vec<String> = haetty_core::theme::Theme::builtin_names().map(str::to_string).collect();
        let dir = haetty_proto::paths::config_dir().join("themes");
        let mut own: Vec<String> = std::fs::read_dir(dir)
            .map(|rd| {
                rd.filter_map(|e| e.ok())
                    .filter(|e| e.file_type().is_ok_and(|t| t.is_file()))
                    .map(|e| e.file_name().to_string_lossy().into_owned())
                    .filter(|n| !n.starts_with('.'))
                    .collect()
            })
            .unwrap_or_default();
        own.sort();
        for n in own {
            if !v.contains(&n) {
                v.push(n);
            }
        }
        v
    }
    fn fonts(&mut self) -> Vec<String> {
        if self.fonts.is_none() {
            *self.fonts = Some(self.renderer.monospace_families());
        }
        self.fonts.clone().unwrap_or_default()
    }
    fn path(&self) -> String {
        config::file_path().display().to_string()
    }
    fn shells(&self) -> Vec<String> {
        self.profiles.iter().map(|p| p.name.clone()).collect()
    }
    fn shell_label(&self, name: &str) -> String {
        let Some(i) = self.profiles.iter().position(|p| p.name == name) else { return name.to_string() };
        let p = &self.profiles[i];
        let number = if i < 9 { format!("{}  ", i + 1) } else { "   ".to_string() };
        let mut words = vec![p.shell.program.clone()];
        words.extend(p.shell.args.iter().cloned());
        let default = if p.default { "  (default)" } else { "" };
        format!("{number}{}  {}{default}", p.name, words.join(" "))
    }
}

fn load_family(family: Option<&str>) -> Result<Fonts, String> {
    let f = Fonts::load(family)?;
    match family {
        Some(n) if !f.has_family(n) => Err(format!("no font family {n:?} on this system")),
        _ => Ok(f),
    }
}

fn live_changed(old: &Config, c: &Config) -> bool {
    old.settings_button != c.settings_button
        || old.token_status != c.token_status
        || old.clear_hint != c.clear_hint
        || old.program_colour != c.program_colour
        || old.context_window != c.context_window
        || old.notifications != c.notifications
        || old.tab_max_width != c.tab_max_width
        || old.sidebar_on != c.sidebar_on
        || old.sidebar_key_tab != c.sidebar_key_tab
}

fn reset_key(c: &mut Config, key: &str) {
    match key {
        "font-family" => c.font_family = None,
        k if haetty_core::theme::KEYS.contains(&k) => c.colors.retain(|(ck, _)| ck != k),
        k => {
            let d = Config::default().value(k).unwrap_or_default();
            let _ = c.set(k, &d);
        }
    }
}

impl Win {
    pub(super) fn toggle_settings(&mut self) {
        if self.settings_panel.is_some() {
            self.close_settings();
            return;
        }
        log::info!("settings: opened");
        self.palette = None;
        self.drop_diff();
        self.finder.refresh();
        self.refresh_update_remains();
        let mut panel = SettingsPanel::new(self.update_pending());
        if let Some(h) = config::ignored_hint(&self.ignored) {
            panel.note(h);
        }
        self.settings_panel = Some(panel);
        self.kc_refresh();
        self.full = true;
        self.recompose();
    }

    fn close_settings(&mut self) {
        if std::mem::take(&mut self.previewing) {
            self.show_theme(&self.cfg.clone());
        }
        self.settings_panel = None;
        log::info!("settings: closed");
        self.full = true;
        self.recompose();
    }

    pub(super) fn draw_settings(&mut self, g: ui::Greys) -> Option<ui::PanelGrid> {
        let (cols, rows) = self.settings_area();
        let view = self.update_view();
        let profiles = self.profile_list();
        let panel = self.settings_panel.as_mut()?;
        panel.set_update(view);
        let mut grid = vec![vec![Cell::default(); cols]; rows];
        let mut src = PanelSource {
            cfg: &self.cfg,
            cli: &self.settings,
            fonts: &mut self.font_list,
            renderer: self.renderer.as_mut(),
            profiles: &profiles,
        };
        let at = panel.draw(&mut grid, g, &mut src);
        Some((grid, at))
    }

    fn settings_area(&self) -> (usize, usize) {
        let rows = self.grid.rows.saturating_sub(self.top() + self.status_rows()) as usize;
        let cols = self.grid.cols.saturating_sub(self.panel_cols() + self.strip_cols()) as usize;
        (cols, rows)
    }

    pub(super) fn settings_key(&mut self, ev: &KeyEvent, chord: &Chord) {
        if self.keys.action(chord) == Some(Action::Settings) {
            self.close_settings();
            return;
        }
        let plain = !chord.ctrl && !chord.alt && !chord.sup;
        let text = ev.text.as_deref().filter(|t| plain && !t.chars().any(char::is_control));
        let profiles = self.profile_list();
        if self.settings_panel.as_ref().is_some_and(|p| p.group() == crate::config::Group::Updates) {
            self.refresh_update_remains();
            let view = self.update_view();
            if let Some(p) = self.settings_panel.as_mut() {
                p.set_update(view);
            }
        }
        let Some(panel) = self.settings_panel.as_mut() else { return };
        let mut src = PanelSource {
            cfg: &self.cfg,
            cli: &self.settings,
            fonts: &mut self.font_list,
            renderer: self.renderer.as_mut(),
            profiles: &profiles,
        };
        let e = panel.key(&chord.key, chord.shift, text, &mut src);
        self.settings_effect(e);
    }

    pub(super) fn settings_text(&mut self, text: &str) {
        if let Some(p) = self.settings_panel.as_mut() {
            p.commit(text);
        }
        self.recompose();
    }

    pub(super) fn settings_click(&mut self, col: u16, row: u16) {
        let (cols, rows) = self.settings_area();
        let Some(r) = row.checked_sub(self.top()).map(usize::from) else { return };
        let Some(col) = col.checked_sub(self.strip_cols()) else { return };
        if r >= rows || col as usize >= cols {
            return;
        }
        let profiles = self.profile_list();
        let Some(panel) = self.settings_panel.as_mut() else { return };
        let mut src = PanelSource {
            cfg: &self.cfg,
            cli: &self.settings,
            fonts: &mut self.font_list,
            renderer: self.renderer.as_mut(),
            profiles: &profiles,
        };
        let e = panel.click(col as usize, r, cols, rows, &mut src);
        self.settings_effect(e);
    }

    pub(super) fn settings_wheel(&mut self, notches: i32) {
        if let Some(p) = self.settings_panel.as_mut() {
            p.wheel(notches);
        }
        self.recompose();
    }

    fn settings_effect(&mut self, e: Effect) {
        match e {
            Effect::None => {}
            Effect::Close => return self.close_settings(),
            Effect::Set { key, value } => {
                let r = self.change_setting(key, value.as_deref());
                if let Some(p) = self.settings_panel.as_mut() {
                    match r {
                        Ok(note) => {
                            p.clear_error(key);
                            p.note(note);
                        }
                        Err(why) => p.set_error(key, why),
                    }
                }
                self.previewing = false;
            }
            Effect::Preview(name) => {
                let mut c = self.cfg.clone();
                c.theme = name;
                self.show_theme(&c);
                self.previewing = true;
            }
            Effect::EndPreview => {
                self.show_theme(&self.cfg.clone());
                self.previewing = false;
            }
            Effect::OpenConfigFile => {
                let path = config::file_path();
                let editor = std::env::var("EDITOR").ok().filter(|e| !e.trim().is_empty());
                match editor {
                    Some(ed) => {
                        let mut parts = ed.split_whitespace().map(str::to_string);
                        let program = parts.next().unwrap_or_default();
                        let mut args: Vec<String> = parts.collect();
                        args.push(path.display().to_string());
                        let cwd = path.parent().map(|p| p.display().to_string());
                        self.close_settings();
                        let spec = super::TabSpec { program, args, cwd, ..Default::default() };
                        if let Err(e) = self.open_spec(spec) {
                            self.show_hint(format!("the editor did not start: {e}"));
                        }
                        return;
                    }
                    None => {
                        if let Some(p) = self.settings_panel.as_mut() {
                            p.note(format!("no $EDITOR: the config file is {}", path.display()));
                        }
                    }
                }
            }
            Effect::Update(cmd) => self.update_effect(cmd),
            Effect::Keychain(cmd) => self.kc_effect(cmd),
            Effect::ReloadConfig => {
                let changed = self.reload_config(true);
                if let Some(p) = self.settings_panel.as_mut() {
                    p.note(config::reload_note("config read again", changed, &self.ignored));
                }
            }
        }
        self.recompose();
    }

    pub(super) fn change_setting(&mut self, key: &'static str, value: Option<&str>) -> Result<String, String> {
        let mut next = self.cfg.clone();
        match value {
            Some(v) => next.set(key, v)?,
            None => reset_key(&mut next, key),
        }
        let fonts = if next.font_family != self.cfg.font_family {
            Some(load_family(next.font_family.as_deref())?)
        } else {
            None
        };
        let staged = next.font_family.clone();
        let w = self.cfg_file.write(key, value)?;
        self.config_mtime = config::file_mtime();
        log::info!("settings: {key} written ({})", if value.is_some() { "a value" } else { "the default" });
        let (read, bad) = config::reread(&self.settings);
        let say = config::newly_ignored(&self.ignored, &bad);
        self.ignored = bad;
        let next = if w.changed_outside {
            config::log_ignored(&self.ignored);
            read
        } else {
            next
        };
        let fonts = if next.font_family == staged {
            fonts
        } else if next.font_family != self.cfg.font_family {
            load_family(next.font_family.as_deref()).ok()
        } else {
            None
        };
        let when = config::Setting::find(key).map(|s| s.when);
        self.apply_config(next, fonts);
        let mut note = match when {
            Some(config::When::NextStart) => format!("saved: {key} (from the next start)"),
            _ => format!("saved: {key}"),
        };
        if let Some(b) = w.backup {
            note.push_str(&format!(" · backup {}", b.file_name().map(|n| n.to_string_lossy()).unwrap_or_default()));
        }
        if w.changed_outside {
            note.push_str(" · the file had changed: read again, only this key written");
        }
        if let Some(h) = config::ignored_hint(&self.ignored).filter(|_| say) {
            note = format!("{h} · {note}");
        }
        Ok(note)
    }

    fn show_theme(&mut self, c: &Config) {
        let (theme, msgs) = c.resolve_theme(&haetty_proto::paths::config_dir());
        for m in msgs {
            log::warn!("{m} (ignored)");
        }
        let look = Look { min_contrast: c.minimum_contrast, ..Look::of(&theme) };
        if theme != self.theme {
            for t in &self.tabs {
                t.session.handle.set_colors(TermColors::of(&theme));
            }
        }
        if look != self.look {
            self.renderer.set_look(look);
        }
        self.theme = theme;
        self.look = look;
        self.full = true;
    }

    pub(super) fn use_key_set(&mut self) {
        let set = self.cfg.key_set();
        self.keys.use_set(set);
        crate::keymap::Keymap::show_set(set);
    }

    pub(super) fn apply_config(&mut self, next: Config, fonts: Option<Fonts>) -> bool {
        let old = std::mem::replace(&mut self.cfg, next);
        let c = self.cfg.clone();
        if old.key_set() != c.key_set() {
            self.use_key_set();
            self.full = true;
        }
        let (theme0, look0) = (self.theme.clone(), self.look);
        self.show_theme(&c);
        let mut changed = self.theme != theme0 || self.look != look0;
        let scale = self.window.scale_factor();
        let mut metrics = false;
        if let Some(f) = fonts {
            self.renderer.set_fonts(f);
            self.gear = if self.renderer.text_glyph('\u{2699}') { ui::GEAR } else { ui::GEAR_FALLBACK };
            log::info!("settings: fonts changed; settings button {}", if self.gear == ui::GEAR { "⚙" } else { "≡" });
            metrics = true;
        }
        if c.font_size != old.font_size {
            self.renderer.set_font_px((c.font_size * 96.0 / 72.0 * scale) as f32);
            metrics = true;
        }
        let pad = padding_style(&c, scale);
        if padding_style(&old, scale) != pad {
            self.renderer.set_padding(pad);
            metrics = true;
        }
        if metrics {
            self.layout = Layout { cell: self.renderer.cell_metrics(), padding: pad.min, balance: pad.balance };
            let grid = self.layout.grid(self.size.width, self.size.height);
            if grid != self.grid && self.size.width > 0 && self.size.height > 0 {
                log::debug!("settings: grid {}x{} -> {}x{}", self.grid.cols, self.grid.rows, grid.cols, grid.rows);
                self.grid = grid;
                self.pending_relayout = Some(Instant::now() + RESIZE_QUIET);
            }
            self.ime_at = None;
            changed = true;
        }
        if c.settings_button == SettingsButton::Never {
            self.gear_near = false;
        }
        if old.sidebar_on != c.sidebar_on {
            self.side_kinds_changed();
        }
        if (old.settings_button == SettingsButton::Always) != (c.settings_button == SettingsButton::Always) {
            self.relayout();
        }
        if old.git_strip != c.git_strip {
            log::info!("settings: git-strip {}", if c.git_strip { "auto" } else { "off" });
            self.relayout();
        }
        if old.sidebar_panel != c.sidebar_panel {
            log::info!("settings: sidebar-panel {}", if c.sidebar_panel { "on" } else { "off" });
        }
        self.panel_reload();
        self.token_status = c.token_status;
        self.clear_hint = c.clear_hint;
        self.program_colour = c.program_colour;
        if old.sidebar_fold_empty != c.sidebar_fold_empty {
            self.fold.forget();
        }
        self.context_window = c.context_window;
        self.notifications = c.notifications;
        changed |= live_changed(&old, &c);
        self.full = true;
        self.recompose();
        changed
    }

    pub(super) fn gear_place(&self) -> Option<(usize, usize)> {
        if self.cfg.settings_button == SettingsButton::Never || self.pending_start.is_some() || self.tabs.is_empty() {
            return None;
        }
        let (cols, rows) = (self.grid.cols as usize, self.grid.rows as usize);
        if cols < 4 || rows < 2 {
            return None;
        }
        let at = Some((rows - 1, cols - 1));
        if self.tab().integrated || self.panel_cols() > 0 || self.gear_row() {
            return at;
        }
        let tracking = self.tab().snap.as_ref().is_some_and(|s| s.modes.mouse_tracking);
        (self.gear_near && !tracking && self.palette.is_none() && self.diff.is_none() && self.settings_panel.is_none())
            .then_some(at)
            .flatten()
    }

    pub(super) fn gear_row(&self) -> bool {
        self.cfg.settings_button == SettingsButton::Always
    }

    pub(super) fn gear_pointer(&mut self) {
        let (col, row) = self.layout.cell_at(self.origin(), self.mouse.x, self.mouse.y, self.grid);
        let (cols, rows) = (self.grid.cols, self.grid.rows);
        let near = match self.cfg.settings_button {
            SettingsButton::Never => false,
            SettingsButton::Always => false,
            SettingsButton::Auto => col + 6 >= cols && row + 2 >= rows,
        };
        let hover = (col + 1, row + 1) == (cols, rows);
        if near != self.gear_near || hover != self.gear_hover {
            self.gear_near = near;
            self.gear_hover = hover;
            self.recompose();
        }
    }

    pub(super) fn gear_away(&mut self, left: bool) {
        let hover = self.gear_hover && !left;
        if self.gear_near || hover != self.gear_hover {
            self.gear_near = false;
            self.gear_hover = hover;
            self.recompose();
        }
    }

    pub(super) fn gear_click(&mut self) -> bool {
        let Some((r, c)) = self.gear_place() else { return false };
        let (col, row) = self.layout.cell_at(self.origin(), self.mouse.x, self.mouse.y, self.grid);
        if (row as usize, col as usize) != (r, c) {
            return false;
        }
        self.toggle_settings();
        true
    }

    pub(super) fn settle_relayout(&mut self, now: Instant) -> Option<Instant> {
        match self.pending_relayout {
            Some(t) if now >= t => {
                self.pending_relayout = None;
                self.relayout();
                None
            }
            t => t,
        }
    }

    pub(super) fn update_pending(&self) -> bool {
        self.updater.release.is_some() || self.updater.done.is_some()
    }

    pub(super) fn open_updates(&mut self) {
        if self.settings_panel.is_none() {
            self.toggle_settings();
        }
        if let Some(p) = self.settings_panel.as_mut() {
            p.show_updates();
        }
        self.recompose();
    }

    pub(super) fn update_view(&self) -> UpdateView {
        let u = &self.updater;
        let current = format!("{} ({})", env!("HAETTY_BUILD_VERSION"), env!("HAETTY_BUILD_COMMIT"));
        let latest = u
            .release
            .as_ref()
            .map(|r| format!("{} · {}", r.manifest.version, r.manifest.built.get(..10).unwrap_or("")));
        let notes =
            u.release.as_ref().map(|r| r.manifest.notes.lines().map(str::to_string).collect()).unwrap_or_default();
        let blocked = u.release.as_ref().and_then(|r| u.blocked(r));
        let last_check = if u.last.last_ms == 0 {
            "never".into()
        } else {
            let at = haetty_update::rfc3339_s(u.last.last_ms / 1000);
            format!("{} {} UTC: {}", &at[..10], &at[11..16], u.last.note)
        };
        let asking = self.tabs.iter().filter(|t| t.asking()).count();
        let working =
            self.tabs.iter().filter(|t| t.task.is_some() && t.claude.as_ref().is_some_and(|c| c.busy)).count();
        let mut warn = vec![];
        if asking > 0 {
            warn.push(format!("{asking} tab(s) wait for a permission answer"));
        }
        if working > 0 {
            warn.push(format!("{working} worker(s) are working"));
        }
        UpdateView {
            current,
            latest,
            notes,
            blocked,
            progress: u.progress.clone(),
            ready: u.done.as_ref().map(|d| d.new.clone()),
            rollback: u.rollback_target(),
            last_check,
            warn: (!warn.is_empty()).then(|| warn.join(" · ")),
            tabs: self.tabs.len(),
            note: u.note_shown(),
            remains: self.update_remains.clone(),
            daemon: self.update_daemon.clone(),
        }
    }

    pub(super) fn refresh_update_remains(&mut self) {
        let ours = haetty_proto::wire::VERSION;
        let protocol = self.updater.release.as_ref().map(|r| r.manifest.protocol);
        let asks = self.daemon_older.is_some() || protocol.is_some_and(|p| p != ours);
        let listed = if asks { self.client.list_sessions().ok() } else { Some(vec![]) };
        let live = listed.as_deref().unwrap_or_default();
        let mine: Vec<&str> = self.tabs.iter().map(|t| t.session.id.as_str()).collect();
        let listens = self.cfg.tailnet.mode != haetty_daemon::tailnet::Mode::Off;
        self.update_remains = protocol.and_then(|p| crate::updater::still_running(p, &mine, live, listens));
        self.update_daemon =
            self.daemon_older.as_deref().map(|v| crate::updater::daemon_row(v, &mine, listed.as_deref(), listens));
    }

    pub(super) fn restart_plan(&self, update: bool) -> (std::time::Duration, Vec<u32>) {
        let protocol = self.updater.release.as_ref().filter(|_| update).map(|r| r.manifest.protocol);
        let live = if protocol == Some(haetty_proto::wire::VERSION) {
            self.client.list_sessions().unwrap_or_default()
        } else {
            vec![]
        };
        let mine: Vec<&str> = self.tabs.iter().map(|t| t.session.id.as_str()).collect();
        let listens = self.cfg.tailnet.mode != haetty_daemon::tailnet::Mode::Off;
        let wait = crate::updater::restart_wait(protocol, &mine, &live, listens);
        let ending = if wait.is_zero() { crate::updater::own_programs(&mine, &live) } else { vec![] };
        (wait, ending)
    }

    fn update_effect(&mut self, cmd: UpdateCmd) {
        match cmd {
            UpdateCmd::CheckNow => {
                let url = self.cfg.update_url.clone();
                self.updater.check(&url);
            }
            UpdateCmd::Download => {
                log::info!("update: download and install chosen");
                self.updater.install(self.cfg.update_keep as usize);
            }
            UpdateCmd::Later => {
                if let Some(p) = self.settings_panel.as_mut() {
                    p.note(
                        "the new version starts with haetty's next start (all windows closed, the daemon ended)".into(),
                    );
                }
            }
            UpdateCmd::Restart => {
                log::info!("update: restart chosen");
                let previous = self.updater.done.as_ref().map(|d| d.previous.clone());
                self.restart_req = Some(previous);
            }
            UpdateCmd::RollBack => {
                let target = self.updater.rollback_target();
                match crate::updater::back_by_hand(&self.updater.form, target.as_deref()) {
                    Ok(()) => {
                        log::info!("update: rolled back by the person");
                        haetty_update::state::confirm(&crate::updater::dir());
                        self.restart_req = Some(None);
                    }
                    Err(e) => {
                        if let Some(p) = self.settings_panel.as_mut() {
                            p.note(format!("not rolled back: {e}"));
                        }
                    }
                }
            }
        }
    }

    pub(super) fn update_tick(&mut self, now: Instant) -> Option<Instant> {
        if crate::updater::confirms_now(self.updater.confirm_at, now, self.quit.is_some()) {
            haetty_update::state::confirm(&crate::updater::dir());
            log::info!("update: this version stayed up; kept");
            self.updater.confirm_at = None;
        }
        let allowed = self.cfg.update_check && crate::updater::may_check(&self.updater.form);
        if self.updater.due(now, allowed) == Some(true) {
            let url = self.cfg.update_url.clone();
            self.updater.check(&url);
        }
        [self.updater.confirm_at, self.updater.next_check].into_iter().flatten().min()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_tab_max_width_is_reported_as_a_change_on_reload() {
        let old = Config::default();
        assert!(!live_changed(&old, &old.clone()));
        let mut c = old.clone();
        c.set("tab-max-width", "20").expect("a value in range");
        assert!(live_changed(&old, &c));
    }
}
