use minisign_verify::{PublicKey, Signature};

const RELEASE_KEYS: &str = include_str!("../../../assets/update/haetty.pub");

#[cfg(feature = "test-support")]
pub const TEST_KEY: &str = include_str!("../tests/TEST-ONLY-minisign.pub");

pub fn keys_in(text: &str) -> Vec<String> {
    text.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with("untrusted comment:") && !l.starts_with('#'))
        .map(str::to_string)
        .collect()
}

pub fn trusted() -> Vec<String> {
    #[allow(unused_mut)]
    let mut k = keys_in(RELEASE_KEYS);
    #[cfg(feature = "test-support")]
    k.extend(keys_in(TEST_KEY));
    k
}

pub fn have_release_key() -> bool {
    !trusted().is_empty()
}

pub fn verify(data: &[u8], sig_text: &str, keys: &[String]) -> Result<(), String> {
    if keys.is_empty() {
        return Err("no release key is built in: updates cannot be installed by this build".into());
    }
    if sig_text.len() > 4096 {
        return Err("signature file too large".into());
    }
    let sig = Signature::decode(sig_text).map_err(|e| format!("signature unreadable: {e}"))?;
    let mut last = String::from("no key");
    for k in keys {
        let pk = match PublicKey::from_base64(k) {
            Ok(pk) => pk,
            Err(e) => {
                last = format!("a built-in key is unreadable: {e}");
                continue;
            }
        };
        match pk.verify(data, &sig, false) {
            Ok(()) => return Ok(()),
            Err(e) => last = e.to_string(),
        }
    }
    Err(format!("signature does not match a release key ({last})"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_are_read_and_the_release_key_is_a_minisign_key() {
        assert_eq!(keys_in("untrusted comment: x\nRWQabc\n\n# note\nRWQdef\n"), ["RWQabc", "RWQdef"]);
        let release = keys_in(RELEASE_KEYS);
        assert!(!release.is_empty(), "assets/update/haetty.pub holds no key");
        for k in &release {
            assert!(PublicKey::from_base64(k).is_ok(), "an unreadable key in assets/update/haetty.pub: {k}");
        }
        assert!(have_release_key());
        assert!(verify(b"x", "y", &[]).unwrap_err().contains("no release key"));
    }
}
