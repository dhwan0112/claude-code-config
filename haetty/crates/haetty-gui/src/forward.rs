#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Forward {
    pub local: u16,
    pub target: String,
    pub remote: u16,
}

fn port(s: &str) -> Result<u16, String> {
    match s.trim().parse::<u16>() {
        Ok(p) if p > 0 => Ok(p),
        _ => Err(format!("{s:?} is not a port (1-65535)")),
    }
}

fn target_ok(t: &str) -> bool {
    !t.is_empty()
        && t.len() <= 253
        && !t.starts_with('-')
        && t.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
}

pub fn parse(spec: &str) -> Result<Forward, String> {
    let parts: Vec<&str> = spec.trim().split(':').collect();
    match parts.as_slice() {
        [p] => {
            let p = port(p)?;
            Ok(Forward { local: p, target: "localhost".into(), remote: p })
        }
        [l, t, r] => {
            let t = t.trim();
            if !target_ok(t) {
                return Err(format!("{t:?} is not a host name"));
            }
            Ok(Forward { local: port(l)?, target: t.to_string(), remote: port(r)? })
        }
        _ => Err("type PORT, or LOCAL:HOST:REMOTE".into()),
    }
}

pub fn host_ok(host: &str) -> bool {
    !host.is_empty() && !host.starts_with('-') && !host.chars().any(|c| c.is_whitespace() || c.is_control())
}

pub fn args(f: &Forward, host: &str) -> Vec<String> {
    let mut a = crate::hosts::config_args();
    a.extend(["-L".into(), format!("{}:{}:{}", f.local, f.target, f.remote), host.to_string()]);
    a
}

pub fn line(f: &Forward, host: &str) -> String {
    std::iter::once("ssh".to_string()).chain(args(f, host)).collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_port_alone_forwards_the_same_port_on_the_host_itself() {
        let f = parse("8080").unwrap();
        assert_eq!(f, Forward { local: 8080, target: "localhost".into(), remote: 8080 });
        let config: String = crate::hosts::config_args().iter().map(|a| format!("{a} ")).collect();
        assert_eq!(line(&f, "pauli"), format!("ssh {config}-L 8080:localhost:8080 pauli"));
    }

    #[test]
    fn three_parts_name_the_local_port_the_target_and_its_port() {
        let f = parse(" 15432:db.internal:5432 ").unwrap();
        let mut want = crate::hosts::config_args();
        want.extend(["-L".to_string(), "15432:db.internal:5432".into(), "box".into()]);
        assert_eq!(args(&f, "box"), want);
    }

    #[test]
    fn anything_else_is_refused() {
        for bad in ["", "0", "70000", "80:", "a:b", "1:-oProxyCommand=x:2", "1:a b:2", "1:a;b:2", "1:2:3:4", "x"] {
            assert!(parse(bad).is_err(), "{bad:?}");
        }
        assert!(!host_ok("-oProxyCommand=x"));
        assert!(!host_ok("a b"));
        assert!(host_ok("pauli"));
    }

    #[test]
    fn the_line_shown_is_the_command_run() {
        let f = parse("3000").unwrap();
        let shown = line(&f, "dirac");
        let run: Vec<String> = std::iter::once("ssh".to_string()).chain(args(&f, "dirac")).collect();
        assert_eq!(shown, run.join(" "));
    }

    #[test]
    fn hosts_rs_adds_no_forwarding_of_its_own() {
        let src = include_str!("hosts.rs");
        let code = &src[..src.find("#[cfg(test)]").unwrap_or(src.len())];
        assert!(!code.contains("\"-L\"") && !code.contains("-L "), "only forward.rs builds an ssh -L");
    }
}
