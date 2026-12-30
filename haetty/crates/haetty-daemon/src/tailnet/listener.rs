use std::collections::HashMap;
use std::io::Read;
use std::net::{IpAddr, Shutdown, SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use crossbeam_channel::{Receiver, Sender};
use haetty_proto::transport::Stream;
use haetty_proto::wire::{write_msg, DaemonMsg, Role, Via};

use super::{
    admit, readiness, role_refusal, whois, Mode, Policy, Readiness, Reason, Refusal, Right, Settings, Status, Whois,
};
use crate::{client_reader, ClientId, Ev};

const REREAD: Duration = Duration::from_secs(30);
const REREAD_VAR: &str = "HAETTY_TEST_TAILNET_REREAD_MS";
const WAITING: usize = 4;
const HELLO_WITHIN: Duration = Duration::from_secs(5);
const DRAIN_FOR: Duration = Duration::from_secs(1);
const REFUSED_WITHIN: Duration = Duration::from_secs(5);

pub type Provider = Box<dyn Fn() -> Settings + Send + 'static>;

pub(crate) struct Handle {
    wanted: Arc<AtomicBool>,
    _stop: Sender<()>,
}

impl Handle {
    pub(crate) fn wanted(&self) -> bool {
        self.wanted.load(Ordering::Relaxed)
    }
}

struct Current {
    status: Status,
    settings: Settings,
    bound: Vec<IpAddr>,
    ranges: bool,
}

struct Shared {
    current: Mutex<Option<Arc<Current>>>,
    waiting: AtomicUsize,
    tx: Sender<Ev>,
    ids: Arc<AtomicU64>,
    live: Mutex<HashMap<ClientId, Live>>,
}

pub(crate) struct Identity {
    pub(crate) whois: Whois,
    pub(crate) local: IpAddr,
    pub(crate) peer: IpAddr,
    pub(crate) role: Role,
    pub(crate) observe_only: bool,
}

struct Live {
    who: Identity,
    wtx: Sender<DaemonMsg>,
    sock: Arc<TcpStream>,
    refused: Arc<AtomicBool>,
}

const LISTENER_OFF: &str = "the tailnet listener is off on this daemon (tailnet-listen = off)";

fn reread() -> Duration {
    super::test_var(REREAD_VAR)
        .and_then(|v| v.trim().parse::<u64>().ok())
        .filter(|ms| *ms > 0)
        .map_or(REREAD, Duration::from_millis)
}

pub(crate) fn must_go(
    policy: &Policy,
    clients: &[(ClientId, &Identity)],
    observe_now: bool,
) -> Vec<(ClientId, &'static str)> {
    clients
        .iter()
        .filter_map(|(id, who)| match admit(policy, who.local, who.peer, || Ok(who.whois.clone())) {
            Err(d) => Some((*id, d.reason.text())),
            Ok(a) => role_refusal(a.right, who.observe_only || observe_now, who.role).map(|r| (*id, r.text())),
        })
        .collect()
}

fn reap(shared: &Shared, settings: &Settings, current: Option<&Current>) {
    let live = shared.live.lock().unwrap_or_else(|p| p.into_inner());
    let go: Vec<(ClientId, &'static str)> = if settings.mode == Mode::Off {
        live.keys().map(|id| (*id, LISTENER_OFF)).collect()
    } else if settings.allow.is_empty() {
        live.keys().map(|id| (*id, Reason::NotAllowed.text())).collect()
    } else if let Some(cur) = current {
        let policy = Policy { status: &cur.status, allow: &settings.allow, bound: &cur.bound, ranges: cur.ranges };
        let all: Vec<(ClientId, &Identity)> = live.iter().map(|(id, l)| (*id, &l.who)).collect();
        must_go(&policy, &all, settings.mode == Mode::Observe)
    } else if settings.mode == Mode::Observe {
        live.iter()
            .filter_map(|(id, l)| role_refusal(Right::Input, true, l.who.role).map(|r| (*id, r.text())))
            .collect()
    } else {
        vec![]
    };
    for (id, reason) in go {
        if let Some(l) = live.get(&id) {
            log::info!("tailnet: closed ({}): {reason}", l.who.whois.short_name());
            l.refused.store(true, Ordering::SeqCst);
            let _ = l.wtx.send(DaemonMsg::Refused { reason: reason.to_string() });
            let _ = l.sock.shutdown(Shutdown::Read);
            let sock = l.sock.clone();
            let _ = std::thread::Builder::new().name("haetty-tailnet-refused".into()).spawn(move || {
                std::thread::sleep(REFUSED_WITHIN);
                haetty_proto::transport::end_tcp(&sock);
            });
        }
    }
}

struct Slot(Arc<Shared>);

impl Slot {
    fn take(shared: &Arc<Shared>) -> Option<Slot> {
        if shared.waiting.fetch_add(1, Ordering::SeqCst) >= WAITING {
            shared.waiting.fetch_sub(1, Ordering::SeqCst);
            return None;
        }
        Some(Slot(shared.clone()))
    }
}

impl Drop for Slot {
    fn drop(&mut self) {
        self.0.waiting.fetch_sub(1, Ordering::SeqCst);
    }
}

pub(crate) struct Door {
    node: String,
    right: Right,
    observe_only: bool,
    sock: Arc<TcpStream>,
    slot: Option<Slot>,
    shared: Arc<Shared>,
    id: ClientId,
    whois: Whois,
    local: IpAddr,
    peer: IpAddr,
    refused: Arc<AtomicBool>,
}

impl Drop for Door {
    fn drop(&mut self) {
        self.shared.live.lock().unwrap_or_else(|p| p.into_inner()).remove(&self.id);
    }
}

impl Door {
    pub(crate) fn settled(&mut self) {
        let _ = self.sock.set_read_timeout(None);
        self.slot = None;
    }

    pub(crate) fn register(&self, role: Role, wtx: Sender<DaemonMsg>) {
        let who = Identity {
            whois: self.whois.clone(),
            local: self.local,
            peer: self.peer,
            role,
            observe_only: self.observe_only,
        };
        self.shared
            .live
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .insert(self.id, Live { who, wtx, sock: self.sock.clone(), refused: self.refused.clone() });
    }

    pub(crate) fn via(&self) -> Via {
        Via::Tailnet { node: self.node.clone() }
    }

    pub(crate) fn refusal(&self, role: Role) -> Option<Refusal> {
        role_refusal(self.right, self.observe_only, role)
    }

    pub(crate) fn was_refused(&self) -> bool {
        self.refused.load(Ordering::SeqCst)
    }

    pub(crate) fn refused(&self, reason: &str) {
        log::warn!("tailnet: refused ({}): {reason}", self.node);
    }
}

pub(crate) fn start(settings: Provider, tx: Sender<Ev>, ids: Arc<AtomicU64>) -> Handle {
    let wanted = Arc::new(AtomicBool::new(settings().mode != Mode::Off));
    let (stop, gone) = crossbeam_channel::bounded::<()>(0);
    let shared = Arc::new(Shared {
        current: Mutex::new(None),
        waiting: AtomicUsize::new(0),
        tx,
        ids,
        live: Mutex::new(HashMap::new()),
    });
    let flag = wanted.clone();
    let _ =
        std::thread::Builder::new().name("haetty-tailnet".into()).spawn(move || manage(settings, flag, shared, gone));
    Handle { wanted, _stop: stop }
}

struct Binding {
    addr: SocketAddr,
    closed: Arc<AtomicBool>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl Binding {
    fn close(mut self) {
        self.closed.store(true, Ordering::SeqCst);
        let _ = TcpStream::connect_timeout(&self.addr, Duration::from_millis(500));
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

fn manage(provider: Provider, wanted: Arc<AtomicBool>, shared: Arc<Shared>, gone: Receiver<()>) {
    let mut bindings: HashMap<SocketAddr, Binding> = HashMap::new();
    let mut last = "off".to_string();
    loop {
        let settings = provider();
        wanted.store(settings.mode != Mode::Off, Ordering::Relaxed);
        let mut line = "off".to_string();
        let mut want: Vec<SocketAddr> = vec![];
        let mut ready = None;
        match readiness(&settings) {
            Readiness::Off => {}
            Readiness::NotReady(why) => line = format!("not listening: {why}"),
            Readiness::Ready { addrs, status } => {
                want = addrs.iter().map(|a| SocketAddr::new(*a, settings.port)).collect();
                ready = Some(status);
            }
        }
        let stale: Vec<SocketAddr> = bindings.keys().filter(|a| !want.contains(a)).copied().collect();
        for a in stale {
            if let Some(b) = bindings.remove(&a) {
                b.close();
            }
        }
        let mut failed = vec![];
        for a in &want {
            if bindings.contains_key(a) {
                continue;
            }
            match TcpListener::bind(a) {
                Ok(l) => {
                    let closed = Arc::new(AtomicBool::new(false));
                    let (flag, sh) = (closed.clone(), shared.clone());
                    let thread = std::thread::Builder::new()
                        .name("haetty-tailnet-accept".into())
                        .spawn(move || accept(l, flag, sh))
                        .ok();
                    bindings.insert(*a, Binding { addr: *a, closed, thread });
                }
                Err(e) => failed.push(format!("{:?}", e.kind())),
            }
        }
        let current = match (ready, bindings.is_empty()) {
            (Some(status), false) => Some(Arc::new(Current {
                status,
                settings: settings.clone(),
                bound: bindings.keys().map(SocketAddr::ip).collect(),
                ranges: super::ranges_apply(),
            })),
            _ => None,
        };
        *shared.current.lock().unwrap_or_else(|p| p.into_inner()) = current.clone();
        reap(&shared, &settings, current.as_deref());
        if !want.is_empty() {
            line = format!("listening on {} address(es), port {}", bindings.len(), settings.port);
            if !failed.is_empty() {
                line = format!("{line}; cannot listen on {} ({})", failed.len(), failed.join(", "));
            }
        }
        if line != last {
            log::info!("tailnet: {line}");
            last = line;
        }
        if !matches!(gone.recv_timeout(reread()), Err(crossbeam_channel::RecvTimeoutError::Timeout)) {
            break;
        }
    }
    for (_, b) in bindings.drain() {
        b.close();
    }
}

fn accept(listener: TcpListener, closed: Arc<AtomicBool>, shared: Arc<Shared>) {
    loop {
        match listener.accept() {
            Ok((tcp, peer)) => {
                if closed.load(Ordering::SeqCst) {
                    return;
                }
                let Some(slot) = Slot::take(&shared) else { continue };
                let id = shared.ids.fetch_add(1, Ordering::Relaxed);
                let sh = shared.clone();
                let _ = std::thread::Builder::new()
                    .name(format!("haetty-tailnet-{id}"))
                    .spawn(move || connection(id, tcp, peer, slot, sh));
            }
            Err(_) => {
                if closed.load(Ordering::SeqCst) {
                    return;
                }
                std::thread::sleep(Duration::from_millis(100));
            }
        }
    }
}

fn connection(id: ClientId, tcp: TcpStream, peer: SocketAddr, slot: Slot, shared: Arc<Shared>) {
    let _ = tcp.set_nodelay(true);
    let Some(cur) = shared.current.lock().unwrap_or_else(|p| p.into_inner()).clone() else { return };
    let Ok(local) = tcp.local_addr() else { return };
    let policy = Policy { status: &cur.status, allow: &cur.settings.allow, bound: &cur.bound, ranges: cur.ranges };
    let mut seen: Option<Whois> = None;
    let verdict = admit(&policy, local.ip(), peer.ip(), || {
        let w = whois(peer)?;
        seen = Some(w.clone());
        Ok(w)
    });
    match verdict {
        Err(d) => {
            log::warn!("tailnet: refused ({}): {}", d.node.as_deref().unwrap_or("unknown"), d.reason.text());
            refuse(tcp, d.reason.text());
        }
        Ok(admitted) => {
            let Some(whois) = seen else { return };
            let sock = Arc::new(tcp);
            let stream = Stream::tcp_shared(sock.clone());
            let _ = sock.set_read_timeout(Some(HELLO_WITHIN));
            let door = Door {
                node: admitted.node,
                right: admitted.right,
                observe_only: cur.settings.mode == Mode::Observe,
                sock,
                slot: Some(slot),
                shared: shared.clone(),
                id,
                whois,
                local: local.ip(),
                peer: peer.ip(),
                refused: Arc::new(AtomicBool::new(false)),
            };
            client_reader(id, stream, shared.tx.clone(), Some(door));
        }
    }
}

fn refuse(mut tcp: TcpStream, reason: &str) {
    let _ = write_msg(&mut tcp, &DaemonMsg::Refused { reason: reason.to_string() });
    let _ = tcp.shutdown(Shutdown::Write);
    let _ = tcp.set_read_timeout(Some(DRAIN_FOR));
    let mut sink = [0u8; 4096];
    let mut total = 0;
    while let Ok(n @ 1..) = tcp.read(&mut sink) {
        total += n;
        if total > 1 << 16 {
            break;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ip(s: &str) -> IpAddr {
        s.parse().unwrap()
    }

    fn status() -> Status {
        Status {
            backend: "Running".into(),
            tun: true,
            self_user: 7,
            self_tagged: false,
            self_ips: vec![ip("100.64.0.1")],
        }
    }

    fn who(name: &str, id: &str, role: Role) -> Identity {
        Identity {
            whois: Whois {
                name: format!("{name}.tail1.ts.net"),
                stable_id: id.into(),
                tagged: false,
                sharer: 0,
                user: 7,
                profile: 7,
            },
            local: ip("100.64.0.1"),
            peer: ip("100.64.0.2"),
            role,
            observe_only: false,
        }
    }

    fn go(allow: &[&str], clients: &[(ClientId, &Identity)]) -> Vec<(ClientId, &'static str)> {
        let allow: Vec<String> = allow.iter().map(|a| a.to_string()).collect();
        let bound = [ip("100.64.0.1")];
        let st = status();
        must_go(&Policy { status: &st, allow: &allow, bound: &bound, ranges: true }, clients, false)
    }

    #[test]
    fn a_client_whose_node_is_still_listed_stays() {
        let a = who("pauli", "nPauli", Role::Control);
        assert_eq!(go(&["pauli"], &[(1, &a)]), vec![]);
        assert_eq!(go(&["other", "pauli=nPauli"], &[(1, &a)]), vec![]);
    }

    #[test]
    fn a_client_whose_node_is_no_longer_listed_goes_with_not_allowed() {
        let a = who("pauli", "nPauli", Role::Control);
        let v = who("pauli", "nPauli", Role::View);
        assert_eq!(go(&["dirac"], &[(1, &a), (2, &v)]), vec![(1, "not allowed"), (2, "not allowed")]);
    }

    #[test]
    fn a_pin_that_no_longer_matches_the_node_s_stable_id_closes_it() {
        let a = who("pauli", "nPauli", Role::Control);
        assert_eq!(go(&["pauli=nOther"], &[(1, &a)]), vec![(1, "not allowed")]);
    }

    #[test]
    fn only_the_clients_of_the_removed_node_go() {
        let a = who("pauli", "nPauli", Role::Control);
        let b = who("dirac", "nDirac", Role::Control);
        assert_eq!(go(&["dirac"], &[(1, &a), (2, &b)]), vec![(1, "not allowed")]);
    }

    #[test]
    fn an_entry_that_drops_to_view_closes_control_and_observe_but_not_view() {
        let c = who("pauli", "nPauli", Role::Control);
        let o = who("pauli", "nPauli", Role::Observe);
        let v = who("pauli", "nPauli", Role::View);
        assert_eq!(go(&["pauli/view"], &[(1, &c), (2, &o), (3, &v)]), vec![(1, "view only"), (2, "view only")]);
    }

    #[test]
    fn an_entry_that_rises_to_input_closes_nobody() {
        let c = who("pauli", "nPauli", Role::Control);
        let v = who("pauli", "nPauli", Role::View);
        assert_eq!(go(&["pauli/input"], &[(1, &c), (2, &v)]), vec![]);
    }

    #[test]
    fn a_node_that_became_tagged_or_shared_is_not_judged_again() {
        let a = who("pauli", "nPauli", Role::Control);
        assert_eq!(go(&[], &[(1, &a)]), vec![(1, "not allowed")]);
    }
}
