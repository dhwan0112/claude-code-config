use std::path::PathBuf;
use std::time::Instant;

use haetty_core::MouseButton;

use super::{UserEvent, Win};
use crate::gitstrip::{self, Content, Read, Target};
use crate::keymap::Action;
use crate::outer_layout::{self, StripArgs, CHAT_MIN_COLS, STRIP_MAX, STRIP_MIN};
use crate::panes::Panes;
use crate::ui::{Greys, StripDraw};

const OFF_HINT: &str = "the git strip is off: git-strip = auto in the config turns it on";

fn strip_need(p: &Panes, pane_min: u16) -> u16 {
    p.need_cols(pane_min.max(CHAT_MIN_COLS)).max(CHAT_MIN_COLS)
}

impl Win {
    pub(super) fn strip_cols(&self) -> u16 {
        if !self.cfg.git_strip {
            return 0;
        }
        let split = self.panes.is_split();
        let args = StripArgs {
            cols: self.grid.cols,
            side: self.panel_cols(),
            by_width: self.sidebar_narrow(),
            dock_cols: if split { 0 } else { self.dock_cols() },
            dock_holds: self.diff.is_some() && self.diff_docked && !split,
            strip: self.strip.widths.input(self.strip.shown),
            need: strip_need(&self.panes, self.min_cols()),
        };
        let Ok((width, _)) = outer_layout::strip_place(&args) else { return 0 };
        if split {
            self.strip_beside_dock(&[width, width.min(args.strip.narrow)])
        } else {
            width
        }
    }

    pub(super) fn strip_action(&mut self, a: Action) {
        if !self.cfg.git_strip {
            self.show_hint(OFF_HINT.into());
            return;
        }
        match a {
            Action::GitStripNarrow => {
                self.strip.widths.select_narrow();
                self.strip.shown = true;
            }
            Action::GitStripWide => {
                self.strip.widths.select_wide();
                self.strip.shown = true;
            }
            _ => self.strip.shown = !self.strip.shown,
        }
        log::info!("git strip: {} -> {}", a.name(), if self.strip.shown { "shown" } else { "hidden" });
        self.save_ui();
        self.relayout();
    }

    fn strip_target(&self) -> Option<Target> {
        let t = self.tabs.get(self.active)?;
        Some(Target { session: t.session.id.clone(), folder: t.place(), remote: t.remote.is_some() })
    }

    fn strip_read(&mut self, gen: u64, target: Target) {
        log::debug!("git strip: reading for session {} in {:?}", target.session, target.folder);
        let proxy = self.proxy.clone();
        let _ = std::thread::Builder::new().name("haetty-git-strip".into()).spawn(move || {
            let content = gitstrip::read(&target);
            let _ = proxy.send_event(UserEvent::Strip(Read { gen, target, content }));
        });
    }

    pub(super) fn strip_follow(&mut self) {
        if !self.cfg.git_strip {
            return;
        }
        let shown = self.strip_cols() > 0;
        let Some(target) = self.strip_target() else { return };
        if let Some(gen) = self.strip.reader.follow(Instant::now(), &target, shown) {
            self.strip_read(gen, target);
        }
    }

    pub(super) fn strip_event(&mut self) {
        if !self.cfg.git_strip {
            return;
        }
        let shown = self.strip_cols() > 0;
        let Some(target) = self.strip_target() else { return };
        if let Some(gen) = self.strip.reader.event(Instant::now(), &target, shown) {
            self.strip_read(gen, target);
        }
    }

    pub(super) fn strip_visible(&mut self) {
        let shown = self.strip_cols() > 0;
        if self.strip.reader.visibility(shown) {
            self.strip_event();
        }
    }

    pub(super) fn strip_tick(&mut self, now: Instant) -> Option<Instant> {
        self.strip.reader.due()?;
        let shown = self.strip_cols() > 0;
        let target = self.strip_target()?;
        if let Some(gen) = self.strip.reader.tick(now, &target, shown) {
            self.strip_read(gen, target);
        }
        self.strip.reader.due()
    }

    pub(super) fn strip_got(&mut self, r: Read) {
        if self.strip.reader.done(r) {
            self.recompose();
        }
    }

    fn strip_content(&self) -> Option<&Content> {
        let target = self.strip_target()?;
        self.strip.reader.content_for(&target)
    }

    pub(super) fn strip_draw(&self, g: Greys) -> Option<StripDraw> {
        let cols = self.strip_cols() as usize;
        if cols == 0 {
            return None;
        }
        let rows = (self.grid.rows as usize).saturating_sub(self.top() as usize);
        Some(StripDraw {
            cols,
            rows: gitstrip::draw(self.strip_content(), cols, rows, g),
            outline: self.strip.drag.map(|w| (w as usize).saturating_sub(1)),
        })
    }

    pub(super) fn strip_press(&mut self, b: MouseButton) -> bool {
        let width = self.strip_cols();
        if width == 0 || self.palette.is_some() {
            return false;
        }
        let (col, row) = self.pointer();
        if col >= width || row < self.top() {
            return false;
        }
        self.strip.armed = true;
        if b != MouseButton::Left {
            return true;
        }
        if col + 1 == width {
            self.strip.drag_start(width);
            self.recompose();
            return true;
        }
        let y = (row - self.top()) as usize;
        let hit: Option<(PathBuf, String)> =
            gitstrip::commit_at(self.strip_content(), y).map(|(top, id)| (top.to_path_buf(), id.to_string()));
        if let Some((top, id)) = hit {
            log::info!("git strip: a commit row opens the Git screen at its commit");
            self.open_git_at(&top, &id);
        }
        true
    }

    pub(super) fn strip_motion(&mut self) -> bool {
        if self.strip.drag.is_none() {
            return self.strip.armed;
        }
        let (col, _) = self.pointer();
        let width = (col + 1).clamp(STRIP_MIN, STRIP_MAX);
        if self.strip.drag != Some(width) {
            self.strip.drag = Some(width);
            self.recompose();
        }
        true
    }

    pub(super) fn strip_release(&mut self) -> bool {
        if !std::mem::take(&mut self.strip.armed) {
            return false;
        }
        if self.strip.drag.is_some() {
            let Some(width) = self.strip.drag_end() else {
                self.recompose();
                return true;
            };
            let before = self.strip_cols();
            self.strip.widths.drag_to(width);
            self.save_ui();
            if self.strip_cols() != before {
                log::info!("git strip: dragged to {width} columns");
                self.relayout();
            } else {
                self.recompose();
            }
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::panes::{Preset, Split};

    #[test]
    fn the_strip_keeps_eighty_columns_for_every_column_of_panes() {
        let mut one = Panes::default();
        one.add(1);
        for min in [40, 55, 80, 120, 400] {
            assert_eq!(strip_need(&one, min), outer_layout::strip_need(None, min));
            for s in [Split::Cols, Split::Rows] {
                let mut two = one.clone();
                assert!(two.split_focused(s));
                assert_eq!(strip_need(&two, min), outer_layout::strip_need(Some(s), min), "{s:?} {min}");
            }
        }
        let need = |preset| {
            let mut p = one.clone();
            assert!(p.apply(preset));
            strip_need(&p, 55)
        };
        assert_eq!(need(Preset::Columns(3)), 242);
        assert_eq!(need(Preset::Columns(4)), 323);
        assert_eq!(need(Preset::Grid), 161);
        assert_eq!(need(Preset::Rows(3)), 80);
    }
}
