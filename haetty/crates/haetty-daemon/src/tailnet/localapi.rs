use std::net::IpAddr;
use std::time::Duration;

use haetty_cc::Json;

pub const TIMEOUT: Duration = Duration::from_secs(2);

#[cfg(unix)]
const SOCKETS: [&str; 2] = ["/run/tailscale/tailscaled.sock", "/var/run/tailscale/tailscaled.sock"];
#[cfg(windows)]
const SOCKETS: [&str; 1] = [r"\\.\pipe\ProtectedPrefix\Administrators\Tailscale\tailscaled"];
#[cfg(not(any(unix, windows)))]
const SOCKETS: [&str; 0] = [];
const MAX_RESPONSE: usize = 1 << 20;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ApiError {
    Unreachable(String),
    Timeout,
    Http(u16),
    Bad(String),
    Unsupported,
}

impl std::fmt::Display for ApiError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ApiError::Unreachable(why) => write!(f, "tailscaled is not reachable ({why})"),
            ApiError::Timeout => f.write_str("tailscaled did not answer in time"),
            ApiError::Http(code) => write!(f, "tailscaled answered {code}"),
            ApiError::Bad(why) => write!(f, "tailscaled gave an unreadable answer ({why})"),
            ApiError::Unsupported => f.write_str("the tailnet listener is not on this platform"),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Status {
    pub backend: String,
    pub tun: bool,
    pub self_user: u64,
    pub self_tagged: bool,
    pub self_ips: Vec<IpAddr>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Whois {
    pub name: String,
    pub stable_id: String,
    pub tagged: bool,
    pub sharer: u64,
    pub user: u64,
    pub profile: u64,
}

impl Whois {
    pub fn short_name(&self) -> &str {
        self.name.split('.').next().unwrap_or_default()
    }
}

fn id(j: Option<&Json>) -> Result<u64, ApiError> {
    match j {
        None | Some(Json::Null) => Ok(0),
        Some(Json::Num(n)) if n.fract() == 0.0 && (0.0..9_007_199_254_740_992.0).contains(n) => Ok(*n as u64),
        _ => Err(ApiError::Bad("an id outside what is read exactly".into())),
    }
}

fn non_empty_list(j: Option<&Json>) -> Result<bool, ApiError> {
    match j {
        None | Some(Json::Null) => Ok(false),
        Some(Json::Arr(a)) => Ok(!a.is_empty()),
        _ => Err(ApiError::Bad("a list expected".into())),
    }
}

fn bad(why: &str) -> ApiError {
    ApiError::Bad(why.into())
}

impl Status {
    pub fn parse(text: &str) -> Result<Status, ApiError> {
        let j = Json::parse(text).map_err(ApiError::Bad)?;
        let me = j.get("Self").filter(|s| matches!(s, Json::Obj(_))).ok_or_else(|| bad("no Self"))?;
        let ips = |v: Option<&Json>| -> Vec<IpAddr> {
            v.and_then(Json::arr)
                .into_iter()
                .flatten()
                .filter_map(|a| a.str().and_then(|s| s.parse::<IpAddr>().ok()))
                .collect()
        };
        let mut self_ips = ips(me.get("TailscaleIPs"));
        for ip in ips(j.get("TailscaleIPs")) {
            if !self_ips.contains(&ip) {
                self_ips.push(ip);
            }
        }
        Ok(Status {
            backend: j.get("BackendState").and_then(Json::str).ok_or_else(|| bad("no BackendState"))?.to_string(),
            tun: j.get("TUN").and_then(Json::bool).unwrap_or(false),
            self_user: id(me.get("UserID"))?,
            self_tagged: non_empty_list(me.get("Tags"))?,
            self_ips,
        })
    }
}

impl Whois {
    pub fn parse(text: &str) -> Result<Whois, ApiError> {
        let j = Json::parse(text).map_err(ApiError::Bad)?;
        let node = j.get("Node").filter(|s| matches!(s, Json::Obj(_))).ok_or_else(|| bad("no Node"))?;
        let profile =
            j.get("UserProfile").filter(|s| matches!(s, Json::Obj(_))).ok_or_else(|| bad("no UserProfile"))?;
        let name = node.get("Name").and_then(Json::str).ok_or_else(|| bad("no Node.Name"))?;
        Ok(Whois {
            name: name.trim_end_matches('.').to_lowercase(),
            stable_id: node.get("StableID").and_then(Json::str).unwrap_or_default().to_string(),
            tagged: non_empty_list(node.get("Tags"))?,
            sharer: id(node.get("Sharer"))?,
            user: id(node.get("User"))?,
            profile: id(profile.get("ID"))?,
        })
    }
}

struct Head<'a> {
    code: u16,
    chunked: bool,
    length: Option<usize>,
    body: &'a [u8],
}

fn head(raw: &[u8]) -> Result<Head<'_>, ApiError> {
    let end = raw.windows(4).position(|w| w == b"\r\n\r\n").ok_or_else(|| bad("no header end"))?;
    let text = std::str::from_utf8(&raw[..end]).map_err(|_| bad("header"))?;
    let mut lines = text.split("\r\n");
    let code = lines
        .next()
        .and_then(|l| l.split(' ').nth(1))
        .and_then(|c| c.parse::<u16>().ok())
        .ok_or_else(|| bad("status line"))?;
    let header = |name: &str| {
        lines
            .clone()
            .filter_map(|l| l.split_once(':'))
            .find(|(k, _)| k.trim().eq_ignore_ascii_case(name))
            .map(|(_, v)| v.trim().to_string())
    };
    Ok(Head {
        code,
        chunked: header("transfer-encoding").is_some_and(|v| v.eq_ignore_ascii_case("chunked")),
        length: header("content-length").and_then(|v| v.parse::<usize>().ok()),
        body: &raw[end + 4..],
    })
}

pub fn parse_response(raw: &[u8]) -> Result<(u16, Vec<u8>), ApiError> {
    let h = head(raw)?;
    if h.chunked {
        return Ok((h.code, dechunk(h.body)?));
    }
    if let Some(n) = h.length {
        if h.body.len() < n {
            return Err(bad("short body"));
        }
        return Ok((h.code, h.body[..n].to_vec()));
    }
    Ok((h.code, h.body.to_vec()))
}

pub fn request(path: &str) -> String {
    format!(
        "GET {path} HTTP/1.1\r\nHost: local-tailscaled.sock\r\nConnection: close\r\nAccept: application/json\r\n\r\n"
    )
}

pub fn finish(raw: &[u8]) -> Result<Vec<u8>, ApiError> {
    let (code, body) = parse_response(raw)?;
    if code == 200 {
        Ok(body)
    } else {
        Err(ApiError::Http(code))
    }
}

#[cfg(any(windows, test))]
fn complete(raw: &[u8]) -> bool {
    match head(raw) {
        Ok(h) if h.chunked => dechunk(h.body).is_ok(),
        Ok(h) => h.length.is_some_and(|n| h.body.len() >= n),
        Err(_) => false,
    }
}

#[cfg(any(windows, test))]
pub(super) fn exchange(
    s: &mut (impl std::io::Read + std::io::Write),
    request: &str,
    timed_out: impl Fn() -> bool,
) -> Result<Vec<u8>, ApiError> {
    let io = |e: std::io::Error| {
        if timed_out() {
            ApiError::Timeout
        } else {
            ApiError::Unreachable(format!("{:?}", e.kind()))
        }
    };
    s.write_all(request.as_bytes()).map_err(io)?;
    let mut raw = vec![];
    let mut buf = [0u8; 8192];
    while !complete(&raw) {
        match s.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => {
                raw.extend_from_slice(&buf[..n]);
                if raw.len() > MAX_RESPONSE {
                    return Err(bad("too long"));
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
            Err(e) => return Err(io(e)),
        }
    }
    if !complete(&raw) && timed_out() {
        return Err(ApiError::Timeout);
    }
    if raw.is_empty() {
        return Err(ApiError::Unreachable("closed without an answer".into()));
    }
    finish(&raw)
}

fn dechunk(mut rest: &[u8]) -> Result<Vec<u8>, ApiError> {
    let mut out = vec![];
    loop {
        let eol = rest.windows(2).position(|w| w == b"\r\n").ok_or_else(|| bad("chunk size"))?;
        let size = std::str::from_utf8(&rest[..eol])
            .ok()
            .and_then(|s| usize::from_str_radix(s.split(';').next()?.trim(), 16).ok());
        let size = size.ok_or_else(|| bad("chunk size"))?;
        rest = &rest[eol + 2..];
        if size == 0 {
            return Ok(out);
        }
        if rest.len() < size + 2 {
            return Err(bad("short chunk"));
        }
        out.extend_from_slice(&rest[..size]);
        rest = &rest[size + 2..];
    }
}

fn socket_paths() -> Vec<String> {
    match super::test_var("HAETTY_TEST_LOCALAPI") {
        Some(p) => vec![p],
        None => SOCKETS.iter().map(|s| s.to_string()).collect(),
    }
}

pub fn get(path: &str) -> Result<Vec<u8>, ApiError> {
    get_from(&socket_paths(), path)
}

#[cfg(unix)]
fn get_from(sockets: &[String], path: &str) -> Result<Vec<u8>, ApiError> {
    use std::io::{Read, Write};
    use std::os::unix::net::UnixStream;
    use std::time::Instant;

    let deadline = Instant::now() + TIMEOUT;
    let mut last = ApiError::Unreachable("no socket".into());
    let mut stream = None;
    for p in sockets {
        match UnixStream::connect(p) {
            Ok(s) => {
                stream = Some(s);
                break;
            }
            Err(e) => last = ApiError::Unreachable(format!("{:?}", e.kind())),
        }
    }
    let mut s = stream.ok_or(last)?;
    let io = |e: std::io::Error| match e.kind() {
        std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut => ApiError::Timeout,
        k => ApiError::Unreachable(format!("{k:?}")),
    };
    s.set_write_timeout(Some(TIMEOUT)).map_err(io)?;
    s.write_all(request(path).as_bytes()).map_err(io)?;
    let mut raw = vec![];
    let mut buf = [0u8; 8192];
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Err(ApiError::Timeout);
        }
        s.set_read_timeout(Some(left)).map_err(io)?;
        match s.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => {
                raw.extend_from_slice(&buf[..n]);
                if raw.len() > MAX_RESPONSE {
                    return Err(bad("too long"));
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
            Err(e) => return Err(io(e)),
        }
    }
    finish(&raw)
}

#[cfg(windows)]
fn get_from(pipes: &[String], path: &str) -> Result<Vec<u8>, ApiError> {
    super::pipe::get_from(pipes, path)
}

#[cfg(not(any(unix, windows)))]
fn get_from(_sockets: &[String], _path: &str) -> Result<Vec<u8>, ApiError> {
    Err(ApiError::Unsupported)
}

fn text(body: Vec<u8>) -> Result<String, ApiError> {
    String::from_utf8(body).map_err(|_| bad("not text"))
}

pub fn status() -> Result<Status, ApiError> {
    Status::parse(&text(get("/localapi/v0/status?peers=false")?)?)
}

pub fn whois(addr: std::net::SocketAddr) -> Result<Whois, ApiError> {
    Whois::parse(&text(get(&format!("/localapi/v0/whois?addr={addr}"))?)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    const STATUS: &str = r#"{"Version":"1.2","TUN":true,"BackendState":"Running","TailscaleIPs":["100.64.0.1","fd7a:115c:a1e0::1"],
        "Self":{"ID":"n1","UserID":1234567890123,"TailscaleIPs":["100.64.0.1","fd7a:115c:a1e0::1"],"Tags":null,"HostName":"kramers"}}"#;
    const WHOIS: &str = r#"{"Node":{"ID":5,"StableID":"nPauliCNTRL","Name":"Pauli.Tail1.ts.net.","User":1234567890123,"Tags":null,"Addresses":["100.64.0.2/32"]},
        "UserProfile":{"ID":1234567890123,"LoginName":"someone@example.com","DisplayName":"Someone"},"CapMap":{}}"#;

    #[test]
    fn status_and_whois_are_read_as_the_rule_needs_them() {
        let s = Status::parse(STATUS).unwrap();
        assert_eq!(s.backend, "Running");
        assert!(s.tun && !s.self_tagged);
        assert_eq!(s.self_user, 1234567890123);
        assert_eq!(s.self_ips.len(), 2);
        let w = Whois::parse(WHOIS).unwrap();
        assert_eq!((w.name.as_str(), w.short_name()), ("pauli.tail1.ts.net", "pauli"));
        assert_eq!(w.stable_id, "nPauliCNTRL", "the StableID keeps its case");
        let without = WHOIS.replace(r#""StableID":"nPauliCNTRL","#, "");
        assert_eq!(Whois::parse(&without).unwrap().stable_id, "", "no StableID reads as empty");
        assert_eq!((w.tagged, w.sharer, w.user, w.profile), (false, 0, 1234567890123, 1234567890123));
        let tagged = WHOIS.replace(r#""Tags":null"#, r#""Tags":["tag:server"]"#);
        assert!(Whois::parse(&tagged).unwrap().tagged);
        let shared = WHOIS.replace(r#""User":"#, r#""Sharer":9,"User":"#);
        assert_eq!(Whois::parse(&shared).unwrap().sharer, 9);
        let tun_off = STATUS.replace(r#""TUN":true"#, r#""TUN":false"#);
        assert!(!Status::parse(&tun_off).unwrap().tun);
    }

    #[test]
    fn an_answer_that_is_not_what_the_api_gives_is_an_error() {
        for bad in ["", "{", "[]", r#"{"Node":{}}"#, r#"{"Node":{"Name":"a"},"UserProfile":null}"#] {
            assert!(Whois::parse(bad).is_err(), "{bad}");
        }
        for bad in ["", "{", r#"{"BackendState":"Running"}"#, r#"{"Self":{}}"#] {
            assert!(Status::parse(bad).is_err(), "{bad}");
        }
        let huge = STATUS.replace("1234567890123", "12345678901234567890");
        assert!(Status::parse(&huge).is_err(), "an id a number cannot hold exactly is not read");
    }

    #[test]
    fn a_response_is_read_with_a_length_in_chunks_or_up_to_the_end() {
        let plain = b"HTTP/1.1 200 OK\r\nContent-Length: 5\r\n\r\nhello-and-more";
        assert_eq!(parse_response(plain).unwrap(), (200, b"hello".to_vec()));
        let chunked = b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n3\r\nabc\r\n4;x=1\r\ndefg\r\n0\r\n\r\n";
        assert_eq!(parse_response(chunked).unwrap(), (200, b"abcdefg".to_vec()));
        let end = b"HTTP/1.1 404 Not Found\r\n\r\nno match";
        assert_eq!(parse_response(end).unwrap(), (404, b"no match".to_vec()));
        assert!(parse_response(b"HTTP/1.1 200 OK\r\nContent-Length: 9\r\n\r\nabc").is_err());
        assert!(parse_response(b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n9\r\nabc").is_err());
        assert!(parse_response(b"garbage").is_err());
    }

    #[test]
    fn the_request_is_a_get_for_the_localapi_host_with_no_referer_origin_or_credential() {
        let r = request("/localapi/v0/status?peers=false");
        assert_eq!(
            r,
            "GET /localapi/v0/status?peers=false HTTP/1.1\r\nHost: local-tailscaled.sock\r\nConnection: close\r\nAccept: application/json\r\n\r\n"
        );
        let lower = r.to_lowercase();
        assert!(!lower.contains("referer") && !lower.contains("origin") && !lower.contains("authorization"));
    }

    #[test]
    fn an_answer_is_finished_only_when_its_length_or_its_last_chunk_is_there() {
        assert!(!complete(b""));
        assert!(!complete(b"HTTP/1.1 200 OK\r\nContent-Length: 5\r\n"));
        assert!(!complete(b"HTTP/1.1 200 OK\r\nContent-Length: 5\r\n\r\nhel"));
        assert!(complete(b"HTTP/1.1 200 OK\r\nContent-Length: 5\r\n\r\nhello"));
        assert!(!complete(b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n3\r\nabc\r\n"));
        assert!(complete(b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n3\r\nabc\r\n0\r\n\r\n"));
        assert!(!complete(b"HTTP/1.1 200 OK\r\n\r\nno length: only the end tells"));
        assert_eq!(finish(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\n{}").unwrap(), b"{}");
        assert_eq!(finish(b"HTTP/1.1 403 Forbidden\r\nContent-Length: 0\r\n\r\n"), Err(ApiError::Http(403)));
    }

    struct Wire {
        said: Vec<u8>,
        parts: std::collections::VecDeque<std::io::Result<Vec<u8>>>,
    }

    impl std::io::Read for Wire {
        fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
            match self.parts.pop_front() {
                None => Ok(0),
                Some(Err(e)) => Err(e),
                Some(Ok(p)) => {
                    buf[..p.len()].copy_from_slice(&p);
                    Ok(p.len())
                }
            }
        }
    }

    impl std::io::Write for Wire {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            self.said.extend_from_slice(buf);
            Ok(buf.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    fn wire(parts: Vec<std::io::Result<Vec<u8>>>) -> Wire {
        Wire { said: vec![], parts: parts.into() }
    }

    #[test]
    fn an_exchange_sends_the_request_reads_parts_and_stops_at_a_complete_answer() {
        let mut w = wire(vec![
            Ok(b"HTTP/1.1 200 OK\r\nContent-Le".to_vec()),
            Ok(b"ngth: 5\r\n\r\nhe".to_vec()),
            Ok(b"llo".to_vec()),
            Err(std::io::Error::other("read after the end")),
        ]);
        assert_eq!(exchange(&mut w, &request("/x"), || false).unwrap(), b"hello");
        assert!(w.said.starts_with(b"GET /x HTTP/1.1\r\n"));
    }

    #[test]
    fn an_exchange_that_ends_early_is_empty_late_or_too_long_is_an_error() {
        let mut empty = wire(vec![]);
        assert!(matches!(exchange(&mut empty, &request("/x"), || false), Err(ApiError::Unreachable(_))));
        let mut cut = wire(vec![Ok(b"HTTP/1.1 200 OK\r\nContent-Length: 9\r\n\r\nabc".to_vec())]);
        assert!(matches!(exchange(&mut cut, &request("/x"), || false), Err(ApiError::Bad(_))));
        let mut late = wire(vec![Err(std::io::Error::other("cancelled"))]);
        assert_eq!(exchange(&mut late, &request("/x"), || true), Err(ApiError::Timeout));
        let mut broken = wire(vec![Err(std::io::Error::other("reset"))]);
        assert!(matches!(exchange(&mut broken, &request("/x"), || false), Err(ApiError::Unreachable(_))));
        let mut huge = wire(vec![Ok(b"HTTP/1.1 200 OK\r\nContent-Length: 4000000\r\n\r\n".to_vec())]);
        for _ in 0..200 {
            huge.parts.push_back(Ok(vec![b'x'; 8000]));
        }
        assert_eq!(exchange(&mut huge, &request("/x"), || false), Err(bad("too long")));
        let mut refused = wire(vec![Ok(b"HTTP/1.1 404 Not Found\r\nContent-Length: 8\r\n\r\nno match".to_vec())]);
        assert_eq!(exchange(&mut refused, &request("/x"), || false), Err(ApiError::Http(404)));
    }

    #[cfg(unix)]
    fn serve_once(path: &std::path::Path, answer: Vec<u8>, seen: std::sync::mpsc::Sender<String>) {
        use std::io::{Read, Write};
        let l = std::os::unix::net::UnixListener::bind(path).unwrap();
        std::thread::spawn(move || {
            let (mut s, _) = l.accept().unwrap();
            let mut buf = [0u8; 2048];
            let n = s.read(&mut buf).unwrap();
            let _ = seen.send(String::from_utf8_lossy(&buf[..n]).into_owned());
            let _ = s.write_all(&answer);
            std::thread::sleep(Duration::from_millis(100));
        });
    }

    #[cfg(unix)]
    #[test]
    fn the_request_names_the_localapi_host_and_carries_no_referer_or_origin() {
        let dir = haetty_testkit::run_dir("tailnet-localapi-request");
        let sock = dir.join("ts.sock");
        let (tx, rx) = std::sync::mpsc::channel();
        serve_once(&sock, b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\n{}".to_vec(), tx);
        let body = get_from(&[sock.to_string_lossy().into_owned()], "/localapi/v0/whois?addr=100.64.0.2:5").unwrap();
        assert_eq!(body, b"{}");
        let req = rx.recv().unwrap().to_lowercase();
        assert!(req.starts_with("get /localapi/v0/whois?addr=100.64.0.2:5 http/1.1\r\n"), "{req}");
        assert!(req.contains("\r\nhost: local-tailscaled.sock\r\n"), "{req}");
        assert!(!req.contains("referer") && !req.contains("origin"), "{req}");
        haetty_testkit::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[test]
    fn a_missing_socket_a_silent_one_and_a_404_are_errors() {
        let dir = haetty_testkit::run_dir("tailnet-localapi-errors");
        let missing = dir.join("none.sock").to_string_lossy().into_owned();
        assert!(matches!(get_from(std::slice::from_ref(&missing), "/x"), Err(ApiError::Unreachable(_))));
        let silent = dir.join("silent.sock");
        let l = std::os::unix::net::UnixListener::bind(&silent).unwrap();
        let t = std::time::Instant::now();
        let r = get_from(&[silent.to_string_lossy().into_owned()], "/x");
        assert_eq!(r, Err(ApiError::Timeout));
        assert!(
            t.elapsed() >= Duration::from_millis(1900) && t.elapsed() < Duration::from_secs(5),
            "{:?}",
            t.elapsed()
        );
        drop(l);
        let (tx, _rx) = std::sync::mpsc::channel();
        let nf = dir.join("nf.sock");
        serve_once(&nf, b"HTTP/1.1 404 Not Found\r\nContent-Length: 8\r\n\r\nno match".to_vec(), tx);
        assert_eq!(get_from(&[missing, nf.to_string_lossy().into_owned()], "/x"), Err(ApiError::Http(404)));
        haetty_testkit::remove_dir_all(&dir);
    }
}
