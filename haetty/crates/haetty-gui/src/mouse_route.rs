use std::time::{Duration, Instant};

use haetty_core::MouseButton;

use crate::panes::TabId;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Overlay {
    None,
    Settings,
    Diff,
    Sessions,
    Hosts,
    Connections,
    Lessons,
    Agents,
    Processes,
    Fleet,
    Git,
    Graph,
    Palette,
    Transfers,
}

#[cfg(test)]
impl Overlay {
    pub const ALL: [Overlay; 14] = [
        Overlay::None,
        Overlay::Settings,
        Overlay::Diff,
        Overlay::Sessions,
        Overlay::Hosts,
        Overlay::Connections,
        Overlay::Lessons,
        Overlay::Agents,
        Overlay::Processes,
        Overlay::Fleet,
        Overlay::Git,
        Overlay::Graph,
        Overlay::Palette,
        Overlay::Transfers,
    ];
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Armed {
    pub title_button: bool,
    pub tab_resize: bool,
    pub link: bool,
    pub gear: bool,
    pub sidebar: bool,
    pub dragging: bool,
    pub middle_selection: bool,
    pub program_held: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Release {
    TitleButton,
    TabResize,
    DuringResize,
    Link,
    Gear,
    Sidebar,
    Selection,
    MiddleSelection,
    SettingsPanel,
    Program,
}

pub fn release(b: MouseButton, armed: Armed, open: Overlay) -> Release {
    let left = b == MouseButton::Left;
    match () {
        _ if left && armed.title_button => Release::TitleButton,
        _ if left && armed.tab_resize => Release::TabResize,
        _ if armed.tab_resize && !armed.program_held => Release::DuringResize,
        _ if left && armed.link => Release::Link,
        _ if left && armed.gear => Release::Gear,
        _ if left && armed.sidebar => Release::Sidebar,
        _ if left && armed.dragging => Release::Selection,
        _ if b == MouseButton::Middle && armed.middle_selection => Release::MiddleSelection,
        _ if open == Overlay::Settings => Release::SettingsPanel,
        _ => Release::Program,
    }
}

pub const DOUBLE: Duration = Duration::from_millis(400);

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Spot {
    Empty,
    Boundary(TabId),
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Clicks {
    last: Option<(Instant, (f64, f64), Spot)>,
}

impl Clicks {
    pub fn press(&mut self, at: Instant, pos: (f64, f64), spot: Spot, slop: f64) -> bool {
        let near = |p: (f64, f64)| (p.0 - pos.0).abs() <= slop && (p.1 - pos.1).abs() <= slop;
        let double =
            self.last.is_some_and(|(t, p, s)| s == spot && at.saturating_duration_since(t) < DOUBLE && near(p));
        self.last = if double { None } else { Some((at, pos, spot)) };
        double
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_title_bar_button_s_release_goes_to_the_button_whatever_overlay_is_open() {
        let all = Armed {
            title_button: true,
            tab_resize: true,
            link: true,
            gear: true,
            sidebar: true,
            dragging: true,
            middle_selection: true,
            program_held: true,
        };
        for open in Overlay::ALL {
            for armed in [Armed { title_button: true, ..Armed::default() }, all] {
                assert_eq!(release(MouseButton::Left, armed, open), Release::TitleButton, "{open:?} {armed:?}");
            }
        }
    }

    #[test]
    fn the_settings_panel_keeps_other_releases_from_the_program() {
        let none = Armed::default();
        assert_eq!(release(MouseButton::Left, none, Overlay::Settings), Release::SettingsPanel);
        assert_eq!(release(MouseButton::Right, none, Overlay::Settings), Release::SettingsPanel);
        assert_eq!(release(MouseButton::Left, none, Overlay::Diff), Release::Program);
        assert_eq!(release(MouseButton::Left, none, Overlay::None), Release::Program);
        let gear = Armed { gear: true, ..none };
        assert_eq!(release(MouseButton::Left, gear, Overlay::Settings), Release::Gear);
        let middle = Armed { middle_selection: true, title_button: true, ..none };
        assert_eq!(release(MouseButton::Middle, middle, Overlay::None), Release::MiddleSelection);
        assert_eq!(release(MouseButton::Right, Armed { title_button: true, ..none }, Overlay::None), Release::Program);
    }

    #[test]
    fn a_tab_resize_release_ends_the_resize_before_anything_else_but_the_title_buttons() {
        let none = Armed::default();
        let grip = Armed { tab_resize: true, dragging: true, sidebar: true, link: true, ..none };
        for open in Overlay::ALL {
            assert_eq!(release(MouseButton::Left, grip, open), Release::TabResize, "{open:?}");
        }
        assert_eq!(release(MouseButton::Right, grip, Overlay::None), Release::DuringResize, "other buttons wait");
        assert_eq!(release(MouseButton::Middle, grip, Overlay::Settings), Release::DuringResize);
        let both = Armed { title_button: true, tab_resize: true, ..none };
        assert_eq!(release(MouseButton::Left, both, Overlay::None), Release::TitleButton);
    }

    #[test]
    fn a_button_the_program_holds_since_before_the_resize_is_released_to_the_program() {
        let grip = Armed { tab_resize: true, ..Armed::default() };
        let held = Armed { program_held: true, ..grip };
        assert_eq!(release(MouseButton::Right, grip, Overlay::None), Release::DuringResize);
        assert_eq!(release(MouseButton::Right, held, Overlay::None), Release::Program);
        assert_eq!(release(MouseButton::Middle, held, Overlay::None), Release::Program);
        assert_eq!(release(MouseButton::Left, held, Overlay::None), Release::TabResize, "the grip's own button");
    }

    #[test]
    fn a_double_press_needs_the_same_spot_within_the_time_and_the_slop() {
        let t0 = Instant::now();
        let ms = |n: u64| t0 + Duration::from_millis(n);
        let mut c = Clicks::default();
        assert!(!c.press(t0, (10.0, 5.0), Spot::Empty, 4.0));
        assert!(c.press(ms(200), (12.0, 6.0), Spot::Empty, 4.0), "empty title space twice: maximize");
        assert!(!c.press(ms(300), (12.0, 6.0), Spot::Empty, 4.0), "a third press starts over");
        let mut c = Clicks::default();
        assert!(!c.press(t0, (80.0, 5.0), Spot::Boundary(7), 4.0));
        assert!(c.press(ms(150), (81.0, 5.0), Spot::Boundary(7), 4.0), "a boundary twice: automatic again");
        let mut c = Clicks::default();
        assert!(!c.press(t0, (80.0, 5.0), Spot::Boundary(7), 4.0));
        assert!(!c.press(ms(150), (80.0, 5.0), Spot::Empty, 4.0), "boundary then empty: no maximize");
        assert!(!c.press(ms(250), (80.0, 5.0), Spot::Boundary(7), 4.0), "empty then boundary: no double either");
        let mut c = Clicks::default();
        assert!(!c.press(t0, (80.0, 5.0), Spot::Boundary(7), 4.0));
        assert!(!c.press(ms(100), (80.0, 5.0), Spot::Boundary(8), 4.0), "another tab's boundary");
        let mut c = Clicks::default();
        assert!(!c.press(t0, (80.0, 5.0), Spot::Empty, 4.0));
        assert!(!c.press(ms(400), (80.0, 5.0), Spot::Empty, 4.0), "400 ms is too late");
        assert!(!c.press(ms(500), (90.0, 5.0), Spot::Empty, 4.0), "too far");
    }
}
