use std::ffi::{c_void, OsStr, OsString};
use std::fs::File;
use std::io;
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::os::windows::io::{FromRawHandle, RawHandle};
use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::{
    CloseHandle, DuplicateHandle, GetLastError, BOOL, DUPLICATE_SAME_ACCESS, ERROR_MORE_DATA, FARPROC, HANDLE, HMODULE,
    INVALID_HANDLE_VALUE, WAIT_OBJECT_0,
};
use windows_sys::Win32::System::Console::{SetConsoleCtrlHandler, COORD};
use windows_sys::Win32::System::JobObjects::{
    CreateJobObjectW, JobObjectBasicAccountingInformation, JobObjectBasicProcessIdList,
    JobObjectExtendedLimitInformation, QueryInformationJobObject, SetInformationJobObject, TerminateJobObject,
    JOBOBJECT_BASIC_ACCOUNTING_INFORMATION, JOBOBJECT_BASIC_PROCESS_ID_LIST, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
    JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
};
use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress, LoadLibraryW};
use windows_sys::Win32::System::Pipes::CreatePipe;
use windows_sys::Win32::System::Threading::{
    CreateProcessW, DeleteProcThreadAttributeList, GetCurrentProcess, GetExitCodeProcess,
    InitializeProcThreadAttributeList, TerminateProcess, UpdateProcThreadAttribute, WaitForSingleObject,
    CREATE_UNICODE_ENVIRONMENT, EXTENDED_STARTUPINFO_PRESENT, INFINITE, LPPROC_THREAD_ATTRIBUTE_LIST,
    PROCESS_INFORMATION, STARTF_USESTDHANDLES, STARTUPINFOEXW,
};

use crate::{ChildProcess, CommandSpec, ExitStatus, GlyphWidth, PtyControl, PtyOptions, PtySize, Spawned};

mod console;
mod missed;

pub use console::{Console, ConsoleProgram, Piped};

const GLYPH_WIDTH_GRAPHEMES: u32 = 0x08;
const GLYPH_WIDTH_WCSWIDTH: u32 = 0x10;
const GLYPH_WIDTH_CONSOLE: u32 = 0x18;
const PROC_THREAD_ATTRIBUTE_PSEUDOCONSOLE: usize = 0x0002_0016;
const PROC_THREAD_ATTRIBUTE_JOB_LIST: usize = 0x0002_000D;
const PROC_THREAD_ATTRIBUTE_HANDLE_LIST: usize = 0x0002_0002;
const STILL_ACTIVE: u32 = 259;
const END_POLL: Duration = Duration::from_millis(20);

type Hpcon = isize;
type HResult = i32;
type CreatePseudoConsoleFn = unsafe extern "system" fn(COORD, HANDLE, HANDLE, u32, *mut Hpcon) -> HResult;
type ResizePseudoConsoleFn = unsafe extern "system" fn(Hpcon, COORD) -> HResult;
type ClosePseudoConsoleFn = unsafe extern "system" fn(Hpcon);

struct ConPtyApi {
    create: CreatePseudoConsoleFn,
    resize: ResizePseudoConsoleFn,
    close: ClosePseudoConsoleFn,
    out_of_band: bool,
    origin: String,
}

fn wide(s: &OsStr) -> Vec<u16> {
    s.encode_wide().chain(std::iter::once(0)).collect()
}

unsafe fn proc_addr(module: HMODULE, names: &[&[u8]]) -> FARPROC {
    for n in names {
        if let Some(f) = GetProcAddress(module, n.as_ptr()) {
            return Some(f);
        }
    }
    None
}

type RawFn = unsafe extern "system" fn() -> isize;

impl ConPtyApi {
    fn from_module(module: HMODULE, out_of_band: bool, origin: String) -> Option<Self> {
        if module.is_null() {
            return None;
        }
        unsafe {
            let c = proc_addr(module, &[b"ConptyCreatePseudoConsole\0", b"CreatePseudoConsole\0"])?;
            let r = proc_addr(module, &[b"ConptyResizePseudoConsole\0", b"ResizePseudoConsole\0"])?;
            let k = proc_addr(module, &[b"ConptyClosePseudoConsole\0", b"ClosePseudoConsole\0"])?;
            Some(Self {
                create: std::mem::transmute::<RawFn, CreatePseudoConsoleFn>(c),
                resize: std::mem::transmute::<RawFn, ResizePseudoConsoleFn>(r),
                close: std::mem::transmute::<RawFn, ClosePseudoConsoleFn>(k),
                out_of_band,
                origin,
            })
        }
    }

    fn load_dll(path: &Path, origin: String) -> Option<Self> {
        if !path.is_file() {
            return None;
        }
        let module = unsafe { LoadLibraryW(wide(path.as_os_str()).as_ptr()) };
        let api = Self::from_module(module, true, origin);
        if api.is_none() {
            log::warn!("conpty: {} could not be loaded", path.display());
        }
        api
    }

    fn load(opts: &PtyOptions) -> io::Result<Self> {
        if opts.conpty_sideload {
            for path in sideload_candidates() {
                if let Some(api) = Self::load_dll(&path, format!("sideloaded {}", path.display())) {
                    return Ok(api);
                }
            }
        }
        #[cfg(feature = "embedded-conpty")]
        if opts.conpty_embedded {
            match embedded::install(opts.conpty_dir.as_deref()) {
                Ok(path) => {
                    if let Some(api) = Self::load_dll(&path, format!("embedded {}", conpty_bin_vendored::VERSION)) {
                        return Ok(api);
                    }
                }
                Err(e) => log::warn!("conpty: cannot write the embedded copy: {e}"),
            }
        }
        let k32 = unsafe { GetModuleHandleW(wide(OsStr::new("kernel32.dll")).as_ptr()) };
        Self::from_module(k32, false, "in-box conhost".into()).ok_or_else(|| {
            io::Error::other("CreatePseudoConsole is not available (Windows 10 1809 or later is required)")
        })
    }

    fn flags(&self, opts: &PtyOptions) -> u32 {
        if !self.out_of_band {
            return 0;
        }
        match opts.conpty_glyph_width {
            GlyphWidth::Graphemes => GLYPH_WIDTH_GRAPHEMES,
            GlyphWidth::Wcswidth => GLYPH_WIDTH_WCSWIDTH,
            GlyphWidth::Console => GLYPH_WIDTH_CONSOLE,
            GlyphWidth::HostDefault => 0,
        }
    }
}

#[cfg(feature = "embedded-conpty")]
mod embedded {
    use std::io::{self, Write};
    use std::path::{Path, PathBuf};

    pub(super) fn install(dir: Option<&Path>) -> io::Result<PathBuf> {
        static ONE_AT_A_TIME: std::sync::Mutex<()> = std::sync::Mutex::new(());
        let _writing = ONE_AT_A_TIME.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        let base = match dir {
            Some(d) => d.to_path_buf(),
            None => std::env::var_os("LOCALAPPDATA")
                .map(PathBuf::from)
                .unwrap_or_else(std::env::temp_dir)
                .join("haetty")
                .join("conpty"),
        };
        let dir = base.join(conpty_bin_vendored::VERSION);
        std::fs::create_dir_all(&dir)?;
        put(&dir.join("OpenConsole.exe"), conpty_bin_vendored::OPENCONSOLE_EXE)?;
        put(&dir.join("LICENSE-MICROSOFT.txt"), conpty_bin_vendored::MICROSOFT_LICENSE.as_bytes())?;
        let dll = dir.join("conpty.dll");
        put(&dll, conpty_bin_vendored::CONPTY_DLL)?;
        Ok(dll)
    }

    fn put(path: &Path, bytes: &[u8]) -> io::Result<()> {
        if std::fs::metadata(path).map(|m| m.len() == bytes.len() as u64).unwrap_or(false) {
            return Ok(());
        }
        let tmp = path.with_extension(format!("tmp{}", std::process::id()));
        {
            let mut f = std::fs::File::create(&tmp)?;
            f.write_all(bytes)?;
        }
        match std::fs::rename(&tmp, path) {
            Ok(()) => Ok(()),
            Err(e) => {
                let _ = std::fs::remove_file(&tmp);
                if path.is_file() {
                    Ok(())
                } else {
                    Err(e)
                }
            }
        }
    }
}

fn sideload_candidates() -> Vec<PathBuf> {
    let mut v = Vec::new();
    if let Some(p) = std::env::var_os("HAETTY_CONPTY_DLL") {
        v.push(PathBuf::from(p));
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            v.push(dir.join("conpty.dll"));
        }
    }
    v
}

fn coord(size: PtySize) -> COORD {
    COORD { X: size.cols.max(1) as i16, Y: size.rows.max(1) as i16 }
}

fn last_error(what: &str) -> io::Error {
    let code = unsafe { GetLastError() };
    io::Error::other(format!("{what} failed: {}", io::Error::from_raw_os_error(code as i32)))
}

struct OwnedH(HANDLE);

// SAFETY: the handle is owned by this struct; process and pipe handles may be used from any thread.
unsafe impl Send for OwnedH {}

impl OwnedH {
    fn take(&mut self) -> HANDLE {
        std::mem::replace(&mut self.0, null_mut())
    }
}
impl Drop for OwnedH {
    fn drop(&mut self) {
        if !self.0.is_null() && self.0 != INVALID_HANDLE_VALUE {
            unsafe { CloseHandle(self.0) };
        }
    }
}

fn pipe() -> io::Result<(OwnedH, OwnedH)> {
    let mut r: HANDLE = null_mut();
    let mut w: HANDLE = null_mut();
    if unsafe { CreatePipe(&mut r, &mut w, null(), 0) } == 0 {
        return Err(last_error("CreatePipe"));
    }
    Ok((OwnedH(r), OwnedH(w)))
}

struct Job(HANDLE);

// SAFETY: the job handle is owned by this struct; job functions may be called from any thread.
unsafe impl Send for Job {}

impl Job {
    fn new() -> io::Result<Self> {
        let h = unsafe { CreateJobObjectW(null(), null()) };
        if h.is_null() {
            return Err(last_error("CreateJobObjectW"));
        }
        let job = Self(h);
        job.limit(JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE)?;
        Ok(job)
    }

    fn limit(&self, flags: u32) -> io::Result<()> {
        let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = unsafe { std::mem::zeroed() };
        info.BasicLimitInformation.LimitFlags = flags;
        let ok = unsafe {
            SetInformationJobObject(
                self.0,
                JobObjectExtendedLimitInformation,
                &info as *const JOBOBJECT_EXTENDED_LIMIT_INFORMATION as *const c_void,
                std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
            )
        };
        if ok == 0 {
            return Err(last_error("SetInformationJobObject"));
        }
        Ok(())
    }

    fn processes(&self) -> io::Result<u32> {
        let mut info: JOBOBJECT_BASIC_ACCOUNTING_INFORMATION = unsafe { std::mem::zeroed() };
        let ok = unsafe {
            QueryInformationJobObject(
                self.0,
                JobObjectBasicAccountingInformation,
                &mut info as *mut JOBOBJECT_BASIC_ACCOUNTING_INFORMATION as *mut c_void,
                std::mem::size_of::<JOBOBJECT_BASIC_ACCOUNTING_INFORMATION>() as u32,
                null_mut(),
            )
        };
        if ok == 0 {
            return Err(last_error("QueryInformationJobObject"));
        }
        Ok(info.ActiveProcesses)
    }

    fn ids(&self) -> Option<Vec<u32>> {
        ids_in(self.0)
    }

    fn give_up(&self) {
        if let Ok(mut jobs) = JOBS.lock() {
            jobs.retain(|(_, h)| *h != self.0 as usize);
        }
        if let Err(e) = self.limit(0) {
            log::warn!("conpty: a closed session's job keeps its limit: {e}");
        }
    }

    fn end_what_is_left(&self, grace: Duration) {
        let until = Instant::now() + grace;
        loop {
            match self.processes() {
                Ok(0) => return,
                Ok(n) if Instant::now() >= until => {
                    log::info!("conpty: {n} of an ended program's processes outlived the closed console: ended");
                    if unsafe { TerminateJobObject(self.0, 1) } == 0 {
                        log::warn!("conpty: {}", last_error("TerminateJobObject"));
                    }
                    return;
                }
                Ok(_) => std::thread::sleep(END_POLL),
                Err(e) => {
                    log::warn!("conpty: an ended program's job cannot be read: {e}");
                    return;
                }
            }
        }
    }
}

static JOBS: Mutex<Vec<(u32, usize)>> = Mutex::new(Vec::new());

const MAX_JOB_PROCESSES: usize = 1024;

pub fn job_processes(root: u32) -> Option<Vec<u32>> {
    let jobs = JOBS.lock().ok()?;
    let handle = jobs.iter().find(|(p, _)| *p == root).map(|(_, h)| *h as HANDLE)?;
    ids_in(handle)
}

fn ids_in(handle: HANDLE) -> Option<Vec<u32>> {
    let mut buf = vec![0u64; 1 + MAX_JOB_PROCESSES];
    let list = buf.as_mut_ptr().cast::<JOBOBJECT_BASIC_PROCESS_ID_LIST>();
    let ok = unsafe {
        QueryInformationJobObject(
            handle,
            JobObjectBasicProcessIdList,
            list.cast(),
            (buf.len() * std::mem::size_of::<u64>()) as u32,
            null_mut(),
        )
    };
    if ok == 0 && unsafe { GetLastError() } != ERROR_MORE_DATA {
        return None;
    }
    let (n, ids) = unsafe { ((*list).NumberOfProcessIdsInList as usize, std::ptr::addr_of!((*list).ProcessIdList)) };
    let ids = ids.cast::<usize>();
    Some((0..n.min(MAX_JOB_PROCESSES)).map(|i| unsafe { *ids.add(i) } as u32).collect())
}

impl Drop for Job {
    fn drop(&mut self) {
        self.give_up();
        unsafe { CloseHandle(self.0) };
    }
}

pub(crate) fn spawn(spec: &CommandSpec, size: PtySize, opts: &PtyOptions) -> io::Result<Spawned> {
    let s = start(spec, size, opts, Job::new())?;
    Ok(Spawned {
        reader: Box::new(s.reader),
        writer: Box::new(s.writer),
        control: Box::new(ConPtyControl { pc: Mutex::new(s.pc), describe: s.describe }),
        child: Box::new(s.child),
    })
}

struct Started {
    pc: PseudoConsole,
    child: WinChild,
    reader: File,
    writer: File,
    describe: String,
}

fn start(spec: &CommandSpec, size: PtySize, opts: &PtyOptions, job: io::Result<Job>) -> io::Result<Started> {
    let api = ConPtyApi::load(opts)?;

    let (mut in_r, mut in_w) = pipe()?;
    let (mut out_r, mut out_w) = pipe()?;

    let flags = api.flags(opts);
    let mut hpc: Hpcon = 0;
    let (hr, host) =
        missed::Host::of_what_is_opened(|| unsafe { (api.create)(coord(size), in_r.0, out_w.0, flags, &mut hpc) });
    if hr < 0 {
        return Err(io::Error::other(format!("CreatePseudoConsole failed: HRESULT {hr:#x}")));
    }
    let mut pc = PseudoConsole { hpc, api, job: None, end: None, missed: None };
    if let (Some(quiet), None) = (opts.end_missed_close, opts.end_grace) {
        pc.missed = host.map(|host| (host, quiet));
    }

    let job = job.map_err(|e| log::warn!("conpty: no job for this session's programs: {e}")).ok();
    let (child, job) = spawn_child(spec, pc.hpc, job)?;
    if let (Some(job), Ok(mut jobs)) = (job.as_ref(), JOBS.lock()) {
        jobs.push((child.pid, job.0 as usize));
    }
    pc.job = job;
    pc.end = opts.end_grace.and_then(|grace| Some((child.handle_of_its_own()?, grace)));

    in_r.take_and_close();
    out_w.take_and_close();

    let reader = unsafe { File::from_raw_handle(out_r.take() as RawHandle) };
    let writer = unsafe { File::from_raw_handle(in_w.take() as RawHandle) };
    let describe = format!("conpty {} flags={flags:#x}", pc.api.origin);
    Ok(Started { pc, child, reader, writer, describe })
}

impl OwnedH {
    fn take_and_close(&mut self) {
        let h = self.take();
        if !h.is_null() {
            unsafe { CloseHandle(h) };
        }
    }
}

struct PseudoConsole {
    hpc: Hpcon,
    api: ConPtyApi,
    job: Option<Job>,
    end: Option<(OwnedH, Duration)>,
    missed: Option<(missed::Host, Duration)>,
}

impl Drop for PseudoConsole {
    fn drop(&mut self) {
        let running =
            self.end.as_ref().filter(|(program, _)| unsafe { WaitForSingleObject(program.0, 0) } != WAIT_OBJECT_0);
        let closing = self.missed.take().and_then(|(host, quiet)| {
            let job = self.job.take()?;
            let at_the_close = host.programs(&job);
            Some(missed::Closing { host, job, at_the_close, quiet })
        });
        unsafe { (self.api.close)(self.hpc) };
        if let Some(closing) = closing {
            closing.look_after();
        }
        let Some((program, grace)) = running else { return };
        match self.job.as_ref() {
            Some(job) => job.end_what_is_left(*grace),
            None => {
                let ms = u32::try_from(grace.as_millis()).unwrap_or(INFINITE - 1).min(INFINITE - 1);
                if unsafe { WaitForSingleObject(program.0, ms) } != WAIT_OBJECT_0 {
                    log::info!("conpty: an ended program outlived the closed console: ended");
                    unsafe { TerminateProcess(program.0, 1) };
                }
            }
        }
    }
}

unsafe impl Send for PseudoConsole {}

struct ConPtyControl {
    pc: Mutex<PseudoConsole>,
    describe: String,
}

impl PtyControl for ConPtyControl {
    fn resize(&self, size: PtySize) -> io::Result<()> {
        let pc = self.pc.lock().unwrap();
        let hr = unsafe { (pc.api.resize)(pc.hpc, coord(size)) };
        if hr < 0 {
            return Err(io::Error::other(format!("ResizePseudoConsole failed: HRESULT {hr:#x}")));
        }
        Ok(())
    }
    fn describe(&self) -> String {
        self.describe.clone()
    }
}

struct WinChild {
    process: HANDLE,
    pid: u32,
}

unsafe impl Send for WinChild {}

impl Drop for WinChild {
    fn drop(&mut self) {
        unsafe { CloseHandle(self.process) };
    }
}

impl WinChild {
    fn handle_of_its_own(&self) -> Option<OwnedH> {
        let mut h: HANDLE = null_mut();
        let me = unsafe { GetCurrentProcess() };
        if unsafe { DuplicateHandle(me, self.process, me, &mut h, 0, 0, DUPLICATE_SAME_ACCESS) } == 0 {
            log::warn!(
                "conpty: a program that outlives its closed console is not ended: {}",
                last_error("DuplicateHandle")
            );
            return None;
        }
        Some(OwnedH(h))
    }

    fn exit_code(&self) -> io::Result<u32> {
        let mut code = 0u32;
        if unsafe { GetExitCodeProcess(self.process, &mut code) } == 0 {
            return Err(last_error("GetExitCodeProcess"));
        }
        Ok(code)
    }
}

impl ChildProcess for WinChild {
    fn pid(&self) -> Option<u32> {
        Some(self.pid)
    }
    fn try_wait(&mut self) -> io::Result<Option<ExitStatus>> {
        if unsafe { WaitForSingleObject(self.process, 0) } != WAIT_OBJECT_0 {
            return Ok(None);
        }
        let code = self.exit_code()?;
        Ok((code != STILL_ACTIVE).then_some(ExitStatus { code: Some(code), signal: None }))
    }
    fn wait(&mut self) -> io::Result<ExitStatus> {
        unsafe { WaitForSingleObject(self.process, INFINITE) };
        Ok(ExitStatus { code: Some(self.exit_code()?), signal: None })
    }
    fn kill(&mut self) -> io::Result<()> {
        if unsafe { TerminateProcess(self.process, 1) } == 0 {
            return Err(last_error("TerminateProcess"));
        }
        Ok(())
    }
}

struct AttrList {
    buf: Vec<u8>,
    job: Box<HANDLE>,
    inherit: Box<[HANDLE]>,
}

impl AttrList {
    fn new(hpc: Hpcon, job: Option<HANDLE>, inherit: &[HANDLE]) -> io::Result<Self> {
        let count = 1 + u32::from(job.is_some()) + u32::from(!inherit.is_empty());
        let mut size = 0usize;
        unsafe { InitializeProcThreadAttributeList(null_mut(), count, 0, &mut size) };
        let mut buf = vec![0u8; size];
        let list = buf.as_mut_ptr() as LPPROC_THREAD_ATTRIBUTE_LIST;
        if unsafe { InitializeProcThreadAttributeList(list, count, 0, &mut size) } == 0 {
            return Err(last_error("InitializeProcThreadAttributeList"));
        }
        let me = Self { buf, job: Box::new(job.unwrap_or(null_mut())), inherit: inherit.into() };
        let ok: BOOL = unsafe {
            UpdateProcThreadAttribute(
                list,
                0,
                PROC_THREAD_ATTRIBUTE_PSEUDOCONSOLE,
                hpc as *const c_void,
                std::mem::size_of::<Hpcon>(),
                null_mut(),
                null(),
            )
        };
        if ok == 0 {
            return Err(last_error("UpdateProcThreadAttribute"));
        }
        if job.is_some() {
            let ok: BOOL = unsafe {
                UpdateProcThreadAttribute(
                    list,
                    0,
                    PROC_THREAD_ATTRIBUTE_JOB_LIST,
                    &*me.job as *const HANDLE as *const c_void,
                    std::mem::size_of::<HANDLE>(),
                    null_mut(),
                    null(),
                )
            };
            if ok == 0 {
                return Err(last_error("UpdateProcThreadAttribute (job)"));
            }
        }
        if !me.inherit.is_empty() {
            let ok: BOOL = unsafe {
                UpdateProcThreadAttribute(
                    list,
                    0,
                    PROC_THREAD_ATTRIBUTE_HANDLE_LIST,
                    me.inherit.as_ptr() as *const c_void,
                    std::mem::size_of_val(&*me.inherit),
                    null_mut(),
                    null(),
                )
            };
            if ok == 0 {
                return Err(last_error("UpdateProcThreadAttribute (handles)"));
            }
        }
        Ok(me)
    }
    fn as_ptr(&mut self) -> LPPROC_THREAD_ATTRIBUTE_LIST {
        self.buf.as_mut_ptr() as LPPROC_THREAD_ATTRIBUTE_LIST
    }
}

impl Drop for AttrList {
    fn drop(&mut self) {
        unsafe { DeleteProcThreadAttributeList(self.as_ptr()) };
    }
}

fn spawn_child(spec: &CommandSpec, hpc: Hpcon, job: Option<Job>) -> io::Result<(WinChild, Option<Job>)> {
    let env = merged_env(&spec.env);
    let program = resolve_program_in(&spec.program, &env, spec.cwd.as_deref())?;
    if let Some(job) = job {
        match create_process(spec, &env, &program, hpc, Some(job.0), None) {
            Ok(child) => return Ok((child, Some(job))),
            Err(e) => {
                let child = create_process(spec, &env, &program, hpc, None, None)?;
                log::warn!("conpty: {} runs outside a job: {e}", program.display());
                return Ok((child, None));
            }
        }
    }
    Ok((create_process(spec, &env, &program, hpc, None, None)?, None))
}

fn let_programs_take_ctrl_c() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        // SAFETY: plain Win32 call; without a handler it only sets this process's own Ctrl+C attribute.
        if unsafe { SetConsoleCtrlHandler(None, 0) } == 0 {
            log::warn!("conpty: {}", last_error("SetConsoleCtrlHandler"));
        }
    });
}

fn create_process(
    spec: &CommandSpec,
    env: &[(OsString, OsString)],
    program: &Path,
    hpc: Hpcon,
    job: Option<HANDLE>,
    stdio: Option<[HANDLE; 3]>,
) -> io::Result<WinChild> {
    let_programs_take_ctrl_c();
    let mut cmdline = build_cmdline(program, &spec.args);
    let mut env_block = env_block(env);
    let cwd = spec.cwd.clone().or_else(|| std::env::current_dir().ok());
    let cwd_w = cwd.as_ref().map(|p| wide(p.as_os_str()));

    let mut attrs = AttrList::new(hpc, job, stdio.as_ref().map_or(&[], |h| h.as_slice()))?;
    let mut si: STARTUPINFOEXW = unsafe { std::mem::zeroed() };
    si.StartupInfo.cb = std::mem::size_of::<STARTUPINFOEXW>() as u32;
    let [input, output, error] = stdio.unwrap_or([INVALID_HANDLE_VALUE; 3]);
    si.StartupInfo.dwFlags = STARTF_USESTDHANDLES;
    si.StartupInfo.hStdInput = input;
    si.StartupInfo.hStdOutput = output;
    si.StartupInfo.hStdError = error;
    si.lpAttributeList = attrs.as_ptr();

    let mut pi: PROCESS_INFORMATION = unsafe { std::mem::zeroed() };
    let ok = unsafe {
        CreateProcessW(
            null(),
            cmdline.as_mut_ptr(),
            null(),
            null(),
            BOOL::from(stdio.is_some()),
            EXTENDED_STARTUPINFO_PRESENT | CREATE_UNICODE_ENVIRONMENT,
            env_block.as_mut_ptr() as *const c_void,
            cwd_w.as_ref().map_or(null(), |w| w.as_ptr()),
            &si.StartupInfo,
            &mut pi,
        )
    };
    if ok == 0 {
        return Err(last_error(&format!("CreateProcessW({})", program.display())));
    }
    unsafe { CloseHandle(pi.hThread) };
    Ok(WinChild { process: pi.hProcess, pid: pi.dwProcessId })
}

fn merged_env(changes: &[(OsString, Option<OsString>)]) -> Vec<(OsString, OsString)> {
    let mut env: Vec<(OsString, OsString)> = std::env::vars_os().collect();
    for (k, v) in changes {
        let ku = k.to_string_lossy().to_uppercase();
        env.retain(|(ek, _)| ek.to_string_lossy().to_uppercase() != ku);
        if let Some(v) = v {
            env.push((k.clone(), v.clone()));
        }
    }
    env
}

fn env_get<'a>(env: &'a [(OsString, OsString)], key: &str) -> Option<&'a OsString> {
    env.iter().find(|(k, _)| k.to_string_lossy().eq_ignore_ascii_case(key)).map(|(_, v)| v)
}

fn env_block(env: &[(OsString, OsString)]) -> Vec<u16> {
    let mut sorted: Vec<_> = env.to_vec();
    sorted.sort_by_key(|(k, _)| k.to_string_lossy().to_uppercase());
    let mut out = Vec::new();
    for (k, v) in sorted {
        out.extend(k.encode_wide());
        out.push(b'=' as u16);
        out.extend(v.encode_wide());
        out.push(0);
    }
    out.push(0);
    out
}

pub fn resolve_program(program: &OsStr, env: &[(OsString, OsString)]) -> io::Result<PathBuf> {
    resolve_program_in(program, env, None)
}

pub fn from_the_folder(program: &Path) -> bool {
    program.components().count() > 1
        && !matches!(program.components().next(), Some(std::path::Component::Prefix(_) | std::path::Component::RootDir))
}

pub fn resolve_program_in(program: &OsStr, env: &[(OsString, OsString)], folder: Option<&Path>) -> io::Result<PathBuf> {
    let p = Path::new(program);
    let has_ext = p.extension().is_some();
    let exts: Vec<String> = env_get(env, "PATHEXT")
        .map(|v| v.to_string_lossy().split(';').filter(|s| !s.is_empty()).map(str::to_owned).collect())
        .unwrap_or_else(|| vec![".COM".into(), ".EXE".into(), ".BAT".into(), ".CMD".into()]);
    let try_file = |base: &Path| -> Option<PathBuf> {
        if has_ext && base.is_file() {
            return Some(base.to_path_buf());
        }
        for e in &exts {
            let mut s = base.as_os_str().to_owned();
            s.push(e);
            let c = PathBuf::from(s);
            if c.is_file() {
                return Some(c);
            }
        }
        None
    };
    if p.components().count() > 1 || p.is_absolute() {
        let from = folder.filter(|_| from_the_folder(p)).map(|folder| folder.join(p));
        return try_file(from.as_deref().unwrap_or(p))
            .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, format!("{} not found", p.display())));
    }
    if let Some(path) = env_get(env, "PATH") {
        for dir in std::env::split_paths(path) {
            if let Some(found) = try_file(&dir.join(p)) {
                return Ok(found);
            }
        }
    }
    Err(io::Error::new(io::ErrorKind::NotFound, format!("{} not found on PATH", p.display())))
}

fn quote_arg(arg: &OsStr, out: &mut Vec<u16>) {
    let s: Vec<u16> = arg.encode_wide().collect();
    let needs = s.is_empty()
        || s.iter().any(|&c| c == b' ' as u16 || c == b'\t' as u16 || c == b'"' as u16 || c == b'\n' as u16);
    if !needs {
        out.extend(s);
        return;
    }
    out.push(b'"' as u16);
    let mut backslashes = 0usize;
    for c in s {
        if c == b'\\' as u16 {
            backslashes += 1;
            continue;
        }
        let n = if c == b'"' as u16 { backslashes * 2 + 1 } else { backslashes };
        out.extend(std::iter::repeat_n(b'\\' as u16, n));
        backslashes = 0;
        out.push(c);
    }
    out.extend(std::iter::repeat_n(b'\\' as u16, backslashes * 2));
    out.push(b'"' as u16);
}

fn quote_batch_arg(arg: &OsStr, force: bool, out: &mut Vec<u16>) {
    const PLAIN: &[u8] = br"#$*+-./:?@\_";
    let is = |c: u16, b: u8| c == b as u16;
    let mut s: Vec<u16> = Vec::new();
    for c in arg.encode_wide() {
        match (is(c, b'\r') || is(c, b'\n'), s.last()) {
            (true, Some(&last)) if is(last, b' ') => {}
            (true, _) => s.push(b' ' as u16),
            (false, _) => s.push(c),
        }
    }
    let needs = |c: &u16| match u8::try_from(*c) {
        Ok(b) if b.is_ascii() => !(b.is_ascii_alphanumeric() || PLAIN.contains(&b)),
        Ok(_) => *c < 0xa0,
        Err(_) => false,
    };
    let quote = force || s.is_empty() || s.last().is_some_and(|c| is(*c, b'\\')) || s.iter().any(needs);
    if quote {
        out.push(b'"' as u16);
    }
    let mut backslashes = 0usize;
    for c in s {
        if is(c, b'\\') {
            backslashes += 1;
        } else {
            if is(c, b'"') {
                out.extend(std::iter::repeat_n(b'\\' as u16, backslashes));
                out.push(b'"' as u16);
            } else if is(c, b'%') {
                out.extend(OsStr::new("%%cd:~,").encode_wide());
            }
            backslashes = 0;
        }
        out.push(c);
    }
    if quote {
        out.extend(std::iter::repeat_n(b'\\' as u16, backslashes));
        out.push(b'"' as u16);
    }
}

fn build_cmdline(program: &Path, args: &[OsString]) -> Vec<u16> {
    let is_batch =
        program.extension().map(|e| e.eq_ignore_ascii_case("cmd") || e.eq_ignore_ascii_case("bat")).unwrap_or(false);
    let mut line = Vec::new();
    if is_batch {
        if args.iter().any(|a| a.encode_wide().any(|c| c == b'\r' as u16 || c == b'\n' as u16)) {
            log::warn!(
                "conpty: {} is a batch file: the line breaks in its arguments are given as spaces",
                program.display()
            );
        }
        let comspec = std::env::var_os("ComSpec").unwrap_or_else(|| OsString::from("cmd.exe"));
        quote_arg(&comspec, &mut line);
        line.extend(OsStr::new(" /e:ON /v:OFF /d /s /c \"").encode_wide());
        quote_batch_arg(program.as_os_str(), true, &mut line);
        for a in args {
            line.push(b' ' as u16);
            quote_batch_arg(a, false, &mut line);
        }
        line.push(b'"' as u16);
    } else {
        quote_arg(program.as_os_str(), &mut line);
        for a in args {
            line.push(b' ' as u16);
            quote_arg(a, &mut line);
        }
    }
    line.push(0);
    line
}

#[allow(dead_code)]
fn lossy(w: &[u16]) -> String {
    OsString::from_wide(w).to_string_lossy().into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;
    use windows_sys::Win32::System::JobObjects::IsProcessInJob;
    use windows_sys::Win32::System::Threading::{
        CreateEventW, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE, PROCESS_TERMINATE,
    };

    const ENDED_BY_ITS_CONSOLE: u32 = 0xC000_013A;

    #[test]
    fn a_relative_program_with_a_folder_part_is_looked_for_from_the_folder_its_tab_gets() {
        use std::ffi::{OsStr, OsString};
        let dir = haetty_testkit::run_dir("pty-relative-program");
        let tab = dir.join("tab");
        std::fs::create_dir_all(tab.join("sub")).unwrap();
        std::fs::write(tab.join("sub").join("tool.exe"), "").unwrap();
        std::fs::write(tab.join("plain.cmd"), "").unwrap();
        let env: Vec<(OsString, OsString)> = vec![("PATHEXT".into(), ".COM;.EXE;.BAT;.CMD".into())];
        let found = |word: &str, folder: Option<&std::path::Path>| {
            super::resolve_program_in(OsStr::new(word), &env, folder).map_err(|e| e.kind())
        };
        let here = std::env::current_dir().unwrap();
        assert!(here.join("src").join("lib.rs").is_file() && !here.join("sub").exists(), "SETUP: {}", here.display());
        for word in [r"sub\tool.exe", r"sub\tool", "sub/tool.exe", r".\sub\tool", r".\plain", r"sub\..\plain.cmd"] {
            assert!(
                found(word, Some(&tab)).is_ok_and(|p| p.starts_with(&tab) && p.is_file()),
                "{word}: under the tab's folder"
            );
            assert_eq!(found(word, None), Err(std::io::ErrorKind::NotFound), "{word}: not under this process's folder");
        }
        for word in [r"src\lib.rs", r".\src\lib.rs", "src/lib.rs"] {
            assert_eq!(
                found(word, Some(&tab)),
                Err(std::io::ErrorKind::NotFound),
                "{word}: only under this process's folder"
            );
            assert!(
                found(word, None).is_ok(),
                "{word}: with no folder for the tab, from this process's folder as before"
            );
        }
        let whole = tab.join("sub").join("tool.exe");
        assert_eq!(found(&whole.display().to_string(), Some(&here)), Ok(whole), "a whole path is taken as it is");
        for kept in [r"\src\lib.rs", "C:lib.rs"] {
            assert!(!super::from_the_folder(std::path::Path::new(kept)), "{kept}: a root or a drive of its own");
        }
        assert!(!super::from_the_folder(std::path::Path::new("tool.exe")), "a bare name goes by the search path");
        let (_, node) = batch_file(&tab.join("tool"));
        let started = |spec: CommandSpec| start(&spec, PtySize::cells(80, 24), &in_box(), Job::new());
        let mut s = started(CommandSpec::new(r"tool\claude.cmd").args(["from", "the tab"]).cwd(&tab))
            .expect("a program under the tab's folder starts");
        assert!(ends_within(&mut s.child, 30).is_some(), "the batch file ended");
        let (folder, args) = haetty_testkit::fake::started(&node).expect("the program behind the batch file ran");
        assert_eq!(args, ["from", "the tab"]);
        assert_eq!(
            Path::new(&folder).canonicalize().unwrap(),
            tab.canonicalize().unwrap(),
            "it runs in the tab's folder"
        );
        for (spec, why) in [
            (
                CommandSpec::new(r"tool\claude.cmd"),
                "no folder for the tab: this process's folder, which has no such file",
            ),
            (
                CommandSpec::new(r"src\lib.rs").cwd(&tab),
                "a file under this process's folder is not looked at for the tab",
            ),
        ] {
            assert_eq!(started(spec).err().map(|e| e.kind()), Some(io::ErrorKind::NotFound), "{why}");
        }
        let own = |f: &str| std::fs::read_to_string(format!("{}/src/win/{f}", env!("CARGO_MANIFEST_DIR"))).unwrap();
        let starts = "resolve_program_in(&spec.program, &env, spec.cwd.as_deref())?";
        assert_eq!(own("mod.rs").split("#[cfg(test)]").next().unwrap().matches(starts).count(), 1);
        assert_eq!(own("console.rs").split("#[cfg(test)]").next().unwrap().matches(starts).count(), 1);
        haetty_testkit::remove_dir_all(&dir);
    }

    struct EndedWithTheTest(Option<Job>);

    impl EndedWithTheTest {
        fn job(&self) -> &Job {
            self.0.as_ref().expect("held until the test leaves")
        }

        fn processes(&self) -> u32 {
            self.job().processes().expect("QueryInformationJobObject")
        }

        fn empty_within(&self, seconds: u64) -> bool {
            let end = Instant::now() + Duration::from_secs(seconds);
            while self.processes() > 0 {
                if Instant::now() >= end {
                    return false;
                }
                std::thread::sleep(Duration::from_millis(50));
            }
            true
        }
    }

    impl EndedWithTheTest {
        fn watching(job: &Job) -> EndedWithTheTest {
            let mut h: HANDLE = null_mut();
            let me = unsafe { GetCurrentProcess() };
            assert_ne!(
                unsafe { DuplicateHandle(me, job.0, me, &mut h, 0, 0, DUPLICATE_SAME_ACCESS) },
                0,
                "DuplicateHandle"
            );
            EndedWithTheTest(Some(Job(h)))
        }

        fn end(&self) {
            assert_ne!(unsafe { TerminateJobObject(self.job().0, 9) }, 0, "TerminateJobObject");
        }
    }

    impl Drop for EndedWithTheTest {
        fn drop(&mut self) {
            if let Some(job) = self.0.take() {
                let handle = job.0;
                std::mem::forget(job);
                unsafe { TerminateJobObject(handle, 9) };
                unsafe { CloseHandle(handle) };
            }
        }
    }

    pub(super) fn plain(bytes: &[u8]) -> Vec<u8> {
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

    fn says(seen: &[u8], text: &str) -> bool {
        let (seen, text) = (plain(seen), plain(text.as_bytes()));
        seen.windows(text.len()).any(|w| w == text.as_slice())
    }

    #[test]
    fn a_text_that_the_console_draws_in_parts_is_found() {
        let drawn = b"\x1b[?25l\x1b[HEnter passp\x1b[?25h\x1b[?25l\x1b[1;12Hhrase for\x1b]0;t\x07\r\n key 'k': ";
        assert!(says(drawn, "passphrase for key"));
        assert!(!says(drawn, "passphrase of key"));
        assert!(!drawn.windows(10).any(|w| w == b"passphrase"), "the bytes alone do not hold it");
    }

    const PING_RUNS: &str = "127.0.0.1";

    #[test]
    fn the_command_line_in_the_title_is_not_taken_for_the_running_ping() {
        let title = b"\x1b[?25l\x1b]0;C:\\Windows\\cmd.exe - ping  -n 180 127.0.0.1\x07\x1b[?25h";
        assert!((1..=title.len()).all(|n| !says(&title[..n], PING_RUNS)), "however much of it has come");
        assert!(says(&[&title[..], b"\r\nPinging 127.0.0.1 with 32 bytes of data:"].concat(), PING_RUNS));
    }

    fn shows(mut console: File, text: &'static str, seconds: u64) -> bool {
        let (shown, wait) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let mut seen = Vec::new();
            let mut buf = [0u8; 4096];
            let mut told = false;
            while let Ok(n) = console.read(&mut buf) {
                if n == 0 {
                    break;
                }
                if !told {
                    seen.extend_from_slice(&buf[..n]);
                    told = says(&seen, text);
                    if told {
                        let _ = shown.send(());
                    }
                }
            }
        });
        wait.recv_timeout(Duration::from_secs(seconds)).is_ok()
    }

    fn in_box() -> PtyOptions {
        PtyOptions { conpty_sideload: false, conpty_embedded: false, ..PtyOptions::default() }
    }

    fn cmd(line: &str) -> CommandSpec {
        CommandSpec::new("cmd.exe").arg("/c").arg(line)
    }

    fn ends_within(child: &mut WinChild, seconds: u64) -> Option<ExitStatus> {
        let end = std::time::Instant::now() + std::time::Duration::from_secs(seconds);
        loop {
            if let Some(st) = child.try_wait().unwrap() {
                return Some(st);
            }
            if std::time::Instant::now() >= end {
                return None;
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
    }

    fn in_job(child: &WinChild, job: &Job) -> bool {
        let mut inside: BOOL = 0;
        assert_ne!(unsafe { IsProcessInJob(child.process, job.0, &mut inside) }, 0, "IsProcessInJob");
        inside != 0
    }

    fn batch_file(folder: &Path) -> (PathBuf, PathBuf) {
        let node = folder.join("node.exe");
        haetty_testkit::fake::recording(&node);
        let batch = folder.join("claude.cmd");
        std::fs::write(&batch, "@\"%~dp0node.exe\" %*\r\n").unwrap();
        (batch, node)
    }

    fn through_a_batch_file(folder: &Path, args: &[&str]) -> io::Result<Vec<String>> {
        let (batch, node) = batch_file(folder);
        let spec = CommandSpec::new(&batch).args(args.iter().copied());
        let mut s = start(&spec, PtySize::cells(80, 24), &in_box(), Job::new())?;
        assert!(ends_within(&mut s.child, 30).is_some(), "the batch file ended");
        Ok(haetty_testkit::fake::started(&node).map(|(_, args)| args).unwrap_or_else(|| vec!["<not started>".into()]))
    }

    #[test]
    fn a_batch_file_in_a_folder_with_spaces_hands_on_every_argument_whole() {
        let dir = haetty_testkit::run_dir("pty-batch");
        let cases: &[&[&str]] = &[
            &["--model", "opus"],
            &["--append-system-prompt", "be brief", "한글 두 단어"],
            &["a&b", "x|y", "<in>", ">out", "^caret", "(p)", "a,b;c=d"],
            &["100%", "%PATH%", "%ComSpec%", "!x!", "%"],
            &["a\"b", "say \"hi & bye\" ok", "\"quoted\"", r#"C:\a b\"x"#],
            &[r"C:\dir with space\", r"C:\plain\", "", "last"],
        ];
        for (n, args) in cases.iter().enumerate() {
            let folder = dir.join(format!("Program Files 폴더 {n}")).join("nodejs");
            assert_eq!(through_a_batch_file(&folder, args).unwrap(), *args, "case {n}");
        }
        let prompt = "haetty task t1: 파서\r\n\r\nSTATUS: verified | blocked & more\n\"x\" 100%\n";
        let got = through_a_batch_file(&dir.join("a b").join("nodejs"), &["--model", "opus", prompt, "after"]).unwrap();
        assert_eq!(
            got,
            ["--model", "opus", "haetty task t1: 파서 STATUS: verified | blocked & more \"x\" 100% ", "after"],
            "a batch file's line cannot hold a line break: each run of them arrives as one space, nothing is cut"
        );
        haetty_testkit::remove_dir_all(&dir);
    }

    #[test]
    fn the_command_line_of_a_batch_file_is_written_for_cmd() {
        let os = |a: &[&str]| a.iter().map(OsString::from).collect::<Vec<_>>();
        let line = |program: &str, args: &[&str]| {
            let l = build_cmdline(Path::new(program), &os(args));
            assert_eq!(l.last(), Some(&0));
            lossy(&l[..l.len() - 1])
        };
        let comspec = std::env::var("ComSpec").unwrap_or_else(|_| "cmd.exe".into());
        let batch = |rest: &str| format!("{comspec} /e:ON /v:OFF /d /s /c \"{rest}\"");
        assert_eq!(
            line(r"C:\Program Files\nodejs\claude.cmd", &["--model", "opus", "two words"]),
            batch(r#""C:\Program Files\nodejs\claude.cmd" --model opus "two words""#)
        );
        assert_eq!(
            line(r"C:\x\claude.CMD", &["a&b", "100%", r#"say "hi""#, r"C:\d\", "", "one\r\n\ntwo"]),
            batch(r#""C:\x\claude.CMD" "a&b" "100%%cd:~,%" "say ""hi""" "C:\d\\" "" "one two""#)
        );
        assert_eq!(line(r"C:\x\run.bat", &[]), batch(r#""C:\x\run.bat""#));
        assert_eq!(
            line(r"C:\Program Files\x\claude.exe", &["a&b", "two words", r#"say "hi""#, "one\ntwo", r"C:\d d\"]),
            "\"C:\\Program Files\\x\\claude.exe\" a&b \"two words\" \"say \\\"hi\\\"\" \"one\ntwo\" \"C:\\d d\\\\\"",
            "a program started directly gets its words by the C runtime's rules, line breaks included"
        );
    }

    #[test]
    fn a_session_s_program_starts_in_its_job_and_the_closed_console_ends_it() {
        let mut s = start(&cmd("ping -n 180 127.0.0.1"), PtySize::cells(80, 24), &in_box(), Job::new()).unwrap();
        let job = EndedWithTheTest(Some(s.pc.job.take().expect("the session keeps its job")));
        assert!(in_job(&s.child, job.job()), "the program is in the session's job");
        assert!(shows(s.reader, PING_RUNS, 120), "the program started ping, and ping writes on the console");
        assert!(job.processes() >= 2, "both are in the session's job");
        assert!(s.child.try_wait().unwrap().is_none(), "and the program runs");
        drop(s.pc);
        assert_eq!(
            ends_within(&mut s.child, 20).and_then(|st| st.code),
            Some(ENDED_BY_ITS_CONSOLE),
            "the closed console ended the program"
        );
        assert!(job.empty_within(20), "and what the program had started");
    }

    #[test]
    fn without_a_job_the_session_starts_as_it_did() {
        let no_job = Err(io::Error::other("no job on this system"));
        let mut s = start(&cmd("exit 3"), PtySize::cells(80, 24), &in_box(), no_job).unwrap();
        assert!(s.pc.job.is_none());
        assert!(crate::is_system_console_host(&s.describe), "Windows' own console host is named so: {}", s.describe);
        assert!(!crate::is_system_console_host("conpty embedded 1.25.260930003 flags=0x8"));
        assert!(!crate::is_system_console_host("unix-pty"));
        assert_eq!(ends_within(&mut s.child, 20).and_then(|st| st.code), Some(3));
    }

    #[test]
    fn a_job_the_program_cannot_join_is_left_out_and_the_session_starts() {
        let not_a_job = unsafe { CreateEventW(null(), 1, 0, null()) };
        assert!(!not_a_job.is_null());
        let mut s = start(&cmd("exit 4"), PtySize::cells(80, 24), &in_box(), Ok(Job(not_a_job))).unwrap();
        assert!(s.pc.job.is_none(), "the handle that is no job is given up");
        assert_eq!(ends_within(&mut s.child, 20).and_then(|st| st.code), Some(4));
    }

    #[test]
    fn a_job_given_up_in_order_ends_nothing() {
        let job = Job::new().unwrap();
        let mut s = start(&cmd("ping -n 60 127.0.0.1 > nul"), PtySize::cells(80, 24), &in_box(), Ok(job)).unwrap();
        let job = s.pc.job.take().expect("the session keeps its job");
        assert!(in_job(&s.child, &job));
        drop(job);
        assert!(ends_within(&mut s.child, 2).is_none(), "the program runs on after its job was given up");
        drop(s.pc);
        assert!(ends_within(&mut s.child, 20).is_some());
    }

    #[test]
    fn a_job_closed_with_its_limit_ends_its_programs() {
        let job = Job::new().unwrap();
        let mut s = start(&cmd("ping -n 60 127.0.0.1 > nul"), PtySize::cells(80, 24), &in_box(), Ok(job)).unwrap();
        let job = s.pc.job.take().expect("the session keeps its job");
        let handle = job.0;
        std::mem::forget(job);
        unsafe { CloseHandle(handle) };
        assert!(ends_within(&mut s.child, 10).is_some(), "what a killed owner's closing handle does");
    }

    const LETS_GO: &str = "HAETTY_TEST_LETS_GO_OF_ITS_CONSOLE";
    const CREATE_BREAKAWAY_FROM_JOB: u32 = 0x0100_0000;

    struct EndedByItsHandle(OwnedH);

    impl EndedByItsHandle {
        fn of_the_program_told_in(file: &Path) -> EndedByItsHandle {
            let end = Instant::now() + Duration::from_secs(60);
            while !file.exists() {
                assert!(Instant::now() < end, "{} was not written", file.display());
                std::thread::sleep(Duration::from_millis(20));
            }
            let pid: u32 = std::fs::read_to_string(file).unwrap().parse().unwrap();
            let h = unsafe {
                OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE | PROCESS_TERMINATE, 0, pid)
            };
            assert!(!h.is_null(), "OpenProcess {pid}");
            let opened = OwnedH(h);
            assert!(haetty_testkit::held::Held::told_in(file).is_some(), "{pid} is the program told in the file");
            EndedByItsHandle(opened)
        }

        fn ended_within(&self, seconds: u32) -> Option<u32> {
            if unsafe { WaitForSingleObject(self.0 .0, seconds * 1000) } != WAIT_OBJECT_0 {
                return None;
            }
            let mut code = 0;
            unsafe { GetExitCodeProcess(self.0 .0, &mut code) };
            Some(code)
        }

        fn in_job(&self, job: &Job) -> bool {
            let mut inside = 0;
            assert_ne!(unsafe { IsProcessInJob(self.0 .0, job.0, &mut inside) }, 0, "IsProcessInJob");
            inside != 0
        }
    }

    impl Drop for EndedByItsHandle {
        fn drop(&mut self) {
            unsafe { TerminateProcess(self.0 .0, 9) };
        }
    }

    fn this_test(name: &str, told: &Path) -> CommandSpec {
        CommandSpec::new(std::env::current_exe().unwrap())
            .args(["--exact", &format!("win::tests::{name}"), "--nocapture"])
            .env(LETS_GO, told)
    }

    #[test]
    fn lets_go_of_its_console() {
        let Some(told) = std::env::var_os(LETS_GO).map(PathBuf::from) else { return };
        if told.extension().is_some_and(|e| e == "starter") {
            let gone = told.with_extension("gone");
            let spec = this_test("lets_go_of_its_console", &gone);
            let left_running = std::process::Command::new(&spec.program).args(&spec.args).env(LETS_GO, &gone).spawn();
            std::mem::forget(left_running.unwrap());
            return;
        }
        let told = if told.extension().is_some_and(|e| e == "leaver") {
            use std::os::windows::process::CommandExt;
            for (name, asks_to_leave) in [("left", CREATE_BREAKAWAY_FROM_JOB), ("stayed", 0)] {
                let gone = told.with_file_name(format!("{name}.gone"));
                let spec = this_test("lets_go_of_its_console", &gone);
                let mut program = std::process::Command::new(&spec.program);
                program.args(&spec.args).env(LETS_GO, &gone);
                let left_running = program.creation_flags(asks_to_leave).spawn().or_else(|e| match e.raw_os_error() {
                    Some(5) => program.creation_flags(0).spawn(),
                    _ => Err(e),
                });
                std::mem::forget(left_running.unwrap());
            }
            told.with_extension("gone")
        } else {
            told
        };
        assert_ne!(unsafe { windows_sys::Win32::System::Console::FreeConsole() }, 0, "FreeConsole");
        std::fs::write(told.with_extension("tmp"), std::process::id().to_string()).unwrap();
        std::fs::rename(told.with_extension("tmp"), &told).unwrap();
        std::thread::sleep(Duration::from_secs(40));
    }

    fn started_and_let_go(told: &Path, grace: Option<Duration>, job: io::Result<Job>) -> Started {
        let opts = PtyOptions { end_grace: grace, ..in_box() };
        let mut s = start(&this_test("lets_go_of_its_console", told), PtySize::cells(80, 24), &opts, job).unwrap();
        let mut session = s.reader.try_clone().unwrap();
        std::thread::spawn(move || {
            let mut buf = [0u8; 4096];
            while let Ok(1..) = session.read(&mut buf) {}
        });
        let end = Instant::now() + Duration::from_secs(60);
        while !told.with_extension("gone").exists() {
            assert!(Instant::now() < end, "no program let go of the session's console");
            std::thread::sleep(Duration::from_millis(20));
        }
        if told.extension().is_some_and(|e| e == "starter") {
            assert!(ends_within(&mut s.child, 20).is_some(), "the starter left");
        }
        s
    }

    #[test]
    fn a_program_that_missed_the_close_runs_on_in_a_session_and_is_ended_after_the_grace_where_asked() {
        let dir = haetty_testkit::run_dir("missed-close");
        let grace = Duration::from_millis(700);
        let mut kept = started_and_let_go(&dir.join("kept.gone"), None, Job::new());
        let job = EndedWithTheTest::watching(kept.pc.job.as_ref().expect("the session keeps its job"));
        drop(kept.pc);
        assert!(
            ends_within(&mut kept.child, 2).is_none(),
            "a session's program that missed the close runs on, as before"
        );
        job.end();
        assert!(job.empty_within(10));

        let mut ended = started_and_let_go(&dir.join("ended.gone"), Some(grace), Job::new());
        let job = EndedWithTheTest::watching(ended.pc.job.as_ref().expect("the session keeps its job"));
        let t0 = Instant::now();
        drop(ended.pc);
        assert!(t0.elapsed() >= grace, "the program had its grace: {:?}", t0.elapsed());
        assert_eq!(ends_within(&mut ended.child, 5).and_then(|st| st.code), Some(1), "then it was ended with its job");
        assert!(job.empty_within(5), "{} left", job.processes());

        let no_job = Err(io::Error::other("no job on this system"));
        let mut alone = started_and_let_go(&dir.join("alone.gone"), Some(grace), no_job);
        assert!(alone.pc.job.is_none());
        let t0 = Instant::now();
        drop(alone.pc);
        let waited = t0.elapsed();
        let ended = ends_within(&mut alone.child, 5);
        let _ = alone.child.kill();
        assert!(waited >= grace, "the program had its grace: {waited:?}");
        assert_eq!(ended.and_then(|st| st.code), Some(1), "without a job, by its own handle");
        haetty_testkit::remove_dir_all(&dir);
    }

    #[test]
    fn what_asks_to_leave_a_session_s_job_stays_in_it_and_is_ended_with_the_rest_after_the_grace() {
        let dir = haetty_testkit::run_dir("stays-in-the-job");
        let mut s = started_and_let_go(&dir.join("root.leaver"), Some(Duration::from_millis(700)), Job::new());
        let asked = EndedByItsHandle::of_the_program_told_in(&dir.join("left.gone"));
        let other = EndedByItsHandle::of_the_program_told_in(&dir.join("stayed.gone"));
        let job = EndedWithTheTest::watching(s.pc.job.as_ref().expect("the session keeps its job"));
        assert!(asked.in_job(job.job()), "no program leaves a session's job, also one that asks to");
        assert!(other.in_job(job.job()), "what did not ask is in the job");
        drop(s.pc);
        assert_eq!(ends_within(&mut s.child, 5).and_then(|st| st.code), Some(1), "the program that missed the close");
        assert_eq!(other.ended_within(5), Some(1), "what it started");
        assert_eq!(asked.ended_within(5), Some(1), "and what asked to leave are ended after the grace");
        assert!(job.empty_within(5), "{} left", job.processes());
        haetty_testkit::remove_dir_all(&dir);
    }

    #[test]
    fn the_grace_is_not_waited_for_a_program_the_close_ends_and_what_an_ended_program_left_stays() {
        let dir = haetty_testkit::run_dir("grace-not-waited");
        let long = Duration::from_secs(60);
        let opts = PtyOptions { end_grace: Some(long), ..in_box() };
        let mut s = start(&cmd("ping -n 180 127.0.0.1"), PtySize::cells(80, 24), &opts, Job::new()).unwrap();
        assert!(shows(s.reader.try_clone().unwrap(), PING_RUNS, 120), "ping writes on the console");
        let t0 = Instant::now();
        drop(s.pc);
        assert!(t0.elapsed() < Duration::from_secs(30), "the close ended the program and nothing was waited for");
        assert_eq!(ends_within(&mut s.child, 20).and_then(|st| st.code), Some(ENDED_BY_ITS_CONSOLE));

        let left = started_and_let_go(&dir.join("left.starter"), Some(long), Job::new());
        let job = EndedWithTheTest::watching(left.pc.job.as_ref().expect("the session keeps its job"));
        let t0 = Instant::now();
        drop(left.pc);
        assert!(
            t0.elapsed() < Duration::from_secs(30),
            "the program had ended before the close: nothing is waited for"
        );
        std::thread::sleep(Duration::from_millis(500));
        assert!(job.processes() >= 1, "and what it had started runs on, as after a closed tab");
        job.end();
        assert!(job.empty_within(10));
        haetty_testkit::remove_dir_all(&dir);
    }

    const STAYS: &str = "HAETTY_TEST_STAYS_AFTER_ITS_CONSOLE";
    const STARTS: &str = "HAETTY_TEST_STARTS_ANOTHER";
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    const CTRL_CLOSE_EVENT: u32 = 2;
    const OF_A_WINDOW: u16 = 2;

    fn told(file: &Path) {
        std::fs::write(file.with_extension("tmp"), std::process::id().to_string()).unwrap();
        std::fs::rename(file.with_extension("tmp"), file).unwrap();
    }

    fn as_a_window_s_program(to: &Path) {
        let mut exe = std::fs::read(std::env::current_exe().unwrap()).unwrap();
        let header = u32::from_le_bytes(exe[0x3c..0x40].try_into().unwrap()) as usize;
        exe[header + 0x5c..header + 0x5e].copy_from_slice(&OF_A_WINDOW.to_le_bytes());
        std::fs::write(haetty_testkit::check(to), exe).unwrap();
    }

    unsafe extern "system" fn holds_the_close(event: u32) -> BOOL {
        if event == CTRL_CLOSE_EVENT {
            let file = PathBuf::from(std::env::var_os(STAYS).unwrap());
            let slow = file.extension().is_some_and(|e| e == "slow");
            std::thread::sleep(Duration::from_secs(if slow { 4 } else { 60 }));
            told(&file.with_extension("finished"));
        }
        1
    }

    #[test]
    fn stays_after_its_console() {
        let Some(file) = std::env::var_os(STAYS).map(PathBuf::from) else { return };
        if let Some(later) = std::env::var_os(STARTS) {
            let started = std::process::Command::new(std::env::current_exe().unwrap())
                .args(["--exact", "win::tests::stays_after_its_console", "--nocapture"])
                .env(STAYS, &later)
                .env_remove(STARTS)
                .spawn();
            std::mem::forget(started.unwrap());
        }
        match file.extension().and_then(|e| e.to_str()) {
            Some("holds" | "slow") => {
                assert_ne!(unsafe { SetConsoleCtrlHandler(Some(holds_the_close), 1) }, 0, "SetConsoleCtrlHandler")
            }
            Some("gone") => {
                assert_ne!(unsafe { windows_sys::Win32::System::Console::FreeConsole() }, 0, "FreeConsole")
            }
            Some("starter") => {
                use std::os::windows::process::CommandExt;
                let me = std::env::current_exe().unwrap();
                let window = file.with_file_name("window.exe");
                for (program, name, flags) in [
                    (&me, "shares.console", 0),
                    (&me, "own.console", CREATE_NO_WINDOW),
                    (&me, "let_go.gone", 0),
                    (&window, "window.program", 0),
                ] {
                    let started = std::process::Command::new(program)
                        .args(["--exact", "win::tests::stays_after_its_console", "--nocapture"])
                        .env(STAYS, file.with_file_name(name))
                        .creation_flags(flags)
                        .spawn();
                    std::mem::forget(started.unwrap());
                }
            }
            _ => {}
        }
        told(&file);
        std::thread::sleep(Duration::from_secs(120));
    }

    fn started_to_stay(file: &Path, after: Option<Duration>, job: io::Result<Job>) -> Started {
        let opts = PtyOptions { end_missed_close: after, ..in_box() };
        let program = this_test("stays_after_its_console", file).env(STAYS, file).env_remove(LETS_GO);
        let s = start(&program, PtySize::cells(80, 24), &opts, job).unwrap();
        let mut session = s.reader.try_clone().unwrap();
        std::thread::spawn(move || {
            let mut buf = [0u8; 4096];
            while let Ok(1..) = session.read(&mut buf) {}
        });
        s
    }

    #[test]
    fn only_what_still_names_the_closed_console_is_ended() {
        let dir = haetty_testkit::run_dir("names-the-console");
        as_a_window_s_program(&dir.join("window.exe"));
        let mut s = started_to_stay(&dir.join("root.starter"), Some(Duration::from_secs(60)), Job::new());
        let [shares, own, let_go, window] = ["shares.console", "own.console", "let_go.gone", "window.program"]
            .map(|name| EndedByItsHandle::of_the_program_told_in(&dir.join(name)));
        let job = EndedWithTheTest::watching(s.pc.job.as_ref().expect("the session keeps its job"));
        for program in [&shares, &own, &let_go, &window] {
            assert!(program.in_job(job.job()), "what the program started is in the session's job");
        }
        let root = s.child.handle_of_its_own().unwrap();
        let (host, _) = s.pc.missed.as_ref().expect("the time its console was opened at is kept");
        assert!(host.is_named_by(root.0) && host.is_named_by(shares.0 .0));
        assert_eq!(missed::console_host(window.0 .0), None, "a window's program has no console");
        let by_id = |pid| OwnedH(unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) });
        assert!(host.is(by_id(missed::console_host(root.0).unwrap()).0));
        let its_own = by_id(missed::console_host(own.0 .0).expect("a console of its own has a host"));
        let (_, any_time) = missed::Host::of_what_is_opened(|| ());
        let any_time = any_time.unwrap().of_any_time();
        assert!(any_time.is(by_id(missed::console_host(root.0).unwrap()).0));
        assert!(!any_time.is(root.0), "a program that this process started, but no console host");
        assert!(!any_time.is(its_own.0), "a console host that another program started");

        let another = start(&cmd("ping -n 180 127.0.0.1"), PtySize::cells(80, 24), &in_box(), Job::new()).unwrap();
        assert!(shows(another.reader.try_clone().unwrap(), PING_RUNS, 120), "another tab's program is on its console");
        assert!(any_time.is_named_by(another.child.process), "on a console that this process opened");
        assert!(!host.is_named_by(another.child.process), "but at another time");
        let open = s.pc.job.as_ref().unwrap();
        assert_eq!(missed::end_what_names(host, open), 2, "the program and what shares its console");
        assert_eq!(ends_within(&mut s.child, 10).and_then(|st| st.code), Some(1));
        assert_eq!(shares.ended_within(10), Some(1));
        drop(s.pc);
        assert_eq!(own.ended_within(1), None, "a program with a console of its own runs on");
        assert_eq!(let_go.ended_within(0), None, "a program that let go of the console runs on");
        assert_eq!(window.ended_within(0), None, "a window's program runs on");
        assert!(unsafe { WaitForSingleObject(another.child.process, 0) } != WAIT_OBJECT_0, "and so does another tab's");
        job.end();
        assert!(job.empty_within(10));
        haetty_testkit::remove_dir_all(&dir);
    }

    #[test]
    fn a_program_that_still_names_its_console_some_time_after_the_close_is_ended() {
        let dir = haetty_testkit::run_dir("missed-and-ended");
        for (name, job, code) in
            [("job", Job::new(), 1), ("no-job", Err(io::Error::other("no job on this system")), ENDED_BY_ITS_CONSOLE)]
        {
            let file = dir.join(name).with_extension("holds");
            let mut s = started_to_stay(&file, Some(Duration::from_millis(300)), job);
            let program = EndedByItsHandle::of_the_program_told_in(&file);
            drop(s.pc);
            assert_eq!(program.ended_within(30), Some(code), "{name}: by haetty with a job, else by its console");
            assert!(ends_within(&mut s.child, 5).is_some());
        }
        haetty_testkit::remove_dir_all(&dir);
    }

    #[test]
    fn programs_that_are_told_of_the_close_one_after_the_other_all_finish() {
        let dir = haetty_testkit::run_dir("one-after-the-other");
        let (first, later) = (dir.join("first.slow"), dir.join("later.slow"));
        let opts = PtyOptions { end_missed_close: Some(Duration::from_secs(6)), ..in_box() };
        let program = this_test("stays_after_its_console", &first).env(STAYS, &first).env(STARTS, &later);
        let s = start(&program.env_remove(LETS_GO), PtySize::cells(80, 24), &opts, Job::new()).unwrap();
        let mut session = s.reader.try_clone().unwrap();
        std::thread::spawn(move || {
            let mut buf = [0u8; 4096];
            while let Ok(1..) = session.read(&mut buf) {}
        });
        let programs = [&first, &later].map(|file| EndedByItsHandle::of_the_program_told_in(file));
        drop(s.pc);
        assert_eq!(programs[0].ended_within(60), Some(ENDED_BY_ITS_CONSOLE), "the one that is told last");
        for file in [&first, &later] {
            assert!(file.with_extension("finished").exists(), "{} was cut off", file.display());
        }
        haetty_testkit::remove_dir_all(&dir);
    }

    #[test]
    fn a_close_does_not_wait_for_what_is_looked_for_after_it() {
        let dir = haetty_testkit::run_dir("not-waited");
        let file = dir.join("root.gone");
        let mut s = started_to_stay(&file, Some(Duration::from_secs(60)), Job::new());
        let _program = EndedByItsHandle::of_the_program_told_in(&file);
        let t0 = Instant::now();
        drop(s.pc);
        assert!(t0.elapsed() < Duration::from_secs(30), "{:?}", t0.elapsed());
        assert!(ends_within(&mut s.child, 0).is_none(), "the program outlived the close");
        drop(_program);
        assert!(ends_within(&mut s.child, 10).is_some());
        haetty_testkit::remove_dir_all(&dir);
    }

    const HOLDS: &str = "HAETTY_TEST_CONSOLE_HOLDER";

    #[test]
    fn holds_a_console_of_its_own() {
        let Some(told) = std::env::var_os(HOLDS) else { return };
        let (dir, shipped) = (PathBuf::from(&told), told.to_string_lossy().ends_with("shipped"));
        let opts = PtyOptions {
            conpty_sideload: false,
            conpty_embedded: shipped,
            conpty_dir: Some(dir.join("conpty")),
            ..PtyOptions::default()
        };
        let (console, mut out, _keys) = Console::open(PtySize::cells(200, 30), &opts).unwrap();
        let asking = dir.parent().unwrap().join("asking.exe");
        let piped = console.start(&CommandSpec::new(&asking).args(["--secret", "s"])).unwrap();
        let mut seen = Vec::new();
        let mut buf = [0u8; 4096];
        while !says(&seen, "passphrase") {
            let n = out.read(&mut buf).unwrap();
            assert_ne!(n, 0, "the console ended before the question");
            seen.extend_from_slice(&buf[..n]);
            std::fs::write(dir.join("seen"), &seen).unwrap();
        }
        std::fs::write(dir.join("holds.tmp"), format!("{} {}", piped.program.pid(), console.describe())).unwrap();
        std::fs::rename(dir.join("holds.tmp"), dir.join("holds")).unwrap();
        std::thread::sleep(Duration::from_secs(300));
    }

    #[test]
    fn a_console_opened_inside_a_session_ends_with_its_opener_and_ends_no_other_session() {
        let dir = haetty_testkit::run_dir("console-in-session");
        haetty_testkit::fake::asking(&dir.join("asking.exe"));
        let mut other =
            start(&cmd("ping -n 300 127.0.0.1 > nul"), PtySize::cells(80, 24), &in_box(), Job::new()).unwrap();
        let other_job = EndedWithTheTest(Some(other.pc.job.take().expect("the session keeps its job")));
        for host in ["own", "shipped"] {
            let told = dir.join(host);
            std::fs::create_dir_all(&told).unwrap();
            let spec = CommandSpec::new(std::env::current_exe().unwrap())
                .args(["--exact", "win::tests::holds_a_console_of_its_own", "--nocapture"])
                .env(HOLDS, &told);
            let mut s = start(&spec, PtySize::cells(120, 30), &in_box(), Job::new()).unwrap();
            let job = EndedWithTheTest(Some(s.pc.job.take().expect("the session keeps its job")));
            let mut session = s.reader;
            let printed = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
            let prints = printed.clone();
            std::thread::spawn(move || {
                let mut buf = [0u8; 4096];
                while let Ok(n @ 1..) = session.read(&mut buf) {
                    prints.lock().unwrap().extend_from_slice(&buf[..n]);
                }
            });
            let end = Instant::now() + Duration::from_secs(60);
            while !told.join("holds").exists() {
                assert!(
                    Instant::now() < end,
                    "{host}: the session's program saw no question on a console of its own; that console: {:?}; the \
                     session: \"{}\"",
                    std::fs::read(told.join("seen")).map(|b| b.escape_ascii().to_string()),
                    printed.lock().unwrap().escape_ascii()
                );
                assert!(s.child.try_wait().unwrap().is_none(), "{host}: the session's program ended");
                std::thread::sleep(Duration::from_millis(50));
            }
            let holds = std::fs::read_to_string(told.join("holds")).unwrap();
            assert_eq!(
                crate::is_system_console_host(holds.split_once(' ').unwrap().1),
                host == "own" || !cfg!(feature = "embedded-conpty"),
                "{holds}"
            );
            assert!(
                job.processes() >= 3,
                "{host}: the opener, its console's host and the program on it are in the session's job: {}",
                job.processes()
            );
            s.child.kill().unwrap();
            assert!(
                job.empty_within(30),
                "{host}: the opener was ended and closed nothing, yet its console's host and program stay: {} left",
                job.processes()
            );
            drop(s.pc);
        }
        assert!(other.child.try_wait().unwrap().is_none(), "the session that was there before runs on");
        assert!(other_job.processes() >= 2, "with what it started: {}", other_job.processes());
        haetty_testkit::remove_dir_all(&dir);
    }

    const LIKE_THE_DAEMON: &str = "HAETTY_TEST_LIKE_THE_DAEMON";

    fn pinging() -> (Started, std::sync::mpsc::Receiver<()>) {
        let mut s = start(&cmd("ping -n 90 127.0.0.1"), PtySize::cells(80, 24), &in_box(), Job::new()).unwrap();
        let mut output = s.reader.try_clone().unwrap();
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let (mut seen, mut buf) = (Vec::new(), [0u8; 4096]);
            while let Ok(n @ 1..) = output.read(&mut buf) {
                seen.extend_from_slice(&buf[..n]);
                if says(&seen, PING_RUNS) {
                    let _ = tx.send(());
                }
            }
        });
        assert!(s.child.try_wait().unwrap().is_none());
        (s, rx)
    }

    #[test]
    fn ctrl_c_ends_the_program_of_one_session_of_a_starter_that_ignores_it() {
        use crate::SpawnSerial;
        use std::io::Write;
        use std::os::windows::process::CommandExt;
        const DETACHED_PROCESS: u32 = 0x0000_0008;
        const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
        let name = "ctrl_c_ends_the_program_of_one_session_of_a_starter_that_ignores_it";
        if let Some(told) = std::env::var_os(LIKE_THE_DAEMON).map(PathBuf::from) {
            let ((mut one, one_up), (mut other, other_up)) = (pinging(), pinging());
            let up = Duration::from_secs(20);
            one_up.recv_timeout(up).expect("the first session's ping runs");
            other_up.recv_timeout(up).expect("the other session's ping runs");
            one.writer.write_all(b"\x03").unwrap();
            let ended = ends_within(&mut one.child, 10).is_some();
            let other_runs = ends_within(&mut other.child, 1).is_none();
            let text = format!("ended={ended} other_runs={other_runs}");
            std::fs::write(told.with_extension("part"), text).unwrap();
            std::fs::rename(told.with_extension("part"), &told).unwrap();
            return;
        }
        let dir = haetty_testkit::run_dir("ctrl-c");
        let told = dir.join("told");
        let mut starter = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", &format!("win::tests::{name}"), "--nocapture"])
            .env(LIKE_THE_DAEMON, &told)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .creation_flags(DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP)
            .spawn_serial()
            .unwrap();
        let end = Instant::now() + Duration::from_secs(60);
        while !told.exists() && starter.try_wait().unwrap().is_none() && Instant::now() < end {
            std::thread::sleep(Duration::from_millis(50));
        }
        let said = std::fs::read_to_string(&told).unwrap_or_else(|e| format!("nothing: {e}"));
        let _ = starter.kill();
        let _ = starter.wait();
        assert_eq!(said, "ended=true other_runs=true", "Ctrl+C reaches the program of its own session only");
        haetty_testkit::remove_dir_all(&dir);
    }
}
