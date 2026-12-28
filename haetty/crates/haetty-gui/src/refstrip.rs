use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use super::*;
use crate::gitstrip::{self, Target};
use crate::ui::StripDraw;

const ROWS: u16 = 14;
const SIDEBAR: u16 = 42;
const LINES: [&str; 5] = ["$ cargo test", "   Compiling haetty v0.1.0", "    Finished test profile", "", "$ "];

const THEMES: [(&str, &str, &str); 2] = [
    ("haetty classic", "layout-strip-narrow-haetty-classic", "layout-strip-wide-haetty-classic"),
    ("IBM 5153 CGA (Black)", "layout-strip-narrow-ibm-5153-cga-black", "layout-strip-wide-ibm-5153-cga-black"),
];

fn git(dir: &Path, step: u32, args: &[&str]) -> bool {
    let date = format!("2026-12-01T10:{step:02}:00+0000");
    Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(["-c", "commit.gpgsign=false", "-c", "init.defaultBranch=main", "-c", "core.abbrev=7"])
        .args(args)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", if cfg!(windows) { "NUL" } else { "/dev/null" })
        .env("GIT_AUTHOR_NAME", "Fixture")
        .env("GIT_AUTHOR_EMAIL", "fixture@example.invalid")
        .env("GIT_COMMITTER_NAME", "Fixture")
        .env("GIT_COMMITTER_EMAIL", "fixture@example.invalid")
        .env("GIT_AUTHOR_DATE", &date)
        .env("GIT_COMMITTER_DATE", &date)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
}

fn fixture() -> Option<PathBuf> {
    static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let dir = haetty_testkit::run_dir(&format!("reftest-strip-{n}")).join("repo");
    std::fs::create_dir_all(&dir).ok()?;
    let mut step = 0u32;
    let mut run = |args: &[&str]| {
        step += 1;
        git(&dir, step, args)
    };
    let commit = |name: &str, text: &str, msg: &str, run: &mut dyn FnMut(&[&str]) -> bool| {
        std::fs::write(dir.join(name), text).is_ok() && run(&["add", "."]) && run(&["commit", "-q", "-m", msg])
    };
    let ok = run(&["init", "-q", "-b", "main"])
        && commit("a.txt", "a\n", "Initial commit", &mut run)
        && commit("b.txt", "b\n", "Add the parser", &mut run)
        && run(&["switch", "-q", "-c", "lexer"])
        && commit("lex.txt", "1\n", "Start the lexer", &mut run)
        && commit("lex.txt", "2\n", "Lexer tests", &mut run)
        && run(&["switch", "-q", "main"])
        && commit("c.txt", "c\n", "Fix the off-by-one", &mut run)
        && run(&["merge", "-q", "--no-ff", "-m", "Merge branch 'lexer'", "lexer"])
        && commit("d.txt", "d\n", "Release 0.1", &mut run)
        && run(&["tag", "v0.1"])
        && run(&["switch", "-q", "-c", "docs"])
        && commit("e.txt", "e\n", "Write the manual", &mut run)
        && run(&["switch", "-q", "main"])
        && commit("f.txt", "f\n", "Bump the version", &mut run);
    ok.then_some(dir)
}

fn build(t: &Theme, repo: &Path, strip: u16, window: u16) -> Snapshot {
    let g = Greys::new(t.foreground, t.background, &t.palette);
    let target = Target { session: "fixture".into(), folder: Some(repo.to_string_lossy().into_owned()), remote: false };
    let content = gitstrip::read(&target);
    let chat = window - strip - SIDEBAR;
    let screen = screen_in(t, chat, ROWS, &LINES, Some((2, 4)));
    Compose {
        cols: window,
        rows: ROWS,
        panel: Some(refpanes::sidebar_panel(t, ROWS)),
        strip: Some(StripDraw {
            cols: strip as usize,
            rows: gitstrip::draw(Some(&content), strip as usize, ROWS as usize, g),
            outline: None,
        }),
        ..compose(&screen, &t.palette)
    }
    .build()
}

pub fn scenes() -> Vec<(&'static str, Snapshot)> {
    let Some(repo) = fixture() else { return vec![] };
    let mut out = vec![];
    let default = theme();
    out.push(("layout-strip-narrow", build(&default, &repo, 12, 140)));
    out.push(("layout-strip-wide", build(&default, &repo, 40, 170)));
    for (theme_name, narrow, wide) in THEMES {
        let th = Theme::builtin(theme_name).expect("built in");
        if th == default {
            continue;
        }
        out.push((narrow, build(&th, &repo, 12, 140)));
        out.push((wide, build(&th, &repo, 40, 170)));
    }
    out
}
