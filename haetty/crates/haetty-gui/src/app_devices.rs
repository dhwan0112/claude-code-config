use std::collections::HashMap;
use std::time::{Duration, Instant};

use haetty_proto::wire::Attention;

use super::{SidebarEvent, Tab, UserEvent, Win};
use crate::bridges::State;
use crate::devices::{self, Device, Facts, Input};
use crate::devicestore::{self, Store};
use crate::hosts::{self, Host, Resolved, Source};
use crate::sidebar::Section;

const READ_EVERY: Duration = Duration::from_secs(60);

#[derive(Default)]
pub(super) struct Devices {
    pub(super) hosts: Vec<Host>,
    resolved: Option<Vec<(String, Resolved)>>,
    reading: bool,
    read_at: Option<Instant>,
    focused: bool,
    focus_due: bool,
    store: Store,
    live: Vec<String>,
    used: HashMap<crate::panes::TabId, u64>,
    seq: u64,
    epoch: u64,
}

impl Devices {
    pub(super) fn load() -> Devices {
        let mut store = devicestore::load_at(&devicestore::file());
        store.forget_old(unix_now());
        Devices { store, ..Devices::default() }
    }

    pub(super) fn left(&mut self, tab: crate::panes::TabId) {
        self.seq += 1;
        self.used.insert(tab, self.seq);
    }

    fn got(&mut self, epoch: u64, resolved: Vec<(String, Resolved)>, hosts: Vec<Host>) -> bool {
        self.reading = false;
        if epoch != self.epoch {
            return false;
        }
        self.resolved = Some(resolved);
        self.hosts = hosts;
        true
    }

    fn hosts_read(&mut self, list: &[Host], config: Vec<(String, Resolved)>) {
        self.epoch += 1;
        self.resolved = Some(config);
        self.hosts = list.to_vec();
    }
}

fn unix_now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

fn first_label(name: &str) -> &str {
    if name.parse::<std::net::IpAddr>().is_ok() {
        return name;
    }
    name.split('.').next().unwrap_or(name)
}

fn label_of(h: &Host) -> String {
    match h.source {
        Source::Tailscale => first_label(&h.name).to_string(),
        Source::Ssh | Source::Both => hosts::short(&h.name).to_string(),
    }
}

pub(super) struct Aliases<'a> {
    hosts: &'a [Host],
    names: Vec<(String, usize)>,
}

impl<'a> Aliases<'a> {
    pub(super) fn new(hosts: &'a [Host]) -> Aliases<'a> {
        let mut names = vec![];
        for (i, h) in hosts.iter().enumerate() {
            names.push((devices::key(&h.name), i));
            if let Some(d) = h.device.as_deref().map(str::to_lowercase) {
                names.push((first_label(&d).to_string(), i));
                names.push((d, i));
            }
        }
        Aliases { hosts, names }
    }

    fn host(&self, raw: &str) -> Option<&'a Host> {
        let k = devices::key(raw);
        let exact = self.names.iter().find(|(n, i)| *n == k && devices::key(&self.hosts[*i].name) == k);
        exact.or_else(|| self.names.iter().find(|(n, _)| *n == k)).map(|(_, i)| &self.hosts[*i])
    }

    pub(super) fn canon(&self, raw: &str) -> Facts {
        match self.host(raw) {
            Some(h) => Facts {
                key: devices::key(&h.name),
                name: h.name.clone(),
                label: label_of(h),
                online: h.online,
                last_seen: h.last_seen.clone(),
                ..Facts::default()
            },
            None => Facts { label: hosts::short(raw).to_string(), ..Facts::named(raw) },
        }
    }
}

fn tab_host(t: &Tab) -> Option<String> {
    match &t.remote {
        Some(r) => Some(r.host.clone()),
        None => hosts::host_of(&t.spec.program, &t.spec.args),
    }
}

fn stored(facts: &mut Vec<Facts>, al: &Aliases, store: &Store) -> (Vec<String>, Vec<(String, u64)>) {
    let favourites = store.favourites.iter().map(|n| entry(facts, al, n).key.clone()).collect();
    let recent = store.recent.iter().map(|(n, t)| (entry(facts, al, n).key.clone(), *t)).collect();
    (favourites, recent)
}

fn pin_toggle(s: &mut Store, al: &Aliases, raw: &str) -> Option<(Facts, bool)> {
    let f = al.canon(raw);
    if f.key.is_empty() || f.name.trim().contains(char::is_whitespace) {
        return None;
    }
    let pinned = s.toggle_by(&f.name, |stored| al.canon(stored).key == f.key);
    Some((f, pinned))
}

fn entry<'f>(all: &'f mut Vec<Facts>, al: &Aliases, raw: &str) -> &'f mut Facts {
    let f = al.canon(raw);
    let at = match all.iter().position(|x| x.key == f.key) {
        Some(i) => i,
        None => {
            all.push(f);
            all.len() - 1
        }
    };
    &mut all[at]
}

impl Win {
    fn device_facts(&self, al: &Aliases) -> Vec<Facts> {
        let mut all: Vec<Facts> = vec![];
        for h in &self.devices.hosts {
            entry(&mut all, al, &h.name);
        }
        for t in &self.tabs {
            let Some(raw) = tab_host(t) else { continue };
            let live = t.exited.is_none() && t.remote.as_ref().is_none_or(|r| r.live);
            let f = entry(&mut all, al, &raw);
            f.present = true;
            f.tabs += usize::from(live);
            if t.dropped() {
                f.dropped.get_or_insert_with(|| "lost".into());
            }
            f.asks += usize::from(t.attention() == Attention::Ask);
        }
        for l in &self.links {
            let f = entry(&mut all, al, &l.host);
            f.present = true;
            if l.up().is_some() {
                f.link_up = true;
                f.by_ts |= l.by_ts();
            } else if l.was_up {
                let why = match &l.state {
                    State::Stopped(w) => w.clone(),
                    _ => "lost".into(),
                };
                f.dropped = Some(why);
            }
            f.asks += usize::from(l.asks());
        }
        for (h, list) in &self.host_sessions {
            let n = list.iter().filter(|s| s.attention == Attention::Ask).count();
            if n > 0 {
                entry(&mut all, al, h).asks += n;
            }
        }
        all
    }

    pub(super) fn device_rows(&self) -> Vec<Device> {
        if !self.cfg.sidebar_devices {
            return vec![];
        }
        let al = Aliases::new(&self.devices.hosts);
        let mut facts = self.device_facts(&al);
        let (favourites, recent) = stored(&mut facts, &al, &self.devices.store);
        let table: &[_] = if self.cfg.sidebar_devices_grey { &devices::LOOK_GREY } else { &devices::LOOK };
        let input = Input {
            favourites: &favourites,
            recent: &recent,
            recent_max: self.cfg.sidebar_devices_recent,
            now_s: unix_now(),
            facts: &facts,
        };
        let mut rows = devices::select(&input, table);
        for d in &mut rows {
            if let Some(w) = self.transfer_word(&d.name) {
                d.right = vec![w];
            }
        }
        rows
    }

    fn device_name(&self, key: &str) -> String {
        self.device_rows()
            .into_iter()
            .find(|d| d.key == key)
            .map_or_else(|| Aliases::new(&self.devices.hosts).canon(key).name, |d| d.name)
    }

    fn device_tab(&self, key: &str) -> Option<usize> {
        let al = Aliases::new(&self.devices.hosts);
        let mine: Vec<usize> = (0..self.tabs.len())
            .filter(|&i| tab_host(&self.tabs[i]).is_some_and(|h| al.canon(&h).key == key))
            .collect();
        if mine.contains(&self.active) {
            return Some(self.active);
        }
        mine.into_iter().max_by_key(|&i| (self.devices.used.get(&self.tabs[i].uid).copied().unwrap_or(0), i))
    }

    pub(super) fn device_go(&mut self, key: &str, claude: bool) {
        self.sidebar_overlay = false;
        self.sidebar_focus = false;
        if !claude {
            if let Some(i) = self.device_tab(key) {
                self.select(i);
                return;
            }
        }
        let name = self.device_name(key);
        log::info!("devices: {} ({})", if claude { "connect and run" } else { "connect" }, hosts::short(&name));
        self.connect_named(&name, claude);
    }

    pub(super) fn device_key(&mut self, key: &str, device: &str) {
        match key {
            "p" => {
                let name = self.device_name(device);
                let note = self.device_pin_note(&name);
                self.show_hint(note);
            }
            "c" => self.device_go(device, true),
            "s" | "g" => {
                let name = self.device_name(device);
                self.transfer_open(Some(&name), key == "s", vec![]);
            }
            _ => {}
        }
    }

    pub(super) fn device_pin_note(&mut self, raw: &str) -> String {
        let al = Aliases::new(&self.devices.hosts);
        let mut done = None;
        let saved = devicestore::update_at(&devicestore::file(), |s| {
            done = pin_toggle(s, &al, raw);
            done.is_some()
        });
        let Some((f, pinned)) = done else { return format!("{raw}: not a device name") };
        match saved {
            Ok(s) => {
                self.devices.store = s;
                log::info!("devices: {} {}", f.label, if pinned { "pinned" } else { "unpinned" });
                self.full = true;
                self.recompose();
                if pinned {
                    format!("{}: a favourite in Devices", f.label)
                } else {
                    format!("{}: no longer a favourite", f.label)
                }
            }
            Err(e) => {
                log::warn!("devices: the favourites were not saved: {e}");
                format!("{}: not saved ({e})", f.label)
            }
        }
    }

    pub(super) fn devices_pin_active(&mut self) {
        match tab_host(self.tab()) {
            Some(h) => {
                let note = self.device_pin_note(&h);
                self.show_hint(note);
            }
            None => self.show_hint(
                "Devices: this tab is on no other device · p on a device row or * on the Hosts screen pins one".into(),
            ),
        }
    }

    fn devices_note_live(&mut self) {
        let al = Aliases::new(&self.devices.hosts);
        let live: Vec<Facts> = self.device_facts(&al).into_iter().filter(Facts::live).collect();
        let new: Vec<String> =
            live.iter().filter(|f| !self.devices.live.contains(&f.key)).map(|f| f.name.clone()).collect();
        self.devices.live = live.into_iter().map(|f| f.key).collect();
        if new.is_empty() {
            return;
        }
        let now = unix_now();
        let noted = devicestore::update_at(&devicestore::file(), |s| {
            let mut changed = false;
            for n in &new {
                changed |= s.note_recent(n, now);
            }
            changed
        });
        match noted {
            Ok(s) => self.devices.store = s,
            Err(e) => log::warn!("devices: the recent devices were not saved: {e}"),
        }
    }

    pub(super) fn devices_tick(&mut self, now: Instant) -> Option<Instant> {
        self.devices_note_live();
        if self.focused && !self.devices.focused {
            self.devices.focus_due = true;
        }
        self.devices.focused = self.focused;
        if !self.cfg.sidebar_devices || self.tabs.is_empty() || !self.sidebar_visible() || self.devices.reading {
            return None;
        }
        if self.device_rows().is_empty() {
            return None;
        }
        let unfolded = !self.folded.contains(&Section::Devices);
        let due = match self.devices.read_at {
            None => true,
            Some(t) => self.devices.focus_due || (unfolded && now.duration_since(t) >= READ_EVERY),
        };
        if due {
            self.devices.focus_due = false;
            self.devices_read(now);
        }
        if self.devices.reading || !unfolded {
            return None;
        }
        self.devices.read_at.map(|t| t + READ_EVERY)
    }

    fn devices_read(&mut self, now: Instant) {
        let old = self.devices.resolved.clone();
        let epoch = self.devices.epoch;
        let proxy = self.proxy.clone();
        let spawned = std::thread::Builder::new().name("haetty-devices".into()).spawn(move || {
            let (resolved, hosts) = read(old);
            let _ = proxy.send_event(UserEvent::Sidebar(SidebarEvent::Devices(epoch, resolved, hosts)));
        });
        match spawned {
            Ok(_) => {
                self.devices.reading = true;
                self.devices.read_at = Some(now);
            }
            Err(e) => log::warn!("devices: no reading thread: {e}"),
        }
    }

    pub(super) fn devices_got(&mut self, epoch: u64, resolved: Vec<(String, Resolved)>, hosts: Vec<Host>) {
        let n = hosts.len();
        if self.devices.got(epoch, resolved, hosts) {
            log::info!("devices: {n} hosts read");
        } else {
            log::info!("devices: a read older than the Hosts screen's dropped");
        }
    }

    pub(super) fn devices_hosts_read(&mut self, list: &[Host], config: Vec<(String, Resolved)>) {
        self.devices.hosts_read(list, config);
    }

    pub(super) fn transfer_open(&mut self, host: Option<&str>, send: bool, from: Vec<std::path::PathBuf>) {
        let _ = (host, send, from);
        self.show_hint("moving files: not in this build".into());
    }

    pub(super) fn transfer_word(&self, host: &str) -> Option<String> {
        let _ = host;
        None
    }
}

fn resolve_with(
    names: Vec<String>,
    old: Option<&[(String, Resolved)]>,
    resolve: impl Fn(&str) -> Option<Resolved>,
) -> Vec<(String, Resolved)> {
    names
        .into_iter()
        .map(|n| {
            let r = match old {
                Some(o) => o.iter().find(|(m, _)| *m == n).map(|(_, r)| r.clone()).unwrap_or_default(),
                None => resolve(&n).unwrap_or_default(),
            };
            (n, r)
        })
        .collect()
}

fn read(old: Option<Vec<(String, Resolved)>>) -> (Vec<(String, Resolved)>, Vec<Host>) {
    let names = hosts::config_path().map(|p| hosts::config_hosts(&p)).unwrap_or_default();
    let resolved = resolve_with(names, old.as_deref(), hosts::resolve);
    let (found, _) = hosts::tailscale_status();
    let merged = hosts::merge(&resolved, &found);
    (resolved, merged)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn host(name: &str, source: Source, device: Option<&str>, online: Option<bool>) -> Host {
        Host {
            name: name.into(),
            source,
            address: String::new(),
            remote_command: false,
            online,
            tailscale_ssh: None,
            last_seen: None,
            device: device.map(str::to_string),
            ts_ip: None,
        }
    }

    #[test]
    fn a_config_host_that_is_a_tailscale_device_is_one_device() {
        let list = vec![
            host("Pauli", Source::Both, Some("pauli.tail1.ts.net"), Some(true)),
            host("planck.tail1.ts.net", Source::Tailscale, Some("planck.tail1.ts.net"), Some(false)),
            host("build", Source::Ssh, None, None),
        ];
        let al = Aliases::new(&list);
        for raw in ["pauli", "kim@pauli", "pauli.tail1.ts.net", "PAULI"] {
            let f = al.canon(raw);
            assert_eq!((f.key.as_str(), f.name.as_str(), f.label.as_str()), ("pauli", "Pauli", "Pauli"), "{raw}");
            assert_eq!(f.online, Some(true));
        }
        let p = al.canon("planck");
        assert_eq!((p.key.as_str(), p.label.as_str()), ("planck.tail1.ts.net", "planck"));
        assert_eq!(p.online, Some(false));
        let other = al.canon("kim@dirac");
        assert_eq!((other.key.as_str(), other.name.as_str(), other.label.as_str()), ("dirac", "kim@dirac", "dirac"));
        assert_eq!(other.online, None);
    }

    #[test]
    fn a_favourite_unpins_by_its_device_whatever_name_it_was_stored_under() {
        let ts = vec![host("planck.tail1.ts.net", Source::Tailscale, Some("planck.tail1.ts.net"), Some(true))];
        let none: Vec<Host> = vec![];
        let mut s = Store::default();
        let (f, pinned) = pin_toggle(&mut s, &Aliases::new(&none), "planck").unwrap();
        assert!(pinned);
        assert_eq!((f.key.as_str(), s.favourites.as_slice()), ("planck", ["planck".to_string()].as_slice()));
        let al = Aliases::new(&ts);
        let mut facts = vec![];
        let (fav, _) = stored(&mut facts, &al, &s);
        assert_eq!(fav, ["planck.tail1.ts.net"], "the row is the Tailscale device");
        let (f, pinned) = pin_toggle(&mut s, &al, &fav[0]).unwrap();
        assert!(!pinned, "p on that row unpins it");
        assert_eq!(f.label, "planck");
        assert!(s.favourites.is_empty(), "{:?}", s.favourites);
        let mut by_hand = Store::parse("planck\nplanck.tail1.ts.net\nPLANCK.tail1.ts.net\n");
        assert_eq!(by_hand.favourites.len(), 2);
        assert_eq!(pin_toggle(&mut by_hand, &al, "planck.tail1.ts.net").map(|(_, p)| p), Some(false));
        assert!(by_hand.favourites.is_empty(), "every name of the device goes");
        assert!(pin_toggle(&mut by_hand, &al, "a b").is_none());
        assert!(pin_toggle(&mut by_hand, &al, " ").is_none());
    }

    #[test]
    fn a_device_reached_as_user_at_host_is_kept_and_connected_with_its_user() {
        let none: Vec<Host> = vec![];
        let al = Aliases::new(&none);
        let mut s = Store::default();
        let (f, pinned) = pin_toggle(&mut s, &al, "kim@dirac").unwrap();
        assert!(pinned);
        assert_eq!(f.key, "dirac");
        assert_eq!(s.favourites, ["kim@dirac"]);
        assert!(s.note_recent("kim@kdh02", 100));
        let mut facts = vec![];
        let (fav, recent) = stored(&mut facts, &al, &s);
        assert_eq!(
            (fav.as_slice(), recent.as_slice()),
            (["dirac".to_string()].as_slice(), [("kdh02".to_string(), 100)].as_slice())
        );
        let input = Input { favourites: &fav, recent: &recent, recent_max: 3, now_s: 200, facts: &facts };
        let rows = devices::select(&input, &devices::LOOK);
        let named: Vec<(&str, &str, &str)> =
            rows.iter().map(|d| (d.key.as_str(), d.name.as_str(), d.label.as_str())).collect();
        assert_eq!(named, [("dirac", "kim@dirac", "dirac"), ("kdh02", "kim@kdh02", "kdh02")]);
        let (_, pinned) = pin_toggle(&mut s, &al, "dirac").unwrap();
        assert!(!pinned, "the row's key unpins the name with its user");
        assert!(s.favourites.is_empty());
    }

    #[test]
    fn a_hosts_screen_read_wins_over_a_devices_read_started_before_it() {
        let mut d = Devices::default();
        let first = d.epoch;
        let fresh =
            vec![("box".to_string(), Resolved { hostname: "pauli.tail1.ts.net".into(), ..Resolved::default() })];
        let list = vec![host("box", Source::Both, Some("pauli.tail1.ts.net"), Some(true))];
        d.reading = true;
        d.hosts_read(&list, fresh.clone());
        let stale = vec![host("box", Source::Ssh, None, None)];
        assert!(!d.got(first, vec![("box".into(), Resolved::default())], stale.clone()));
        assert!(!d.reading);
        assert_eq!(d.hosts, list, "the older read is dropped");
        assert_eq!(d.resolved.as_deref(), Some(fresh.as_slice()));
        let again = resolve_with(vec!["box".into()], d.resolved.as_deref(), |_| None);
        assert_eq!(again, fresh, "the next read reuses the Hosts screen's ssh -G answers");
        assert!(d.got(d.epoch, again, list.clone()));
        assert_eq!(d.hosts, list);
    }

    #[test]
    fn ssh_minus_g_runs_on_the_first_read_only_and_later_reads_reuse_its_answers() {
        let asked = std::cell::Cell::new(0);
        let ask = |n: &str| {
            asked.set(asked.get() + 1);
            Some(Resolved { hostname: format!("{n}.lan"), port: 22, ..Resolved::default() })
        };
        let first = resolve_with(vec!["alpha".into(), "beta".into()], None, ask);
        assert_eq!(asked.get(), 2);
        assert_eq!(first[1].1.hostname, "beta.lan");
        let again = resolve_with(vec!["alpha".into(), "gamma".into()], Some(&first), ask);
        assert_eq!(asked.get(), 2, "no ssh -G after the first read");
        assert_eq!(again[0].1.hostname, "alpha.lan");
        assert_eq!(again[1].1, Resolved::default(), "a host added later matches by its name until the next start");
        assert_eq!(first_label("100.64.0.2"), "100.64.0.2");
        assert_eq!(first_label("planck.tail1.ts.net"), "planck");
    }
}
