use std::ffi::{c_int, c_void, OsString};
use std::io;
use std::mem::{size_of, MaybeUninit};
use std::os::unix::ffi::OsStringExt;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

const PATH_ALIGN: usize = 8;
const SHELLS: [&str; 7] = ["sh", "bash", "dash", "zsh", "ksh", "csh", "tcsh"];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Info {
    pub pid: u32,
    pub ppid: u32,
    pub uid: u32,
    pub start: u64,
    pub program: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Args {
    pub argv: Vec<Vec<u8>>,
    pub env: Vec<Vec<u8>>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Usage {
    pub cpu_ms: u64,
    pub rss_kb: u64,
}

#[repr(C)]
struct Timebase {
    numer: u32,
    denom: u32,
}

extern "C" {
    fn mach_timebase_info(info: *mut Timebase) -> c_int;
}

trait Flavor {
    const NUMBER: c_int;
}

impl Flavor for libc::proc_bsdinfo {
    const NUMBER: c_int = libc::PROC_PIDTBSDINFO;
}

impl Flavor for libc::proc_bsdshortinfo {
    const NUMBER: c_int = libc::PROC_PIDT_SHORTBSDINFO;
}

impl Flavor for libc::proc_taskinfo {
    const NUMBER: c_int = libc::PROC_PIDTASKINFO;
}

impl Flavor for libc::proc_vnodepathinfo {
    const NUMBER: c_int = libc::PROC_PIDVNODEPATHINFO;
}

fn ask<T: Flavor>(pid: u32) -> io::Result<T> {
    let Ok(pid) = c_int::try_from(pid) else { return Err(io::Error::from_raw_os_error(libc::ESRCH)) };
    let mut v = MaybeUninit::<T>::zeroed();
    let size = size_of::<T>() as c_int;
    // SAFETY: the kernel writes at most `size` bytes into `v`; every flavor is plain old data, valid when zeroed.
    unsafe {
        if libc::proc_pidinfo(pid, T::NUMBER, 0, v.as_mut_ptr().cast(), size) == size {
            Ok(v.assume_init())
        } else {
            Err(io::Error::last_os_error())
        }
    }
}

fn text(chars: &[libc::c_char]) -> Vec<u8> {
    chars.iter().take_while(|c| **c != 0).map(|c| *c as u8).collect()
}

pub fn info(pid: u32) -> Option<Info> {
    let b: libc::proc_bsdinfo = ask(pid).ok()?;
    let name = Some(text(&b.pbi_name)).filter(|n| !n.is_empty()).unwrap_or_else(|| text(&b.pbi_comm));
    Some(Info {
        pid: b.pbi_pid,
        ppid: b.pbi_ppid,
        uid: b.pbi_uid,
        start: b.pbi_start_tvsec.saturating_mul(1_000_000).saturating_add(b.pbi_start_tvusec),
        program: String::from_utf8_lossy(&name).into_owned(),
    })
}

pub fn parent(pid: u32) -> Option<u32> {
    ask::<libc::proc_bsdshortinfo>(pid).ok().map(|b| b.pbsi_ppid)
}

pub fn ended(pid: u32) -> bool {
    pid == 0 || ask::<libc::proc_bsdshortinfo>(pid).is_err_and(|e| e.raw_os_error() == Some(libc::ESRCH))
}

pub fn pids() -> Vec<u32> {
    // SAFETY: a null buffer asks for the count alone; the second call gets a buffer of the size it is told.
    unsafe {
        let count = libc::proc_listallpids(std::ptr::null_mut(), 0).max(0) as usize + 64;
        let mut v: Vec<c_int> = vec![0; count];
        let n = libc::proc_listallpids(v.as_mut_ptr().cast(), (count * size_of::<c_int>()) as c_int).max(0) as usize;
        v.truncate(n);
        v.into_iter().filter_map(|p| u32::try_from(p).ok()).filter(|p| *p != 0).collect()
    }
}

pub fn exe(pid: u32) -> Option<PathBuf> {
    let mut buf = vec![0u8; libc::PROC_PIDPATHINFO_MAXSIZE as usize];
    // SAFETY: the call writes at most the length it is told into `buf`.
    let n = unsafe { libc::proc_pidpath(c_int::try_from(pid).ok()?, buf.as_mut_ptr().cast(), buf.len() as u32) };
    buf.truncate(usize::try_from(n).ok().filter(|n| *n > 0)?);
    Some(PathBuf::from(OsString::from_vec(buf)))
}

pub fn folder(pid: u32) -> Option<PathBuf> {
    let v: libc::proc_vnodepathinfo = ask(pid).ok()?;
    let path = text(v.pvi_cdir.vip_path.as_flattened());
    (!path.is_empty()).then(|| PathBuf::from(OsString::from_vec(path)))
}

pub fn usage(pid: u32) -> Usage {
    static BASE: OnceLock<(u64, u64)> = OnceLock::new();
    let Ok(t) = ask::<libc::proc_taskinfo>(pid) else { return Usage::default() };
    let (numer, denom) = *BASE.get_or_init(|| {
        let mut b = Timebase { numer: 1, denom: 1 };
        // SAFETY: the call fills the two fields of `b`.
        let r = unsafe { mach_timebase_info(&mut b) };
        if r == 0 && b.denom != 0 {
            (b.numer.into(), b.denom.into())
        } else {
            (1, 1)
        }
    });
    let ticks = u128::from(t.pti_total_user) + u128::from(t.pti_total_system);
    let ms = ticks * u128::from(numer) / u128::from(denom) / 1_000_000;
    Usage { cpu_ms: u64::try_from(ms).unwrap_or(u64::MAX), rss_kb: t.pti_resident_size / 1024 }
}

fn sysctl(name: &mut [c_int], out: *mut c_void, len: &mut usize) -> bool {
    // SAFETY: `out` points to `len` writable bytes at both callers; nothing is set.
    unsafe { libc::sysctl(name.as_mut_ptr(), name.len() as u32, out, len, std::ptr::null_mut(), 0) == 0 }
}

pub fn args(pid: u32) -> Option<Args> {
    let mut most: c_int = 0;
    let mut len = size_of::<c_int>();
    if !sysctl(&mut [libc::CTL_KERN, libc::KERN_ARGMAX], (&raw mut most).cast(), &mut len) {
        return None;
    }
    let mut buf = vec![0u8; usize::try_from(most).ok()?];
    let mut len = buf.len();
    let mut name = [libc::CTL_KERN, libc::KERN_PROCARGS2, c_int::try_from(pid).ok()?];
    if !sysctl(&mut name, buf.as_mut_ptr().cast(), &mut len) {
        return None;
    }
    parse_args(buf.get(..len)?)
}

fn parse_args(raw: &[u8]) -> Option<Args> {
    let (count, rest) = raw.split_first_chunk::<4>()?;
    let count = usize::try_from(i32::from_ne_bytes(*count)).ok()?;
    let end = rest.iter().position(|b| *b == 0)?;
    let (path, rest) = rest.split_at_checked((end / PATH_ALIGN + 1) * PATH_ALIGN)?;
    if path[end..].iter().any(|b| *b != 0) {
        return None;
    }
    let mut words = rest.split(|b| *b == 0).map(<[u8]>::to_vec);
    let mut argv: Vec<_> = words.by_ref().take(count).collect();
    if argv.len() != count {
        return None;
    }
    if argv.first().is_some_and(|first| is_title(first, &path[..end])) {
        argv.truncate(1);
        return Some(Args { argv, env: vec![] });
    }
    Some(Args { argv, env: words.take_while(|w| !w.is_empty()).collect() })
}

fn is_title(first: &[u8], path: &[u8]) -> bool {
    let base = |p: &[u8]| p.rsplit(|b| *b == b'/').next().map(<[u8]>::to_vec);
    first.contains(&b' ') && base(first) != base(path)
}

pub fn name(info: &Info) -> String {
    if !SHELLS.contains(&info.program.as_str()) {
        return info.program.clone();
    }
    args(info.pid).map_or_else(|| info.program.clone(), |a| shell_name(&info.program, &a.argv, is_script))
}

fn is_script(p: &Path) -> bool {
    use std::io::Read;
    let mut head = [0u8; 2];
    p.metadata().is_ok_and(|m| m.is_file())
        && std::fs::File::open(p).and_then(|mut f| f.read_exact(&mut head)).is_ok_and(|()| head == *b"#!")
}

fn shell_name(program: &str, argv: &[Vec<u8>], is_script: impl Fn(&Path) -> bool) -> String {
    let path = |w: &Vec<u8>| PathBuf::from(OsString::from_vec(w.clone()));
    let base = |p: &Path| p.file_name().map(|n| n.to_string_lossy().into_owned());
    let Some(first) = argv.first().map(path) else { return program.to_string() };
    if first.is_absolute() {
        let script = argv.get(1).map(path).filter(|p| p.is_absolute() && is_script(p));
        if let Some(name) = script.as_deref().and_then(base) {
            return name;
        }
    }
    match base(&first) {
        Some(n) if n.trim_start_matches('-') == "sh" => "sh".into(),
        _ => program.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::{Command, Stdio};

    fn raw(argc: i32, tail: &[u8]) -> Vec<u8> {
        [&argc.to_ne_bytes()[..], tail].concat()
    }

    #[test]
    fn the_parent_of_a_process_is_known_for_another_user_s_process_too() {
        let mut child = Command::new("/bin/sleep").arg("60").spawn().unwrap();
        let up = parent(child.id());
        child.kill().unwrap();
        child.wait().unwrap();
        assert_eq!(up, Some(std::process::id()));
        assert_eq!((info(1), parent(1)), (None, Some(0)), "launchd runs as root");
        assert_eq!(parent(u32::MAX), None);
    }

    #[test]
    fn the_arguments_end_where_the_environment_starts() {
        let a = parse_args(&raw(3, b"/bin/sh\0sh\0\0-c\0A=1\0B=2\0\0junk\0")).unwrap();
        assert_eq!(a.argv, [&b"sh"[..], b"", b"-c"]);
        assert_eq!(a.env, [b"A=1", b"B=2"]);
        assert_eq!(parse_args(&raw(4, b"/bin/sh\0sh\0")), None, "fewer words than the count");
        assert_eq!(parse_args(&raw(-1, b"/bin/sh\0sh\0")), None);
        assert_eq!(parse_args(b"\0\0"), None);
    }

    #[test]
    fn an_environment_entry_is_never_taken_for_an_argument() {
        let argv = |argc, tail: &[u8]| parse_args(&raw(argc, tail)).map(|a| a.argv);
        let empty = argv(2, b"/bin/sleep\0\0\0\0\0\0\0ten\0A=1\0\0").unwrap();
        assert_eq!(empty, [&b""[..], b"ten"], "an empty first argument is not padding");
        let title = argv(3, b"/x/y/wd\0wd: a long title\0ecret\0A=1\0\0").unwrap();
        assert_eq!(title, [b"wd: a long title"], "a title written over the arguments and into what follows");
        let spaced = argv(2, b"/x/My App\0\0\0\0\0\0\0/x/My App\0-v\0A=1\0\0").unwrap();
        assert_eq!(spaced, [&b"/x/My App"[..], b"-v"], "a name with a space is no title");
        assert_eq!(argv(1, b"/bin/sleep\0\0x\0\0\0\0sleep\0A=1\0\0"), None, "a path written over");
    }

    #[test]
    fn a_child_with_an_empty_first_argument_shows_no_environment_among_its_arguments() {
        use std::os::unix::process::CommandExt;
        let mut child = Command::new("/bin/sleep").arg0("").arg("60").env("MACPROC", "here").spawn().unwrap();
        let a = args(child.id()).unwrap();
        child.kill().unwrap();
        child.wait().unwrap();
        assert_eq!(a.argv, [&b""[..], b"60"]);
        assert!(a.env.contains(&b"MACPROC=here".to_vec()));
    }

    #[test]
    fn a_shell_that_runs_a_script_file_carries_the_script_s_name() {
        let name = |program: &str, argv: &[&str]| {
            let argv: Vec<Vec<u8>> = argv.iter().map(|a| a.as_bytes().to_vec()).collect();
            shell_name(program, &argv, |p| p == Path::new("/x/codex"))
        };
        assert_eq!(name("bash", &["/bin/sh", "/x/codex", "--model"]), "codex");
        assert_eq!(name("bash", &["/bin/sh", "-c", "/x/codex"]), "sh");
        assert_eq!(name("bash", &["-sh"]), "sh");
        assert_eq!(name("bash", &["sh", "/x/codex"]), "sh", "a script given to a shell by hand");
        assert_eq!(name("zsh", &["/bin/zsh", "/x/notes.txt"]), "zsh");
        assert_eq!(name("bash", &[]), "bash");
    }

    #[test]
    fn a_child_is_described_and_a_killed_one_counts_as_ended_before_it_is_reaped() {
        let dir = std::fs::canonicalize(haetty_testkit::run_dir("macproc-child")).unwrap();
        let mut child = Command::new("/bin/sleep")
            .arg("60")
            .env("MACPROC", "here")
            .current_dir(&dir)
            .stdin(Stdio::null())
            .spawn()
            .unwrap();
        let pid = child.id();
        let i = info(pid).unwrap();
        assert_eq!((i.pid, i.ppid, name(&i).as_str()), (pid, std::process::id(), "sleep"));
        assert_eq!(info(pid).unwrap().start, i.start);
        assert!(i.start > 1_600_000_000_000_000);
        assert!(pids().contains(&pid) && !ended(pid));
        assert_eq!(exe(pid).as_deref(), Some(Path::new("/bin/sleep")));
        assert_eq!(folder(pid).as_deref(), Some(dir.as_path()));
        assert!(usage(pid).rss_kb > 0);
        let a = args(pid).unwrap();
        assert_eq!(a.argv, [&b"/bin/sleep"[..], b"60"]);
        assert!(a.env.contains(&b"MACPROC=here".to_vec()));
        child.kill().unwrap();
        haetty_testkit::wait_until("the killed child to end", std::time::Duration::from_secs(10), || ended(pid));
        assert_eq!(info(pid), None);
        child.wait().unwrap();
        assert!(ended(pid) && ended(0) && ended(u32::MAX));
        assert!(!ended(1), "another user's process runs");
        haetty_testkit::remove_dir_all(&dir);
    }
}
