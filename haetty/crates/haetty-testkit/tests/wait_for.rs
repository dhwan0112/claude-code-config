use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use haetty_testkit::{wait_for, wait_until};

#[test]
fn a_wait_ends_at_the_event_however_late_it_comes() {
    let flag = Arc::new(AtomicBool::new(false));
    let set = flag.clone();
    let late = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(300));
        set.store(true, Ordering::SeqCst);
    });
    let t = Instant::now();
    let seen = wait_for("the flag", Duration::from_secs(30), || flag.load(Ordering::SeqCst).then_some(7));
    assert_eq!(seen, 7);
    assert!(t.elapsed() >= Duration::from_millis(250) && t.elapsed() < Duration::from_secs(5), "{:?}", t.elapsed());
    late.join().unwrap();
}

#[test]
fn a_wait_that_never_sees_its_event_fails_naming_it_after_the_limit() {
    let t = Instant::now();
    let failed =
        std::panic::catch_unwind(|| wait_until("a thing that never happens", Duration::from_millis(200), || false));
    let text = *failed.expect_err("the wait must fail").downcast::<String>().expect("a formatted message");
    assert!(text.contains("a thing that never happens") && text.contains("200ms"), "{text}");
    assert!(t.elapsed() >= Duration::from_millis(200) && t.elapsed() < Duration::from_secs(10), "{:?}", t.elapsed());
}
