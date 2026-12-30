//! Read class identity from the header and constant pool without invoking Java.
use anyhow::{bail, Context, Result};
use serde_json::{json, Value};

struct Reader<'a> {
    data: &'a [u8],
    pos: usize,
}

#[derive(Clone, Copy)]
enum Entity {
    Class,
    Field,
    Method,
}
fn modifiers(flags: u16, entity: Entity) -> Vec<&'static str> {
    let table: &[(u16, &str)] = match entity {
        Entity::Class => &[
            (1, "public"),
            (16, "final"),
            (32, "super"),
            (512, "interface"),
            (1024, "abstract"),
            (4096, "synthetic"),
            (8192, "annotation"),
            (16384, "enum"),
            (32768, "module"),
        ],
        Entity::Field => &[
            (1, "public"),
            (2, "private"),
            (4, "protected"),
            (8, "static"),
            (16, "final"),
            (64, "volatile"),
            (128, "transient"),
            (4096, "synthetic"),
            (16384, "enum"),
        ],
        Entity::Method => &[
            (1, "public"),
            (2, "private"),
            (4, "protected"),
            (8, "static"),
            (16, "final"),
            (32, "synchronized"),
            (64, "bridge"),
            (128, "varargs"),
            (256, "native"),
            (1024, "abstract"),
            (2048, "strict"),
            (4096, "synthetic"),
        ],
    };
    table
        .iter()
        .filter_map(|&(bit, name)| (flags & bit != 0).then_some(name))
        .collect()
}
impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8]> {
        let end = self.pos.checked_add(n).context("class offset overflow")?;
        let value = self
            .data
            .get(self.pos..end)
            .context("truncated class file")?;
        self.pos = end;
        Ok(value)
    }
    fn u8(&mut self) -> Result<u8> {
        Ok(self.take(1)?[0])
    }
    fn u16(&mut self) -> Result<u16> {
        let b = self.take(2)?;
        Ok(u16::from_be_bytes([b[0], b[1]]))
    }
    fn u32(&mut self) -> Result<u32> {
        let b = self.take(4)?;
        Ok(u32::from_be_bytes([b[0], b[1], b[2], b[3]]))
    }
}

fn utf8(strings: &[Option<String>], index: u16) -> Result<&str> {
    strings
        .get(usize::from(index))
        .and_then(Option::as_deref)
        .context("invalid UTF-8 reference")
}

fn attributes(r: &mut Reader<'_>, strings: &[Option<String>]) -> Result<Vec<String>> {
    let count = r.u16()?;
    let mut names = Vec::new();
    for _ in 0..count {
        let name = utf8(strings, r.u16()?)?.to_owned();
        let length = usize::try_from(r.u32()?).context("attribute too large")?;
        r.take(length)?;
        names.push(name);
    }
    Ok(names)
}

fn members(r: &mut Reader<'_>, strings: &[Option<String>], entity: Entity) -> Result<Vec<Value>> {
    let count = r.u16()?;
    let mut members = Vec::new();
    for _ in 0..count {
        let flags = r.u16()?;
        let name = utf8(strings, r.u16()?)?;
        let descriptor = utf8(strings, r.u16()?)?;
        let readable =
            crate::descriptor::describe(descriptor).context("invalid member descriptor")?;
        let names = attributes(r, strings)?;
        members.push(
            json!({"name":name,"descriptor":descriptor,"type":readable,"access_flags":flags,"modifiers":modifiers(flags,entity),"attributes":names}),
        );
    }
    Ok(members)
}
pub fn inspect(data: &[u8]) -> Result<Value> {
    let mut r = Reader { data, pos: 0 };
    if r.take(4)? != b"\xca\xfe\xba\xbe" {
        bail!("not a JVM class file");
    }
    let minor = r.u16()?;
    let major = r.u16()?;
    let count = usize::from(r.u16()?);
    if count == 0 {
        bail!("invalid constant pool count");
    }
    let mut strings = vec![None; count];
    let mut classes = vec![None; count];
    let mut i = 1;
    while i < count {
        match r.u8()? {
            1 => {
                let n = usize::from(r.u16()?);
                strings[i] = Some(
                    cesu8::from_java_cesu8(r.take(n)?)
                        .map_err(|_| anyhow::anyhow!("invalid modified UTF-8 constant"))?
                        .into_owned(),
                );
            }
            7 => classes[i] = Some(r.u16()?),
            8 | 16 | 19 | 20 => {
                r.take(2)?;
            }
            3 | 4 | 9 | 10 | 11 | 12 | 17 | 18 => {
                r.take(4)?;
            }
            5 | 6 => {
                r.take(8)?;
                i += 1;
                if i >= count {
                    bail!("wide constant exceeds the constant pool");
                }
            }
            15 => {
                r.take(3)?;
            }
            tag => bail!("unsupported constant pool tag {tag}"),
        }
        i += 1;
    }
    let name = |index: u16| -> Result<String> {
        let entry = classes
            .get(usize::from(index))
            .and_then(|x| *x)
            .context("invalid class reference")?;
        strings
            .get(usize::from(entry))
            .and_then(|x| x.as_ref())
            .cloned()
            .context("invalid class name")
    };
    let flags = r.u16()?;
    let this = r.u16()?;
    let super_class = r.u16()?;
    let n = r.u16()?;
    let mut interfaces = Vec::new();
    for _ in 0..n {
        interfaces.push(name(r.u16()?)?);
    }
    let fields = members(&mut r, &strings, Entity::Field).context("invalid field table")?;
    let methods = members(&mut r, &strings, Entity::Method).context("invalid method table")?;
    let attributes = attributes(&mut r, &strings).context("invalid class attributes")?;
    if r.pos != data.len() {
        bail!("unexpected bytes after class attributes");
    }
    Ok(
        json!({"name":name(this)?,"super":if super_class==0 {None}else{Some(name(super_class)?)},"major":major,"minor":minor,"access_flags":flags,"modifiers":modifiers(flags,Entity::Class),"interfaces":interfaces,"fields":fields,"methods":methods,"attributes":attributes}),
    )
}
#[cfg(test)]
mod tests {
    use super::*;
    fn fixture() -> Vec<u8> {
        let mut data = b"\xca\xfe\xba\xbe\x00\x00\x00\x41\x00\x05".to_vec();
        for (tag, bytes) in [
            (1, b"\x00\x01C".as_slice()),
            (7, b"\x00\x01"),
            (1, b"\x00\x10java/lang/Object"),
            (7, b"\x00\x03"),
        ] {
            data.push(tag);
            data.extend(bytes);
        }
        data.extend(b"\x00\x21\x00\x02\x00\x04\x00\x00");
        data.extend([0; 6]);
        data
    }
    #[test]
    fn reads_identity_and_rejects_every_truncated_prefix() {
        let data = fixture();
        let info = inspect(&data).unwrap();
        assert_eq!(info["name"], "C");
        assert_eq!(info["super"], "java/lang/Object");
        assert_eq!(info["major"], 65);
        for n in 0..data.len() {
            assert!(inspect(&data[..n]).is_err(), "prefix {n}");
        }
    }

    #[test]
    fn access_bits_are_decoded_in_their_member_context() {
        assert_eq!(modifiers(64, Entity::Field), vec!["volatile"]);
        assert_eq!(modifiers(64, Entity::Method), vec!["bridge"]);
        assert_eq!(modifiers(32, Entity::Class), vec!["super"]);
        assert_eq!(modifiers(32, Entity::Method), vec!["synchronized"]);
    }

    #[test]
    fn reads_member_tables_and_rejects_truncated_members() {
        let mut data = b"\xca\xfe\xba\xbe\x00\x00\x00\x41\x00\x09".to_vec();
        for (tag, bytes) in [
            (1, b"\x00\x01C".as_slice()),
            (7, b"\x00\x01"),
            (1, b"\x00\x10java/lang/Object"),
            (7, b"\x00\x03"),
            (1, b"\x00\x05value"),
            (1, b"\x00\x01I"),
            (1, b"\x00\x04read"),
            (1, b"\x00\x03()I"),
        ] {
            data.push(tag);
            data.extend(bytes);
        }
        data.extend(b"\x00\x21\x00\x02\x00\x04\x00\x00");
        data.extend(b"\x00\x01\x00\x02\x00\x05\x00\x06\x00\x00");
        data.extend(b"\x00\x01\x00\x01\x00\x07\x00\x08\x00\x00\x00\x00");
        let info = inspect(&data).unwrap();
        assert_eq!(info["fields"][0]["name"], "value");
        assert_eq!(info["methods"][0]["descriptor"], "()I");
        for n in 0..data.len() {
            assert!(inspect(&data[..n]).is_err(), "prefix {n}");
        }
    }
}
