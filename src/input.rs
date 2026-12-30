use anyhow::{bail, Context, Result};
use std::{fs, path::Path};

pub fn read(path: &Path) -> Result<String> {
    decode(&fs::read(path).with_context(|| format!("cannot read {}", path.display()))?)
        .with_context(|| format!("cannot decode {}", path.display()))
}

fn decode(bytes: &[u8]) -> Result<String> {
    if bytes.starts_with(&[0xff, 0xfe]) || bytes.starts_with(&[0xfe, 0xff]) {
        let little = bytes[0] == 0xff;
        let bytes = &bytes[2..];
        if !bytes.len().is_multiple_of(2) {
            bail!("UTF-16 input has an incomplete code unit");
        }
        let words: Vec<u16> = bytes
            .chunks_exact(2)
            .map(|chunk| {
                let pair = [chunk[0], chunk[1]];
                if little {
                    u16::from_le_bytes(pair)
                } else {
                    u16::from_be_bytes(pair)
                }
            })
            .collect();
        return String::from_utf16(&words).context("invalid UTF-16 input");
    }
    String::from_utf8(
        bytes
            .strip_prefix(&[0xef, 0xbb, 0xbf])
            .unwrap_or(bytes)
            .to_vec(),
    )
    .context("expected UTF-8 or UTF-16 with a byte order mark")
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reads_both_utf16_orders_without_replacing_characters() {
        let text = "class Cafe { String s = \"İ🎨\"; }\r\n";
        for little in [false, true] {
            let mut bytes = if little {
                vec![0xff, 0xfe]
            } else {
                vec![0xfe, 0xff]
            };
            for word in text.encode_utf16() {
                bytes.extend(if little {
                    word.to_le_bytes()
                } else {
                    word.to_be_bytes()
                });
            }
            assert_eq!(decode(&bytes).unwrap(), text);
        }
        assert!(decode(&[0xff, 0xfe, 0x00, 0xd8]).is_err());
        assert!(decode(&[0xff, 0xfe, 0]).is_err());
        assert_eq!(decode(b"\xef\xbb\xbfclass C{}").unwrap(), "class C{}");
    }
}
