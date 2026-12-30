use anyhow::{Context, Result};
use std::{collections::BTreeSet, fs::File, io::Read, path::Path};

pub fn read_class(path: &Path, class: &str) -> Result<Vec<u8>> {
    if !classes(path)?.iter().any(|name| name == class) {
        anyhow::bail!("class {class} is not present in this JAR");
    }
    let mut archive = zip::ZipArchive::new(File::open(path)?)?;
    let entry = archive.by_name(&format!("{}.class", class.replace('.', "/")))?;
    const LIMIT: u64 = 64 * 1024 * 1024;
    if entry.size() > LIMIT {
        anyhow::bail!("class entry exceeds the 64 MiB inspection limit");
    }
    let mut bytes = Vec::new();
    entry.take(LIMIT + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > LIMIT {
        anyhow::bail!("class entry exceeds the 64 MiB inspection limit");
    }
    Ok(bytes)
}

pub fn classes(path: &Path) -> Result<Vec<String>> {
    let archive = zip::ZipArchive::new(File::open(path)?)
        .with_context(|| format!("cannot read JAR {}", path.display()))?;
    let mut names = BTreeSet::new();
    for entry in archive.file_names() {
        let name = entry.context("invalid archive entry name")?;
        if name.starts_with("META-INF/") || name == "module-info.class" {
            continue;
        }
        if let Some(stem) = name.strip_suffix(".class") {
            if !stem.is_empty() {
                names.insert(stem.replace('/', "."));
            }
        }
    }
    Ok(names.into_iter().collect())
}
#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    #[test]
    fn reads_a_compressed_class_in_memory_without_extracting() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("sample.jar");
        let mut writer = zip::ZipWriter::new(File::create(&path).unwrap());
        writer
            .start_file(
                "pkg/C.class",
                zip::write::SimpleFileOptions::default()
                    .compression_method(zip::CompressionMethod::Deflated),
            )
            .unwrap();
        writer.write_all(b"class fixture").unwrap();
        writer.finish().unwrap();
        assert_eq!(read_class(&path, "pkg.C").unwrap(), b"class fixture");
        assert!(read_class(&path, "pkg.Missing").is_err());
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
    }
    #[test]
    fn lists_classes_without_extracting_archive_entries() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("sample.jar");
        let mut zip = zip::ZipWriter::new(File::create(&path).unwrap());
        for name in [
            "pkg/Z.class",
            "pkg/A$Inner.class",
            "module-info.class",
            "META-INF/versions/21/pkg/Z.class",
            "notes.txt",
        ] {
            zip.start_file(name, zip::write::SimpleFileOptions::default())
                .unwrap();
            zip.write_all(b"fixture").unwrap();
        }
        zip.finish().unwrap();
        assert_eq!(classes(&path).unwrap(), vec!["pkg.A$Inner", "pkg.Z"]);
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
    }
}
