//! Publish completed output without exposing a partially written destination.
use anyhow::{Context, Result};
use std::{io::Write, path::Path};

pub fn save(path: &Path, text: &str) -> Result<()> {
    let directory = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let mut staging = tempfile::NamedTempFile::new_in(directory)
        .with_context(|| format!("cannot stage output beside {}", path.display()))?;
    staging
        .write_all(text.as_bytes())
        .context("cannot write complete output")?;
    staging.flush().context("cannot flush output")?;
    staging
        .persist_noclobber(path)
        .map_err(|error| error.error)
        .with_context(|| {
            format!(
                "cannot create {} (use --out with a new filename)",
                path.display()
            )
        })?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn only_publishes_complete_output_and_preserves_existing_files() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("result.java");
        save(&path, "class C {}\n").unwrap();
        assert!(save(&path, "replacement").is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), "class C {}\n");
        assert_eq!(fs::read_dir(directory.path()).unwrap().count(), 1);
    }

    #[test]
    fn failure_does_not_leave_a_partial_destination() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("missing/result.java");
        assert!(save(&path, "class C {}\n").is_err());
        assert!(!path.exists());
        assert_eq!(fs::read_dir(directory.path()).unwrap().count(), 0);
    }
}
