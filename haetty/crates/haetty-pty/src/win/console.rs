use std::time::Duration;

use windows_sys::Win32::Foundation::{SetHandleInformation, HANDLE_FLAG_INHERIT};

use super::*;

pub struct Console {
    pc: PseudoConsole,
    describe: String,
}

impl Console {
    pub fn open(size: PtySize, opts: &PtyOptions) -> io::Result<(Console, File, File)> {
        let api = ConPtyApi::load(opts)?;
        let (mut in_r, mut in_w) = pipe()?;
        let (mut out_r, mut out_w) = pipe()?;
        let flags = api.flags(opts);
        let mut hpc: Hpcon = 0;
        let hr = unsafe { (api.create)(coord(size), in_r.0, out_w.0, flags, &mut hpc) };
        if hr < 0 {
            return Err(io::Error::other(format!("CreatePseudoConsole failed: HRESULT {hr:#x}")));
        }
        let describe = format!("conpty {} flags={flags:#x}", api.origin);
        let pc = PseudoConsole { hpc, api, job: None, end: None };
        in_r.take_and_close();
        out_w.take_and_close();
        let reader = unsafe { File::from_raw_handle(out_r.take() as RawHandle) };
        let writer = unsafe { File::from_raw_handle(in_w.take() as RawHandle) };
        Ok((Console { pc, describe }, reader, writer))
    }

    pub fn describe(&self) -> &str {
        &self.describe
    }

    pub fn start(&self, spec: &CommandSpec) -> io::Result<Piped> {
        let env = merged_env(&spec.env);
        let program = resolve_program_in(&spec.program, &env, spec.cwd.as_deref())?;
        let _alone = crate::starting();
        let (mut in_r, mut in_w) = pipe()?;
        let (mut out_r, mut out_w) = pipe()?;
        let (mut err_r, mut err_w) = pipe()?;
        let theirs = [in_r.0, out_w.0, err_w.0];
        for h in theirs {
            if unsafe { SetHandleInformation(h, HANDLE_FLAG_INHERIT, HANDLE_FLAG_INHERIT) } == 0 {
                return Err(last_error("SetHandleInformation"));
            }
        }
        let started = create_process(spec, &env, &program, self.pc.hpc, None, Some(theirs));
        in_r.take_and_close();
        out_w.take_and_close();
        err_w.take_and_close();
        Ok(Piped {
            program: ConsoleProgram(started?),
            stdin: unsafe { File::from_raw_handle(in_w.take() as RawHandle) },
            stdout: unsafe { File::from_raw_handle(out_r.take() as RawHandle) },
            stderr: unsafe { File::from_raw_handle(err_r.take() as RawHandle) },
        })
    }
}

pub struct Piped {
    pub program: ConsoleProgram,
    pub stdin: File,
    pub stdout: File,
    pub stderr: File,
}

pub struct ConsoleProgram(WinChild);

impl ConsoleProgram {
    pub fn pid(&self) -> u32 {
        self.0.pid
    }

    pub fn end(&self, wait: Duration) -> bool {
        unsafe { TerminateProcess(self.0.process, 1) };
        self.gone_within(wait)
    }

    pub fn gone_within(&self, wait: Duration) -> bool {
        let ms = u32::try_from(wait.as_millis()).unwrap_or(INFINITE - 1).min(INFINITE - 1);
        unsafe { WaitForSingleObject(self.0.process, ms) == WAIT_OBJECT_0 }
    }

    pub fn exit_code(&self) -> Option<u32> {
        if !self.gone_within(Duration::ZERO) {
            return None;
        }
        self.0.exit_code().ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Arc, Mutex};
    use std::time::{Instant, SystemTime};

    use haetty_testkit::fake;
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, GetProcessHandleCount};

    const ALONE: &str = "HAETTY_TEST_CONSOLES_ALONE";
    const QUESTION: &str = "passphrase for key";

    #[derive(Clone)]
    struct Shown(Arc<Mutex<Vec<u8>>>, Arc<AtomicBool>);

    impl Shown {
        fn of(mut console: File) -> Shown {
            let shown = Shown(Arc::new(Mutex::new(Vec::new())), Arc::new(AtomicBool::new(false)));
            let (seen, ended) = (shown.0.clone(), shown.1.clone());
            std::thread::spawn(move || {
                let mut buf = [0u8; 4096];
                while let Ok(n @ 1..) = console.read(&mut buf) {
                    seen.lock().unwrap().extend_from_slice(&buf[..n]);
                }
                ended.store(true, Ordering::SeqCst);
            });
            shown
        }

        fn times(&self, text: &str) -> usize {
            let (seen, text) = (plain(&self.0.lock().unwrap()), plain(text.as_bytes()));
            seen.windows(text.len()).filter(|w| *w == text.as_slice()).count()
        }

        fn shows(&self, text: &str, times: usize, seconds: u64) -> bool {
            let end = Instant::now() + Duration::from_secs(seconds);
            while self.times(text) < times {
                if Instant::now() >= end {
                    return false;
                }
                std::thread::sleep(Duration::from_millis(10));
            }
            true
        }

        fn dump(&self) -> String {
            self.0.lock().unwrap().escape_ascii().to_string()
        }
    }

    fn plain(bytes: &[u8]) -> Vec<u8> {
        let mut out = Vec::with_capacity(bytes.len());
        let mut i = 0;
        while i < bytes.len() {
            match (bytes[i], bytes.get(i + 1)) {
                (0x1b, Some(b'[')) => {
                    i += 2;
                    while i < bytes.len() && !(0x40..=0x7e).contains(&bytes[i]) {
                        i += 1;
                    }
                    i += 1;
                }
                (0x1b, Some(b']')) => {
                    i += 2;
                    while i < bytes.len() && bytes[i] != 0x07 && !(bytes[i] == 0x1b && bytes.get(i + 1) == Some(&b'\\'))
                    {
                        i += 1;
                    }
                    i += if bytes.get(i) == Some(&0x1b) { 2 } else { 1 };
                }
                (0x1b, _) => i += 2,
                (b, _) if b <= b' ' || b == 0x7f => i += 1,
                (b, _) => {
                    out.push(b);
                    i += 1;
                }
            }
        }
        out
    }

    fn next(from: &File, count: usize, seconds: u64) -> Option<Vec<u8>> {
        let mut from = from.try_clone().unwrap();
        let (got, wait) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let mut bytes = vec![0u8; count];
            let mut have = 0;
            while have < count {
                match from.read(&mut bytes[have..]) {
                    Ok(n @ 1..) => have += n,
                    _ => break,
                }
            }
            bytes.truncate(have);
            let _ = got.send(bytes);
        });
        wait.recv_timeout(Duration::from_secs(seconds)).ok()
    }

    fn hosts(dir: &Path) -> [PtyOptions; 2] {
        let own = PtyOptions { conpty_sideload: false, conpty_embedded: false, ..PtyOptions::default() };
        let shipped =
            PtyOptions { conpty_sideload: false, conpty_dir: Some(dir.join("conpty")), ..PtyOptions::default() };
        [own, shipped]
    }

    struct Ending(ConsoleProgram);

    impl std::ops::Deref for Ending {
        type Target = ConsoleProgram;

        fn deref(&self) -> &ConsoleProgram {
            &self.0
        }
    }

    impl Drop for Ending {
        fn drop(&mut self) {
            self.0.end(Duration::from_secs(10));
        }
    }

    struct Started {
        program: Ending,
        stdin: File,
        stdout: File,
        stderr: File,
    }

    fn start(console: &Console, spec: &CommandSpec) -> Started {
        let Piped { program, stdin, stdout, stderr } = console.start(spec).unwrap();
        Started { program: Ending(program), stdin, stdout, stderr }
    }

    fn not_asked(shown: &Shown, exe: &Path, program: &ConsoleProgram, started: SystemTime) -> String {
        let waited = Instant::now();
        let came = if shown.shows(QUESTION, 1, 60) {
            format!("came {:?} after the 20 s", waited.elapsed())
        } else {
            "did not come within 80 s".to_string()
        };
        let note = PathBuf::from(format!("{}.{}.found", exe.display(), program.pid()));
        let written =
            std::fs::metadata(&note).and_then(|m| m.modified()).ok().map(|t| match t.duration_since(started) {
                Ok(after) => format!("{after:?} after the start"),
                Err(before) => format!("{:?} before the start", before.duration()),
            });
        format!(
            "{came}: gone={} exit={:?} found={:?} written {written:?} output ended={} running here={:?} shown={}",
            program.gone_within(Duration::ZERO),
            program.exit_code(),
            fake::asking_found(exe, program.pid()),
            shown.1.load(Ordering::SeqCst),
            haetty_testkit::platform::started_by(std::process::id()),
            shown.dump()
        )
    }

    fn handles() -> u32 {
        let mut count = 0u32;
        assert_ne!(unsafe { GetProcessHandleCount(GetCurrentProcess(), &mut count) }, 0, "GetProcessHandleCount");
        count
    }

    #[test]
    fn a_program_on_a_console_is_asked_there_and_keeps_its_pipes() {
        let dir = haetty_testkit::run_dir("console-asks");
        let exe = dir.join("asking.exe");
        fake::asking(&exe);
        for (k, opts) in hosts(&dir).iter().enumerate() {
            let (console, out, mut keys) = Console::open(PtySize::cells(200, 30), opts).unwrap();
            assert_eq!(
                crate::is_system_console_host(console.describe()),
                k == 0 || !cfg!(feature = "embedded-conpty"),
                "{}",
                console.describe()
            );
            let shown = Shown::of(out);
            let spec = CommandSpec::new(&exe).args([
                "--secret",
                "open sesame",
                "--before",
                "A host asks.\\n",
                "--tries",
                "2",
                "--prompt",
                "Enter passphrase {n} for key: ",
            ]);
            let Started { program, mut stdin, stdout, stderr: _stderr } = start(&console, &spec);
            let host = console.describe().to_string();
            assert!(
                shown.shows("passphrase 1 for key", 1, 20),
                "{host}: the question is on the console: gone={} shown={}",
                program.gone_within(Duration::ZERO),
                shown.dump()
            );
            let found = fake::asking_found(&exe, program.pid()).expect("the program wrote what it found");
            assert_eq!(
                found.split(" window=").next(),
                Some(format!("std=3,3,3 console={}", program.pid()).as_str()),
                "{host}: its standard handles are the three pipes, and it is alone on its console (this process is \
                 not on it)"
            );
            assert!(!found.ends_with("window=visible"), "{host}: the console shows no window: {found}");
            keys.write_all(b"not it\r").unwrap();
            assert!(
                shown.shows("passphrase 2 for key", 1, 20),
                "{host}: a wrong answer is asked for again: gone={} shown={}",
                program.gone_within(Duration::ZERO),
                shown.dump()
            );
            keys.write_all(b"open sesX\x7fame\r").unwrap();
            assert_eq!(
                next(&stdout, 10, 20).as_deref(),
                Some(b"LOGGED-IN\n".as_slice()),
                "{host}: the keys reached the program, a taken-back one too, and nothing of the question or the \
                 answer came before its own first bytes on its standard output"
            );
            stdin.write_all(b"over the pipes\n").unwrap();
            assert_eq!(next(&stdout, 15, 20).as_deref(), Some(b"over the pipes\n".as_slice()), "{host}");
            assert!(program.exit_code().is_none(), "{host}: it runs while its standard input is open");
            drop(stdin);
            assert!(program.gone_within(Duration::from_secs(20)), "{host}: the end of its input ends it");
            assert_eq!(program.exit_code(), Some(0), "{host}");
            assert_eq!(shown.times("host asks."), 1, "{host}");
        }
        haetty_testkit::remove_dir_all(&dir);
    }

    #[test]
    fn a_program_ended_by_its_handle_is_gone_at_once_and_its_pipes_end() {
        let dir = haetty_testkit::run_dir("console-ends");
        let exe = dir.join("asking.exe");
        fake::asking(&exe);
        for opts in hosts(&dir).iter() {
            for wait_for_the_question in [true, false] {
                let (console, out, _keys) = Console::open(PtySize::cells(200, 30), opts).unwrap();
                let shown = Shown::of(out);
                let started = SystemTime::now();
                let Started { program, stdin: _stdin, stdout, stderr } = start(
                    &console,
                    &CommandSpec::new(&exe).args(["--secret", "s", "--prompt", "passphrase for key: ", "--slow", "30"]),
                );
                let host = console.describe().to_string();
                if wait_for_the_question && !shown.shows(QUESTION, 1, 20) {
                    panic!("{host}: the question {}", not_asked(&shown, &exe, &program, started));
                }
                let asked = Instant::now();
                assert!(program.end(Duration::from_secs(10)), "{host}: ended by its handle");
                let took = asked.elapsed();
                assert_eq!(program.exit_code(), Some(1), "{host}");
                assert_eq!(next(&stdout, 1, 10), Some(vec![]), "{host}: its standard output ends with it");
                assert_eq!(next(&stderr, 1, 10), Some(vec![]), "{host}: and its standard error");
                assert!(took < Duration::from_secs(2), "{host}: {took:?}");
                drop(console);
            }
        }
        haetty_testkit::remove_dir_all(&dir);
    }

    struct Ended<'a>(Vec<std::process::Child>, &'a NoneLeft);

    impl Drop for Ended<'_> {
        fn drop(&mut self) {
            for child in &mut self.0 {
                let _ = child.kill();
                let _ = child.wait();
            }
            self.1 .0.lock().unwrap_or_else(|p| p.into_inner()).append(&mut self.0);
        }
    }

    struct NoneLeft(Mutex<Vec<std::process::Child>>);

    impl Drop for NoneLeft {
        fn drop(&mut self) {
            let held = std::mem::take(self.0.get_mut().unwrap_or_else(|p| p.into_inner()));
            let mine: Vec<u32> = held.iter().map(std::process::Child::id).collect();
            let mut left = haetty_testkit::platform::started_by(std::process::id());
            left.retain(|(pid, _)| mine.contains(pid));
            println!("programs started beside: {}, left: {}", mine.len(), left.len());
            assert!(left.is_empty() || std::thread::panicking(), "still running: {left:?}");
        }
    }

    struct StopAtEnd<'a>(&'a AtomicBool);

    impl Drop for StopAtEnd<'_> {
        fn drop(&mut self) {
            self.0.store(true, Ordering::SeqCst);
        }
    }

    #[test]
    fn a_program_started_at_the_same_time_does_not_keep_the_link_open() {
        use crate::SpawnSerial;
        let dir = haetty_testkit::run_dir("console-link-held");
        let exe = dir.join("asking.exe");
        fake::asking(&exe);
        let stays = std::path::PathBuf::from(std::env::var_os("SystemRoot").unwrap()).join("System32").join("ping.exe");
        const BESIDE: usize = 3;
        const EACH: usize = 12;
        const BESIDE_LIVES_S: &str = "180";
        const CLOSES_WITHIN_S: u64 = 60;
        let mut slowest = Duration::ZERO;
        let [own, _] = hosts(&dir);
        let none_left = NoneLeft(Mutex::new(Vec::new()));
        for round in 0..60 {
            let (console, out, _keys) = Console::open(PtySize::cells(120, 30), &own).unwrap();
            let _shown = Shown::of(out);
            let spec =
                CommandSpec::new(&exe).args(["--secret", "s", "--prompt", "passphrase for key: ", "--slow", "30"]);
            let stop = AtomicBool::new(false);
            let under_way = std::sync::Barrier::new(BESIDE + 1);
            std::thread::scope(|threads| {
                for _ in 0..BESIDE {
                    threads.spawn(|| {
                        let mut kept = Ended(Vec::new(), &none_left);
                        under_way.wait();
                        while kept.0.len() < EACH && !stop.load(Ordering::SeqCst) {
                            let mut other = std::process::Command::new(&stays);
                            other
                                .args(["-n", BESIDE_LIVES_S, "127.0.0.1"])
                                .stdin(std::process::Stdio::null())
                                .stdout(std::process::Stdio::null())
                                .stderr(std::process::Stdio::null());
                            kept.0.push(other.spawn_serial().unwrap());
                        }
                        while !stop.load(Ordering::SeqCst) {
                            std::thread::sleep(Duration::from_millis(5));
                        }
                    });
                }
                let _stop = StopAtEnd(&stop);
                under_way.wait();
                let Piped { program, stdin: _stdin, stdout, stderr } = console.start(&spec).unwrap();
                assert!(program.end(Duration::from_secs(10)), "round {round}: ended by its handle");
                let asked = Instant::now();
                assert_eq!(next(&stdout, 1, CLOSES_WITHIN_S), Some(vec![]), "round {round}: its output ends with it");
                assert_eq!(next(&stderr, 1, CLOSES_WITHIN_S), Some(vec![]), "round {round}: and its error");
                slowest = slowest.max(asked.elapsed());
            });
            drop(console);
        }
        println!("the slowest end of the link: {slowest:?}");
        drop(none_left);
        haetty_testkit::remove_dir_all(&dir);
    }

    #[test]
    fn a_console_start_waits_for_a_start_that_is_under_way() {
        let dir = haetty_testkit::run_dir("console-start-waits");
        let exe = dir.join("asking.exe");
        fake::asking(&exe);
        let [own, _] = hosts(&dir);
        let (console, out, _keys) = Console::open(PtySize::cells(120, 30), &own).unwrap();
        let _shown = Shown::of(out);
        let spec = CommandSpec::new(&exe).args(["--secret", "s", "--slow", "30"]);
        let under_way = crate::starting();
        let (told, heard) = std::sync::mpsc::channel();
        let starter = std::thread::spawn(move || {
            let piped = console.start(&spec).unwrap();
            told.send(()).unwrap();
            (console, piped)
        });
        assert!(heard.recv_timeout(Duration::from_millis(500)).is_err(), "it started inside another start's moment");
        drop(under_way);
        heard.recv_timeout(Duration::from_secs(30)).unwrap();
        let (_console, Piped { program, .. }) = starter.join().unwrap();
        assert!(program.end(Duration::from_secs(10)));
        haetty_testkit::remove_dir_all(&dir);
    }

    #[test]
    fn opens_and_closes_consoles_in_a_row() {
        let Some(dir) = std::env::var_os(ALONE).map(PathBuf::from) else { return };
        let exe = dir.join("asking.exe");
        let me = std::process::id();
        let mut slowest = Duration::ZERO;
        let mut before = 0;
        for (k, opts) in hosts(&dir).iter().enumerate() {
            for round in 0..31 {
                if round == 1 {
                    before = handles();
                }
                let (console, out, keys) = Console::open(PtySize::cells(200, 30), opts).unwrap();
                let shown = Shown::of(out);
                let started = SystemTime::now();
                let Started { program, .. } = start(&console, &CommandSpec::new(&exe).args(["--secret", "s"]));
                if round % 3 == 0 {
                    if !shown.shows(QUESTION, 1, 20) {
                        panic!("host {k} round {round}: the question {}", not_asked(&shown, &exe, &program, started));
                    }
                } else {
                    std::thread::sleep(Duration::from_millis([0u64, 4, 8, 12, 16, 20, 25, 30, 40, 60][round % 10]));
                }
                let asked = Instant::now();
                assert!(program.end(Duration::from_secs(10)), "host {k} round {round}");
                slowest = slowest.max(asked.elapsed());
                drop(keys);
                drop(console);
            }
            let end = Instant::now() + Duration::from_secs(30);
            let mut left = haetty_testkit::platform::started_by(me);
            while !left.is_empty() && Instant::now() < end {
                std::thread::sleep(Duration::from_millis(200));
                left = haetty_testkit::platform::started_by(me);
            }
            assert!(left.is_empty(), "host {k}: left behind: {left:?}");
            let after = handles();
            println!("host {k}: 30 consoles; handles {before} before, {after} after; the slowest end {slowest:?}");
            assert!(after <= before + 8, "host {k}: handles {before} before, {after} after");
        }
    }

    #[test]
    fn consoles_opened_and_closed_in_a_row_leave_nothing() {
        let dir = haetty_testkit::run_dir("console-row");
        fake::asking(&dir.join("asking.exe"));
        let mut alone = std::process::Command::new(std::env::current_exe().unwrap());
        alone
            .args(["--exact", "win::console::tests::opens_and_closes_consoles_in_a_row", "--nocapture"])
            .env(ALONE, &dir)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped());
        let out = haetty_testkit::platform::starting(|| alone.spawn()).and_then(|c| c.wait_with_output()).unwrap();
        let said = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
        assert!(out.status.success(), "{said}");
        let rows: Vec<&str> = said.lines().filter(|l| l.contains("30 consoles")).collect();
        for row in &rows {
            println!("{row}");
        }
        assert_eq!(rows.len(), 2, "{said}");
        haetty_testkit::remove_dir_all(&dir);
    }
}
