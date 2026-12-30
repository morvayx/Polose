//! Line-oriented layout for Java and incomplete decompiler output.
//! Delimiters in comments and literals never change the nesting level.
use std::fmt::Write;

#[derive(Default, PartialEq, Clone, Copy)]
enum Mode {
    #[default]
    Java,
    Comment,
    TextBlock,
}

#[derive(Default)]
pub struct Listing {
    pub text: String,
    pub blocks: usize,
    pub unmatched: usize,
    pub depth: usize,
}

#[derive(Default)]
struct Layout {
    mode: Mode,
    braces: Vec<bool>, // Each scope records whether it contains an unbraced case.
    parens: Vec<usize>,
    result: Listing,
    width: usize,
    newline: &'static str,
}

impl Layout {
    fn emit(&mut self, raw: &str, verbatim: bool) {
        let s = raw.trim();
        if s.is_empty() && !verbatim {
            return;
        }
        let is_case = !verbatim
            && (s.starts_with("case ") || s.starts_with("default:") || s.starts_with("default ->"));
        if !verbatim && s.starts_with('}') {
            if self.braces.pop().is_none() {
                self.result.unmatched += 1;
            }
        } else if is_case {
            if let Some(case) = self.braces.last_mut() {
                *case = false;
            }
        }

        let continuation = self.parens.last() == Some(&self.braces.len()) && !s.starts_with(')');
        let depth = self.braces.len()
            + self.braces.iter().filter(|&&x| x).count()
            + usize::from(continuation);
        if verbatim {
            self.result.text.push_str(raw);
        } else {
            let padding = depth.min(128) * self.width;
            write!(self.result.text, "{:padding$}{s}", "").unwrap();
        }
        self.result.text.push_str(self.newline);
        if is_case && s.ends_with(':') {
            if let Some(case) = self.braces.last_mut() {
                *case = true;
            }
        }
    }

    fn line(&mut self, raw: &str) {
        let mut verbatim = self.mode != Mode::Java;
        let raw = if self.mode == Mode::Comment && raw.trim_start().starts_with('*') {
            let padding = self.braces.len().min(128) * self.width + 1;
            write!(self.result.text, "{:padding$}", "").unwrap();
            raw.trim_start()
        } else {
            raw
        };
        if raw.trim().is_empty() && !verbatim {
            self.result.text.push_str(self.newline);
            return;
        }
        let bytes = raw.as_bytes();
        let mut start = 0;
        let mut i = 0;
        let mut quote = None;
        let mut pending = false;
        let mut opened = false;
        let mut parens = self.parens.clone();

        // A cut is deferred so that trailing comments and closing punctuation
        // stay on the line they describe.
        while i < bytes.len() {
            let c = bytes[i];
            let rest = &bytes[i..];
            if self.mode == Mode::Comment {
                if rest.starts_with(b"*/") {
                    self.mode = Mode::Java;
                    i += 2;
                } else {
                    i += 1;
                }
                continue;
            }
            if self.mode == Mode::TextBlock || quote.is_some() {
                if c == b'\\' {
                    i += 2;
                    continue;
                }
                if self.mode == Mode::TextBlock && rest.starts_with(b"\"\"\"") {
                    self.mode = Mode::Java;
                    i += 3;
                    continue;
                }
                if quote == Some(c) {
                    quote = None;
                }
                i += 1;
                continue;
            }
            if c.is_ascii_whitespace() {
                i += 1;
                continue;
            }
            if rest.starts_with(b"//") {
                break;
            }
            if rest.starts_with(b"/*") {
                self.mode = Mode::Comment;
                i += 2;
                continue;
            }
            let join = matches!(c, b';' | b',' | b')' | b']' | b'.')
                || [b"else".as_slice(), b"catch", b"finally", b"while"]
                    .iter()
                    .any(|word| rest.starts_with(word) && raw[start..i].trim_end().ends_with('}'));
            if (pending && !join) || (c == b'}' && !raw[start..i].trim().is_empty()) {
                self.emit(&raw[start..i], verbatim);
                self.parens.clone_from(&parens);
                if opened {
                    self.open();
                    opened = false;
                }
                start = i;
                verbatim = false;
            }
            pending = false;
            match c {
                b'"' if rest.starts_with(b"\"\"\"") => {
                    self.mode = Mode::TextBlock;
                    i += 2;
                }
                b'"' | b'\'' => quote = Some(c),
                b'(' => parens.push(self.braces.len()),
                b')' => {
                    parens.pop();
                }
                b'{' => {
                    opened = true;
                    pending = true;
                }
                b'}' => pending = true,
                b';' => pending = parens.last() != Some(&self.braces.len()),
                b':' => {
                    let prefix = raw[start..i].trim();
                    pending = (prefix.starts_with("case ") || prefix == "default")
                        && !prefix.contains('?')
                        && !rest.starts_with(b"::")
                        && !raw[start..i].ends_with(':')
                        && !raw[i + 1..].trim_start().starts_with('{');
                }
                _ => {}
            }
            i += 1;
        }
        self.emit(&raw[start..], verbatim);
        self.parens = parens;
        if opened {
            self.open();
        }
    }

    fn open(&mut self) {
        self.braces.push(false);
        self.result.blocks += 1;
        self.result.depth = self.result.depth.max(self.braces.len());
    }
}

pub fn format(text: &str, width: usize) -> Listing {
    let mut layout = Layout {
        width,
        newline: if text.contains("\r\n") { "\r\n" } else { "\n" },
        ..Layout::default()
    };
    for line in text.lines() {
        layout.line(line);
    }
    layout.result.unmatched += layout.braces.len();
    layout.result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn switch_labels_and_decompiler_blocks() {
        let input =
            "block8: {\nswitch(n){case 1: go();break;default: { stop(); }}\nlbl9:\n** GOTO lbl9";
        let out = format(input, 2);
        assert_eq!(out.unmatched, 1);
        assert!(out
            .text
            .contains("    case 1:\n      go();\n      break;\n    default: {\n      stop();"));
        assert!(out.text.ends_with("  lbl9:\n  ** GOTO lbl9\n"));
        assert_eq!(format(&out.text, 2).text, out.text);
    }

    #[test]
    fn literal_contents_and_loop_headers_are_preserved() {
        let input = "for(int i=0;i<3;i++){print(\"};{\"); /* } */}\r\n";
        let out = format(input, 4);
        assert_eq!(
            out.text,
            "for(int i=0;i<3;i++){\r\n    print(\"};{\"); /* } */\r\n}\r\n"
        );
        assert_eq!(out.unmatched, 0);
    }

    #[test]
    fn multiline_comment_cannot_close_a_method() {
        let out = format("void run() {\n/*\n}\n*/\ncall();\n}", 4);
        assert_eq!(out.unmatched, 0);
        assert!(out.text.contains("\n    call();"));
    }

    #[test]
    fn preserves_text_block_whitespace() {
        let input = "class C {\nString s = \"\"\"\n   a }  \n\n  \"\"\";\n}";
        assert!(format(input, 4).text.contains("\n   a }  \n\n  \"\"\";\n"));
    }
}
