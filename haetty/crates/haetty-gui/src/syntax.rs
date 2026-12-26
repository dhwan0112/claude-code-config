#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Lang {
    #[default]
    None,
    Rust,
    C,
    Python,
    Js,
    Shell,
    Json,
    TomlYaml,
    Markdown,
    Go,
    Java,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum State {
    #[default]
    Code,
    Block(u8),
    Str(char),
    Triple(char),
    Fence,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Class {
    Keyword,
    Str,
    Num,
    Comment,
    Type,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Span {
    pub start: usize,
    pub end: usize,
    pub class: Class,
}

pub const MAX_CHARS: usize = 2000;

impl Lang {
    pub fn of(path: &str) -> Lang {
        let name = path.rsplit(['/', '\\']).next().unwrap_or(path);
        let ext = match name.rsplit_once('.') {
            Some((stem, e)) if !stem.is_empty() => e.to_ascii_lowercase(),
            _ => return if matches!(name, "Makefile" | "Dockerfile") { Lang::Shell } else { Lang::None },
        };
        match ext.as_str() {
            "rs" => Lang::Rust,
            "c" | "h" | "cc" | "cpp" | "cxx" | "hpp" | "hh" | "hxx" => Lang::C,
            "py" | "pyi" => Lang::Python,
            "js" | "jsx" | "mjs" | "cjs" | "ts" | "tsx" | "mts" | "cts" => Lang::Js,
            "sh" | "bash" | "zsh" | "ksh" => Lang::Shell,
            "json" | "jsonc" => Lang::Json,
            "toml" | "yaml" | "yml" => Lang::TomlYaml,
            "md" | "markdown" => Lang::Markdown,
            "go" => Lang::Go,
            "java" => Lang::Java,
            _ => Lang::None,
        }
    }

    fn line_comment(self) -> &'static str {
        match self {
            Lang::Rust | Lang::C | Lang::Js | Lang::Go | Lang::Java => "//",
            Lang::Python | Lang::Shell | Lang::TomlYaml => "#",
            _ => "",
        }
    }

    fn block_comments(self) -> bool {
        matches!(self, Lang::Rust | Lang::C | Lang::Js | Lang::Go | Lang::Java)
    }

    fn quotes(self) -> &'static [char] {
        match self {
            Lang::Rust => &['"'],
            Lang::Json => &['"'],
            Lang::Go => &['"', '\'', '`'],
            Lang::Js => &['"', '\'', '`'],
            Lang::Markdown | Lang::None => &[],
            _ => &['"', '\''],
        }
    }

    fn multi_line(self, q: char) -> bool {
        match self {
            Lang::Rust => true,
            Lang::Shell => q == '"' || q == '\'',
            Lang::Js | Lang::Go => q == '`',
            _ => false,
        }
    }

    fn escapes(self, q: char) -> bool {
        !(matches!(self, Lang::Shell) && q == '\'' || matches!(self, Lang::Go) && q == '`')
    }

    fn triple(self) -> bool {
        matches!(self, Lang::Python | Lang::TomlYaml)
    }

    fn keywords(self) -> &'static [&'static str] {
        match self {
            Lang::Rust => &[
                "as", "async", "await", "break", "const", "continue", "crate", "dyn", "else", "enum", "extern",
                "false", "fn", "for", "if", "impl", "in", "let", "loop", "match", "mod", "move", "mut", "pub", "ref",
                "return", "self", "Self", "static", "struct", "super", "trait", "true", "type", "unsafe", "use",
                "where", "while",
            ],
            Lang::C => &[
                "auto",
                "bool",
                "break",
                "case",
                "char",
                "class",
                "const",
                "constexpr",
                "continue",
                "default",
                "delete",
                "do",
                "double",
                "else",
                "enum",
                "extern",
                "false",
                "float",
                "for",
                "goto",
                "if",
                "inline",
                "int",
                "long",
                "namespace",
                "new",
                "nullptr",
                "private",
                "protected",
                "public",
                "return",
                "short",
                "signed",
                "sizeof",
                "static",
                "struct",
                "switch",
                "template",
                "this",
                "true",
                "typedef",
                "typename",
                "union",
                "unsigned",
                "using",
                "virtual",
                "void",
                "volatile",
                "while",
                "#include",
                "#define",
                "#if",
                "#ifdef",
                "#ifndef",
                "#endif",
                "#else",
                "#pragma",
            ],
            Lang::Python => &[
                "False", "None", "True", "and", "as", "assert", "async", "await", "break", "class", "continue", "def",
                "del", "elif", "else", "except", "finally", "for", "from", "global", "if", "import", "in", "is",
                "lambda", "nonlocal", "not", "or", "pass", "raise", "return", "self", "try", "while", "with", "yield",
            ],
            Lang::Js => &[
                "async",
                "await",
                "break",
                "case",
                "catch",
                "class",
                "const",
                "continue",
                "default",
                "delete",
                "do",
                "else",
                "enum",
                "export",
                "extends",
                "false",
                "finally",
                "for",
                "from",
                "function",
                "if",
                "implements",
                "import",
                "in",
                "instanceof",
                "interface",
                "let",
                "new",
                "null",
                "of",
                "return",
                "static",
                "super",
                "switch",
                "this",
                "throw",
                "true",
                "try",
                "type",
                "typeof",
                "undefined",
                "var",
                "void",
                "while",
                "yield",
            ],
            Lang::Shell => &[
                "case", "do", "done", "elif", "else", "esac", "export", "fi", "for", "function", "if", "in", "local",
                "readonly", "return", "select", "then", "until", "while",
            ],
            Lang::Json | Lang::TomlYaml => &["false", "null", "true", "yes", "no", "on", "off"],
            Lang::Go => &[
                "break",
                "case",
                "chan",
                "const",
                "continue",
                "default",
                "defer",
                "else",
                "fallthrough",
                "false",
                "for",
                "func",
                "go",
                "goto",
                "if",
                "import",
                "interface",
                "map",
                "nil",
                "package",
                "range",
                "return",
                "select",
                "struct",
                "switch",
                "true",
                "type",
                "var",
            ],
            Lang::Java => &[
                "abstract",
                "boolean",
                "break",
                "byte",
                "case",
                "catch",
                "char",
                "class",
                "continue",
                "default",
                "do",
                "double",
                "else",
                "enum",
                "extends",
                "false",
                "final",
                "finally",
                "float",
                "for",
                "if",
                "implements",
                "import",
                "instanceof",
                "int",
                "interface",
                "long",
                "new",
                "null",
                "package",
                "private",
                "protected",
                "public",
                "return",
                "short",
                "static",
                "super",
                "switch",
                "this",
                "throw",
                "throws",
                "true",
                "try",
                "var",
                "void",
                "while",
            ],
            Lang::Markdown | Lang::None => &[],
        }
    }

    fn types(self) -> bool {
        matches!(self, Lang::Rust | Lang::C | Lang::Js | Lang::Go | Lang::Java | Lang::Python)
    }
}

fn starts(chars: &[char], i: usize, pat: &str) -> bool {
    !pat.is_empty() && pat.chars().enumerate().all(|(k, p)| chars.get(i + k) == Some(&p))
}

fn ident(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

struct Out {
    spans: Vec<Span>,
}

impl Out {
    fn push(&mut self, start: usize, end: usize, class: Class) {
        if end <= start {
            return;
        }
        match self.spans.last_mut() {
            Some(l) if l.class == class && l.end == start => l.end = end,
            _ => self.spans.push(Span { start, end, class }),
        }
    }
}

fn close_block(chars: &[char], mut i: usize, mut depth: u8, nested: bool) -> (usize, State) {
    while i < chars.len() {
        if starts(chars, i, "*/") {
            i += 2;
            depth = depth.saturating_sub(1);
            if depth == 0 {
                return (i, State::Code);
            }
        } else if nested && starts(chars, i, "/*") {
            i += 2;
            depth = depth.saturating_add(1);
        } else {
            i += 1;
        }
    }
    (i, State::Block(depth.max(1)))
}

fn close_str(lang: Lang, chars: &[char], mut i: usize, q: char) -> (usize, bool) {
    let esc = lang.escapes(q);
    while i < chars.len() {
        let c = chars[i];
        if esc && c == '\\' {
            i += 2;
            continue;
        }
        i += 1;
        if c == q {
            return (i, true);
        }
    }
    (chars.len(), false)
}

fn close_triple(chars: &[char], mut i: usize, q: char) -> (usize, bool) {
    let pat: String = [q, q, q].iter().collect();
    while i < chars.len() {
        if chars[i] == '\\' {
            i += 2;
            continue;
        }
        if starts(chars, i, &pat) {
            return (i + 3, true);
        }
        i += 1;
    }
    (chars.len(), false)
}

fn markdown(chars: &[char], state: State, out: &mut Out) -> State {
    let n = chars.len();
    let trimmed = chars.iter().position(|c| !c.is_whitespace()).unwrap_or(n);
    if starts(chars, trimmed, "```") || starts(chars, trimmed, "~~~") {
        out.push(0, n, Class::Str);
        return if state == State::Fence { State::Code } else { State::Fence };
    }
    if state == State::Fence {
        out.push(0, n, Class::Str);
        return State::Fence;
    }
    if chars.get(trimmed) == Some(&'#') {
        out.push(0, n, Class::Keyword);
        return State::Code;
    }
    let mut i = 0;
    while i < n {
        if chars[i] == '`' {
            let end = chars[i + 1..].iter().position(|&c| c == '`').map_or(n, |p| i + p + 2);
            out.push(i, end, Class::Str);
            i = end;
        } else {
            i += 1;
        }
    }
    State::Code
}

pub fn colour_of(lang: Lang, state: State, text: &str) -> (Vec<Span>, State) {
    let chars: Vec<char> = text.chars().collect();
    let mut out = Out { spans: vec![] };
    if lang == Lang::None || chars.len() > MAX_CHARS {
        return (vec![], if chars.len() > MAX_CHARS { state } else { State::Code });
    }
    if lang == Lang::Markdown {
        let next = markdown(&chars, state, &mut out);
        return (out.spans, next);
    }
    let n = chars.len();
    let mut i = 0;
    let mut state = state;
    match state {
        State::Block(d) => {
            let (end, st) = close_block(&chars, 0, d, lang == Lang::Rust);
            out.push(0, end, Class::Comment);
            i = end;
            state = st;
        }
        State::Str(q) => {
            let (end, done) = close_str(lang, &chars, 0, q);
            out.push(0, end, Class::Str);
            i = end;
            state = if done { State::Code } else { State::Str(q) };
        }
        State::Triple(q) => {
            let (end, done) = close_triple(&chars, 0, q);
            out.push(0, end, Class::Str);
            i = end;
            state = if done { State::Code } else { State::Triple(q) };
        }
        State::Code | State::Fence => state = State::Code,
    }
    let lc = lang.line_comment();
    let keywords = lang.keywords();
    while i < n && state == State::Code {
        let c = chars[i];
        let prev_ident = i > 0 && ident(chars[i - 1]);
        if !lc.is_empty() && starts(&chars, i, lc) && (lang != Lang::Shell || i == 0 || chars[i - 1].is_whitespace()) {
            out.push(i, n, Class::Comment);
            break;
        }
        if lang.block_comments() && starts(&chars, i, "/*") {
            let (end, st) = close_block(&chars, i + 2, 1, lang == Lang::Rust);
            out.push(i, end, Class::Comment);
            i = end;
            state = st;
            continue;
        }
        if lang.triple() && (starts(&chars, i, "\"\"\"") || starts(&chars, i, "'''")) {
            let (end, done) = close_triple(&chars, i + 3, c);
            out.push(i, end, Class::Str);
            i = end;
            if !done {
                state = State::Triple(c);
            }
            continue;
        }
        if lang == Lang::Rust && c == '\'' {
            let char_lit = matches!((chars.get(i + 1), chars.get(i + 2)), (Some('\\'), _) | (Some(_), Some('\'')));
            if char_lit {
                let (end, _) = close_str(lang, &chars, i + 1, '\'');
                out.push(i, end, Class::Str);
                i = end;
            } else {
                i += 1;
            }
            continue;
        }
        if lang.quotes().contains(&c) {
            let (end, done) = close_str(lang, &chars, i + 1, c);
            out.push(i, end, Class::Str);
            i = end;
            if !done && lang.multi_line(c) {
                state = State::Str(c);
            }
            continue;
        }
        if c.is_ascii_digit() && !prev_ident {
            let mut e = i + 1;
            while e < n
                && (ident(chars[e]) || (chars[e] == '.' && chars.get(e + 1).is_some_and(|d| d.is_ascii_digit())))
            {
                e += 1;
            }
            out.push(i, e, Class::Num);
            i = e;
            continue;
        }
        if (ident(c) || (c == '#' && lang == Lang::C)) && !prev_ident {
            let mut e = i + 1;
            while e < n && ident(chars[e]) {
                e += 1;
            }
            let word: String = chars[i..e].iter().collect();
            if keywords.contains(&word.as_str()) {
                out.push(i, e, Class::Keyword);
            } else if lang.types() && c.is_uppercase() && chars[i..e].iter().any(|x| x.is_lowercase()) {
                out.push(i, e, Class::Type);
            }
            i = e;
            continue;
        }
        if lang == Lang::TomlYaml && c == '[' && chars[..i].iter().all(|x| x.is_whitespace()) {
            let end = chars[i..].iter().position(|&x| x == ']').map_or(n, |p| i + p + 1);
            out.push(i, end, Class::Keyword);
            i = end;
            continue;
        }
        i += 1;
    }
    (out.spans, state)
}

pub fn line_states(lang: Lang, text: &str) -> Vec<State> {
    let mut states = vec![];
    let mut st = State::Code;
    if lang == Lang::None {
        return states;
    }
    for line in text.split('\n') {
        states.push(st);
        st = colour_of(lang, st, line.trim_end_matches('\r')).1;
    }
    states
}

#[cfg(test)]
mod tests {
    use super::*;

    fn classes(lang: Lang, state: State, text: &str) -> Vec<(String, Class)> {
        let chars: Vec<char> = text.chars().collect();
        colour_of(lang, state, text).0.iter().map(|s| (chars[s.start..s.end].iter().collect(), s.class)).collect()
    }

    fn s(t: &str, c: Class) -> (String, Class) {
        (t.to_string(), c)
    }

    #[test]
    fn languages_by_extension() {
        assert_eq!(Lang::of("/w/src/main.rs"), Lang::Rust);
        assert_eq!(Lang::of("C:\\w\\a.HPP"), Lang::C);
        assert_eq!(Lang::of("x.tsx"), Lang::Js);
        assert_eq!(Lang::of("Cargo.toml"), Lang::TomlYaml);
        assert_eq!(Lang::of("ci.yml"), Lang::TomlYaml);
        assert_eq!(Lang::of("README.md"), Lang::Markdown);
        assert_eq!(Lang::of("main.go"), Lang::Go);
        assert_eq!(Lang::of("A.java"), Lang::Java);
        assert_eq!(Lang::of("run.sh"), Lang::Shell);
        assert_eq!(Lang::of("a.json"), Lang::Json);
        assert_eq!(Lang::of("t.py"), Lang::Python);
        assert_eq!(Lang::of("x.c"), Lang::C);
        assert_eq!(Lang::of(".bashrc"), Lang::None);
        assert_eq!(Lang::of("notes.txt"), Lang::None);
        assert_eq!(Lang::of("LICENSE"), Lang::None);
    }

    #[test]
    fn rust_keywords_strings_numbers_comments_types() {
        assert_eq!(
            classes(Lang::Rust, State::Code, "let x: Vec<u8> = vec![1, 0x2f]; // done"),
            vec![
                s("let", Class::Keyword),
                s("Vec", Class::Type),
                s("1", Class::Num),
                s("0x2f", Class::Num),
                s("// done", Class::Comment)
            ]
        );
        assert_eq!(
            classes(Lang::Rust, State::Code, r#"f("a \"b\" c", 'x', 'a)"#),
            vec![s(r#""a \"b\" c""#, Class::Str), s("'x'", Class::Str)]
        );
        assert_eq!(classes(Lang::Rust, State::Code, "x1 + 2.5e3"), vec![s("2.5e3", Class::Num)]);
    }

    #[test]
    fn a_comment_spans_lines_and_rust_nests() {
        let (sp, st) = colour_of(Lang::Rust, State::Code, "a /* one /* two */");
        assert_eq!(st, State::Block(1));
        assert_eq!(sp, vec![Span { start: 2, end: 18, class: Class::Comment }]);
        let (sp, st) = colour_of(Lang::Rust, st, "still */ fn");
        assert_eq!(st, State::Code);
        assert_eq!(sp[0], Span { start: 0, end: 8, class: Class::Comment });
        assert_eq!(sp[1].class, Class::Keyword);
        let (_, st) = colour_of(Lang::C, State::Code, "/* a /* b */");
        assert_eq!(st, State::Code, "C does not nest");
    }

    #[test]
    fn strings_that_span_lines() {
        assert_eq!(
            line_states(Lang::Python, "x = \"\"\"doc\nmore\n\"\"\"\ny = 1"),
            vec![State::Code, State::Triple('"'), State::Triple('"'), State::Code]
        );
        assert_eq!(line_states(Lang::Js, "a = `x\ny` + 1"), vec![State::Code, State::Str('`')]);
        assert_eq!(classes(Lang::Js, State::Str('`'), "y` + 1"), vec![s("y`", Class::Str), s("1", Class::Num)]);
        assert_eq!(
            line_states(Lang::C, "s = \"open\nnext"),
            vec![State::Code, State::Code],
            "C strings end at the line"
        );
        assert_eq!(line_states(Lang::Rust, "let s = \"a\nb\";"), vec![State::Code, State::Str('"')]);
    }

    #[test]
    fn nested_and_escaped_quotes() {
        assert_eq!(
            classes(Lang::Python, State::Code, r#"f("it's", 'say "hi"')"#),
            vec![s(r#""it's""#, Class::Str), s(r#"'say "hi"'"#, Class::Str)]
        );
        assert_eq!(
            classes(Lang::Shell, State::Code, r"echo 'a\' b # c"),
            vec![s(r"'a\'", Class::Str), s("# c", Class::Comment)]
        );
        assert_eq!(classes(Lang::Shell, State::Code, "echo a#b"), vec![], "# inside a word is not a comment");
        assert_eq!(
            classes(Lang::Go, State::Code, r"s := `a\` // x"),
            vec![s(r"`a\`", Class::Str), s("// x", Class::Comment)]
        );
    }

    #[test]
    fn data_and_markdown() {
        assert_eq!(
            classes(Lang::Json, State::Code, r#"{"a": [1, true, null]}"#),
            vec![s(r#""a""#, Class::Str), s("1", Class::Num), s("true", Class::Keyword), s("null", Class::Keyword)]
        );
        assert_eq!(
            classes(Lang::TomlYaml, State::Code, "[package] # x"),
            vec![s("[package]", Class::Keyword), s("# x", Class::Comment)]
        );
        assert_eq!(classes(Lang::Markdown, State::Code, "## Title"), vec![s("## Title", Class::Keyword)]);
        assert_eq!(classes(Lang::Markdown, State::Code, "use `x` here"), vec![s("`x`", Class::Str)]);
        assert_eq!(
            line_states(Lang::Markdown, "```rust\nfn\n```\ntext"),
            vec![State::Code, State::Fence, State::Fence, State::Code]
        );
    }

    #[test]
    fn a_line_over_the_limit_has_no_colour_and_keeps_its_state() {
        let long = format!("\"{}", "x".repeat(MAX_CHARS));
        assert_eq!(colour_of(Lang::Rust, State::Block(1), &long), (vec![], State::Block(1)));
        assert_eq!(colour_of(Lang::None, State::Code, "fn x"), (vec![], State::Code));
        assert!(line_states(Lang::None, "a\nb").is_empty());
    }

    #[test]
    fn wide_and_non_ascii_text_counts_chars() {
        let sp = colour_of(Lang::Python, State::Code, "s = '안녕' # 끝").0;
        assert_eq!(
            sp,
            vec![Span { start: 4, end: 8, class: Class::Str }, Span { start: 9, end: 12, class: Class::Comment }]
        );
    }
}
