use std::io;
use std::process::{Child, Command};
use std::sync::{Mutex, MutexGuard};

static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

pub struct Starting {
    _held: MutexGuard<'static, ()>,
}

pub fn starting() -> Starting {
    Starting { _held: ONE_AT_A_TIME.lock().unwrap_or_else(|p| p.into_inner()) }
}

pub trait SpawnSerial {
    fn spawn_serial(&mut self) -> io::Result<Child>;
}

impl SpawnSerial for Command {
    fn spawn_serial(&mut self) -> io::Result<Child> {
        #[cfg(any(windows, target_os = "macos"))]
        let _alone = starting();
        self.spawn()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Arc;
    use std::time::Duration;

    #[test]
    fn two_starts_never_overlap() {
        let inside = Arc::new(AtomicUsize::new(0));
        let worst = Arc::new(AtomicUsize::new(0));
        let threads: Vec<_> = (0..4)
            .map(|_| {
                let (inside, worst) = (inside.clone(), worst.clone());
                std::thread::spawn(move || {
                    for _ in 0..50 {
                        let _alone = starting();
                        let now = inside.fetch_add(1, Ordering::SeqCst) + 1;
                        worst.fetch_max(now, Ordering::SeqCst);
                        std::thread::sleep(Duration::from_micros(200));
                        inside.fetch_sub(1, Ordering::SeqCst);
                    }
                })
            })
            .collect();
        for t in threads {
            t.join().unwrap();
        }
        assert_eq!(worst.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn a_start_waits_while_another_is_in_its_moment() {
        let held = starting();
        let (told, heard) = std::sync::mpsc::channel();
        let waiting = std::thread::spawn(move || {
            let _alone = starting();
            told.send(()).unwrap();
        });
        assert!(heard.recv_timeout(Duration::from_millis(300)).is_err());
        drop(held);
        heard.recv_timeout(Duration::from_secs(30)).unwrap();
        waiting.join().unwrap();
    }

    #[test]
    fn a_panic_in_a_start_does_not_lock_the_others_out() {
        let broke = std::thread::spawn(|| {
            let _alone = starting();
            panic!("a start that fails");
        });
        assert!(broke.join().is_err());
        let _alone = starting();
    }

    #[cfg(unix)]
    #[test]
    fn spawn_serial_starts_the_program() {
        let mut child = Command::new("sh").args(["-c", "exit 3"]).spawn_serial().unwrap();
        assert_eq!(child.wait().unwrap().code(), Some(3));
    }
}
