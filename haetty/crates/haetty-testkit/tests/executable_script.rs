#![cfg(unix)]

use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

#[test]
fn a_script_made_while_other_threads_start_programs_always_starts() {
    let dir = haetty_testkit::run_dir("executable-script-stress");
    let stop = Arc::new(AtomicBool::new(false));
    let spawners: Vec<_> = (0..4)
        .map(|_| {
            let stop = stop.clone();
            std::thread::spawn(move || {
                while !stop.load(Ordering::Relaxed) {
                    let _ = Command::new("/bin/true").stdout(Stdio::null()).status();
                }
            })
        })
        .collect();
    let makers: Vec<_> = (0..4)
        .map(|t| {
            let dir = dir.clone();
            std::thread::spawn(move || {
                (0..150)
                    .filter_map(|i| {
                        let path = dir.join(format!("script-{t}-{i}"));
                        haetty_testkit::executable_script(&path, "#!/bin/sh\necho ran\n");
                        Command::new(&path).output().err().map(|e| format!("{}: {e}", path.display()))
                    })
                    .collect::<Vec<_>>()
            })
        })
        .collect();
    let failures: Vec<String> = makers.into_iter().flat_map(|m| m.join().unwrap()).collect();
    stop.store(true, Ordering::Relaxed);
    for s in spawners {
        s.join().unwrap();
    }
    assert!(failures.is_empty(), "{} of 600 failed to start: {:?}", failures.len(), failures.first());
    let out = Command::new(dir.join("script-0-0")).output().unwrap();
    assert_eq!(String::from_utf8_lossy(&out.stdout), "ran\n");
    assert!(!dir.join("script-0-0.src").exists());
    haetty_testkit::remove_dir_all(&dir);
}
