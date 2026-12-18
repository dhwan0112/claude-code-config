# Tailscale "in use by another account" on the Hosts screen: written, held for the person (2026-12-19)

Row D10 of [2026-12-18-proposals.md](2026-12-18-proposals.md) (source: [2026-12-06-pw5.md](2026-12-06-pw5.md) D10 and
item 9 of [2026-12-06-pw5-reports.md](2026-12-06-pw5-reports.md)). Waiting item 13 in
[../waiting-for-person.md](../waiting-for-person.md) asks the question. The code is written and tested; it is not in
main because the Hosts screen's tailscale line is worded in `docs/design/01-principles-and-outer.md` §2 (DESIGN §2, a
protected area): "`tailscaled not running · start it: sudo systemctl start tailscaled` when the read fails".

## What it does

- When `tailscale status --json` fails and its error text contains "in use by" (tailscaled serves one Windows user at a
  time: "Tailscale already in use by ..."), the line reads `tailscale: in use by another account` instead of "Tailscale
  service not running · start it in an elevated prompt: net start Tailscale", which cannot help. Any other failure reads
  as before. `u` still arms nothing then.
- No reference frame changes: `reftest::reference_frames` passed with the change and no frame file changed (the frames
  show the Running state only).

## Files and functions

- `crates/haetty-gui/src/hosts.rs`: `run_within(c, limit, errors)` (stdout, exit status and, when asked, stderr;
  `output_within` calls it with `false`, so its other callers are unchanged); `status_from` reads the error text and
  sets `Tailnet::in_use` through `tailnet::in_use`. The lint test `a_program_this_crate_starts_gets_no_console_window...`
  accepts `run_within(` next to `output_within(`. Test fakes: `refusing_tailscale(dir, message)` (unix: a script via
  `haetty_testkit::executable_script`; windows: `fake::failing_exe`); `fake_tailscale(dir, None)` uses it.
- `crates/haetty-gui/src/tailnet.rs`: `Tailnet::in_use`, `in_use(error)` (lower-case contains "in use by"),
  `state_line` (the new line when the backend is empty and `in_use`).
- `crates/haetty-gui/src/hostview.rs`, `reftest.rs`: the `Tailnet` literals gain `in_use: false`.
- Test: `hosts::tests::a_service_used_by_another_account_says_so_and_a_stopped_one_still_says_not_running` (a fake that
  exits 1 with "Tailscale already in use by someone, pid 4" gives the new line; a fake with another error still says
  "not running"). Before the change it failed with left "tailscale: tailscaled not running · start it: sudo systemctl
  start tailscaled", right "tailscale: in use by another account".
- Docs to add with it: `docs/code/haetty-gui.md` (`tailnet.rs`: `in_use`; `hosts.rs`: `status_from` reads the error
  text), a CHANGELOG line, the proposals row to "Closed since", and, if the person says it is a DESIGN §2 change,
  the sentence in design/01 §2 in the same commit ("DESIGN §2 change, approved").

## How to rebuild it

Apply the diff below to the tree of the commit that holds this record (`git apply`; it touches only the four files of
`crates/haetty-gui/src/`), then run `cargo test -p haetty-gui --bin haetty`, clippy Linux and
`--target x86_64-pc-windows-gnu`, `cargo fmt --check`.

## Not built

Item 9 of the PW5 reports also proposed a text after a refused change (`Enter runs: tailscale up (in a new tab) · the last
one was not done: its tab says why`). That is a new DESIGN §2 text of the person's; it is not written.

## The code

```diff
diff --git a/haetty/crates/haetty-gui/src/hosts.rs b/haetty/crates/haetty-gui/src/hosts.rs
--- a/haetty/crates/haetty-gui/src/hosts.rs
+++ b/haetty/crates/haetty-gui/src/hosts.rs
@@ -200,21 +200,35 @@ pub(crate) fn without_console_window(c: &mut Command) -> bool {
     false
 }

-pub(crate) fn output_within(mut c: Command, limit: Duration) -> Option<String> {
+pub(crate) fn output_within(c: Command, limit: Duration) -> Option<String> {
+    let (ok, text, _) = run_within(c, limit, false)?;
+    ok.then_some(text)
+}
+
+fn run_within(mut c: Command, limit: Duration, errors: bool) -> Option<(bool, String, String)> {
     without_console_window(&mut c);
-    let mut child = c.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().ok()?;
+    let err = if errors { Stdio::piped() } else { Stdio::null() };
+    let mut child = c.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(err).spawn().ok()?;
     let mut out = child.stdout.take()?;
     let reader = std::thread::spawn(move || {
         let mut s = String::new();
         let _ = out.read_to_string(&mut s);
         s
     });
+    let err_reader = child.stderr.take().map(|mut e| {
+        std::thread::spawn(move || {
+            let mut s = String::new();
+            let _ = e.read_to_string(&mut s);
+            s
+        })
+    });
     let t0 = Instant::now();
     loop {
         match child.try_wait() {
             Ok(Some(st)) => {
                 let text = reader.join().ok()?;
-                return st.success().then_some(text);
+                let err = err_reader.and_then(|r| r.join().ok()).unwrap_or_default();
+                return Some((st.success(), text, err));
             }
             Ok(None) if t0.elapsed() < limit => std::thread::sleep(Duration::from_millis(20)),
             _ => {
@@ -300,8 +314,11 @@ pub fn tailscale_status() -> (Vec<Device>, Option<crate::tailnet::Tailnet>) {
 fn status_from(cmd: &Path) -> (Vec<Device>, crate::tailnet::Tailnet) {
     let mut c = Command::new(cmd);
     c.args(["status", "--json"]);
-    match output_within(c, ASK_FOR) {
-        Some(t) => (parse_tailscale(&t), crate::tailnet::parse(&t).unwrap_or_default()),
+    match run_within(c, ASK_FOR, true) {
+        Some((true, t, _)) => (parse_tailscale(&t), crate::tailnet::parse(&t).unwrap_or_default()),
+        Some((false, _, e)) => {
+            (vec![], crate::tailnet::Tailnet { in_use: crate::tailnet::in_use(&e), ..Default::default() })
+        }
         None => (vec![], Default::default()),
     }
 }
@@ -560,28 +577,46 @@ mod tests {

     #[cfg(unix)]
     fn fake_tailscale(dir: &Path, status: Option<&str>) -> PathBuf {
-        std::fs::create_dir_all(dir).unwrap();
-        let exe = dir.join("tailscale");
-        let script = match status {
+        match status {
             Some(json) => {
+                std::fs::create_dir_all(dir).unwrap();
+                let exe = dir.join("tailscale");
                 std::fs::write(dir.join("status.json"), json).unwrap();
-                format!("#!/bin/sh\ncat '{}'\n", dir.join("status.json").display())
+                let script = format!("#!/bin/sh\ncat '{}'\n", dir.join("status.json").display());
+                haetty_testkit::executable_script(&exe, &script);
+                exe
             }
-            None => format!("#!/bin/sh\necho '{SERVICE_GONE}' >&2\nexit 1\n"),
-        };
-        haetty_testkit::executable_script(&exe, &script);
+            None => refusing_tailscale(dir, SERVICE_GONE),
+        }
+    }
+
+    #[cfg(unix)]
+    fn refusing_tailscale(dir: &Path, message: &str) -> PathBuf {
+        std::fs::create_dir_all(dir).unwrap();
+        let exe = dir.join("tailscale");
+        haetty_testkit::executable_script(&exe, format!("#!/bin/sh\necho '{message}' >&2\nexit 1\n"));
         exe
     }

     #[cfg(windows)]
     fn fake_tailscale(dir: &Path, status: Option<&str>) -> PathBuf {
+        match status {
+            Some(json) => {
+                std::fs::create_dir_all(dir).unwrap();
+                let exe = dir.join("tailscale.exe");
+                std::fs::write(haetty_testkit::check(&exe), haetty_testkit::fake::printing_exe(json)).unwrap();
+                exe
+            }
+            None => refusing_tailscale(dir, SERVICE_GONE),
+        }
+    }
+
+    #[cfg(windows)]
+    fn refusing_tailscale(dir: &Path, message: &str) -> PathBuf {
         std::fs::create_dir_all(dir).unwrap();
         let exe = dir.join("tailscale.exe");
-        let bytes = match status {
-            Some(json) => haetty_testkit::fake::printing_exe(json),
-            None => haetty_testkit::fake::failing_exe(&format!("{SERVICE_GONE}\n")),
-        };
-        std::fs::write(haetty_testkit::check(&exe), bytes).unwrap();
+        std::fs::write(haetty_testkit::check(&exe), haetty_testkit::fake::failing_exe(&format!("{message}\n")))
+            .unwrap();
         exe
     }

@@ -637,6 +672,19 @@ mod tests {
         haetty_testkit::remove_dir_all(&d);
     }

+    #[test]
+    fn a_service_used_by_another_account_says_so_and_a_stopped_one_still_says_not_running() {
+        let d = haetty_testkit::run_dir("hosts-tailscale-in-use");
+        let busy = refusing_tailscale(&d.join("bin-busy"), "Tailscale already in use by someone, pid 4");
+        let (devices, t) = status_from(&busy);
+        assert!(devices.is_empty() && t.backend.is_empty(), "{devices:?} {t:?}");
+        assert_eq!(crate::tailnet::state_line(&t), "tailscale: in use by another account");
+        let other = refusing_tailscale(&d.join("bin-other"), "some other failure");
+        let (_, t) = status_from(&other);
+        assert!(crate::tailnet::state_line(&t).contains("not running"), "{}", crate::tailnet::state_line(&t));
+        haetty_testkit::remove_dir_all(&d);
+    }
+
     #[test]
     fn one_row_per_machine() {
         let devices = parse_tailscale(STATUS);
@@ -784,7 +832,10 @@ mod tests {
                 let name = fn_name(lines[start]).unwrap();
                 let end = (i + 1..lines.len()).find(|&j| fn_name(lines[j]).is_some()).unwrap_or(lines.len());
                 let body = lines[start..end].join("\n");
-                if body.contains("without_console_window(") || body.contains("output_within(") {
+                if body.contains("without_console_window(")
+                    || body.contains("output_within(")
+                    || body.contains("run_within(")
+                {
                     continue;
                 }
                 match not_hidden.iter().find(|(f, n, _)| f == file && *n == name) {
diff --git a/haetty/crates/haetty-gui/src/hostview.rs b/haetty/crates/haetty-gui/src/hostview.rs
--- a/haetty/crates/haetty-gui/src/hostview.rs
+++ b/haetty/crates/haetty-gui/src/hostview.rs
@@ -553,6 +553,7 @@ mod tests {
             backend: "Running".into(),
             exit_node: Some("pauli".into()),
             exit_options: vec!["dirac".into(), "pauli".into()],
+            in_use: false,
         }));
         assert_eq!(texts(&v)[2], "tailscale: Running · exit node pauli");
         assert_eq!(v.key("u", Some("u"), 20), Key::Stay);
diff --git a/haetty/crates/haetty-gui/src/reftest.rs b/haetty/crates/haetty-gui/src/reftest.rs
--- a/haetty/crates/haetty-gui/src/reftest.rs
+++ b/haetty/crates/haetty-gui/src/reftest.rs
@@ -2010,6 +2010,7 @@ fn hosts_sample() -> crate::hostview::HostView {
         backend: "Running".into(),
         exit_node: None,
         exit_options: vec!["dirac".into(), "pauli".into()],
+        in_use: false,
     }));
     v
 }
diff --git a/haetty/crates/haetty-gui/src/tailnet.rs b/haetty/crates/haetty-gui/src/tailnet.rs
--- a/haetty/crates/haetty-gui/src/tailnet.rs
+++ b/haetty/crates/haetty-gui/src/tailnet.rs
@@ -12,6 +12,7 @@ pub struct Tailnet {
     pub backend: String,
     pub exit_node: Option<String>,
     pub exit_options: Vec<String>,
+    pub in_use: bool,
 }

 #[derive(Clone, Debug, PartialEq, Eq)]
@@ -89,7 +90,14 @@ pub fn parse(text: &str) -> Option<Tailnet> {
     Some(t)
 }

+pub fn in_use(error: &str) -> bool {
+    error.to_lowercase().contains("in use by")
+}
+
 pub fn state_line(t: &Tailnet) -> String {
+    if t.backend.is_empty() && t.in_use {
+        return "tailscale: in use by another account".into();
+    }
     if t.backend.is_empty() {
         return if cfg!(windows) {
             "tailscale: Tailscale service not running · start it in an elevated prompt: net start Tailscale".into()
```
