use haetty_proto::client::{
    SUDO_HOST_NAME, SUDO_NOT_WINDOWS, SUDO_NO_HOST, SUDO_NO_SSH, SUDO_WINDOWS_HOST, SUDO_WORDS,
};
use haetty_proto::wire::Secret as Hidden;

use super::target;
use crate::keychain::Label;

pub const KEYS: &str = "touch the key to run · Esc: refuse";

pub const NO_ITEM: &str = haetty_proto::client::NO_SUDO_FIT;

pub const TOO_LONG: &str = "the command is too long to show";
const TAB_NAME: &str = "the host of this tab is not a name haetty sudo takes";
const NO_FOLDER: &str = "the folder of the request cannot be shown as a path of that host";
const NO_STORE: &str = "the password store has not been made";
const USERS_OF_THAT_HOST: &str = "more than one sudo user is stored for that host; name one with --host USER@HOST";
const THAT_HOST: &str = "that host";

const MAX_WORD: usize = 4096;

pub struct Asked<'a> {
    pub host: Option<&'a str>,
    pub link: Option<&'a str>,
    pub windows_host: bool,
    pub words: &'a [String],
    pub cwd: Option<&'a str>,
    pub items: Option<&'a [(String, bool)]>,
    pub machine: Option<Unfit>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unfit {
    Words,
    HostName,
    NotWindows,
    NoSsh,
    NoHost,
    TabName,
    WindowsHost,
    Folder,
    NoStore,
    NoItem,
    Users,
    NotBound,
}

impl Unfit {
    pub fn says(self) -> &'static str {
        match self {
            Unfit::Words => SUDO_WORDS,
            Unfit::HostName => SUDO_HOST_NAME,
            Unfit::NotWindows => SUDO_NOT_WINDOWS,
            Unfit::NoSsh => SUDO_NO_SSH,
            Unfit::NoHost => SUDO_NO_HOST,
            Unfit::WindowsHost => SUDO_WINDOWS_HOST,
            Unfit::TabName | Unfit::Folder | Unfit::NoStore | Unfit::NoItem | Unfit::Users | Unfit::NotBound => NO_ITEM,
        }
    }
}

pub struct Notice {
    full: String,
    bare: Option<String>,
}

impl Notice {
    pub fn only(text: &str) -> Notice {
        Notice { full: text.to_string(), bare: None }
    }

    fn about(host: Option<&str>, say: impl Fn(&str) -> String) -> Notice {
        match host {
            Some(host) => Notice { full: say(host), bare: Some(say(THAT_HOST)) },
            None => Notice::only(&say(THAT_HOST)),
        }
    }

    pub fn rows(&self, cols: usize) -> Option<Vec<Row>> {
        let fit = |text: &str| {
            let row = Row::right(vec![(Tone::Dim, text.to_string())]);
            row.fits(cols).then(|| vec![row])
        };
        fit(&self.full).or_else(|| self.bare.as_deref().and_then(fit))
    }
}

impl Unfit {
    pub fn shows(self, a: &Asked<'_>) -> Notice {
        let named = a.host.or(a.link).and_then(|named| target(named).ok());
        let user = named.and_then(|(user, _)| user);
        let host = named.and_then(|(_, host)| host_word(host));
        let host = host.as_deref();
        match self {
            Unfit::Words | Unfit::HostName | Unfit::NotWindows | Unfit::NoSsh | Unfit::NoHost => {
                Notice::only(self.says())
            }
            Unfit::TabName => Notice::only(TAB_NAME),
            Unfit::Folder => Notice::only(NO_FOLDER),
            Unfit::NoStore => Notice::only(NO_STORE),
            Unfit::WindowsHost => {
                Notice::about(host, |h| format!("sudo runs on Linux or a Mac, and {h} is set as a Windows host"))
            }
            Unfit::NoItem => match user {
                Some(user) => Notice::about(host, |h| format!("no sudo password is stored for {user} on {h}")),
                None => Notice::about(host, |h| format!("no sudo password is stored for {h}")),
            },
            Unfit::Users => match host {
                Some(h) => Notice {
                    full: format!("more than one sudo user is stored for {h}; name one with --host USER@{h}"),
                    bare: Some(USERS_OF_THAT_HOST.to_string()),
                },
                None => Notice::only(USERS_OF_THAT_HOST),
            },
            Unfit::NotBound => Notice::about(host, |h| format!("no host key is stored for {h} yet")),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Plan {
    pub user: Hidden<String>,
    pub host: String,
    pub cwd: Hidden<Option<String>>,
    pub words: Hidden<Vec<String>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    Ask,
    Strong,
    Normal,
    Dim,
}

#[derive(Clone, PartialEq, Eq)]
pub struct Row {
    pub from_left: bool,
    pub parts: Vec<(Tone, String)>,
}

impl std::fmt::Debug for Row {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Row(<{} parts>)", self.parts.len())
    }
}

impl Row {
    fn right(parts: Vec<(Tone, String)>) -> Row {
        Row { from_left: false, parts }
    }

    pub fn text(&self) -> String {
        self.parts.iter().map(|(_, t)| t.as_str()).collect()
    }

    fn fits(&self, cols: usize) -> bool {
        drawn(&self.text()) <= cols.saturating_sub(2)
    }
}

fn hidden(c: char) -> bool {
    c.is_control()
        || matches!(
            c,
            '\u{ad}'
                | '\u{34f}'
                | '\u{61c}'
                | '\u{115f}'
                | '\u{1160}'
                | '\u{17b4}'
                | '\u{17b5}'
                | '\u{180b}'..='\u{180f}'
                | '\u{200b}'..='\u{200f}'
                | '\u{2028}'..='\u{202f}'
                | '\u{205f}'..='\u{206f}'
                | '\u{2800}'
                | '\u{3000}'
                | '\u{3164}'
                | '\u{fe00}'..='\u{fe0f}'
                | '\u{feff}'
                | '\u{ffa0}'
                | '\u{fff0}'..='\u{ffff}'
                | '\u{1d173}'..='\u{1d17a}'
                | '\u{e0000}'..='\u{e0fff}'
        )
        || (c.is_whitespace() && c != ' ')
        || crate::text_width(c) == 0
}

pub fn drawn(text: &str) -> usize {
    text.chars().map(|c| crate::text_width(c).max(1)).sum()
}

fn showable(s: &str) -> bool {
    s.len() <= MAX_WORD && !s.chars().any(hidden)
}

fn bare(c: char) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '/' | ':' | '@' | '%' | '+' | ',' | '-')
}

pub fn word(w: &str) -> String {
    if !w.is_empty() && w.chars().all(bare) {
        return w.to_string();
    }
    let (mut out, mut open) = (String::new(), false);
    for c in w.chars() {
        if matches!(c, '\'' | '\\') {
            if open {
                out.push('\'');
                open = false;
            }
            out.push('\\');
            out.push(c);
        } else {
            if !open {
                out.push('\'');
                open = true;
            }
            out.push(c);
        }
    }
    if open {
        out.push('\'');
    }
    if out.is_empty() {
        out.push_str("''");
    }
    out
}

fn host_word(host: &str) -> Option<String> {
    let label = Label::parse(&format!("sudo x@{host}")).ok()?;
    Some(label.place()?.host_word())
}

fn sudo_users(items: &[(String, bool)], host: &str) -> Vec<(String, bool)> {
    let mut users: Vec<(String, bool)> = vec![];
    for (text, bound) in items.iter().filter(|(text, _)| text.starts_with("sudo ")) {
        let Ok(label) = Label::parse(text) else { continue };
        let Some(at) = label.place().filter(|at| at.host_word() == host) else { continue };
        match users.iter_mut().find(|(user, _)| user == at.user) {
            Some(known) => known.1 |= *bound,
            None => users.push((at.user.to_string(), *bound)),
        }
    }
    users
}

impl Plan {
    pub fn resolve(a: &Asked<'_>) -> Result<Plan, Unfit> {
        if a.words.first().is_none_or(String::is_empty) || !a.words.iter().all(|w| showable(w)) {
            return Err(Unfit::Words);
        }
        let own = |named: &str| target(named).ok().and_then(|(_, host)| host_word(host)).is_some();
        if a.host.is_some_and(|named| !own(named)) {
            return Err(Unfit::HostName);
        }
        if let Some(why) = a.machine {
            return Err(why);
        }
        let named = a.host.or(a.link).ok_or(Unfit::NoHost)?;
        let (user, host) = target(named).map_err(|_| Unfit::TabName)?;
        let host = host_word(host).ok_or(Unfit::TabName)?;
        if a.windows_host {
            return Err(Unfit::WindowsHost);
        }
        let cwd = match a.cwd.filter(|_| a.host.is_none()) {
            Some(dir) if dir.starts_with('/') && showable(dir) => Some(dir.to_string()),
            Some(_) => return Err(Unfit::Folder),
            None => None,
        };
        let users = sudo_users(a.items.ok_or(Unfit::NoStore)?, &host);
        let (user, bound) = match (user, users.as_slice()) {
            (Some(u), _) => users.iter().find(|(name, _)| name == u).ok_or(Unfit::NoItem)?,
            (None, [one]) => one,
            (None, []) => return Err(Unfit::NoItem),
            (None, _) => return Err(Unfit::Users),
        };
        if target(&format!("{user}@{host}")).is_err() {
            return Err(Unfit::NoItem);
        }
        if !bound {
            return Err(Unfit::NotBound);
        }
        Ok(Plan { user: Hidden(user.clone()), host, cwd: Hidden(cwd), words: Hidden(a.words.to_vec()) })
    }

    pub fn label(&self) -> String {
        format!("sudo {}@{}", self.user.0, self.host)
    }

    pub fn command(&self) -> String {
        self.words.0.iter().map(|w| word(w)).collect::<Vec<_>>().join(" ")
    }

    fn who(&self) -> String {
        format!("sudo on {} as {}", self.host, self.user.0)
    }

    fn folder(&self) -> String {
        self.cwd.0.as_deref().map(|dir| format!(" in {}", word(dir))).unwrap_or_default()
    }

    pub fn head(&self) -> String {
        format!("{}{}", self.who(), self.folder())
    }

    pub fn waiting(&self, cols: usize) -> Option<Vec<Row>> {
        self.asking(KEYS, cols)
    }

    pub fn held(&self, secs: u64, cols: usize) -> Option<Vec<Row>> {
        self.asking(&format!("a new command · the key is asked in {secs} s · Esc: refuse"), cols)
    }

    fn asking(&self, tail: &str, cols: usize) -> Option<Vec<Row>> {
        let keys = format!(" · {tail}");
        let one = Row::right(vec![
            (Tone::Ask, self.who()),
            (Tone::Normal, self.folder()),
            (Tone::Ask, ":".to_string()),
            (Tone::Strong, format!(" {}", self.command())),
            (Tone::Normal, keys.clone()),
        ]);
        if one.fits(cols) {
            return Some(vec![one]);
        }
        let top = Row::right(vec![(Tone::Ask, self.who()), (Tone::Normal, format!("{}{keys}", self.folder()))]);
        let command = Row { from_left: true, parts: vec![(Tone::Strong, self.command())] };
        (top.fits(cols) && command.fits(cols)).then(|| vec![top, command])
    }

    pub fn with(&self, state: &str, body: Tone, state_tone: Tone, cols: usize) -> Vec<Row> {
        let one = Row::right(vec![
            (body, format!("{}: {} · ", self.head(), self.command())),
            (state_tone, state.to_string()),
        ]);
        if one.fits(cols) {
            return vec![one];
        }
        let top = Row::right(vec![(body, format!("{} · ", self.head())), (state_tone, state.to_string())]);
        vec![top, Row { from_left: true, parts: vec![(body, self.command())] }]
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;

    pub fn v(s: &[&str]) -> Vec<String> {
        s.iter().map(|s| s.to_string()).collect()
    }

    pub fn texts(rows: &[Row]) -> Vec<String> {
        rows.iter().map(Row::text).collect()
    }

    pub fn shell_words(line: &str, fish: bool) -> Vec<String> {
        let (mut out, mut cur, mut open, mut quoted) = (vec![], String::new(), false, false);
        let mut it = line.chars().peekable();
        while let Some(c) = it.next() {
            match c {
                '\\' if quoted && fish && matches!(it.peek(), Some('\'' | '\\')) => {
                    cur.push(it.next().expect("the escaped character"));
                }
                '\'' if quoted => quoted = false,
                '\'' => (quoted, open) = (true, true),
                _ if quoted => cur.push(c),
                '\\' => {
                    cur.push(it.next().expect("a character after the backslash"));
                    open = true;
                }
                ' ' if open => {
                    out.push(std::mem::take(&mut cur));
                    open = false;
                }
                ' ' => {}
                _ => {
                    assert!(bare(c), "{c:?} outside quotes would mean something to a shell: {line}");
                    cur.push(c);
                    open = true;
                }
            }
        }
        assert!(!quoted, "an open quote: {line}");
        if open {
            out.push(cur);
        }
        out
    }

    pub fn bound(labels: &[&str]) -> Vec<(String, bool)> {
        labels.iter().map(|l| (l.to_string(), true)).collect()
    }

    fn asked<'a>(host: Option<&'a str>, words: &'a [String], items: &'a [(String, bool)]) -> Asked<'a> {
        Asked { host, link: None, windows_host: false, words, cwd: None, items: Some(items), machine: None }
    }

    pub fn plan(host: &str, words: &[&str]) -> Plan {
        let (words, labels) = (v(words), bound(&["sudo tester@testhost", "sudo tester@testhost:2222"]));
        Plan::resolve(&asked(Some(host), &words, &labels)).expect("a plan")
    }

    pub const AWKWARD: &[&str] = &[
        "plain",
        "two words",
        "",
        "it's",
        "'",
        "''",
        "\"double\"",
        "a;b",
        "; rm -rf /",
        "$(id)",
        "`id`",
        "$HOME",
        "${IFS}",
        "a&&b",
        "a|b",
        ">out",
        "<in",
        "*",
        "?",
        "[a-z]",
        "{a,b}",
        "~",
        "~root",
        "#comment",
        "!history",
        "back\\slash",
        "trailing\\",
        "\\",
        "\\\\'",
        ";id;",
        "-rf",
        "--",
        "--host",
        "-p",
        "haetty-sudo:",
        "VAR=value",
        "한글 낱말",
        "é",
        "a=b c",
        "(sub)",
        "%PATH%",
        "^caret",
    ];

    #[test]
    fn every_word_reads_back_as_itself_in_a_posix_shell_and_in_fish() {
        for w in AWKWARD {
            for fish in [false, true] {
                assert_eq!(shell_words(&word(w), fish), [w.to_string()], "{w:?} as {} (fish: {fish})", word(w));
            }
        }
        let all = AWKWARD.iter().map(|w| word(w)).collect::<Vec<_>>().join(" ");
        assert_eq!(shell_words(&all, false), v(AWKWARD));
        assert_eq!(shell_words(&all, true), v(AWKWARD));
        assert_eq!(word("a\\"), "'a'\\\\");
        assert_eq!(word("it's"), "'it'\\''s'");
        assert_eq!(word(""), "''");
        assert_eq!(word("\\"), "\\\\");
        assert_eq!(word("plain-word_1.2/3:4@5%6+7,8"), "plain-word_1.2/3:4@5%6+7,8");
        assert_eq!(
            shell_words("'a\\' ';id;' '\\'", false),
            ["a\\", ";id;", "\\"],
            "what the old quoting gave a posix shell"
        );
    }

    #[test]
    fn the_line_shows_the_words_as_they_are_quoted_and_names_the_keys() {
        let p = plan("testhost", &["sh", "-c", "echo \"a b\"; id -u", "it's", ""]);
        assert_eq!(p.command(), "sh -c 'echo \"a b\"; id -u' 'it'\\''s' ''");
        assert_eq!(shell_words(&p.command(), false), p.words.0);
        assert_eq!(p.label(), "sudo tester@testhost");
        let rows = p.waiting(200).expect("it fits");
        assert_eq!(
            texts(&rows),
            [format!("sudo on testhost as tester: {} · touch the key to run · Esc: refuse", p.command())]
        );
        assert_eq!(
            rows[0].parts.iter().map(|(t, _)| *t).collect::<Vec<_>>(),
            [Tone::Ask, Tone::Normal, Tone::Ask, Tone::Strong, Tone::Normal]
        );
        assert_eq!(rows[0].parts[3].1, format!(" {}", p.command()));
        let ran = p.with("ran, exit 0", Tone::Dim, Tone::Dim, 200);
        assert_eq!(texts(&ran), [format!("sudo on testhost as tester: {} · ran, exit 0", p.command())]);
        let shown = format!("{p:?}");
        assert!(!shown.contains("tester") && !shown.contains("echo") && shown.contains("testhost"), "{shown}");
    }

    #[test]
    fn a_long_command_takes_a_row_of_its_own_and_is_never_cut() {
        let p = plan("testhost", &["apt-get", "install", "--no-install-recommends", "a package with spaces", "libfoo"]);
        let command = p.command();
        let one = format!("sudo on testhost as tester: {command} · {KEYS}");
        let width = crate::ui::width(&one);
        assert_eq!(p.waiting(width + 2).map(|r| texts(&r)), Some(vec![one]));
        let two = p.waiting(width + 1).expect("two rows");
        assert_eq!(texts(&two), [format!("sudo on testhost as tester · {KEYS}"), command.clone()]);
        assert!((two[0].from_left, two[1].from_left) == (false, true));
        assert!(texts(&two).iter().all(|l| !l.contains('…')));
        let narrow = crate::ui::width(&command) + 2;
        assert_eq!(p.waiting(narrow).map(|l| l.len()), Some(2));
        assert_eq!(p.waiting(narrow - 1), None);
        assert_eq!(
            texts(&p.with("running", Tone::Normal, Tone::Normal, narrow)),
            ["sudo on testhost as tester · running".to_string(), command]
        );
    }

    #[test]
    fn a_word_with_a_character_that_takes_no_column_refuses_the_request() {
        let labels = bound(&["sudo tester@testhost"]);
        for bad in ["cafe\u{301}", "ring\u{20dd}", "\u{1100}\u{1161}", "point\u{5bf}", "\u{301}"] {
            assert!(bad.chars().any(|c| crate::text_width(c) == 0), "{bad:?}");
            for words in [v(&["echo", bad]), v(&[bad]), v(&["echo", "ok", bad, "ok"])] {
                assert_eq!(Plan::resolve(&asked(Some("testhost"), &words, &labels)), Err(Unfit::Words), "{bad:?}");
            }
        }
        for fine in ["caf\u{e9}", "\u{d55c}\u{ae00}", "\u{65e5}\u{672c}"] {
            assert!(Plan::resolve(&asked(Some("testhost"), &v(&["echo", fine]), &labels)).is_ok(), "{fine:?}");
        }
    }

    #[test]
    fn a_word_that_cannot_be_seen_as_it_is_refuses_the_request() {
        let labels = bound(&["sudo tester@testhost"]);
        for bad in [
            "line\nbreak",
            "carriage\rreturn",
            "tab\there",
            "esc\u{1b}[2K",
            "bell\u{7}",
            "nul\u{0}",
            "right\u{202e}to-left",
            "zero\u{200b}width",
            "no-break\u{a0}space",
            "wide\u{3000}space",
            "mark\u{feff}",
            "soft\u{ad}hyphen",
            "tag\u{e0041}",
            "line\u{2028}separator",
            "isolate\u{2066}",
            "filler\u{3164}",
        ] {
            for words in [v(&["echo", bad]), v(&[bad]), v(&["echo", "ok", bad, "ok"])] {
                assert_eq!(Plan::resolve(&asked(Some("testhost"), &words, &labels)), Err(Unfit::Words), "{bad:?}");
            }
        }
        for words in [v(&[]), v(&[""]), v(&["", "id"]), v(&["echo", &"x".repeat(MAX_WORD + 1)])] {
            assert_eq!(Plan::resolve(&asked(Some("testhost"), &words, &labels)), Err(Unfit::Words));
        }
        assert!(Plan::resolve(&asked(Some("testhost"), &v(&["echo", &"x".repeat(MAX_WORD)]), &labels)).is_ok());
    }

    #[test]
    fn the_user_comes_from_the_store_and_a_refusal_names_no_item() {
        let words = v(&["id"]);
        let labels =
            bound(&["sudo tester@testhost", "sudo a@two", "sudo b@two", "ssh other@three", "sudo x@testhost.example"]);
        let plan = |host: Option<&str>| Plan::resolve(&asked(host, &words, &labels));
        let who = |host: &str| plan(Some(host)).map(|p| (p.user.0, p.host));
        assert_eq!(who("testhost"), Ok(("tester".to_string(), "testhost".to_string())));
        assert_eq!(who("tester@testhost"), Ok(("tester".to_string(), "testhost".to_string())));
        assert_eq!(plan(Some("b@two")).map(|p| p.label()), Ok("sudo b@two".to_string()));
        for none in ["root@testhost", "three", "TESTHOST", "c@two", "nowhere"] {
            assert_eq!(plan(Some(none)), Err(Unfit::NoItem), "{none}");
        }
        assert_eq!(plan(Some("two")), Err(Unfit::Users), "two users and none named");
        assert_eq!(plan(None), Err(Unfit::NoHost), "a local tab names no host");
        for no_name in ["-oProxyCommand=id", "tester@-l", "--", "a,b", "testhost:0", "testhost:x"] {
            assert_eq!(plan(Some(no_name)), Err(Unfit::HostName), "{no_name}");
        }
        let no_store = Asked { items: None, ..asked(Some("testhost"), &words, &labels) };
        assert_eq!(Plan::resolve(&no_store), Err(Unfit::NoStore));
        let windows = Asked { windows_host: true, ..asked(Some("testhost"), &words, &labels) };
        assert_eq!(Plan::resolve(&windows), Err(Unfit::WindowsHost));
        let windows_unknown = Asked { windows_host: true, items: None, ..asked(Some("nowhere"), &words, &labels) };
        assert_eq!(Plan::resolve(&windows_unknown), Err(Unfit::WindowsHost), "said before the store is looked at");
        for why in [Unfit::NoSsh, Unfit::NotWindows] {
            let machine = Asked { machine: Some(why), ..asked(Some("nowhere"), &words, &labels) };
            assert_eq!(Plan::resolve(&machine), Err(why), "said before the store is looked at");
        }
        let odd = bound(&["sudo -oProxyCommand=id@testhost"]);
        assert_eq!(Plan::resolve(&asked(Some("testhost"), &words, &odd)), Err(Unfit::NoItem));
        assert_eq!(NO_ITEM, "the request cannot be confirmed in this window");
        assert!(!NO_ITEM.contains("tester") && !NO_ITEM.contains('@') && !NO_ITEM.contains("testhost"));
    }

    #[test]
    fn six_causes_are_decided_before_the_store_is_read_and_only_they_have_a_sentence_of_their_own() {
        let words = v(&["id"]);
        let labels = bound(&["sudo tester@testhost"]);
        let hidden = v(&["echo", "a\u{202e}b"]);
        let own = [
            (Asked { items: None, ..asked(Some("testhost"), &hidden, &labels) }, Unfit::Words),
            (Asked { items: None, ..asked(Some("testhost:0"), &words, &labels) }, Unfit::HostName),
            (Asked { items: None, ..asked(Some("a,b"), &words, &labels) }, Unfit::HostName),
            (
                Asked { items: None, machine: Some(Unfit::NotWindows), ..asked(Some("testhost"), &words, &labels) },
                Unfit::NotWindows,
            ),
            (
                Asked { items: None, machine: Some(Unfit::NoSsh), ..asked(Some("testhost"), &words, &labels) },
                Unfit::NoSsh,
            ),
            (Asked { items: None, ..asked(None, &words, &labels) }, Unfit::NoHost),
            (Asked { items: None, windows_host: true, ..asked(Some("testhost"), &words, &labels) }, Unfit::WindowsHost),
        ];
        for (asked, why) in &own {
            assert_eq!(Plan::resolve(asked), Err(*why), "{why:?} is found without a store");
            assert!(why.says() != NO_ITEM && haetty_proto::client::SUDO_OWN.contains(&why.says()), "{why:?}");
        }
        assert_eq!(Unfit::Words.says(), "the command cannot be shown as it would run");
        assert_eq!(Unfit::HostName.says(), "the host of the request is not a name haetty sudo takes");
        assert_eq!(Unfit::NotWindows.says(), "haetty sudo starts from a window on Windows only, for now");
        assert_eq!(Unfit::NoSsh.says(), "this machine has no system ssh");
        assert_eq!(Unfit::NoHost.says(), "sudo runs on Linux or a Mac; name a host with --host");
        assert_eq!(Unfit::WindowsHost.says(), "sudo runs on Linux or a Mac, and that host is set as a Windows host");
        for store in [Unfit::TabName, Unfit::Folder, Unfit::NoStore, Unfit::NoItem, Unfit::Users, Unfit::NotBound] {
            assert_eq!(store.says(), NO_ITEM, "{store:?}");
        }
        let bad_link = Asked { link: Some("a,b"), ..asked(None, &words, &labels) };
        assert_eq!(Plan::resolve(&bad_link), Err(Unfit::TabName), "a tab's own name is not the request's form");
        let no_machine = Asked { machine: Some(Unfit::NoSsh), ..asked(None, &words, &labels) };
        assert_eq!(Plan::resolve(&no_machine), Err(Unfit::NoSsh), "the machine is looked at before the tab");
        let both = Asked { machine: Some(Unfit::NoSsh), ..asked(Some("testhost"), &hidden, &labels) };
        assert_eq!(Plan::resolve(&both), Err(Unfit::Words), "the request's own form is looked at first");
    }

    #[test]
    fn a_request_from_a_remote_tab_is_for_that_host_in_its_folder_and_the_line_says_so() {
        let words = v(&["make", "install"]);
        let labels = bound(&["sudo tester@testhost", "sudo tester@other"]);
        let from_tab = |cwd: Option<&'static str>, host: Option<&'static str>| {
            Plan::resolve(&Asked {
                host,
                link: Some("testhost"),
                windows_host: false,
                words: &words,
                cwd,
                items: Some(&labels),
                machine: None,
            })
        };
        let p = from_tab(Some("/home/tester/my proj"), None).unwrap();
        assert_eq!(p.head(), "sudo on testhost as tester in '/home/tester/my proj'");
        assert_eq!(
            texts(&p.waiting(200).unwrap()),
            ["sudo on testhost as tester in '/home/tester/my proj': make install · touch the key to run · Esc: refuse"]
        );
        assert_eq!(from_tab(Some("/srv/app"), None).unwrap().head(), "sudo on testhost as tester in /srv/app");
        let rows = p.waiting(200).unwrap();
        assert_eq!(rows[0].parts[1], (Tone::Normal, " in '/home/tester/my proj'".to_string()));
        let two = texts(&p.waiting(95).unwrap());
        assert_eq!(
            two,
            [format!("sudo on testhost as tester in '/home/tester/my proj' · {KEYS}"), "make install".to_string()]
        );
        assert_eq!(from_tab(Some("/srv/a\\"), None).unwrap().head(), "sudo on testhost as tester in '/srv/a'\\\\");
        let named = from_tab(Some("/home/tester/proj"), Some("other")).unwrap();
        assert_eq!((named.host.as_str(), named.cwd.0.as_deref()), ("other", None));
        assert_eq!(from_tab(None, None).map(|p| p.cwd.0), Ok(None));
        for bad in ["relative/path", "C:\\Users\\x", "/tmp/a\nb", "/tmp/\u{202e}x", "/srv/cafe\u{301}", ""] {
            assert_eq!(from_tab(Some(bad), None), Err(Unfit::Folder), "{bad:?}");
        }
    }

    #[test]
    fn every_cause_in_the_store_has_a_name_of_its_own_and_none_carries_a_word_of_the_store() {
        let words = v(&["id"]);
        let items = vec![
            ("sudo tester@testhost".to_string(), true),
            ("sudo open@testhost".to_string(), false),
            ("sudo tester@openhost".to_string(), false),
            ("sudo tester@porthost:2222".to_string(), true),
            ("sudo a@two".to_string(), true),
            ("sudo b@two".to_string(), true),
            ("sudo old@oldhost:22".to_string(), false),
            ("sudo odd@a,b".to_string(), false),
            ("ssh login@sshhost".to_string(), true),
            ("passphrase id_ed25519".to_string(), false),
        ];
        let ask = |host: &'static str| Plan::resolve(&asked(Some(host), &words, &items));
        let causes = [
            ("nowhere", Unfit::NoItem),
            ("root@testhost", Unfit::NoItem),
            ("two", Unfit::Users),
            ("c@two", Unfit::NoItem),
            ("sshhost", Unfit::NoItem),
            ("login@sshhost", Unfit::NoItem),
            ("porthost", Unfit::NoItem),
            ("tester@porthost:2200", Unfit::NoItem),
            ("testhost:2222", Unfit::NoItem),
            ("TESTHOST", Unfit::NoItem),
            ("fe80::1", Unfit::HostName),
            ("a,b", Unfit::HostName),
            ("testhost", Unfit::Users),
            ("open@testhost", Unfit::NotBound),
            ("openhost", Unfit::NotBound),
            ("tester@openhost:22", Unfit::NotBound),
            ("oldhost", Unfit::NotBound),
        ];
        for (host, why) in causes {
            assert_eq!(ask(host), Err(why), "{host}");
        }
        let none = Asked { items: None, ..asked(Some("testhost"), &words, &items) };
        assert_eq!(Plan::resolve(&none), Err(Unfit::NoStore), "no store at all");
        assert_eq!(ask("tester@testhost").map(|p| p.label()), Ok("sudo tester@testhost".to_string()));
        assert_eq!(ask("tester@testhost:22").map(|p| p.host), Ok("testhost".to_string()), ":22 is not written");
        assert_eq!(std::mem::size_of::<Unfit>(), 1, "a cause is a name and holds no text of the request or the store");
    }

    #[test]
    fn a_name_that_can_be_stored_can_be_asked_for_and_one_that_cannot_be_stored_cannot() {
        let stored = |text: &str| Label::parse(&format!("sudo {text}")).is_ok_and(|l| l.place().is_some());
        let asked = |text: &str| target(text).is_ok_and(|(user, host)| user.is_some() && host_word(host).is_some());
        let long = |user: usize, host: usize, port: &str| format!("{}@{}{port}", "u".repeat(user), "h".repeat(host));
        let table = [
            ("tester@testhost".to_string(), true),
            ("tester@test-host.example".to_string(), true),
            ("_svc@10.0.0.7".to_string(), true),
            ("t.e-s_t@a_b".to_string(), true),
            ("tester@testhost:2222".to_string(), true),
            ("tester@testhost:22".to_string(), true),
            (long(64, 255, ""), true),
            (long(6, 250, ":2222"), true),
            (long(65, 8, ""), false),
            (long(6, 256, ""), false),
            (long(6, 251, ":2222"), false),
            ("tester@testhost:0".to_string(), false),
            ("tester@testhost:x".to_string(), false),
            ("tester@testhost:".to_string(), false),
            ("tester@testhost:22:22".to_string(), false),
            ("tester@_host".to_string(), false),
            ("tester@-host".to_string(), false),
            ("-l@testhost".to_string(), false),
            ("te ster@testhost".to_string(), false),
            ("tester@test host".to_string(), false),
            ("tester@a,b".to_string(), false),
            ("tester@a*b".to_string(), false),
            ("tester@a/b".to_string(), false),
            ("tester@a%b".to_string(), false),
            ("tester@serv\u{e9}r".to_string(), false),
            ("t\u{e9}ster@testhost".to_string(), false),
            ("te+ster@testhost".to_string(), false),
            ("te:ster@testhost".to_string(), false),
            ("tester@testhost;id".to_string(), false),
            ("tester@$(id)".to_string(), false),
            ("tester@fe80::1".to_string(), false),
            ("tester@a@b".to_string(), false),
            ("@testhost".to_string(), false),
            ("tester@".to_string(), false),
        ];
        for (text, both) in &table {
            assert_eq!((stored(text), asked(text)), (*both, *both), "{text}");
        }
        for v6 in ["tester@[fe80::1]", "tester@[fe80::1]:2222"] {
            assert_eq!(
                (stored(v6), asked(v6)),
                (true, false),
                "{v6}: an IPv6 address is stored in brackets and a request cannot name it yet, the one known difference"
            );
        }
    }

    #[test]
    fn the_host_word_carries_the_port_and_the_item_is_found_by_the_same_text() {
        let p = plan("testhost:2222", &["id"]);
        assert_eq!((p.host.as_str(), p.label().as_str()), ("testhost:2222", "sudo tester@testhost:2222"));
        assert_eq!(texts(&p.waiting(200).expect("it fits")), [format!("sudo on testhost:2222 as tester: id · {KEYS}")]);
        assert_eq!(
            texts(&p.with("running", Tone::Normal, Tone::Normal, 200)),
            ["sudo on testhost:2222 as tester: id · running"]
        );
        assert_eq!(plan("tester@testhost:22", &["id"]).head(), "sudo on testhost as tester");
        let words = v(&["id"]);
        let items = bound(&["sudo tester@testhost:2222"]);
        let tab = |link: &'static str| {
            Plan::resolve(&Asked {
                host: None,
                link: Some(link),
                windows_host: false,
                words: &words,
                cwd: Some("/srv/app"),
                items: Some(&items),
                machine: None,
            })
        };
        assert_eq!(
            tab("testhost:2222").map(|p| p.head()),
            Ok("sudo on testhost:2222 as tester in /srv/app".to_string())
        );
        assert_eq!(tab("testhost").map(|p| p.head()), Err(Unfit::NoItem), "a tab's short name is looked up nowhere");
    }
}
