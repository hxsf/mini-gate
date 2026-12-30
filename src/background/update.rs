use crate::background::config::ConfigError;
use crate::background::{Command, Manager};
use crate::config::Config;
use crate::snapshot::Revision;
use crate::store::ConfigStore;
use tokio::sync::oneshot;

pub struct UpdateConfig {
    pub(crate) expected: Revision,
    pub(crate) config: Config,
    pub(crate) handle: oneshot::Sender<Result<Revision, ConfigError>>,
}

#[async_trait::async_trait]
impl Command for UpdateConfig {
    async fn execute<S: ConfigStore>(self, manager: &mut Manager<S>) {
        let revision = manager.config_manager.update(&self.expected, self.config);
        let _ = self.handle.send(revision);
    }
}
