use anyhow::{Context, Result};
use std::{collections::BTreeSet, fs::File, path::Path};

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
