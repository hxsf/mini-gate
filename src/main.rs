use crate::admin::AdminService;
use crate::background::Manager;
use crate::background::config::ConfigError;
use crate::rawconfig::ParseConfigError;
use crate::store::FileConfigStore;
use background::config::ConfigManager;
use clap::Parser;
use gateway::Gateway;
use pingora::prelude::*;
use pingora::services::listening::Service;
use std::net::SocketAddr;
use std::path::PathBuf;
use snafu::ResultExt;
use tracing::debug;

mod admin;
mod api;
mod background;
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
    #[snafu(visibility(pub))]
    PingoraError { source: pingora::Error },
    #[snafu(transparent)]
    ConfigError { source: ConfigError },
}
fn main() -> Result<(), AppError> {
    tracing_subscriber::fmt::init();

    let args = Args::parse();

    let path = args.root_dir.join(&args.config);
    let store = FileConfigStore::new(&path);

    debug!(path = %path.display(), "config loaded");
    let config_manager = ConfigManager::new(store)?;

    let (manager, cmd_sender) = Manager::new(config_manager);

    let mut server = Server::new(None).map_err(|e| *e).context(PingoraSnafu)?;
    server.bootstrap();

    if let Some(admin) = args.admin {
        let mut service = Service::new(
            "admin".to_owned(),
            AdminService::new(cmd_sender, manager.subscribe_config()),
        );
        service.add_tcp(admin.to_string().as_str());
        server.add_service(service);
    }

    let mut service = http_proxy_service(&server.configuration, Gateway::with_config_manager(manager.subscribe_config()));
    service.add_tcp("127.0.0.1:8080");
    server.add_service(service);

    server.run_forever()
}
