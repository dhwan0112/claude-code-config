use std::ffi::OsString;
use std::io::{self, Read, Write};
use std::path::PathBuf;
use std::time::Duration;

#[cfg(target_os = "macos")]
pub mod macproc;
#[cfg(unix)]
mod unix;
#[cfg(windows)]
mod win;

pub use haetty_startlock::{starting, SpawnSerial, Starting};
#[cfg(windows)]
pub use win::{from_the_folder, job_processes, resolve_program, resolve_program_in, Console, ConsoleProgram, Piped};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PtySize {
    pub cols: u16,
    pub rows: u16,
    pub pixel_width: u16,
    pub pixel_height: u16,
}

impl PtySize {
    pub fn cells(cols: u16, rows: u16) -> Self {
        Self { cols, rows, pixel_width: 0, pixel_height: 0 }
    }
}

#[derive(Clone, Debug, Default)]
pub struct CommandSpec {
    pub program: OsString,
    pub args: Vec<OsString>,
    pub cwd: Option<PathBuf>,
    pub env: Vec<(OsString, Option<OsString>)>,
}

impl CommandSpec {
    pub fn new(program: impl Into<OsString>) -> Self {
        Self { program: program.into(), ..Default::default() }
    }
    pub fn arg(mut self, a: impl Into<OsString>) -> Self {
        self.args.push(a.into());
        self
    }
    pub fn args<I, S>(mut self, it: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<OsString>,
    {
        self.args.extend(it.into_iter().map(Into::into));
        self
    }
    pub fn cwd(mut self, dir: impl Into<PathBuf>) -> Self {
        self.cwd = Some(dir.into());
        self
    }
    pub fn env(mut self, k: impl Into<OsString>, v: impl Into<OsString>) -> Self {
        self.env.push((k.into(), Some(v.into())));
        self
    }
    pub fn env_remove(mut self, k: impl Into<OsString>) -> Self {
        self.env.push((k.into(), None));
        self
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum GlyphWidth {
    #[default]
    Graphemes,
    Wcswidth,
    Console,
    HostDefault,
}

#[derive(Clone, Debug)]
pub struct PtyOptions {
    pub conpty_sideload: bool,
    pub conpty_embedded: bool,
    pub conpty_glyph_width: GlyphWidth,
    pub conpty_dir: Option<PathBuf>,
    pub end_grace: Option<Duration>,
    pub end_missed_close: Option<Duration>,
}

impl Default for PtyOptions {
    fn default() -> Self {
        Self {
            conpty_sideload: true,
            conpty_embedded: true,
            conpty_glyph_width: GlyphWidth::Graphemes,
            conpty_dir: None,
            end_grace: None,
            end_missed_close: None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExitStatus {
    pub code: Option<u32>,
    pub signal: Option<String>,
}

impl ExitStatus {
    pub fn success(&self) -> bool {
        self.code == Some(0)
    }
}

pub const SYSTEM_CONSOLE_HOST: &str = "conpty in-box conhost";

pub fn is_system_console_host(describe: &str) -> bool {
    describe.starts_with(SYSTEM_CONSOLE_HOST)
}

pub trait PtyControl: Send {
    fn resize(&self, size: PtySize) -> io::Result<()>;
    fn describe(&self) -> String;
    fn hangup(&self) {}
}

pub trait ChildProcess: Send {
    fn pid(&self) -> Option<u32>;
    fn try_wait(&mut self) -> io::Result<Option<ExitStatus>>;
    fn wait(&mut self) -> io::Result<ExitStatus>;
    fn kill(&mut self) -> io::Result<()>;
}

pub struct Spawned {
    pub reader: Box<dyn Read + Send>,
    pub writer: Box<dyn Write + Send>,
    pub control: Box<dyn PtyControl>,
    pub child: Box<dyn ChildProcess>,
}

pub fn spawn(spec: &CommandSpec, size: PtySize, opts: &PtyOptions) -> io::Result<Spawned> {
    #[cfg(unix)]
    {
        let _ = opts;
        unix::spawn(spec, size)
    }
    #[cfg(windows)]
    {
        win::spawn(spec, size, opts)
    }
}

#[cfg(test)]
mod one_start_lock {
    use std::sync::mpsc;
    use std::time::Duration;

    #[test]
    fn a_start_of_the_test_kit_waits_for_a_start_of_this_crate_and_the_other_way_round() {
        let (told, heard) = mpsc::channel();
        let ours = super::starting();
        let theirs = std::thread::spawn({
            let told = told.clone();
            move || haetty_testkit::platform::starting(|| told.send("the test kit's").unwrap())
        });
        assert!(heard.recv_timeout(Duration::from_millis(300)).is_err(), "the test kit has a lock of its own");
        drop(ours);
        assert_eq!(heard.recv_timeout(Duration::from_secs(30)), Ok("the test kit's"));
        theirs.join().unwrap();
        let ours = haetty_testkit::platform::starting(|| {
            let ours = std::thread::spawn(move || {
                let _alone = super::starting();
                told.send("this crate's").unwrap();
            });
            assert!(heard.recv_timeout(Duration::from_millis(300)).is_err(), "this crate has a lock of its own");
            ours
        });
        assert_eq!(heard.recv_timeout(Duration::from_secs(30)), Ok("this crate's"));
        ours.join().unwrap();
    }
}
