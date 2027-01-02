use std::ffi::OsString;
use std::process::Command;

const COVERED: [&str; 4] = ["LC_COLLATE", "LC_MONETARY", "LC_NUMERIC", "LC_TIME"];

pub fn english(c: &mut Command) -> &mut Command {
    for (name, value) in changes(std::env::var_os("LC_ALL")) {
        match value {
            Some(v) => c.env(name, v),
            None => c.env_remove(name),
        };
    }
    c
}

fn changes(all: Option<OsString>) -> Vec<(&'static str, Option<OsString>)> {
    let mut set = vec![("LC_MESSAGES", Some("C".into())), ("LANGUAGE", None), ("LC_ALL", None)];
    if let Some(all) = all.filter(|v| !v.is_empty()) {
        set.extend([("LANG", Some(all.clone())), ("LC_CTYPE", Some(all))]);
        set.extend(COVERED.map(|name| (name, None)));
    }
    set
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    fn after(before: &[(&str, &str)]) -> BTreeMap<String, String> {
        let mut env: BTreeMap<String, String> = before.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
        for (name, value) in changes(env.get("LC_ALL").map(OsString::from)) {
            match value {
                Some(v) => env.insert(name.into(), v.into_string().unwrap()),
                None => env.remove(name),
            };
        }
        env
    }

    fn map(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
        pairs.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect()
    }

    #[test]
    fn a_language_list_goes_and_the_encoding_stays() {
        assert_eq!(
            after(&[("LANG", "en_US.UTF-8"), ("LANGUAGE", "ko"), ("LC_TIME", "ko_KR.UTF-8")]),
            map(&[("LANG", "en_US.UTF-8"), ("LC_MESSAGES", "C"), ("LC_TIME", "ko_KR.UTF-8")])
        );
        assert_eq!(
            after(&[("LANG", "ko_KR.UTF-8"), ("LC_CTYPE", "ko_KR.eucKR"), ("LC_MESSAGES", "ko_KR.UTF-8")]),
            map(&[("LANG", "ko_KR.UTF-8"), ("LC_CTYPE", "ko_KR.eucKR"), ("LC_MESSAGES", "C")])
        );
        assert_eq!(after(&[]), map(&[("LC_MESSAGES", "C")]));
    }

    #[test]
    fn a_locale_for_everything_stays_for_all_but_the_messages() {
        assert_eq!(
            after(&[("LC_ALL", "ko_KR.UTF-8"), ("LANG", "C"), ("LC_CTYPE", "C"), ("LC_TIME", "C"), ("LANGUAGE", "ko")]),
            map(&[("LANG", "ko_KR.UTF-8"), ("LC_CTYPE", "ko_KR.UTF-8"), ("LC_MESSAGES", "C")])
        );
        assert_eq!(
            after(&[("LC_ALL", ""), ("LANG", "de_DE.UTF-8")]),
            map(&[("LANG", "de_DE.UTF-8"), ("LC_MESSAGES", "C")])
        );
    }

    #[test]
    fn the_command_gets_it_and_keeps_the_rest_of_its_own() {
        let mut c = Command::new("git");
        c.env("GIT_OPTIONAL_LOCKS", "0");
        english(&mut c);
        let env: BTreeMap<_, _> = c.get_envs().collect();
        assert_eq!(env[std::ffi::OsStr::new("LC_MESSAGES")], Some("C".as_ref()));
        assert_eq!(env[std::ffi::OsStr::new("LANGUAGE")], None);
        assert_eq!(env[std::ffi::OsStr::new("LC_ALL")], None);
        assert_eq!(env[std::ffi::OsStr::new("GIT_OPTIONAL_LOCKS")], Some("0".as_ref()));
    }
}
