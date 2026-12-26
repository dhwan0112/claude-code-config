use crate::config::command_words;
use crate::newtab::Shell;
use crate::shells::Found;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ProfileDef {
    pub name: String,
    pub command: String,
    pub title: String,
    pub hidden: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Profile {
    pub name: String,
    pub title: String,
    pub shell: Shell,
    pub written: bool,
    pub default: bool,
}

impl Profile {
    pub fn words(&self) -> Vec<String> {
        let mut w = vec![self.shell.program.clone()];
        w.extend(self.shell.args.iter().cloned());
        w
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Listing {
    pub shown: Vec<Profile>,
    pub hidden: Vec<Profile>,
}

impl Listing {
    pub fn by_name(&self, name: &str) -> Option<&Profile> {
        self.shown.iter().chain(&self.hidden).find(|p| p.name.eq_ignore_ascii_case(name))
    }

    pub fn number(&self, n: u8) -> Option<&Profile> {
        self.shown.get(usize::from(n).checked_sub(1)?)
    }
}

pub fn build(defs: &[ProfileDef], order: &[String], found: &[Found]) -> Listing {
    let mut all: Vec<Profile> = vec![];
    for d in defs.iter().filter(|d| !d.command.trim().is_empty()) {
        let mut words = command_words(&d.command).into_iter();
        let Some(program) = words.next() else { continue };
        let f = found.iter().find(|f| f.name == d.name);
        all.push(Profile {
            name: d.name.clone(),
            title: if d.title.is_empty() { d.name.clone() } else { d.title.clone() },
            shell: Shell { program, args: words.collect() },
            written: true,
            default: f.is_some_and(|f| f.default),
        });
    }
    let written: Vec<String> = all.iter().map(|p| p.name.clone()).collect();
    for f in found.iter().filter(|f| !written.contains(&f.name)) {
        all.push(Profile {
            name: f.name.clone(),
            title: f.title.clone(),
            shell: f.shell.clone(),
            written: false,
            default: f.default,
        });
    }
    for p in &mut all {
        if let Some(d) = defs.iter().find(|d| d.name == p.name && !d.title.is_empty()) {
            p.title = d.title.clone();
        }
    }
    let mut ordered: Vec<Profile> = vec![];
    for name in order {
        if let Some(i) = all.iter().position(|p| p.name == *name) {
            ordered.push(all.remove(i));
        }
    }
    ordered.extend(all);
    let (hidden, shown) = ordered.into_iter().partition(|p| defs.iter().any(|d| d.name == p.name && d.hidden));
    Listing { shown, hidden }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn found(name: &str, default: bool) -> Found {
        Found { name: name.into(), title: name.into(), shell: Shell::new(format!("/usr/bin/{name}")), default }
    }

    fn def(name: &str, command: &str) -> ProfileDef {
        ProfileDef { name: name.into(), command: command.into(), ..ProfileDef::default() }
    }

    fn names(l: &Listing) -> Vec<&str> {
        l.shown.iter().map(|p| p.name.as_str()).collect()
    }

    fn list() -> Vec<Found> {
        vec![found("zsh", true), found("bash", false), found("fish", false)]
    }

    #[test]
    fn written_profiles_come_before_found_ones_and_found_keep_their_order() {
        let l = build(&[def("mine", "pwsh -NoLogo"), def("other", "/opt/x/sh")], &[], &list());
        assert_eq!(names(&l), ["mine", "other", "zsh", "bash", "fish"]);
        assert_eq!(l.shown[0].shell, Shell { program: "pwsh".into(), args: vec!["-NoLogo".into()] });
        assert!(l.shown[0].written && !l.shown[2].written);
        assert_eq!(build(&[], &[], &list()).number(1).unwrap().name, "zsh");
    }

    #[test]
    fn the_order_setting_moves_named_profiles_to_the_front_and_skips_unknown_names() {
        let order: Vec<String> = ["fish", "gone", "fish", "mine"].iter().map(|s| s.to_string()).collect();
        let l = build(&[def("mine", "x")], &order, &list());
        assert_eq!(names(&l), ["fish", "mine", "zsh", "bash"]);
        assert_eq!(l.number(1).unwrap().name, "fish");
        assert_eq!(l.number(2).unwrap().name, "mine");
        assert!(l.number(0).is_none() && l.number(5).is_none());
    }

    #[test]
    fn a_written_command_replaces_a_found_profile_of_the_same_name() {
        let l = build(&[def("bash", "/opt/bash5/bin/bash -l")], &[], &list());
        assert_eq!(names(&l), ["bash", "zsh", "fish"]);
        assert_eq!(l.shown[0].shell.program, "/opt/bash5/bin/bash");
        assert!(l.shown[0].written);
    }

    #[test]
    fn a_title_renames_and_hidden_removes_from_the_numbering_but_not_from_lookup() {
        let defs = [
            ProfileDef { name: "zsh".into(), title: "Z shell".into(), ..ProfileDef::default() },
            ProfileDef { name: "bash".into(), hidden: true, ..ProfileDef::default() },
        ];
        let l = build(&defs, &[], &list());
        assert_eq!(names(&l), ["zsh", "fish"]);
        assert_eq!(l.shown[0].title, "Z shell");
        assert_eq!(l.number(2).unwrap().name, "fish");
        assert_eq!(l.by_name("BASH").unwrap().name, "bash");
        assert!(l.by_name("nothing").is_none());
    }

    #[test]
    fn a_definition_without_a_command_and_without_a_found_profile_is_nothing() {
        let l = build(&[ProfileDef { name: "ghost".into(), title: "G".into(), ..ProfileDef::default() }], &[], &list());
        assert_eq!(names(&l), ["zsh", "bash", "fish"]);
    }
}
