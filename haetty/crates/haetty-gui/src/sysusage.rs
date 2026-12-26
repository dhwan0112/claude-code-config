use std::collections::HashMap;
#[cfg(not(windows))]
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

pub const INTERVAL_MIN_MS: u64 = 200;
pub const INTERVAL_MAX_MS: u64 = 60_000;
pub const RESUME_AFTER: Duration = Duration::from_millis(250);
pub const NAME_MAX: usize = 5;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Gpu {
    pub key: String,
    pub name: String,
    pub percent: Option<u8>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Sample {
    pub cpu: Option<u8>,
    pub ram: Option<u8>,
    pub gpus: Vec<Gpu>,
}

pub trait Source: Send {
    fn sample(&mut self, now: Instant) -> Sample;
    fn pause(&mut self);
}

pub fn percent(value: f64) -> u8 {
    value.round().clamp(0.0, 100.0) as u8
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ticks {
    pub idle: u64,
    pub total: u64,
}

pub fn cpu_percent(before: Ticks, now: Ticks) -> Option<u8> {
    let total = now.total.checked_sub(before.total)?;
    let idle = now.idle.checked_sub(before.idle)?;
    (total > 0 && idle <= total).then(|| percent((total - idle) as f64 * 100.0 / total as f64))
}

pub fn percent_used(total: u64, available: u64) -> Option<u8> {
    (total > 0).then(|| percent(total.saturating_sub(available) as f64 * 100.0 / total as f64))
}

#[cfg(any(not(windows), test))]
pub fn busy_from_idle(idle_ms: u64, wall_ms: u64) -> Option<u8> {
    (wall_ms > 0).then(|| percent(100.0 - idle_ms as f64 * 100.0 / wall_ms as f64))
}

const VENDOR_WORDS: &[(&str, &str)] =
    &[("amd", "AMD"), ("ati", "ATI"), ("intel", "Intel"), ("nvidia", "NV"), ("microsoft", "MS"), ("qualcomm", "Qcom")];
const BRAND_WORDS: &[&str] = &["radeon", "geforce", "arc", "iris", "quadro", "tesla", "firepro", "adreno"];
const GENERIC_WORDS: &[&str] = &[
    "graphics",
    "gpu",
    "rx",
    "rtx",
    "gtx",
    "gt",
    "uhd",
    "hd",
    "mobile",
    "laptop",
    "max-q",
    "series",
    "adapter",
    "display",
    "corporation",
];

fn without_marks(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut depth = 0usize;
    for c in text.chars() {
        match c {
            '(' => depth += 1,
            ')' => {
                depth = depth.saturating_sub(1);
                out.push(' ');
            }
            '®' | '™' => out.push(' '),
            _ if depth == 0 => out.push(c),
            _ => {}
        }
    }
    out
}

pub fn short_name(full: &str) -> String {
    let inner = match (full.find('['), full.rfind(']')) {
        (Some(a), Some(b)) if a < b => full[a + 1..b].split('/').next().unwrap_or_default(),
        _ => full,
    };
    let plain = without_marks(inner);
    let (mut vendor, mut brand, mut words) = (None, None, Vec::new());
    for w in plain.split_whitespace() {
        let lower = w.to_ascii_lowercase();
        if let Some((_, label)) = VENDOR_WORDS.iter().find(|(k, _)| *k == lower) {
            vendor.get_or_insert(*label);
        } else if BRAND_WORDS.contains(&lower.as_str()) {
            brand.get_or_insert(w);
        } else if !GENERIC_WORDS.contains(&lower.as_str()) {
            words.push(w);
        }
    }
    let len = |w: &str| w.chars().count();
    let pick = match words.iter().position(|w| w.chars().any(|c| c.is_ascii_digit())) {
        Some(i) if len(words[i]) <= 2 && i > 0 && len(words[i - 1]) + len(words[i]) <= NAME_MAX => {
            format!("{}{}", words[i - 1], words[i])
        }
        Some(i) => words[i].to_string(),
        None => match (words.first(), brand, vendor) {
            (Some(w), _, _) => w.to_string(),
            (None, Some(b), _) if len(b) <= NAME_MAX => b.to_string(),
            (None, _, Some(v)) => v.to_string(),
            _ => "GPU".to_string(),
        },
    };
    pick.chars().take(NAME_MAX).collect()
}

pub fn number_duplicates(gpus: &mut [Gpu]) {
    let names: Vec<String> = gpus.iter().map(|g| g.name.clone()).collect();
    for (i, g) in gpus.iter_mut().enumerate() {
        let same = |n: &&String| **n == names[i];
        if names.iter().filter(same).count() > 1 {
            g.name = format!("{}#{}", names[i], names[..=i].iter().filter(same).count());
        }
    }
}

pub fn vendor_name(id: u32) -> Option<&'static str> {
    Some(match id {
        0x1002 | 0x1022 => "AMD",
        0x8086 => "Intel",
        0x10de => "NVIDIA",
        0x5143 => "Qualcomm",
        0x1414 => "Microsoft",
        0x102b => "Matrox",
        0x1a03 => "ASPEED",
        _ => return None,
    })
}

pub fn is_virtual_vendor(id: u32) -> bool {
    matches!(id, 0x1af4 | 0x1b36 | 0x1234 | 0x15ad | 0x80ee | 0x1414 | 0x1ab8)
}

#[cfg(any(not(windows), test))]
pub fn is_virtual_driver(driver: &str) -> bool {
    matches!(
        driver,
        "virtio_gpu"
            | "virtio-gpu"
            | "vkms"
            | "simpledrm"
            | "simple-framebuffer"
            | "efidrm"
            | "vesadrm"
            | "ofdrm"
            | "bochs"
            | "bochs-drm"
            | "qxl"
            | "cirrus"
            | "cirrus-qemu"
            | "vmwgfx"
            | "vboxvideo"
            | "hyperv_drm"
            | "udl"
            | "gud"
            | "evdi"
            | "gm12u320"
    )
}

#[cfg(any(not(windows), test))]
pub fn parse_stat_cpu(text: &str) -> Option<Ticks> {
    let line = text.lines().next()?.strip_prefix("cpu ")?;
    let fields: Vec<u64> = line.split_whitespace().take(8).map(|f| f.parse().ok()).collect::<Option<_>>()?;
    if fields.len() < 4 {
        return None;
    }
    let iowait = fields.get(4).copied().unwrap_or(0);
    Some(Ticks { idle: fields[3].saturating_add(iowait), total: fields.iter().fold(0u64, |a, b| a.saturating_add(*b)) })
}

#[cfg(any(not(windows), test))]
pub fn parse_meminfo_used(text: &str) -> Option<u8> {
    let kb = |key: &str| -> Option<u64> {
        let rest = text.lines().find_map(|l| l.strip_prefix(key))?;
        let mut parts = rest.split_whitespace();
        let n = parts.next()?.parse().ok()?;
        (parts.next() == Some("kB")).then_some(n)
    };
    percent_used(kb("MemTotal:")?, kb("MemAvailable:")?)
}

#[cfg(any(not(windows), test))]
fn bracketed(name: &str) -> Option<String> {
    let (a, b) = (name.find('[')?, name.rfind(']')?);
    let inner = name.get(a + 1..b)?.trim();
    (!inner.is_empty() && !inner.contains('/')).then(|| inner.to_string())
}

#[cfg(any(not(windows), test))]
pub fn pci_ids_name(text: &str, vendor: u16, device: u16) -> Option<String> {
    let (v, d) = (format!("{vendor:04x}"), format!("{device:04x}"));
    let mut in_vendor = false;
    for line in text.lines() {
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        match line.strip_prefix('\t') {
            Some(rest) if in_vendor && !rest.starts_with('\t') => {
                if let Some(name) = rest.strip_prefix(d.as_str()).and_then(|r| r.strip_prefix("  ")) {
                    return bracketed(name);
                }
            }
            Some(_) => {}
            None if in_vendor => return None,
            None => in_vendor = line.strip_prefix(v.as_str()).is_some_and(|r| r.starts_with("  ")),
        }
    }
    None
}

#[cfg(any(not(windows), test))]
pub fn amdgpu_ids_name(text: &str, device: u16, revision: u16) -> Option<String> {
    text.lines().filter(|l| !l.starts_with('#')).find_map(|line| {
        let mut parts = line.splitn(3, ',');
        let dev = u16::from_str_radix(parts.next()?.trim(), 16).ok()?;
        let rev = u16::from_str_radix(parts.next()?.trim(), 16).ok()?;
        let name = parts.next()?.trim();
        (dev == device && rev == revision && !name.is_empty()).then(|| name.to_string())
    })
}

#[cfg(any(not(windows), test))]
pub fn nvidia_model(text: &str) -> Option<String> {
    let model = text.lines().find_map(|l| l.strip_prefix("Model:"))?.trim();
    (!model.is_empty()).then(|| model.to_string())
}

#[cfg(any(not(windows), test))]
pub fn is_card_node(name: &str) -> bool {
    name.strip_prefix("card").is_some_and(|d| !d.is_empty() && d.bytes().all(|b| b.is_ascii_digit()))
}

#[cfg(any(not(windows), test))]
fn uevent_field<'a>(text: &'a str, key: &str) -> Option<&'a str> {
    text.lines().find_map(|l| l.strip_prefix(key)?.strip_prefix('=')).map(str::trim).filter(|v| !v.is_empty())
}

#[cfg(any(not(windows), test))]
fn hex16(text: &str) -> Option<u16> {
    let t = text.trim();
    u16::from_str_radix(t.strip_prefix("0x").unwrap_or(t), 16).ok()
}

#[cfg(any(not(windows), test))]
fn pci_id(text: &str) -> Option<(u16, u16)> {
    let (v, d) = text.split_once(':')?;
    Some((hex16(v)?, hex16(d)?))
}

#[cfg(not(windows))]
fn read(path: &Path) -> Option<String> {
    std::fs::read_to_string(path).ok()
}

#[cfg(not(windows))]
fn numbered_dirs(dir: &Path, prefix: &str) -> Vec<PathBuf> {
    let mut found: Vec<(u32, PathBuf)> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().into_string().ok()?;
            let n = name.strip_prefix(prefix)?.parse().ok()?;
            Some((n, e.path()))
        })
        .collect();
    found.sort();
    found.into_iter().map(|(_, p)| p).collect()
}

#[cfg(not(windows))]
const NVIDIA_GPUS: &str = "proc/driver/nvidia/gpus";
#[cfg(not(windows))]
const NVIDIA_NODE: &str = "nvidia:";

#[cfg(not(windows))]
enum Busy {
    Percent(PathBuf),
    Idle { files: Vec<PathBuf>, enable: Option<PathBuf> },
    Unknown,
}

#[cfg(not(windows))]
struct Card {
    node: String,
    slot: String,
    name: String,
    busy: Busy,
    runtime: PathBuf,
    prev: Vec<u64>,
    prev_at: Option<Instant>,
    slept: bool,
}

#[cfg(not(windows))]
impl Card {
    fn read_busy(&mut self, now: Instant) -> Option<Option<u8>> {
        let Card { busy, runtime, prev, prev_at, slept, .. } = self;
        if read(runtime).is_some_and(|s| s.trim() == "suspended") {
            prev.clear();
            *prev_at = None;
            *slept = true;
            return Some(Some(0));
        }
        match busy {
            Busy::Unknown => Some(None),
            Busy::Percent(path) => {
                let v: u8 = read(path)?.trim().parse().ok()?;
                Some(Some(v.min(100)))
            }
            Busy::Idle { files, enable } => {
                if enable.as_deref().and_then(read).is_some_and(|t| t.trim() == "0") {
                    return Some(None);
                }
                let values: Vec<u64> = files.iter().map(|f| read(f)?.trim().parse().ok()).collect::<Option<_>>()?;
                let out = match *prev_at {
                    Some(at) if prev.len() == values.len() => {
                        let wall = now.saturating_duration_since(at).as_millis() as u64;
                        values
                            .iter()
                            .zip(prev.iter())
                            .filter_map(|(v, p)| busy_from_idle(v.checked_sub(*p)?, wall))
                            .max()
                    }
                    _ => slept.then_some(0),
                };
                *prev = values;
                *prev_at = Some(now);
                *slept = false;
                Some(out)
            }
        }
    }

    fn forget(&mut self) {
        self.prev.clear();
        self.prev_at = None;
        self.slept = false;
    }
}

#[cfg(not(windows))]
pub struct Sampler {
    root: PathBuf,
    cpu: Option<Ticks>,
    nodes: Vec<String>,
    cards: Vec<Card>,
    stale: bool,
    names: HashMap<(u16, u16, u16), String>,
}

#[cfg(not(windows))]
impl Sampler {
    pub fn new() -> Self {
        Self::with_root(PathBuf::from("/"))
    }

    pub fn with_root(root: PathBuf) -> Self {
        Sampler { root, cpu: None, nodes: Vec::new(), cards: Vec::new(), stale: true, names: HashMap::new() }
    }

    pub fn sample(&mut self, now: Instant) -> Sample {
        let ticks = read(&self.root.join("proc/stat")).and_then(|t| parse_stat_cpu(&t));
        let cpu = self.cpu.zip(ticks).and_then(|(a, b)| cpu_percent(a, b));
        self.cpu = ticks;
        let ram = read(&self.root.join("proc/meminfo")).and_then(|t| parse_meminfo_used(&t));
        self.refresh();
        let mut failed = false;
        let gpus = self
            .cards
            .iter_mut()
            .map(|c| {
                let reading = c.read_busy(now);
                failed |= reading.is_none();
                Gpu { key: c.slot.clone(), name: c.name.clone(), percent: reading.flatten() }
            })
            .collect();
        self.stale = failed;
        Sample { cpu, ram, gpus }
    }

    pub fn list(&mut self) -> Option<Vec<Gpu>> {
        self.refresh();
        Some(self.cards.iter().map(|c| Gpu { key: c.slot.clone(), name: c.name.clone(), percent: None }).collect())
    }

    pub fn pause(&mut self) {
        self.cpu = None;
        self.cards.iter_mut().for_each(Card::forget);
    }

    fn drm(&self) -> PathBuf {
        self.root.join("sys/class/drm")
    }

    fn refresh(&mut self) {
        let mut nodes: Vec<String> = std::fs::read_dir(self.drm())
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|e| e.file_name().into_string().ok())
            .filter(|n| is_card_node(n))
            .collect();
        nodes.extend(
            std::fs::read_dir(self.root.join(NVIDIA_GPUS))
                .into_iter()
                .flatten()
                .flatten()
                .filter_map(|e| e.file_name().into_string().ok())
                .map(|slot| format!("{NVIDIA_NODE}{slot}")),
        );
        nodes.sort();
        if nodes == self.nodes && !self.stale {
            return;
        }
        let mut old = std::mem::take(&mut self.cards);
        let mut cards: Vec<Card> = nodes.iter().filter(|n| is_card_node(n)).filter_map(|n| self.probe(n)).collect();
        let without_drm: Vec<Card> = nodes
            .iter()
            .filter_map(|n| n.strip_prefix(NVIDIA_NODE))
            .filter(|slot| !cards.iter().any(|c| c.slot == *slot))
            .map(|slot| self.nvidia_card(slot))
            .collect();
        cards.extend(without_drm);
        for c in &mut cards {
            if let Some(o) = old.iter_mut().find(|o| o.node == c.node && o.slot == c.slot) {
                c.prev = std::mem::take(&mut o.prev);
                c.prev_at = o.prev_at;
                c.slept = o.slept;
            }
        }
        cards.sort_by(|a, b| a.slot.cmp(&b.slot));
        let mut named: Vec<Gpu> =
            cards.iter().map(|c| Gpu { key: c.slot.clone(), name: c.name.clone(), percent: None }).collect();
        number_duplicates(&mut named);
        for (c, g) in cards.iter_mut().zip(named) {
            c.name = g.name;
        }
        self.cards = cards;
        self.nodes = nodes;
        self.stale = false;
    }

    fn probe(&mut self, node: &str) -> Option<Card> {
        let card = self.drm().join(node);
        let dev = card.join("device");
        let uevent = read(&dev.join("uevent"))?;
        let slot = uevent_field(&uevent, "PCI_SLOT_NAME")?.to_string();
        let driver = uevent_field(&uevent, "DRIVER").unwrap_or_default().to_string();
        let (vendor, device) = uevent_field(&uevent, "PCI_ID").and_then(pci_id)?;
        let render = std::fs::read_dir(dev.join("drm"))
            .into_iter()
            .flatten()
            .flatten()
            .any(|e| e.file_name().to_string_lossy().starts_with("renderD"));
        if is_virtual_vendor(u32::from(vendor)) || is_virtual_driver(&driver) || !render {
            return None;
        }
        let revision = read(&dev.join("revision")).and_then(|t| hex16(&t)).unwrap_or(0);
        let name = self.name(vendor, device, revision, &driver, &slot);
        let busy = match driver.as_str() {
            "amdgpu" => Busy::Percent(dev.join("gpu_busy_percent")),
            "i915" => {
                let mut files: Vec<PathBuf> = numbered_dirs(&card.join("gt"), "gt")
                    .into_iter()
                    .map(|g| g.join("rc6_residency_ms"))
                    .filter(|p| p.exists())
                    .collect();
                let whole = card.join("power/rc6_residency_ms");
                if files.is_empty() && whole.exists() {
                    files.push(whole);
                }
                let enable = Some(card.join("power/rc6_enable")).filter(|p| p.exists());
                if files.is_empty() {
                    Busy::Unknown
                } else {
                    Busy::Idle { files, enable }
                }
            }
            "xe" => {
                let files: Vec<PathBuf> = numbered_dirs(&dev, "tile")
                    .iter()
                    .flat_map(|t| numbered_dirs(t, "gt"))
                    .map(|g| g.join("gtidle/idle_residency_ms"))
                    .filter(|p| p.exists())
                    .collect();
                if files.is_empty() {
                    Busy::Unknown
                } else {
                    Busy::Idle { files, enable: None }
                }
            }
            _ => Busy::Unknown,
        };
        Some(Card {
            node: node.to_string(),
            slot,
            name,
            busy,
            runtime: dev.join("power/runtime_status"),
            prev: Vec::new(),
            prev_at: None,
            slept: false,
        })
    }

    fn nvidia_card(&mut self, slot: &str) -> Card {
        let pci = self.root.join("sys/bus/pci/devices").join(slot);
        let device = read(&pci.join("device")).and_then(|t| hex16(&t));
        let revision = read(&pci.join("revision")).and_then(|t| hex16(&t)).unwrap_or(0);
        let name = match device {
            Some(d) => self.name(0x10de, d, revision, "nvidia", slot),
            None => short_name(&self.nvidia_info(slot).unwrap_or_else(|| "NVIDIA".to_string())),
        };
        Card {
            node: format!("{NVIDIA_NODE}{slot}"),
            slot: slot.to_string(),
            name,
            busy: Busy::Unknown,
            runtime: pci.join("power/runtime_status"),
            prev: Vec::new(),
            prev_at: None,
            slept: false,
        }
    }

    fn nvidia_info(&self, slot: &str) -> Option<String> {
        read(&self.root.join(NVIDIA_GPUS).join(slot).join("information")).and_then(|t| nvidia_model(&t))
    }

    fn name(&mut self, vendor: u16, device: u16, revision: u16, driver: &str, slot: &str) -> String {
        if let Some(n) = self.names.get(&(vendor, device, revision)) {
            return n.clone();
        }
        let file = |rel: &str| read(&self.root.join(rel));
        let full = (vendor == 0x1002)
            .then(|| file("usr/share/libdrm/amdgpu.ids").and_then(|t| amdgpu_ids_name(&t, device, revision)))
            .flatten()
            .or_else(|| (driver == "nvidia").then(|| self.nvidia_info(slot)).flatten())
            .or_else(|| {
                ["usr/share/misc/pci.ids", "usr/share/hwdata/pci.ids"]
                    .iter()
                    .find_map(|p| file(p).and_then(|t| pci_ids_name(&t, vendor, device)))
            })
            .or_else(|| vendor_name(u32::from(vendor)).map(str::to_string))
            .unwrap_or_else(|| format!("{vendor:04x}"));
        let short = short_name(&full);
        self.names.insert((vendor, device, revision), short.clone());
        short
    }
}

#[cfg(any(windows, test))]
pub const ADAPTER_RENDER: u32 = 1;
#[cfg(any(windows, test))]
pub const ADAPTER_SOFTWARE: u32 = 1 << 2;
#[cfg(any(windows, test))]
pub const ADAPTER_INDIRECT: u32 = 1 << 6;
#[cfg(any(windows, test))]
pub const ADAPTER_COMPUTE_ONLY: u32 = 1 << 11;

#[cfg(any(windows, test))]
pub fn join_luid(high: u32, low: u32) -> u64 {
    (u64::from(high) << 32) | u64::from(low)
}

#[cfg(any(windows, test))]
pub fn parse_instance(name: &str) -> Option<(u64, &str)> {
    let (_, rest) = name.split_once("luid_0x")?;
    let (high, rest) = rest.split_once("_0x")?;
    let (low, rest) = rest.split_once('_')?;
    let (_, kind) = rest.split_once("engtype_")?;
    Some((join_luid(u32::from_str_radix(high, 16).ok()?, u32::from_str_radix(low, 16).ok()?), kind))
}

#[cfg(any(windows, test))]
pub fn engine_loads<'a>(items: impl IntoIterator<Item = (&'a str, f64)>) -> HashMap<u64, u8> {
    let mut sums: HashMap<(u64, &'a str), f64> = HashMap::new();
    for (name, load) in items {
        if let Some(key) = parse_instance(name) {
            *sums.entry(key).or_insert(0.0) += load;
        }
    }
    let mut busiest: HashMap<u64, f64> = HashMap::new();
    for ((luid, _), load) in sums {
        let e = busiest.entry(luid).or_insert(0.0);
        *e = e.max(load);
    }
    busiest.into_iter().map(|(luid, load)| (luid, percent(load))).collect()
}

#[cfg(any(windows, test))]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Adapter {
    pub luid: u64,
    pub name: String,
    pub flags: Option<u32>,
    pub vendor: Option<u32>,
    pub address: Option<(u32, u32, u32)>,
}

#[cfg(any(windows, test))]
pub fn eligible(a: &Adapter) -> bool {
    let shut = ADAPTER_SOFTWARE | ADAPTER_INDIRECT | ADAPTER_COMPUTE_ONLY;
    a.flags.is_none_or(|f| f & ADAPTER_RENDER != 0 && f & shut == 0) && !a.vendor.is_some_and(is_virtual_vendor)
}

#[cfg(any(windows, test))]
pub fn adapter_key(a: &Adapter) -> String {
    match a.address {
        Some((bus, dev, fun)) => format!("{bus:02x}:{dev:02x}.{fun:x}"),
        None => format!("luid-{:x}", a.luid),
    }
}

#[cfg(any(windows, test))]
pub fn adapter_gpus(adapters: &[Adapter], loads: Option<&HashMap<u64, u8>>) -> Vec<Gpu> {
    let mut shown: Vec<&Adapter> = adapters.iter().filter(|a| eligible(a)).collect();
    shown.sort_by_key(|a| (a.address.is_none(), a.address, a.luid));
    shown.dedup_by_key(|a| a.luid);
    let mut gpus: Vec<Gpu> = shown
        .iter()
        .map(|a| {
            let full = match a.name.trim() {
                "" => a.vendor.and_then(vendor_name).unwrap_or("GPU"),
                n => n,
            };
            Gpu {
                key: adapter_key(a),
                name: short_name(full),
                percent: loads.map(|m| m.get(&a.luid).copied().unwrap_or(0)),
            }
        })
        .collect();
    number_duplicates(&mut gpus);
    gpus
}

#[cfg(windows)]
mod win {
    use super::{adapter_gpus, engine_loads, join_luid, percent_used, Adapter, Gpu, Ticks};
    use std::collections::HashMap;
    use std::mem::{size_of, zeroed};
    use windows_sys::Wdk::Graphics::Direct3D::{
        D3DKMTCloseAdapter, D3DKMTEnumAdapters2, D3DKMTQueryAdapterInfo, D3DKMT_ADAPTERADDRESS, D3DKMT_ADAPTERINFO,
        D3DKMT_ADAPTERREGISTRYINFO, D3DKMT_CLOSEADAPTER, D3DKMT_ENUMADAPTERS2, D3DKMT_QUERYADAPTERINFO,
        D3DKMT_QUERY_DEVICE_IDS, KMTQAITYPE_ADAPTERADDRESS, KMTQAITYPE_ADAPTERREGISTRYINFO, KMTQAITYPE_ADAPTERTYPE,
        KMTQAITYPE_PHYSICALADAPTERDEVICEIDS, KMTQUERYADAPTERINFOTYPE,
    };
    use windows_sys::Win32::Foundation::FILETIME;
    use windows_sys::Win32::System::Performance::{
        PdhAddEnglishCounterW, PdhCloseQuery, PdhCollectQueryData, PdhGetFormattedCounterArrayW, PdhOpenQueryW,
        PDH_CSTATUS_NEW_DATA, PDH_CSTATUS_VALID_DATA, PDH_FMT_COUNTERVALUE_ITEM_W, PDH_FMT_DOUBLE, PDH_MORE_DATA,
    };
    use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
    use windows_sys::Win32::System::Threading::GetSystemTimes;

    const NO_CAP_100: u32 = 0x8000;
    const RETRY_READS: u32 = 10;
    const ENUMERATE_EVERY: u32 = 10;
    const MAX_ADAPTERS: usize = 32;

    fn ticks(f: &FILETIME) -> u64 {
        (u64::from(f.dwHighDateTime) << 32) | u64::from(f.dwLowDateTime)
    }

    pub fn cpu_ticks() -> Option<Ticks> {
        let zero = FILETIME { dwLowDateTime: 0, dwHighDateTime: 0 };
        let (mut idle, mut kernel, mut user) = (zero, zero, zero);
        let ok = unsafe { GetSystemTimes(&mut idle, &mut kernel, &mut user) } != 0;
        ok.then(|| Ticks { idle: ticks(&idle), total: ticks(&kernel).saturating_add(ticks(&user)) })
    }

    pub fn ram() -> Option<u8> {
        let mut m: MEMORYSTATUSEX = unsafe { zeroed() };
        m.dwLength = size_of::<MEMORYSTATUSEX>() as u32;
        let ok = unsafe { GlobalMemoryStatusEx(&mut m) } != 0;
        if ok {
            percent_used(m.ullTotalPhys, m.ullAvailPhys)
        } else {
            None
        }
    }

    pub fn listed() -> Option<Vec<Gpu>> {
        adapters().map(|a| adapter_gpus(&a, None))
    }

    struct Query {
        query: isize,
        counter: isize,
        buffer: Vec<u64>,
    }

    impl Query {
        fn open() -> Option<Query> {
            let mut q = Query { query: 0, counter: 0, buffer: Vec::new() };
            let path = windows_sys::core::w!("\\GPU Engine(*)\\Utilization Percentage");
            if unsafe { PdhOpenQueryW(std::ptr::null(), 0, &mut q.query) } != 0 {
                q.query = 0;
                return None;
            }
            if unsafe { PdhAddEnglishCounterW(q.query, path, 0, &mut q.counter) } != 0 {
                return None;
            }
            q.collect().then_some(q)
        }

        fn collect(&self) -> bool {
            let status = unsafe { PdhCollectQueryData(self.query) };
            status == 0
        }

        fn loads(&mut self) -> Option<HashMap<u64, u8>> {
            if !self.collect() {
                return None;
            }
            let mut count = 0u32;
            let mut status = self.format(&mut count);
            for _ in 0..3 {
                let Err(bytes) = status else { break };
                self.buffer.resize(bytes as usize / size_of::<u64>() + 1024, 0);
                status = self.format(&mut count);
            }
            if status != Ok(true) {
                return None;
            }
            let room = self.buffer.len() * size_of::<u64>() / size_of::<PDH_FMT_COUNTERVALUE_ITEM_W>();
            let items = unsafe {
                std::slice::from_raw_parts(
                    self.buffer.as_ptr().cast::<PDH_FMT_COUNTERVALUE_ITEM_W>(),
                    (count as usize).min(room),
                )
            };
            let named: Vec<(String, f64)> = items
                .iter()
                .filter(|i| matches!(i.FmtValue.CStatus, PDH_CSTATUS_VALID_DATA | PDH_CSTATUS_NEW_DATA))
                .map(|i| (wide(i.szName), unsafe { i.FmtValue.Anonymous.doubleValue }))
                .collect();
            Some(engine_loads(named.iter().map(|(n, v)| (n.as_str(), *v))))
        }

        fn format(&mut self, count: &mut u32) -> Result<bool, u32> {
            let mut bytes = (self.buffer.len() * size_of::<u64>()) as u32;
            let items = if self.buffer.is_empty() { std::ptr::null_mut() } else { self.buffer.as_mut_ptr().cast() };
            let status = unsafe {
                PdhGetFormattedCounterArrayW(self.counter, PDH_FMT_DOUBLE | NO_CAP_100, &mut bytes, count, items)
            };
            match status {
                PDH_MORE_DATA => Err(bytes),
                s => Ok(s == 0),
            }
        }
    }

    impl Drop for Query {
        fn drop(&mut self) {
            if self.query != 0 {
                unsafe { PdhCloseQuery(self.query) };
            }
        }
    }

    fn wide(text: *const u16) -> String {
        if text.is_null() {
            return String::new();
        }
        let mut n = 0usize;
        while unsafe { *text.add(n) } != 0 {
            n += 1;
        }
        String::from_utf16_lossy(unsafe { std::slice::from_raw_parts(text, n) })
    }

    fn until_nul(text: &[u16]) -> String {
        let end = text.iter().position(|c| *c == 0).unwrap_or(text.len());
        String::from_utf16_lossy(&text[..end])
    }

    fn adapter_info<T>(handle: u32, kind: KMTQUERYADAPTERINFOTYPE, out: &mut T) -> bool {
        let mut q = D3DKMT_QUERYADAPTERINFO {
            hAdapter: handle,
            Type: kind,
            pPrivateDriverData: (out as *mut T).cast(),
            PrivateDriverDataSize: size_of::<T>() as u32,
        };
        unsafe { D3DKMTQueryAdapterInfo(&mut q) == 0 }
    }

    fn adapter(info: &D3DKMT_ADAPTERINFO) -> Adapter {
        let h = info.hAdapter;
        let mut raw = 0u32;
        let flags = adapter_info(h, KMTQAITYPE_ADAPTERTYPE, &mut raw).then_some(raw);
        let mut reg: D3DKMT_ADAPTERREGISTRYINFO = unsafe { zeroed() };
        let name = if adapter_info(h, KMTQAITYPE_ADAPTERREGISTRYINFO, &mut reg) {
            until_nul(&reg.AdapterString)
        } else {
            String::new()
        };
        let mut addr = D3DKMT_ADAPTERADDRESS { BusNumber: 0, DeviceNumber: 0, FunctionNumber: 0 };
        let address = adapter_info(h, KMTQAITYPE_ADAPTERADDRESS, &mut addr).then_some((
            addr.BusNumber,
            addr.DeviceNumber,
            addr.FunctionNumber,
        ));
        let mut ids: D3DKMT_QUERY_DEVICE_IDS = unsafe { zeroed() };
        let vendor = adapter_info(h, KMTQAITYPE_PHYSICALADAPTERDEVICEIDS, &mut ids).then_some(ids.DeviceIds.VendorID);
        unsafe { D3DKMTCloseAdapter(&D3DKMT_CLOSEADAPTER { hAdapter: h }) };
        Adapter {
            luid: join_luid(info.AdapterLuid.HighPart as u32, info.AdapterLuid.LowPart),
            name,
            flags,
            vendor,
            address,
        }
    }

    pub fn adapters() -> Option<Vec<Adapter>> {
        let mut found: [D3DKMT_ADAPTERINFO; MAX_ADAPTERS] = unsafe { zeroed() };
        let mut request = D3DKMT_ENUMADAPTERS2 { NumAdapters: MAX_ADAPTERS as u32, pAdapters: found.as_mut_ptr() };
        if unsafe { D3DKMTEnumAdapters2(&mut request) } != 0 {
            return None;
        }
        let n = (request.NumAdapters as usize).min(MAX_ADAPTERS);
        Some(found[..n].iter().map(adapter).collect())
    }

    #[derive(Default)]
    pub struct Gpus {
        query: Option<Query>,
        retry_in: u32,
        adapters: Vec<Adapter>,
        unknown: Vec<u64>,
        enumerate_in: u32,
        fresh: bool,
    }

    impl Gpus {
        pub fn pause(&mut self) {
            self.fresh = true;
        }

        pub fn read(&mut self) -> Vec<Gpu> {
            let loads = self.loads();
            let new_luid = loads.as_ref().is_some_and(|m| {
                m.keys().any(|l| !self.adapters.iter().any(|a| a.luid == *l) && !self.unknown.contains(l))
            });
            if self.enumerate_in == 0 || new_luid {
                if let Some(list) = adapters() {
                    self.adapters = list;
                }
                self.unknown = loads
                    .as_ref()
                    .map(|m| m.keys().copied().filter(|l| !self.adapters.iter().any(|a| a.luid == *l)).collect())
                    .unwrap_or_default();
                self.enumerate_in = ENUMERATE_EVERY;
            } else {
                self.enumerate_in -= 1;
            }
            adapter_gpus(&self.adapters, loads.as_ref())
        }

        fn loads(&mut self) -> Option<HashMap<u64, u8>> {
            let fresh = std::mem::replace(&mut self.fresh, false);
            let Some(q) = self.query.as_mut() else {
                if self.retry_in > 0 {
                    self.retry_in -= 1;
                } else {
                    self.query = Query::open();
                    if self.query.is_none() {
                        self.retry_in = RETRY_READS;
                    }
                }
                return None;
            };
            match q.loads() {
                Some(m) if !fresh => Some(m),
                Some(_) => None,
                None => {
                    self.query = None;
                    self.retry_in = RETRY_READS;
                    None
                }
            }
        }
    }
}

#[cfg(windows)]
pub struct Sampler {
    cpu: Option<Ticks>,
    gpus: win::Gpus,
}

#[cfg(windows)]
impl Sampler {
    pub fn new() -> Self {
        Sampler { cpu: None, gpus: win::Gpus::default() }
    }

    pub fn sample(&mut self, _now: Instant) -> Sample {
        let ticks = win::cpu_ticks();
        let cpu = self.cpu.zip(ticks).and_then(|(a, b)| cpu_percent(a, b));
        self.cpu = ticks;
        Sample { cpu, ram: win::ram(), gpus: self.gpus.read() }
    }

    pub fn list(&mut self) -> Option<Vec<Gpu>> {
        win::listed()
    }

    pub fn pause(&mut self) {
        self.cpu = None;
        self.gpus.pause();
    }
}

impl Default for Sampler {
    fn default() -> Self {
        Self::new()
    }
}

impl Source for Sampler {
    fn sample(&mut self, now: Instant) -> Sample {
        Sampler::sample(self, now)
    }

    fn pause(&mut self) {
        Sampler::pause(self)
    }
}

pub fn clamp_interval(ms: u64) -> Duration {
    Duration::from_millis(ms.clamp(INTERVAL_MIN_MS, INTERVAL_MAX_MS))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Plan {
    pub position: crate::config::SysbarPosition,
    pub interval: Duration,
}

pub fn plan(cfg: &crate::config::Config) -> Option<Plan> {
    cfg.sysbar.then(|| Plan { position: cfg.sysbar_position, interval: clamp_interval(cfg.sysbar_interval_ms) })
}

pub fn steer<F>(runner: &mut Option<Runner>, plan: Option<Plan>, start: F)
where
    F: FnOnce(Duration) -> std::io::Result<Runner>,
{
    match (plan, runner.as_mut()) {
        (None, _) => *runner = None,
        (Some(p), Some(r)) => {
            if r.interval() != p.interval {
                r.set_interval(p.interval);
            }
        }
        (Some(p), None) => match start(p.interval) {
            Ok(r) => *runner = Some(r),
            Err(e) => log::warn!("sysusage: no measuring thread: {e}"),
        },
    }
}

enum Msg {
    Visible(bool),
    Interval(Duration),
}

const IDLE: u8 = 0;
const SAMPLING: u8 = 1;
const STOPPED: u8 = 2;

pub struct Runner {
    tx: Option<Sender<Msg>>,
    thread: Option<JoinHandle<()>>,
    state: Arc<AtomicU8>,
    interval: Duration,
}

impl Runner {
    pub fn start<S, F>(source: S, interval: Duration, visible: bool, send: F) -> std::io::Result<Runner>
    where
        S: Source + 'static,
        F: Fn(Sample) + Send + 'static,
    {
        let (tx, rx) = mpsc::channel();
        let state = Arc::new(AtomicU8::new(IDLE));
        let shared = Arc::clone(&state);
        let thread = std::thread::Builder::new()
            .name("haetty-sysusage".into())
            .spawn(move || run(source, interval, visible, &rx, &shared, &send))?;
        Ok(Runner { tx: Some(tx), thread: Some(thread), state, interval })
    }

    pub fn set_visible(&self, visible: bool) {
        self.send(Msg::Visible(visible));
    }

    pub fn set_interval(&mut self, interval: Duration) {
        self.interval = interval;
        self.send(Msg::Interval(interval));
    }

    pub fn interval(&self) -> Duration {
        self.interval
    }

    fn send(&self, msg: Msg) {
        if let Some(tx) = &self.tx {
            let _ = tx.send(msg);
        }
    }
}

impl Drop for Runner {
    fn drop(&mut self) {
        drop(self.tx.take());
        let was = self.state.swap(STOPPED, Ordering::SeqCst);
        if let Some(t) = self.thread.take() {
            if was != SAMPLING {
                let _ = t.join();
            }
        }
    }
}

fn shift(state: &AtomicU8, from: u8, to: u8) -> bool {
    state.compare_exchange(from, to, Ordering::SeqCst, Ordering::SeqCst).is_ok()
}

fn run<S: Source>(
    mut source: S,
    mut interval: Duration,
    mut visible: bool,
    rx: &Receiver<Msg>,
    state: &AtomicU8,
    send: &dyn Fn(Sample),
) {
    let mut last: Option<Sample> = None;
    let mut last_at: Option<Instant> = None;
    let mut baseline = true;
    let mut next = Instant::now();
    loop {
        let msg = if visible {
            let now = Instant::now();
            if now >= next {
                if !shift(state, IDLE, SAMPLING) {
                    return;
                }
                let s = source.sample(now);
                if !shift(state, SAMPLING, IDLE) {
                    return;
                }
                if !(baseline && last.is_some()) && last.as_ref() != Some(&s) {
                    send(s.clone());
                    last = Some(s);
                }
                next = now + if baseline { interval.min(RESUME_AFTER) } else { interval };
                last_at = Some(now);
                baseline = false;
            }
            match rx.recv_timeout(next.saturating_duration_since(Instant::now())) {
                Ok(m) => m,
                Err(RecvTimeoutError::Timeout) => continue,
                Err(RecvTimeoutError::Disconnected) => return,
            }
        } else {
            match rx.recv() {
                Ok(m) => m,
                Err(_) => return,
            }
        };
        match msg {
            Msg::Visible(true) if !visible => {
                visible = true;
                baseline = true;
                next = Instant::now();
            }
            Msg::Visible(false) if visible => {
                visible = false;
                source.pause();
            }
            Msg::Interval(d) => {
                interval = d;
                if !baseline {
                    next = last_at.map_or(next, |at| at + d);
                }
            }
            Msg::Visible(_) => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::{Arc, Mutex};

    fn gpu(key: &str, name: &str, percent: Option<u8>) -> Gpu {
        Gpu { key: key.into(), name: name.into(), percent }
    }

    #[test]
    fn cpu_percent_counts_idle_against_the_total() {
        let t = |idle, total| Ticks { idle, total };
        let before = t(1000, 1700);
        assert_eq!(cpu_percent(before, t(1750, 2700)), Some(25));
        assert_eq!(cpu_percent(before, t(2000, 2700)), Some(0));
        assert_eq!(cpu_percent(before, t(1000, 2700)), Some(100));
        assert_eq!(cpu_percent(before, before), None);
        assert_eq!(cpu_percent(before, t(900, 2700)), None);
        assert_eq!(cpu_percent(before, t(1100, 1600)), None);
        assert_eq!(cpu_percent(before, t(2800, 2700)), None);
    }

    #[test]
    fn proc_stat_counts_iowait_as_idle_and_not_guest_twice() {
        let a = parse_stat_cpu("cpu  100 0 100 700 100 0 0 0 50 50\ncpu0 1 2 3 4\n").map(|t| (t.idle, t.total));
        assert_eq!(a, Some((800, 1000)));
        let b = parse_stat_cpu("cpu  313949954 54602352 149959586 1357075870 15764931 0 670158 0 0 0\n");
        assert_eq!(b.map(|t| t.idle), Some(1357075870 + 15764931));
        assert_eq!(parse_stat_cpu("cpu  1 2 3\n"), None);
        assert_eq!(parse_stat_cpu("cpu0 1 2 3 4\n"), None);
        assert_eq!(parse_stat_cpu("cpu  1 x 3 4\n"), None);
        assert_eq!(parse_stat_cpu("cpu  1 2 3 4\n").map(|t| (t.idle, t.total)), Some((4, 10)));
    }

    #[test]
    fn meminfo_uses_total_and_available() {
        let text = "MemTotal:       31705388 kB\nMemFree:         1000000 kB\nMemAvailable:   16535040 kB\n";
        assert_eq!(parse_meminfo_used(text), Some(48));
        assert_eq!(parse_meminfo_used("MemTotal: 100 kB\nMemFree: 50 kB\n"), None);
        assert_eq!(parse_meminfo_used("MemTotal: 100 MB\nMemAvailable: 50 MB\n"), None);
        assert_eq!(parse_meminfo_used("MemTotal: 0 kB\nMemAvailable: 0 kB\n"), None);
        assert_eq!(parse_meminfo_used("MemTotal: 100 kB\nMemAvailable: 200 kB\n"), Some(0));
        assert_eq!(percent_used(4, 1), Some(75));
    }

    #[test]
    fn idle_residency_gives_busy() {
        assert_eq!(busy_from_idle(5752, 5793), Some(1));
        assert_eq!(busy_from_idle(6000, 5000), Some(0));
        assert_eq!(busy_from_idle(0, 1000), Some(100));
        assert_eq!(busy_from_idle(500, 1000), Some(50));
        assert_eq!(busy_from_idle(1, 0), None);
        assert_eq!(percent(12.5), 13);
        assert_eq!(percent(141.0), 100);
        assert_eq!(percent(-1.0), 0);
        assert_eq!(percent(f64::NAN), 0);
    }

    #[test]
    fn short_names() {
        for (full, short) in [
            ("AMD Radeon 780M Graphics", "780M"),
            ("AMD Radeon(TM) 780M Graphics", "780M"),
            ("Intel(R) Arc(TM) B580 Graphics", "B580"),
            ("AMD Radeon RX 7800 XT", "7800"),
            ("Intel(R) UHD Graphics 620", "620"),
            ("Kaby Lake-R GT2 [UHD Graphics 620]", "620"),
            ("Battlemage G21 [Arc B580]", "B580"),
            ("NVIDIA GeForce RTX 4070 Ti SUPER", "4070"),
            ("NVIDIA GeForce GTX 1080 Ti", "1080"),
            ("NVIDIA GeForce RTX 3060 Laptop GPU", "3060"),
            ("NVIDIA GeForce GT 1030", "1030"),
            ("NVIDIA RTX A4000", "A4000"),
            ("Quadro P2000", "P2000"),
            ("NVIDIA TITAN RTX", "TITAN"),
            ("AD104 [GeForce RTX 4070 SUPER]", "4070"),
            ("Intel(R) Arc(TM) 140V GPU (16GB)", "140V"),
            ("Intel(R) Iris(R) Xe Graphics", "Xe"),
            ("Intel(R) Iris(R) Xe MAX Graphics", "Xe"),
            ("Intel(R) Arc(TM) Graphics", "Arc"),
            ("Intel(R) Graphics", "Intel"),
            ("AMD Radeon(TM) Graphics", "AMD"),
            ("AMD Radeon Vega 8 Graphics", "Vega8"),
            ("AMD Radeon RX Vega 64", "64"),
            ("Radeon Pro W7800", "W7800"),
            ("Matrox G200eR2", "G200e"),
            ("NVIDIA", "NV"),
            ("1a2b", "1a2b"),
            ("", "GPU"),
            ("Navi 32 [Radeon RX 7700 XT / 7800 XT]", "7700"),
        ] {
            assert_eq!(short_name(full), short, "{full}");
            assert!(short_name(full).chars().count() <= NAME_MAX);
        }
        assert_eq!(short_name("AMD Radeon RX 7800 XT"), short_name("AMD Radeon RX 7800 XT"));
    }

    #[test]
    fn duplicate_names_are_numbered_in_order() {
        let mut gpus = vec![gpu("a", "7800", None), gpu("b", "780M", None), gpu("c", "7800", Some(3))];
        number_duplicates(&mut gpus);
        let names: Vec<&str> = gpus.iter().map(|g| g.name.as_str()).collect();
        assert_eq!(names, ["7800#1", "780M", "7800#2"]);
        assert_eq!(gpus[2].key, "c");
        assert_eq!(gpus[2].percent, Some(3));
    }

    #[test]
    fn pci_ids_takes_only_an_unambiguous_bracket() {
        let text = "# comment\n8086  Intel Corporation\n\t5917  Kaby Lake-R GT2 [UHD Graphics 620]\n\t\t17aa 225d  ThinkPad\n\te20b  Battlemage G21 [Arc B580]\n1002  Advanced Micro Devices, Inc. [AMD/ATI]\n\t15bf  Phoenix1\n\t747e  Navi 32 [Radeon RX 7700 XT / 7800 XT]\n10de  NVIDIA Corporation\n\t2783  AD104 [GeForce RTX 4070 SUPER]\nC 03  Display controller\n\t00  VGA compatible controller\n";
        assert_eq!(pci_ids_name(text, 0x8086, 0x5917).as_deref(), Some("UHD Graphics 620"));
        assert_eq!(pci_ids_name(text, 0x8086, 0xe20b).as_deref(), Some("Arc B580"));
        assert_eq!(pci_ids_name(text, 0x1002, 0x15bf), None);
        assert_eq!(pci_ids_name(text, 0x1002, 0x747e), None);
        assert_eq!(pci_ids_name(text, 0x10de, 0x2783).as_deref(), Some("GeForce RTX 4070 SUPER"));
        assert_eq!(pci_ids_name(text, 0x10de, 0x5917), None);
        assert_eq!(pci_ids_name(text, 0x8086, 0x17aa), None);
        assert_eq!(pci_ids_name(text, 0x1234, 0x1111), None);
    }

    #[test]
    fn amdgpu_ids_by_device_and_revision() {
        let text = "# List of AMDGPU IDs\n#\n1.0.0\n15BF,\t00,\tAMD Radeon 780M Graphics\n15BF,\tC1,\tAMD Radeon 780M Graphics\n15BF,\tC5,\tAMD Radeon 740M Graphics\n747E,\tC8,\tAMD Radeon RX 7800 XT\n";
        assert_eq!(amdgpu_ids_name(text, 0x15bf, 0xc1).as_deref(), Some("AMD Radeon 780M Graphics"));
        assert_eq!(amdgpu_ids_name(text, 0x15bf, 0xc5).as_deref(), Some("AMD Radeon 740M Graphics"));
        assert_eq!(amdgpu_ids_name(text, 0x747e, 0xc8).as_deref(), Some("AMD Radeon RX 7800 XT"));
        assert_eq!(amdgpu_ids_name(text, 0x747e, 0xc0), None);
        assert_eq!(
            nvidia_model("Model: \t\t NVIDIA GeForce RTX 4070\nIRQ: 1\n").as_deref(),
            Some("NVIDIA GeForce RTX 4070")
        );
        assert_eq!(nvidia_model("IRQ: 1\n"), None);
    }

    #[test]
    fn card_nodes_virtual_drivers_and_vendors() {
        assert!(is_card_node("card0") && is_card_node("card12"));
        assert!(!is_card_node("card1-DP-1") && !is_card_node("renderD128") && !is_card_node("version"));
        assert!(!is_card_node("card") && !is_card_node("controlD64"));
        assert!(is_virtual_driver("virtio_gpu") && is_virtual_driver("simpledrm") && is_virtual_driver("qxl"));
        assert!(!is_virtual_driver("amdgpu") && !is_virtual_driver("i915") && !is_virtual_driver("nouveau"));
        assert!(is_virtual_vendor(0x1af4) && is_virtual_vendor(0x1b36) && is_virtual_vendor(0x1414));
        assert!(!is_virtual_vendor(0x1002) && !is_virtual_vendor(0x8086) && !is_virtual_vendor(0x10de));
        assert_eq!(vendor_name(0x10de), Some("NVIDIA"));
        assert_eq!(vendor_name(0x1), None);
        assert_eq!(pci_id("8086:5917"), Some((0x8086, 0x5917)));
        assert_eq!(hex16("0x07\n"), Some(7));
        assert_eq!(uevent_field("DRIVER=i915\nPCI_SLOT_NAME=0000:00:02.0\n", "PCI_SLOT_NAME"), Some("0000:00:02.0"));
        assert_eq!(uevent_field("DRIVER=\n", "DRIVER"), None);
    }

    #[test]
    fn interval_is_clamped() {
        assert_eq!(clamp_interval(50), Duration::from_millis(INTERVAL_MIN_MS));
        assert_eq!(clamp_interval(1000), Duration::from_millis(1000));
        assert_eq!(clamp_interval(100_000), Duration::from_millis(INTERVAL_MAX_MS));
    }

    struct Fake {
        reads: Arc<AtomicUsize>,
        pauses: Arc<AtomicUsize>,
        change_at: usize,
        _token: Arc<()>,
    }

    impl Source for Fake {
        fn sample(&mut self, _now: Instant) -> Sample {
            let n = self.reads.fetch_add(1, Ordering::SeqCst);
            Sample { cpu: Some(u8::from(n >= self.change_at)), ram: Some(5), gpus: vec![gpu("k", "620", Some(1))] }
        }

        fn pause(&mut self) {
            self.pauses.fetch_add(1, Ordering::SeqCst);
        }
    }

    struct Rig {
        reads: Arc<AtomicUsize>,
        pauses: Arc<AtomicUsize>,
        sent: Arc<Mutex<Vec<Sample>>>,
        token: Arc<()>,
        runner: Runner,
    }

    fn rig(interval: Duration, visible: bool, change_at: usize) -> Rig {
        let (reads, pauses, token) = (Arc::default(), Arc::default(), Arc::new(()));
        let sent: Arc<Mutex<Vec<Sample>>> = Arc::default();
        let fake =
            Fake { reads: Arc::clone(&reads), pauses: Arc::clone(&pauses), change_at, _token: Arc::clone(&token) };
        let into = Arc::clone(&sent);
        let runner = Runner::start(fake, interval, visible, move |s| into.lock().expect("sent list").push(s))
            .expect("the sampling thread starts");
        Rig { reads, pauses, sent, token, runner }
    }

    fn count(n: &AtomicUsize) -> usize {
        n.load(Ordering::SeqCst)
    }

    const LIMIT: Duration = Duration::from_secs(20);

    #[test]
    fn hidden_runner_reads_nothing_and_pauses() {
        let r = rig(Duration::from_millis(1), false, usize::MAX);
        std::thread::sleep(Duration::from_millis(100));
        assert_eq!(count(&r.reads), 0, "hidden from the start: no read at all");
        assert!(r.sent.lock().expect("sent list").is_empty());
        r.runner.set_visible(true);
        haetty_testkit::wait_until("reads while visible", LIMIT, || count(&r.reads) >= 3);
        r.runner.set_visible(false);
        haetty_testkit::wait_until("the pause", LIMIT, || count(&r.pauses) == 1);
        let at = count(&r.reads);
        std::thread::sleep(Duration::from_millis(100));
        assert_eq!(count(&r.reads), at, "hidden again: no more reads");
        r.runner.set_visible(false);
        r.runner.set_visible(true);
        haetty_testkit::wait_until("reads after showing again", LIMIT, || count(&r.reads) > at);
        assert_eq!(count(&r.pauses), 1);
    }

    #[test]
    fn unchanged_samples_are_not_sent() {
        let r = rig(Duration::from_millis(1), true, 10);
        haetty_testkit::wait_until("two sent samples", LIMIT, || r.sent.lock().expect("sent list").len() >= 2);
        assert!(count(&r.reads) >= 10);
        let sent = r.sent.lock().expect("sent list").clone();
        assert_eq!(sent.len(), 2, "ten equal samples and then a changed one: {sent:?}");
        assert_eq!((sent[0].cpu, sent[1].cpu), (Some(0), Some(1)));
        assert_eq!(sent[1].gpus[0].name, "620");
    }

    #[test]
    fn interval_changes_while_running() {
        let mut r = rig(Duration::from_secs(3600), true, usize::MAX);
        haetty_testkit::wait_until("the first two reads", LIMIT, || count(&r.reads) >= 2);
        std::thread::sleep(Duration::from_millis(100));
        assert_eq!(count(&r.reads), 2, "an hour's interval: no third read yet");
        r.runner.set_interval(Duration::from_millis(1));
        haetty_testkit::wait_until("reads at the new interval", LIMIT, || count(&r.reads) >= 6);
    }

    #[test]
    fn dropping_a_waiting_runner_joins_its_thread() {
        let r = rig(Duration::from_secs(3600), true, usize::MAX);
        haetty_testkit::wait_until("the first two reads", LIMIT, || count(&r.reads) >= 2);
        std::thread::sleep(Duration::from_millis(20));
        let Rig { token, runner, sent, .. } = r;
        drop(runner);
        assert_eq!(Arc::strong_count(&token), 1, "the thread has ended and dropped its source");
        assert_eq!(Arc::strong_count(&sent), 1, "and its send closure");
    }

    struct Slow {
        entered: Arc<AtomicUsize>,
        _token: Arc<()>,
    }

    const SLOW: Duration = Duration::from_millis(800);

    impl Source for Slow {
        fn sample(&mut self, _now: Instant) -> Sample {
            self.entered.fetch_add(1, Ordering::SeqCst);
            std::thread::sleep(SLOW);
            Sample { cpu: Some(1), ram: Some(2), gpus: vec![gpu("k", "780M", Some(3))] }
        }

        fn pause(&mut self) {}
    }

    #[test]
    fn stopping_never_waits_for_a_slow_sample() {
        let on = Some(Plan { position: crate::config::SysbarPosition::Right, interval: Duration::from_secs(1) });
        let (entered, token) = (Arc::new(AtomicUsize::new(0)), Arc::new(()));
        let sent: Arc<Mutex<Vec<Sample>>> = Arc::default();
        let start = |interval| {
            let into = Arc::clone(&sent);
            let slow = Slow { entered: Arc::clone(&entered), _token: Arc::clone(&token) };
            Runner::start(slow, interval, true, move |s| into.lock().expect("sent list").push(s))
        };
        let mut runner = None;
        steer(&mut runner, on, start);
        haetty_testkit::wait_until("inside the first sample", LIMIT, || count(&entered) == 1);
        let t = Instant::now();
        steer(&mut runner, None, |_| Err(std::io::Error::other("off")));
        let off = t.elapsed();
        assert!(runner.is_none());
        assert!(off < Duration::from_millis(100), "sysbar = off waited {off:?} for a sample of {SLOW:?}");
        haetty_testkit::wait_until("the slow sample ends on its own", LIMIT, || Arc::strong_count(&token) == 1);
        assert!(sent.lock().expect("sent list").is_empty(), "a sample that ends after the stop is never sent");
        assert_eq!(count(&entered), 1, "and the thread reads no more");
        let into = Arc::clone(&sent);
        let slow = Slow { entered: Arc::clone(&entered), _token: Arc::clone(&token) };
        let r = Runner::start(slow, Duration::from_secs(1), true, move |s| into.lock().expect("sent list").push(s))
            .expect("the sampling thread starts");
        haetty_testkit::wait_until("inside a sample again", LIMIT, || count(&entered) == 2);
        let t = Instant::now();
        drop(r);
        let closed = t.elapsed();
        assert!(closed < Duration::from_millis(100), "closing the window waited {closed:?}");
        haetty_testkit::wait_until("that sample ends on its own too", LIMIT, || Arc::strong_count(&token) == 1);
        assert!(sent.lock().expect("sent list").is_empty());
    }

    #[test]
    fn the_plan_follows_the_settings() {
        use crate::config::{Config, SysbarPosition};
        let mut c = Config::default();
        assert_eq!(plan(&c), Some(Plan { position: SysbarPosition::Right, interval: Duration::from_millis(1000) }));
        c.set("sysbar-position", "left").unwrap();
        c.set("sysbar-interval", "200").unwrap();
        assert_eq!(plan(&c), Some(Plan { position: SysbarPosition::Left, interval: Duration::from_millis(200) }));
        c.sysbar_interval_ms = 5;
        assert_eq!(plan(&c).map(|p| p.interval), Some(Duration::from_millis(INTERVAL_MIN_MS)));
        c.set("sysbar", "off").unwrap();
        assert_eq!(plan(&c), None);
    }

    #[test]
    fn steer_starts_retimes_and_stops_the_runner() {
        let on =
            |ms| Some(Plan { position: crate::config::SysbarPosition::Right, interval: Duration::from_millis(ms) });
        let (reads, token) = (Arc::new(AtomicUsize::new(0)), Arc::new(()));
        let mut runner = None;
        let mut starts = 0;
        let mut start = |interval| {
            starts += 1;
            let fake = Fake {
                reads: Arc::clone(&reads),
                pauses: Arc::default(),
                change_at: usize::MAX,
                _token: Arc::clone(&token),
            };
            Runner::start(fake, interval, true, |_| {})
        };
        steer(&mut runner, None, &mut start);
        assert!(runner.is_none() && Arc::strong_count(&token) == 1, "off: no thread");
        steer(&mut runner, on(3_600_000), &mut start);
        haetty_testkit::wait_until("the first reads", LIMIT, || count(&reads) >= 2);
        steer(&mut runner, on(3_600_000), &mut start);
        steer(&mut runner, on(1), &mut start);
        assert_eq!(runner.as_ref().map(Runner::interval), Some(Duration::from_millis(1)));
        haetty_testkit::wait_until("reads at the new interval", LIMIT, || count(&reads) >= 6);
        steer(&mut runner, None, &mut start);
        assert!(runner.is_none());
        haetty_testkit::wait_until("turned off: the thread ends and drops its source", LIMIT, || {
            Arc::strong_count(&token) == 1
        });
        let at = count(&reads);
        std::thread::sleep(Duration::from_millis(50));
        assert_eq!(count(&reads), at, "off: no reads");
        drop(start);
        assert_eq!(starts, 1, "one thread for the whole time it was on");
    }

    #[cfg(not(windows))]
    mod tree {
        use super::super::*;
        use std::path::Path;
        use std::time::{Duration, Instant};

        fn put(root: &Path, rel: &str, text: &str) {
            let p = root.join(rel);
            if let Some(dir) = p.parent() {
                std::fs::create_dir_all(dir).expect("fake tree dir");
            }
            std::fs::write(p, text).expect("fake tree file");
        }

        fn dir(root: &Path, rel: &str) {
            std::fs::create_dir_all(root.join(rel)).expect("fake tree dir");
        }

        fn card(root: &Path, node: &str, slot: Option<&str>, driver: &str, id: &str, render: bool) {
            let dev = format!("sys/class/drm/{node}/device");
            let mut uevent = format!("DRIVER={driver}\nPCI_ID={id}\n");
            if let Some(s) = slot {
                uevent.push_str(&format!("PCI_SLOT_NAME={s}\n"));
            }
            put(root, &format!("{dev}/uevent"), &uevent);
            put(root, &format!("{dev}/power/runtime_status"), "active\n");
            dir(root, &format!("{dev}/drm/{node}"));
            if render {
                dir(root, &format!("{dev}/drm/renderD12{}", &node[4..]));
            }
        }

        fn base(name: &str) -> std::path::PathBuf {
            let root = haetty_testkit::run_dir(name);
            put(&root, "proc/stat", "cpu  100 0 100 700 100 0 0 0 0 0\n");
            put(&root, "proc/meminfo", "MemTotal: 1000 kB\nMemAvailable: 520 kB\n");
            put(&root, "sys/class/drm/version", "drm 1.1.0\n");
            put(
                &root,
                "usr/share/misc/pci.ids",
                "8086  Intel Corporation\n\t5917  Kaby Lake-R GT2 [UHD Graphics 620]\n\te20b  Battlemage G21 [Arc B580]\n1002  Advanced Micro Devices, Inc. [AMD/ATI]\n\t747e  Navi 32 [Radeon RX 7700 XT / 7800 XT]\n10de  NVIDIA Corporation\n\t2783  AD104 [GeForce RTX 4070 SUPER]\n",
            );
            put(
                &root,
                "usr/share/libdrm/amdgpu.ids",
                "1.0.0\n747E,\tC8,\tAMD Radeon RX 7800 XT\n15BF,\tC1,\tAMD Radeon 780M Graphics\n",
            );
            root
        }

        fn amd(root: &Path, node: &str, slot: &str, device: &str, rev: &str, busy: &str) {
            card(root, node, Some(slot), "amdgpu", &format!("1002:{device}"), true);
            put(root, &format!("sys/class/drm/{node}/device/revision"), &format!("0x{rev}\n"));
            put(root, &format!("sys/class/drm/{node}/device/gpu_busy_percent"), &format!("{busy}\n"));
        }

        fn intel(root: &Path, rc6: u64) {
            card(root, "card1", Some("0000:00:02.0"), "i915", "8086:5917", true);
            put(root, "sys/class/drm/card1/gt/gt0/rc6_residency_ms", &format!("{rc6}\n"));
            put(root, "sys/class/drm/card1/power/rc6_residency_ms", &format!("{rc6}\n"));
            put(root, "sys/class/drm/card1/power/rc6_enable", "1\n");
        }

        fn short(s: &Sample) -> Vec<(String, String, Option<u8>)> {
            s.gpus.iter().map(|g| (g.key.clone(), g.name.clone(), g.percent)).collect()
        }

        fn row(key: &str, name: &str, percent: Option<u8>) -> (String, String, Option<u8>) {
            (key.into(), name.into(), percent)
        }

        #[test]
        fn the_list_names_every_card_without_a_value() {
            let root = base("sysusage-list");
            amd(&root, "card0", "0000:03:00.0", "747e", "c8", "37");
            intel(&root, 1000);
            let mut s = Sampler::with_root(root.clone());
            let listed: Vec<_> = s
                .list()
                .expect("Linux always lists")
                .iter()
                .map(|g| (g.key.clone(), g.name.clone(), g.percent))
                .collect();
            assert_eq!(listed, [row("0000:00:02.0", "620", None), row("0000:03:00.0", "7800", None)]);
            let first = s.sample(Instant::now());
            assert_eq!((first.cpu, first.ram), (None, Some(48)), "the list read no CPU baseline");
            let keys =
                |v: &[(String, String, Option<u8>)]| v.iter().map(|r| (r.0.clone(), r.1.clone())).collect::<Vec<_>>();
            assert_eq!(keys(&short(&first)), keys(&listed), "the first sample has the listed cards, in order");
            assert_eq!(short(&first)[1].2, Some(37));
            haetty_testkit::remove_dir_all(&root);
        }

        #[test]
        fn cpu_and_ram_from_proc() {
            let root = base("sysusage-proc");
            let mut s = Sampler::with_root(root.clone());
            let t = Instant::now();
            let first = s.sample(t);
            assert_eq!((first.cpu, first.ram), (None, Some(48)));
            put(&root, "proc/stat", "cpu  300 0 300 1300 100 0 0 0 0 0\n");
            assert_eq!(s.sample(t + Duration::from_secs(1)).cpu, Some(40));
            s.pause();
            assert_eq!(s.sample(t + Duration::from_secs(2)).cpu, None, "the first sample after a pause");
            std::fs::remove_file(root.join("proc/meminfo")).expect("remove meminfo");
            assert_eq!(s.sample(t + Duration::from_secs(3)).ram, None);
            haetty_testkit::remove_dir_all(&root);
        }

        #[test]
        fn amdgpu_reads_busy_percent_and_skips_a_sleeping_card() {
            let root = base("sysusage-amd");
            amd(&root, "card0", "0000:03:00.0", "747e", "c8", "37");
            let mut s = Sampler::with_root(root.clone());
            let t = Instant::now();
            assert_eq!(short(&s.sample(t)), [row("0000:03:00.0", "7800", Some(37))]);
            put(&root, "sys/class/drm/card0/device/power/runtime_status", "suspended\n");
            std::fs::remove_file(root.join("sys/class/drm/card0/device/gpu_busy_percent")).expect("remove busy");
            assert_eq!(short(&s.sample(t)), [row("0000:03:00.0", "7800", Some(0))], "suspended: 0 without reading");
            haetty_testkit::remove_dir_all(&root);
        }

        #[test]
        fn i915_busy_from_rc6_deltas() {
            let root = base("sysusage-i915");
            intel(&root, 1000);
            let mut s = Sampler::with_root(root.clone());
            let t = Instant::now();
            assert_eq!(short(&s.sample(t)), [row("0000:00:02.0", "620", None)], "the first sample has no delta");
            intel(&root, 1993);
            assert_eq!(short(&s.sample(t + Duration::from_millis(1000)))[0].2, Some(1));
            intel(&root, 2493);
            assert_eq!(short(&s.sample(t + Duration::from_millis(2000)))[0].2, Some(50));
            s.pause();
            assert_eq!(short(&s.sample(t + Duration::from_millis(3000)))[0].2, None, "after a pause");
            put(&root, "sys/class/drm/card1/power/rc6_enable", "0\n");
            assert_eq!(short(&s.sample(t + Duration::from_millis(4000)))[0].2, None, "rc6 off");
            haetty_testkit::remove_dir_all(&root);
        }

        #[test]
        fn xe_takes_the_busiest_gt() {
            let root = base("sysusage-xe");
            card(&root, "card0", Some("0000:03:00.0"), "xe", "8086:e20b", true);
            let gt = |n: u32, ms: u64| {
                put(
                    &root,
                    &format!("sys/class/drm/card0/device/tile0/gt{n}/gtidle/idle_residency_ms"),
                    &format!("{ms}\n"),
                )
            };
            gt(0, 0);
            gt(1, 0);
            let mut s = Sampler::with_root(root.clone());
            let t = Instant::now();
            assert_eq!(short(&s.sample(t)), [row("0000:03:00.0", "B580", None)]);
            gt(0, 900);
            gt(1, 500);
            assert_eq!(short(&s.sample(t + Duration::from_millis(1000)))[0].2, Some(50));
            haetty_testkit::remove_dir_all(&root);
        }

        #[test]
        fn unreadable_and_virtual_adapters() {
            let root = base("sysusage-virtual");
            card(&root, "card0", Some("0000:01:00.0"), "nouveau", "10de:2783", true);
            card(&root, "card2", None, "virtio_gpu", "1af4:1050", true);
            card(&root, "card3", None, "simpledrm", "0000:0000", true);
            card(&root, "card4", Some("0000:00:04.0"), "qxl", "1b36:0100", true);
            card(&root, "card5", Some("0000:05:00.0"), "ast", "1a03:2000", false);
            card(&root, "card6", Some("0000:06:00.0"), "virtio-gpu", "8086:1111", true);
            card(&root, "card7", None, "vkms", "0000:0000", true);
            put(&root, "sys/class/drm/card0-DP-1/status", "connected\n");
            dir(&root, "sys/class/drm/renderD128");
            let mut s = Sampler::with_root(root.clone());
            assert_eq!(short(&s.sample(Instant::now())), [row("0000:01:00.0", "4070", None)]);
            haetty_testkit::remove_dir_all(&root);
        }

        #[test]
        fn cards_come_and_go_between_samples() {
            let root = base("sysusage-hotplug");
            intel(&root, 1000);
            let mut s = Sampler::with_root(root.clone());
            let t = Instant::now();
            assert_eq!(s.sample(t).gpus.len(), 1);
            intel(&root, 1500);
            amd(&root, "card0", "0000:03:00.0", "747e", "c8", "12");
            let both = s.sample(t + Duration::from_millis(1000));
            assert_eq!(
                short(&both),
                [row("0000:00:02.0", "620", Some(50)), row("0000:03:00.0", "7800", Some(12))],
                "the new card in slot order; the old card keeps its baseline"
            );
            std::fs::remove_dir_all(root.join("sys/class/drm/card0/device")).expect("unplug mid-read");
            let mid = s.sample(t + Duration::from_millis(2000));
            assert_eq!(short(&mid)[1], row("0000:03:00.0", "7800", None), "listed, unreadable");
            let after = s.sample(t + Duration::from_millis(3000));
            assert_eq!(short(&after).len(), 1, "gone at the next sample");
            std::fs::remove_dir_all(root.join("sys/class/drm/card0")).expect("remove node");
            amd(&root, "card2", "0000:0a:00.0", "747e", "c8", "4");
            let back = s.sample(t + Duration::from_millis(4000));
            assert_eq!(short(&back)[1], row("0000:0a:00.0", "7800", Some(4)));
            std::fs::remove_dir_all(root.join("sys/class/drm/card2")).expect("remove node");
            assert_eq!(s.sample(t + Duration::from_millis(5000)).gpus.len(), 1);
            haetty_testkit::remove_dir_all(&root);
        }

        #[test]
        fn two_cards_of_one_model_are_numbered() {
            let root = base("sysusage-twins");
            amd(&root, "card2", "0000:0a:00.0", "747e", "c8", "3");
            amd(&root, "card1", "0000:03:00.0", "747e", "c8", "9");
            amd(&root, "card0", "0000:7a:00.0", "15bf", "c1", "1");
            let mut s = Sampler::with_root(root.clone());
            assert_eq!(
                short(&s.sample(Instant::now())),
                [
                    row("0000:03:00.0", "7800#1", Some(9)),
                    row("0000:0a:00.0", "7800#2", Some(3)),
                    row("0000:7a:00.0", "780M", Some(1)),
                ]
            );
            haetty_testkit::remove_dir_all(&root);
        }

        #[test]
        fn nvidia_cards_without_a_drm_node_are_listed_from_proc() {
            let root = base("sysusage-nvproc");
            intel(&root, 1000);
            put(
                &root,
                "proc/driver/nvidia/gpus/0000:01:00.0/information",
                "Model: \t\t NVIDIA GeForce RTX 4070 SUPER\n",
            );
            put(&root, "sys/bus/pci/devices/0000:01:00.0/device", "0x2783\n");
            put(&root, "sys/bus/pci/devices/0000:01:00.0/power/runtime_status", "active\n");
            let mut s = Sampler::with_root(root.clone());
            let t = Instant::now();
            assert_eq!(
                short(&s.sample(t)),
                [row("0000:00:02.0", "620", None), row("0000:01:00.0", "4070", None)],
                "no nvidia_drm: listed from /proc, unreadable"
            );
            put(&root, "proc/driver/nvidia/gpus/0000:02:00.0/information", "Model: \t\t NVIDIA RTX A4000\n");
            let more = s.sample(t + Duration::from_millis(1000));
            assert_eq!(
                short(&more)[2],
                row("0000:02:00.0", "A4000", None),
                "added later; no sysfs device: the /proc model"
            );
            put(&root, "sys/bus/pci/devices/0000:01:00.0/power/runtime_status", "suspended\n");
            assert_eq!(short(&s.sample(t + Duration::from_millis(2000)))[1].2, Some(0), "suspended is 0");
            card(&root, "card0", Some("0000:01:00.0"), "nvidia", "10de:2783", true);
            card(&root, "card2", Some("0000:02:00.0"), "nvidia", "10de:24b0", false);
            let with_drm = s.sample(t + Duration::from_millis(3000));
            assert_eq!(
                short(&with_drm).iter().map(|r| r.0.as_str()).collect::<Vec<_>>(),
                ["0000:00:02.0", "0000:01:00.0", "0000:02:00.0"],
                "nvidia_drm loaded: one cell per card, also when its DRM node has no renderD"
            );
            std::fs::remove_dir_all(root.join("proc/driver/nvidia/gpus/0000:02:00.0")).expect("remove gpu");
            std::fs::remove_dir_all(root.join("sys/class/drm/card2")).expect("remove node");
            assert_eq!(s.sample(t + Duration::from_millis(4000)).gpus.len(), 2, "gone at the next sample");
            haetty_testkit::remove_dir_all(&root);
        }

        #[test]
        fn no_drm_folder_means_no_cards() {
            let root = base("sysusage-nodrm");
            std::fs::remove_dir_all(root.join("sys")).expect("remove sys");
            let s = Sampler::with_root(root.clone()).sample(Instant::now());
            assert!(s.gpus.is_empty() && s.ram == Some(48));
            haetty_testkit::remove_dir_all(&root);
        }
    }

    #[test]
    fn windows_instance_names_give_luid_and_engine_type() {
        let name = "pid_10860_luid_0x00000001_0x000140D2_phys_0_eng_2_engtype_Compute 0";
        assert_eq!(parse_instance(name), Some((0x1_0001_40D2, "Compute 0")));
        assert_eq!(parse_instance("_Total"), None);
        assert_eq!(parse_instance("pid_1_luid_0xZZ_0x1_phys_0_eng_0_engtype_3D"), None);
        assert_eq!(join_luid(1, 2), (1 << 32) | 2);
    }

    #[test]
    fn windows_loads_sum_per_engine_type_then_take_the_busiest_type_per_card() {
        let loads = engine_loads([
            ("pid_1_luid_0x00000000_0x0000000A_phys_0_eng_0_engtype_3D", 20.0),
            ("pid_2_luid_0x00000000_0x0000000A_phys_0_eng_0_engtype_3D", 15.0),
            ("pid_1_luid_0x00000000_0x0000000A_phys_0_eng_1_engtype_Copy", 30.0),
            ("pid_1_luid_0x00000000_0x0000000B_phys_0_eng_0_engtype_3D", 8.0),
            ("pid_1_luid_0x00000000_0x0000000C_phys_0_eng_0_engtype_3D", 99.0),
            ("pid_1_luid_0x00000000_0x0000000C_phys_0_eng_0_engtype_3D", 99.0),
            ("_Total", 50.0),
        ]);
        assert_eq!((loads.get(&10), loads.get(&11), loads.get(&12)), (Some(&35), Some(&8), Some(&100)));
        assert_eq!(loads.len(), 3);
    }

    fn adapter(luid: u64, name: &str, flags: Option<u32>, vendor: Option<u32>, bus: Option<u32>) -> Adapter {
        Adapter { luid, name: name.into(), flags, vendor, address: bus.map(|b| (b, 0, 0)) }
    }

    #[test]
    fn windows_adapters_are_filtered_ordered_and_named() {
        let render = Some(ADAPTER_RENDER | 2);
        let list = [
            adapter(5, "AMD Radeon RX 7800 XT", render, Some(0x1002), Some(0x0a)),
            adapter(6, "Microsoft Basic Render Driver", Some(ADAPTER_RENDER | ADAPTER_SOFTWARE), Some(0x1414), None),
            adapter(7, "Intel(R) Arc(TM) B580 Graphics", render, Some(0x8086), Some(0x03)),
            adapter(8, "Remote Display Adapter", Some(ADAPTER_RENDER | ADAPTER_INDIRECT), None, None),
            adapter(9, "Microsoft Hyper-V Video", render, Some(0x1414), Some(0)),
            adapter(10, "Intel(R) AI Boost", Some(ADAPTER_RENDER | ADAPTER_COMPUTE_ONLY), Some(0x8086), Some(0)),
            adapter(11, "Microsoft Basic Display Adapter", Some(2), Some(0x1002), Some(0x7c)),
            adapter(12, "AMD Radeon 780M Graphics", None, None, Some(0x7c)),
            adapter(13, "", render, Some(0x10de), None),
            adapter(14, "AMD Radeon RX 7800 XT", render, Some(0x1002), Some(0x0b)),
            adapter(14, "AMD Radeon RX 7800 XT", render, Some(0x1002), Some(0x0b)),
        ];
        let loads: HashMap<u64, u8> = [(5, 40), (7, 3), (12, 77), (6, 90)].into_iter().collect();
        let rows: Vec<(String, String, Option<u8>)> =
            adapter_gpus(&list, Some(&loads)).into_iter().map(|g| (g.key, g.name, g.percent)).collect();
        let row = |k: &str, n: &str, p: u8| (k.to_string(), n.to_string(), Some(p));
        assert_eq!(
            rows,
            [
                row("03:00.0", "B580", 3),
                row("0a:00.0", "7800#1", 40),
                row("0b:00.0", "7800#2", 0),
                row("7c:00.0", "780M", 77),
                row("luid-d", "NV", 0),
            ]
        );
        assert!(adapter_gpus(&list, None).iter().all(|g| g.percent.is_none()), "no PDH reading: every card --");
        assert!(adapter_gpus(&[], Some(&loads)).is_empty());
    }

    #[test]
    fn this_machine_gives_a_sample() {
        let mut s = Sampler::new();
        let begin = Instant::now();
        let first = s.sample(begin);
        let first_took = begin.elapsed();
        std::thread::sleep(Duration::from_millis(300));
        let begin = Instant::now();
        let second = s.sample(begin);
        println!("sysusage live: first {first:?} in {first_took:?}");
        println!("sysusage live: second {second:?} in {:?}", begin.elapsed());
        assert!(second.ram.is_some() && second.cpu.is_some());
        assert!(second.gpus.iter().all(|g| !g.key.is_empty() && !g.name.is_empty()));
    }

    struct Counted {
        inner: Sampler,
        reads: Arc<AtomicUsize>,
    }

    impl Source for Counted {
        fn sample(&mut self, now: Instant) -> Sample {
            self.reads.fetch_add(1, Ordering::SeqCst);
            self.inner.sample(now)
        }

        fn pause(&mut self) {
            self.inner.pause();
        }
    }

    #[cfg(not(windows))]
    fn process_cpu() -> Duration {
        let mut u: libc::rusage = unsafe { std::mem::zeroed() };
        let ok = unsafe { libc::getrusage(libc::RUSAGE_SELF, &mut u) } == 0;
        assert!(ok, "getrusage");
        let tv = |t: libc::timeval| Duration::from_secs(t.tv_sec as u64) + Duration::from_micros(t.tv_usec as u64);
        tv(u.ru_utime) + tv(u.ru_stime)
    }

    #[cfg(windows)]
    fn process_cpu() -> Duration {
        use windows_sys::Win32::Foundation::FILETIME;
        use windows_sys::Win32::System::Threading::{GetCurrentProcess, GetProcessTimes};
        let zero = FILETIME { dwLowDateTime: 0, dwHighDateTime: 0 };
        let (mut made, mut ended, mut kernel, mut user) = (zero, zero, zero, zero);
        let ok = unsafe { GetProcessTimes(GetCurrentProcess(), &mut made, &mut ended, &mut kernel, &mut user) } != 0;
        assert!(ok, "GetProcessTimes");
        let units = |t: FILETIME| (u64::from(t.dwHighDateTime) << 32) | u64::from(t.dwLowDateTime);
        Duration::from_nanos((units(kernel) + units(user)) * 100)
    }

    #[cfg(windows)]
    #[test]
    #[ignore]
    fn windows_live() {
        let begin = Instant::now();
        let list = win::adapters().expect("the adapter list");
        println!("adapter list in {:?}", begin.elapsed());
        for a in list {
            println!("adapter {a:x?} eligible {}", eligible(&a));
        }
        let mut s = Sampler::new();
        for _ in 0..40 {
            let begin = Instant::now();
            let sample = s.sample(begin);
            let took = begin.elapsed();
            let at = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).expect("a clock after 1970");
            println!("live {} {took:?} {sample:?}", at.as_millis());
            std::thread::sleep(Duration::from_secs(1));
        }
    }

    #[test]
    #[ignore]
    fn cost() {
        for ms in [1000u64, 200] {
            let reads = Arc::new(AtomicUsize::new(0));
            let source = Counted { inner: Sampler::new(), reads: Arc::clone(&reads) };
            let wall = Duration::from_secs(30);
            let before = process_cpu();
            let runner =
                Runner::start(source, Duration::from_millis(ms), true, |_| {}).expect("the sampling thread starts");
            std::thread::sleep(wall);
            drop(runner);
            let used = process_cpu().saturating_sub(before);
            let n = count(&reads).max(1);
            println!(
                "sysusage cost at {ms} ms: {n} samples in {} s, {:.3} ms CPU in all, {:.3} ms per sample, {:.4} % of one core",
                wall.as_secs(),
                used.as_secs_f64() * 1000.0,
                used.as_secs_f64() * 1000.0 / n as f64,
                used.as_secs_f64() * 100.0 / wall.as_secs_f64()
            );
        }
    }
}
