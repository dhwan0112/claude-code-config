#!/usr/bin/env bash
here=$(cd "$(dirname "$0")" && pwd)
. "$here/../scripts/test-guard.sh"
for v in $(git rev-parse --local-env-vars); do unset "$v"; done
unset HAETTY_PROJ HAETTY_HEAVY_SLOT HAETTY_GATE_INNER HAETTY_TEST_TMP_MAX_MB HAETTY_KEEP_HOURS HAETTY_KEEP_RUN HAETTY_RUN HAETTY_REFERENCE_DIR
haetty_guard_init HAETTY_TEST_TMP || exit 3
py=${HAETTY_PYTHON:-python3}
pass=0 fail=0 n=0
ok() { if [ "$1" = 1 ]; then pass=$((pass + 1)); echo "PASS $2"; else fail=$((fail + 1)); echo "FAIL $2"; fi; }
judge() {
  n=$((n + 1))
  local root=$HAETTY_RUN/case$n rc
  mkdir -p "$root/$(dirname "$4")" && cat > "$root/$4"
  $py -I "$here/check-test-portability.py" "$root" > "$HAETTY_RUN/out" 2>&1
  rc=$?
  ok "$([ $rc = "$1" ] && grep -q -- "$2" "$HAETTY_RUN/out" && echo 1 || echo 0)" "exit $rc: $3"
}
judge 1 'correct.rs:6: json-path: "{ps}" is a path' "a path between quotes in JSON, in a #[cfg(test)] module" crates/haetty-cc/src/correct.rs <<'EOF'
#[cfg(test)]
mod tests {
    fn a_write_is_found_by_its_path() {
        let path = dir.join("a.txt");
        let ps = path.to_str().unwrap().to_string();
        let w = format!(r#"{{"file_path":"{ps}","content":"x"}}"#);
        assert!(feed_with(&mut s, &[tool("PostToolUse", "Write", "w1", &w)], &reader).is_empty());
    }
}
EOF
judge 1 'tests/hooks.rs:4: json-path: "{ps}" is a path' "the same in a tests/ file" crates/haetty-cc/tests/hooks.rs <<'EOF'
fn a_hook_reports_the_file() {
    let path = dir.join("a.txt");
    let ps = path.to_str().unwrap().to_string();
    let w = format!(r#"{{"file_path":"{ps}","content":"x"}}"#);
}
EOF
judge 1 'tests/daemon.rs:3: shell-claude: claude_integration on a shell session (corrections_reach_the_claude_state)' "claude_integration on a shell session, in a tests/ file" crates/haetty-daemon/tests/daemon.rs <<'EOF'
fn corrections_reach_the_claude_state() {
    let mut sp = spec("sleep 30");
    sp.claude_integration = true;
    let id = ctl.create(sp).unwrap();
}
EOF
judge 0 'test portability: 0 found' "the path written with {ps:?}" crates/haetty-cc/tests/hooks.rs <<'EOF'
fn a_hook_reports_the_file() {
    let path = dir.join("a.txt");
    let ps = path.to_str().unwrap().to_string();
    let w = format!(r#"{{"file_path":{ps:?},"content":"x"}}"#);
}
EOF
judge 0 'test portability: 0 found' "claude_integration on a program named claude (a fake)" crates/haetty-daemon/tests/daemon.rs <<'EOF'
fn integrated(dir: &Path) -> SessionSpec {
    let fake = fake::named(dir, "claude");
    let mut sp = spec(&fake);
    sp.claude_integration = true;
    sp
}
EOF
judge 0 'test portability: 0 found' "claude_integration on a shell session, Unix only" crates/haetty-daemon/tests/daemon.rs <<'EOF'
#[cfg(unix)]
#[test]
fn corrections_reach_the_claude_state() {
    let mut sp = spec("sleep 30");
    sp.claude_integration = true;
    let id = ctl.create(sp).unwrap();
}
EOF
judge 0 'test portability: 0 found' "claude_integration on a shell session whose every test runs beside a console (haetty_testkit::beside)" crates/haetty-daemon/tests/deliver.rs <<'EOF'
fn ran_in_a_copy(test: &str) -> bool {
    #[cfg(windows)]
    return haetty_testkit::beside::ran_beside_console(test, LIMIT);
    #[cfg(unix)]
    false
}
fn shell_tab() -> CreateSpec {
    let mut sp = spec("sleep 60");
    sp.claude_integration = true;
    sp
}
fn tab_of(gui: &Client) -> String {
    gui.create(shell_tab()).unwrap()
}
#[test]
fn a_message_waits() {
    if ran_in_a_copy("a_message_waits") {
        return;
    }
    let tab = gui.create(shell_tab()).unwrap();
}
#[test]
fn through_a_helper() {
    if ran_in_a_copy("through_a_helper") {
        return;
    }
    let tab = tab_of(&gui);
}
#[test]
fn only_on_unix() {
    #[cfg(unix)]
    {
        let tab = tab_of(&gui);
    }
}
EOF
judge 1 'tests/deliver.rs:9: shell-claude: claude_integration on a shell session (shell_tab); not run beside a console: through_a_helper' "the same with one test that reaches the shell tab through a helper and does not run beside a console" crates/haetty-daemon/tests/deliver.rs <<'EOF'
fn ran_in_a_copy(test: &str) -> bool {
    #[cfg(windows)]
    return haetty_testkit::beside::ran_beside_console(test, LIMIT);
    #[cfg(unix)]
    false
}
fn shell_tab() -> CreateSpec {
    let mut sp = spec("sleep 60");
    sp.claude_integration = true;
    sp
}
fn tab_of(gui: &Client) -> String {
    gui.create(shell_tab()).unwrap()
}
#[test]
fn a_message_waits() {
    if ran_in_a_copy("a_message_waits") {
        return;
    }
    let tab = gui.create(shell_tab()).unwrap();
}
#[test]
fn through_a_helper() {
    let tab = tab_of(&gui);
}
#[test]
fn only_on_unix() {
    #[cfg(unix)]
    {
        let tab = tab_of(&gui);
    }
}
EOF
judge 1 'tests/deliver.rs:9: shell-claude: claude_integration on a shell session (a_message_waits); not run beside a console: a_message_waits' "the integration set in a test's own body, the helper for the console in the file and not called" crates/haetty-daemon/tests/deliver.rs <<'EOF'
fn ran_in_a_copy(test: &str) -> bool {
    haetty_testkit::beside::ran_beside_console(test, LIMIT)
}
#[test]
fn a_message_waits() {
    let _ = ran_in_a_copy;
    let mut sp = spec("sleep 60");
    let dir = tmp("waits");
    sp.claude_integration = true;
}
EOF
judge 1 'tests/deliver.rs:6: shell-claude: claude_integration on a shell session (shell_tab)' "the helper for the console in the file, and no test seen to reach the shell tab" crates/haetty-daemon/tests/deliver.rs <<'EOF'
fn ran_in_a_copy(test: &str) -> bool {
    haetty_testkit::beside::ran_beside_console(test, LIMIT)
}
fn shell_tab() -> CreateSpec {
    let mut sp = spec("sleep 60");
    sp.claude_integration = true;
    sp
}
EOF
judge 1 'tests/deliver.rs:9: shell-claude: claude_integration on a shell session (shell_tab); not run beside a console: a_message_waits' "the answer of the helper for the console is not used, so the test goes on outside its copy" crates/haetty-daemon/tests/deliver.rs <<'EOF'
fn ran_in_a_copy(test: &str) -> bool {
    #[cfg(windows)]
    return haetty_testkit::beside::ran_beside_console(test, LIMIT);
    #[cfg(unix)]
    false
}
fn shell_tab() -> CreateSpec {
    let mut sp = spec("sleep 60");
    sp.claude_integration = true;
    sp
}
#[test]
fn another_test() {
    if ran_in_a_copy("another_test") {
        return;
    }
    let tab = gui.create(shell_tab()).unwrap();
}
#[test]
fn a_message_waits() {
    ran_in_a_copy("a_message_waits");
    let tab = gui.create(shell_tab()).unwrap();
}
EOF
judge 1 'tests/deliver.rs:9: shell-claude: claude_integration on a shell session (shell_tab); not run beside a console: a_message_waits' "another test's name is handed to the helper: the copy would run that one and this test never" crates/haetty-daemon/tests/deliver.rs <<'EOF'
fn ran_in_a_copy(test: &str) -> bool {
    #[cfg(windows)]
    return haetty_testkit::beside::ran_beside_console(test, LIMIT);
    #[cfg(unix)]
    false
}
fn shell_tab() -> CreateSpec {
    let mut sp = spec("sleep 60");
    sp.claude_integration = true;
    sp
}
#[test]
fn another_test() {
    if ran_in_a_copy("another_test") {
        return;
    }
    let tab = gui.create(shell_tab()).unwrap();
}
#[test]
fn a_message_waits() {
    if ran_in_a_copy("another_test") {
        return;
    }
    let tab = gui.create(shell_tab()).unwrap();
}
EOF
judge 1 'tests/deliver.rs:9: shell-claude: claude_integration on a shell session (shell_tab); not run beside a console: a_message_waits' "the call stands only in a comment" crates/haetty-daemon/tests/deliver.rs <<'EOF'
fn ran_in_a_copy(test: &str) -> bool {
    #[cfg(windows)]
    return haetty_testkit::beside::ran_beside_console(test, LIMIT);
    #[cfg(unix)]
    false
}
fn shell_tab() -> CreateSpec {
    let mut sp = spec("sleep 60");
    sp.claude_integration = true;
    sp
}
#[test]
fn another_test() {
    if ran_in_a_copy("another_test") {
        return;
    }
    let tab = gui.create(shell_tab()).unwrap();
}
#[test]
fn a_message_waits() {
    // if ran_in_a_copy("a_message_waits") { return; }
    let tab = gui.create(shell_tab()).unwrap();
}
EOF
judge 1 'tests/deliver.rs:9: shell-claude: claude_integration on a shell session (shell_tab); not run beside a console: a_message_waits' "the shell tab's function is handed on as a value, and the test does not begin beside a console" crates/haetty-daemon/tests/deliver.rs <<'EOF'
fn ran_in_a_copy(test: &str) -> bool {
    #[cfg(windows)]
    return haetty_testkit::beside::ran_beside_console(test, LIMIT);
    #[cfg(unix)]
    false
}
fn shell_tab() -> CreateSpec {
    let mut sp = spec("sleep 60");
    sp.claude_integration = true;
    sp
}
#[test]
fn another_test() {
    if ran_in_a_copy("another_test") {
        return;
    }
    let tab = gui.create(shell_tab()).unwrap();
}
#[test]
fn a_message_waits() {
    let tabs: Vec<_> = (0..2).map(|_| ()).map(|()| shell_tab).collect();
}
EOF
judge 1 'tests/deliver.rs:9: shell-claude: claude_integration on a shell session (shell_tab); not run beside a console: a_message_waits' "the call is there but not first: a tab is made before it" crates/haetty-daemon/tests/deliver.rs <<'EOF'
fn ran_in_a_copy(test: &str) -> bool {
    #[cfg(windows)]
    return haetty_testkit::beside::ran_beside_console(test, LIMIT);
    #[cfg(unix)]
    false
}
fn shell_tab() -> CreateSpec {
    let mut sp = spec("sleep 60");
    sp.claude_integration = true;
    sp
}
#[test]
fn another_test() {
    if ran_in_a_copy("another_test") {
        return;
    }
    let tab = gui.create(shell_tab()).unwrap();
}
#[test]
fn a_message_waits() {
    let tab = gui.create(shell_tab()).unwrap();
    if ran_in_a_copy("a_message_waits") {
        return;
    }
}
EOF
judge 0 'test portability: 0 found' "the direct form: the test begins with haetty_testkit::beside::ran_beside_console and its own name" crates/haetty-daemon/tests/deliver.rs <<'EOF'
fn ran_in_a_copy(test: &str) -> bool {
    #[cfg(windows)]
    return haetty_testkit::beside::ran_beside_console(test, LIMIT);
    #[cfg(unix)]
    false
}
fn shell_tab() -> CreateSpec {
    let mut sp = spec("sleep 60");
    sp.claude_integration = true;
    sp
}
#[test]
fn another_test() {
    if ran_in_a_copy("another_test") {
        return;
    }
    let tab = gui.create(shell_tab()).unwrap();
}
#[test]
fn a_message_waits() {
    if haetty_testkit::beside::ran_beside_console("a_message_waits", LIMIT) {
        return;
    }
    let tab = gui.create(shell_tab()).unwrap();
}
EOF
judge 1 'tests/deliver.rs:9: shell-claude: claude_integration on a shell session (shell_tab); not run beside a console: a_message_waits' "the direct form with a condition after the call: the test can go on outside its copy" crates/haetty-daemon/tests/deliver.rs <<'EOF'
fn ran_in_a_copy(test: &str) -> bool {
    #[cfg(windows)]
    return haetty_testkit::beside::ran_beside_console(test, LIMIT);
    #[cfg(unix)]
    false
}
fn shell_tab() -> CreateSpec {
    let mut sp = spec("sleep 60");
    sp.claude_integration = true;
    sp
}
#[test]
fn another_test() {
    if ran_in_a_copy("another_test") {
        return;
    }
    let tab = gui.create(shell_tab()).unwrap();
}
#[test]
fn a_message_waits() {
    if haetty_testkit::beside::ran_beside_console("a_message_waits", LIMIT) && slow() {
        return;
    }
    let tab = gui.create(shell_tab()).unwrap();
}
EOF
judge 0 'test portability: 0 found' "the direct form with a limit written as a call" crates/haetty-daemon/tests/deliver.rs <<'EOF'
fn ran_in_a_copy(test: &str) -> bool {
    #[cfg(windows)]
    return haetty_testkit::beside::ran_beside_console(test, LIMIT);
    #[cfg(unix)]
    false
}
fn shell_tab() -> CreateSpec {
    let mut sp = spec("sleep 60");
    sp.claude_integration = true;
    sp
}
#[test]
fn another_test() {
    if ran_in_a_copy("another_test") {
        return;
    }
    let tab = gui.create(shell_tab()).unwrap();
}
#[test]
fn a_message_waits() {
    if haetty_testkit::beside::ran_beside_console("a_message_waits", Duration::from_secs(120)) {
        return;
    }
    let tab = gui.create(shell_tab()).unwrap();
}
EOF
judge 1 'tests/proxy.rs:4: shell-home: a shell started without haetty_testkit::isolated (claude)' "script runs \$SHELL with the real HOME (pauli, 2026-12-12)" crates/haetty-gui/tests/proxy.rs <<'EOF'
impl Setup {
    fn claude(&self, line: &str) -> i32 {
        let mut c = if tty {
            let mut c = Command::new("script");
            c.args(["-qec", line, "/dev/null"]);
            c
        };
        c.output().unwrap().status.code().unwrap_or(-1)
    }
}
EOF
judge 1 'src/cli.rs:5: shell-home: a shell started without haetty_testkit::isolated (completes)' "bash in a #[cfg(test)] module" crates/haetty-gui/src/cli.rs <<'EOF'
#[cfg(test)]
mod tests {
    #[test]
    fn completes() {
        let out = Command::new("bash").arg("-c").arg("true").output().unwrap();
    }
}
EOF
judge 0 'test portability: 0 found' "script with haetty_testkit::isolated" crates/haetty-gui/tests/proxy.rs <<'EOF'
impl Setup {
    fn claude(&self, line: &str) -> i32 {
        let mut c = Command::new("script");
        c.args(["-qec", line, "/dev/null"]);
        haetty_testkit::isolated(&mut c, &self.dir);
        c.output().unwrap().status.code().unwrap_or(-1)
    }
}
EOF
judge 0 'test portability: 0 found' "the program's own shell code outside tests" crates/haetty-gui/src/main.rs <<'EOF'
fn login_shell() {
    let c = Command::new("bash");
}
EOF
echo "TOTAL check-test-portability: $pass passed, $fail failed"
[ $fail = 0 ]
