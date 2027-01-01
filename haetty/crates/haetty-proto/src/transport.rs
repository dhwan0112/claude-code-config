use std::io::{self, Read, Write};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use crate::paths::Endpoint;

#[cfg(unix)]
pub use unix::*;
#[cfg(windows)]
pub use win::*;

#[derive(Debug)]
pub enum Dial {
    Connected(Stream),
    NotRunning,
    Failed(io::Error),
}

#[cfg(unix)]
mod unix {
    use super::*;
    use std::os::unix::net::{UnixListener, UnixStream};

    pub struct Local(UnixStream);

    impl Local {
        pub fn try_clone(&self) -> io::Result<Local> {
            Ok(Local(self.0.try_clone()?))
        }
        pub fn shutdown(&self) {
            let _ = self.0.shutdown(std::net::Shutdown::Both);
        }
        #[cfg(target_os = "linux")]
        pub fn peer_pid(&self) -> Option<u32> {
            use std::os::fd::AsRawFd;
            let mut cred = libc::ucred { pid: 0, uid: 0, gid: 0 };
            let mut len = std::mem::size_of::<libc::ucred>() as libc::socklen_t;
            // SAFETY: the descriptor is ours and open, and the buffer and its length describe one ucred.
            let rc = unsafe {
                libc::getsockopt(
                    self.0.as_raw_fd(),
                    libc::SOL_SOCKET,
                    libc::SO_PEERCRED,
                    (&raw mut cred).cast(),
                    &raw mut len,
                )
            };
            u32::try_from(cred.pid).ok().filter(|pid| rc == 0 && *pid != 0)
        }
        #[cfg(target_os = "macos")]
        pub fn peer_pid(&self) -> Option<u32> {
            use std::os::fd::AsRawFd;
            let mut pid: libc::pid_t = 0;
            let mut len = std::mem::size_of::<libc::pid_t>() as libc::socklen_t;
            // SAFETY: the descriptor is ours and open, and the buffer and its length describe one pid_t.
            let rc = unsafe {
                libc::getsockopt(
                    self.0.as_raw_fd(),
                    libc::SOL_LOCAL,
                    libc::LOCAL_PEERPID,
                    (&raw mut pid).cast(),
                    &raw mut len,
                )
            };
            u32::try_from(pid).ok().filter(|pid| rc == 0 && *pid != 0)
        }
        #[cfg(not(any(target_os = "linux", target_os = "macos")))]
        pub fn peer_pid(&self) -> Option<u32> {
            None
        }
    }

    impl io::Read for Local {
        fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
            self.0.read(buf)
        }
    }

    impl io::Write for Local {
        fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
            self.0.write(buf)
        }
        fn flush(&mut self) -> io::Result<()> {
            self.0.flush()
        }
    }

    impl std::fmt::Debug for Local {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.write_str("Stream(unix)")
        }
    }

    pub fn dial(ep: &Endpoint, _timeout: Duration) -> Dial {
        match UnixStream::connect(&ep.0) {
            Ok(s) => Dial::Connected(Local(s).into()),
            Err(e) if matches!(e.kind(), io::ErrorKind::NotFound | io::ErrorKind::ConnectionRefused) => {
                Dial::NotRunning
            }
            Err(e) => Dial::Failed(e),
        }
    }

    pub struct Listener(UnixListener, std::path::PathBuf);

    impl Listener {
        pub fn bind(ep: &Endpoint) -> io::Result<Listener> {
            if let Some(dir) = ep.0.parent() {
                crate::paths::ensure_private_dir(dir)?;
            }
            match UnixListener::bind(&ep.0) {
                Ok(l) => Ok(Listener(l, ep.0.clone())),
                Err(e) if e.kind() == io::ErrorKind::AddrInUse => match UnixStream::connect(&ep.0) {
                    Ok(_) => Err(io::Error::new(io::ErrorKind::AddrInUse, "a daemon is already running")),
                    Err(_) => {
                        std::fs::remove_file(&ep.0)?;
                        Ok(Listener(UnixListener::bind(&ep.0)?, ep.0.clone()))
                    }
                },
                Err(e) => Err(e),
            }
        }
        pub fn accept(&self) -> io::Result<Stream> {
            Ok(Local(self.0.accept()?.0).into())
        }
    }

    impl Drop for Listener {
        fn drop(&mut self) {
            let _ = std::fs::remove_file(&self.1);
        }
    }
}

#[cfg(windows)]
mod win {
    use super::*;
    use std::ffi::c_void;
    use std::os::windows::ffi::OsStrExt;
    use std::ptr::{null, null_mut};
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Arc;

    use windows_sys::Win32::Foundation::*;
    use windows_sys::Win32::Security::Authorization::*;
    use windows_sys::Win32::Security::*;
    use windows_sys::Win32::Storage::FileSystem::*;
    use windows_sys::Win32::System::Pipes::*;
    use windows_sys::Win32::System::Threading::*;
    use windows_sys::Win32::System::IO::*;

    struct Handle(HANDLE);
    // SAFETY: a pipe handle opened for overlapped I/O may be used from
    // several threads at once (each operation has its own OVERLAPPED).
    unsafe impl Send for Handle {}
    unsafe impl Sync for Handle {}
    impl Drop for Handle {
        fn drop(&mut self) {
            // SAFETY: we own the handle.
            unsafe { CloseHandle(self.0) };
        }
    }

    #[derive(Clone)]
    pub struct Local(Arc<Handle>, Arc<AtomicBool>);

    impl Local {
        fn new(h: Handle) -> Local {
            Local(Arc::new(h), Arc::new(AtomicBool::new(false)))
        }
        pub fn peer_pid(&self) -> Option<u32> {
            let mut pid = 0u32;
            // SAFETY: the handle is ours and open, and the pointer is to one u32.
            let ok = unsafe { GetNamedPipeClientProcessId(self.0 .0, &mut pid) };
            (ok != 0 && pid != 0).then_some(pid)
        }
    }

    impl std::fmt::Debug for Local {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.write_str("Stream(pipe)")
        }
    }

    fn wide(s: &std::ffi::OsStr) -> Vec<u16> {
        s.encode_wide().chain(Some(0)).collect()
    }

    fn overlapped(h: HANDLE, closed: &AtomicBool, op: impl FnOnce(*mut OVERLAPPED) -> BOOL) -> io::Result<usize> {
        // SAFETY: the event and OVERLAPPED live until GetOverlappedResult
        // returned, i.e. until the operation is complete.
        unsafe {
            let ev = CreateEventW(null(), 1, 0, null());
            if ev.is_null() {
                return Err(io::Error::last_os_error());
            }
            let mut ov: OVERLAPPED = std::mem::zeroed();
            ov.hEvent = ev;
            let ok = op(&mut ov);
            if ok == 0 {
                let e = GetLastError();
                if e != ERROR_IO_PENDING {
                    CloseHandle(ev);
                    return if e == ERROR_BROKEN_PIPE || e == ERROR_PIPE_NOT_CONNECTED {
                        Ok(0)
                    } else {
                        Err(io::Error::from_raw_os_error(e as i32))
                    };
                }
                if closed.load(Ordering::SeqCst) {
                    CancelIoEx(h, &ov);
                }
            }
            let mut n = 0u32;
            let ok = GetOverlappedResult(h, &ov, &mut n, 1);
            let e = GetLastError();
            CloseHandle(ev);
            if ok == 0 {
                return if e == ERROR_BROKEN_PIPE || e == ERROR_PIPE_NOT_CONNECTED {
                    Ok(0)
                } else {
                    Err(io::Error::from_raw_os_error(e as i32))
                };
            }
            Ok(n as usize)
        }
    }

    impl Local {
        pub fn try_clone(&self) -> io::Result<Local> {
            Ok(self.clone())
        }
        pub fn shutdown(&self) {
            self.1.store(true, Ordering::SeqCst);
            // SAFETY: cancels pending I/O on our own handle.
            unsafe {
                CancelIoEx(self.0 .0, null());
                DisconnectNamedPipe(self.0 .0);
            }
        }
    }

    impl io::Read for Local {
        fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
            let h = self.0 .0;
            let len = buf.len().min(u32::MAX as usize) as u32;
            // SAFETY: buf outlives the operation (overlapped waits for it).
            overlapped(h, &self.1, |ov| unsafe { ReadFile(h, buf.as_mut_ptr(), len, null_mut(), ov) })
        }
    }

    impl io::Write for Local {
        fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
            let h = self.0 .0;
            let len = buf.len().min(u32::MAX as usize) as u32;
            // SAFETY: buf outlives the operation.
            let n = overlapped(h, &self.1, |ov| unsafe { WriteFile(h, buf.as_ptr(), len, null_mut(), ov) })?;
            if n == 0 && !buf.is_empty() {
                return Err(io::Error::new(io::ErrorKind::BrokenPipe, "pipe closed"));
            }
            Ok(n)
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    pub fn owner_only(path: &std::path::Path) -> io::Result<()> {
        let sid = current_user_sid()?;
        let sddl = wide(std::ffi::OsStr::new(&format!("D:P(A;;FA;;;{sid})")));
        let name = wide(path.as_os_str());
        let mut sd: PSECURITY_DESCRIPTOR = null_mut();
        // SAFETY: NUL-terminated buffers that outlive the calls; the descriptor Windows allocates is freed below.
        unsafe {
            if ConvertStringSecurityDescriptorToSecurityDescriptorW(sddl.as_ptr(), SDDL_REVISION_1, &mut sd, null_mut())
                == 0
            {
                return Err(io::Error::last_os_error());
            }
            let ok = SetFileSecurityW(name.as_ptr(), DACL_SECURITY_INFORMATION, sd) != 0;
            let err = io::Error::last_os_error();
            LocalFree(sd);
            if ok {
                Ok(())
            } else {
                Err(err)
            }
        }
    }

    pub fn current_user_sid() -> io::Result<String> {
        // SAFETY: standard token query; buffers sized by the first call.
        unsafe {
            let mut token: HANDLE = null_mut();
            if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) == 0 {
                return Err(io::Error::last_os_error());
            }
            let token = Handle(token);
            let mut len = 0u32;
            GetTokenInformation(token.0, TokenUser, null_mut(), 0, &mut len);
            let mut buf = vec![0u8; len as usize];
            if GetTokenInformation(token.0, TokenUser, buf.as_mut_ptr() as *mut c_void, len, &mut len) == 0 {
                return Err(io::Error::last_os_error());
            }
            let user = &*(buf.as_ptr() as *const TOKEN_USER);
            let mut s: *mut u16 = null_mut();
            if ConvertSidToStringSidW(user.User.Sid, &mut s) == 0 {
                return Err(io::Error::last_os_error());
            }
            let n = (0..).take_while(|&i| *s.add(i) != 0).count();
            let out = String::from_utf16_lossy(std::slice::from_raw_parts(s, n));
            LocalFree(s as *mut c_void);
            Ok(out)
        }
    }

    pub fn dial(ep: &Endpoint, timeout: Duration) -> Dial {
        let name = wide(ep.0.as_os_str());
        let end = std::time::Instant::now() + timeout;
        loop {
            // SAFETY: plain CreateFileW on a pipe name.
            let h = unsafe {
                CreateFileW(
                    name.as_ptr(),
                    GENERIC_READ | GENERIC_WRITE,
                    0,
                    null(),
                    OPEN_EXISTING,
                    FILE_FLAG_OVERLAPPED,
                    null_mut(),
                )
            };
            if h != INVALID_HANDLE_VALUE {
                return Dial::Connected(Local::new(Handle(h)).into());
            }
            // SAFETY: no preconditions.
            let e = unsafe { GetLastError() };
            match e {
                ERROR_FILE_NOT_FOUND => return Dial::NotRunning,
                ERROR_PIPE_BUSY if std::time::Instant::now() < end => {
                    // SAFETY: waits for a free instance, bounded.
                    unsafe { WaitNamedPipeW(name.as_ptr(), 100) };
                }
                _ => return Dial::Failed(io::Error::from_raw_os_error(e as i32)),
            }
        }
    }

    pub struct Listener {
        name: Vec<u16>,
        next: std::sync::Mutex<Option<Handle>>,
        sd: SecurityDescriptor,
    }

    struct SecurityDescriptor(PSECURITY_DESCRIPTOR);
    // SAFETY: an immutable security descriptor, read by CreateNamedPipeW.
    unsafe impl Send for SecurityDescriptor {}
    unsafe impl Sync for SecurityDescriptor {}
    impl Drop for SecurityDescriptor {
        fn drop(&mut self) {
            // SAFETY: allocated by ConvertStringSecurityDescriptor…W.
            unsafe { LocalFree(self.0) };
        }
    }

    impl Listener {
        pub fn bind(ep: &Endpoint) -> io::Result<Listener> {
            let sid = current_user_sid()?;
            let sddl = wide(std::ffi::OsStr::new(&format!("D:P(A;;GA;;;{sid})")));
            let mut sd: PSECURITY_DESCRIPTOR = null_mut();
            // SAFETY: SDDL string is NUL-terminated; sd freed in Drop.
            if unsafe {
                ConvertStringSecurityDescriptorToSecurityDescriptorW(
                    sddl.as_ptr(),
                    SDDL_REVISION_1,
                    &mut sd,
                    null_mut(),
                )
            } == 0
            {
                return Err(io::Error::last_os_error());
            }
            let l = Listener {
                name: wide(ep.0.as_os_str()),
                next: std::sync::Mutex::new(None),
                sd: SecurityDescriptor(sd),
            };
            let first = l.instance(true).map_err(|e| {
                if e.raw_os_error() == Some(ERROR_ACCESS_DENIED as i32)
                    || e.raw_os_error() == Some(ERROR_PIPE_BUSY as i32)
                {
                    io::Error::new(io::ErrorKind::AddrInUse, "a daemon is already running (pipe exists)")
                } else {
                    e
                }
            })?;
            *l.next.lock().unwrap() = Some(first);
            Ok(l)
        }

        fn instance(&self, first: bool) -> io::Result<Handle> {
            let sa = SECURITY_ATTRIBUTES {
                nLength: std::mem::size_of::<SECURITY_ATTRIBUTES>() as u32,
                lpSecurityDescriptor: self.sd.0,
                bInheritHandle: 0,
            };
            let flags =
                PIPE_ACCESS_DUPLEX | FILE_FLAG_OVERLAPPED | if first { FILE_FLAG_FIRST_PIPE_INSTANCE } else { 0 };
            // SAFETY: valid name and security attributes.
            let h = unsafe {
                CreateNamedPipeW(
                    self.name.as_ptr(),
                    flags,
                    PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS,
                    PIPE_UNLIMITED_INSTANCES,
                    64 * 1024,
                    64 * 1024,
                    0,
                    &sa,
                )
            };
            if h == INVALID_HANDLE_VALUE {
                return Err(io::Error::last_os_error());
            }
            Ok(Handle(h))
        }

        pub fn accept(&self) -> io::Result<Stream> {
            let h = match self.next.lock().unwrap().take() {
                Some(h) => h,
                None => self.instance(false)?,
            };
            let raw = h.0;
            // SAFETY: overlapped connect on our pipe instance; a client that
            // connected before the call gives ERROR_PIPE_CONNECTED at once
            // (the event is then never signalled, so no wait).
            unsafe {
                let ev = CreateEventW(null(), 1, 0, null());
                if ev.is_null() {
                    return Err(io::Error::last_os_error());
                }
                let mut ov: OVERLAPPED = std::mem::zeroed();
                ov.hEvent = ev;
                let ok = ConnectNamedPipe(raw, &mut ov);
                let e = GetLastError();
                let res = if ok != 0 || e == ERROR_PIPE_CONNECTED {
                    Ok(())
                } else if e == ERROR_IO_PENDING {
                    let mut n = 0u32;
                    if GetOverlappedResult(raw, &ov, &mut n, 1) == 0 {
                        Err(io::Error::last_os_error())
                    } else {
                        Ok(())
                    }
                } else {
                    Err(io::Error::from_raw_os_error(e as i32))
                };
                CloseHandle(ev);
                res?;
            }
            *self.next.lock().unwrap() = Some(self.instance(false)?);
            Ok(Local::new(h).into())
        }
    }
}

pub struct Stream(Inner);

enum Inner {
    Local(Local),
    Pipes(Arc<Pipes>),
}

type Reader = Mutex<Box<dyn Read + Send>>;
type Writer = Mutex<Option<Box<dyn Write + Send>>>;

struct Pipes {
    r: Reader,
    w: Writer,
    ender: Mutex<Option<Box<dyn FnOnce() + Send>>>,
    pid: Option<u32>,
    tcp: Option<Arc<std::net::TcpStream>>,
}

impl Pipes {
    fn end(&self) {
        self.w.lock().unwrap_or_else(|p| p.into_inner()).take();
        let ender = self.ender.lock().unwrap_or_else(|p| p.into_inner()).take();
        if let Some(end) = ender {
            end();
        }
    }
}

impl Drop for Pipes {
    fn drop(&mut self) {
        self.end();
    }
}

pub fn end_tcp(s: &std::net::TcpStream) {
    let _ = s.shutdown(std::net::Shutdown::Both);
    #[cfg(windows)]
    {
        use std::os::windows::io::AsRawSocket;
        // SAFETY: `s` keeps the socket open for the call, and a null OVERLAPPED names all its pending I/O.
        unsafe { windows_sys::Win32::System::IO::CancelIoEx(s.as_raw_socket() as _, std::ptr::null()) };
    }
}

struct SharedTcp(Arc<std::net::TcpStream>);

impl Read for SharedTcp {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        (&*self.0).read(buf)
    }
}

impl Write for SharedTcp {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        (&*self.0).write(buf)
    }
    fn flush(&mut self) -> io::Result<()> {
        (&*self.0).flush()
    }
}

impl From<Local> for Stream {
    fn from(l: Local) -> Stream {
        Stream(Inner::Local(l))
    }
}

impl Stream {
    pub fn pipes(r: impl Read + Send + 'static, w: impl Write + Send + 'static) -> Stream {
        let p = Pipes {
            r: Mutex::new(Box::new(r)),
            w: Mutex::new(Some(Box::new(w))),
            ender: Mutex::new(None),
            pid: None,
            tcp: None,
        };
        Stream(Inner::Pipes(Arc::new(p)))
    }

    pub fn tcp(s: std::net::TcpStream) -> io::Result<Stream> {
        let (r, w, end) = (s.try_clone()?, s.try_clone()?, s);
        let ender: Box<dyn FnOnce() + Send> = Box::new(move || {
            let _ = end.shutdown(std::net::Shutdown::Both);
        });
        let p = Pipes {
            r: Mutex::new(Box::new(r)),
            w: Mutex::new(Some(Box::new(w))),
            ender: Mutex::new(Some(ender)),
            pid: None,
            tcp: None,
        };
        Ok(Stream(Inner::Pipes(Arc::new(p))))
    }

    pub fn tcp_shared(s: Arc<std::net::TcpStream>) -> Stream {
        let tcp = s.clone();
        let (r, w, end) = (SharedTcp(s.clone()), SharedTcp(s.clone()), s);
        let ender: Box<dyn FnOnce() + Send> = Box::new(move || end_tcp(&end));
        let p = Pipes {
            r: Mutex::new(Box::new(r)),
            w: Mutex::new(Some(Box::new(w))),
            ender: Mutex::new(Some(ender)),
            pid: None,
            tcp: Some(tcp),
        };
        Stream(Inner::Pipes(Arc::new(p)))
    }

    pub fn child(mut c: std::process::Child) -> io::Result<Stream> {
        let (Some(w), Some(r)) = (c.stdin.take(), c.stdout.take()) else {
            let _ = c.kill();
            let _ = c.wait();
            return Err(io::Error::other("the child has no piped standard input or output"));
        };
        let pid = c.id();
        Ok(Stream::program(r, w, pid, move || {
            let _ = c.kill();
            let _ = c.wait();
        }))
    }

    pub fn program(
        r: impl Read + Send + 'static,
        w: impl Write + Send + 'static,
        pid: u32,
        end: impl FnOnce() + Send + 'static,
    ) -> Stream {
        let ender: Box<dyn FnOnce() + Send> = Box::new(end);
        let p = Pipes {
            r: Mutex::new(Box::new(r)),
            w: Mutex::new(Some(Box::new(w))),
            ender: Mutex::new(Some(ender)),
            pid: Some(pid),
            tcp: None,
        };
        Stream(Inner::Pipes(Arc::new(p)))
    }

    pub fn child_pid(&self) -> Option<u32> {
        match &self.0 {
            Inner::Pipes(p) => p.pid,
            Inner::Local(_) => None,
        }
    }

    pub fn peer_pid(&self) -> Option<u32> {
        match &self.0 {
            Inner::Local(l) => l.peer_pid(),
            Inner::Pipes(_) => None,
        }
    }

    pub fn try_clone(&self) -> io::Result<Stream> {
        Ok(Stream(match &self.0 {
            Inner::Local(l) => Inner::Local(l.try_clone()?),
            Inner::Pipes(p) => Inner::Pipes(p.clone()),
        }))
    }

    pub fn shutdown(&self) {
        match &self.0 {
            Inner::Local(l) => l.shutdown(),
            Inner::Pipes(p) => p.end(),
        }
    }

    pub fn set_read_timeout(&self, limit: Option<Duration>) -> io::Result<()> {
        match &self.0 {
            Inner::Pipes(p) => match &p.tcp {
                Some(t) => t.set_read_timeout(limit),
                None => Err(io::ErrorKind::Unsupported.into()),
            },
            Inner::Local(_) => Err(io::ErrorKind::Unsupported.into()),
        }
    }

    pub fn set_write_timeout(&self, limit: Option<Duration>) -> io::Result<()> {
        match &self.0 {
            Inner::Pipes(p) => match &p.tcp {
                Some(t) => t.set_write_timeout(limit),
                None => Err(io::ErrorKind::Unsupported.into()),
            },
            Inner::Local(_) => Err(io::ErrorKind::Unsupported.into()),
        }
    }
}

fn with_writer<T>(w: &Writer, f: impl FnOnce(&mut Box<dyn Write + Send>) -> io::Result<T>) -> io::Result<T> {
    match w.lock().unwrap_or_else(|p| p.into_inner()).as_mut() {
        Some(w) => f(w),
        None => Err(io::ErrorKind::BrokenPipe.into()),
    }
}

impl Read for Stream {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        match &mut self.0 {
            Inner::Local(l) => l.read(buf),
            Inner::Pipes(p) => p.r.lock().unwrap_or_else(|e| e.into_inner()).read(buf),
        }
    }
}

impl Write for Stream {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        match &mut self.0 {
            Inner::Local(l) => l.write(buf),
            Inner::Pipes(p) => with_writer(&p.w, |w| w.write(buf)),
        }
    }
    fn flush(&mut self) -> io::Result<()> {
        match &mut self.0 {
            Inner::Local(l) => l.flush(),
            Inner::Pipes(p) => with_writer(&p.w, |w| w.flush()),
        }
    }
}

impl std::fmt::Debug for Stream {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match &self.0 {
            Inner::Local(l) => l.fmt(f),
            Inner::Pipes(p) => write!(f, "Stream(pipes, child {:?})", p.pid),
        }
    }
}

#[cfg(test)]
mod programs {
    use super::*;

    struct Input(Arc<Mutex<Vec<&'static str>>>);

    impl Write for Input {
        fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
            Ok(buf.len())
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    impl Drop for Input {
        fn drop(&mut self) {
            self.0.lock().unwrap().push("input closed");
        }
    }

    fn started(seen: &Arc<Mutex<Vec<&'static str>>>) -> Stream {
        let ended = seen.clone();
        Stream::program(io::empty(), Input(seen.clone()), 4242, move || ended.lock().unwrap().push("ended"))
    }

    #[test]
    fn a_program_is_ended_once_after_its_input_closed_at_the_shutdown_or_with_the_last_clone() {
        let seen = Arc::new(Mutex::new(Vec::new()));
        let stream = started(&seen);
        assert_eq!(stream.child_pid(), Some(4242));
        let mut clone = stream.try_clone().unwrap();
        assert_eq!(clone.write(b"x").unwrap(), 1);
        assert!(seen.lock().unwrap().is_empty());
        stream.shutdown();
        assert_eq!(*seen.lock().unwrap(), ["input closed", "ended"]);
        assert_eq!(clone.write(b"x").unwrap_err().kind(), io::ErrorKind::BrokenPipe);
        stream.shutdown();
        drop(stream);
        drop(clone);
        assert_eq!(*seen.lock().unwrap(), ["input closed", "ended"], "once");

        let seen = Arc::new(Mutex::new(Vec::new()));
        let stream = started(&seen);
        let clone = stream.try_clone().unwrap();
        drop(stream);
        assert!(seen.lock().unwrap().is_empty(), "a clone is left");
        drop(clone);
        assert_eq!(*seen.lock().unwrap(), ["input closed", "ended"]);
    }
}

#[cfg(test)]
mod peer {
    use super::*;

    #[test]
    fn the_end_that_took_a_connection_knows_the_process_that_made_it() {
        let dir = haetty_testkit::run_dir("peer-pid");
        let ep = Endpoint(haetty_testkit::platform::endpoint_path(&dir));
        let listener = Listener::bind(&ep).unwrap();
        let Dial::Connected(client) = dial(&ep, Duration::from_secs(5)) else { panic!("no connection") };
        let server = listener.accept().unwrap();
        let known = cfg!(any(target_os = "linux", target_os = "macos", windows)).then(std::process::id);
        assert_eq!(server.peer_pid(), known, "the taking end");
        let program = Stream::pipes(io::empty(), io::sink());
        assert_eq!(program.peer_pid(), None, "a program's pipes are no connection of another process");
        drop(client);
        drop(listener);
        haetty_testkit::remove_dir_all(&dir);
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;
    use std::io::Read;

    #[test]
    fn a_read_started_after_the_shutdown_ends_and_the_other_end_sees_the_close() {
        let ep = Endpoint(format!(r"\\.\pipe\haetty-test-shutdown-{}", std::process::id()).into());
        let listener = Listener::bind(&ep).unwrap();
        let Dial::Connected(client) = dial(&ep, Duration::from_secs(5)) else { panic!("no connection") };
        let mut server = listener.accept().unwrap();
        client.shutdown();
        let (tx, rx) = std::sync::mpsc::channel();
        let mut reader = client.try_clone().unwrap();
        std::thread::spawn(move || {
            let mut b = [0u8; 16];
            let _ = tx.send(reader.read(&mut b).map_err(|e| e.kind()));
        });
        assert!(rx.recv_timeout(Duration::from_secs(30)).is_ok(), "the read after the shutdown did not end");
        drop(client);
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let mut b = [0u8; 16];
            let _ = tx.send(server.read(&mut b).ok());
        });
        assert_eq!(rx.recv_timeout(Duration::from_secs(30)), Ok(Some(0)), "the server did not see the client go");
    }
}
