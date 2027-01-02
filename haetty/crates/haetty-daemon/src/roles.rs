use std::sync::Arc;
use std::time::Instant;

use haetty_cc::Claude;
use haetty_core::ColorSchemePref;
use haetty_proto::wire::*;

use crate::{answers, held_target, messages, msg_name, starts_clock, ClientId, Daemon, Outgoing, Sub, MAX_ROWS};

pub(crate) fn allowed(m: &ClientMsg, role: Role) -> bool {
    match (m, role) {
        (ClientMsg::Hello { .. }, _) => false,
        (ClientMsg::Hook { .. } | ClientMsg::StatusLine { .. } | ClientMsg::ClaudeArgs { .. }, Role::Report) => true,
        (ClientMsg::Hook { .. } | ClientMsg::StatusLine { .. } | ClientMsg::ClaudeArgs { .. }, _) => false,
        (ClientMsg::Sync, _) => true,
        (
            ClientMsg::DesktopOpen { .. }
            | ClientMsg::DesktopNext { .. }
            | ClientMsg::DesktopClose { .. }
            | ClientMsg::DesktopInput(_)
            | ClientMsg::DesktopKey(_)
            | ClientMsg::DesktopPointer(_)
            | ClientMsg::DesktopButton(_)
            | ClientMsg::DesktopWheel(_),
            Role::Control,
        ) => true,
        (
            ClientMsg::DesktopOpen { .. }
            | ClientMsg::DesktopNext { .. }
            | ClientMsg::DesktopClose { .. }
            | ClientMsg::DesktopInput(_)
            | ClientMsg::DesktopKey(_)
            | ClientMsg::DesktopPointer(_)
            | ClientMsg::DesktopButton(_)
            | ClientMsg::DesktopWheel(_),
            _,
        ) => false,
        (_, Role::Report) => false,
        (ClientMsg::CreateHeld { .. } | ClientMsg::SudoRequest { .. }, Role::Task) => true,
        (_, Role::Task) => false,
        (ClientMsg::SudoRequest { .. } | ClientMsg::SudoAnswer { .. }, Role::Control) => true,
        (ClientMsg::SudoRequest { .. } | ClientMsg::SudoAnswer { .. }, _) => false,
        (ClientMsg::ReadEvents { .. } | ClientMsg::GetScreen { .. }, Role::Observe) => true,
        (ClientMsg::ReadEvents { .. } | ClientMsg::GetScreen { .. }, _) => false,
        (
            ClientMsg::ListSessions
            | ClientMsg::GetHealth
            | ClientMsg::GetClaude { .. }
            | ClientMsg::GetSessionLog { .. }
            | ClientMsg::GetRows { .. }
            | ClientMsg::GetPatches { .. }
            | ClientMsg::Query { .. }
            | ClientMsg::GetMessages { .. }
            | ClientMsg::Attach { .. }
            | ClientMsg::Detach { .. }
            | ClientMsg::NextFrame { .. },
            _,
        ) => true,
        (_, Role::Observe | Role::View) => false,
        (_, Role::Control) => true,
    }
}

impl Daemon {
    pub(crate) fn message(&mut self, c: ClientId, m: ClientMsg) {
        let Some(role) = self.clients.get(&c).map(|cl| cl.role) else { return };
        if !allowed(&m, role) {
            self.denied(c, &format!("{} as {role:?}", msg_name(&m)));
            return;
        }
        match m {
            ClientMsg::Hello { .. } => {}
            ClientMsg::ListSessions => {
                let reduce = self.clients.get(&c).is_some_and(|cl| cl.role == Role::Observe && cl.via.is_remote());
                let mut v: Vec<SessionInfo> = self
                    .sessions
                    .iter()
                    .map(|(id, s)| {
                        let mut i = s.info.clone();
                        i.attached = self
                            .clients
                            .values()
                            .filter(|c| c.role == Role::Control && c.subs.contains_key(id))
                            .count() as u32;
                        i.scrollback =
                            s.latest.as_ref().map_or(0, |l| l.scrollbar.total.saturating_sub(l.scrollbar.len));
                        if let Some(cl) = &s.claude {
                            i.claude_session.clone_from(&cl.info.claude_session);
                            i.attention = cl.info.attention;
                            i.busy = cl.info.busy;
                            i.turns = cl.info.turns;
                            i.background = cl.info.background;
                            i.report.clone_from(&cl.info.report);
                        }
                        i.messages = self.book.marks(id, s.receive);
                        if reduce && !i.observable {
                            return SessionInfo::reduced(i.id);
                        }
                        i
                    })
                    .collect();
                v.sort_by(|a, b| a.created_ms.cmp(&b.created_ms).then(a.id.cmp(&b.id)));
                self.reply(c, DaemonMsg::Sessions(v));
            }
            ClientMsg::Create { req, mut spec } => {
                if let Some(cl) = self.clients.get(&c).filter(|cl| cl.via.is_remote()) {
                    spec.env = match &cl.via {
                        Via::Bridge { env } => env.0.clone(),
                        _ => haetty_proto::bridge::environment(),
                    };
                }
                self.create(c, req, spec)
            }
            ClientMsg::CreateHeld { req, mut spec, by } => {
                if self.clients.get(&c).is_some_and(|cl| cl.role == Role::Task) {
                    spec.env = haetty_proto::bridge::environment();
                }
                self.create_held(c, req, spec, by)
            }
            ClientMsg::StartHeld { session, origin } => self.start_held(c, session, origin),
            ClientMsg::Attach { session }
                if role == Role::Observe
                    && self.clients.get(&c).is_some_and(|cl| cl.via.is_remote())
                    && !self.sessions.get(&session).is_some_and(|s| s.info.observable) =>
            {
                self.denied(c, "not observable")
            }
            ClientMsg::Attach { session } => {
                let Some(s) = self.sessions.get_mut(&session) else {
                    self.reply(c, DaemonMsg::NoSession { session });
                    return;
                };
                if s.latest.is_none() {
                    s.latest = s.snapshot().map(Arc::new);
                }
                let claude = s.claude.as_ref().map(|cl| Box::new(cl.info.clone()));
                if let Some(cl) = self.clients.get_mut(&c) {
                    cl.subs.insert(session.clone(), Sub { base: None, wanted: true });
                }
                self.push_frames(&session);
                self.push_ide(&session, Some(c));
                if let Some(info) = claude {
                    self.reply(c, DaemonMsg::Claude { session, info });
                }
            }
            ClientMsg::Detach { session } => {
                if let Some(cl) = self.clients.get_mut(&c) {
                    cl.subs.remove(&session);
                }
            }
            ClientMsg::NextFrame { session } => {
                if let Some(sub) = self.clients.get_mut(&c).and_then(|cl| cl.subs.get_mut(&session)) {
                    sub.wanted = true;
                }
                self.push_frames(&session);
            }
            ClientMsg::Close { session } => self.drop_session(&session),
            ClientMsg::Hook { session, event, json, ts_ms, snapshot } => {
                if let Some(sid) = session.as_deref() {
                    self.note_mode(sid, &json.0);
                }
                let before = session.as_deref().and_then(|sid| self.turn_of(sid));
                self.claude_report(session.clone(), |cl, j| cl.hook(&event, j, ts_ms, snapshot), &json.0, &event);
                if let Some(sid) = session {
                    self.after_report(&sid, before);
                    self.corrections(&sid, &event, &json.0, ts_ms);
                }
            }
            ClientMsg::ClaudeArgs { session, args } => {
                let Some(s) = self.sessions.get_mut(&session).filter(|s| s.proxy) else { return };
                s.launch_args = args.0;
                if let Some(cl) = s.claude.as_mut() {
                    cl.info.launch_args = Secret(s.launch_args.clone());
                    self.push_claude(&session);
                }
            }
            ClientMsg::StatusLine { session, json, ts_ms } => {
                let before = session.as_deref().and_then(|sid| self.turn_of(sid));
                self.claude_report(session.clone(), |cl, j| cl.statusline(j, ts_ms), &json.0, "statusline");
                if let Some(sid) = session {
                    self.after_report(&sid, before);
                }
            }
            ClientMsg::ClearAttention { session } => {
                if self.sessions.get_mut(&session).and_then(|s| s.claude.as_mut()).is_some_and(Claude::clear_wait) {
                    self.push_claude(&session);
                }
            }
            ClientMsg::GetEdit { session, id } => {
                let edit = self
                    .sessions
                    .get(&session)
                    .and_then(|s| s.claude.as_ref())
                    .and_then(|cl| match &id {
                        Some(id) => cl.edit_by(id),
                        None => cl.last_edit(),
                    })
                    .map(Box::new);
                self.reply(c, DaemonMsg::Edit { session, edit });
            }
            ClientMsg::Sync => self.reply(c, DaemonMsg::Synced),
            ClientMsg::GetHealth => {
                let now = self.health_sample();
                let h = self.health.report(now);
                self.reply(c, DaemonMsg::Health(h));
            }
            ClientMsg::GetClaude { session }
            | ClientMsg::GetSessionLog { session }
            | ClientMsg::GetRows { session, .. }
            | ClientMsg::GetPatches { session }
                if role == Role::Observe && !self.sessions.get(&session).is_some_and(|s| s.info.observable) =>
            {
                self.denied(c, "not observable")
            }
            ClientMsg::GetMessages { session }
                if role == Role::Observe
                    && !session.as_ref().and_then(|s| self.sessions.get(s)).is_some_and(|s| s.info.observable) =>
            {
                self.denied(c, "not observable")
            }
            ClientMsg::GetMessages { session } => {
                let messages = self.book.list(session.as_deref());
                self.reply(c, DaemonMsg::Messages { session, messages });
            }
            ClientMsg::SendMessage { req, from, from_name, to, ask, text, host, depth } => {
                let result = match host {
                    None => self.send_message(
                        c,
                        messages::New { from, from_name, to, ask, text: text.0, depth: 0, remote: None },
                    ),
                    Some(h) if self.is_relay(c, &h) => self.receive_remote(&h, from_name, to, ask, depth, text.0),
                    Some(_) if depth != 0 => {
                        Err("a message that claims a depth comes only from the relay of its host".to_string())
                    }
                    Some(h) => self.send_out(c, Outgoing { host: h, from, from_name, to, ask, text: text.0 }),
                };
                self.reply(c, DaemonMsg::MessageResult { req, result });
            }
            ClientMsg::Relay { host, on } => self.set_relay(c, host, on),
            ClientMsg::RelayResult { id, result } => self.relay_result(c, id, result),
            ClientMsg::CancelMessage { req, id } => {
                let result = match self.book.get(id).map(|m| m.state) {
                    None => Err(format!("no message {id}")),
                    Some(_) => self.cancel_message(id, "cancel").map(|_| id),
                };
                self.reply(c, DaemonMsg::MessageResult { req, result });
            }
            ClientMsg::SetReceive { session: Some(session), host: None, on } => self.set_receive(&session, on),
            ClientMsg::SetReceive { session: None, host: Some(_), .. }
                if self.clients.get(&c).is_some_and(|cl| cl.via.is_remote()) =>
            {
                self.denied(c, "SetReceive of a host from another machine")
            }
            ClientMsg::SetReceive { session: None, host: Some(host), on } => self.set_receive_host(&host, on),
            ClientMsg::SetReceive { .. } => self.denied(c, "SetReceive names a session or a host, not both"),
            ClientMsg::Query { req, query } => self.query(c, role, req, query),
            ClientMsg::EndProcess { req, session, origin, pid, start } => {
                self.end_process(c, req, session, origin, pid, start)
            }
            ClientMsg::GetClaude { session } => {
                let info = self.sessions.get(&session).and_then(|s| s.claude.as_ref()).map(|cl| cl.info.clone());
                match info {
                    Some(i) => self.reply(c, DaemonMsg::ClaudeState { session, info: Box::new(i) }),
                    None => self.denied(c, "no Claude Code in that session"),
                }
            }
            ClientMsg::GetSessionLog { session } => {
                let events =
                    self.sessions.get(&session).map(|s| s.recent.iter().cloned().collect()).unwrap_or_default();
                self.reply(c, DaemonMsg::SessionLog { session, events });
            }
            ClientMsg::GetRows { session, from, count } => match self.sessions.get(&session) {
                Some(s) => {
                    let rows =
                        s.session.live().and_then(|l| l.handle.rows(from, count.min(MAX_ROWS))).unwrap_or_default();
                    self.reply(c, DaemonMsg::Rows { session, rows: Secret(haetty_proto::wire::rows_to_wire(&rows)) });
                }
                None => self.reply(c, DaemonMsg::NoSession { session }),
            },
            ClientMsg::GetPatches { session } => match self.sessions.get(&session) {
                Some(s) => {
                    let (gen, patches) = s.claude.as_ref().map(Claude::patches).unwrap_or_default();
                    self.reply(c, DaemonMsg::Patches { session, gen, patches: Secret(patches) });
                }
                None => self.reply(c, DaemonMsg::NoSession { session }),
            },
            ClientMsg::SetObservable { session, on } => self.set_observable(session, on),
            ClientMsg::ReadEvents { cursor, follow } => self.read_events(c, cursor, follow),
            ClientMsg::GetScreen { session } => self.screen(c, session),
            ClientMsg::Friction { kind, fields } => {
                let clean = |s: &str| s.chars().filter(|c| !c.is_control()).take(200).collect::<String>();
                let kind = format!("gui_{}", clean(&kind));
                let f: Vec<(String, String)> = fields.iter().take(8).map(|(k, v)| (clean(k), clean(v))).collect();
                let refs: Vec<(&str, &str)> = f.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect();
                self.event(&kind, "", &refs);
            }
            ClientMsg::IdeAnswer { session, origin, id, accept } => self.ide_answer(c, session, origin, id, accept),
            ClientMsg::DesktopOpen { req, source } => self.desktop_open(c, req, source),
            ClientMsg::DesktopNext { desk, seq } => self.desktop_next(c, &desk, seq),
            ClientMsg::DesktopClose { desk } => self.desktop_close(c, &desk),
            m @ (ClientMsg::DesktopInput(_)
            | ClientMsg::DesktopKey(_)
            | ClientMsg::DesktopPointer(_)
            | ClientMsg::DesktopButton(_)
            | ClientMsg::DesktopWheel(_)) => self.desktop_input(c, m),
            ClientMsg::SudoRequest { req, session, host, words, cwd } => {
                self.sudo_request(c, req, session, host, words, cwd)
            }
            ClientMsg::SudoAnswer { id, step } => self.sudo_answer(c, id, step),
            ClientMsg::TakeMessage { req, session, id } => {
                let result = if self.clients.get(&c).is_some_and(|cl| cl.via.is_remote()) {
                    Err("a message is taken only on the machine whose tab it waits in".to_string())
                } else {
                    self.take_message(&session, id)
                };
                self.reply(c, DaemonMsg::MessageResult { req, result });
            }
            input => {
                let held = held_target(&input)
                    .filter(|id| self.sessions.get(*id).is_some_and(|s| s.held.is_some() || s.session.live().is_none()))
                    .map(str::to_owned);
                match held {
                    Some(id) => self.held_input(c, &id, input),
                    None => self.input(c, input),
                }
            }
        }
    }

    pub(crate) fn input(&mut self, c: ClientId, m: ClientMsg) {
        let (session, origin) = match &m {
            ClientMsg::Key { session, origin, .. }
            | ClientMsg::Mouse { session, origin, .. }
            | ClientMsg::Wheel { session, origin, .. }
            | ClientMsg::Paste { session, origin, .. }
            | ClientMsg::Write { session, origin, .. } => (session.clone(), Some(*origin)),
            ClientMsg::Focus { session, .. }
            | ClientMsg::Resize { session, .. }
            | ClientMsg::Scroll { session, .. }
            | ClientMsg::SetColorScheme { session, .. }
            | ClientMsg::SetTheme { session, .. } => (session.clone(), None),
            _ => return,
        };
        if origin == Some(Origin::Human) && answers(&m) {
            if let Some(s) = self.sessions.get_mut(&session).filter(|s| s.claude.as_ref().is_some_and(|c| !c.info.busy))
            {
                s.typed = true;
            }
        }
        if origin == Some(Origin::Human)
            && answers(&m)
            && self.sessions.get_mut(&session).is_some_and(|s| s.human_input())
        {
            self.event("attention", &session, &[("event", "person_input"), ("attention", "None")]);
            self.push_claude(&session);
        }
        let Some(s) = self.sessions.get_mut(&session) else {
            self.reply(c, DaemonMsg::NoSession { session });
            return;
        };
        if starts_clock(&m) {
            s.lat.start(Instant::now());
        }
        if s.input_held() && origin.is_some_and(|o| o != Origin::Human) {
            let what = format!(
                "{} from a program while a permission dialog is open or was answered and its turn has not ended",
                msg_name(&m)
            );
            self.denied(c, &what);
            return;
        }
        let h = &s.session.handle;
        match m {
            ClientMsg::Key { key, .. } => {
                if let Some(k) = key.to_key_input() {
                    h.key(k)
                }
            }
            ClientMsg::Mouse { mouse, .. } => {
                if let Some(mi) = mouse.to_mouse_input() {
                    h.mouse(mi)
                }
            }
            ClientMsg::Wheel { lines, col, row, mods, .. } => {
                h.wheel(lines, col, row, haetty_core::Mods::from_bits_truncate(mods))
            }
            ClientMsg::Paste { text, .. } => h.paste(text.0),
            ClientMsg::Write { bytes, .. } => h.write(bytes.0),
            ClientMsg::Focus { focused, .. } => h.focus(focused),
            ClientMsg::Resize { size, .. } => {
                s.info.cols = size.cols;
                s.info.rows = size.rows;
                h.resize(size.into());
            }
            ClientMsg::Scroll { to, .. } => h.scroll(to.into()),
            ClientMsg::SetColorScheme { scheme, .. } => h.set_color_scheme(match scheme {
                0 => ColorSchemePref::Dark,
                1 => ColorSchemePref::Light,
                _ => ColorSchemePref::Unknown,
            }),
            ClientMsg::SetTheme { colors, .. } => h.set_colors(colors.into()),
            _ => {}
        }
    }
}
