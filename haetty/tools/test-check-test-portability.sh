#!/usr/bin/env bash
# Self-test of tools/check-test-portability.py on sources written into the test run: the mistakes of 2026-12-02 that
# b1939be fixed are found (RULES #140, #141) — a path between quotes in a format! string holding JSON, in a
# #[cfg(test)] module and in a tests/ file, and claude_integration on a shell session in a tests/ file — and their
# corrected forms are not; and a shell started from a test without haetty_testkit::isolated (RULES #151). The two tests/ cases are the ones a Windows path's backslashes hid from the check itself.
#   HAETTY_TEST_TMP=/tmp/haetty-test tools/test-check-test-portability.sh
#   HAETTY_PYTHON: the Python 3 to run the check with (default python3; tools\gate.ps1 passes the one it found)
here=$(cd "$(dirname "$0")" && pwd)
. "$here/../scripts/test-guard.sh"; haetty_guard_init HAETTY_TEST_TMP || exit 3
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
