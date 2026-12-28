use std::collections::{HashMap, HashSet, VecDeque};

const NPM_PACKAGE: &str = "@anthropic-ai/claude-code";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Proc {
    pub pid: u32,
    pub ppid: u32,
    pub start: Option<u64>,
    pub image: String,
    pub command: Option<String>,
}

fn slashes(path: &str) -> String {
    let p = path.replace('/', "\\").to_ascii_lowercase();
    p.strip_prefix("\\\\?\\").map(str::to_string).unwrap_or(p)
}

fn dir_of(image: &str) -> String {
    let p = slashes(image);
    p.rsplit_once('\\').map(|(d, _)| d.to_string()).unwrap_or_default()
}

pub fn is_node_image(image: &str) -> bool {
    slashes(image).rsplit('\\').next().is_some_and(|b| b.starts_with("node"))
}

fn words(command: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut quoted = false;
    let mut any = false;
    for c in command.chars() {
        match c {
            '"' => {
                quoted = !quoted;
                any = true;
            }
            c if c.is_whitespace() && !quoted => {
                if any {
                    out.push(std::mem::take(&mut cur));
                    any = false;
                }
            }
            c => {
                cur.push(c);
                any = true;
            }
        }
    }
    if any {
        out.push(cur);
    }
    out
}

fn npm_form(command: &str) -> bool {
    let w = words(command);
    w.iter()
        .skip(1)
        .find(|a| !a.starts_with('-'))
        .is_some_and(|script| script.replace('\\', "/").to_ascii_lowercase().contains(NPM_PACKAGE))
}

pub fn below(links: &[(u32, u32)], roots: &[u32]) -> HashSet<u32> {
    let mut kids: HashMap<u32, Vec<u32>> = HashMap::new();
    for (pid, ppid) in links {
        kids.entry(*ppid).or_default().push(*pid);
    }
    let mut seen: HashSet<u32> = roots.iter().copied().collect();
    let mut queue: VecDeque<u32> = roots.iter().copied().collect();
    while let Some(p) = queue.pop_front() {
        for k in kids.get(&p).into_iter().flatten() {
            if seen.insert(*k) {
                queue.push_back(*k);
            }
        }
    }
    for r in roots {
        seen.remove(r);
    }
    seen
}

pub fn unintegrated_claude(
    procs: &[Proc],
    shell: u32,
    proxy_dir: Option<&str>,
    is_claude: impl Fn(&str) -> bool,
) -> Option<u32> {
    let proxy_dir = proxy_dir.map(slashes).map(|d| d.trim_end_matches('\\').to_string()).filter(|d| !d.is_empty());
    let mut kids: HashMap<u32, Vec<&Proc>> = HashMap::new();
    for p in procs {
        kids.entry(p.ppid).or_default().push(p);
    }
    for v in kids.values_mut() {
        v.sort_by_key(|p| p.pid);
    }
    let shell_start = procs.iter().find(|p| p.pid == shell).and_then(|p| p.start);
    let mut seen: HashSet<u32> = HashSet::from([shell]);
    let mut queue: VecDeque<(u32, Option<u64>)> = VecDeque::from([(shell, shell_start)]);
    while let Some((parent, parent_start)) = queue.pop_front() {
        for child in kids.get(&parent).into_iter().flatten() {
            if matches!((parent_start, child.start), (Some(p), Some(c)) if c < p) || !seen.insert(child.pid) {
                continue;
            }
            if proxy_dir.as_deref().is_some_and(|d| dir_of(&child.image) == d) {
                continue;
            }
            let npm = is_node_image(&child.image) && child.command.as_deref().is_some_and(npm_form);
            if is_claude(&child.image) || npm {
                return Some(child.pid);
            }
            queue.push_back((child.pid, child.start));
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    const PROXY: &str = r"C:\Users\u\AppData\Local\haetty\run\bin";
    const SHELL: u32 = 100;

    fn p(pid: u32, ppid: u32, start: u64, image: &str) -> Proc {
        Proc { pid, ppid, start: Some(start), image: image.into(), command: None }
    }

    fn node(pid: u32, ppid: u32, start: u64, command: &str) -> Proc {
        Proc { command: Some(command.into()), ..p(pid, ppid, start, r"C:\Program Files\nodejs\node.exe") }
    }

    fn shell() -> Proc {
        p(SHELL, 1, 10, r"C:\Windows\System32\cmd.exe")
    }

    fn found(procs: &[Proc]) -> Option<u32> {
        unintegrated_claude(procs, SHELL, Some(PROXY), haetty_cc::settings::is_claude)
    }

    const REAL: &str = r"C:\Users\u\.local\bin\claude.exe";
    const PROXY_EXE: &str = r"C:\Users\u\AppData\Local\haetty\run\bin\claude.exe";
    const NPM_CMD: &str = r#""C:\Program Files\nodejs\node.exe" "C:\Users\u\AppData\Roaming\npm\node_modules\@anthropic-ai\claude-code\cli.js" --resume x"#;

    #[test]
    fn a_direct_child_and_a_grandchild_are_found() {
        assert_eq!(found(&[shell(), p(200, SHELL, 20, REAL)]), Some(200));
        let procs = [shell(), p(200, SHELL, 20, r"C:\Windows\System32\cmd.exe"), p(300, 200, 30, REAL)];
        assert_eq!(found(&procs), Some(300));
    }

    #[test]
    fn the_npm_form_is_a_node_with_the_package_script() {
        let procs = [shell(), node(200, SHELL, 20, NPM_CMD)];
        assert_eq!(found(&procs), Some(200));
        let install = node(200, SHELL, 20, r#"node.exe npm-cli.js install -g @anthropic-ai/claude-code"#);
        assert_eq!(found(&[shell(), install]), None, "the package named as an argument is not the script");
        assert_eq!(found(&[shell(), node(200, SHELL, 20, r#"node.exe server.js"#)]), None);
        let flag = node(200, SHELL, 20, r#"node.exe --no-warnings "C:\x\@anthropic-ai\claude-code\cli.js""#);
        assert_eq!(found(&[shell(), flag]), Some(200));
        let unread = Proc { command: None, ..node(200, SHELL, 20, "") };
        assert_eq!(found(&[shell(), unread]), None, "a node whose command line could not be read");
    }

    #[test]
    fn haettys_own_proxy_does_not_count() {
        assert_eq!(found(&[shell(), p(200, SHELL, 20, PROXY_EXE)]), None);
        let upper = PROXY_EXE.to_ascii_uppercase().replace('\\', "/");
        assert_eq!(found(&[shell(), p(200, SHELL, 20, &upper)]), None, "spelling does not matter");
    }

    #[test]
    fn the_real_claude_below_the_proxy_does_not_count() {
        let procs = [shell(), p(200, SHELL, 20, PROXY_EXE), p(300, 200, 30, REAL)];
        assert_eq!(found(&procs), None);
        let deeper = [shell(), p(200, SHELL, 20, PROXY_EXE), p(300, 200, 30, REAL), p(400, 300, 40, REAL)];
        assert_eq!(found(&deeper), None, "a claude started by the proxied claude");
        let npm = [shell(), p(200, SHELL, 20, PROXY_EXE), node(300, 200, 30, NPM_CMD)];
        assert_eq!(found(&npm), None);
        let beside = [shell(), p(200, SHELL, 20, PROXY_EXE), p(210, SHELL, 25, REAL)];
        assert_eq!(found(&beside), Some(210), "an unproxied claude next to a proxied one still shows");
    }

    #[test]
    fn a_child_older_than_its_parent_is_a_recycled_parent_id() {
        let procs = [shell(), p(200, SHELL, 50, r"C:\Windows\System32\cmd.exe"), p(300, 200, 30, REAL)];
        assert_eq!(found(&procs), None, "pid 200 was another process when 300 started");
        let ok = [shell(), p(200, SHELL, 50, r"C:\Windows\System32\cmd.exe"), p(300, 200, 50, REAL)];
        assert_eq!(found(&ok), Some(300));
        let old_shell = [p(SHELL, 1, 90, r"C:\Windows\System32\cmd.exe"), p(200, SHELL, 20, REAL)];
        assert_eq!(found(&old_shell), None, "a child that started before the shell");
        let unknown = [shell(), Proc { start: None, ..p(200, SHELL, 0, REAL) }];
        assert_eq!(found(&unknown), Some(200), "no start time: nothing to compare");
    }

    #[test]
    fn nothing_when_there_is_no_claude_below_the_shell() {
        assert_eq!(found(&[]), None);
        assert_eq!(found(&[shell()]), None);
        let other = [shell(), p(200, SHELL, 20, r"C:\Windows\System32\notepad.exe"), p(500, 1, 20, REAL)];
        assert_eq!(found(&other), None, "a claude outside this shell's tree");
        let looped = [p(SHELL, 300, 10, "a.exe"), p(200, SHELL, 20, "b.exe"), p(300, 200, 30, "c.exe")];
        assert_eq!(found(&looped), None, "a ring of parent ids ends");
        assert_eq!(unintegrated_claude(&[shell(), p(200, SHELL, 20, REAL)], SHELL, None, |_| false), None);
    }

    #[test]
    fn without_a_known_proxy_folder_nothing_is_left_out() {
        let procs = [shell(), p(200, SHELL, 20, PROXY_EXE)];
        assert_eq!(unintegrated_claude(&procs, SHELL, None, haetty_cc::settings::is_claude), Some(200));
        assert_eq!(unintegrated_claude(&procs, SHELL, Some(""), haetty_cc::settings::is_claude), Some(200));
    }

    #[test]
    fn the_shallowest_claude_is_the_answer() {
        let procs = [shell(), p(200, SHELL, 20, REAL), p(300, 200, 30, REAL), p(150, SHELL, 21, r"C:\a\claude.exe")];
        assert_eq!(found(&procs), Some(150));
    }

    #[test]
    fn below_lists_the_descendants_without_the_roots() {
        let links = [(2, 1), (3, 2), (4, 1), (5, 9), (1, 3)];
        let mut v: Vec<u32> = below(&links, &[1]).into_iter().collect();
        v.sort();
        assert_eq!(v, vec![2, 3, 4]);
        let both = below(&links, &[1, 9]);
        assert!(both.contains(&5) && !both.contains(&9) && !both.contains(&1));
    }
}
