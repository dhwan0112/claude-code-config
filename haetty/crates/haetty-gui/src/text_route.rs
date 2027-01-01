#[derive(Clone, Copy, Debug, Default)]
pub struct Open {
    pub settings: bool,
    pub palette: bool,
    pub transfers: bool,
    pub git_field: bool,
    pub screen: bool,
    pub diff: bool,
    pub sidebar: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum To {
    Settings,
    Palette,
    Transfers,
    GitField,
    Screen,
    Nobody,
    Tab,
}

pub fn committed(o: Open) -> To {
    match () {
        _ if o.settings => To::Settings,
        _ if o.palette => To::Palette,
        _ if o.transfers => To::Transfers,
        _ if o.git_field => To::GitField,
        _ if o.screen => To::Screen,
        _ if o.diff || o.sidebar => To::Nobody,
        _ => To::Tab,
    }
}

pub fn pasted(o: Open, by_key: bool) -> To {
    match () {
        _ if o.settings || o.palette => To::Nobody,
        _ if o.transfers && by_key => To::Transfers,
        _ if o.git_field && by_key => To::GitField,
        _ if o.screen && by_key => To::Screen,
        _ if o.screen || o.diff || o.sidebar => To::Nobody,
        _ => To::Tab,
    }
}

pub fn one_line(text: &str) -> String {
    text.trim_end_matches(['\n', '\r'])
        .replace("\r\n", " ")
        .chars()
        .map(|c| if matches!(c, '\n' | '\r' | '\t') { ' ' } else { c })
        .filter(|c| !c.is_control())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_of_the_input_method_never_reaches_the_tab_behind_a_screen() {
        let screen = Open { screen: true, ..Open::default() };
        assert_eq!(committed(screen), To::Screen);
        assert_eq!(committed(Open { diff: true, sidebar: true, ..screen }), To::Screen);
        assert_eq!(committed(Open::default()), To::Tab, "with nothing over it the tab gets the text");
    }

    #[test]
    fn a_paste_never_reaches_the_tab_behind_a_screen_or_a_diff() {
        let screen = Open { screen: true, ..Open::default() };
        let diff = Open { diff: true, ..Open::default() };
        for by_key in [true, false] {
            assert_ne!(pasted(screen, by_key), To::Tab, "a screen, by key: {by_key}");
            assert_ne!(pasted(diff, by_key), To::Tab, "a diff, by key: {by_key}");
            assert_eq!(pasted(Open::default(), by_key), To::Tab, "with nothing over it the tab gets the paste");
        }
    }

    #[test]
    fn a_paste_goes_into_an_open_field_by_the_persons_key_only() {
        let form = Open { transfers: true, screen: true, ..Open::default() };
        let git = Open { git_field: true, screen: true, ..Open::default() };
        let screen = Open { screen: true, ..Open::default() };
        for (o, to) in [(form, To::Transfers), (git, To::GitField), (screen, To::Screen)] {
            assert_eq!(pasted(o, true), to);
            assert_eq!(pasted(o, false), To::Nobody);
        }
        assert_eq!(pasted(Open { sidebar: true, ..Open::default() }, true), To::Nobody);
        assert_eq!(pasted(Open { settings: true, ..screen }, true), To::Nobody);
        assert_eq!(pasted(Open { palette: true, ..screen }, true), To::Nobody);
        assert_eq!(one_line("a\r\nb\tc\u{1b}\n"), "a b c");
    }

    #[test]
    fn the_paste_action_writes_to_the_tab_in_one_arm_as_it_did() {
        let src = include_str!("app.rs").replace("\r\n", "\n");
        let f = &src[src.find("            Action::Paste => {").unwrap()..];
        let f: String = f[..f.find("            Action::DiffView => {").unwrap()].split_whitespace().collect();
        assert!(f.contains("text_route::pasted(self.text_over(),origin==Origin::Human)"));
        assert_eq!(f.matches(".paste(").count(), 1);
        let tab = &f[f.find("To::Tab=>").unwrap()..];
        assert!(tab.contains("ifself.tab().exited.is_some()||self.view_blocks(true){}elseiforigin==Origin::Program&&self.tab().asking(){"));
        assert!(tab.contains("else{self.handle().paste(origin,text);}"));
    }

    #[test]
    fn a_field_that_was_typed_into_before_still_gets_the_text() {
        let all =
            Open { settings: true, palette: true, transfers: true, git_field: true, screen: true, ..Open::default() };
        assert_eq!(committed(all), To::Settings);
        assert_eq!(committed(Open { settings: false, ..all }), To::Palette);
        assert_eq!(committed(Open { settings: false, palette: false, ..all }), To::Transfers);
        let git = Open { git_field: true, screen: true, ..Open::default() };
        assert_eq!(committed(git), To::GitField);
        for over in [Open { diff: true, ..Open::default() }, Open { sidebar: true, ..Open::default() }] {
            assert_eq!(committed(over), To::Nobody);
        }
    }

    #[test]
    fn with_no_screen_open_every_text_goes_where_it_went_before_a_question_in_the_tab_included() {
        let before = |o: Open| match () {
            _ if o.settings => To::Settings,
            _ if o.palette => To::Palette,
            _ if o.transfers => To::Transfers,
            _ if o.git_field => To::GitField,
            _ if o.diff || o.sidebar => To::Nobody,
            _ => To::Tab,
        };
        for bits in 0..64u8 {
            let on = |n: u8| bits & (1 << n) != 0;
            let o = Open {
                settings: on(0),
                palette: on(1),
                transfers: on(2),
                git_field: on(3),
                screen: false,
                diff: on(4),
                sidebar: on(5),
            };
            assert_eq!(committed(o), before(o), "{o:?}");
        }
        let src = include_str!("app.rs").replace("\r\n", "\n");
        let f = &src[src.find("To::Tab => {").unwrap()..];
        let f: String = f[..f.find("fn text_over").unwrap()].split_whitespace().collect();
        let sent = "if!self.desk_commit(&text)&&!text.is_empty()&&self.tab().exited.is_none()&&!self.focused_empty()&&!self.view_blocks(true){self.handle().key(Origin::Human,KeyInput::press(Key::Unidentified).with_text(text));}";
        assert!(f.contains(sent), "what the tab gets, and when, is as it was");
    }

    #[test]
    fn the_window_asks_for_every_screen_and_writes_to_the_tab_in_one_arm_only() {
        let src = include_str!("app.rs").replace("\r\n", "\n");
        let f = &src[src.find("    fn ime(&mut self, ime: Ime) {").unwrap()..];
        let f = &f[..f.find("\n    }\n").unwrap()];
        assert!(f.contains("text_route::committed(self.text_over())"));
        let over = &src[src.find("    fn text_over(&mut self)").unwrap()..];
        let over = &over[..over.find("\n    }\n").unwrap()];
        assert!(over.contains("let screen = self.over_terminal();") && over.contains("            screen,\n"));
        assert_eq!(f.matches(".key(Origin::Human").count(), 1);
        assert!(f.find("To::Tab =>").unwrap() < f.find(".key(Origin::Human").unwrap());
        assert!(f.find("To::Nobody =>").unwrap() < f.find("To::Tab =>").unwrap());
    }
}
