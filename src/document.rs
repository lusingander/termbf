use std::{
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
};

use tempfile::NamedTempFile;

/// Last opened or saved source, independent of the VM and any editor draft.
pub struct Document {
    pub name: String,
    pub path: Option<PathBuf>,
    pub saved: String,
}

impl Document {
    pub fn detached(name: &str, source: &str) -> Self {
        Self {
            name: name.into(),
            path: None,
            saved: source.into(),
        }
    }

    fn file(path: PathBuf, saved: String) -> Self {
        let name = path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .chars()
            .filter(|c| !c.is_control())
            .collect();
        Self {
            name,
            path: Some(path),
            saved,
        }
    }

    pub fn open(path: PathBuf) -> io::Result<Self> {
        if !fs::metadata(&path)?.is_file() {
            return Err(io::Error::other("Expected a regular file"));
        }
        let source = fs::read_to_string(&path)?;
        Ok(Self::file(path, source))
    }

    pub fn save(path: &Path, text: &str, overwrite: bool) -> io::Result<Self> {
        // Stage beside the destination so a failed write cannot truncate it.
        let parent = path
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or(Path::new("."));
        let mut file = NamedTempFile::new_in(parent)?;
        file.write_all(text.as_bytes())?;
        if overwrite {
            let metadata = fs::symlink_metadata(path)?;
            if !metadata.is_file() || metadata.permissions().readonly() {
                return Err(io::Error::other("Expected a writable regular file"));
            }
            file.as_file().set_permissions(metadata.permissions())?;
            file.as_file().sync_all()?;
            file.persist(path)?;
        } else {
            file.as_file().sync_all()?;
            file.persist_noclobber(path)?;
        }
        Ok(Self::file(path.to_owned(), text.to_owned()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn replacing_an_existing_file_requires_explicit_overwrite() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("語.bf");
        let doc = Document::save(&path, "語\r\n+", false).unwrap();
        assert_eq!(doc.name, "語.bf");
        assert!(Document::save(&path, "-", false).is_err());
        assert_eq!(Document::open(path.clone()).unwrap().saved, doc.saved);
        Document::save(&path, "-", true).unwrap();
        assert_eq!(fs::read_to_string(path).unwrap(), "-");
        assert!(Document::save(dir.path(), "+", true).is_err());
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
    }
}
