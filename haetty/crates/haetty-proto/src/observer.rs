use std::io;
use std::time::Duration;

use crate::client::{first_answer, hello_limit, ConnectError};
use crate::paths::Endpoint;
use crate::transport::{dial, Dial, Stream};
use crate::wire::{
    read_msg, write_msg, ClaudeInfo, ClientMsg, DaemonMsg, LogEvent, Role, ScreenView, SessionInfo, Via, MAGIC, VERSION,
};

enum Request {
    ReadEvents { cursor: u64, follow: bool },
    GetScreen { session: String },
    ListSessions,
    GetClaude { session: String },
    ListProcesses { session: String },
}

impl From<Request> for ClientMsg {
    fn from(r: Request) -> ClientMsg {
        match r {
            Request::ReadEvents { cursor, follow } => ClientMsg::ReadEvents { cursor, follow },
            Request::GetScreen { session } => ClientMsg::GetScreen { session },
            Request::ListSessions => ClientMsg::ListSessions,
            Request::GetClaude { session } => ClientMsg::GetClaude { session },
            Request::ListProcesses { session } => {
                ClientMsg::Query { req: 1, query: crate::query::Query::ListProcesses { session } }
            }
        }
    }
}

pub struct ObserverClient {
    stream: Stream,
    pub daemon_pid: u32,
}

impl ObserverClient {
    pub fn connect(ep: &Endpoint, name: &str) -> Result<ObserverClient, ConnectError> {
        let stream = match dial(ep, Duration::from_secs(2)) {
            Dial::Connected(s) => s,
            Dial::NotRunning => return Err(ConnectError::NotRunning),
            Dial::Failed(e) => return Err(ConnectError::Io(e)),
        };
        ObserverClient::greet(stream, name, hello_limit(Role::Observe))
    }

    pub fn over(stream: Stream, name: &str) -> Result<ObserverClient, ConnectError> {
        ObserverClient::greet(stream, name, None)
    }

    fn greet(mut stream: Stream, name: &str, limit: Option<Duration>) -> Result<ObserverClient, ConnectError> {
        let hello = ClientMsg::Hello {
            magic: MAGIC,
            version: VERSION,
            role: Role::Observe,
            name: name.into(),
            via: Via::Direct,
        };
        write_msg(&mut stream, &hello)?;
        match first_answer(&mut stream, limit, crate::client::Asked::Here)? {
            DaemonMsg::Welcome { daemon_pid, .. } => Ok(ObserverClient { stream, daemon_pid }),
            DaemonMsg::Refused { reason } => Err(ConnectError::Refused(reason)),
            _ => Err(ConnectError::Refused("unexpected answer to Hello".into())),
        }
    }

    fn send(&mut self, r: Request) -> io::Result<()> {
        let m: ClientMsg = r.into();
        write_msg(&mut self.stream, &m)
    }

    fn answer<T>(&mut self, mut pick: impl FnMut(DaemonMsg) -> Option<T>) -> io::Result<T> {
        loop {
            match read_msg::<DaemonMsg>(&mut self.stream)? {
                DaemonMsg::Denied { what } => return Err(io::Error::new(io::ErrorKind::PermissionDenied, what)),
                DaemonMsg::NoSession { session } => {
                    return Err(io::Error::new(io::ErrorKind::NotFound, format!("no session {session}")))
                }
                m => {
                    if let Some(t) = pick(m) {
                        return Ok(t);
                    }
                }
            }
        }
    }

    pub fn events(&mut self, cursor: u64) -> io::Result<(Vec<LogEvent>, u64)> {
        self.send(Request::ReadEvents { cursor, follow: false })?;
        self.answer(|m| match m {
            DaemonMsg::Events { events, cursor } => Some((events, cursor)),
            _ => None,
        })
    }

    pub fn follow(&mut self, cursor: u64, mut each: impl FnMut(&LogEvent) -> bool) -> io::Result<()> {
        self.send(Request::ReadEvents { cursor, follow: true })?;
        loop {
            let m = match read_msg::<DaemonMsg>(&mut self.stream) {
                Ok(m) => m,
                Err(e) if e.kind() == io::ErrorKind::UnexpectedEof => return Ok(()),
                Err(e) => return Err(e),
            };
            if let DaemonMsg::Events { events, .. } = m {
                for e in &events {
                    if !each(e) {
                        return Ok(());
                    }
                }
            } else if let DaemonMsg::Denied { what } = m {
                return Err(io::Error::new(io::ErrorKind::PermissionDenied, what));
            }
        }
    }

    pub fn screen(&mut self, session: &str) -> io::Result<ScreenView> {
        self.send(Request::GetScreen { session: session.to_owned() })?;
        let want = session.to_owned();
        self.answer(|m| match m {
            DaemonMsg::Screen(v) if v.id == want => Some(*v),
            _ => None,
        })
    }

    pub fn sessions(&mut self) -> io::Result<Vec<SessionInfo>> {
        self.send(Request::ListSessions)?;
        let all = self.answer(|m| match m {
            DaemonMsg::Sessions(v) => Some(v),
            _ => None,
        })?;
        Ok(all.into_iter().map(|s| if s.observable { s } else { SessionInfo::reduced(s.id) }).collect())
    }

    pub fn observable_sessions(&mut self) -> io::Result<Vec<SessionInfo>> {
        Ok(self.sessions()?.into_iter().filter(|s| s.observable).collect())
    }

    pub fn processes(&mut self, session: &str) -> io::Result<(u32, Vec<crate::query::ProcessRow>)> {
        use crate::query::Answer;
        self.send(Request::ListProcesses { session: session.to_owned() })?;
        let want = session.to_owned();
        self.answer(|m| match m {
            DaemonMsg::Answer { answer: Answer::Processes { session, top, rows }, .. } if session == want => {
                Some(Ok((top, rows)))
            }
            DaemonMsg::Answer { answer: Answer::Refused { why, .. }, .. } => {
                Some(Err(io::Error::new(io::ErrorKind::PermissionDenied, why)))
            }
            _ => None,
        })?
    }

    pub fn claude(&mut self, session: &str) -> io::Result<ClaudeInfo> {
        self.send(Request::GetClaude { session: session.to_owned() })?;
        let want = session.to_owned();
        self.answer(|m| match m {
            DaemonMsg::ClaudeState { session, info } if session == want => Some(*info),
            _ => None,
        })
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn observer_cannot_build_other_messages() {
        let src = include_str!("observer.rs");
        let code = &src[..src.find("#[cfg(test)]").unwrap()];
        let used: std::collections::BTreeSet<&str> = code
            .match_indices("ClientMsg::")
            .map(|(i, _)| {
                let rest = &code[i + "ClientMsg::".len()..];
                &rest[..rest.find(|c: char| !c.is_alphanumeric()).unwrap_or(rest.len())]
            })
            .collect();
        let allowed: std::collections::BTreeSet<&str> =
            ["Hello", "ReadEvents", "GetScreen", "ListSessions", "GetClaude", "Query"].into_iter().collect();
        assert_eq!(used, allowed);
        assert!(!code.contains("RemoteHandle") && !code.contains("Origin"), "no input types");
    }
}
