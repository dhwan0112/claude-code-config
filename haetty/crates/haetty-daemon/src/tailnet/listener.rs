//! The tailnet listener (design/14 §14.14.4, TS-3): bound only to this node's tailnet addresses, only while
//! [`super::readiness`] says it may, moved when tailscaled's addresses change, at most [`WAITING`] connections in
//! admission at once, a `Hello` within [`HELLO_WITHIN`], and refusal lines with a node name and a reason only.

use std::collections::HashMap;
use std::io::Read;
use std::net::{IpAddr, Shutdown, SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use crossbeam_channel::{Receiver, Sender};
use haetty_proto::transport::Stream;
use haetty_proto::wire::{write_msg, DaemonMsg, Via};

use super::{admit, readiness, whois, Mode, Policy, Readiness, Settings, Status};
use crate::{client_reader, ClientId, Ev};

/// How often tailscaled's status and the settings are read again.
const REREAD: Duration = Duration::from_secs(30);
/// How many connections may wait in admission and for their `Hello` at once.
const WAITING: usize = 4;
/// How long a connection has for its `Hello` after admission.
const HELLO_WITHIN: Duration = Duration::from_secs(5);
const DRAIN_FOR: Duration = Duration::from_secs(1);

/// What the daemon asks for the listener's settings.
pub type Provider = Box<dyn Fn() -> Settings + Send + 'static>;

/// The daemon's handle on the listener's manager: the manager ends when this is dropped.
pub(crate) struct Handle {
    wanted: Arc<AtomicBool>,
    _stop: Sender<()>,
}

impl Handle {
    /// Whether the settings ask for a listener (on or observe): the daemon then does not exit when idle.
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

/// A connection the listener admitted, as `client_reader` sees it until the `Hello` is read.
pub(crate) struct Door {
    node: String,
    observe_only: bool,
    sock: TcpStream,
    slot: Option<Slot>,
}

impl Door {
    /// The `Hello` was read (or failed): no more time limit, and the place in admission is free.
    pub(crate) fn settled(&mut self) {
        let _ = self.sock.set_read_timeout(None);
        self.slot = None;
    }

    pub(crate) fn via(&self) -> Via {
        Via::Tailnet { node: self.node.clone() }
    }

    pub(crate) fn observe_only(&self) -> bool {
        self.observe_only
    }

    pub(crate) fn refused(&self, reason: &str) {
        log::warn!("tailnet: refused ({}): {reason}", self.node);
    }
}

/// Starts the manager thread: it reads `settings` and tailscaled's status now and every 30 s, and listens or not.
pub(crate) fn start(settings: Provider, tx: Sender<Ev>, ids: Arc<AtomicU64>) -> Handle {
    let wanted = Arc::new(AtomicBool::new(settings().mode != Mode::Off));
    let (stop, gone) = crossbeam_channel::bounded::<()>(0);
    let shared = Arc::new(Shared { current: Mutex::new(None), waiting: AtomicUsize::new(0), tx, ids });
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
        *shared.current.lock().unwrap_or_else(|p| p.into_inner()) = match (ready, bindings.is_empty()) {
            (Some(status), false) => Some(Arc::new(Current {
                status,
                settings: settings.clone(),
                bound: bindings.keys().map(SocketAddr::ip).collect(),
                ranges: super::ranges_apply(),
            })),
            _ => None,
        };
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
        if !matches!(gone.recv_timeout(REREAD), Err(crossbeam_channel::RecvTimeoutError::Timeout)) {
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
    match admit(&policy, local.ip(), peer.ip(), || whois(peer)) {
        Err(d) => {
            log::warn!("tailnet: refused ({}): {}", d.node.as_deref().unwrap_or("unknown"), d.reason.text());
            refuse(tcp, d.reason.text());
        }
        Ok(node) => {
            let (Ok(sock), Ok(stream)) = (tcp.try_clone(), Stream::tcp(tcp)) else { return };
            let _ = sock.set_read_timeout(Some(HELLO_WITHIN));
            let door = Door { node, observe_only: cur.settings.mode == Mode::Observe, sock, slot: Some(slot) };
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
