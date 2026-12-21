use syntect::parsing::{ParseState, SyntaxSet};

pub fn ops(path: &str, text: &str) -> usize {
    let set = SyntaxSet::load_defaults_newlines();
    let ext = path.rsplit('.').next().unwrap_or("");
    let Some(syn) = set.find_syntax_by_extension(ext) else { return 0 };
    let mut st = ParseState::new(syn);
    text.lines().map(|l| st.parse_line(&format!("{l}\n"), &set).map(|v| v.len()).unwrap_or(0)).sum()
}
