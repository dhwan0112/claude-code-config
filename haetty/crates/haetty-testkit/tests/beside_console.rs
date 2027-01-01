#![cfg(windows)]

use std::time::Duration;

use haetty_testkit::beside::{ran_beside_console, MARK_ENV};

const LIMIT: Duration = Duration::from_secs(60);

fn in_the_copy() -> bool {
    std::env::var_os(MARK_ENV).is_some()
}

#[test]
fn the_copy_runs_in_the_run_folder_beside_the_console_program() {
    let built = std::env::current_exe().unwrap();
    if ran_beside_console("the_copy_runs_in_the_run_folder_beside_the_console_program", LIMIT) {
        assert!(!built.with_file_name("haetty-headless.exe").exists(), "nothing is put beside {}", built.display());
        return;
    }
    let me = std::env::current_exe().unwrap();
    let dir = me.parent().unwrap();
    assert!(dir.join("haetty-headless.exe").is_file(), "{}", me.display());
    assert_eq!(std::env::var_os("HAETTY_TEST_TMP").as_deref(), Some(dir.as_os_str()));
    assert!(haetty_testkit::root().starts_with(dir), "the copy's own files stay in the same run folder");
}

#[test]
#[should_panic(expected = "the copy did not run exactly one test")]
fn a_name_that_no_test_has_is_a_failure() {
    ran_beside_console("no_test_has_this_name", LIMIT);
}

#[test]
fn fails_only_in_a_copy() {
    assert!(!in_the_copy(), "asked for");
}

#[test]
#[should_panic(expected = "fails_only_in_a_copy failed in its copy")]
fn a_failure_in_the_copy_is_a_failure() {
    ran_beside_console("fails_only_in_a_copy", LIMIT);
}

#[test]
fn sleeps_only_in_a_copy() {
    if in_the_copy() {
        std::thread::sleep(LIMIT);
    }
}

#[test]
#[should_panic(expected = "its copy was still running after 2s")]
fn a_copy_past_its_limit_is_ended_and_is_a_failure() {
    ran_beside_console("sleeps_only_in_a_copy", Duration::from_secs(2));
}
