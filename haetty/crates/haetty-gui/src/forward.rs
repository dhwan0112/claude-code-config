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

pub fn wrap(text: &str, width: usize) -> Vec<String> {
    let width = width.max(8);
    let mut rows = vec![String::new()];
    for word in text.split(' ') {
        let mut word: Vec<char> = word.chars().collect();
        loop {
            let row = rows.last_mut().expect("one row");
            let used = row.chars().count();
            let room = width.saturating_sub(used + usize::from(used > 0));
            if word.len() <= room {
                if used > 0 {
                    row.push(' ');
                }
                row.extend(word.iter());
                break;
            }
            if used > 0 {
                rows.push(String::new());
                continue;
            }
            let rest = word.split_off(width);
            row.extend(word.iter());
            word = rest;
            rows.push(String::new());
        }
    }
    rows.retain(|r| !r.is_empty());
    rows
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_port_alone_forwards_the_same_port_on_the_host_itself() {
        let f = parse("8080").unwrap();
        assert_eq!(f, Forward { local: 8080, target: "localhost".into(), remote: 8080 });
        assert_eq!(line(&f, "pauli"), "ssh -L 8080:localhost:8080 pauli");
    }

    #[test]
    fn three_parts_name_the_local_port_the_target_and_its_port() {
        let f = parse(" 15432:db.internal:5432 ").unwrap();
        assert_eq!(args(&f, "box"), ["-L", "15432:db.internal:5432", "box"]);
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

    #[test]
    fn the_palette_shows_the_line_and_picks_exactly_it() {
        use crate::ui::{Palette, Pick};
        let mut p = Palette::forward(vec!["dirac".into(), "pauli".into()]);
        p.query = "pau".into();
        assert!(p.host_step());
        assert_eq!(p.current(), None, "no port yet");
        p.query = "8080".into();
        let g = crate::ui::Greys::from(
            haetty_core::Rgb { r: 220, g: 220, b: 220 },
            haetty_core::Rgb { r: 30, g: 30, b: 30 },
        );
        let mut grid = vec![vec![haetty_core::Cell::default(); 100]; 12];
        p.draw(&mut grid, 0, &crate::keymap::Keymap::default(), g);
        let shown: Vec<String> = grid
            .iter()
            .map(|r| r.iter().map(|c| if c.text.is_empty() { " " } else { c.text.as_str() }).collect())
            .collect();
        assert!(shown.iter().any(|l| l.contains("Enter runs: ssh -L 8080:localhost:8080 pauli ")), "{shown:#?}");
        assert!(shown.iter().any(|l| l.contains("in a new tab · Esc: cancel")), "{shown:#?}");
        match p.current() {
            Some(Pick::Forward(h, f)) => assert_eq!(line(&f, &h), "ssh -L 8080:localhost:8080 pauli"),
            other => panic!("{other:?}"),
        }
        p.query = "80:a b:90".into();
        assert_eq!(p.current(), None, "a bad spec runs nothing");
    }

    #[test]
    fn a_long_line_is_wrapped_never_cut() {
        let text = "Enter runs: ssh -F /a/very/long/path/to/an/ssh_config_file_used_only_by_tests -L 15432:database.internal.example.com:5432 some-long-host-name";
        let rows = wrap(text, 30);
        assert!(rows.iter().all(|r| r.chars().count() <= 30), "{rows:#?}");
        assert_eq!(rows.join(" ").replace(' ', ""), text.replace(' ', ""), "every character is shown");
        assert_eq!(wrap("short line", 30), ["short line"]);
    }
}
