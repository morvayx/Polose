//! Terminal-only styling. File output never passes through this lexer.
use std::fmt::Write;

#[derive(Default, PartialEq)]
enum Mode {
    #[default]
    Code,
    Comment,
    TextBlock,
}

#[derive(Default)]
pub struct Highlighter {
    mode: Mode,
}

fn keyword(word: &str) -> bool {
    matches!(
        word,
        "abstract"
            | "assert"
            | "boolean"
            | "break"
            | "byte"
            | "case"
            | "catch"
            | "char"
            | "class"
            | "const"
            | "continue"
            | "default"
            | "do"
            | "double"
            | "else"
            | "enum"
            | "extends"
            | "final"
            | "finally"
            | "float"
            | "for"
            | "if"
            | "implements"
            | "import"
            | "instanceof"
            | "int"
            | "interface"
            | "long"
            | "native"
            | "new"
            | "package"
            | "private"
            | "protected"
            | "public"
            | "record"
            | "return"
            | "sealed"
            | "short"
            | "static"
            | "strictfp"
            | "super"
            | "switch"
            | "synchronized"
            | "this"
            | "throw"
            | "throws"
            | "transient"
            | "try"
            | "var"
            | "void"
            | "volatile"
            | "while"
            | "yield"
            | "null"
            | "true"
            | "false"
    )
}
fn span(out: &mut String, text: &str, tone: &str, enabled: bool) {
    if enabled {
        write!(out, "\x1b[{tone}m{text}\x1b[0m").unwrap();
    } else {
        out.push_str(text);
    }
}
impl Highlighter {
    pub fn paint(&mut self, line: &str, enabled: bool) -> String {
        let mut out = String::new();
        let mut pos = 0;
        while pos < line.len() {
            let tail = &line[pos..];
            if self.mode == Mode::Comment {
                let end = tail.find("*/").map(|i| i + 2).unwrap_or(tail.len());
                span(&mut out, &tail[..end], "90", enabled);
                if end < tail.len() || tail.ends_with("*/") {
                    self.mode = Mode::Code;
                }
                pos += end;
                continue;
            }
            if self.mode == Mode::TextBlock {
                let mut end = tail.len();
                for (i, _) in tail.match_indices("\"\"\"") {
                    let backslashes = tail[..i].bytes().rev().take_while(|&b| b == b'\\').count();
                    if backslashes.is_multiple_of(2) {
                        end = i + 3;
                        self.mode = Mode::Code;
                        break;
                    }
                }
                span(&mut out, &tail[..end], "92", enabled);
                pos += end;
                continue;
            }
            if tail.starts_with("//") {
                span(&mut out, tail, "90", enabled);
                break;
            }
            if tail.starts_with("/*") {
                self.mode = Mode::Comment;
                span(&mut out, "/*", "90", enabled);
                pos += 2;
                continue;
            }
            if tail.starts_with("\"\"\"") {
                span(&mut out, "\"\"\"", "92", enabled);
                self.mode = Mode::TextBlock;
                pos += 3;
                continue;
            }
            let c = tail.chars().next().unwrap();
            if c == '"' || c == '\'' {
                let mut escaped = false;
                let mut end = tail.len();
                for (i, candidate) in tail.char_indices().skip(1) {
                    if escaped {
                        escaped = false;
                        continue;
                    }
                    if candidate == '\\' {
                        escaped = true;
                        continue;
                    }
                    if candidate == c {
                        end = i + c.len_utf8();
                        break;
                    }
                }
                span(&mut out, &tail[..end], "92", enabled);
                pos += end;
            } else if c.is_alphanumeric() || c == '_' || c == '$' {
                let end = tail
                    .char_indices()
                    .find(|&(_, c)| !c.is_alphanumeric() && c != '_' && c != '$')
                    .map(|(i, _)| i)
                    .unwrap_or(tail.len());
                let word = &tail[..end];
                if keyword(word) {
                    span(&mut out, word, "96", enabled);
                } else if c.is_ascii_digit() {
                    span(&mut out, word, "93", enabled);
                } else {
                    out.push_str(word);
                }
                pos += end;
            } else {
                out.push(c);
                pos += c.len_utf8();
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn styling_preserves_unicode_and_literal_contents() {
        let source = r#"class Café { String s="return \"é\""; int n=12; }"#;
        let mut h = Highlighter::default();
        let painted = h.paint(source, true);
        assert!(painted.contains("\x1b[96mclass"));
        let plain = painted
            .replace("\x1b[96m", "")
            .replace("\x1b[92m", "")
            .replace("\x1b[93m", "")
            .replace("\x1b[0m", "");
        assert_eq!(plain, source);
    }
    #[test]
    fn maintains_comment_and_text_block_state_without_color() {
        let mut h = Highlighter::default();
        assert_eq!(h.paint("/*", false), "/*");
        assert_eq!(h.paint("return", true), "\x1b[90mreturn\x1b[0m");
        h.paint("*/ String s = \"\"\"", false);
        assert_eq!(h.paint("class", true), "\x1b[92mclass\x1b[0m");
        h.paint("\"\"\";", false);
        assert!(h.paint("return", true).contains("\x1b[96m"));
    }
}
