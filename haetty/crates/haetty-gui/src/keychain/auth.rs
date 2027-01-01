use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use super::Secret;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AuthError {
    Unavailable,
    Refused,
    TimedOut,
    NoHmacSecret,
    Failed(String),
}

impl std::fmt::Display for AuthError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            AuthError::Unavailable => f.write_str("no security key support on this system"),
            AuthError::Refused => f.write_str("cancelled, or the key was not touched"),
            AuthError::TimedOut => f.write_str("no answer in time"),
            AuthError::NoHmacSecret => f.write_str("the security key gave no hmac-secret value"),
            AuthError::Failed(why) => write!(f, "the security key call failed: {why}"),
        }
    }
}

#[derive(Clone, Default)]
pub struct Cancel {
    pub(super) cancelled: Arc<AtomicBool>,
    pub(super) id: Arc<std::sync::Mutex<Option<[u8; 16]>>>,
}

impl Cancel {
    pub fn is_cancelled(&self) -> bool {
        self.cancelled.load(Ordering::SeqCst)
    }

    pub fn cancel(&self) {
        self.cancelled.store(true, Ordering::SeqCst);
        let id = *self.id.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(id) = id {
            stop(&id);
        }
    }
}

#[cfg(windows)]
fn stop(id: &[u8; 16]) {
    super::webauthn::cancel_operation(id);
}

#[cfg(not(windows))]
fn stop(_id: &[u8; 16]) {}

pub trait Authenticator: Send {
    fn available(&self) -> bool;
    fn make(&mut self, hwnd: isize, cancel: &Cancel) -> Result<Vec<u8>, AuthError>;
    fn derive(&mut self, cred: &[u8], salt: &[u8; 32], hwnd: isize, cancel: &Cancel) -> Result<Secret, AuthError>;
}

pub struct Unavailable;

impl Authenticator for Unavailable {
    fn available(&self) -> bool {
        false
    }

    fn make(&mut self, _hwnd: isize, _cancel: &Cancel) -> Result<Vec<u8>, AuthError> {
        Err(AuthError::Unavailable)
    }

    fn derive(&mut self, _cred: &[u8], _salt: &[u8; 32], _hwnd: isize, _cancel: &Cancel) -> Result<Secret, AuthError> {
        Err(AuthError::Unavailable)
    }
}

#[cfg(windows)]
pub fn platform() -> Box<dyn Authenticator> {
    let w = super::webauthn::WebAuthn;
    if w.available() {
        Box::new(w)
    } else {
        Box::new(Unavailable)
    }
}

#[cfg(not(windows))]
pub fn platform() -> Box<dyn Authenticator> {
    Box::new(Unavailable)
}

#[cfg(test)]
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum FakeAnswer {
    Give,
    Refuse,
    TimeOut,
    NoHmacSecret,
    WaitForCancel,
}

#[cfg(test)]
pub struct Fake {
    device: [u8; 32],
    pub answer: FakeAnswer,
    pub calls: Arc<std::sync::atomic::AtomicUsize>,
}

#[cfg(test)]
impl Fake {
    pub fn new() -> Fake {
        Fake::device(b"haetty test device one")
    }

    pub fn device(seed: &[u8]) -> Fake {
        let d = ring::digest::digest(&ring::digest::SHA256, seed);
        let mut device = [0u8; 32];
        device.copy_from_slice(d.as_ref());
        Fake { device, answer: FakeAnswer::Give, calls: Arc::default() }
    }

    pub fn answering(mut self, answer: FakeAnswer) -> Fake {
        self.answer = answer;
        self
    }

    fn gesture(&self, cancel: &Cancel) -> Result<(), AuthError> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        match self.answer {
            FakeAnswer::Give => Ok(()),
            FakeAnswer::Refuse => Err(AuthError::Refused),
            FakeAnswer::TimeOut => Err(AuthError::TimedOut),
            FakeAnswer::NoHmacSecret => Err(AuthError::NoHmacSecret),
            FakeAnswer::WaitForCancel => {
                let end = std::time::Instant::now() + std::time::Duration::from_secs(30);
                while !cancel.is_cancelled() && std::time::Instant::now() < end {
                    std::thread::sleep(std::time::Duration::from_millis(5));
                }
                Err(AuthError::Refused)
            }
        }
    }
}

#[cfg(test)]
impl Authenticator for Fake {
    fn available(&self) -> bool {
        true
    }

    fn make(&mut self, _hwnd: isize, cancel: &Cancel) -> Result<Vec<u8>, AuthError> {
        self.gesture(cancel)?;
        let mut id = vec![0u8; 64];
        ring::rand::SecureRandom::fill(&ring::rand::SystemRandom::new(), &mut id)
            .map_err(|_| AuthError::Failed("no random bytes".into()))?;
        Ok(id)
    }

    fn derive(&mut self, cred: &[u8], salt: &[u8; 32], _hwnd: isize, cancel: &Cancel) -> Result<Secret, AuthError> {
        self.gesture(cancel)?;
        let key = ring::hmac::Key::new(ring::hmac::HMAC_SHA256, &self.device);
        let mut ctx = ring::hmac::Context::with_key(&key);
        ctx.update(cred);
        ctx.update(salt);
        Ok(Secret::new(ctx.sign().as_ref().to_vec()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_unavailable_backend_says_so_and_refuses_every_call() {
        let mut u = Unavailable;
        let c = Cancel::default();
        assert!(!u.available());
        assert_eq!(u.make(0, &c).err(), Some(AuthError::Unavailable));
        assert_eq!(u.derive(b"id", &[0; 32], 0, &c).err(), Some(AuthError::Unavailable));
    }

    #[cfg(not(windows))]
    #[test]
    fn off_windows_the_platform_backend_is_not_available() {
        let mut p = platform();
        assert!(!p.available());
        assert_eq!(p.make(0, &Cancel::default()).err(), Some(AuthError::Unavailable));
    }

    #[test]
    fn the_fake_gives_the_same_value_for_the_same_cred_and_salt_only() {
        let c = Cancel::default();
        let mut a = Fake::new();
        let cred = a.make(0, &c).expect("a cred");
        assert_eq!(cred.len(), 64);
        let one = a.derive(&cred, &[1; 32], 0, &c).expect("a value");
        let two = a.derive(&cred, &[1; 32], 0, &c).expect("a value");
        let other_salt = a.derive(&cred, &[2; 32], 0, &c).expect("a value");
        let other_device = Fake::device(b"another").derive(&cred, &[1; 32], 0, &c).expect("a value");
        assert!(one.expose() == two.expose());
        assert!(one.expose() != other_salt.expose());
        assert!(one.expose() != other_device.expose());
        assert_eq!(a.calls.load(Ordering::SeqCst), 4);
    }

    #[test]
    fn the_fake_refuses_times_out_and_waits_for_a_cancel_when_told() {
        let c = Cancel::default();
        assert_eq!(Fake::new().answering(FakeAnswer::Refuse).make(0, &c).err(), Some(AuthError::Refused));
        assert_eq!(Fake::new().answering(FakeAnswer::TimeOut).make(0, &c).err(), Some(AuthError::TimedOut));
        let waiting = c.clone();
        let t = std::thread::spawn(move || Fake::new().answering(FakeAnswer::WaitForCancel).make(0, &waiting).err());
        std::thread::sleep(std::time::Duration::from_millis(50));
        c.cancel();
        assert!(c.is_cancelled());
        assert_eq!(t.join().expect("the fake's thread"), Some(AuthError::Refused));
    }
}
