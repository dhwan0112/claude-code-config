use std::io;
use std::time::Duration;

use crate::client::{first_answer, hello_limit, ConnectError};
use crate::paths::Endpoint;
use crate::transport::{dial, Dial, Stream};
use crate::wire::{read_msg, write_msg, ClientMsg, CreateSpec, DaemonMsg, Role, SessionId, Via, MAGIC, VERSION};

pub struct TaskClient {
    stream: Stream,
    next: u32,
    pub daemon_pid: u32,
}

impl TaskClient {
    pub fn connect(ep: &Endpoint, name: &str) -> Result<TaskClient, ConnectError> {
        let stream = match dial(ep, Duration::from_secs(2)) {
            Dial::Connected(s) => s,
            Dial::NotRunning => return Err(ConnectError::NotRunning),
            Dial::Failed(e) => return Err(ConnectError::Io(e)),
        };
        TaskClient::greet(stream, name, hello_limit(Role::Task))
    }

    pub fn over(stream: Stream, name: &str) -> Result<TaskClient, ConnectError> {
        TaskClient::greet(stream, name, None)
    }

    fn greet(mut stream: Stream, name: &str, limit: Option<Duration>) -> Result<TaskClient, ConnectError> {
        let hello =
            ClientMsg::Hello { magic: MAGIC, version: VERSION, role: Role::Task, name: name.into(), via: Via::Direct };
        write_msg(&mut stream, &hello)?;
        match first_answer(&mut stream, limit, crate::client::Asked::Here)? {
            DaemonMsg::Welcome { daemon_pid, .. } => Ok(TaskClient { stream, next: 0, daemon_pid }),
            DaemonMsg::Refused { reason } => Err(ConnectError::Refused(reason)),
            _ => Err(ConnectError::Refused("unexpected answer to Hello".into())),
        }
    }

    fn answer<T>(&mut self, mut pick: impl FnMut(DaemonMsg) -> Option<io::Result<T>>) -> io::Result<T> {
        loop {
            match read_msg::<DaemonMsg>(&mut self.stream)? {
                DaemonMsg::Denied { what } => return Err(io::Error::new(io::ErrorKind::PermissionDenied, what)),
                m => {
                    if let Some(t) = pick(m) {
                        return t;
                    }
                }
            }
        }
    }

    pub fn create_held(&mut self, spec: CreateSpec, by: &str) -> io::Result<SessionId> {
        self.next = self.next.wrapping_add(1);
        let req = self.next;
        write_msg(&mut self.stream, &ClientMsg::CreateHeld { req, spec, by: by.into() })?;
        self.answer(|m| match m {
            DaemonMsg::Created { req: r, session } if r == req => Some(Ok(session)),
            DaemonMsg::CreateFailed { req: r, error } if r == req => Some(Err(io::Error::other(error))),
            _ => None,
        })
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_task_client_cannot_build_other_messages() {
        let src = include_str!("taskclient.rs");
        let code = &src[..src.find("#[cfg(test)]").unwrap()];
        let used: std::collections::BTreeSet<&str> = code
            .match_indices("ClientMsg::")
            .map(|(i, _)| {
                let rest = &code[i + "ClientMsg::".len()..];
                &rest[..rest.find(|c: char| !c.is_alphanumeric()).unwrap_or(rest.len())]
            })
            .collect();
        let allowed: std::collections::BTreeSet<&str> = ["Hello", "CreateHeld"].into_iter().collect();
        assert_eq!(used, allowed);
        assert!(!code.contains("RemoteHandle") && !code.contains("Origin"), "no input types");
        assert!(!code.contains("Role::Control") && !code.contains("Role::Observe"), "only its own role");
    }
}
