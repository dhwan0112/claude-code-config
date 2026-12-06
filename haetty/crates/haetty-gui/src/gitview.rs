pub use haetty_cc::gitview::*;

#[cfg(test)]
pub(crate) mod tests {
    use std::path::{Path, PathBuf};
    use std::process::{Command, Stdio};
    use std::time::Instant;

    use super::*;

    /// A repository in a fresh test folder (`git` with no user or system
    /// config); `None` when git is not installed.
    pub fn repo(name: &str) -> Option<PathBuf> {
        let base = haetty_testkit::run_dir(name).join("repo");
        std::fs::create_dir_all(&base).ok()?;
        let ok = sh(&base, &["init", "-q", "-b", "main"]);
        ok.then_some(base)
    }

    pub fn sh(dir: &Path, args: &[&str]) -> bool {
        Command::new("git")
            .arg("-C")
            .arg(dir)
            .args(["-c", "user.name=t", "-c", "user.email=t@example.invalid", "-c", "commit.gpgsign=false"])
            .args(args)
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_CONFIG_GLOBAL", if cfg!(windows) { "NUL" } else { "/dev/null" })
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .is_ok_and(|s| s.success())
    }

    fn write(p: &Path, s: &str) {
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, s).unwrap();
    }

    /// Timing of the tree view on a large change (run by hand:
    /// `cargo test -p haetty-gui --bin haetty gitview -- --ignored --nocapture`).
    #[test]
    #[ignore]
    fn measure_tree_view() {
        let Some(r) = repo("gv-measure") else { return };
        let body: String = (0..400).map(|i| format!("line {i} of a source file\n")).collect();
        for i in 0..1500 {
            write(&r.join(format!("src/m{}/f{i}.rs", i % 30)), &body);
        }
        assert!(sh(&r, &["add", "."]) && sh(&r, &["commit", "-qm", "base"]));
        for i in 0..1200 {
            write(&r.join(format!("src/m{}/f{i}.rs", i % 30)), &body.replace("line 7 ", "LINE 7 "));
        }
        for i in 0..300 {
            write(&r.join(format!("new/n{i}.txt")), &body);
        }
        for files in [300, 1500] {
            let l = Limits { files, ..Limits::default() };
            let t = tree(r.to_str().unwrap(), &l).unwrap();
            let shown = t.files.iter().filter(|f| f.before.is_some()).count();
            let v0 = Instant::now();
            let v = crate::diffview::DiffView::git(crate::diffview::Mode::Tree, Ok(t));
            println!(
                "tree view, limit {files}: {} changed, {shown} read, collect {:?}, diff {:?}, {} rows",
                1500,
                v.collect_time(),
                v0.elapsed(),
                v.row_count(80)
            );
        }
    }
}
