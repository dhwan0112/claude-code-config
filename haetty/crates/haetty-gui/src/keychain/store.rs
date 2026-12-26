use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use ring::rand::{SecureRandom, SystemRandom};
use ring::{aead, hkdf, hmac};
use zeroize::Zeroizing;

use super::auth::{AuthError, Authenticator, Cancel};
use super::Secret;

const HEADER: &str = "haetty-keychain 1";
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

    #[cfg(test)]
    pub fn kind(&self) -> Kind {
        self.kind
    }

    #[cfg(test)]
    pub fn target(&self) -> &str {
        &self.target
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StoreError {
    Io(String),
    Format,
    WrongKey,
    Changed,
    Auth(AuthError),
    Exists,
    Missing,
    NoSuchItem,
    Crypto,
}

impl std::fmt::Display for StoreError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            StoreError::Io(why) => write!(f, "the store file: {why}"),
            StoreError::Format => f.write_str("the store file is not in haetty's format"),
            StoreError::WrongKey => f.write_str("this security key does not open the store"),
            StoreError::Changed => f.write_str("the store file was changed outside haetty, so it was not opened"),
            StoreError::Auth(e) => e.fmt(f),
            StoreError::Exists => f.write_str("a store exists already"),
            StoreError::Missing => f.write_str("there is no store yet"),
            StoreError::NoSuchItem => f.write_str("that item is not in the store"),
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

pub struct Store {
    text: Vec<u8>,
    body: usize,
    cred: Vec<u8>,
    salt: [u8; 32],
    wrap: Sealed,
    items: Vec<(Label, Sealed)>,
    mac: Vec<u8>,
}

pub struct Unlocked {
    cred: Vec<u8>,
    salt: [u8; 32],
    wrap: Sealed,
    data: Zeroizing<[u8; KEY_LEN]>,
    items: Vec<(Label, Secret)>,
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
    format!("{HEADER}\ncred {}\nsalt {}\n", hex(cred), hex(salt)).into_bytes()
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
    if lines[0].1 != HEADER {
        return Err(StoreError::Format);
    }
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
    let mut items: Vec<(Label, Sealed)> = Vec::new();
    for &(_, line) in &lines[4..lines.len() - 1] {
        let f = fields(line, "item", 4)?;
        let kind = Kind::from_word(&f[0]).ok_or(StoreError::Format)?;
        let target = String::from_utf8(unhex(&f[1])?).map_err(|_| StoreError::Format)?;
        let label = Label::new(kind, &target).map_err(|_| StoreError::Format)?;
        let sealed = Sealed { nonce: unhex_fixed(&f[2])?, ct: unhex(&f[3])? };
        if sealed.ct.len() < TAG_LEN + PAD || !(sealed.ct.len() - TAG_LEN).is_multiple_of(PAD) {
            return Err(StoreError::Format);
        }
        if items.iter().any(|(l, _)| *l == label) {
            return Err(StoreError::Format);
        }
        items.push((label, sealed));
    }
    Ok(Store { text, body, cred, salt, wrap, items, mac })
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
        self.items.iter().map(|(l, _)| l.clone()).collect()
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
        for (label, sealed) in &self.items {
            let plain = open(&item_key, label.to_string().as_bytes(), sealed)?.ok_or(StoreError::Changed)?;
            items.push((label.clone(), unpadded(&plain)?));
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
        self.items.iter().map(|(l, _)| l.clone()).collect()
    }

    pub fn add(&mut self, label: Label, secret: Secret) {
        match self.items.iter_mut().find(|(l, _)| *l == label) {
            Some(item) => item.1 = secret,
            None => self.items.push((label, secret)),
        }
    }

    pub fn remove(&mut self, label: &Label) -> bool {
        let before = self.items.len();
        self.items.retain(|(l, _)| l != label);
        self.items.len() != before
    }

    #[cfg(test)]
    pub fn get(&self, label: &Label) -> Option<Secret> {
        self.items.iter().find(|(l, _)| l == label).map(|(_, s)| s.copy())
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
        for (label, secret) in &self.items {
            let plain = padded(secret.expose())?;
            let sealed = seal(&item_key, label.to_string().as_bytes(), &plain)?;
            out.push_str(&format!(
                "item {} {} {} {}\n",
                label.kind.word(),
                hex(label.target.as_bytes()),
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
            u.add(label(l), Secret::new(s.as_bytes().to_vec()));
        }
        u.save(path).expect("saved")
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
            (4, 4, StoreError::Changed),
            (4, 3, StoreError::Changed),
            (5, 4, StoreError::Changed),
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
                matches!(e, Some(StoreError::Changed | StoreError::Format | StoreError::WrongKey)),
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
        u.add(label("sudo alice@server1"), Secret::new(b"new".to_vec()));
        assert_eq!(u.labels().len(), 2);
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
        let ct_len = |l: &str| l.split(' ').nth(4).expect("ct").len();
        assert_eq!(ct_len(items[0]), ct_len(items[1]));
        haetty_testkit::remove_dir_all(&d);
    }

    #[test]
    fn the_store_lives_in_the_state_folder() {
        assert_eq!(Store::path().file_name().and_then(|n| n.to_str()), Some("keychain.txt"));
        assert!(Store::path().starts_with(haetty_proto::paths::state_dir()));
    }
}
