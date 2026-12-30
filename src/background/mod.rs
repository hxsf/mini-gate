pub mod config;
mod manager;
pub(crate) mod update;

use crate::background::update::UpdateConfig;
use crate::store::ConfigStore;
pub use manager::Manager;

#[async_trait::async_trait]
#[enum_dispatch::enum_dispatch]
pub trait Command {
    async fn execute<S: ConfigStore>(self, manager: &mut Manager<S>);
}

#[enum_dispatch::enum_dispatch(Command)]
pub enum ManagerCommand {
    UpdateConfig,
}
