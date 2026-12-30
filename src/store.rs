use crate::rawconfig::RawConfig;
use snafu::ResultExt;
use std::fs::{self, File};
use std::io::{self, BufWriter, Write};
use std::path::{Path, PathBuf};
use tempfile::NamedTempFile;

/// Synchronous storage for the last published configuration.
/// The publisher validates the candidate and serializes writes.
pub(crate) trait ConfigStore: Send + Sync {
    fn load(&self) -> Result<RawConfig, LoadError>;
    fn save(&self, config: &RawConfig) -> Result<(), SaveError>;
}

#[derive(Debug, snafu::Snafu)]
pub(crate) enum LoadError {
    #[snafu(transparent)]
    Io { source: io::Error },
    #[snafu(display("invalid JSON configuration: {source}"))]
    DecodeJson { source: serde_json::Error },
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
    fn load(&self) -> Result<RawConfig, LoadError> {
        if !self.path.metadata()?.is_file() {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, "expected a config file").into());
        }
        let bytes = fs::read(&self.path)?;
        serde_json::from_slice(&bytes).context(DecodeJsonSnafu)
    }

    fn save(&self, config: &RawConfig) -> Result<(), SaveError> {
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
        {
            let mut writer = BufWriter::new(&mut pending);
            serde_json::to_writer_pretty(&mut writer, config).map_err(io::Error::from)?;
            writer.write_all(b"\n")?;
            writer.flush()?;
        }
        match path.metadata() {
            Ok(meta) if meta.is_file() => pending.as_file().set_permissions(meta.permissions())?,
            Ok(_) => {
                return Err(io::Error::new(io::ErrorKind::InvalidInput, "expected a config file").into());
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

    const CONFIG: &str = r#"{
        "routes": [{"host": "", "path_prefix": "/", "upstream": "web"}],
        "upstreams": {"web": {"servers": ["127.0.0.1:8001"]}}
    }"#;

    #[test]
    fn replace_and_reopen_round_trips_config() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.json");
        let store = FileConfigStore::new(&path);
        fs::write(&path, CONFIG).unwrap();
        let mut config = store.load().unwrap();
        let previous = File::open(&path).unwrap();
        config.upstreams["web"].servers[0].set_port(8002);
        store.save(&config).unwrap();

        assert_eq!(io::read_to_string(previous).unwrap(), CONFIG);
        let reloaded = FileConfigStore::new(path).load().unwrap();
        assert_eq!(
            serde_json::to_value(reloaded).unwrap(),
            serde_json::to_value(config).unwrap()
        );
    }

    #[test]
    fn load_distinguishes_missing_file_from_invalid_config() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.json");
        let store = FileConfigStore::new(&path);
        assert!(matches!(store.load(), Err(LoadError::Io { .. })));
        fs::write(&path, CONFIG.replace("127.0.0.1:8001", "invalid-address")).unwrap();
        assert!(matches!(store.load(), Err(LoadError::DecodeJson { .. })));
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
        let config = serde_json::from_str(CONFIG).unwrap();
        FileConfigStore::new(&link).save(&config).unwrap();
        assert!(link.is_symlink());
        let loaded = FileConfigStore::new(&target).load().unwrap();
        assert_eq!(loaded.upstreams["web"].servers[0].port(), 8001);
        assert_eq!(target.metadata().unwrap().permissions().mode() & 0o777, 0o640);
    }
}
