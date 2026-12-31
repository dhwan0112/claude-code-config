use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc};
use std::time::Instant;

use haetty_proto::paths::Endpoint;
use haetty_proto::transport::{dial, Dial};

use super::localapi::{exchange, request, ApiError, TIMEOUT};

pub fn get_from(pipes: &[String], path: &str) -> Result<Vec<u8>, ApiError> {
    let deadline = Instant::now() + TIMEOUT;
    let mut last = ApiError::Unreachable("no pipe".into());
    let mut stream = None;
    for p in pipes {
        let left = deadline.saturating_duration_since(Instant::now());
        match dial(&Endpoint(PathBuf::from(p)), left) {
            Dial::Connected(s) => {
                stream = Some(s);
                break;
            }
            Dial::NotRunning => last = ApiError::Unreachable("no pipe".into()),
            Dial::Failed(e) => last = ApiError::Unreachable(format!("{:?}", e.kind())),
        }
    }
    let mut s = stream.ok_or(last)?;
    let fired = Arc::new(AtomicBool::new(false));
    let (done, waiting) = mpsc::channel::<()>();
    let end = s.try_clone().map_err(|e| ApiError::Unreachable(format!("{:?}", e.kind())))?;
    let flag = fired.clone();
    let left = deadline.saturating_duration_since(Instant::now());
    let watch = std::thread::Builder::new()
        .name("haetty-localapi-timeout".into())
        .spawn(move || {
            if let Err(mpsc::RecvTimeoutError::Timeout) = waiting.recv_timeout(left) {
                flag.store(true, Ordering::SeqCst);
                end.shutdown();
            }
        })
        .map_err(|e| ApiError::Unreachable(format!("{:?}", e.kind())))?;
    let answer = exchange(&mut s, &request(path), || fired.load(Ordering::SeqCst));
    drop(done);
    let _ = watch.join();
    answer
}

#[cfg(test)]
mod tests {
    use std::io::{Read, Write};
    use std::time::Duration;

    use haetty_proto::transport::Listener;

    use super::*;

    fn pipe_name(tag: &str) -> String {
        format!(r"\\.\pipe\haetty-localapi-test-{}-{tag}", std::process::id())
    }

    fn serve_once(name: &str, answer: Vec<u8>, seen: mpsc::Sender<String>) {
        let listener = Listener::bind(&Endpoint(PathBuf::from(name))).unwrap();
        std::thread::spawn(move || {
            let mut s = listener.accept().unwrap();
            let mut raw = vec![];
            let mut buf = [0u8; 2048];
            while !raw.windows(4).any(|w| w == b"\r\n\r\n") {
                match s.read(&mut buf) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => raw.extend_from_slice(&buf[..n]),
                }
            }
            let _ = seen.send(String::from_utf8_lossy(&raw).into_owned());
            let _ = s.write_all(&answer);
            std::thread::sleep(Duration::from_millis(300));
        });
    }

    #[test]
    fn the_request_names_the_localapi_host_and_carries_no_referer_or_origin() {
        let name = pipe_name("request");
        let (tx, rx) = mpsc::channel();
        serve_once(&name, b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\n{}".to_vec(), tx);
        let body = get_from(&[name], "/localapi/v0/whois?addr=100.64.0.2:5").unwrap();
        assert_eq!(body, b"{}");
        let req = rx.recv().unwrap().to_lowercase();
        assert!(req.starts_with("get /localapi/v0/whois?addr=100.64.0.2:5 http/1.1\r\n"), "{req}");
        assert!(req.contains("\r\nhost: local-tailscaled.sock\r\n"), "{req}");
        assert!(!req.contains("referer") && !req.contains("origin") && !req.contains("authorization"), "{req}");
    }

    #[test]
    fn a_chunked_answer_is_read_and_one_that_stays_open_after_its_length_is_not_waited_for() {
        let name = pipe_name("chunked");
        let (tx, _rx) = mpsc::channel();
        serve_once(
            &name,
            b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n3\r\nabc\r\n4\r\ndefg\r\n0\r\n\r\n".to_vec(),
            tx,
        );
        assert_eq!(get_from(&[name], "/x").unwrap(), b"abcdefg");
        let name = pipe_name("length");
        let (tx, _rx) = mpsc::channel();
        serve_once(&name, b"HTTP/1.1 200 OK\r\nContent-Length: 5\r\n\r\nhello".to_vec(), tx);
        let t = Instant::now();
        assert_eq!(get_from(&[name], "/x").unwrap(), b"hello");
        assert!(t.elapsed() < Duration::from_millis(1500), "{:?}", t.elapsed());
    }

    #[test]
    fn a_missing_pipe_a_silent_one_a_closed_one_and_a_404_are_errors() {
        let missing = pipe_name("missing");
        assert!(matches!(get_from(std::slice::from_ref(&missing), "/x"), Err(ApiError::Unreachable(_))));
        let silent = pipe_name("silent");
        let held = Listener::bind(&Endpoint(PathBuf::from(&silent))).unwrap();
        let accepted = std::thread::spawn(move || {
            let s = held.accept();
            std::thread::sleep(Duration::from_secs(4));
            drop(s);
        });
        let t = Instant::now();
        assert_eq!(get_from(&[silent], "/x"), Err(ApiError::Timeout));
        assert!(
            t.elapsed() >= Duration::from_millis(1900) && t.elapsed() < Duration::from_secs(5),
            "{:?}",
            t.elapsed()
        );
        let _ = accepted.join();
        let closed = pipe_name("closed");
        let (tx, _rx) = mpsc::channel();
        serve_once(&closed, vec![], tx);
        assert!(matches!(get_from(&[closed], "/x"), Err(ApiError::Unreachable(_))));
        let nf = pipe_name("nf");
        let (tx, _rx) = mpsc::channel();
        serve_once(&nf, b"HTTP/1.1 404 Not Found\r\nContent-Length: 8\r\n\r\nno match".to_vec(), tx);
        assert_eq!(get_from(&[missing, nf], "/x"), Err(ApiError::Http(404)));
    }
}
