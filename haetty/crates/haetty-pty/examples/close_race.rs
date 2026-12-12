//! What a console closed in its session's first moments leaves behind, on Windows (stage PW5's record). A
//! measurement: the gates build it and never run it.
//!
//! ```text
//! cargo run --release -p haetty-pty --example close_race --target x86_64-pc-windows-gnu -- \
//!     [RUNS] [DELAYS_MS] [WAIT_MS] [each]
//! ```
//! For each delay of DELAYS_MS (comma separated; default 0,5,10,12,15,20,25,30,40,50,75,100) it starts
//! `cmd.exe /c "ping -n 60 127.0.0.1 > nul"` in a session RUNS times (default 10), on Windows' own console host and
//! then on the embedded one, and closes the session's console that long after `haetty_pty::spawn` returned, the way
//! haetty closes a session: a thread reads the output to its end, the input's end goes, the console closes and the
//! session gives its job up. WAIT_MS (default 1000) after each close it looks at what is there. One row per host
//! and delay: `latest ms`, the latest a close really came; `took ms`, the longest a close call took; then the
//! closes by what they left: `ended` (the program was ended by its console's close, 0xC000013A, nothing stays),
//! `not started` (the console was gone before the program had connected to it: 0xC0000142, nothing stays), `close
//! lost` (the program still runs), `child left` (the program ended, and a program it was starting or the console
//! host stays), `other` (another exit code, nothing stays). `each` adds one line per close and names every process
//! that close left, by PID and start time (a FILETIME number).
//!
//! What a close left is ended before the next session starts, through handles this program holds: the session's
//! program, then what that started (a child names a parent whose handle is held, and started after it), then the
//! console host if it has not left by itself within 3 s. The last lines say how many were ended and whether
//! anything this run started still runs (exit code 1 then). A run cut off during a session leaves nothing (the
//! session's job ends it); cut off while a lost close is looked at, it leaves that close's programs (measured once:
//! its `cmd.exe` ended by itself 55 to 60 s later).
//!
//! It sets SEM_FAILCRITICALERRORS in its own error mode, which the session's programs inherit, and refuses to run
//! without it: a program that fails to start then ends with 0xC0000142. Under an error mode without the bit (a
//! haetty started from Explorer) that program waits behind a system "Application Error" dialog instead; this
//! program never shows that dialog and does not measure it. The embedded console host is written to this run's
//! test folder (`HAETTY_TEST_TMP`, default `%PUBLIC%\haetty-test`), never to an installed haetty's. It measures the
//! PTY layer's close in a session's first moments: a close that haetty-core or the daemon holds back, and a
//! program started later in a session's life, are not in it.

#[cfg(not(windows))]
fn main() {
    println!("close_race measures the Windows console host: there is nothing to run on this platform");
}

#[cfg(windows)]
fn main() {
    std::process::exit(measure::run());
}

#[cfg(windows)]
mod measure {
    use std::collections::BTreeMap;
    use std::ffi::OsString;
    use std::io::Read;
    use std::os::windows::ffi::OsStringExt;
    use std::path::Path;
    use std::time::{Duration, Instant};

    use haetty_pty::{CommandSpec, PtyOptions, PtySize, Spawned};
    use windows_sys::Win32::Foundation::{CloseHandle, BOOL, FILETIME, HANDLE, INVALID_HANDLE_VALUE, WAIT_OBJECT_0};
    use windows_sys::Win32::System::Threading::{
        GetCurrentProcess, GetCurrentProcessId, GetProcessTimes, OpenProcess, TerminateProcess, WaitForSingleObject,
        PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE, PROCESS_TERMINATE,
    };

    const USAGE: &str = "usage: close_race [RUNS] [DELAYS_MS] [WAIT_MS] [each]   \
                         (defaults: 10  0,5,10,12,15,20,25,30,40,50,75,100  1000); it sets \
                         SEM_FAILCRITICALERRORS for itself and its sessions' programs, so a program that fails to \
                         start ends with 0xC0000142 and the case of a system error dialog is not measured";
    const DELAYS_MS: &str = "0,5,10,12,15,20,25,30,40,50,75,100";
    const PROGRAM: &str = "ping -n 60 127.0.0.1 > nul";
    const ENDED_BY_ITS_CONSOLE: u32 = 0xC000_013A;
    const NOT_STARTED: u32 = 0xC000_0142;
    const SEM_FAILCRITICALERRORS: u32 = 0x1;
    const TH32CS_SNAPPROCESS: u32 = 0x2;
    const CONSOLE_HOSTS: [&str; 2] = ["conhost.exe", "OpenConsole.exe"];
    const A_HOST_LEAVES_BY_ITSELF_WITHIN_MS: u32 = 3000;
    const AN_ENDED_PROCESS_IS_GONE_WITHIN_MS: u32 = 5000;
    const ROUNDS_OF_ENDING: usize = 5;

    #[derive(Clone, Copy, PartialEq)]
    enum Class {
        Ended,
        NotStarted,
        CloseLost,
        ChildLeft,
        Other,
    }

    const COLUMNS: [(Class, &str); 5] = [
        (Class::Ended, "ended"),
        (Class::NotStarted, "not started"),
        (Class::CloseLost, "close lost"),
        (Class::ChildLeft, "child left"),
        (Class::Other, "other"),
    ];

    #[repr(C)]
    struct ProcessEntry {
        size: u32,
        usage: u32,
        pid: u32,
        default_heap: usize,
        module: u32,
        threads: u32,
        parent: u32,
        priority: i32,
        flags: u32,
        exe: [u16; 260],
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn GetErrorMode() -> u32;
        fn SetErrorMode(mode: u32) -> u32;
        fn CreateToolhelp32Snapshot(flags: u32, pid: u32) -> HANDLE;
        fn Process32FirstW(snapshot: HANDLE, entry: *mut ProcessEntry) -> BOOL;
        fn Process32NextW(snapshot: HANDLE, entry: *mut ProcessEntry) -> BOOL;
    }

    struct Listed {
        pid: u32,
        parent: u32,
        name: String,
    }

    fn listed() -> Vec<Listed> {
        let snapshot = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) };
        assert_ne!(snapshot, INVALID_HANDLE_VALUE, "no process list: what is left cannot be told");
        let mut all = Vec::new();
        let mut entry: ProcessEntry = unsafe { std::mem::zeroed() };
        entry.size = std::mem::size_of::<ProcessEntry>() as u32;
        let mut more = unsafe { Process32FirstW(snapshot, &mut entry) };
        while more != 0 {
            let name = &entry.exe[..entry.exe.iter().position(|c| *c == 0).unwrap_or(entry.exe.len())];
            let name = OsString::from_wide(name).to_string_lossy().into_owned();
            all.push(Listed { pid: entry.pid, parent: entry.parent, name });
            more = unsafe { Process32NextW(snapshot, &mut entry) };
        }
        unsafe { CloseHandle(snapshot) };
        assert!(!all.is_empty(), "an empty process list: what is left cannot be told");
        all
    }

    fn started(process: HANDLE) -> Option<u64> {
        let mut times = [FILETIME { dwLowDateTime: 0, dwHighDateTime: 0 }; 4];
        let t = times.as_mut_ptr();
        let ok = unsafe { GetProcessTimes(process, t, t.add(1), t.add(2), t.add(3)) };
        (ok != 0).then(|| (u64::from(times[0].dwHighDateTime) << 32) | u64::from(times[0].dwLowDateTime))
    }

    struct Process {
        pid: u32,
        started: u64,
        name: String,
        handle: HANDLE,
    }

    impl Process {
        fn open(pid: u32, name: &str) -> Option<Process> {
            let access = PROCESS_SYNCHRONIZE | PROCESS_TERMINATE | PROCESS_QUERY_LIMITED_INFORMATION;
            let handle = unsafe { OpenProcess(access, 0, pid) };
            if handle.is_null() {
                return None;
            }
            let mut process = Process { pid, started: 0, name: name.to_owned(), handle };
            process.started = started(handle)?;
            Some(process)
        }

        fn runs(&self) -> bool {
            !self.ends_within(0)
        }

        fn ends_within(&self, milliseconds: u32) -> bool {
            unsafe { WaitForSingleObject(self.handle, milliseconds) == WAIT_OBJECT_0 }
        }

        fn ended_here(&self) -> bool {
            self.runs()
                && unsafe { TerminateProcess(self.handle, 1) } != 0
                && self.ends_within(AN_ENDED_PROCESS_IS_GONE_WITHIN_MS)
        }

        fn named(&self) -> String {
            format!("{} pid {} start {}", self.name, self.pid, self.started)
        }
    }

    impl Drop for Process {
        fn drop(&mut self) {
            unsafe { CloseHandle(self.handle) };
        }
    }

    fn started_by(parent: u32, parent_started: u64, names: &[&str]) -> Vec<Process> {
        let wanted = |l: &Listed| {
            l.parent == parent && (names.is_empty() || names.iter().any(|name| l.name.eq_ignore_ascii_case(name)))
        };
        let held: Vec<Process> =
            listed().iter().filter(|l| wanted(l)).filter_map(|l| Process::open(l.pid, &l.name)).collect();
        if held.is_empty() {
            return held;
        }
        let while_held = listed();
        held.into_iter()
            .filter(|p| p.started >= parent_started && p.runs())
            .filter(|p| while_held.iter().any(|l| l.pid == p.pid && wanted(l)))
            .collect()
    }

    fn below(program: &Process) -> Vec<Process> {
        let mut found: Vec<Process> = Vec::new();
        let mut parents = vec![(program.pid, program.started)];
        while let Some((pid, parent_started)) = parents.pop() {
            for process in started_by(pid, parent_started, &[]) {
                if found.iter().all(|f| f.pid != process.pid) {
                    parents.push((process.pid, process.started));
                    found.push(process);
                }
            }
        }
        found
    }

    struct Close {
        host: String,
        class: Class,
        code: Option<u32>,
        closed: Duration,
        took: Duration,
        program: String,
        ended_here: Vec<String>,
        hosts_that_stayed: Vec<(String, Option<Duration>)>,
        still_running: Vec<String>,
    }

    fn close_after(delay: Duration, wait: Duration, opts: &PtyOptions, folder: &Path, me: (u32, u64)) -> Close {
        let hosts_before: Vec<(u32, u64)> =
            started_by(me.0, me.1, &CONSOLE_HOSTS).iter().map(|h| (h.pid, h.started)).collect();
        let spec = CommandSpec::new("cmd.exe").arg("/c").arg(PROGRAM).cwd(folder);
        let session = haetty_pty::spawn(&spec, PtySize::cells(80, 24), opts).expect("the session starts");
        let returned = Instant::now();
        let Spawned { mut reader, writer, control, mut child } = session;
        let host = control.describe();
        let program = child.pid().and_then(|pid| Process::open(pid, "cmd.exe")).expect("the session's program");
        std::thread::spawn(move || {
            let mut buf = [0u8; 4096];
            while matches!(reader.read(&mut buf), Ok(n) if n > 0) {}
        });
        if let Some(still) = delay.checked_sub(returned.elapsed()).filter(|still| !still.is_zero()) {
            std::thread::sleep(still);
        }
        let closed = returned.elapsed();
        drop(writer);
        drop(control);
        let took = returned.elapsed() - closed;
        let looked_at = Instant::now() + wait;
        let hosts: Vec<Process> = started_by(me.0, me.1, &CONSOLE_HOSTS)
            .into_iter()
            .filter(|h| !hosts_before.contains(&(h.pid, h.started)))
            .collect();

        let mut code = None;
        let mut started_by_it: Option<Vec<Process>> = None;
        loop {
            if code.is_none() {
                code = child.try_wait().expect("the state of the session's program").and_then(|status| status.code);
            }
            if code.is_some() && started_by_it.is_none() {
                started_by_it = Some(below(&program));
            }
            let nothing_runs = code.is_some()
                && !hosts.iter().any(Process::runs)
                && started_by_it.as_ref().is_some_and(|all| !all.iter().any(Process::runs));
            if nothing_runs || Instant::now() >= looked_at {
                break;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        let mut left: Vec<Process> =
            started_by_it.unwrap_or_else(|| below(&program)).into_iter().filter(Process::runs).collect();
        let hosts: Vec<Process> = hosts.into_iter().filter(Process::runs).collect();
        let class = match (code, !left.is_empty() || !hosts.is_empty()) {
            (None, _) => Class::CloseLost,
            (Some(_), true) => Class::ChildLeft,
            (Some(ENDED_BY_ITS_CONSOLE), false) => Class::Ended,
            (Some(NOT_STARTED), false) => Class::NotStarted,
            (Some(_), false) => Class::Other,
        };

        let ending = Instant::now();
        let mut ended_here = Vec::new();
        if program.ended_here() {
            ended_here.push(program.named());
        }
        for _ in 0..ROUNDS_OF_ENDING {
            ended_here.extend(left.iter().filter(|process| process.ended_here()).map(Process::named));
            left = below(&program);
            if left.is_empty() {
                break;
            }
        }
        let mut hosts_that_stayed = Vec::new();
        for host in &hosts {
            if host.ends_within(A_HOST_LEAVES_BY_ITSELF_WITHIN_MS) {
                hosts_that_stayed.push((host.named(), Some(ending.elapsed())));
            } else if host.ended_here() {
                hosts_that_stayed.push((host.named(), None));
            }
        }
        let still_running: Vec<String> = std::iter::once(&program)
            .chain(&left)
            .chain(&hosts)
            .filter(|process| process.runs())
            .map(Process::named)
            .collect();
        Close {
            host,
            class,
            code,
            closed,
            took,
            program: program.named(),
            ended_here,
            hosts_that_stayed,
            still_running,
        }
    }

    struct Asked {
        runs: u32,
        delays: Vec<u64>,
        wait: Duration,
        each: bool,
    }

    fn asked(args: &[String]) -> Option<Asked> {
        let each = args.last().is_some_and(|last| last == "each");
        let numbers = &args[..args.len() - usize::from(each)];
        if numbers.len() > 3 {
            return None;
        }
        let runs = numbers.first().map_or(Some(10), |runs| runs.parse().ok()).filter(|runs| *runs > 0)?;
        let delays: Option<Vec<u64>> = numbers
            .get(1)
            .map_or(DELAYS_MS, String::as_str)
            .split(',')
            .map(|delay| delay.trim().parse().ok())
            .collect();
        let wait = numbers.get(2).map_or(Some(1000), |wait| wait.parse().ok())?;
        Some(Asked { runs, delays: delays?, wait: Duration::from_millis(wait), each })
    }

    fn ms(time: Duration) -> f64 {
        time.as_secs_f64() * 1000.0
    }

    fn columns() -> String {
        let classes: String =
            COLUMNS.iter().map(|(_, name)| format!("{name:>width$}", width = name.len() + 2)).collect();
        format!("{:<10}{:>8}{:>11}{:>9}{classes}", "host", "delay ms", "latest ms", "took ms")
    }

    fn row(host: &str, delay: u64, closes: &[&Close]) -> String {
        let latest = closes.iter().map(|close| close.closed).max().unwrap_or_default();
        let took = closes.iter().map(|close| close.took).max().unwrap_or_default();
        let classes: String = COLUMNS
            .iter()
            .map(|(class, name)| {
                let count = closes.iter().filter(|close| close.class == *class).count();
                format!("{count:>width$}", width = name.len() + 2)
            })
            .collect();
        format!("{host:<10}{delay:>8}{:>11.1}{:>9.1}{classes}", ms(latest), ms(took))
    }

    fn each_line(host: &str, delay: u64, close: &Close) {
        let class = COLUMNS.iter().find(|(class, _)| *class == close.class).map_or("", |(_, name)| name);
        let how = close.code.map_or("still ran".to_owned(), |code| format!("ended with {code:#x}"));
        println!("  {host} {delay} ms ({:.1}): {class}; the program {} {how}", ms(close.closed), close.program);
        for process in &close.ended_here {
            println!("    ended here: {process}");
        }
        for (console_host, left_after) in &close.hosts_that_stayed {
            match left_after {
                Some(within) => {
                    println!("    console host {console_host}: left by itself within {} ms", within.as_millis())
                }
                None => println!("    console host {console_host}: ended here"),
            }
        }
        for process in &close.still_running {
            println!("    STILL RUNNING: {process}");
        }
    }

    pub fn run() -> i32 {
        let args: Vec<String> = std::env::args().skip(1).collect();
        let Some(asked) = asked(&args) else {
            eprintln!("{USAGE}");
            return 2;
        };
        let as_started = unsafe { GetErrorMode() };
        unsafe { SetErrorMode(as_started | SEM_FAILCRITICALERRORS) };
        let mode = unsafe { GetErrorMode() };
        if mode & SEM_FAILCRITICALERRORS == 0 {
            eprintln!(
                "close_race: not running: error mode {mode:#x} has no SEM_FAILCRITICALERRORS, and a program that \
                 fails to start would wait behind a system dialog"
            );
            return 2;
        }
        let me = (unsafe { GetCurrentProcessId() }, started(unsafe { GetCurrentProcess() }).expect("this process"));
        let hosts_of_its_own: Vec<(u32, u64)> =
            started_by(me.0, me.1, &CONSOLE_HOSTS).iter().map(|h| (h.pid, h.started)).collect();
        let folder = haetty_testkit::run_dir("close-race");
        let hosts = [
            ("in-box", PtyOptions { conpty_sideload: false, conpty_embedded: false, ..PtyOptions::default() }),
            (
                "embedded",
                PtyOptions { conpty_sideload: false, conpty_dir: Some(folder.join("conpty")), ..PtyOptions::default() },
            ),
        ];
        println!("close_race pid {} start {}, error mode {mode:#x} ({as_started:#x} as started)", me.0, me.1);
        println!(
            "cmd.exe /c \"{PROGRAM}\": {} closes per delay, each looked at {} ms after it",
            asked.runs,
            asked.wait.as_millis()
        );
        println!("{}", columns());
        let mut all: Vec<Close> = Vec::new();
        let mut described: Vec<String> = Vec::new();
        'hosts: for (name, opts) in &hosts {
            for delay in &asked.delays {
                let first = all.len();
                for _ in 0..asked.runs {
                    let close = close_after(Duration::from_millis(*delay), asked.wait, opts, &folder, me);
                    let on_the_system_host = haetty_pty::is_system_console_host(&close.host);
                    if !described.iter().any(|d| d.ends_with(&close.host)) {
                        described.push(format!("{name} = {}", close.host));
                    }
                    if asked.each {
                        each_line(name, *delay, &close);
                    }
                    all.push(close);
                    if opts.conpty_embedded && on_the_system_host {
                        println!(
                            "{name}: not measured: the session ran on Windows' own console host (this build has no \
                             embedded one, or it could not be written)"
                        );
                        continue 'hosts;
                    }
                }
                let closes: Vec<&Close> = all[first..].iter().collect();
                println!("{}", row(name, *delay, &closes));
            }
        }

        println!("hosts: {}", described.join("; "));
        let mut other: BTreeMap<u32, usize> = BTreeMap::new();
        for code in all.iter().filter(|close| close.class == Class::Other).filter_map(|close| close.code) {
            *other.entry(code).or_default() += 1;
        }
        if !other.is_empty() {
            let codes: Vec<String> = other.iter().map(|(code, count)| format!("{code:#x} ({count})")).collect();
            println!("other exit codes: {}", codes.join(", "));
        }
        let programs: usize = all.iter().map(|close| close.ended_here.len()).sum();
        let stayed: Vec<Option<Duration>> =
            all.iter().flat_map(|close| close.hosts_that_stayed.iter().map(|(_, left_after)| *left_after)).collect();
        let by_themselves: Vec<Duration> = stayed.iter().flatten().copied().collect();
        println!(
            "left by these closes and ended here through held handles: {programs} programs; {} console hosts stayed, \
             {} left by themselves once their programs were ended (the slowest within {} ms), {} were ended here",
            stayed.len(),
            by_themselves.len(),
            by_themselves.iter().max().copied().unwrap_or_default().as_millis(),
            stayed.len() - by_themselves.len()
        );
        let mut still_running: Vec<String> = all.iter().flat_map(|close| close.still_running.iter().cloned()).collect();
        still_running.extend(
            started_by(me.0, me.1, &CONSOLE_HOSTS)
                .iter()
                .filter(|h| !hosts_of_its_own.contains(&(h.pid, h.started)))
                .map(Process::named),
        );
        still_running.sort();
        still_running.dedup();
        haetty_testkit::remove_dir_all(&folder);
        if still_running.is_empty() {
            println!("nothing this run started is still running");
            return 0;
        }
        for process in &still_running {
            println!("STILL RUNNING: {process}");
        }
        1
    }
}
