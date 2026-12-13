//! Where a mouse button's release goes. The title bar's buttons come first, as their press does (`title_press` is
//! the first check of a press): an overlay open over the terminal (settings, diff, session browser, Hosts,
//! Connections, Lessons, agent records, the palette) never keeps a title-bar button from acting.

use haetty_core::MouseButton;

/// The overlays a window can have open over its terminal.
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
    Palette,
}

#[cfg(test)]
impl Overlay {
    pub const ALL: [Overlay; 10] = [
        Overlay::None,
        Overlay::Settings,
        Overlay::Diff,
        Overlay::Sessions,
        Overlay::Hosts,
        Overlay::Connections,
        Overlay::Lessons,
        Overlay::Agents,
        Overlay::Processes,
        Overlay::Palette,
    ];
}

/// What the press before this release armed.
#[derive(Clone, Copy, Debug, Default)]
pub struct Armed {
    pub title_button: bool,
    pub link: bool,
    pub gear: bool,
    pub sidebar: bool,
    pub dragging: bool,
    pub middle_selection: bool,
}

/// The release's one destination.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Release {
    TitleButton,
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
        _ if left && armed.link => Release::Link,
        _ if left && armed.gear => Release::Gear,
        _ if left && armed.sidebar => Release::Sidebar,
        _ if left && armed.dragging => Release::Selection,
        _ if b == MouseButton::Middle && armed.middle_selection => Release::MiddleSelection,
        _ if open == Overlay::Settings => Release::SettingsPanel,
        _ => Release::Program,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_title_bar_button_s_release_goes_to_the_button_whatever_overlay_is_open() {
        let all =
            Armed { title_button: true, link: true, gear: true, sidebar: true, dragging: true, middle_selection: true };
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
}
