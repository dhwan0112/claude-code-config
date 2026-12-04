//! Windows spells one path in several ways (stage PW4). Text only: nothing here asks the file system, so every
//! function gives the same answer on Linux and can be tested there.

use std::path::{Path, PathBuf};

const VERBATIM: &str = r"\\?\";
const VERBATIM_UNC: &str = r"\\?\UNC\";

/// `p` without the prefix Windows' own functions put before an absolute path, which a program started by such a
/// path also sees as its own (`\\?\C:\a` → `C:\a`, `\\?\UNC\host\share\a` → `\\host\share\a`). cmd cannot start a
/// `\\?\` path and a person does not type one. Any other text as it is.
pub fn without_verbatim(p: &str) -> String {
    if p.get(..VERBATIM_UNC.len()).is_some_and(|head| head.eq_ignore_ascii_case(VERBATIM_UNC)) {
        return format!(r"\\{}", &p[VERBATIM_UNC.len()..]);
    }
    match p.strip_prefix(VERBATIM) {
        Some(rest) if rest.as_bytes().get(1) == Some(&b':') => rest.to_string(),
        _ => p.to_string(),
    }
}

/// [`without_verbatim`] for a path; one that is not Unicode stays as it is.
pub fn plain_path(p: &Path) -> PathBuf {
    p.to_str().map_or_else(|| p.to_path_buf(), |s| PathBuf::from(without_verbatim(s)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_verbatim_prefix_goes_and_nothing_else() {
        assert_eq!(without_verbatim(r"\\?\C:\새 폴더 a\haetty.exe"), r"C:\새 폴더 a\haetty.exe");
        assert_eq!(without_verbatim(r"\\?\UNC\host\share\proj"), r"\\host\share\proj");
        assert_eq!(without_verbatim(r"\\?\unc\host\share"), r"\\host\share");
        for same in [r"C:\Users\u", r"\\host\share\proj", r"\\?\Volume{0a1b}\x", r"\\.\pipe\haetty", "/home/u/proj", ""]
        {
            assert_eq!(without_verbatim(same), same);
        }
        assert_eq!(plain_path(Path::new(r"\\?\D:\tools\haetty.exe")), PathBuf::from(r"D:\tools\haetty.exe"));
    }
}
