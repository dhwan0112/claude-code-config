use std::path::{Path, PathBuf};

const VERBATIM: &str = r"\\?\";
const VERBATIM_UNC: &str = r"\\?\UNC\";

pub fn without_verbatim(p: &str) -> String {
    if p.get(..VERBATIM_UNC.len()).is_some_and(|head| head.eq_ignore_ascii_case(VERBATIM_UNC)) {
        return format!(r"\\{}", &p[VERBATIM_UNC.len()..]);
    }
    match p.strip_prefix(VERBATIM) {
        Some(rest) if rest.as_bytes().get(1) == Some(&b':') => rest.to_string(),
        _ => p.to_string(),
    }
}

pub fn plain_path(p: &Path) -> PathBuf {
    p.to_str().map_or_else(|| p.to_path_buf(), |s| PathBuf::from(without_verbatim(s)))
}

pub fn windows_spelling(p: &str) -> String {
    haetty_proto::paths::windows_folder_key(&without_verbatim(&p.replace('/', "\\")))
}

pub fn same_folder_with_or_without_prefix(a: &Path, b: &str) -> bool {
    if cfg!(windows) {
        windows_spelling(&a.to_string_lossy()) == windows_spelling(b)
    } else {
        a.as_os_str() == b
    }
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

    #[test]
    fn one_windows_folder_in_its_spellings() {
        let one = windows_spelling(r"C:\Users\u\새 폴더\Proj");
        assert_eq!(one, r"c:\users\u\새 폴더\proj");
        for other in [
            r"c:\Users\u\새 폴더\Proj",
            "C:/Users/u/새 폴더/Proj",
            r"C:\Users\u\새 폴더\Proj\",
            "c:/users/u/새 폴더/proj/",
            r"\\?\C:\Users\u\새 폴더\Proj",
            "//?/C:/Users/u/새 폴더/Proj",
        ] {
            assert_eq!(windows_spelling(other), one, "{other}");
        }
        let share = windows_spelling(r"\\Host\Share\proj");
        assert_eq!(share, r"\\host\share\proj");
        for other in ["//host/share/proj/", r"\\?\UNC\Host\Share\proj", r"\\HOST\SHARE\PROJ\"] {
            assert_eq!(windows_spelling(other), share, "{other}");
        }
        for different in
            [r"C:\Users\u\새 폴더", r"D:\Users\u\새 폴더\Proj", r"C:\Users\u\새폴더\Proj", r"\\host\share\proj"]
        {
            assert_ne!(windows_spelling(different), one, "{different}");
        }
        let exact = same_folder_with_or_without_prefix(Path::new("/w/p"), "/w/p");
        assert!(exact && same_folder_with_or_without_prefix(Path::new("/w/P/"), "/w/p") == cfg!(windows));
    }
}
