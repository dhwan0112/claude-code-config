use crate::gitrepos::Commit;

pub const MAX_LANES: usize = 8;

const UP: u8 = 1;
const DOWN: u8 = 2;
const LEFT: u8 = 4;
const RIGHT: u8 = 8;

type Lanes = Vec<Option<String>>;

struct Row {
    bits: Vec<u8>,
    gaps: Vec<bool>,
    col: usize,
    merge: bool,
}

fn expects(lane: &Option<String>, id: &str) -> bool {
    lane.as_deref() == Some(id)
}

fn first_free(lanes: &mut Lanes) -> usize {
    match lanes.iter().position(Option::is_none) {
        Some(i) => i,
        None => {
            lanes.push(None);
            lanes.len() - 1
        }
    }
}

fn connect(bits: &mut [u8], gaps: &mut [bool], a: usize, b: usize) {
    let (lo, hi) = (a.min(b), a.max(b));
    bits[lo] |= RIGHT;
    bits[hi] |= LEFT;
    for bit in &mut bits[lo + 1..hi] {
        *bit |= LEFT | RIGHT;
    }
    for gap in &mut gaps[lo..hi] {
        *gap = true;
    }
}

fn open_branch(lanes: &mut Lanes, col: usize, parent: &str) -> usize {
    if let Some(j) = (0..lanes.len()).find(|&j| j != col && expects(&lanes[j], parent)) {
        return j;
    }
    let j = first_free(lanes);
    lanes[j] = Some(parent.to_string());
    j
}

fn step(lanes: &mut Lanes, commit: &Commit) -> Row {
    let above: Vec<bool> = lanes.iter().map(Option::is_some).collect();
    let col = match lanes.iter().position(|l| expects(l, &commit.id)) {
        Some(i) => i,
        None => first_free(lanes),
    };
    let merging: Vec<usize> = (0..lanes.len()).filter(|&j| j != col && expects(&lanes[j], &commit.id)).collect();
    lanes[col] = commit.parents.first().cloned();
    let branches: Vec<usize> = commit.parents.iter().skip(1).map(|p| open_branch(lanes, col, p)).collect();
    for &j in &merging {
        lanes[j] = None;
    }
    let mut bits: Vec<u8> = (0..lanes.len())
        .map(|i| {
            let up = if above.get(i) == Some(&true) { UP } else { 0 };
            let down = if lanes[i].is_some() { DOWN } else { 0 };
            up | down
        })
        .collect();
    let mut gaps = vec![false; lanes.len()];
    for &t in merging.iter().chain(&branches) {
        connect(&mut bits, &mut gaps, col, t);
    }
    while lanes.last() == Some(&None) {
        lanes.pop();
    }
    Row { bits, gaps, col, merge: commit.parents.len() > 1 }
}

fn glyph(bits: u8) -> char {
    match bits {
        b if b == UP | DOWN => '│',
        b if b == LEFT | RIGHT => '─',
        b if b == UP | DOWN | LEFT | RIGHT => '┼',
        b if b == UP | LEFT => '┘',
        b if b == UP | RIGHT => '└',
        b if b == DOWN | LEFT => '┐',
        b if b == DOWN | RIGHT => '┌',
        b if b == UP | DOWN | LEFT => '┤',
        b if b == UP | DOWN | RIGHT => '├',
        b if b == UP | LEFT | RIGHT => '┴',
        b if b == DOWN | LEFT | RIGHT => '┬',
        UP | DOWN => '│',
        _ => ' ',
    }
}

fn cell(row: &Row, lane: usize) -> char {
    match (lane == row.col, row.merge) {
        (true, true) => '○',
        (true, false) => '●',
        _ => glyph(row.bits[lane]),
    }
}

fn render(row: &Row, width: usize) -> String {
    let capped = row.bits.len() > MAX_LANES;
    let mut chars: Vec<char> = Vec::with_capacity(width);
    for lane in 0..row.bits.len().min(MAX_LANES) {
        chars.push(cell(row, lane));
        chars.push(if row.gaps[lane] { '─' } else { ' ' });
    }
    chars.resize(width, ' ');
    if let (true, Some(last)) = (capped, chars.last_mut()) {
        *last = '…';
    }
    chars.into_iter().collect()
}

pub fn graph(commits: &[Commit]) -> Vec<String> {
    let mut lanes = Lanes::new();
    let rows: Vec<Row> = commits.iter().map(|c| step(&mut lanes, c)).collect();
    let width = rows.iter().map(|r| r.bits.len()).max().unwrap_or(0).min(MAX_LANES) * 2;
    rows.iter().map(|r| render(r, width)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn c(id: &str, parents: &[&str]) -> Commit {
        Commit {
            id: id.to_string(),
            short: id.to_string(),
            parents: parents.iter().map(|p| p.to_string()).collect(),
            date: String::new(),
            author: String::new(),
            refs: String::new(),
            subject: String::new(),
        }
    }

    #[test]
    fn empty_input_gives_no_rows() {
        assert_eq!(graph(&[]), Vec::<String>::new());
    }

    #[test]
    fn single_root_commit() {
        assert_eq!(graph(&[c("a", &[])]), vec!["● "]);
    }

    #[test]
    fn straight_line() {
        assert_eq!(graph(&[c("a", &["b"]), c("b", &["c"]), c("c", &[])]), vec!["● ", "● ", "● "]);
    }

    #[test]
    fn merge_then_continue() {
        let rows = graph(&[c("m", &["a", "b"]), c("a", &["b"]), c("b", &[])]);
        assert_eq!(rows, vec!["○─┐ ", "● │ ", "●─┘ "]);
    }

    #[test]
    fn two_tips_share_a_parent() {
        let rows = graph(&[c("t1", &["p"]), c("t2", &["p"]), c("p", &[])]);
        assert_eq!(rows, vec!["●   ", "│ ● ", "●─┘ "]);
    }

    #[test]
    fn parent_outside_page_keeps_lane_open() {
        let rows = graph(&[c("m", &["a", "gone"]), c("a", &[])]);
        assert_eq!(rows, vec!["○─┐ ", "● │ "]);
    }

    #[test]
    fn branch_crosses_active_lane() {
        let rows = graph(&[c("a", &["m"]), c("b", &["y"]), c("m", &["z", "w"])]);
        assert_eq!(rows, vec!["●     ", "│ ●   ", "○─┼─┐ "]);
    }

    #[test]
    fn merge_into_lane_on_the_left() {
        let rows = graph(&[c("a", &["p"]), c("b", &["q"]), c("q", &["p"]), c("p", &[])]);
        assert_eq!(rows, vec!["●   ", "│ ● ", "│ ● ", "●─┘ "]);
    }

    #[test]
    fn more_than_max_lanes_is_cut_with_ellipsis() {
        let ids: Vec<String> = (0..9).map(|i| format!("t{i}")).collect();
        let parents: Vec<String> = (0..9).map(|i| format!("p{i}")).collect();
        let commits: Vec<Commit> = (0..9).map(|i| c(&ids[i], &[&parents[i]])).collect();
        let rows = graph(&commits);
        assert_eq!(rows.len(), 9);
        assert_eq!(rows[0], format!("●{}", " ".repeat(15)));
        assert_eq!(rows[7], format!("{}● ", "│ ".repeat(7)));
        assert_eq!(rows[8], format!("{}│…", "│ ".repeat(7)));
        assert!(rows.iter().all(|r| r.chars().count() == 2 * MAX_LANES));
    }
}
