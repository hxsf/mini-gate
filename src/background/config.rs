use crate::background::config::ConfigError::Outdated;
use crate::config::Config;
use crate::rawconfig::ParseConfigError;
use crate::snapshot::Revision;
use crate::store::{ConfigStore, LoadError, SaveError};
use parking_lot::Mutex;
use std::sync::Arc;
use tokio::sync::watch;

pub struct ConfigManager<Store> {
    pub(super) publisher: watch::Sender<Arc<Config>>,
    store: Store,
    write_lock: Mutex<()>,
}

#[derive(Debug, snafu::Snafu)]
pub enum ConfigError {
    #[snafu(transparent)]
    Load { source: LoadError },
    #[snafu(transparent)]
    ParseConfig { source: ParseConfigError },
    #[snafu(transparent)]
    SaveError { source: SaveError },
    #[snafu(display("config updated before request, current revision: `{}`", current))]
    Outdated { current: Revision },
}

impl<S> ConfigManager<S> {
    pub fn new(store: S) -> Result<Self, ConfigError>
    where
        S: ConfigStore,
    {
        let config = Config::from_raw(store.load()?)?;
        Ok(Self::new_with_config(config, store))
    }
    pub fn new_with_config(config: Config, store: S) -> Self {
        let (publisher, _) = watch::channel(Arc::new(config));

        Self {
            publisher,
            store,
            write_lock: Mutex::new(()),
        }
    }
    pub fn subscribe(&self) -> watch::Receiver<Arc<Config>> {
        self.publisher.subscribe()
    }
    pub fn parse_string(content: String, store: S) -> Result<Self, ParseConfigError> {
        let c = Config::parse_string(content)?;
        Ok(Self::new_with_config(c, store))
    }
    pub fn update(&self, old: &Revision, config_snapshot: Config) -> Result<Revision, ConfigError>
    where
        S: ConfigStore,
    {
        let _lock = self.write_lock.lock();
        let current = &self.publisher.borrow().snapshot.revision;
        if current != old {
            return Err(Outdated {
                current: current.clone(),
            });
        }
        let current = config_snapshot.snapshot.revision.clone();
        self.store.save(&config_snapshot.snapshot.config)?;
        Ok(current)
    }
}
