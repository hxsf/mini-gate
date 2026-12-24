use crate::admin::AdminService;
use crate::config::ConfigManager;
use crate::rawconfig::ParseConfigError;
use crate::store::{ConfigStore, FileConfigStore};
use clap::Parser;
use gateway::Gateway;
use pingora::prelude::*;
use pingora::services::listening::Service;
use snafu::ResultExt;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;
use tracing::debug;

mod admin;
mod api;
mod config;
mod context;
mod gateway;
mod rawconfig;
mod rule;
mod runtime;
mod snapshot;
mod store;
mod upstream;

#[derive(clap::Parser, Debug)]
struct Args {
    /// Configuration file, relative to --root-dir unless absolute.
    #[arg(short, long, value_name = "FILE")]
    config: PathBuf,

    /// Base directory for relative file paths.
    #[arg(short = 'd', long, default_value = ".", value_name = "DIR")]
    root_dir: PathBuf,

    #[arg(short = 'a', long, value_name = "ADDRESS")]
    admin: Option<SocketAddr>,
}

#[derive(Debug, snafu::Snafu)]
enum AppError {
    #[snafu(display("cannot load config {}: {source}", path.display()))]
    ConfigIo { path: PathBuf, source: std::io::Error },
    #[snafu(transparent)]
    ParseError { source: ParseConfigError },
    #[snafu(transparent)]
    PingoraError { source: pingora::Error },
}
fn main() -> Result<(), AppError> {
    tracing_subscriber::fmt::init();

    let args = Args::parse();

    let path = args.root_dir.join(&args.config);
    let store = FileConfigStore::new(&path);
    let content = store.load().context(ConfigIoSnafu { path: &path })?;
    debug!(path = %path.display(), "config loaded");
    let mut server = Server::new(None).map_err(|e| *e)?;
    server.bootstrap();
    let config_manager = Arc::new(ConfigManager::parse_string(content)?);

    if let Some(admin) = args.admin {
        let store = FileConfigStore::new(&args.root_dir);
        let mut service = Service::new("admin".to_owned(), AdminService::new(config_manager.clone(), store));
        service.add_tcp(admin.to_string().as_str());
        server.add_service(service);
    }

    let mut service = http_proxy_service(&server.configuration, Gateway::with_config_manager(config_manager));
    service.add_tcp("127.0.0.1:8080");
    server.add_service(service);

    server.run_forever()
}
