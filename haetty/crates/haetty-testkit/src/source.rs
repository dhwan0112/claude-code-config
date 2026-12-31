use std::path::Path;

pub fn product(text: &str) -> String {
    let text = text.replace("\r\n", "\n");
    let lines: Vec<&str> = text.split_inclusive('\n').collect();
    let mut out = String::with_capacity(text.len());
    let mut at = 0;
    while at < lines.len() {
        match test_module(&lines, at) {
            Some(end) => {
                out.push_str(&"\n".repeat(end + 1 - at));
                at = end + 1;
            }
            None => {
                out.push_str(lines[at]);
                at += 1;
            }
        }
    }
    out
}

pub fn product_of(path: &Path) -> String {
    match std::fs::read_to_string(path) {
        Ok(text) => product(&text),
        Err(e) => panic!("{}: {e}", path.display()),
    }
}

fn test_module(lines: &[&str], at: usize) -> Option<usize> {
    let attributes = lines[at..].iter().take_while(|l| l.starts_with("#[")).count();
    let tests = |l: &&str| l.starts_with("#[cfg(test)]") || l.starts_with("#[cfg(all(test,");
    if !lines[at..at + attributes].iter().any(tests) {
        return None;
    }
    let head = at + attributes;
    let name = lines.get(head).and_then(|l| module_name(l))?;
    for (n, line) in lines.iter().enumerate().skip(head + 1) {
        match line.strip_prefix('}').map(str::trim) {
            Some("") => return Some(n),
            Some(more) if more.starts_with("//") || more.starts_with("/*") => {
                panic!("line {}: a comment after the closing brace of {name}: is it the end?", n + 1)
            }
            _ => {}
        }
    }
    panic!("line {}: the test module {name} has no closing brace", head + 1)
}

fn module_name(line: &str) -> Option<&str> {
    let line = line.trim_end().strip_suffix(" {")?;
    let item = match line.strip_prefix("pub") {
        Some(rest) => rest.split_once(' ')?.1,
        None => line,
    };
    item.strip_prefix("mod ")
}

#[cfg(test)]
mod tests {
    use super::*;

    const FILE: &str = "fn a() {}\n\n#[cfg(test)]\nmod tests {\n    fn in_tests() {\n    }\n}\n\nfn b() {}\n\
                        #[cfg(test)]\npub(crate) mod more {\n    fn in_more() {}\n}\nfn c() {}\n\
                        #[allow(dead_code)]\n#[cfg(all(test, unix))]\nmod on_unix {\n    fn in_unix() {}\n}\nfn d() {}\n";

    fn line_of(text: &str, what: &str) -> Option<usize> {
        text.lines().position(|l| l.contains(what))
    }

    #[test]
    fn code_between_and_after_test_modules_stays_on_its_line() {
        let got = product(FILE);
        for kept in ["fn a()", "fn b()", "fn c()", "fn d()"] {
            assert!(line_of(FILE, kept).is_some(), "{kept}");
            assert_eq!(line_of(&got, kept), line_of(FILE, kept), "{kept}");
        }
        for gone in ["in_tests", "in_more", "in_unix", "mod ", "cfg(", "allow("] {
            assert_eq!(line_of(&got, gone), None, "{gone}");
        }
        assert_eq!(got.lines().count(), FILE.lines().count());
    }

    #[test]
    fn a_crlf_checkout_gives_the_same_text() {
        let crlf = FILE.replace('\n', "\r\n");
        assert_ne!(crlf, FILE);
        assert_eq!(product(&crlf), product(FILE));
    }

    #[test]
    fn single_test_items_and_other_modules_stay() {
        let text = "#[cfg(test)]\nmod other;\n#[cfg(test)]\nuse x::y;\n#[cfg(unix)]\nmod unix {\n    fn u() {}\n}\n\
                    struct S {\n    #[cfg(test)]\n    seen: u8,\n}\n#[cfg(test)]\nfn helper() {\n}\n";
        assert_eq!(product(text), text);
    }

    #[test]
    fn a_module_that_ends_with_the_file_needs_no_last_line_end() {
        assert_eq!(product("fn a() {}\n#[cfg(test)]\nmod tests {\n}"), "fn a() {}\n\n\n\n");
    }

    #[test]
    #[should_panic(expected = "line 3: the test module tests has no closing brace")]
    fn a_module_without_its_closing_brace_is_not_read_to_the_end() {
        product("fn a() {}\n#[cfg(test)]\nmod tests {\n    fn t() {}\nfn b() {}\n");
    }

    #[test]
    #[should_panic(expected = "line 4: a comment after the closing brace of tests")]
    fn a_closing_brace_with_a_comment_does_not_hide_the_code_after_it() {
        product("#[cfg(test)]\nmod tests {\n    fn t() {}\n} // tests\nfn b() {}\n#[cfg(test)]\nmod more {\n}\n");
    }

    #[test]
    fn a_file_is_read_as_its_text_is() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("src").join("source.rs");
        let got = product_of(&path);
        assert_eq!(got, product(include_str!("source.rs")));
        assert!(got.contains("pub fn product_of(") && !got.contains("fn a_file_is_read_as_its_text_is("));
    }
}
