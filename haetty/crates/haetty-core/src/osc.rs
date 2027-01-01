#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Progress {
    Clear,
    Normal(u8),
    Error(u8),
    Indeterminate,
    Paused(u8),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StatusState {
    Idle,
    Working,
    Done,
    Blocked,
    Error,
    Clear,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StatusKind {
    Permission,
    Question,
    Auth,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StatusApp {
    Antigravity,
    OpenCode,
    Other,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ProgramStatus {
    pub state: StatusState,
    pub kind: Option<StatusKind>,
    pub app: Option<StatusApp>,
}

impl StatusApp {
    pub fn name(self) -> &'static str {
        match self {
            StatusApp::Antigravity => "antigravity",
            StatusApp::OpenCode => "opencode",
            StatusApp::Other => "other",
        }
    }

    pub fn from_name(name: &str) -> StatusApp {
        match name {
            "antigravity" => StatusApp::Antigravity,
            "opencode" => StatusApp::OpenCode,
            _ => StatusApp::Other,
        }
    }
}

impl StatusKind {
    pub fn name(self) -> &'static str {
        match self {
            StatusKind::Permission => "permission",
            StatusKind::Question => "question",
            StatusKind::Auth => "auth",
        }
    }
}

impl ProgramStatus {
    pub fn from_names(state: &str, kind: Option<&str>, app: Option<&str>) -> Option<ProgramStatus> {
        let state = match state {
            "idle" => StatusState::Idle,
            "working" => StatusState::Working,
            "done" => StatusState::Done,
            "blocked" => StatusState::Blocked,
            "error" => StatusState::Error,
            "clear" => StatusState::Clear,
            _ => return None,
        };
        let kind = match (state, kind) {
            (StatusState::Blocked, Some("permission")) => Some(StatusKind::Permission),
            (StatusState::Blocked, Some("question")) => Some(StatusKind::Question),
            (StatusState::Blocked, Some("auth")) => Some(StatusKind::Auth),
            _ => None,
        };
        Some(ProgramStatus { state, kind, app: app.map(StatusApp::from_name) })
    }
}

impl StatusState {
    pub fn name(self) -> &'static str {
        match self {
            StatusState::Idle => "idle",
            StatusState::Working => "working",
            StatusState::Done => "done",
            StatusState::Blocked => "blocked",
            StatusState::Error => "error",
            StatusState::Clear => "clear",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OscEvent {
    Notification { title: Option<String>, body: String },
    Progress(Progress),
    ProgramStatus(ProgramStatus),
    ProgramStatusProbe,
}

const MAX_STATUS: usize = 4096;

const MAX_OSC: usize = 64 * 1024;

#[derive(Default)]
enum State {
    #[default]
    Ground,
    Esc,
    Osc,
    OscEsc,
}

#[derive(Default)]
pub struct OscScanner {
    state: State,
    buf: Vec<u8>,
    overflow: bool,
}

impl OscScanner {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn feed(&mut self, data: &[u8]) -> Vec<OscEvent> {
        let mut out = Vec::new();
        for &b in data {
            match self.state {
                State::Ground => {
                    if b == 0x1b {
                        self.state = State::Esc;
                    } else if b == 0x9d {
                    }
                }
                State::Esc => {
                    if b == b']' {
                        self.state = State::Osc;
                        self.buf.clear();
                        self.overflow = false;
                    } else if b == 0x1b {
                        self.state = State::Esc;
                    } else {
                        self.state = State::Ground;
                    }
                }
                State::Osc => match b {
                    0x07 => {
                        self.finish(&mut out);
                        self.state = State::Ground;
                    }
                    0x1b => self.state = State::OscEsc,
                    0x18 | 0x1a => self.state = State::Ground,
                    _ => self.push(b),
                },
                State::OscEsc => {
                    if b == b'\\' {
                        self.finish(&mut out);
                        self.state = State::Ground;
                    } else if b == b']' {
                        self.buf.clear();
                        self.overflow = false;
                        self.state = State::Osc;
                    } else {
                        self.state = State::Ground;
                    }
                }
            }
        }
        out
    }

    fn push(&mut self, b: u8) {
        if self.buf.len() < MAX_OSC {
            self.buf.push(b);
        } else {
            self.overflow = true;
        }
    }

    fn finish(&mut self, out: &mut Vec<OscEvent>) {
        if self.overflow {
            return;
        }
        let s = String::from_utf8_lossy(&self.buf);
        if let Some(ev) = parse(&s) {
            out.push(ev);
        }
    }
}

fn parse(s: &str) -> Option<OscEvent> {
    let (num, rest) = s.split_once(';').unwrap_or((s, ""));
    match num {
        "9" => {
            if let Some(p) = rest.strip_prefix("4;").or(if rest == "4" { Some("") } else { None }) {
                return parse_progress(p).map(OscEvent::Progress);
            }
            if let Some((first, _)) = rest.split_once(';') {
                if !first.is_empty() && first.chars().all(|c| c.is_ascii_digit()) {
                    return None;
                }
            }
            Some(OscEvent::Notification { title: None, body: rest.to_owned() })
        }
        "777" => {
            let mut parts = rest.splitn(3, ';');
            if parts.next()? != "notify" {
                return None;
            }
            let title = parts.next().unwrap_or("").to_owned();
            let body = parts.next().unwrap_or("").to_owned();
            Some(OscEvent::Notification { title: Some(title).filter(|t| !t.is_empty()), body })
        }
        "99" => {
            let (meta, payload) = rest.split_once(';')?;
            let mut part = "title";
            let mut done = true;
            for kv in meta.split(':') {
                match kv.split_once('=') {
                    Some(("p", v)) => {
                        part = if v == "body" {
                            "body"
                        } else if v == "title" {
                            "title"
                        } else {
                            "other"
                        }
                    }
                    Some(("d", "0")) => done = false,
                    Some(("e", "1")) => return None,
                    _ => {}
                }
            }
            if !done || part == "other" {
                return None;
            }
            if part == "title" {
                Some(OscEvent::Notification { title: Some(payload.to_owned()), body: String::new() })
            } else {
                Some(OscEvent::Notification { title: None, body: payload.to_owned() })
            }
        }
        "7501" => parse_status(rest),
        _ => None,
    }
}

fn parse_status(rest: &str) -> Option<OscEvent> {
    if rest.len() > MAX_STATUS {
        return None;
    }
    if rest == "?" || rest.starts_with("?:") {
        return Some(OscEvent::ProgramStatusProbe);
    }
    let (mut state, mut kind, mut app, mut id) = (None, None, None, false);
    for pair in rest.split(':') {
        let Some((k, v)) = pair.split_once('=') else { continue };
        if v.is_empty() || !v.bytes().all(|b| b.is_ascii_alphanumeric() || b"_.,+/=-".contains(&b)) {
            continue;
        }
        match k {
            "state" => state = Some(v),
            "kind" => kind = Some(v),
            "app" => app = Some(v),
            "id" => id = true,
            _ => {}
        }
    }
    if id {
        return None;
    }
    ProgramStatus::from_names(state?, kind, app).map(OscEvent::ProgramStatus)
}

fn parse_progress(p: &str) -> Option<Progress> {
    let mut it = p.split(';');
    let st: u8 = it.next().filter(|s| !s.is_empty()).map(|s| s.parse().ok()).unwrap_or(Some(0))?;
    let val: u8 = it.next().and_then(|v| v.parse::<u16>().ok()).map(|v| v.min(100) as u8).unwrap_or(0);
    Some(match st {
        0 => Progress::Clear,
        1 => Progress::Normal(val),
        2 => Progress::Error(val),
        3 => Progress::Indeterminate,
        4 => Progress::Paused(val),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn osc9_notification_bel_and_st() {
        let mut s = OscScanner::new();
        assert_eq!(
            s.feed(b"x\x1b]9;Claude needs you\x07y"),
            vec![OscEvent::Notification { title: None, body: "Claude needs you".into() }]
        );
        assert_eq!(s.feed(b"\x1b]9;done\x1b\\"), vec![OscEvent::Notification { title: None, body: "done".into() }]);
    }

    #[test]
    fn split_across_chunks() {
        let mut s = OscScanner::new();
        assert!(s.feed(b"\x1b]77").is_empty());
        assert!(s.feed(b"7;notify;Title;Bo").is_empty());
        assert_eq!(
            s.feed(b"dy\x07"),
            vec![OscEvent::Notification { title: Some("Title".into()), body: "Body".into() }]
        );
    }

    #[test]
    fn progress() {
        let mut s = OscScanner::new();
        assert_eq!(s.feed(b"\x1b]9;4;1;42\x07"), vec![OscEvent::Progress(Progress::Normal(42))]);
        assert_eq!(s.feed(b"\x1b]9;4;3\x07"), vec![OscEvent::Progress(Progress::Indeterminate)]);
        assert_eq!(s.feed(b"\x1b]9;4;0\x07"), vec![OscEvent::Progress(Progress::Clear)]);
    }

    #[test]
    fn ignores_other_osc() {
        let mut s = OscScanner::new();
        assert!(s.feed(b"\x1b]0;title\x07\x1b]8;;http://x\x1b\\link\x1b]8;;\x1b\\").is_empty());
        assert!(s.feed(b"\x1b]9;9;C:\\\\path\x07").is_empty());
    }

    #[test]
    fn program_status_7501() {
        let mut s = OscScanner::new();
        let st = |state, kind| vec![OscEvent::ProgramStatus(ProgramStatus { state, kind, app: None })];
        assert_eq!(s.feed(b"\x1b]7501;?\x1b\\"), vec![OscEvent::ProgramStatusProbe]);
        assert_eq!(
            s.feed(b"\x1b]7501;state=working:app=brew:msg=SW5zdGFsbGluZyB1cGRhdGVz\x1b\\"),
            vec![OscEvent::ProgramStatus(ProgramStatus {
                state: StatusState::Working,
                kind: None,
                app: Some(StatusApp::Other)
            })]
        );
        assert_eq!(
            s.feed(b"\x1b]7501;state=blocked:kind=permission:msg=dHJ1c3QgdGhpcyBmb2xkZXI=\x07"),
            st(StatusState::Blocked, Some(StatusKind::Permission))
        );
        assert_eq!(
            s.feed(b"\x1b]7501;kind=question:state=done\x07"),
            st(StatusState::Done, None),
            "kind only with blocked"
        );
        assert_eq!(s.feed(b"\x1b]7501;state=idle:state=error\x07"), st(StatusState::Error, None), "the last key wins");
        assert_eq!(s.feed(b"\x1b]7501;state=clear\x07"), st(StatusState::Clear, None));
        assert!(
            s.feed(b"\x1b]7501;state=working:id=build/1\x07").is_empty(),
            "a child record is not the program's own"
        );
        assert!(s.feed(b"\x1b]7501;state=sleeping\x07").is_empty());
        assert!(s.feed(b"\x1b]7501;app=x\x07").is_empty(), "state is required");
        assert!(s.feed(b"\x1b]7501;state=wor king\x07").is_empty());
        let long = format!("\x1b]7501;state=done:msg={}\x07", "A".repeat(4100));
        assert!(s.feed(long.as_bytes()).is_empty());
    }

    #[test]
    fn program_status_app() {
        let mut s = OscScanner::new();
        let app = |state, app| vec![OscEvent::ProgramStatus(ProgramStatus { state, kind: None, app })];
        assert_eq!(s.feed(b"\x1b]7501;state=idle:app=opencode\x07"), app(StatusState::Idle, Some(StatusApp::OpenCode)));
        assert_eq!(
            s.feed(b"\x1b]7501;app=opencode:state=working:msg=aGk=\x1b\\"),
            app(StatusState::Working, Some(StatusApp::OpenCode))
        );
        assert_eq!(
            s.feed(b"\x1b]7501;state=working:app=antigravity\x07"),
            app(StatusState::Working, Some(StatusApp::Antigravity))
        );
        assert_eq!(StatusApp::from_name(StatusApp::Antigravity.name()), StatusApp::Antigravity);
        assert_eq!(s.feed(b"\x1b]7501;state=done:app=brew\x07"), app(StatusState::Done, Some(StatusApp::Other)));
        assert_eq!(s.feed(b"\x1b]7501;state=done:app=OpenCode\x07"), app(StatusState::Done, Some(StatusApp::Other)));
        assert_eq!(s.feed(b"\x1b]7501;state=done:app=\x07"), app(StatusState::Done, None));
        assert_eq!(s.feed(b"\x1b]7501;state=done\x07"), app(StatusState::Done, None));
        assert_eq!(StatusApp::OpenCode.name(), "opencode");
        assert_eq!(StatusApp::from_name("opencode"), StatusApp::OpenCode);
    }

    #[test]
    fn kitty_99() {
        let mut s = OscScanner::new();
        assert_eq!(
            s.feed(b"\x1b]99;;Hello\x1b\\"),
            vec![OscEvent::Notification { title: Some("Hello".into()), body: String::new() }]
        );
        assert_eq!(
            s.feed(b"\x1b]99;p=body;World\x1b\\"),
            vec![OscEvent::Notification { title: None, body: "World".into() }]
        );
    }
}
