use crate::background::{Command, ManagerCommand};
use crate::background::config::ConfigManager;
use crate::config::Config;
use pingora::server::{ListenFds, ShutdownWatch};
use pingora::services::Service;
use std::sync::Arc;
use tokio::sync::watch;
use crate::store::ConfigStore;

pub struct Manager<Store> {
    pub(crate) config_manager: ConfigManager<Store>,
    rx: tokio::sync::mpsc::Receiver<ManagerCommand>,
}

impl<Store> Manager<Store> {
    pub fn new(config_manager: ConfigManager<Store>) -> (Self, tokio::sync::mpsc::Sender<ManagerCommand>) {
        let (tx, rx) = tokio::sync::mpsc::channel(8);
        (Self { config_manager, rx }, tx)
    }
    pub fn subscribe_config(&self) -> watch::Receiver<Arc<Config>> {
        self.config_manager.subscribe()
    }
}

#[async_trait::async_trait]
impl<T: ConfigStore> Service for Manager<T> {
    async fn start_service(&mut self, _fds: Option<ListenFds>, mut shutdown: ShutdownWatch, _listeners_per_fd: usize) {
        loop {
            tokio::select! {
                v = self.rx.recv() => {
                    if let Some(cmd) = v {
                        cmd.execute(self);
                    }
                }
                _ = shutdown.changed() => {
                    return;
                }
            }
        }
    }
    fn name(&self) -> &str {
        "Manager"
    }

    fn threads(&self) -> Option<usize> {
        Some(1)
    }

    fn listen_addresses(&self) -> Option<Vec<String>> {
        Some(Vec::with_capacity(0))
    }
}
