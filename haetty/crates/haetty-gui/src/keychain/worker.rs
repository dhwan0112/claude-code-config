use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::Arc;
use std::time::Duration;

use super::auth::{AuthError, Authenticator, Cancel};
use super::store::{HostKey, Label, Store, StoreError};
use super::Secret;

pub enum Job {
    Make,
    Add { label: Label, secret: Secret, key: Option<HostKey> },
    Bind { label: Label, key: HostKey },
    Remove { label: Label },
    Use { label: Label, with: Box<dyn FnOnce(Secret, Option<HostKey>) + Send> },
}

pub struct Outcome {
    pub labels: Vec<Label>,
    pub result: Result<&'static str, String>,
}

pub struct Worker {
    cancel: Cancel,
    running: Arc<AtomicBool>,
}

fn run(
    job: Job,
    auth: &mut dyn Authenticator,
    hwnd: isize,
    path: &Path,
    cancel: &Cancel,
) -> Result<&'static str, StoreError> {
    match job {
        Job::Make => {
            if Store::load(path)?.is_some() {
                return Err(StoreError::Exists);
            }
            Store::create(auth, hwnd, cancel)?.save(path)?;
            Ok("made")
        }
        Job::Add { label, secret, key } => {
            let store = Store::load(path)?.ok_or(StoreError::Missing)?;
            if !label.storable(key.is_some()) {
                return Err(StoreError::Label);
            }
            if label.has_host() && key.is_none() {
                return Err(StoreError::NoKey);
            }
            let mut open = store.unlock(auth, hwnd, cancel)?;
            open.add(label, secret, key)?;
            open.save(path)?;
            Ok("saved")
        }
        Job::Bind { label, key } => {
            let store = Store::load(path)?.ok_or(StoreError::Missing)?;
            if !store.labels().contains(&label) {
                return Err(StoreError::NoSuchItem);
            }
            if label.place().is_none() {
                return Err(StoreError::Label);
            }
            let mut open = store.unlock(auth, hwnd, cancel)?;
            open.bind(&label, key)?;
            open.save(path)?;
            Ok("bound")
        }
        Job::Remove { label } => {
            let store = Store::load(path)?.ok_or(StoreError::Missing)?;
            if !store.labels().contains(&label) {
                return Err(StoreError::NoSuchItem);
            }
            let mut open = store.unlock(auth, hwnd, cancel)?;
            if !open.remove(&label) {
                return Err(StoreError::NoSuchItem);
            }
            open.save(path)?;
            Ok("removed")
        }
        Job::Use { label, with } => {
            let store = Store::load(path)?.ok_or(StoreError::Missing)?;
            if !store.labels().contains(&label) {
                return Err(StoreError::NoSuchItem);
            }
            let (value, key) = store.unlock(auth, hwnd, cancel)?.take(&label).ok_or(StoreError::NoSuchItem)?;
            if cancel.is_cancelled() {
                return Err(StoreError::Auth(AuthError::Refused));
            }
            with(value, key);
            Ok("used")
        }
    }
}

impl Worker {
    pub fn start(
        job: Job,
        mut auth: Box<dyn Authenticator>,
        hwnd: isize,
        path: PathBuf,
        timeout: Duration,
        done: impl FnOnce(Outcome) + Send + 'static,
    ) -> Worker {
        let cancel = Cancel::default();
        let running = Arc::new(AtomicBool::new(true));
        let timed_out = Arc::new(AtomicBool::new(false));
        let (finished, wait) = mpsc::channel::<()>();
        {
            let cancel = cancel.clone();
            let timed_out = timed_out.clone();
            std::thread::spawn(move || {
                if let Err(RecvTimeoutError::Timeout) = wait.recv_timeout(timeout) {
                    timed_out.store(true, Ordering::SeqCst);
                    cancel.cancel();
                }
            });
        }
        {
            let cancel = cancel.clone();
            let running = running.clone();
            std::thread::spawn(move || {
                let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    run(job, auth.as_mut(), hwnd, &path, &cancel)
                }));
                drop(finished);
                let result = match result {
                    Ok(Ok(word)) => Ok(word),
                    Ok(Err(StoreError::Auth(_))) if timed_out.load(Ordering::SeqCst) => {
                        Err(StoreError::Auth(AuthError::TimedOut).to_string())
                    }
                    Ok(Err(e)) => Err(e.to_string()),
                    Err(_) => Err("the store's worker failed".to_string()),
                };
                let labels = Store::load(&path).ok().flatten().map(|s| s.labels()).unwrap_or_default();
                running.store(false, Ordering::SeqCst);
                done(Outcome { labels, result });
            });
        }
        Worker { cancel, running }
    }

    pub fn cancel(&self) {
        self.cancel.cancel();
    }

    pub fn is_running(&self) -> bool {
        self.running.load(Ordering::SeqCst)
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        if self.is_running() {
            self.cancel.cancel();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::keychain::{Fake, FakeAnswer};

    const LONG: Duration = Duration::from_secs(120);

    fn outcome(job: Job, fake: Fake, path: &Path, timeout: Duration) -> (Worker, mpsc::Receiver<Outcome>) {
        let (tx, rx) = mpsc::channel();
        let w = Worker::start(job, Box::new(fake), 0, path.to_path_buf(), timeout, move |o| {
            let _ = tx.send(o);
        });
        (w, rx)
    }

    fn finish(job: Job, fake: Fake, path: &Path) -> Outcome {
        let (_w, rx) = outcome(job, fake, path, LONG);
        rx.recv_timeout(Duration::from_secs(20)).expect("the worker's outcome")
    }

    fn label(text: &str) -> Label {
        Label::parse(text).expect("a valid label")
    }

    #[test]
    fn the_worker_makes_adds_replaces_and_removes_with_the_fake() {
        let d = haetty_testkit::run_dir("keychain-worker-complete");
        let path = d.join("keychain.txt");

        let o = finish(Job::Remove { label: label("sudo a@b") }, Fake::new(), &path);
        assert_eq!(o.result, Err(StoreError::Missing.to_string()));

        let o = finish(Job::Make, Fake::new(), &path);
        assert_eq!(o.result, Ok("made"));
        assert!(o.labels.is_empty());

        let o = finish(Job::Make, Fake::new(), &path);
        assert_eq!(o.result, Err(StoreError::Exists.to_string()));

        let add = |l: &str, s: &str| Job::Add {
            label: label(l),
            secret: Secret::new(s.as_bytes().to_vec()),
            key: Some(host_key(1)),
        };
        assert_eq!(finish(add("sudo alice@server1", "one"), Fake::new(), &path).result, Ok("saved"));
        let o = finish(add("ssh bob@pauli", "two"), Fake::new(), &path);
        assert_eq!(o.result, Ok("saved"));
        assert_eq!(o.labels, vec![label("sudo alice@server1"), label("ssh bob@pauli")]);
        assert_eq!(finish(add("sudo alice@server1", "three"), Fake::new(), &path).labels.len(), 2);

        let fake = Fake::new();
        let calls = fake.calls.clone();
        let o = finish(Job::Remove { label: label("sudo nobody@server1") }, fake, &path);
        assert_eq!(o.result, Err(StoreError::NoSuchItem.to_string()));
        assert_eq!(calls.load(Ordering::SeqCst), 0);

        let o = finish(Job::Remove { label: label("ssh bob@pauli") }, Fake::new(), &path);
        assert_eq!(o.result, Ok("removed"));
        assert_eq!(o.labels, vec![label("sudo alice@server1")]);

        let o = finish(add("ssh carol@kramers", "x"), Fake::device(b"another key"), &path);
        assert_eq!(o.result, Err(StoreError::WrongKey.to_string()));
        assert_eq!(o.labels, vec![label("sudo alice@server1")]);

        let store = Store::load(&path).ok().flatten().expect("the store");
        let open = store.unlock(&mut Fake::new(), 0, &Cancel::default()).expect("unlocked");
        assert!(open.get(&label("sudo alice@server1")).expect("the item").expose() == b"three");
        haetty_testkit::remove_dir_all(&d);
    }

    #[test]
    fn the_worker_hands_an_item_s_value_to_the_job_s_own_function_and_to_nothing_else() {
        let d = haetty_testkit::run_dir("keychain-worker-use");
        let path = d.join("keychain.txt");
        let (got, seen) = mpsc::channel::<(Vec<u8>, std::thread::ThreadId)>();
        let using = |l: &str| {
            let got = got.clone();
            let with = Box::new(move |s: Secret, _: Option<HostKey>| {
                let _ = got.send((s.expose().to_vec(), std::thread::current().id()));
            });
            Job::Use { label: label(l), with }
        };

        assert_eq!(
            finish(using("sudo alice@server1"), Fake::new(), &path).result,
            Err(StoreError::Missing.to_string())
        );
        assert_eq!(finish(Job::Make, Fake::new(), &path).result, Ok("made"));
        let add = Job::Add {
            label: label("sudo alice@server1"),
            secret: Secret::new(b"fake-value-one".to_vec()),
            key: Some(host_key(1)),
        };
        assert_eq!(finish(add, Fake::new(), &path).result, Ok("saved"));

        let fake = Fake::new();
        let calls = fake.calls.clone();
        let o = finish(using("sudo nobody@server1"), fake, &path);
        assert_eq!(o.result, Err(StoreError::NoSuchItem.to_string()));
        assert_eq!(calls.load(Ordering::SeqCst), 0, "the key is not asked for an item that is not there");

        for (fake, why) in [
            (Fake::new().answering(FakeAnswer::Refuse), StoreError::Auth(AuthError::Refused)),
            (Fake::device(b"another key"), StoreError::WrongKey),
        ] {
            assert_eq!(finish(using("sudo alice@server1"), fake, &path).result, Err(why.to_string()));
        }
        assert!(seen.try_recv().is_err(), "no value without the key's answer");

        let o = finish(using("sudo alice@server1"), Fake::new(), &path);
        assert_eq!((o.result, o.labels), (Ok("used"), vec![label("sudo alice@server1")]));
        let (value, thread) = seen.try_recv().expect("the value, before the outcome");
        assert!(value == b"fake-value-one" && thread != std::thread::current().id());
        assert!(seen.try_recv().is_err(), "once");

        let (w, rx) =
            outcome(using("sudo alice@server1"), Fake::new().answering(FakeAnswer::WaitForCancel), &path, LONG);
        w.cancel();
        let o = rx.recv_timeout(Duration::from_secs(20)).expect("the worker's outcome");
        assert_eq!(o.result, Err(AuthError::Refused.to_string()));
        assert!(seen.try_recv().is_err(), "a cancelled request to the key hands nothing over");
        haetty_testkit::remove_dir_all(&d);
    }

    fn host_key(fill: u8) -> HostKey {
        let mut blob = vec![0, 0, 0, 11];
        blob.extend_from_slice(b"ssh-ed25519");
        blob.extend_from_slice(&[0, 0, 0, 32]);
        blob.extend_from_slice(&[fill; 32]);
        HostKey::new("ssh-ed25519", blob).expect("a host key")
    }

    #[test]
    fn the_worker_stores_a_host_key_with_an_item_binds_one_later_and_hands_it_over_with_the_value() {
        let d = haetty_testkit::run_dir("keychain-worker-bind");
        let path = d.join("keychain.txt");
        let bound = |path: &Path| Store::load(path).ok().flatten().expect("the store").items();
        let value = |s: &str| Secret::new(s.as_bytes().to_vec());
        assert_eq!(finish(Job::Make, Fake::new(), &path).result, Ok("made"));

        let add = Job::Add { label: label("sudo alice@server1:22"), secret: value("one"), key: Some(host_key(1)) };
        let o = finish(add, Fake::new(), &path);
        assert_eq!((o.result, o.labels), (Ok("saved"), vec![label("sudo alice@server1")]), "stored without :22");
        super::super::store::add_open_at(&path, &mut Fake::new(), label("ssh bob@pauli:2222"), value("two"));
        assert_eq!(bound(&path), vec![(label("sudo alice@server1"), true), (label("ssh bob@pauli:2222"), false)]);

        for (job, why) in [
            (Job::Add { label: label("sudo alice@a,b"), secret: value("x"), key: None }, StoreError::Label),
            (Job::Add { label: label("sudo carol@server1"), secret: value("x"), key: None }, StoreError::NoKey),
            (Job::Add { label: label("passphrase k"), secret: value("x"), key: Some(host_key(1)) }, StoreError::Label),
            (Job::Bind { label: label("ssh nobody@pauli"), key: host_key(1) }, StoreError::NoSuchItem),
        ] {
            let fake = Fake::new();
            let calls = fake.calls.clone();
            assert_eq!(finish(job, fake, &path).result, Err(why.to_string()));
            assert_eq!(calls.load(Ordering::SeqCst), 0, "refused before the key is asked");
        }

        let bind = || Job::Bind { label: label("ssh bob@pauli:2222"), key: host_key(2) };
        let refused = finish(bind(), Fake::new().answering(FakeAnswer::Refuse), &path);
        assert_eq!(refused.result, Err(AuthError::Refused.to_string()));
        assert_eq!(bound(&path)[1], (label("ssh bob@pauli:2222"), false), "nothing is bound without the key's answer");
        assert_eq!(finish(bind(), Fake::new(), &path).result, Ok("bound"));
        assert_eq!(bound(&path)[1], (label("ssh bob@pauli:2222"), true));

        let (got, seen) = mpsc::channel::<(Vec<u8>, Option<HostKey>)>();
        for (name, secret, key) in
            [("sudo alice@server1", "one", host_key(1)), ("ssh bob@pauli:2222", "two", host_key(2))]
        {
            let got = got.clone();
            let with = Box::new(move |s: Secret, k: Option<HostKey>| {
                let _ = got.send((s.expose().to_vec(), k));
            });
            assert_eq!(finish(Job::Use { label: label(name), with }, Fake::new(), &path).result, Ok("used"));
            assert!(seen.try_recv().expect("handed over") == (secret.as_bytes().to_vec(), Some(key)), "{name}");
        }
        haetty_testkit::remove_dir_all(&d);
    }

    #[test]
    fn the_worker_honours_a_cancel() {
        let d = haetty_testkit::run_dir("keychain-worker-cancel");
        let path = d.join("keychain.txt");
        let (w, rx) = outcome(Job::Make, Fake::new().answering(FakeAnswer::WaitForCancel), &path, LONG);
        std::thread::sleep(Duration::from_millis(100));
        assert!(w.is_running());
        assert!(rx.try_recv().is_err());
        w.cancel();
        let o = rx.recv_timeout(Duration::from_secs(20)).expect("the worker's outcome");
        assert_eq!(o.result, Err(AuthError::Refused.to_string()));
        assert!(!w.is_running());
        assert!(!path.exists());
        haetty_testkit::remove_dir_all(&d);
    }

    #[test]
    fn the_worker_cancels_the_call_when_the_wait_ends() {
        let d = haetty_testkit::run_dir("keychain-worker-timeout");
        let path = d.join("keychain.txt");
        let (_w, rx) =
            outcome(Job::Make, Fake::new().answering(FakeAnswer::WaitForCancel), &path, Duration::from_millis(100));
        let o = rx.recv_timeout(Duration::from_secs(20)).expect("the worker's outcome");
        assert_eq!(o.result, Err(AuthError::TimedOut.to_string()));
        assert!(!path.exists());
        haetty_testkit::remove_dir_all(&d);
    }

    #[test]
    fn dropping_a_running_worker_cancels_it() {
        let d = haetty_testkit::run_dir("keychain-worker-drop");
        let path = d.join("keychain.txt");
        let (w, rx) = outcome(Job::Make, Fake::new().answering(FakeAnswer::WaitForCancel), &path, LONG);
        drop(w);
        let o = rx.recv_timeout(Duration::from_secs(20)).expect("the worker's outcome");
        assert_eq!(o.result, Err(AuthError::Refused.to_string()));
        haetty_testkit::remove_dir_all(&d);
    }
}
