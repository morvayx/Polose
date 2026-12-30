//! Decode JVM field and method descriptor syntax without resolving classes.
use anyhow::{bail, Context, Result};

struct Cursor<'a> {
    text: &'a str,
    pos: usize,
}
impl Cursor<'_> {
    fn ty(&mut self, allow_void: bool) -> Result<String> {
        let start = self.pos;
        while self.text.as_bytes().get(self.pos) == Some(&b'[') {
            self.pos += 1;
        }
        let dimensions = self.pos - start;
        if dimensions > 255 {
            bail!("array has more than 255 dimensions");
        }
        let tag = *self
            .text
            .as_bytes()
            .get(self.pos)
            .context("missing descriptor type")?;
        self.pos += 1;
        let name = match tag {
            b'B' => "byte".into(),
            b'C' => "char".into(),
            b'D' => "double".into(),
            b'F' => "float".into(),
            b'I' => "int".into(),
            b'J' => "long".into(),
            b'S' => "short".into(),
            b'Z' => "boolean".into(),
            b'V' if allow_void && dimensions == 0 => "void".into(),
            b'L' => {
                let tail = &self.text[self.pos..];
                let length = tail.find(';').context("unterminated object type")?;
                let name = &tail[..length];
                if name.is_empty()
                    || name.contains(['[', '(', ')', '.'])
                    || name.split('/').any(str::is_empty)
                {
                    bail!("invalid object name");
                }
                self.pos += length + 1;
                name.replace('/', ".")
            }
            _ => bail!("invalid descriptor type at byte {}", self.pos - 1),
        };
        Ok(format!("{name}{}", "[]".repeat(dimensions)))
    }
}
pub fn describe(text: &str) -> Result<String> {
    let mut cursor = Cursor { text, pos: 0 };
    let description = if text.starts_with('(') {
        cursor.pos = 1;
        let mut args = Vec::new();
        while cursor.text.as_bytes().get(cursor.pos) != Some(&b')') {
            args.push(cursor.ty(false)?);
        }
        cursor.pos += 1;
        let result = cursor.ty(true)?;
        format!("({}) -> {result}", args.join(", "))
    } else {
        cursor.ty(false)?
    };
    if cursor.pos != text.len() {
        bail!("unexpected bytes after descriptor");
    }
    Ok(description)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn decodes_arrays_objects_and_method_arguments() {
        assert_eq!(
            describe("([[ILjava/lang/String;J)Z").unwrap(),
            "(int[][], java.lang.String, long) -> boolean"
        );
        assert_eq!(describe("()V").unwrap(), "() -> void");
        assert_eq!(describe("[Lpkg/Ünicode;").unwrap(), "pkg.Ünicode[]");
    }
    #[test]
    fn rejects_incomplete_or_invalid_syntax_without_panicking() {
        for text in [
            "", "(", "(V)V", "[V", "L;", "Lx", "L/x;", "Lx//y;", "II", "()VI",
        ] {
            assert!(describe(text).is_err(), "{text}");
        }
    }
}
