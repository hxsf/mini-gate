use snafu::ResultExt;
use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use tempfile::NamedTempFile;

/// Synchronous storage for the last published configuration.
/// The publisher validates the candidate and serializes writes.
pub(crate) trait ConfigStore: Send + Sync {
    fn load(&self) -> io::Result<String>;
    fn save(&self, content: &str) -> Result<(), SaveError>;
}

#[derive(Debug, snafu::Snafu)]
pub(crate) enum SaveError {
    #[snafu(transparent)]
    BeforeReplace { source: io::Error },
    /// The new file is visible on disk. Publishing the in-memory snapshot is up to the caller.
    #[snafu(display("configuration replaced but directory sync failed: {source}"))]
    AfterReplace { source: io::Error },
}

pub(crate) struct FileConfigStore {
    path: PathBuf,
}

impl FileConfigStore {
    pub(crate) fn new(path: impl Into<PathBuf>) -> Self {
        Self { path: path.into() }
    }
}

impl ConfigStore for FileConfigStore {
    fn load(&self) -> io::Result<String> {
        if !self.path.metadata()?.is_file() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "expected a config file",
            ));
        }
        fs::read_to_string(&self.path)
    }

    fn save(&self, content: &str) -> Result<(), SaveError> {
        // Follow the same target as load() when --config points at a symlink.
        let path = if self.path.is_symlink() {
            self.path.canonicalize()?
        } else {
            self.path.clone()
        };
        let dir = path
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or(Path::new("."));
        let directory = File::open(dir)?;
        let mut pending = NamedTempFile::new_in(dir)?;
        pending.write_all(content.as_bytes())?;
        match path.metadata() {
            Ok(meta) if meta.is_file() => pending.as_file().set_permissions(meta.permissions())?,
            Ok(_) => {
                return Err(
                    io::Error::new(io::ErrorKind::InvalidInput, "expected a config file").into(),
                );
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => (),
            Err(e) => return Err(e.into()),
        }
        pending.as_file().sync_all()?;
        pending.persist(path).map_err(io::Error::from)?;
        directory.sync_all().context(AfterReplaceSnafu)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn replace_and_reopen_preserves_source_text() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.json");
        let store = FileConfigStore::new(&path);
        let first = r#"{"routes":[{"host":"","path_prefix":"/","upstream":"web"}],"upstreams":{"web":{"servers":["127.0.0.1:8001"]}}}"#;
        store.save(first).unwrap();
        let previous = File::open(&path).unwrap();
        let next = first.replace("8001", "8002") + "\n";
        store.save(&next).unwrap();
        assert_eq!(io::read_to_string(previous).unwrap(), first);
        assert_eq!(FileConfigStore::new(path).load().unwrap(), next);
    }

    #[cfg(unix)]
    #[test]
    fn save_follows_config_link_and_keeps_permissions() {
        use std::os::unix::fs::{PermissionsExt, symlink};

        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("source");
        let link = dir.path().join("config");
        fs::write(&target, "old").unwrap();
        fs::set_permissions(&target, fs::Permissions::from_mode(0o640)).unwrap();
        symlink("source", &link).unwrap();
        FileConfigStore::new(&link).save("next").unwrap();
        assert!(link.is_symlink());
        assert_eq!(fs::read_to_string(&target).unwrap(), "next");
        assert_eq!(
            target.metadata().unwrap().permissions().mode() & 0o777,
            0o640
        );
    }
}
