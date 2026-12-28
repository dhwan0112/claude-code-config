use std::path::{Path, PathBuf};

use crate::config::{Config, Setting};

fn eol_of(text: &str) -> &'static str {
    match text.find('\n') {
        Some(i) if i > 0 && text.as_bytes()[i - 1] == b'\r' => "\r\n",
        _ => "\n",
    }
}

fn key_of(line: &str) -> Option<&str> {
    let t = line.trim();
    if t.is_empty() || t.starts_with('#') {
        return None;
    }
    t.split_once('=').map(|(k, _)| k.trim())
}

fn split_lines(text: &str) -> Vec<(&str, &str)> {
    let mut out = vec![];
    let mut rest = text;
    while !rest.is_empty() {
        match rest.find('\n') {
            Some(i) => {
                let (line, end) = if i > 0 && rest.as_bytes()[i - 1] == b'\r' {
                    (&rest[..i - 1], "\r\n")
                } else {
                    (&rest[..i], "\n")
                };
                out.push((line, end));
                rest = &rest[i + 1..];
            }
            None => {
                out.push((rest, ""));
                rest = "";
            }
        }
    }
    out
}

fn quoted(value: &str) -> String {
    if value != value.trim() || (value.starts_with('"') && value.ends_with('"') && value.len() >= 2) {
        format!("\"{value}\"")
    } else {
        value.to_string()
    }
}

pub fn edit_text(text: &str, key: &str, value: Option<&str>) -> String {
    let eol = eol_of(text);
    let lines = split_lines(text);
    let last = lines.iter().rposition(|(l, _)| key_of(l) == Some(key));
    let mut out = String::with_capacity(text.len() + 64);
    let new_line = |v: &str| format!("{key} = {}", quoted(v));
    for (i, (line, end)) in lines.iter().enumerate() {
        match value {
            None if key_of(line) == Some(key) => continue,
            Some(v) if Some(i) == last => {
                out.push_str(&new_line(v));
                out.push_str(end);
            }
            _ => {
                out.push_str(line);
                out.push_str(end);
            }
        }
    }
    if let (Some(v), None) = (value, last) {
        if !out.is_empty() && !out.ends_with('\n') {
            out.push_str(eol);
        }
        out.push_str(&new_line(v));
        out.push_str(eol);
    }
    out
}

pub fn read_value(text: &str, key: &str) -> Option<String> {
    let mut c = Config::default();
    c.apply_file(text, &mut crate::keymap::Keymap::default());
    c.value(key)
}

pub fn set_in_text(text: &str, key: &str, value: Option<&str>) -> String {
    let s = Setting::find(key);
    let want = value.map(str::to_string).unwrap_or_else(|| Config::default().value(key).unwrap_or_default());
    let mut out = edit_text(text, key, value);
    if read_value(&out, key).as_deref() != Some(want.as_str()) && !want.is_empty() {
        let fixed = edit_text(&out, key, None);
        let eol = eol_of(text);
        out = fixed;
        if !out.is_empty() && !out.ends_with('\n') {
            out.push_str(eol);
        }
        out.push_str(&format!("{key} = {}{eol}", quoted(&want)));
    }
    debug_assert!(s.is_some(), "{key}: not a setting");
    out
}

pub struct ConfigFile {
    pub path: PathBuf,
    seen: Option<(std::time::SystemTime, u64)>,
    backed_up: bool,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Written {
    pub changed_outside: bool,
    pub backup: Option<PathBuf>,
}

fn stamp(p: &Path) -> Option<(std::time::SystemTime, u64)> {
    let m = std::fs::metadata(p).ok()?;
    Some((m.modified().ok()?, m.len()))
}

impl ConfigFile {
    pub fn new(path: PathBuf) -> ConfigFile {
        let seen = stamp(&path);
        ConfigFile { path, seen, backed_up: false }
    }

    pub fn changed(&self) -> bool {
        stamp(&self.path) != self.seen
    }

    pub fn write(&mut self, key: &str, value: Option<&str>) -> Result<Written, String> {
        let changed_outside = self.changed();
        let target = match std::fs::symlink_metadata(&self.path) {
            Ok(m) if m.file_type().is_symlink() => {
                std::fs::canonicalize(&self.path).map_err(|e| format!("the config file's link: {e}"))?
            }
            _ => self.path.clone(),
        };
        let meta = std::fs::metadata(&target).ok();
        if meta.as_ref().is_some_and(|m| m.permissions().readonly()) {
            return Err(format!("{} is read-only: not changed", target.display()));
        }
        let old = match std::fs::read(&target) {
            Ok(b) => String::from_utf8(b).map_err(|_| "the config file is not UTF-8: not changed".to_string())?,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
            Err(e) => return Err(format!("reading the config file: {e}")),
        };
        let new = set_in_text(&old, key, value);
        if new == old {
            self.seen = stamp(&self.path);
            return Ok(Written { changed_outside, backup: None });
        }
        let dir = target.parent().map(Path::to_path_buf).unwrap_or_else(|| PathBuf::from("."));
        std::fs::create_dir_all(&dir).map_err(|e| format!("making {}: {e}", dir.display()))?;
        let mut backup = None;
        if !self.backed_up && meta.is_some() {
            backup = Some(make_backup(&target)?);
            self.backed_up = true;
        }
        let name = target.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "config".into());
        let tmp = dir.join(format!(".{name}.tmp-{}", std::process::id()));
        let res = (|| -> std::io::Result<()> {
            use std::io::Write;
            let mut f = std::fs::File::create(&tmp)?;
            f.write_all(new.as_bytes())?;
            if let Some(m) = &meta {
                f.set_permissions(m.permissions())?;
            }
            f.sync_all()?;
            drop(f);
            std::fs::rename(&tmp, &target)
        })();
        if let Err(e) = res {
            let _ = std::fs::remove_file(&tmp);
            return Err(format!("writing {}: {e}", target.display()));
        }
        self.seen = stamp(&self.path);
        Ok(Written { changed_outside, backup })
    }
}

fn make_backup(target: &Path) -> Result<PathBuf, String> {
    let name = target.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "config".into());
    let dir = target.parent().unwrap_or(Path::new("."));
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64);
    let date = crate::cli::rfc3339(now).chars().take(10).collect::<String>();
    let mut cands = vec![dir.join(format!("{name}.bak")), dir.join(format!("{name}.bak.{date}"))];
    cands.extend((2..100).map(|n| dir.join(format!("{name}.bak.{date}-{n}"))));
    let to = cands.into_iter().find(|p| std::fs::symlink_metadata(p).is_err()).ok_or("too many backups")?;
    std::fs::copy(target, &to).map_err(|e| format!("backup {}: {e}", to.display()))?;
    Ok(to)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn edits_change_only_the_line_of_the_key() {
        let cases: &[(&str, &str, Option<&str>, &str)] = &[
            ("# mine\n\nfont-size = 11\nbogus = 1\n", "font-size", Some("13"), "# mine\n\nfont-size = 13\nbogus = 1\n"),
            ("theme = x\r\n# c\r\n", "font-size", Some("13"), "theme = x\r\n# c\r\nfont-size = 13\r\n"),
            ("a = 1\r\nfont-size = 9\r\n", "font-size", Some("12"), "a = 1\r\nfont-size = 12\r\n"),
            ("a = 1\r\nb = 2\nfont-size = 9\r\n", "font-size", Some("12"), "a = 1\r\nb = 2\nfont-size = 12\r\n"),
            (
                "font-size = 9\nx = 1\nfont-size = 10\n",
                "font-size",
                Some("12"),
                "font-size = 9\nx = 1\nfont-size = 12\n",
            ),
            ("theme = x", "font-size", Some("12"), "theme = x\nfont-size = 12\n"),
            ("", "font-size", Some("12"), "font-size = 12\n"),
            ("#font-size = 30\nfont-size = 9\nx = 1\n  font-size=10\n", "font-size", None, "#font-size = 30\nx = 1\n"),
            ("  theme   =  old  \n", "theme", Some("haetty classic"), "theme = haetty classic\n"),
            ("", "font-family", Some(" Odd "), "font-family = \" Odd \"\n"),
        ];
        for (file, key, value, want) in cases {
            assert_eq!(&edit_text(file, key, *value), want, "{file:?} {key} {value:?}");
            let back = read_value(want, key).unwrap();
            let shown = value.map(str::to_string).unwrap_or_else(|| Config::default().value(key).unwrap());
            assert_eq!(back, shown.trim(), "{file:?} {key}");
        }
    }

    #[test]
    fn a_shorthand_line_that_decides_the_value_gets_a_line_after_it() {
        let t = "window-padding-x = 4\nwindow-padding = 9\n";
        let out = set_in_text(t, "window-padding-x", Some("12"));
        assert_eq!(
            out,
            "window-padding-x = 12\nwindow-padding = 9\nwindow-padding-x = 12\n"
                .replace("window-padding-x = 12\nwindow-padding", "window-padding-x = 4\nwindow-padding")
                .as_str()
                .replace(
                    "window-padding-x = 4\nwindow-padding = 9\nwindow-padding-x = 12\n",
                    "window-padding = 9\nwindow-padding-x = 12\n"
                )
        );
        assert_eq!(read_value(&out, "window-padding-x").as_deref(), Some("12"));
        assert_eq!(read_value(&out, "window-padding-y").as_deref(), Some("9"), "y untouched");
        let out = set_in_text("window-padding = 9\nwindow-padding-x = 3\n", "window-padding-x", None);
        assert_eq!(out, "window-padding = 9\nwindow-padding-x = 10\n");
        assert_eq!(read_value(&out, "window-padding-x").as_deref(), Some("10"));
    }

    #[test]
    fn untouched_lines_stay_byte_for_byte() {
        let pieces = [
            "# comment",
            "",
            "   ",
            "theme = haetty classic",
            "font-size = 9",
            "font-size=10",
            "unknown-key = 7",
            "not a setting line",
            "background = #102030",
            "  # font-size = 99",
            "window-padding = 4",
            "keybind = ctrl+shift+n=new_tab",
            "palette = 1=#ff0000",
        ];
        let ends = ["\n", "\r\n"];
        let mut seed: u64 = 0x9e37_79b9_7f4a_7c15;
        let mut next = |n: usize| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            (seed % n as u64) as usize
        };
        for round in 0..400 {
            let mut text = String::new();
            for _ in 0..next(9) {
                text.push_str(pieces[next(pieces.len())]);
                text.push_str(ends[next(2)]);
            }
            if next(4) == 0 {
                text.push_str(pieces[next(pieces.len())]);
            }
            let (key, value) = [
                ("font-size", Some("14")),
                ("font-size", None),
                ("theme", Some("IBM 5153 CGA (Black)")),
                ("background", Some("#000000")),
                ("settings-button", Some("never")),
            ][next(5)];
            let out = edit_text(&text, key, value);
            let keep = |t: &str| -> Vec<String> {
                split_lines(t)
                    .into_iter()
                    .filter(|(l, _)| key_of(l) != Some(key))
                    .map(|(l, e)| format!("{l}{e}"))
                    .collect()
            };
            let (a, mut b) = (keep(&text), keep(&out));
            if let (Some(x), Some(y)) = (a.last(), b.last_mut()) {
                if !x.ends_with('\n') && y.starts_with(x.as_str()) {
                    *y = x.clone();
                }
            }
            assert_eq!(a, b, "round {round}: {text:?} {key} {value:?} -> {out:?}");
            let want = value.map(str::to_string).unwrap_or_else(|| Config::default().value(key).unwrap());
            assert_eq!(read_value(&out, key), Some(want), "round {round}: {out:?}");
        }
    }

    #[test]
    fn writes_go_through_a_temporary_file_keep_links_and_back_up_once() {
        let dir = haetty_testkit::run_dir("config-edit");
        let path = dir.join("config");
        let mut f = ConfigFile::new(path.clone());
        let w = f.write("font-size", Some("13")).unwrap();
        assert_eq!(w, Written { changed_outside: false, backup: None });
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "font-size = 13\n");
        std::fs::write(&path, "# mine\r\nfont-size = 13\r\n").unwrap();
        let mut f = ConfigFile::new(path.clone());
        let w = f.write("theme", Some("haetty classic")).unwrap();
        assert_eq!(w.backup.as_deref(), Some(dir.join("config.bak").as_path()));
        assert_eq!(std::fs::read_to_string(dir.join("config.bak")).unwrap(), "# mine\r\nfont-size = 13\r\n");
        assert_eq!(f.write("theme", Some("x")).unwrap().backup, None, "once per run");
        let mut g = ConfigFile::new(path.clone());
        let b = g.write("theme", Some("y")).unwrap().backup.unwrap();
        assert!(b.file_name().unwrap().to_string_lossy().starts_with("config.bak.20"), "{}", b.display());
        assert_eq!(std::fs::read_to_string(dir.join("config.bak")).unwrap(), "# mine\r\nfont-size = 13\r\n");
        std::thread::sleep(std::time::Duration::from_millis(20));
        std::fs::write(&path, "# mine\r\nfont-size = 13\r\ntheme = y\r\nnotifications = false\r\n").unwrap();
        let w = g.write("font-size", Some("15")).unwrap();
        assert!(w.changed_outside);
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            "# mine\r\nfont-size = 15\r\ntheme = y\r\nnotifications = false\r\n"
        );
        let left: Vec<_> = std::fs::read_dir(&dir)
            .unwrap()
            .filter_map(|e| e.ok())
            .filter(|e| e.file_name().to_string_lossy().contains(".tmp-"))
            .collect();
        assert!(left.is_empty());
        let before = std::fs::metadata(&path).unwrap().permissions();
        let mut read_only = before.clone();
        read_only.set_readonly(true);
        std::fs::set_permissions(&path, read_only).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        let e = g.write("font-size", Some("16")).unwrap_err();
        assert!(e.contains("read-only"), "{e}");
        assert_eq!(std::fs::read_to_string(&path).unwrap(), text);
        std::fs::set_permissions(&path, before).unwrap();
        g.write("font-size", Some("16")).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let real = dir.join("real-config");
            std::fs::write(&real, "font-size = 9\n").unwrap();
            let link = dir.join("linked");
            std::os::unix::fs::symlink(&real, &link).unwrap();
            ConfigFile::new(link.clone()).write("font-size", Some("10")).unwrap();
            assert!(std::fs::symlink_metadata(&link).unwrap().file_type().is_symlink());
            assert_eq!(std::fs::read_to_string(&real).unwrap(), "font-size = 10\n");
            std::fs::set_permissions(&real, std::fs::Permissions::from_mode(0o444)).unwrap();
            let e = ConfigFile::new(link.clone()).write("font-size", Some("11")).unwrap_err();
            assert!(e.contains("read-only"), "{e}");
            assert_eq!(std::fs::read_to_string(&real).unwrap(), "font-size = 10\n");
            std::fs::set_permissions(&real, std::fs::Permissions::from_mode(0o644)).unwrap();
        }
        haetty_testkit::remove_dir_all(&dir);
    }
}
