pub const LOG_COUNT: usize = 200;

pub const LOG_FORMAT: &str = "--format=%H%x1f%h%x1f%P%x1f%as%x1f%an%x1f%D%x1f%s%x1e";

pub const STATUS: [&str; 7] = [
    "status",
    "--porcelain=v2",
    "--branch",
    "-z",
    "--no-renames",
    "--untracked-files=normal",
    "--ignore-submodules=all",
];

pub const CHANGES: [&str; 6] =
    ["status", "--porcelain=v2", "-z", "--untracked-files=all", "--no-renames", "--ignore-submodules=all"];

pub const BRANCHES: [&str; 3] = [
    "for-each-ref",
    "--format=%(HEAD)%1f%(refname:short)%1f%(upstream:short)%1f%(upstream:track,nobracket)",
    "refs/heads",
];

pub const WORKTREES: [&str; 3] = ["worktree", "list", "--porcelain"];

pub fn log(count: &str) -> [&str; 6] {
    ["log", "-n", count, "--no-show-signature", "--no-color", LOG_FORMAT]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_lists_are_the_ones_the_git_screen_has_always_run() {
        assert_eq!(LOG_COUNT, 200);
        assert_eq!(
            log("200"),
            [
                "log",
                "-n",
                "200",
                "--no-show-signature",
                "--no-color",
                "--format=%H%x1f%h%x1f%P%x1f%as%x1f%an%x1f%D%x1f%s%x1e"
            ]
        );
        assert_eq!(STATUS[..3], ["status", "--porcelain=v2", "--branch"]);
        assert_eq!(STATUS[6], "--ignore-submodules=all");
        assert_eq!(CHANGES[..3], ["status", "--porcelain=v2", "-z"]);
        assert_eq!(CHANGES[3], "--untracked-files=all");
        assert_eq!(BRANCHES[2], "refs/heads");
        assert_eq!(WORKTREES, ["worktree", "list", "--porcelain"]);
    }

    #[test]
    fn no_list_reaches_a_network_or_writes() {
        let lists: [&[&str]; 4] = [&STATUS, &CHANGES, &BRANCHES, &WORKTREES];
        let log = log("1");
        for l in lists.into_iter().chain([&log[..]]) {
            assert!(["status", "log", "for-each-ref", "worktree"].contains(&l[0]), "{l:?}");
            for bad in ["fetch", "pull", "push", "clone", "remote", "--upload-pack", "--exec", "-c"] {
                assert!(!l.contains(&bad), "{l:?}");
            }
        }
    }
}
