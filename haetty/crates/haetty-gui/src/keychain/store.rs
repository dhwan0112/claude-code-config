use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use ring::rand::{SecureRandom, SystemRandom};
use ring::{aead, hkdf, hmac};
use zeroize::Zeroizing;

use super::auth::{AuthError, Authenticator, Cancel};
use super::Secret;

const HEADER_1: &str = "haetty-keychain 1";
const HEADER: &str = "haetty-keychain 2";
const WRAP_HEAD: &str = "haetty-keychain 1";
const BOUND: &str = "bound";
const OPEN: &str = "open";
const KEY_ROOM: usize = 256;
const KEY_KINDS: [&str; 4] = ["ssh-ed25519", "ecdsa-sha2-nistp256", "ecdsa-sha2-nistp384", "ecdsa-sha2-nistp521"];
const KEK_INFO: &[u8] = b"haetty keychain kek v1";
const ITEM_INFO: &[u8] = b"haetty keychain item v1";
const MAC_INFO: &[u8] = b"haetty keychain mac v1";
const MAX_FILE: u64 = 1 << 20;
const MAX_CRED: usize = 1024;
const MAX_TARGET: usize = 512;
const PAD: usize = 64;
const NONCE_LEN: usize = 12;
const TAG_LEN: usize = 16;
const KEY_LEN: usize = 32;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    Sudo,
    SshLogin,
    Passphrase,
}

impl Kind {
    pub fn word(self) -> &'static str {
        match self {
            Kind::Sudo => "sudo",
            Kind::SshLogin => "ssh",
            Kind::Passphrase => "passphrase",
        }
    }

    pub fn from_word(word: &str) -> Option<Kind> {
        match word {
            "sudo" => Some(Kind::Sudo),
            "ssh" => Some(Kind::SshLogin),
            "passphrase" => Some(Kind::Passphrase),
            _ => None,
        }
    }
}

#[derive(Clone, PartialEq, Eq, Hash)]
pub struct Label {
    kind: Kind,
    target: String,
}

impl std::fmt::Debug for Label {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Label").field("kind", &self.kind).finish_non_exhaustive()
    }
}

impl std::fmt::Display for Label {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} {}", self.kind.word(), self.target)
    }
}

impl Label {
    pub fn new(kind: Kind, target: &str) -> Result<Label, &'static str> {
        if target.is_empty() {
            return Err("the target is empty");
        }
        if target.len() > MAX_TARGET {
            return Err("the target is too long");
        }
        if target.chars().any(|c| c.is_whitespace() || c.is_control()) {
            return Err("the target has a space or a control character");
        }
        if matches!(kind, Kind::Sudo | Kind::SshLogin) {
            match target.split_once('@') {
                Some((user, host)) if !user.is_empty() && !host.is_empty() && !host.contains('@') => {}
                _ => return Err("sudo and ssh need user@host"),
            }
        }
        Ok(Label { kind, target: target.to_string() })
    }

    pub fn parse(text: &str) -> Result<Label, &'static str> {
        let Some((word, target)) = text.split_once(' ') else {
            return Err("write the kind, one space and the target");
        };
        let Some(kind) = Kind::from_word(word) else {
            return Err("start with sudo, ssh or passphrase");
        };
        Label::new(kind, target)
    }

    pub fn place(&self) -> Option<Place<'_>> {
        if !matches!(self.kind, Kind::Sudo | Kind::SshLogin) {
            return None;
        }
        let (user, rest) = self.target.split_once('@')?;
        let (host, port) = match rest.strip_prefix('[') {
            Some(inner) => {
                let (addr, after) = inner.split_once(']')?;
                let port = if after.is_empty() { 22 } else { port_of(after.strip_prefix(':')?)? };
                let v6 = addr.contains(':') && addr.chars().all(|c| c.is_ascii_hexdigit() || matches!(c, ':' | '.'));
                (v6.then_some(addr)?, port)
            }
            None => match rest.split_once(':') {
                Some((host, port)) => (host, port_of(port)?),
                None => (rest, 22),
            },
        };
        let v6 = rest.starts_with('[');
        let named = v6 || (plain_name(host, MAX_HOST, &['.', '-', '_']) && !host.starts_with('_'));
        (rest.len() <= MAX_HOST && plain_name(user, MAX_USER, &['.', '-', '_']) && named).then_some(Place {
            user,
            host,
            port,
        })
    }

    pub fn storable(&self, with_key: bool) -> bool {
        match self.kind {
            Kind::Passphrase => !with_key,
            Kind::Sudo | Kind::SshLogin => self.place().is_some(),
        }
    }

    pub fn canonical(&self) -> Option<Label> {
        let place = self.place()?;
        Some(Label { kind: self.kind, target: format!("{}@{}", place.user, place.host_word()) })
    }

    pub fn has_host(&self) -> bool {
        matches!(self.kind, Kind::Sudo | Kind::SshLogin)
    }

    #[cfg(test)]
    pub fn kind(&self) -> Kind {
        self.kind
    }

    #[cfg(test)]
    pub fn target(&self) -> &str {
        &self.target
    }
}

pub const MAX_HOST: usize = 255;
pub const MAX_USER: usize = 64;

pub fn plain_name(s: &str, most: usize, more: &[char]) -> bool {
    s.len() <= most
        && s.chars().next().is_some_and(|c| c.is_ascii_alphanumeric() || c == '_')
        && s.chars().all(|c| c.is_ascii_alphanumeric() || more.contains(&c))
}

fn port_of(text: &str) -> Option<u16> {
    let plain = !text.is_empty() && !text.starts_with('0') && text.chars().all(|c| c.is_ascii_digit());
    text.parse().ok().filter(|_| plain)
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Place<'a> {
    pub user: &'a str,
    pub host: &'a str,
    pub port: u16,
}

impl Place<'_> {
    pub fn host_word(&self) -> String {
        let name = if self.host.contains(':') { format!("[{}]", self.host) } else { self.host.to_string() };
        if self.port == 22 {
            name
        } else {
            format!("{name}:{}", self.port)
        }
    }
}

#[derive(Clone, PartialEq, Eq)]
pub struct HostKey {
    kind: String,
    blob: Vec<u8>,
}

impl std::fmt::Debug for HostKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "HostKey({}, <{} bytes>)", self.kind, self.blob.len())
    }
}

impl HostKey {
    pub fn new(kind: &str, blob: Vec<u8>) -> Option<HostKey> {
        let named = [&(kind.len() as u32).to_be_bytes()[..], kind.as_bytes()].concat();
        let fits = 3 + kind.len() + blob.len() <= KEY_ROOM;
        (KEY_KINDS.contains(&kind) && blob.len() > named.len() && blob.starts_with(&named) && fits)
            .then(|| HostKey { kind: kind.to_string(), blob })
    }

    pub fn kind(&self) -> &str {
        &self.kind
    }

    pub fn blob(&self) -> &[u8] {
        &self.blob
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StoreError {
    Io(String),
    Format,
    Version,
    WrongKey,
    Changed,
    Auth(AuthError),
    Exists,
    Missing,
    NoSuchItem,
    Label,
    NoKey,
    Twins,
    Crypto,
}

impl std::fmt::Display for StoreError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            StoreError::Io(why) => write!(f, "the store file: {why}"),
            StoreError::Format => f.write_str("the store file is not in haetty's format"),
            StoreError::Version => {
                f.write_str("the store file is from another version of haetty, so it was not opened")
            }
            StoreError::WrongKey => f.write_str("this security key does not open the store"),
            StoreError::Changed => f.write_str("the store file was changed outside haetty, so it was not opened"),
            StoreError::Auth(e) => e.fmt(f),
            StoreError::Exists => f.write_str("a store exists already"),
            StoreError::Missing => f.write_str("there is no store yet"),
            StoreError::NoSuchItem => f.write_str("that item is not in the store"),
            StoreError::Label => {
                f.write_str("a sudo or ssh item is named USER@HOST or USER@HOST:PORT, in plain letters")
            }
            StoreError::NoKey => f.write_str("a sudo or ssh item is stored only together with its host's key"),
            StoreError::Twins => {
                f.write_str("two stored items have this name: remove one of them, then bind the other")
            }
            StoreError::Crypto => f.write_str("the cipher library failed"),
        }
    }
}

impl From<AuthError> for StoreError {
    fn from(e: AuthError) -> StoreError {
        StoreError::Auth(e)
    }
}

fn io(what: &str, e: &std::io::Error) -> StoreError {
    StoreError::Io(format!("{what}: {}", e.kind()))
}

struct Sealed {
    nonce: [u8; NONCE_LEN],
    ct: Vec<u8>,
}

struct Entry {
    label: Label,
    bound: bool,
    sealed: Sealed,
}

pub struct Store {
    text: Vec<u8>,
    body: usize,
    cred: Vec<u8>,
    salt: [u8; 32],
    wrap: Sealed,
    first: bool,
    items: Vec<Entry>,
    mac: Vec<u8>,
}

pub struct Unlocked {
    cred: Vec<u8>,
    salt: [u8; 32],
    wrap: Sealed,
    data: Zeroizing<[u8; KEY_LEN]>,
    items: Vec<(Label, Secret, Option<HostKey>)>,
}

fn hex(bytes: &[u8]) -> String {
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    let mut s = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        s.push(DIGITS[(b >> 4) as usize] as char);
        s.push(DIGITS[(b & 15) as usize] as char);
    }
    s
}

fn unhex(text: &str) -> Result<Vec<u8>, StoreError> {
    let digit = |c: u8| match c {
        b'0'..=b'9' => Ok(c - b'0'),
        b'a'..=b'f' => Ok(c - b'a' + 10),
        _ => Err(StoreError::Format),
    };
    let b = text.as_bytes();
    if b.is_empty() || !b.len().is_multiple_of(2) {
        return Err(StoreError::Format);
    }
    b.chunks(2).map(|p| Ok((digit(p[0])? << 4) | digit(p[1])?)).collect()
}

fn unhex_fixed<const N: usize>(text: &str) -> Result<[u8; N], StoreError> {
    unhex(text)?.try_into().map_err(|_| StoreError::Format)
}

fn random<const N: usize>() -> Result<Zeroizing<[u8; N]>, StoreError> {
    let mut out = Zeroizing::new([0u8; N]);
    SystemRandom::new().fill(&mut out[..]).map_err(|_| StoreError::Crypto)?;
    Ok(out)
}

fn expand(ikm: &[u8], info: &[u8]) -> Result<Zeroizing<[u8; KEY_LEN]>, StoreError> {
    let prk = hkdf::Salt::new(hkdf::HKDF_SHA256, &[]).extract(ikm);
    let info = [info];
    let okm = prk.expand(&info, hkdf::HKDF_SHA256).map_err(|_| StoreError::Crypto)?;
    let mut out = Zeroizing::new([0u8; KEY_LEN]);
    okm.fill(&mut out[..]).map_err(|_| StoreError::Crypto)?;
    Ok(out)
}

fn cipher(key: &[u8; KEY_LEN]) -> Result<aead::LessSafeKey, StoreError> {
    let k = aead::UnboundKey::new(&aead::AES_256_GCM, key).map_err(|_| StoreError::Crypto)?;
    Ok(aead::LessSafeKey::new(k))
}

fn seal(key: &[u8; KEY_LEN], aad: &[u8], plain: &[u8]) -> Result<Sealed, StoreError> {
    let nonce = *random::<NONCE_LEN>()?;
    let mut buf = Vec::with_capacity(plain.len() + TAG_LEN);
    buf.extend_from_slice(plain);
    let tag = cipher(key)?
        .seal_in_place_separate_tag(aead::Nonce::assume_unique_for_key(nonce), aead::Aad::from(aad), &mut buf)
        .map_err(|_| StoreError::Crypto)?;
    buf.extend_from_slice(tag.as_ref());
    Ok(Sealed { nonce, ct: buf })
}

fn open(key: &[u8; KEY_LEN], aad: &[u8], sealed: &Sealed) -> Result<Option<Zeroizing<Vec<u8>>>, StoreError> {
    let mut buf = Zeroizing::new(sealed.ct.clone());
    let n = match cipher(key)?.open_in_place(
        aead::Nonce::assume_unique_for_key(sealed.nonce),
        aead::Aad::from(aad),
        &mut buf[..],
    ) {
        Ok(plain) => plain.len(),
        Err(_) => return Ok(None),
    };
    buf.truncate(n);
    Ok(Some(buf))
}

fn padded(secret: &[u8]) -> Result<Zeroizing<Vec<u8>>, StoreError> {
    let len = u32::try_from(secret.len()).map_err(|_| StoreError::Format)?;
    let total = (4 + secret.len()).div_ceil(PAD) * PAD;
    let mut out = Zeroizing::new(Vec::with_capacity(total));
    out.extend_from_slice(&len.to_le_bytes());
    out.extend_from_slice(secret);
    out.resize(total, 0);
    Ok(out)
}

fn unpadded(plain: &[u8]) -> Result<Secret, StoreError> {
    let Some((len, rest)) = plain.split_first_chunk::<4>() else {
        return Err(StoreError::Format);
    };
    let len = u32::from_le_bytes(*len) as usize;
    if len > rest.len() {
        return Err(StoreError::Format);
    }
    Ok(Secret::new(rest[..len].to_vec()))
}

fn wrap_aad(cred: &[u8], salt: &[u8; 32]) -> Vec<u8> {
    format!("{WRAP_HEAD}\ncred {}\nsalt {}\n", hex(cred), hex(salt)).into_bytes()
}

fn mark(bound: bool) -> &'static str {
    if bound {
        BOUND
    } else {
        OPEN
    }
}

fn item_aad(label: &Label, bound: bool) -> Vec<u8> {
    format!("{} {label}", mark(bound)).into_bytes()
}

fn key_room(key: Option<&HostKey>) -> Vec<u8> {
    let mut out = Vec::with_capacity(KEY_ROOM);
    if let Some(key) = key {
        out.push(key.kind.len() as u8);
        out.extend_from_slice(key.kind.as_bytes());
        out.extend_from_slice(&(key.blob.len() as u16).to_le_bytes());
        out.extend_from_slice(&key.blob);
    }
    out.resize(KEY_ROOM, 0);
    out
}

fn key_from(room: &[u8]) -> Result<Option<HostKey>, StoreError> {
    let empty = |rest: &[u8]| rest.iter().all(|b| *b == 0);
    let (&n, rest) = room.split_first().ok_or(StoreError::Format)?;
    if n == 0 {
        return if empty(rest) { Ok(None) } else { Err(StoreError::Format) };
    }
    let (kind, rest) = rest.split_at_checked(n as usize).ok_or(StoreError::Format)?;
    let (len, rest) = rest.split_first_chunk::<2>().ok_or(StoreError::Format)?;
    let (blob, rest) = rest.split_at_checked(u16::from_le_bytes(*len) as usize).ok_or(StoreError::Format)?;
    let kind = std::str::from_utf8(kind).map_err(|_| StoreError::Format)?;
    HostKey::new(kind, blob.to_vec()).filter(|_| empty(rest)).map(Some).ok_or(StoreError::Format)
}

fn parse(text: Vec<u8>) -> Result<Store, StoreError> {
    let s = std::str::from_utf8(&text).map_err(|_| StoreError::Format)?;
    let Some(s) = s.strip_suffix('\n') else {
        return Err(StoreError::Format);
    };
    if s.contains('\r') {
        return Err(StoreError::Format);
    }
    let mut lines: Vec<(usize, &str)> = Vec::new();
    let mut at = 0;
    for line in s.split('\n') {
        lines.push((at, line));
        at += line.len() + 1;
    }
    if lines.len() < 5 {
        return Err(StoreError::Format);
    }
    let fields = |line: &str, word: &str, n: usize| -> Result<Vec<String>, StoreError> {
        let parts: Vec<&str> = line.split(' ').collect();
        if parts.len() != n + 1 || parts[0] != word {
            return Err(StoreError::Format);
        }
        Ok(parts[1..].iter().map(|p| p.to_string()).collect())
    };
    let first = match lines[0].1 {
        HEADER_1 => true,
        HEADER => false,
        other if other.starts_with("haetty-keychain ") => return Err(StoreError::Version),
        _ => return Err(StoreError::Format),
    };
    let cred = unhex(&fields(lines[1].1, "cred", 1)?[0])?;
    if cred.len() > MAX_CRED {
        return Err(StoreError::Format);
    }
    let salt = unhex_fixed::<32>(&fields(lines[2].1, "salt", 1)?[0])?;
    let w = fields(lines[3].1, "wrap", 2)?;
    let wrap = Sealed { nonce: unhex_fixed(&w[0])?, ct: unhex(&w[1])? };
    if wrap.ct.len() != KEY_LEN + TAG_LEN {
        return Err(StoreError::Format);
    }
    let (body, last) = lines[lines.len() - 1];
    let mac = unhex(&fields(last, "mac", 1)?[0])?;
    if mac.len() != 32 {
        return Err(StoreError::Format);
    }
    let mut items: Vec<Entry> = Vec::new();
    for &(_, line) in &lines[4..lines.len() - 1] {
        let f = fields(line, "item", if first { 4 } else { 5 })?;
        let kind = Kind::from_word(&f[0]).ok_or(StoreError::Format)?;
        let target = String::from_utf8(unhex(&f[1])?).map_err(|_| StoreError::Format)?;
        let label = Label::new(kind, &target).map_err(|_| StoreError::Format)?;
        let (bound, at, room) = match (first, f[2].as_str()) {
            (true, _) => (false, 2, 0),
            (false, BOUND) => (true, 3, KEY_ROOM),
            (false, OPEN) => (false, 3, KEY_ROOM),
            _ => return Err(StoreError::Format),
        };
        let sealed = Sealed { nonce: unhex_fixed(&f[at])?, ct: unhex(&f[at + 1])? };
        if sealed.ct.len() < TAG_LEN + room + PAD || !(sealed.ct.len() - TAG_LEN - room).is_multiple_of(PAD) {
            return Err(StoreError::Format);
        }
        if (bound && label.place().is_none()) || items.iter().any(|e| e.label == label) {
            return Err(StoreError::Format);
        }
        items.push(Entry { label, bound, sealed });
    }
    Ok(Store { text, body, cred, salt, wrap, first, items, mac })
}

fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), StoreError> {
    let dir = path.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new("."));
    std::fs::create_dir_all(dir).map_err(|e| io("making its folder", &e))?;
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos());
    let tmp = dir.join(format!(".{name}.{}-{stamp}.tmp", std::process::id()));
    let result = (|| {
        let mut f = new_file(&tmp)?;
        f.write_all(bytes)?;
        f.sync_all()?;
        drop(f);
        std::fs::rename(&tmp, path)
    })();
    if let Err(e) = result {
        let _ = std::fs::remove_file(&tmp);
        return Err(io("writing", &e));
    }
    Ok(())
}

#[cfg(unix)]
fn new_file(path: &Path) -> std::io::Result<std::fs::File> {
    use std::os::unix::fs::OpenOptionsExt;
    std::fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(path)
}

#[cfg(not(unix))]
fn new_file(path: &Path) -> std::io::Result<std::fs::File> {
    std::fs::OpenOptions::new().write(true).create_new(true).open(path)
}

fn data_key(
    output: &Secret,
    cred: &[u8],
    salt: &[u8; 32],
    wrap: &Sealed,
) -> Result<Zeroizing<[u8; KEY_LEN]>, StoreError> {
    if output.expose().len() != 32 {
        return Err(StoreError::Auth(AuthError::NoHmacSecret));
    }
    let kek = expand(output.expose(), KEK_INFO)?;
    let plain = open(&kek, &wrap_aad(cred, salt), wrap)?.ok_or(StoreError::WrongKey)?;
    let mut data = Zeroizing::new([0u8; KEY_LEN]);
    if plain.len() != KEY_LEN {
        return Err(StoreError::WrongKey);
    }
    data.copy_from_slice(&plain);
    Ok(data)
}

impl Store {
    pub fn path() -> PathBuf {
        haetty_proto::paths::state_dir().join("keychain.txt")
    }

    pub fn load(path: &Path) -> Result<Option<Store>, StoreError> {
        let f = match std::fs::File::open(path) {
            Ok(f) => f,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(io("reading", &e)),
        };
        let mut text = Vec::new();
        f.take(MAX_FILE + 1).read_to_end(&mut text).map_err(|e| io("reading", &e))?;
        if text.len() as u64 > MAX_FILE {
            return Err(StoreError::Format);
        }
        parse(text).map(Some)
    }

    pub fn delete(path: &Path) -> Result<(), StoreError> {
        match std::fs::remove_file(path) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(io("removing", &e)),
        }
    }

    pub fn labels(&self) -> Vec<Label> {
        self.items.iter().map(|e| e.label.clone()).collect()
    }

    pub fn items(&self) -> Vec<(Label, bool)> {
        self.items.iter().map(|e| (e.label.clone(), e.bound)).collect()
    }

    pub fn create(auth: &mut dyn Authenticator, hwnd: isize, cancel: &Cancel) -> Result<Store, StoreError> {
        if !auth.available() {
            return Err(StoreError::Auth(AuthError::Unavailable));
        }
        let cred = auth.make(hwnd, cancel)?;
        if cred.is_empty() || cred.len() > MAX_CRED {
            return Err(StoreError::Auth(AuthError::Failed("an unusable credential id".into())));
        }
        if cancel.is_cancelled() {
            return Err(StoreError::Auth(AuthError::Refused));
        }
        let salt = *random::<32>()?;
        let output = auth.derive(&cred, &salt, hwnd, cancel)?;
        if output.expose().len() != 32 {
            return Err(StoreError::Auth(AuthError::NoHmacSecret));
        }
        let kek = expand(output.expose(), KEK_INFO)?;
        let data = random::<KEY_LEN>()?;
        let wrap = seal(&kek, &wrap_aad(&cred, &salt), &data[..])?;
        Unlocked { cred, salt, wrap, data, items: Vec::new() }.seal()
    }

    pub fn unlock(&self, auth: &mut dyn Authenticator, hwnd: isize, cancel: &Cancel) -> Result<Unlocked, StoreError> {
        if !auth.available() {
            return Err(StoreError::Auth(AuthError::Unavailable));
        }
        let output = auth.derive(&self.cred, &self.salt, hwnd, cancel)?;
        let data = data_key(&output, &self.cred, &self.salt, &self.wrap)?;
        let mac_key = expand(&data[..], MAC_INFO)?;
        let key = hmac::Key::new(hmac::HMAC_SHA256, &mac_key[..]);
        hmac::verify(&key, &self.text[..self.body], &self.mac).map_err(|_| StoreError::Changed)?;
        let item_key = expand(&data[..], ITEM_INFO)?;
        let mut items = Vec::with_capacity(self.items.len());
        for e in &self.items {
            let aad = if self.first { e.label.to_string().into_bytes() } else { item_aad(&e.label, e.bound) };
            let plain = open(&item_key, &aad, &e.sealed)?.ok_or(StoreError::Changed)?;
            let (key, value) = if self.first {
                (None, &plain[..])
            } else {
                let (room, value) = plain.split_at_checked(KEY_ROOM).ok_or(StoreError::Format)?;
                (key_from(room)?, value)
            };
            if key.is_some() != e.bound {
                return Err(StoreError::Changed);
            }
            items.push((e.label.clone(), unpadded(value)?, key));
        }
        Ok(Unlocked {
            cred: self.cred.clone(),
            salt: self.salt,
            wrap: Sealed { nonce: self.wrap.nonce, ct: self.wrap.ct.clone() },
            data,
            items,
        })
    }

    pub fn save(&self, path: &Path) -> Result<(), StoreError> {
        write_atomic(path, &self.text)
    }
}

impl Unlocked {
    #[cfg(test)]
    pub fn labels(&self) -> Vec<Label> {
        self.items.iter().map(|(l, ..)| l.clone()).collect()
    }

    pub fn add(&mut self, label: Label, secret: Secret, key: Option<HostKey>) -> Result<(), StoreError> {
        if !label.storable(key.is_some()) {
            return Err(StoreError::Label);
        }
        if label.has_host() && key.is_none() {
            return Err(StoreError::NoKey);
        }
        self.put(label, secret, key);
        Ok(())
    }

    #[cfg(test)]
    pub fn add_open(&mut self, label: Label, secret: Secret) {
        assert!(label.storable(false), "a name the store takes");
        self.put(label, secret, None);
    }

    fn put(&mut self, label: Label, secret: Secret, key: Option<HostKey>) {
        let label = label.canonical().unwrap_or(label);
        let same = |l: &Label| *l == label || l.canonical().as_ref() == Some(&label);
        let at = self.items.iter().position(|(l, ..)| same(l));
        let mut seen = 0;
        self.items.retain(|(l, ..)| {
            seen += usize::from(same(l));
            !same(l) || seen == 1
        });
        match at {
            Some(i) => self.items[i] = (label, secret, key),
            None => self.items.push((label, secret, key)),
        }
    }

    pub fn bind(&mut self, label: &Label, key: HostKey) -> Result<(), StoreError> {
        let named = label.canonical().ok_or(StoreError::Label)?;
        let twins = self.items.iter().filter(|(l, ..)| l.canonical().as_ref() == Some(&named)).count();
        let item = self.items.iter_mut().find(|(l, ..)| l == label).ok_or(StoreError::NoSuchItem)?;
        if twins != 1 {
            return Err(StoreError::Twins);
        }
        (item.0, item.2) = (named, Some(key));
        Ok(())
    }

    pub fn remove(&mut self, label: &Label) -> bool {
        let before = self.items.len();
        self.items.retain(|(l, ..)| l != label);
        self.items.len() != before
    }

    #[cfg(test)]
    pub fn get(&self, label: &Label) -> Option<Secret> {
        self.items.iter().find(|(l, ..)| l == label).map(|(_, s, _)| s.copy())
    }

    #[cfg(test)]
    pub fn key(&self, label: &Label) -> Option<HostKey> {
        self.items.iter().find(|(l, ..)| l == label).and_then(|(.., k)| k.clone())
    }

    pub fn take(mut self, label: &Label) -> Option<(Secret, Option<HostKey>)> {
        let at = self.items.iter().position(|(l, ..)| l == label)?;
        let (_, value, key) = self.items.swap_remove(at);
        Some((value, key))
    }

    pub fn save(&self, path: &Path) -> Result<Store, StoreError> {
        let store = self.seal()?;
        store.save(path)?;
        Ok(store)
    }

    fn seal(&self) -> Result<Store, StoreError> {
        let item_key = expand(&self.data[..], ITEM_INFO)?;
        let mac_key = expand(&self.data[..], MAC_INFO)?;
        let mut out = String::new();
        out.push_str(HEADER);
        out.push('\n');
        out.push_str(&format!("cred {}\nsalt {}\n", hex(&self.cred), hex(&self.salt)));
        out.push_str(&format!("wrap {} {}\n", hex(&self.wrap.nonce), hex(&self.wrap.ct)));
        for (label, secret, key) in &self.items {
            let value = padded(secret.expose())?;
            let mut plain = Zeroizing::new(Vec::with_capacity(KEY_ROOM + value.len()));
            plain.extend_from_slice(&key_room(key.as_ref()));
            plain.extend_from_slice(&value);
            let sealed = seal(&item_key, &item_aad(label, key.is_some()), &plain)?;
            out.push_str(&format!(
                "item {} {} {} {} {}\n",
                label.kind.word(),
                hex(label.target.as_bytes()),
                mark(key.is_some()),
                hex(&sealed.nonce),
                hex(&sealed.ct)
            ));
        }
        let key = hmac::Key::new(hmac::HMAC_SHA256, &mac_key[..]);
        let tag = hmac::sign(&key, out.as_bytes());
        out.push_str(&format!("mac {}\n", hex(tag.as_ref())));
        parse(out.into_bytes())
    }
}

#[cfg(test)]
pub fn add_open_at(path: &Path, auth: &mut dyn Authenticator, label: Label, secret: Secret) {
    let store = Store::load(path).ok().flatten().expect("the store");
    let mut open = store.unlock(auth, 0, &Cancel::default()).expect("unlocked");
    open.add_open(label, secret);
    open.save(path).expect("saved");
}

#[cfg(test)]
mod tests {
    use super::super::auth::{Fake, FakeAnswer};
    use super::*;

    fn dir(name: &str) -> PathBuf {
        haetty_testkit::run_dir(&format!("keychain-store-{name}"))
    }

    fn label(text: &str) -> Label {
        Label::parse(text).expect("a valid label")
    }

    fn made(path: &Path, fake: &mut Fake, items: &[(&str, &str)]) -> Store {
        let c = Cancel::default();
        let store = Store::create(fake, 0, &c).expect("a store");
        store.save(path).expect("saved");
        let mut u = store.unlock(fake, 0, &c).expect("unlocked");
        for (l, s) in items {
            let (l, s) = (label(l), Secret::new(s.as_bytes().to_vec()));
            if l.has_host() {
                u.add_open(l, s);
            } else {
                u.add(l, s, None).expect("added");
            }
        }
        u.save(path).expect("saved")
    }

    fn ed25519(fill: u8) -> HostKey {
        let mut blob = vec![0, 0, 0, 11];
        blob.extend_from_slice(b"ssh-ed25519");
        blob.extend_from_slice(&[0, 0, 0, 32]);
        blob.extend_from_slice(&[fill; 32]);
        HostKey::new("ssh-ed25519", blob).expect("a host key")
    }

    fn opened(path: &Path) -> Unlocked {
        let store = Store::load(path).ok().flatten().expect("the store");
        store.unlock(&mut Fake::new(), 0, &Cancel::default()).expect("unlocked")
    }

    fn keys(path: &Path) -> (Zeroizing<[u8; KEY_LEN]>, Zeroizing<[u8; KEY_LEN]>) {
        let u = opened(path);
        (expand(&u.data[..], ITEM_INFO).expect("item key"), expand(&u.data[..], MAC_INFO).expect("mac key"))
    }

    fn remac(path: &Path, mac_key: &[u8; KEY_LEN]) {
        edit(path, |mut l| {
            l.pop();
            let mut body = l.join("\n");
            body.push('\n');
            let tag = hmac::sign(&hmac::Key::new(hmac::HMAC_SHA256, mac_key), body.as_bytes());
            l.push(format!("mac {}", hex(tag.as_ref())));
            l
        });
    }

    fn unlock_error(path: &Path, fake: &mut Fake) -> Option<StoreError> {
        let store = match Store::load(path) {
            Ok(Some(s)) => s,
            Ok(None) => return Some(StoreError::Missing),
            Err(e) => return Some(e),
        };
        store.unlock(fake, 0, &Cancel::default()).err()
    }

    fn edit(path: &Path, change: impl FnOnce(Vec<String>) -> Vec<String>) {
        let text = std::fs::read_to_string(path).expect("the store file");
        let lines: Vec<String> = text.lines().map(str::to_string).collect();
        let mut out = change(lines).join("\n");
        out.push('\n');
        std::fs::write(path, out).expect("writing the edited file");
    }

    fn flip_hex_digit(line: &str, field: usize) -> String {
        let mut parts: Vec<String> = line.split(' ').map(str::to_string).collect();
        let mut b = parts[field].clone().into_bytes();
        b[0] = if b[0] == b'0' { b'1' } else { b'0' };
        parts[field] = String::from_utf8(b).expect("hex");
        parts.join(" ")
    }

    #[test]
    fn a_store_made_with_the_fake_round_trips_two_items_through_the_file() {
        let d = dir("round-trip");
        let path = d.join("keychain.txt");
        let mut fake = Fake::new();
        made(&path, &mut fake, &[("sudo alice@server1", "first secret"), ("ssh bob@pauli", "second")]);
        let store = Store::load(&path).ok().flatten().expect("the store again");
        assert_eq!(store.labels(), vec![label("sudo alice@server1"), label("ssh bob@pauli")]);
        let mut again = Fake::new();
        let u = store.unlock(&mut again, 0, &Cancel::default()).expect("unlocked from disk");
        assert!(u.get(&label("sudo alice@server1")).expect("first").expose() == b"first secret");
        assert!(u.get(&label("ssh bob@pauli")).expect("second").expose() == b"second");
        assert!(u.get(&label("passphrase id_ed25519")).is_none());
        assert_eq!(u.labels(), store.labels());
        haetty_testkit::remove_dir_all(&d);
    }

    #[test]
    fn making_a_store_takes_two_gestures_and_writes_nothing_by_itself() {
        let d = dir("two-gestures");
        let path = d.join("keychain.txt");
        let mut fake = Fake::new();
        let calls = fake.calls.clone();
        let store = Store::create(&mut fake, 0, &Cancel::default()).expect("a store");
        assert_eq!(calls.load(std::sync::atomic::Ordering::SeqCst), 2);
        assert!(store.labels().is_empty());
        assert!(Store::load(&path).expect("no error").is_none());
        store.save(&path).expect("saved");
        assert!(Store::load(&path).expect("no error").is_some());
        haetty_testkit::remove_dir_all(&d);
    }

    #[test]
    fn another_security_key_gives_wrong_key() {
        let d = dir("wrong-key");
        let path = d.join("keychain.txt");
        made(&path, &mut Fake::new(), &[("sudo alice@server1", "x")]);
        assert_eq!(unlock_error(&path, &mut Fake::device(b"another yubikey")), Some(StoreError::WrongKey));
        assert_eq!(unlock_error(&path, &mut Fake::new()), None);
        haetty_testkit::remove_dir_all(&d);
    }

    #[test]
    fn a_refusal_an_unavailable_key_or_a_cancel_opens_nothing() {
        let d = dir("refused");
        let path = d.join("keychain.txt");
        made(&path, &mut Fake::new(), &[]);
        assert_eq!(
            unlock_error(&path, &mut Fake::new().answering(FakeAnswer::Refuse)),
            Some(StoreError::Auth(AuthError::Refused))
        );
        assert_eq!(
            unlock_error(&path, &mut Fake::new().answering(FakeAnswer::NoHmacSecret)),
            Some(StoreError::Auth(AuthError::NoHmacSecret))
        );
        let store = Store::load(&path).ok().flatten().expect("the store");
        let mut none = super::super::auth::Unavailable;
        assert_eq!(
            store.unlock(&mut none, 0, &Cancel::default()).err(),
            Some(StoreError::Auth(AuthError::Unavailable))
        );
        assert_eq!(
            Store::create(&mut none, 0, &Cancel::default()).err(),
            Some(StoreError::Auth(AuthError::Unavailable))
        );
        let c = Cancel::default();
        c.cancel();
        let mut fake = Fake::new();
        assert_eq!(Store::create(&mut fake, 0, &c).err(), Some(StoreError::Auth(AuthError::Refused)));
        assert_eq!(fake.calls.load(std::sync::atomic::Ordering::SeqCst), 1);
        haetty_testkit::remove_dir_all(&d);
    }

    #[test]
    fn a_flipped_byte_anywhere_is_changed_format_or_wrong_key() {
        let d = dir("flipped");
        let path = d.join("keychain.txt");
        made(&path, &mut Fake::new(), &[("sudo alice@server1", "one"), ("ssh bob@pauli", "two")]);
        let original = std::fs::read(&path).expect("the file");
        let cases: Vec<(usize, usize, StoreError)> = vec![
            (4, 5, StoreError::Changed),
            (4, 4, StoreError::Changed),
            (5, 5, StoreError::Changed),
            (6, 1, StoreError::Changed),
            (3, 2, StoreError::WrongKey),
            (3, 1, StoreError::WrongKey),
            (2, 1, StoreError::WrongKey),
            (1, 1, StoreError::WrongKey),
        ];
        for (line, field, expected) in cases {
            std::fs::write(&path, &original).expect("restoring");
            edit(&path, |mut l| {
                l[line] = flip_hex_digit(&l[line], field);
                l
            });
            assert_eq!(unlock_error(&path, &mut Fake::new()), Some(expected), "line {line} field {field}");
        }
        for i in 0..original.len() {
            let mut bytes = original.clone();
            bytes[i] ^= 0x01;
            std::fs::write(&path, &bytes).expect("writing");
            let e = unlock_error(&path, &mut Fake::new());
            assert!(
                matches!(
                    e,
                    Some(StoreError::Changed | StoreError::Format | StoreError::Version | StoreError::WrongKey)
                ),
                "byte {i} gave {e:?}"
            );
        }
        haetty_testkit::remove_dir_all(&d);
    }

    #[test]
    fn an_edited_label_or_a_removed_item_line_is_detected() {
        let d = dir("edited");
        let path = d.join("keychain.txt");
        made(&path, &mut Fake::new(), &[("sudo alice@server1", "one"), ("ssh bob@pauli", "two")]);
        let original = std::fs::read(&path).expect("the file");

        edit(&path, |mut l| {
            let mut parts: Vec<String> = l[4].split(' ').map(str::to_string).collect();
            parts[2] = hex(b"root@server1");
            l[4] = parts.join(" ");
            l
        });
        assert_eq!(Store::load(&path).ok().flatten().expect("still readable").labels()[0], label("sudo root@server1"));
        assert_eq!(unlock_error(&path, &mut Fake::new()), Some(StoreError::Changed));

        std::fs::write(&path, &original).expect("restoring");
        edit(&path, |mut l| {
            l[4] = l[4].replacen("item sudo", "item ssh", 1);
            l
        });
        assert_eq!(unlock_error(&path, &mut Fake::new()), Some(StoreError::Changed));

        std::fs::write(&path, &original).expect("restoring");
        edit(&path, |mut l| {
            l.remove(5);
            l
        });
        assert_eq!(unlock_error(&path, &mut Fake::new()), Some(StoreError::Changed));

        std::fs::write(&path, &original).expect("restoring");
        edit(&path, |mut l| {
            l.swap(4, 5);
            l
        });
        assert_eq!(unlock_error(&path, &mut Fake::new()), Some(StoreError::Changed));

        std::fs::write(&path, &original).expect("restoring");
        edit(&path, |mut l| {
            let dup = l[4].clone();
            l.insert(5, dup);
            l
        });
        assert_eq!(unlock_error(&path, &mut Fake::new()), Some(StoreError::Format));

        std::fs::write(&path, &original).expect("restoring");
        edit(&path, |mut l| {
            let mut parts: Vec<String> = l[4].split(' ').map(str::to_string).collect();
            parts[2] = hex(b"no at sign");
            l[4] = parts.join(" ");
            l
        });
        assert_eq!(unlock_error(&path, &mut Fake::new()), Some(StoreError::Format));

        std::fs::write(&path, &original).expect("restoring");
        edit(&path, |mut l| {
            l.push("item sudo 00 00 00".into());
            l
        });
        assert_eq!(unlock_error(&path, &mut Fake::new()), Some(StoreError::Format));

        std::fs::write(&path, &original).expect("restoring");
        edit(&path, |mut l| {
            l.pop();
            l
        });
        assert_eq!(unlock_error(&path, &mut Fake::new()), Some(StoreError::Format));

        let mut crlf = String::from_utf8(original.clone()).expect("text").replace('\n', "\r\n");
        crlf.push('\n');
        std::fs::write(&path, crlf).expect("writing");
        assert_eq!(unlock_error(&path, &mut Fake::new()), Some(StoreError::Format));

        std::fs::write(&path, &original).expect("restoring");
        assert_eq!(unlock_error(&path, &mut Fake::new()), None);
        haetty_testkit::remove_dir_all(&d);
    }

    #[test]
    fn removing_and_replacing_items_survive_a_save() {
        let d = dir("remove-replace");
        let path = d.join("keychain.txt");
        made(&path, &mut Fake::new(), &[("sudo alice@server1", "old"), ("passphrase ~/.ssh/id_ed25519", "pp")]);
        let mut fake = Fake::new();
        let c = Cancel::default();
        let mut u = Store::load(&path).ok().flatten().expect("store").unlock(&mut fake, 0, &c).expect("unlocked");
        u.add(label("sudo alice@server1"), Secret::new(b"new".to_vec()), Some(ed25519(1))).expect("replaced");
        assert_eq!(u.labels(), vec![label("sudo alice@server1"), label("passphrase ~/.ssh/id_ed25519")]);
        assert!(u.remove(&label("passphrase ~/.ssh/id_ed25519")));
        assert!(!u.remove(&label("passphrase ~/.ssh/id_ed25519")));
        let saved = u.save(&path).expect("saved");
        assert_eq!(saved.labels(), vec![label("sudo alice@server1")]);
        let u = Store::load(&path).ok().flatten().expect("store").unlock(&mut fake, 0, &c).expect("unlocked");
        assert_eq!(u.labels(), vec![label("sudo alice@server1")]);
        assert!(u.get(&label("sudo alice@server1")).expect("item").expose() == b"new");
        haetty_testkit::remove_dir_all(&d);
    }

    #[test]
    fn labels_parse_only_the_three_kinds_with_their_targets() {
        for ok in ["sudo alice@server1", "ssh bob@10.0.0.2", "passphrase id_ed25519", "passphrase C:\\keys\\id_rsa"] {
            let l = label(ok);
            assert_eq!(l.to_string(), ok);
        }
        assert_eq!(label("sudo a@b").kind(), Kind::Sudo);
        assert_eq!(label("ssh a@b").kind(), Kind::SshLogin);
        assert_eq!(label("passphrase k").target(), "k");
        let long = format!("passphrase {}", "k".repeat(MAX_TARGET + 1));
        for bad in [
            "",
            "sudo",
            "sudo ",
            "sudo alice",
            "sudo @host",
            "sudo alice@",
            "sudo a@b@c",
            "ssh alice@host extra",
            "sudo  alice@host",
            "sudo alice@ho\tst",
            "sudo alice@ho\u{7}st",
            "Sudo alice@host",
            "su alice@host",
            "password alice@host",
            "passphrase my key",
            long.as_str(),
        ] {
            assert!(Label::parse(bad).is_err(), "{bad:?} was accepted");
        }
        assert_eq!(format!("{:?}", label("sudo alice@server1")), "Label { kind: Sudo, .. }");
    }

    #[test]
    fn delete_removes_the_file_and_a_missing_file_is_no_store() {
        let d = dir("delete");
        let path = d.join("keychain.txt");
        assert!(Store::load(&path).expect("no error").is_none());
        assert_eq!(Store::delete(&path), Ok(()));
        made(&path, &mut Fake::new(), &[("sudo alice@server1", "x")]);
        assert!(path.exists());
        assert_eq!(Store::delete(&path), Ok(()));
        assert!(!path.exists());
        assert!(Store::load(&path).expect("no error").is_none());
        let leftovers: Vec<_> = std::fs::read_dir(&d).expect("the folder").collect();
        assert!(leftovers.is_empty());
        haetty_testkit::remove_dir_all(&d);
    }

    #[test]
    fn the_file_never_holds_a_secret_its_hex_or_its_length() {
        let d = dir("no-secret");
        let path = d.join("keychain.txt");
        let short = "correct horse battery staple";
        let long = "Tr0ub4dor&3-and-a-longer-one!";
        made(&path, &mut Fake::new(), &[("sudo alice@server1", short), ("ssh bob@pauli", long)]);
        let bytes = std::fs::read(&path).expect("the file");
        let text = String::from_utf8(bytes.clone()).expect("text");
        for s in [short.as_bytes(), long.as_bytes()] {
            assert!(!bytes.windows(s.len()).any(|w| w == s));
            assert!(!text.contains(&hex(s)));
            assert!(!text.to_uppercase().contains(&hex(s).to_uppercase()));
        }
        let items: Vec<&str> = text.lines().filter(|l| l.starts_with("item ")).collect();
        let ct_len = |l: &str| l.split(' ').nth(5).expect("ct").len();
        assert_eq!(ct_len(items[0]), ct_len(items[1]));
        let mut u = opened(&path);
        u.bind(&label("sudo alice@server1"), ed25519(7)).expect("bound");
        u.save(&path).expect("saved");
        let text = std::fs::read_to_string(&path).expect("text");
        let items: Vec<&str> = text.lines().filter(|l| l.starts_with("item ")).collect();
        assert_eq!(ct_len(items[0]), ct_len(items[1]), "a host key in the sealed part does not change its length");
        assert!(!text.contains(&hex(&[7; 32])), "the host key is in the sealed part only");
        haetty_testkit::remove_dir_all(&d);
    }

    const OLD: &str = "\
haetty-keychain 1
cred 2027f1669f9acf02e4d4d2cddb198e46df294057195b6af65493e912f69019c03c215cf5b5dd579d2c4a44351a5d3f5037754254e31d0ff270decf8e713925a8
salt b6f76b8468820a5de73df464dd737b86a23db0927580dcba44e87a4d0723c044
wrap ffa172a73dd1da1bd1710896 a4f397d69f3b4b1fb924bb61104097ab6a8a7f399a717ed4c2b10e36e0d8e207ca896e51cb17a918a0d1bf31cf9fc582
item sudo 616c6963654073657276657231 d77671345e5c7006539edf0f fbf3a94148c513ec556c10590946c3d288a5fd2f59c027116ceeef71f0c4a9cf564c33938a6600baebfad6ec65a21b6bc85dc157c53b203a9c55204a108942f397ec6f8778c0ffe0d0560ec094747c24
item ssh 626f62407061756c693a3232 7c97d24fe77a43b67acc7535 8168cc153db1c6d2c461debca96d0ff57a2c411b3c8d3ff7f84df5da233d6b6726c3262a30c9bddd005c4f57633b35a4d8282cd175d08171987dd1b54eeab8ead86994af703d0cd4207d92a7e4f90946
item sudo 6361726f6c406f64642c6e616d65 0d5f4af89210481431883150 cf0ea83f8999557e12f65fe8b6f8688fa424b0392d3ed4f89c4648d7cce4476ec423e2862f7b1eea8988cc5ee5e0cf7e974f9f07fb9d5cd20844ea7aecc60e8259c781378c209b492cc5182740868014
item passphrase 7e2f2e7373682f69645f65643235353139 5511f210bb110532d3c62492 1410b5b6c7be34f66714c5c2b1e956b7aa6aa08961b1f0a5d392afcb33f737665aa615832763835269ae3735e2053c2b8e5f8edd372804c1127dfe042621c6faed8cb135f5e86b7e44a927db89d3d39e
mac c51d707ec674f9e543c9182711c838dce9d9c21705ff770163de4189add10e8b
";

    #[test]
    fn a_version_1_file_opens_with_its_items_not_bound_and_is_saved_as_version_2() {
        let d = dir("version-1");
        let path = d.join("keychain.txt");
        std::fs::write(&path, OLD).expect("the old file");
        let store = Store::load(&path).ok().flatten().expect("a version 1 file loads");
        let names = ["sudo alice@server1", "ssh bob@pauli:22", "sudo carol@odd,name", "passphrase ~/.ssh/id_ed25519"];
        assert_eq!(store.items(), names.map(|n| (label(n), false)).to_vec(), "nothing in it is bound");
        assert_eq!(unlock_error(&path, &mut Fake::device(b"another key")), Some(StoreError::WrongKey));
        let mut u = opened(&path);
        let values = ["old first", "old second", "old third", "old fourth"];
        for (name, value) in names.iter().zip(values) {
            assert!(u.get(&label(name)).expect("the item").expose() == value.as_bytes(), "{name}");
            assert_eq!(u.key(&label(name)), None, "{name}");
        }
        assert_eq!(std::fs::read_to_string(&path).expect("text"), OLD, "opening rewrites nothing");

        assert_eq!(
            u.bind(&label("sudo carol@odd,name"), ed25519(1)),
            Err(StoreError::Label),
            "not a name ssh is given"
        );
        assert_eq!(u.bind(&label("passphrase ~/.ssh/id_ed25519"), ed25519(1)), Err(StoreError::Label));
        assert_eq!(u.bind(&label("sudo nobody@server1"), ed25519(1)), Err(StoreError::NoSuchItem));
        u.bind(&label("ssh bob@pauli:22"), ed25519(2)).expect("bound under the name without :22");
        u.bind(&label("sudo alice@server1"), ed25519(3)).expect("bound");
        let saved = u.save(&path).expect("saved");
        let text = std::fs::read_to_string(&path).expect("text");
        assert!(text.starts_with("haetty-keychain 2\n"), "the first save writes version 2");
        assert_eq!(text.lines().nth(3), OLD.lines().nth(3), "the wrapped key is carried as it was");
        let after = [
            ("sudo alice@server1", true),
            ("ssh bob@pauli", true),
            ("sudo carol@odd,name", false),
            ("passphrase ~/.ssh/id_ed25519", false),
        ];
        assert_eq!(saved.items(), after.map(|(n, b)| (label(n), b)).to_vec());
        let u = opened(&path);
        for ((name, _), value) in after.iter().zip(values) {
            assert!(u.get(&label(name)).expect("the item").expose() == value.as_bytes(), "{name}");
        }
        assert_eq!(u.key(&label("sudo alice@server1")), Some(ed25519(3)));
        assert_eq!(u.key(&label("ssh bob@pauli")), Some(ed25519(2)));
        u.save(&path).expect("saved again");
        assert!(std::fs::read_to_string(&path).expect("text").starts_with("haetty-keychain 2\n"), "never back to 1");
        haetty_testkit::remove_dir_all(&d);
    }

    #[test]
    fn a_file_of_a_version_this_build_does_not_know_is_refused_and_left_as_it_is() {
        let d = dir("version-other");
        let path = d.join("keychain.txt");
        made(&path, &mut Fake::new(), &[("sudo alice@server1", "one")]);
        for other in ["haetty-keychain 3", "haetty-keychain 0", "haetty-keychain 20", "haetty-keychain two"] {
            edit(&path, |mut l| {
                l[0] = other.into();
                l
            });
            let before = std::fs::read(&path).expect("the file");
            assert_eq!(Store::load(&path).err(), Some(StoreError::Version), "{other}");
            assert_eq!(std::fs::read(&path).expect("the file"), before, "{other}: untouched");
        }
        edit(&path, |mut l| {
            l[0] = "haetty-keychain".into();
            l
        });
        assert_eq!(Store::load(&path).err(), Some(StoreError::Format));
        edit(&path, |mut l| {
            l[0] = "haetty-keychain 1".into();
            l
        });
        assert_eq!(Store::load(&path).err(), Some(StoreError::Format), "a version 2 body under the old first line");
        haetty_testkit::remove_dir_all(&d);
    }

    #[test]
    fn a_host_key_round_trips_and_a_changed_marker_label_or_key_fails_after_the_touch() {
        let d = dir("bound");
        let path = d.join("keychain.txt");
        let mut u = made(&path, &mut Fake::new(), &[("passphrase k", "pp")])
            .unlock(&mut Fake::new(), 0, &Cancel::default())
            .expect("unlocked");
        u.add(label("sudo alice@server1:2222"), Secret::new(b"one".to_vec()), Some(ed25519(9))).expect("added bound");
        assert_eq!(
            u.add(label("ssh bob@pauli"), Secret::new(b"two".to_vec()), None),
            Err(StoreError::NoKey),
            "a sudo or ssh item is not stored without its host's key, whoever asks the store"
        );
        assert_eq!(u.labels().len(), 2, "and nothing was added");
        u.add_open(label("ssh bob@pauli"), Secret::new(b"two".to_vec()));
        assert_eq!(
            u.add(label("passphrase k"), Secret::new(b"x".to_vec()), Some(ed25519(9))),
            Err(StoreError::Label),
            "a key file has no host"
        );
        let saved = u.save(&path).expect("saved");
        let bound = label("sudo alice@server1:2222");
        assert_eq!(
            saved.items(),
            vec![(label("passphrase k"), false), (bound.clone(), true), (label("ssh bob@pauli"), false)],
            "known before any touch"
        );
        let u = opened(&path);
        assert_eq!(u.key(&bound), Some(ed25519(9)));
        assert_eq!(u.key(&label("ssh bob@pauli")), None);
        let (value, key) = u.take(&bound).expect("taken");
        assert!(value.expose() == b"one" && key == Some(ed25519(9)));

        let original = std::fs::read(&path).expect("the file");
        let (item_key, mac_key) = keys(&path);
        let word = |line: &str, at: usize, new: &str| {
            let mut parts: Vec<String> = line.split(' ').map(str::to_string).collect();
            parts[at] = new.into();
            parts.join(" ")
        };
        for (line, at, new) in [(5, 3, "open"), (6, 3, "bound"), (5, 2, hex(b"alice@server1").as_str())] {
            std::fs::write(&path, &original).expect("restoring");
            edit(&path, |mut l| {
                l[line] = word(&l[line], at, new);
                l
            });
            assert_eq!(unlock_error(&path, &mut Fake::new()), Some(StoreError::Changed), "{line} {at}: the mac");
            remac(&path, &mac_key);
            assert_eq!(
                unlock_error(&path, &mut Fake::new()),
                Some(StoreError::Changed),
                "{line} {at}: the item's own seal"
            );
        }

        let forged = |marked: bool, key: Option<HostKey>| {
            let plain = [key_room(key.as_ref()), padded(b"one").expect("padded").to_vec()].concat();
            let sealed = seal(&item_key, &item_aad(&bound, marked), &plain).expect("sealed");
            format!(
                "item sudo {} {} {} {}",
                hex(b"alice@server1:2222"),
                mark(marked),
                hex(&sealed.nonce),
                hex(&sealed.ct)
            )
        };
        for (marked, key) in [(true, None), (false, Some(ed25519(9)))] {
            std::fs::write(&path, &original).expect("restoring");
            edit(&path, |mut l| {
                l[5] = forged(marked, key.clone());
                l
            });
            remac(&path, &mac_key);
            assert_eq!(
                unlock_error(&path, &mut Fake::new()),
                Some(StoreError::Changed),
                "the clear marker and the sealed part disagree"
            );
        }
        std::fs::write(&path, &original).expect("restoring");
        edit(&path, |mut l| {
            l[5] = forged(true, Some(ed25519(4)));
            l
        });
        remac(&path, &mac_key);
        assert_eq!(opened(&path).key(&bound), Some(ed25519(4)), "the helper itself writes a line that opens");
        haetty_testkit::remove_dir_all(&d);
    }

    #[test]
    fn sudo_and_ssh_names_follow_one_rule_and_port_22_is_never_written() {
        let place = |text: &str| label(text).place().map(|p| (p.user.to_string(), p.host.to_string(), p.port));
        let at = |u: &str, h: &str, p: u16| Some((u.to_string(), h.to_string(), p));
        assert_eq!(place("sudo alice@server1"), at("alice", "server1", 22));
        assert_eq!(place("ssh alice@server1:22"), at("alice", "server1", 22));
        assert_eq!(place("sudo alice@10.0.0.2:2222"), at("alice", "10.0.0.2", 2222));
        assert_eq!(place("sudo alice@[fe80::1]"), at("alice", "fe80::1", 22));
        assert_eq!(place("sudo alice@[fe80::1]:2222"), at("alice", "fe80::1", 2222));
        for bad in [
            "passphrase alice@server1",
            "sudo alice@server1:",
            "sudo alice@server1:0",
            "sudo alice@server1:022",
            "sudo alice@server1:65536",
            "sudo alice@server1:22:22",
            "sudo alice@fe80::1",
            "sudo alice@[server1]",
            "sudo alice@[fe80::1",
            "sudo alice@[fe80::1]x",
            "sudo alice@[]",
            "sudo alice@ser*ver",
            "sudo alice@ser?ver",
            "sudo alice@!server",
            "sudo alice@a,b",
            "sudo alice@a#b",
            "sudo alice@a|b",
            "sudo alice@a%b",
            "sudo alice@a/b",
            "sudo alice@a\\b",
            "sudo alice@a'b",
            "sudo alice@-oProxyCommand=x",
            "sudo -l@server1",
            "sudo al,ice@server1",
            "sudo alice@_server1",
            "sudo alice@serv\u{e9}r",
            "sudo al+ice@server1",
            "sudo alice@server1;id",
            "sudo alice@$(id)",
            "sudo al:ice@server1",
        ] {
            assert_eq!(place(bad), None, "{bad}");
        }
        let named = |text: &str| label(text).canonical().map(|l| l.to_string());
        assert_eq!(named("sudo alice@server1:22").as_deref(), Some("sudo alice@server1"));
        assert_eq!(named("ssh alice@[fe80::1]:22").as_deref(), Some("ssh alice@[fe80::1]"));
        assert_eq!(named("sudo alice@server1:2222").as_deref(), Some("sudo alice@server1:2222"));
        assert_eq!(named("sudo alice@a,b"), None);

        let d = dir("names");
        let path = d.join("keychain.txt");
        let mut u = made(&path, &mut Fake::new(), &[("sudo alice@server1:22", "first")])
            .unlock(&mut Fake::new(), 0, &Cancel::default())
            .expect("unlocked");
        assert_eq!(u.labels(), vec![label("sudo alice@server1")], "stored without :22");
        u.add(label("sudo alice@server1"), Secret::new(b"second".to_vec()), Some(ed25519(4))).expect("the same item");
        assert_eq!(u.labels().len(), 1);
        assert!(u.get(&label("sudo alice@server1")).expect("item").expose() == b"second");
        assert_eq!(u.add(label("sudo alice@a,b"), Secret::new(b"x".to_vec()), None), Err(StoreError::Label));
        assert_eq!(u.add(label("ssh alice@fe80::1"), Secret::new(b"x".to_vec()), None), Err(StoreError::Label));
        u.items.push((label("sudo alice@server1:22"), Secret::new(b"twin".to_vec()), None));
        assert_eq!(u.bind(&label("sudo alice@server1"), ed25519(1)), Err(StoreError::Twins), "two items, one place");
        assert_eq!(
            StoreError::Twins.to_string(),
            "two stored items have this name: remove one of them, then bind the other"
        );
        u.add(label("sudo alice@server1"), Secret::new(b"third".to_vec()), Some(ed25519(5))).expect("replaces both");
        assert_eq!(u.labels(), vec![label("sudo alice@server1")]);
        haetty_testkit::remove_dir_all(&d);
    }

    #[test]
    fn a_host_key_is_ed25519_or_ecdsa_names_itself_and_shows_no_bytes() {
        let blob = |name: &str, rest: usize| {
            [&(name.len() as u32).to_be_bytes()[..], name.as_bytes(), &vec![5; rest][..]].concat()
        };
        for kind in KEY_KINDS {
            assert!(HostKey::new(kind, blob(kind, 40)).is_some(), "{kind}");
        }
        assert!(HostKey::new("ssh-rsa", blob("ssh-rsa", 40)).is_none(), "RSA is not pinned");
        assert!(HostKey::new("ssh-ed25519", blob("ssh-rsa", 40)).is_none(), "the bytes name another kind");
        assert!(HostKey::new("ssh-ed25519", blob("ssh-ed25519", 0)).is_none(), "no key in it");
        assert!(HostKey::new("ssh-ed25519", blob("ssh-ed25519", KEY_ROOM)).is_none(), "longer than the room for it");
        let key = ed25519(0xab);
        assert_eq!((key.kind(), key.blob().len()), ("ssh-ed25519", 51));
        assert_eq!(format!("{key:?}"), "HostKey(ssh-ed25519, <51 bytes>)");
        assert_eq!(key_from(&key_room(Some(&key))), Ok(Some(key)));
        assert_eq!(key_from(&key_room(None)), Ok(None));
        let mut dirty = key_room(None);
        dirty[KEY_ROOM - 1] = 1;
        assert_eq!(key_from(&dirty), Err(StoreError::Format));
    }

    #[test]
    fn the_store_lives_in_the_state_folder() {
        assert_eq!(Store::path().file_name().and_then(|n| n.to_str()), Some("keychain.txt"));
        assert!(Store::path().starts_with(haetty_proto::paths::state_dir()));
    }
}
