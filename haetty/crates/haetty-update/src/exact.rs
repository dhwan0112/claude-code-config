//! The release of one exact version and commit (stage R5, `haetty remote install`): the same signed `manifest.json`
//! and the same keys as the update's `flow::check`, but the manifest must be this build's own version and commit
//! (not a newer one), and the asset is the one of a named target (the remote's, not this machine's).

use std::path::Path;

use crate::flow::{self, Fetch, Origin};
use crate::manifest::{Asset, Manifest};
use crate::version::Version;

/// A release that is exactly the wanted one.
#[derive(Clone, Debug, PartialEq)]
pub struct Exact {
    pub manifest: Manifest,
    pub asset: Asset,
    /// Where the assets are.
    pub base: String,
}

/// GitHub's release list entry of one version's tag.
pub fn github_tag_api(version: &Version) -> String {
    flow::GITHUB_API.replace("/releases/latest", &format!("/releases/tags/haetty-v{version}"))
}

/// `manifest` is `version` at `commit` (the manifest's 40 hex digits start with the build's short commit) and has an
/// asset for `target`.
pub fn accept(
    manifest: Manifest,
    base: String,
    version: &Version,
    commit: &str,
    target: &str,
) -> Result<Exact, String> {
    if manifest.version != *version {
        return Err(format!("the release is {}, this haetty is {version}", manifest.version));
    }
    if commit.len() < 7 || !manifest.commit.starts_with(commit) {
        let short: String = manifest.commit.chars().take(12).collect();
        return Err(format!("the release {version} is commit {short}, this haetty is commit {commit}"));
    }
    let asset = manifest
        .assets
        .iter()
        .find(|a| a.target == target)
        .cloned()
        .ok_or_else(|| format!("the release {version} has no asset for {target}"))?;
    Ok(Exact { manifest, asset, base })
}

/// The signed release of exactly `version` and `commit` from `origin`, its signature checked against `keys`.
pub fn fetch(
    f: &dyn Fetch,
    origin: &Origin,
    version: &Version,
    commit: &str,
    target: &str,
    keys: &[String],
) -> Result<Exact, String> {
    let (mtext, sig, base) = flow::fetch_signed(f, origin, &github_tag_api(version))?;
    let sig = String::from_utf8(sig).map_err(|_| "signature unreadable".to_string())?;
    crate::sign::verify(&mtext, &sig, keys)?;
    let text = String::from_utf8(mtext).map_err(|_| "manifest is not UTF-8".to_string())?;
    accept(Manifest::parse(&text)?, base, version, commit, target)
}

/// The asset downloaded into `dir`, checked against the manifest's size and sha256, the named files taken out.
pub fn download(
    f: &dyn Fetch,
    e: &Exact,
    dir: &Path,
    progress: &mut dyn FnMut(u64, u64),
) -> Result<Vec<(String, Vec<u8>)>, String> {
    flow::download_asset(f, &e.base, &e.asset, dir, progress)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testkey;
    use std::collections::HashMap;

    struct Files(HashMap<String, Vec<u8>>);

    impl Fetch for Files {
        fn get(&self, url: &str, _max: usize) -> Result<Vec<u8>, String> {
            self.0.get(url).cloned().ok_or_else(|| format!("{url}: 404"))
        }
        fn get_to(&self, _: &str, _: u64, _: &mut std::fs::File, _: &mut dyn FnMut(u64, u64)) -> Result<(), String> {
            Err("not used".into())
        }
    }

    const COMMIT: &str = "bbbbbbbbbbbb0000000000000000000000000000";

    fn manifest(version: &str, commit: &str, target: &str) -> String {
        format!(
            r#"{{"format":1,"name":"haetty","version":"{version}","commit":"{commit}","built":"2026-12-12T00:00:00Z","protocol":27,"min_update_from":"0.0.0","assets":[{{"target":"{target}","file":"haetty-{version}-{target}.tar.gz","size":10,"sha256":"{}","files":["haetty"]}}],"notes":"","next_keys":[]}}"#,
            "a".repeat(64)
        )
    }

    fn served(text: &str, sig: Option<String>) -> Files {
        let sig = sig.unwrap_or_else(|| testkey::sign(text.as_bytes()));
        Files(HashMap::from([
            ("https://x/r/manifest.json".to_string(), text.as_bytes().to_vec()),
            ("https://x/r/manifest.json.minisig".to_string(), sig.into_bytes()),
        ]))
    }

    fn run(f: &Files, version: &str, commit: &str) -> Result<Exact, String> {
        let keys = crate::sign::trusted();
        fetch(f, &Origin::Url("https://x/r".into()), &Version::parse(version).unwrap(), commit, "x86_64-linux", &keys)
    }

    #[test]
    fn the_exact_version_and_commit_is_accepted() {
        let f = served(&manifest("0.90.1", COMMIT, "x86_64-linux"), None);
        let e = run(&f, "0.90.1", "bbbbbbbbbbbb").unwrap();
        assert_eq!(e.asset.file, "haetty-0.90.1-x86_64-linux.tar.gz");
        assert_eq!(e.base, "https://x/r/");
    }

    #[test]
    fn another_version_is_refused_newer_or_older() {
        let f = served(&manifest("0.90.2", COMMIT, "x86_64-linux"), None);
        let e = run(&f, "0.90.1", "bbbbbbbbbbbb").unwrap_err();
        assert!(e.contains("the release is 0.90.2, this haetty is 0.90.1"), "{e}");
        let f = served(&manifest("0.90.0", COMMIT, "x86_64-linux"), None);
        assert!(run(&f, "0.90.1", "bbbbbbbbbbbb").is_err());
    }

    #[test]
    fn another_commit_is_refused() {
        let f = served(&manifest("0.90.1", COMMIT, "x86_64-linux"), None);
        let e = run(&f, "0.90.1", "cccccccccccc").unwrap_err();
        assert!(e.contains("is commit bbbbbbbbbbbb, this haetty is commit cccccccccccc"), "{e}");
        assert!(run(&f, "0.90.1", "unknown").is_err(), "a build that does not know its commit cannot match");
        assert!(run(&f, "0.90.1", "").is_err());
    }

    #[test]
    fn a_bad_signature_is_refused() {
        let text = manifest("0.90.1", COMMIT, "x86_64-linux");
        let foreign = testkey::sign_with(&testkey::OTHER_SEED, true, text.as_bytes(), "x");
        assert!(run(&served(&text, Some(foreign)), "0.90.1", "bbbbbbbbbbbb").is_err(), "another key");
        let other = manifest("0.90.1", COMMIT, "x86_64-windows");
        let sig = testkey::sign(other.as_bytes());
        assert!(run(&served(&text, Some(sig)), "0.90.1", "bbbbbbbbbbbb").is_err(), "a signature of other bytes");
        assert!(run(&served(&text, Some(String::new())), "0.90.1", "bbbbbbbbbbbb").is_err(), "no signature");
    }

    #[test]
    fn a_release_without_the_linux_asset_is_refused() {
        let f = served(&manifest("0.90.1", COMMIT, "x86_64-windows"), None);
        let e = run(&f, "0.90.1", "bbbbbbbbbbbb").unwrap_err();
        assert!(e.contains("no asset for x86_64-linux"), "{e}");
    }

    #[test]
    fn github_asks_for_the_tag_of_the_version() {
        let u = github_tag_api(&Version::parse("0.8.0").unwrap());
        assert!(u.ends_with("/releases/tags/haetty-v0.8.0"), "{u}");
    }
}
