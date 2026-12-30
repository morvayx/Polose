//! Collect decompiler labels while ignoring comments and Java literals.
#[derive(Default)]
enum Mode {
    #[default]
    Code,
    Comment,
    TextBlock,
}

pub fn collect(text: &str) -> Vec<(usize, String)> {
    let mut mode = Mode::Code;
    let mut found = Vec::new();
    for (line_number, line) in text.lines().enumerate() {
        let mut code = String::new();
        let mut pos = 0;
        let mut quote = None;
        while pos < line.len() {
            let tail = &line[pos..];
            let c = tail.chars().next().unwrap();
            match mode {
                Mode::Comment => {
                    if tail.starts_with("*/") {
                        mode = Mode::Code;
                        pos += 2;
                    } else {
                        pos += c.len_utf8();
                    }
                }
                Mode::TextBlock => {
                    if c == '\\' {
                        pos += 1;
                        if pos < line.len() {
                            pos += line[pos..].chars().next().unwrap().len_utf8();
                        }
                    } else if tail.starts_with("\"\"\"") {
                        mode = Mode::Code;
                        pos += 3;
                    } else {
                        pos += c.len_utf8();
                    }
                }
                Mode::Code => {
                    if quote.is_some() {
                        if c == '\\' {
                            pos += 1;
                            if pos < line.len() {
                                pos += line[pos..].chars().next().unwrap().len_utf8();
                            }
                            continue;
                        }
                        if quote == Some(c) {
                            quote = None;
                        }
                    } else if tail.starts_with("//") {
                        break;
                    } else if tail.starts_with("/*") {
                        mode = Mode::Comment;
                        pos += 2;
                        continue;
                    } else if tail.starts_with("\"\"\"") {
                        mode = Mode::TextBlock;
                        pos += 3;
                        continue;
                    } else if matches!(c, '"' | '\'') {
                        quote = Some(c);
                        code.push(' ');
                    } else {
                        code.push(c);
                    }
                    pos += c.len_utf8();
                }
            }
        }
        if let Some((name, rest)) = code.trim().split_once(':') {
            let valid = name
                .chars()
                .next()
                .is_some_and(|c| c.is_alphabetic() || c == '_' || c == '$')
                && name
                    .chars()
                    .all(|c| c.is_alphanumeric() || c == '_' || c == '$')
                && !matches!(name, "case" | "default");
            if valid && matches!(rest.trim(), "" | "{") {
                found.push((line_number + 1, name.into()));
            }
        }
    }
    found
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn labels_in_comments_and_literals_do_not_appear() {
        let input="block128: {\n// fake:\nString s=\"\"\"\nlbl9:\n\"\"\";\n/* hidden:\n*/\nlbl54:\nbreak block128;\n}";
        assert_eq!(
            collect(input),
            vec![(1, "block128".into()), (8, "lbl54".into())]
        );
    }
}
