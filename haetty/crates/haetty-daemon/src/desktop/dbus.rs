use std::collections::VecDeque;
use std::io::{self, Read, Write};
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd, RawFd};
use std::os::unix::net::UnixStream;
use std::time::{Duration, Instant};

const MAX_BODY: usize = 1 << 20;
const MAX_FIELDS: usize = 1 << 14;
const MAX_ARRAY: usize = 1 << 26;
const MAX_FDS: usize = 16;
const MAX_QUEUED_FDS: usize = 64;
const MAX_DEPTH: u32 = 32;
const MAX_SIGNALS: usize = 256;
const MAX_LINE: usize = 4096;
const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(5);
const CALL_TIMEOUT: Duration = Duration::from_secs(10);

pub(crate) const PORTAL_DEST: &str = "org.freedesktop.portal.Desktop";
pub(crate) const PORTAL_PATH: &str = "/org/freedesktop/portal/desktop";

const KIND_CALL: u8 = 1;
const KIND_RETURN: u8 = 2;
const KIND_ERROR: u8 = 3;
const KIND_SIGNAL: u8 = 4;

const FLAG_NO_REPLY: u8 = 1;

const FIELD_PATH: u8 = 1;
const FIELD_INTERFACE: u8 = 2;
const FIELD_MEMBER: u8 = 3;
const FIELD_ERROR_NAME: u8 = 4;
const FIELD_REPLY_SERIAL: u8 = 5;
const FIELD_DESTINATION: u8 = 6;
const FIELD_SIGNATURE: u8 = 8;
const FIELD_UNIX_FDS: u8 = 9;

fn bad(what: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, format!("D-Bus: {what}"))
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Value {
    Byte(u8),
    Bool(bool),
    I16(i16),
    U16(u16),
    I32(i32),
    U32(u32),
    I64(i64),
    U64(u64),
    F64(f64),
    Str(String),
    Path(String),
    Sig(String),
    Fd(u32),
    Variant(Box<Value>),
    Array(String, Vec<Value>),
    Entry(Box<Value>, Box<Value>),
    Struct(Vec<Value>),
}

impl Value {
    pub(crate) fn variant(inner: Value) -> Value {
        Value::Variant(Box::new(inner))
    }

    pub(crate) fn vardict(entries: Vec<(&str, Value)>) -> Value {
        let items = entries
            .into_iter()
            .map(|(k, v)| Value::Entry(Box::new(Value::Str(k.to_string())), Box::new(Value::variant(v))))
            .collect();
        Value::Array("{sv}".to_string(), items)
    }

    pub(crate) fn signature(&self) -> String {
        match self {
            Value::Byte(_) => "y".into(),
            Value::Bool(_) => "b".into(),
            Value::I16(_) => "n".into(),
            Value::U16(_) => "q".into(),
            Value::I32(_) => "i".into(),
            Value::U32(_) => "u".into(),
            Value::I64(_) => "x".into(),
            Value::U64(_) => "t".into(),
            Value::F64(_) => "d".into(),
            Value::Str(_) => "s".into(),
            Value::Path(_) => "o".into(),
            Value::Sig(_) => "g".into(),
            Value::Fd(_) => "h".into(),
            Value::Variant(_) => "v".into(),
            Value::Array(elem, _) => format!("a{elem}"),
            Value::Entry(k, v) => format!("{{{}{}}}", k.signature(), v.signature()),
            Value::Struct(fields) => {
                let inner: String = fields.iter().map(Value::signature).collect();
                format!("({inner})")
            }
        }
    }

    pub(crate) fn as_str(&self) -> Option<&str> {
        match self {
            Value::Str(s) | Value::Path(s) => Some(s),
            Value::Variant(inner) => inner.as_str(),
            _ => None,
        }
    }

    pub(crate) fn as_u32(&self) -> Option<u32> {
        match self {
            Value::U32(v) => Some(*v),
            Value::Variant(inner) => inner.as_u32(),
            _ => None,
        }
    }

    pub(crate) fn as_items(&self) -> Option<&[Value]> {
        match self {
            Value::Array(_, items) | Value::Struct(items) => Some(items),
            Value::Variant(inner) => inner.as_items(),
            _ => None,
        }
    }

    pub(crate) fn get(&self, key: &str) -> Option<&Value> {
        let Value::Array(_, items) = self else {
            return None;
        };
        items.iter().find_map(|item| match item {
            Value::Entry(k, v) if k.as_str() == Some(key) => Some(match &**v {
                Value::Variant(inner) => &**inner,
                other => other,
            }),
            _ => None,
        })
    }
}

fn is_basic(c: u8) -> bool {
    matches!(c, b'y' | b'b' | b'n' | b'q' | b'i' | b'u' | b'x' | b't' | b'd' | b's' | b'o' | b'g' | b'h')
}

fn type_len_at(s: &[u8], depth: u32) -> Option<usize> {
    if depth > MAX_DEPTH {
        return None;
    }
    match *s.first()? {
        c if is_basic(c) => Some(1),
        b'v' => Some(1),
        b'a' => type_len_at(s.get(1..)?, depth + 1).map(|n| n + 1),
        b'(' => {
            let mut i = 1;
            loop {
                if *s.get(i)? == b')' {
                    return if i == 1 { None } else { Some(i + 1) };
                }
                i += type_len_at(s.get(i..)?, depth + 1)?;
            }
        }
        b'{' => {
            if !is_basic(*s.get(1)?) {
                return None;
            }
            let v = type_len_at(s.get(2..)?, depth + 1)?;
            if *s.get(2 + v)? == b'}' {
                Some(v + 3)
            } else {
                None
            }
        }
        _ => None,
    }
}

fn type_align(c: u8) -> usize {
    match c {
        b'n' | b'q' => 2,
        b'b' | b'i' | b'u' | b's' | b'o' | b'a' | b'h' => 4,
        b'x' | b't' | b'd' | b'(' | b'{' => 8,
        _ => 1,
    }
}

struct Writer {
    buf: Vec<u8>,
}

impl Writer {
    fn align(&mut self, n: usize) {
        while !self.buf.len().is_multiple_of(n) {
            self.buf.push(0);
        }
    }

    fn u32(&mut self, v: u32) {
        self.align(4);
        self.buf.extend_from_slice(&v.to_le_bytes());
    }

    fn string(&mut self, s: &str) -> io::Result<()> {
        let n = u32::try_from(s.len()).map_err(|_| bad("string too long"))?;
        self.u32(n);
        self.buf.extend_from_slice(s.as_bytes());
        self.buf.push(0);
        Ok(())
    }

    fn signature(&mut self, s: &str) -> io::Result<()> {
        let n = u8::try_from(s.len()).map_err(|_| bad("signature too long"))?;
        self.buf.push(n);
        self.buf.extend_from_slice(s.as_bytes());
        self.buf.push(0);
        Ok(())
    }

    fn value(&mut self, v: &Value) -> io::Result<()> {
        match v {
            Value::Byte(b) => self.buf.push(*b),
            Value::Bool(b) => self.u32(u32::from(*b)),
            Value::I16(x) => {
                self.align(2);
                self.buf.extend_from_slice(&x.to_le_bytes());
            }
            Value::U16(x) => {
                self.align(2);
                self.buf.extend_from_slice(&x.to_le_bytes());
            }
            Value::I32(x) => {
                self.align(4);
                self.buf.extend_from_slice(&x.to_le_bytes());
            }
            Value::U32(x) | Value::Fd(x) => self.u32(*x),
            Value::I64(x) => {
                self.align(8);
                self.buf.extend_from_slice(&x.to_le_bytes());
            }
            Value::U64(x) => {
                self.align(8);
                self.buf.extend_from_slice(&x.to_le_bytes());
            }
            Value::F64(x) => {
                self.align(8);
                self.buf.extend_from_slice(&x.to_le_bytes());
            }
            Value::Str(s) | Value::Path(s) => self.string(s)?,
            Value::Sig(s) => self.signature(s)?,
            Value::Variant(inner) => {
                self.signature(&inner.signature())?;
                self.value(inner)?;
            }
            Value::Array(elem, items) => {
                self.u32(0);
                let at = self.buf.len() - 4;
                self.align(type_align(elem.as_bytes().first().copied().unwrap_or(b'y')));
                let start = self.buf.len();
                for item in items {
                    self.value(item)?;
                }
                let n = self.buf.len() - start;
                if n > MAX_ARRAY {
                    return Err(bad("array too long"));
                }
                self.buf[at..at + 4].copy_from_slice(&(n as u32).to_le_bytes());
            }
            Value::Entry(k, val) => {
                self.align(8);
                self.value(k)?;
                self.value(val)?;
            }
            Value::Struct(fields) => {
                self.align(8);
                for f in fields {
                    self.value(f)?;
                }
            }
        }
        Ok(())
    }
}

struct Reader<'a> {
    buf: &'a [u8],
    pos: usize,
    big: bool,
}

impl<'a> Reader<'a> {
    fn align(&mut self, n: usize) -> io::Result<()> {
        let p = self.pos.div_ceil(n) * n;
        if p > self.buf.len() {
            return Err(bad("truncated"));
        }
        self.pos = p;
        Ok(())
    }

    fn take(&mut self, n: usize) -> io::Result<&'a [u8]> {
        let end = self.pos.checked_add(n).ok_or_else(|| bad("overflow"))?;
        let s = self.buf.get(self.pos..end).ok_or_else(|| bad("truncated"))?;
        self.pos = end;
        Ok(s)
    }

    fn num<const N: usize>(&mut self) -> io::Result<[u8; N]> {
        self.align(N)?;
        let mut a = [0u8; N];
        a.copy_from_slice(self.take(N)?);
        if self.big {
            a.reverse();
        }
        Ok(a)
    }

    fn u32(&mut self) -> io::Result<u32> {
        Ok(u32::from_le_bytes(self.num::<4>()?))
    }

    fn string(&mut self) -> io::Result<String> {
        let n = self.u32()? as usize;
        let body = self.take(n)?;
        if self.take(1)?[0] != 0 {
            return Err(bad("string without terminator"));
        }
        String::from_utf8(body.to_vec()).map_err(|_| bad("string is not UTF-8"))
    }

    fn signature(&mut self) -> io::Result<String> {
        let n = self.take(1)?[0] as usize;
        let body = self.take(n)?;
        if self.take(1)?[0] != 0 {
            return Err(bad("signature without terminator"));
        }
        String::from_utf8(body.to_vec()).map_err(|_| bad("signature is not UTF-8"))
    }

    fn value(&mut self, ty: &[u8], depth: u32) -> io::Result<Value> {
        if depth > MAX_DEPTH {
            return Err(bad("nesting too deep"));
        }
        let first = *ty.first().ok_or_else(|| bad("empty type"))?;
        Ok(match first {
            b'y' => Value::Byte(self.take(1)?[0]),
            b'b' => match self.u32()? {
                0 => Value::Bool(false),
                1 => Value::Bool(true),
                _ => return Err(bad("boolean out of range")),
            },
            b'n' => Value::I16(i16::from_le_bytes(self.num::<2>()?)),
            b'q' => Value::U16(u16::from_le_bytes(self.num::<2>()?)),
            b'i' => Value::I32(i32::from_le_bytes(self.num::<4>()?)),
            b'u' => Value::U32(self.u32()?),
            b'h' => Value::Fd(self.u32()?),
            b'x' => Value::I64(i64::from_le_bytes(self.num::<8>()?)),
            b't' => Value::U64(u64::from_le_bytes(self.num::<8>()?)),
            b'd' => Value::F64(f64::from_le_bytes(self.num::<8>()?)),
            b's' => Value::Str(self.string()?),
            b'o' => Value::Path(self.string()?),
            b'g' => Value::Sig(self.signature()?),
            b'v' => {
                let sig = self.signature()?;
                if type_len_at(sig.as_bytes(), 0) != Some(sig.len()) {
                    return Err(bad("variant signature is not one type"));
                }
                Value::Variant(Box::new(self.value(sig.as_bytes(), depth + 1)?))
            }
            b'a' => {
                let elem = ty.get(1..).ok_or_else(|| bad("array without element type"))?;
                let first_elem = *elem.first().ok_or_else(|| bad("array without element type"))?;
                let n = self.u32()? as usize;
                if n > MAX_ARRAY {
                    return Err(bad("array too long"));
                }
                self.align(type_align(first_elem))?;
                let end = self.pos.checked_add(n).ok_or_else(|| bad("overflow"))?;
                if end > self.buf.len() {
                    return Err(bad("array runs past the message"));
                }
                let mut items = Vec::new();
                while self.pos < end {
                    let before = self.pos;
                    items.push(self.value(elem, depth + 1)?);
                    if self.pos <= before {
                        return Err(bad("array element without size"));
                    }
                }
                if self.pos != end {
                    return Err(bad("array element crosses the array end"));
                }
                Value::Array(String::from_utf8_lossy(elem).into_owned(), items)
            }
            b'(' => {
                self.align(8)?;
                let mut rest = ty.get(1..ty.len() - 1).ok_or_else(|| bad("bad struct type"))?;
                let mut fields = Vec::new();
                while !rest.is_empty() {
                    let n = type_len_at(rest, 0).ok_or_else(|| bad("bad struct type"))?;
                    fields.push(self.value(&rest[..n], depth + 1)?);
                    rest = &rest[n..];
                }
                Value::Struct(fields)
            }
            b'{' => {
                self.align(8)?;
                let inner = ty.get(1..ty.len() - 1).ok_or_else(|| bad("bad entry type"))?;
                let kn = type_len_at(inner, 0).ok_or_else(|| bad("bad entry type"))?;
                let key = self.value(&inner[..kn], depth + 1)?;
                let val = self.value(&inner[kn..], depth + 1)?;
                Value::Entry(Box::new(key), Box::new(val))
            }
            _ => return Err(bad("unknown type")),
        })
    }
}

fn parse_values(r: &mut Reader, sig: &str) -> io::Result<Vec<Value>> {
    let mut rest = sig.as_bytes();
    let mut out = Vec::new();
    while !rest.is_empty() {
        let n = type_len_at(rest, 0).ok_or_else(|| bad("bad body signature"))?;
        out.push(r.value(&rest[..n], 0)?);
        rest = &rest[n..];
    }
    Ok(out)
}

#[derive(Debug)]
pub(crate) struct Message {
    pub kind: u8,
    pub reply_serial: Option<u32>,
    pub path: Option<String>,
    pub member: Option<String>,
    pub error_name: Option<String>,
    pub body: Vec<Value>,
    fds: Vec<Option<OwnedFd>>,
}

impl Message {
    pub(crate) fn take_fd(&mut self, index: u32) -> Option<OwnedFd> {
        self.fds.get_mut(index as usize)?.take()
    }
}

fn frame_len(head: &[u8]) -> io::Result<usize> {
    if head.len() < 16 {
        return Err(bad("short header"));
    }
    let big = match head[0] {
        b'l' => false,
        b'B' => true,
        _ => return Err(bad("unknown byte order")),
    };
    if head[3] != 1 {
        return Err(bad("unknown protocol version"));
    }
    let rd = |at: usize| {
        let mut a = [head[at], head[at + 1], head[at + 2], head[at + 3]];
        if big {
            a.reverse();
        }
        u32::from_le_bytes(a) as usize
    };
    let body = rd(4);
    let fields = rd(12);
    if body > MAX_BODY || fields > MAX_FIELDS {
        return Err(bad("message too large"));
    }
    Ok(16 + fields.div_ceil(8) * 8 + body)
}

fn parse_message(buf: &[u8], fdq: &mut VecDeque<OwnedFd>) -> io::Result<Message> {
    let total = frame_len(buf)?;
    if buf.len() != total {
        return Err(bad("message length mismatch"));
    }
    let big = buf[0] == b'B';
    let mut r = Reader { buf, pos: 8, big };
    let _serial = r.u32()?;
    let fields = r.value(b"a(yv)", 0)?;
    let mut msg = Message {
        kind: buf[1],
        reply_serial: None,
        path: None,
        member: None,
        error_name: None,
        body: Vec::new(),
        fds: Vec::new(),
    };
    let mut signature = String::new();
    let mut nfds = 0usize;
    for field in fields.as_items().unwrap_or(&[]) {
        let Some([Value::Byte(code), Value::Variant(val)]) = field.as_items() else {
            continue;
        };
        match (*code, &**val) {
            (FIELD_PATH, Value::Path(s)) => msg.path = Some(s.clone()),
            (FIELD_MEMBER, Value::Str(s)) => msg.member = Some(s.clone()),
            (FIELD_ERROR_NAME, Value::Str(s)) => msg.error_name = Some(s.clone()),
            (FIELD_REPLY_SERIAL, Value::U32(v)) => msg.reply_serial = Some(*v),
            (FIELD_SIGNATURE, Value::Sig(s)) => signature = s.clone(),
            (FIELD_UNIX_FDS, Value::U32(v)) => nfds = *v as usize,
            _ => {}
        }
    }
    if nfds > MAX_FDS || nfds > fdq.len() {
        return Err(bad("message names more file descriptors than arrived"));
    }
    msg.fds = fdq.drain(..nfds).map(Some).collect();
    r.pos = r.pos.div_ceil(8) * 8;
    msg.body = parse_values(&mut r, &signature)?;
    Ok(msg)
}

fn marshal_message(
    kind: u8,
    flags: u8,
    serial: u32,
    mut fields: Vec<(u8, Value)>,
    body: &[Value],
) -> io::Result<Vec<u8>> {
    let mut b = Writer { buf: Vec::new() };
    for v in body {
        b.value(v)?;
    }
    if b.buf.len() > MAX_BODY {
        return Err(bad("body too large"));
    }
    let signature: String = body.iter().map(Value::signature).collect();
    if !signature.is_empty() {
        fields.push((FIELD_SIGNATURE, Value::Sig(signature)));
    }
    let entries =
        fields.into_iter().map(|(code, v)| Value::Struct(vec![Value::Byte(code), Value::variant(v)])).collect();
    let mut w = Writer { buf: vec![b'l', kind, flags, 1] };
    w.u32(b.buf.len() as u32);
    w.u32(serial);
    w.value(&Value::Array("(yv)".to_string(), entries))?;
    w.align(8);
    w.buf.extend_from_slice(&b.buf);
    Ok(w.buf)
}

pub(crate) struct Call {
    pub dest: &'static str,
    pub path: String,
    pub interface: &'static str,
    pub member: &'static str,
    pub body: Vec<Value>,
}

fn marshal_call(serial: u32, flags: u8, call: &Call) -> io::Result<Vec<u8>> {
    let fields = vec![
        (FIELD_PATH, Value::Path(call.path.clone())),
        (FIELD_DESTINATION, Value::Str(call.dest.to_string())),
        (FIELD_INTERFACE, Value::Str(call.interface.to_string())),
        (FIELD_MEMBER, Value::Str(call.member.to_string())),
    ];
    marshal_message(KIND_CALL, flags, serial, fields, &call.body)
}

fn session_address() -> io::Result<String> {
    if let Ok(a) = std::env::var("DBUS_SESSION_BUS_ADDRESS") {
        if !a.is_empty() {
            return Ok(a);
        }
    }
    match std::env::var("XDG_RUNTIME_DIR") {
        Ok(d) if !d.is_empty() => Ok(format!("unix:path={d}/bus")),
        _ => Err(io::Error::new(
            io::ErrorKind::NotFound,
            "no D-Bus session bus: DBUS_SESSION_BUS_ADDRESS and XDG_RUNTIME_DIR are unset",
        )),
    }
}

fn unescape(s: &str) -> Vec<u8> {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            let hex = std::str::from_utf8(&b[i + 1..i + 3]).ok();
            if let Some(v) = hex.and_then(|h| u8::from_str_radix(h, 16).ok()) {
                out.push(v);
                i += 3;
                continue;
            }
        }
        out.push(b[i]);
        i += 1;
    }
    out
}

fn connect_address(address: &str) -> io::Result<UnixStream> {
    let mut last = io::Error::new(io::ErrorKind::NotFound, "no usable unix address in the D-Bus address");
    for one in address.split(';') {
        let Some(params) = one.strip_prefix("unix:") else {
            continue;
        };
        let mut path = None;
        let mut abstract_name = None;
        for kv in params.split(',') {
            match kv.split_once('=') {
                Some(("path", v)) => path = Some(unescape(v)),
                Some(("abstract", v)) => abstract_name = Some(unescape(v)),
                _ => {}
            }
        }
        let attempt = match (path, abstract_name) {
            (Some(p), _) => {
                use std::os::unix::ffi::OsStrExt;
                UnixStream::connect(std::ffi::OsStr::from_bytes(&p))
            }
            (None, Some(name)) => {
                use std::os::linux::net::SocketAddrExt;
                std::os::unix::net::SocketAddr::from_abstract_name(&name).and_then(|a| UnixStream::connect_addr(&a))
            }
            _ => continue,
        };
        match attempt {
            Ok(s) => return Ok(s),
            Err(e) => last = e,
        }
    }
    Err(last)
}

fn read_line(sock: &mut UnixStream) -> io::Result<String> {
    let mut line = Vec::new();
    let mut one = [0u8; 1];
    loop {
        sock.read_exact(&mut one)?;
        if one[0] == b'\n' {
            break;
        }
        line.push(one[0]);
        if line.len() > MAX_LINE {
            return Err(bad("authentication line too long"));
        }
    }
    String::from_utf8(line)
        .map(|l| l.trim_end_matches('\r').to_string())
        .map_err(|_| bad("authentication line is not UTF-8"))
}

fn authenticate(sock: &mut UnixStream) -> io::Result<()> {
    // SAFETY: getuid has no arguments and cannot fail.
    let uid = unsafe { libc::getuid() };
    let hex: String = uid.to_string().bytes().map(|b| format!("{b:02x}")).collect();
    sock.write_all(format!("\0AUTH EXTERNAL {hex}\r\n").as_bytes())?;
    let reply = read_line(sock)?;
    if !reply.starts_with("OK") {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "the D-Bus session bus refused the EXTERNAL authentication",
        ));
    }
    sock.write_all(b"NEGOTIATE_UNIX_FD\r\n")?;
    let reply = read_line(sock)?;
    if !reply.starts_with("AGREE_UNIX_FD") {
        return Err(io::Error::new(io::ErrorKind::Unsupported, "the D-Bus session bus does not pass file descriptors"));
    }
    sock.write_all(b"BEGIN\r\n")
}

fn wait_readable(fd: RawFd, deadline: Instant) -> io::Result<bool> {
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        let ms = left.as_millis().min(i32::MAX as u128) as i32;
        let mut p = libc::pollfd { fd, events: libc::POLLIN, revents: 0 };
        // SAFETY: p is a valid pollfd and the count is 1.
        let n = unsafe { libc::poll(&mut p, 1, ms) };
        if n > 0 {
            return Ok(true);
        }
        if n == 0 {
            return Ok(false);
        }
        let e = io::Error::last_os_error();
        if e.kind() != io::ErrorKind::Interrupted {
            return Err(e);
        }
    }
}

pub(crate) struct Connection {
    sock: UnixStream,
    serial: u32,
    unique: String,
    rbuf: Vec<u8>,
    fdq: VecDeque<OwnedFd>,
    signals: VecDeque<Message>,
}

impl Connection {
    pub(crate) fn connect_session() -> io::Result<Connection> {
        let mut sock = connect_address(&session_address()?)?;
        sock.set_read_timeout(Some(HANDSHAKE_TIMEOUT))?;
        sock.set_write_timeout(Some(HANDSHAKE_TIMEOUT))?;
        authenticate(&mut sock)?;
        sock.set_read_timeout(None)?;
        let mut c = Connection::from_stream(sock);
        let reply = c.call(
            Call {
                dest: "org.freedesktop.DBus",
                path: "/org/freedesktop/DBus".into(),
                interface: "org.freedesktop.DBus",
                member: "Hello",
                body: vec![],
            },
            CALL_TIMEOUT,
        )?;
        c.unique = reply.body.first().and_then(Value::as_str).ok_or_else(|| bad("Hello returned no name"))?.to_string();
        Ok(c)
    }

    fn from_stream(sock: UnixStream) -> Connection {
        Connection {
            sock,
            serial: 0,
            unique: String::new(),
            rbuf: Vec::new(),
            fdq: VecDeque::new(),
            signals: VecDeque::new(),
        }
    }

    fn request_path(&self, token: &str) -> String {
        let sender: String =
            self.unique.trim_start_matches(':').chars().map(|c| if c == '.' { '_' } else { c }).collect();
        format!("/org/freedesktop/portal/desktop/request/{sender}/{token}")
    }

    fn send(&mut self, call: &Call, flags: u8) -> io::Result<u32> {
        self.serial = self.serial.wrapping_add(1).max(1);
        let bytes = marshal_call(self.serial, flags, call)?;
        self.sock.write_all(&bytes)?;
        Ok(self.serial)
    }

    fn read_some(&mut self, deadline: Instant) -> io::Result<bool> {
        let fd = self.sock.as_raw_fd();
        if !wait_readable(fd, deadline)? {
            return Ok(false);
        }
        let mut chunk = [0u8; 8192];
        let mut iov = libc::iovec { iov_base: chunk.as_mut_ptr().cast(), iov_len: chunk.len() };
        let mut ctrl = [0u64; 32];
        // SAFETY: msghdr is plain data for which all zero bytes is a valid value.
        let mut msg: libc::msghdr = unsafe { std::mem::zeroed() };
        msg.msg_iov = &mut iov;
        msg.msg_iovlen = 1;
        msg.msg_control = ctrl.as_mut_ptr().cast();
        msg.msg_controllen = std::mem::size_of_val(&ctrl) as _;
        let n = loop {
            // SAFETY: msg points at iov and ctrl, which stay alive and writable for the call.
            let n = unsafe { libc::recvmsg(fd, &mut msg, libc::MSG_CMSG_CLOEXEC) };
            if n >= 0 {
                break n as usize;
            }
            let e = io::Error::last_os_error();
            if e.kind() != io::ErrorKind::Interrupted {
                return Err(e);
            }
        };
        // SAFETY: msg was filled in by recvmsg and its control buffer is still alive.
        let mut cm = unsafe { libc::CMSG_FIRSTHDR(&msg) };
        while !cm.is_null() {
            // SAFETY: cm is a non-null header inside the control buffer that recvmsg filled.
            let h = unsafe { &*cm };
            if h.cmsg_level == libc::SOL_SOCKET && h.cmsg_type == libc::SCM_RIGHTS {
                // SAFETY: CMSG_LEN(0) is a pure size computation.
                let head = unsafe { libc::CMSG_LEN(0) } as usize;
                let count = (h.cmsg_len as usize).saturating_sub(head) / 4;
                for i in 0..count {
                    // SAFETY: the kernel placed count descriptors of 4 bytes each after the header.
                    let raw = unsafe { std::ptr::read_unaligned((libc::CMSG_DATA(cm) as *const i32).add(i)) };
                    // SAFETY: the kernel gave this process a fresh descriptor that nothing else owns.
                    self.fdq.push_back(unsafe { OwnedFd::from_raw_fd(raw) });
                }
            }
            // SAFETY: cm came from CMSG_FIRSTHDR/CMSG_NXTHDR on this msg.
            cm = unsafe { libc::CMSG_NXTHDR(&msg, cm) };
        }
        if msg.msg_flags & libc::MSG_CTRUNC != 0 {
            return Err(bad("file descriptors were truncated"));
        }
        if n == 0 {
            return Err(io::Error::new(io::ErrorKind::UnexpectedEof, "the D-Bus session bus closed the connection"));
        }
        if self.fdq.len() > MAX_QUEUED_FDS {
            return Err(bad("too many file descriptors"));
        }
        self.rbuf.extend_from_slice(&chunk[..n]);
        Ok(true)
    }

    fn try_parse(&mut self) -> io::Result<Option<Message>> {
        if self.rbuf.len() < 16 {
            return Ok(None);
        }
        let total = frame_len(&self.rbuf)?;
        if self.rbuf.len() < total {
            return Ok(None);
        }
        let msg = parse_message(&self.rbuf[..total], &mut self.fdq)?;
        self.rbuf.drain(..total);
        Ok(Some(msg))
    }

    fn recv(&mut self, deadline: Instant) -> io::Result<Option<Message>> {
        loop {
            if let Some(m) = self.try_parse()? {
                return Ok(Some(m));
            }
            if !self.read_some(deadline)? {
                return Ok(None);
            }
        }
    }

    fn keep_signal(&mut self, m: Message) {
        if m.kind == KIND_SIGNAL {
            if self.signals.len() >= MAX_SIGNALS {
                self.signals.pop_front();
            }
            self.signals.push_back(m);
        }
    }

    pub(crate) fn call(&mut self, call: Call, timeout: Duration) -> io::Result<Message> {
        let deadline = Instant::now() + timeout;
        let serial = self.send(&call, 0)?;
        loop {
            let Some(m) = self.recv(deadline)? else {
                return Err(io::Error::new(io::ErrorKind::TimedOut, format!("D-Bus call {} timed out", call.member)));
            };
            if m.reply_serial == Some(serial) && m.kind == KIND_RETURN {
                return Ok(m);
            }
            if m.reply_serial == Some(serial) && m.kind == KIND_ERROR {
                let name = m.error_name.clone().unwrap_or_default();
                let text = m.body.first().and_then(Value::as_str).unwrap_or("");
                return Err(io::Error::other(format!("{name}: {text}")));
            }
            self.keep_signal(m);
        }
    }

    pub(crate) fn notify(&mut self, call: Call) -> io::Result<()> {
        self.send(&call, FLAG_NO_REPLY).map(|_| ())
    }

    fn wait_signal(&mut self, path: &str, member: &str, timeout: Duration) -> io::Result<Option<Message>> {
        let deadline = Instant::now() + timeout;
        let hit = |m: &Message| m.path.as_deref() == Some(path) && m.member.as_deref() == Some(member);
        if let Some(i) = self.signals.iter().position(hit) {
            return Ok(self.signals.remove(i));
        }
        loop {
            let Some(m) = self.recv(deadline)? else {
                return Ok(None);
            };
            if m.kind == KIND_SIGNAL && hit(&m) {
                return Ok(Some(m));
            }
            self.keep_signal(m);
        }
    }

    fn match_call(member: &'static str, rule: String) -> Call {
        Call {
            dest: "org.freedesktop.DBus",
            path: "/org/freedesktop/DBus".into(),
            interface: "org.freedesktop.DBus",
            member,
            body: vec![Value::Str(rule)],
        }
    }

    pub(crate) fn get_property(&mut self, interface: &str, name: &str) -> io::Result<Value> {
        let reply = self.call(
            Call {
                dest: PORTAL_DEST,
                path: PORTAL_PATH.into(),
                interface: "org.freedesktop.DBus.Properties",
                member: "Get",
                body: vec![Value::Str(interface.to_string()), Value::Str(name.to_string())],
            },
            CALL_TIMEOUT,
        )?;
        match reply.body.into_iter().next() {
            Some(Value::Variant(inner)) => Ok(*inner),
            _ => Err(bad("Properties.Get returned no variant")),
        }
    }

    pub(crate) fn portal_request(
        &mut self,
        member: &'static str,
        mut args: Vec<Value>,
        mut options: Vec<(&str, Value)>,
        token: &str,
        timeout: Duration,
    ) -> io::Result<(u32, Value)> {
        let predicted = self.request_path(token);
        let rule =
            |p: &str| format!("type='signal',interface='org.freedesktop.portal.Request',member='Response',path='{p}'");
        self.call(Self::match_call("AddMatch", rule(&predicted)), CALL_TIMEOUT)?;
        options.push(("handle_token", Value::Str(token.to_string())));
        args.push(Value::vardict(options));
        let outcome = self.portal_wait(member, args, &predicted, &rule, timeout);
        let _ = self.call(Self::match_call("RemoveMatch", rule(&predicted)), CALL_TIMEOUT);
        outcome
    }

    fn portal_wait(
        &mut self,
        member: &'static str,
        args: Vec<Value>,
        predicted: &str,
        rule: &dyn Fn(&str) -> String,
        timeout: Duration,
    ) -> io::Result<(u32, Value)> {
        let reply = self.call(
            Call {
                dest: PORTAL_DEST,
                path: PORTAL_PATH.into(),
                interface: "org.freedesktop.portal.ScreenCast",
                member,
                body: args,
            },
            CALL_TIMEOUT,
        )?;
        let handle = match reply.body.first() {
            Some(Value::Path(p)) => p.clone(),
            _ => return Err(bad("portal call returned no request handle")),
        };
        if handle != predicted {
            self.call(Self::match_call("AddMatch", rule(&handle)), CALL_TIMEOUT)?;
        }
        let Some(signal) = self.wait_signal(&handle, "Response", timeout)? else {
            let _ = self.notify(Call {
                dest: PORTAL_DEST,
                path: handle,
                interface: "org.freedesktop.portal.Request",
                member: "Close",
                body: vec![],
            });
            return Err(io::Error::new(io::ErrorKind::TimedOut, format!("the portal did not answer {member}")));
        };
        match signal.body.as_slice() {
            [Value::U32(code), results @ Value::Array(..)] => Ok((*code, results.clone())),
            _ => Err(bad("malformed Request.Response signal")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn roundtrip(v: Value) -> Value {
        let mut w = Writer { buf: Vec::new() };
        w.value(&v).unwrap();
        let sig = v.signature();
        let mut r = Reader { buf: &w.buf, pos: 0, big: false };
        let out = r.value(sig.as_bytes(), 0).unwrap();
        assert_eq!(r.pos, w.buf.len());
        out
    }

    fn unhex(s: &str) -> Vec<u8> {
        (0..s.len() / 2).map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap()).collect()
    }

    #[test]
    fn scalars_and_strings_round_trip() {
        for v in [
            Value::Byte(7),
            Value::Bool(true),
            Value::I16(-3),
            Value::U16(65000),
            Value::I32(-5),
            Value::U32(0xdead_beef),
            Value::I64(-1 << 40),
            Value::U64(1 << 63),
            Value::F64(2.5),
            Value::Str("h\u{e9}llo".into()),
            Value::Path("/a/b".into()),
            Value::Sig("a{sv}".into()),
            Value::Fd(0),
        ] {
            assert_eq!(roundtrip(v.clone()), v);
        }
    }

    #[test]
    fn dictionaries_variants_and_structs_round_trip() {
        let d = Value::vardict(vec![
            ("types", Value::U32(1)),
            ("multiple", Value::Bool(false)),
            ("restore_token", Value::Str("abc".into())),
            ("session_handle", Value::Path("/x/y".into())),
            ("nested", Value::vardict(vec![("k", Value::U32(2))])),
        ]);
        let back = roundtrip(d.clone());
        assert_eq!(back, d);
        assert_eq!(back.get("types").and_then(Value::as_u32), Some(1));
        assert_eq!(back.get("nested").and_then(|n| n.get("k")).and_then(Value::as_u32), Some(2));
        assert!(back.get("missing").is_none());

        let streams = Value::Array(
            "(ua{sv})".into(),
            vec![Value::Struct(vec![
                Value::U32(57),
                Value::vardict(vec![("size", Value::Struct(vec![Value::I32(1536), Value::I32(864)]))]),
            ])],
        );
        assert_eq!(roundtrip(streams.clone()), streams);
        let empty = Value::Array("(ua{sv})".into(), vec![]);
        assert_eq!(roundtrip(empty.clone()), empty);
        assert_eq!(empty.signature(), "a(ua{sv})");
    }

    #[test]
    fn type_lengths() {
        assert_eq!(type_len_at(b"a{sv}", 0), Some(5));
        assert_eq!(type_len_at(b"(ua{sv})u", 0), Some(8));
        assert_eq!(type_len_at(b"()", 0), None);
        assert_eq!(type_len_at(b"{vs}", 0), None);
        assert_eq!(type_len_at(b"(u", 0), None);
        assert_eq!(type_len_at(&[b'a'; 100], 0), None);
    }

    #[test]
    fn hello_call_matches_the_specification_layout() {
        let call = Call {
            dest: "org.freedesktop.DBus",
            path: "/org/freedesktop/DBus".into(),
            interface: "org.freedesktop.DBus",
            member: "Hello",
            body: vec![],
        };
        let got = marshal_call(1, 0, &call).unwrap();
        let mut want: Vec<u8> = vec![b'l', 1, 0, 1];
        want.extend_from_slice(&0u32.to_le_bytes());
        want.extend_from_slice(&1u32.to_le_bytes());
        want.extend_from_slice(&0u32.to_le_bytes());
        let start = want.len();
        want.extend_from_slice(&[1, 1, b'o', 0]);
        want.extend_from_slice(&21u32.to_le_bytes());
        want.extend_from_slice(b"/org/freedesktop/DBus\0");
        want.extend_from_slice(&[0, 0]);
        want.extend_from_slice(&[6, 1, b's', 0]);
        want.extend_from_slice(&20u32.to_le_bytes());
        want.extend_from_slice(b"org.freedesktop.DBus\0");
        want.extend_from_slice(&[0, 0, 0]);
        want.extend_from_slice(&[2, 1, b's', 0]);
        want.extend_from_slice(&20u32.to_le_bytes());
        want.extend_from_slice(b"org.freedesktop.DBus\0");
        want.extend_from_slice(&[0, 0, 0]);
        want.extend_from_slice(&[3, 1, b's', 0]);
        want.extend_from_slice(&5u32.to_le_bytes());
        want.extend_from_slice(b"Hello\0");
        let fields_len = (want.len() - start) as u32;
        want[12..16].copy_from_slice(&fields_len.to_le_bytes());
        while !want.len().is_multiple_of(8) {
            want.push(0);
        }
        assert_eq!(fields_len, 4 + 4 + 22 + 2 + 4 + 4 + 21 + 3 + 4 + 4 + 21 + 3 + 4 + 4 + 6);
        assert_eq!(got, want);
    }

    #[test]
    fn call_with_arguments_pads_the_body_after_the_header() {
        let call = Call {
            dest: "org.freedesktop.portal.Desktop",
            path: "/org/freedesktop/portal/desktop".into(),
            interface: "org.freedesktop.portal.ScreenCast",
            member: "OpenPipeWireRemote",
            body: vec![Value::Path("/s".into()), Value::vardict(vec![])],
        };
        let got = marshal_call(7, 0, &call).unwrap();
        let total = frame_len(&got).unwrap();
        assert_eq!(total, got.len());
        let mut q = VecDeque::new();
        let mut echoed = got.clone();
        echoed[1] = KIND_RETURN;
        let m = parse_message(&echoed, &mut q).unwrap();
        assert_eq!(m.body, call.body);
        assert_eq!(m.member.as_deref(), Some("OpenPipeWireRemote"));
    }

    #[test]
    fn a_captured_hello_reply_and_signal_parse() {
        let bytes = unhex(concat!(
            "6c0201010c000000010000003d00000006017300070000003a312e34363239000501750001000000",
            "080167000173000007017300140000006f72672e667265656465736b746f702e4442757300000000",
            "070000003a312e3436323900",
            "6c0401010c000000020000008d00000001016f00150000002f6f72672f667265656465736b746f70",
            "2f4442757300000002017300140000006f72672e667265656465736b746f702e4442757300000000",
            "030173000c0000004e616d6541637175697265640000000006017300070000003a312e3436323900",
            "080167000173000007017300140000006f72672e667265656465736b746f702e4442757300000000",
            "070000003a312e3436323900",
        ));
        let mut q = VecDeque::new();
        let first = frame_len(&bytes).unwrap();
        let reply = parse_message(&bytes[..first], &mut q).unwrap();
        assert_eq!(reply.kind, KIND_RETURN);
        assert_eq!(reply.reply_serial, Some(1));
        assert_eq!(reply.body, vec![Value::Str(":1.4629".into())]);
        let second = frame_len(&bytes[first..]).unwrap();
        assert_eq!(first + second, bytes.len());
        let signal = parse_message(&bytes[first..], &mut q).unwrap();
        assert_eq!(signal.kind, KIND_SIGNAL);
        assert_eq!(signal.member.as_deref(), Some("NameAcquired"));
        assert_eq!(signal.path.as_deref(), Some("/org/freedesktop/DBus"));
        assert_eq!(signal.body, vec![Value::Str(":1.4629".into())]);
    }

    #[test]
    fn a_captured_property_reply_parses_as_a_variant() {
        let bytes = unhex(concat!(
            "6c02010108000000eb0d00002e00000006017300070000003a312e34363239000801670001760000",
            "050175000200000007017300050000003a312e3638000000",
            "0175000007000000",
        ));
        let mut q = VecDeque::new();
        let m = parse_message(&bytes, &mut q).unwrap();
        assert_eq!(m.reply_serial, Some(2));
        assert_eq!(m.body, vec![Value::variant(Value::U32(7))]);
    }

    #[test]
    fn hostile_input_is_refused_not_trusted() {
        let mut q = VecDeque::new();
        let mut head = vec![b'l', 1, 0, 1];
        head.extend_from_slice(&u32::MAX.to_le_bytes());
        head.extend_from_slice(&1u32.to_le_bytes());
        head.extend_from_slice(&0u32.to_le_bytes());
        assert!(frame_len(&head).is_err());
        let mut head = vec![b'l', 1, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0];
        head.extend_from_slice(&u32::MAX.to_le_bytes());
        assert!(frame_len(&head).is_err());
        assert!(frame_len(&[b'x'; 16]).is_err());
        let mut r = Reader { buf: &[0xff, 0xff, 0xff, 0x7f, 0, 0], pos: 0, big: false };
        assert!(r.value(b"as", 0).is_err());
        let mut r = Reader { buf: &[0xff, 0xff, 0xff, 0xff], pos: 0, big: false };
        assert!(r.value(b"s", 0).is_err());
        let mut r = Reader { buf: &[2, 0, 0, 0], pos: 0, big: false };
        assert!(r.value(b"b", 0).is_err());
        let mut r = Reader { buf: &[0u8; 64], pos: 0, big: false };
        assert!(parse_values(&mut r, &"a".repeat(40)).is_err());
        assert!(parse_values(&mut r, &format!("{}y", "a".repeat(40))).is_err());
        assert!(parse_values(&mut r, "aaay").is_ok());
        let mut nested = Vec::new();
        for _ in 0..40 {
            nested.extend_from_slice(&[1, b'v', 0]);
        }
        nested.extend_from_slice(&[1, b'y', 0, 5]);
        let mut r = Reader { buf: &nested, pos: 0, big: false };
        assert!(r.value(b"v", 0).is_err());
        let garbage = vec![b'l', 4, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 3, 0, 0, 0, 1, 2, 3, 0, 0, 0, 0, 0];
        assert!(parse_message(&garbage, &mut q).is_err());
        let two_fds = marshal_message(KIND_RETURN, 0, 1, vec![(FIELD_UNIX_FDS, Value::U32(2))], &[]).unwrap();
        assert!(parse_message(&two_fds, &mut q).is_err());
    }

    #[test]
    fn big_endian_messages_are_read() {
        let mut bytes: Vec<u8> = vec![b'B', 2, 0, 1];
        bytes.extend_from_slice(&4u32.to_be_bytes());
        bytes.extend_from_slice(&5u32.to_be_bytes());
        bytes.extend_from_slice(&15u32.to_be_bytes());
        bytes.extend_from_slice(&[5, 1, b'u', 0]);
        bytes.extend_from_slice(&9u32.to_be_bytes());
        bytes.extend_from_slice(&[8, 1, b'g', 0, 1, b'u', 0, 0]);
        bytes.extend_from_slice(&[0x01, 0x02, 0x03, 0x04]);
        let mut q = VecDeque::new();
        let m = parse_message(&bytes, &mut q).unwrap();
        assert_eq!(m.reply_serial, Some(9));
        assert_eq!(m.body, vec![Value::U32(0x0102_0304)]);
    }

    #[test]
    fn address_parsing_and_escapes() {
        assert_eq!(unescape("a%20b%2"), b"a b%2".to_vec());
        assert!(connect_address("tcp:host=x,port=1").is_err());
        assert!(connect_address("unix:path=/nonexistent/haetty-test-bus").is_err());
    }

    #[test]
    fn calls_and_descriptors_cross_a_socket_pair() {
        let (a, b) = UnixStream::pair().unwrap();
        let server = std::thread::spawn(move || {
            let mut b = b;
            let mut got = Vec::new();
            let mut chunk = [0u8; 512];
            let serial = loop {
                let n = b.read(&mut chunk).unwrap();
                got.extend_from_slice(&chunk[..n]);
                if got.len() >= 16 && got.len() >= frame_len(&got).unwrap() {
                    break u32::from_le_bytes([got[8], got[9], got[10], got[11]]);
                }
            };
            let mut fds = [0i32; 2];
            // SAFETY: fds has room for the two descriptors pipe writes.
            assert_eq!(unsafe { libc::pipe(fds.as_mut_ptr()) }, 0);
            let reply = marshal_message(
                KIND_RETURN,
                0,
                9,
                vec![(FIELD_REPLY_SERIAL, Value::U32(serial)), (FIELD_UNIX_FDS, Value::U32(1))],
                &[Value::Fd(0)],
            )
            .unwrap();
            let mut iov = libc::iovec { iov_base: reply.as_ptr() as *mut _, iov_len: reply.len() };
            let mut ctrl = [0u64; 4];
            // SAFETY: msghdr is plain data for which all zero bytes is a valid value.
            let mut msg: libc::msghdr = unsafe { std::mem::zeroed() };
            msg.msg_iov = &mut iov;
            msg.msg_iovlen = 1;
            msg.msg_control = ctrl.as_mut_ptr().cast();
            // SAFETY: CMSG_SPACE is a pure size computation.
            msg.msg_controllen = unsafe { libc::CMSG_SPACE(4) } as _;
            // SAFETY: the control buffer is large enough for one header.
            let cm = unsafe { libc::CMSG_FIRSTHDR(&msg) };
            // SAFETY: cm points into ctrl, which holds room for one descriptor.
            unsafe {
                (*cm).cmsg_level = libc::SOL_SOCKET;
                (*cm).cmsg_type = libc::SCM_RIGHTS;
                (*cm).cmsg_len = libc::CMSG_LEN(4) as _;
                std::ptr::write_unaligned(libc::CMSG_DATA(cm) as *mut i32, fds[0]);
            }
            // SAFETY: msg describes live buffers and a valid descriptor.
            assert!(unsafe { libc::sendmsg(b.as_raw_fd(), &msg, 0) } > 0);
            // SAFETY: fds[0] was created above and is still open here.
            unsafe { libc::close(fds[0]) };
            fds[1]
        });
        let mut c = Connection::from_stream(a);
        let mut reply = c
            .call(
                Call {
                    dest: "x.y",
                    path: "/x".into(),
                    interface: "x.Y",
                    member: "Open",
                    body: vec![Value::Str("hi".into())],
                },
                Duration::from_secs(5),
            )
            .unwrap();
        let write_end = server.join().unwrap();
        let Some(Value::Fd(i)) = reply.body.first().cloned() else {
            panic!("no fd in the reply");
        };
        let fd = reply.take_fd(i).unwrap();
        assert!(reply.take_fd(i).is_none());
        let mut r = std::fs::File::from(fd);
        // SAFETY: write_end is the open write side of the pipe made by the server thread.
        let mut w = std::fs::File::from(unsafe { OwnedFd::from_raw_fd(write_end) });
        w.write_all(b"ok").unwrap();
        let mut two = [0u8; 2];
        r.read_exact(&mut two).unwrap();
        assert_eq!(&two, b"ok");
    }

    #[test]
    fn a_timed_out_call_returns_an_error() {
        let (a, _b) = UnixStream::pair().unwrap();
        let mut c = Connection::from_stream(a);
        let e = c
            .call(
                Call { dest: "x.y", path: "/x".into(), interface: "x.Y", member: "M", body: vec![] },
                Duration::from_millis(50),
            )
            .unwrap_err();
        assert_eq!(e.kind(), io::ErrorKind::TimedOut);
    }
}
