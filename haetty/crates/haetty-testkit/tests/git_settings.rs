use std::process::Command;

const INSIDE: &str = "HAETTY_TEST_GIT_SETTINGS_FROM_OUTSIDE";

fn autocrlf(dir: &std::path::Path) -> String {
    let out = Command::new("git").arg("-C").arg(dir).args(["config", "core.autocrlf"]).output().unwrap();
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

#[test]
fn inside_a_process_that_was_given_git_settings() {
    if std::env::var_os(INSIDE).is_none() {
        return;
    }
    let dir = haetty_testkit::run_dir("git-settings");
    assert!(Command::new("git").arg("-C").arg(&dir).args(["init", "-q"]).status().unwrap().success());
    assert!(Command::new("git")
        .arg("-C")
        .arg(&dir)
        .args(["config", "core.autocrlf", "input"])
        .status()
        .unwrap()
        .success());
    println!("the repository's own setting: {}", autocrlf(&dir));
    haetty_testkit::remove_dir_all(&dir);
}

#[test]
fn git_settings_from_outside_do_not_reach_a_test_s_repository() {
    if !Command::new("git").arg("--version").output().is_ok_and(|o| o.status.success()) {
        return;
    }
    for given in [
        &[("GIT_CONFIG_PARAMETERS", "'core.autocrlf=false'")][..],
        &[("GIT_CONFIG_COUNT", "1"), ("GIT_CONFIG_KEY_0", "core.autocrlf"), ("GIT_CONFIG_VALUE_0", "false")][..],
    ] {
        let out = Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "inside_a_process_that_was_given_git_settings", "--nocapture"])
            .env(INSIDE, "1")
            .envs(given.iter().copied())
            .output()
            .unwrap();
        let said = String::from_utf8_lossy(&out.stdout);
        assert!(out.status.success(), "{said}{}", String::from_utf8_lossy(&out.stderr));
        assert!(said.contains("the repository's own setting: input"), "{given:?}: {said}");
    }
}
