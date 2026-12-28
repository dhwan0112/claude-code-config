pub mod line;
#[cfg(test)]
mod path;
pub mod plan;
#[cfg(test)]
pub mod run;
pub mod window;

use crate::keychain::{plain_name, MAX_HOST, MAX_USER};

pub fn target(text: &str) -> Result<(Option<&str>, &str), &'static str> {
    let (user, host) = match text.split_once('@') {
        Some((user, host)) => (Some(user), host),
        None => (None, text),
    };
    if !plain_name(host, MAX_HOST, &['.', '-', '_', ':']) || host.starts_with('_') {
        return Err("takes a host name of letters, digits, '.', '-', '_' and ':' that starts with a letter or digit");
    }
    if user.is_some_and(|u| !plain_name(u, MAX_USER, &['.', '-', '_'])) {
        return Err("takes USER@HOST with a user name of letters, digits, '.', '-' and '_'");
    }
    Ok((user, host))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_target_is_a_host_or_user_at_host_and_never_an_option_of_ssh() {
        assert_eq!(target("testhost"), Ok((None, "testhost")));
        assert_eq!(target("tester@test-host.example"), Ok((Some("tester"), "test-host.example")));
        assert_eq!(target("_svc@10.0.0.7"), Ok((Some("_svc"), "10.0.0.7")));
        assert!(target("fe80::1").is_ok());
        for bad in [
            "",
            "-oProxyCommand=id",
            "--",
            "-",
            "tester@-oProxyCommand=id",
            "-l@testhost",
            "@testhost",
            "tester@",
            "a@b@c",
            "test host",
            "testhost;id",
            "testhost\n",
            "$(id)",
            "`id`",
            "tester@test/host",
            "te ster@testhost",
            "_testhost",
            ".testhost",
            "testhost\u{202e}",
        ] {
            assert!(target(bad).is_err(), "{bad:?}");
        }
        assert!(target(&"h".repeat(255)).is_ok() && target(&"h".repeat(256)).is_err());
        assert!(target(&format!("{}@h", "u".repeat(64))).is_ok() && target(&format!("{}@h", "u".repeat(65))).is_err());
    }
}
