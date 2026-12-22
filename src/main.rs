use crate::config::ParseConfigError;
use crate::store::{ConfigStore, FileConfigStore};
use clap::Parser;
use gateway::Gateway;
use pingora::prelude::*;
use snafu::ResultExt;
use std::path::PathBuf;
use tracing::debug;

mod api;
mod config;
mod context;
mod gateway;
mod rule;
mod runtime;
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
}

#[derive(Debug, snafu::Snafu)]
enum AppError {
    #[snafu(display("cannot load config {}: {source}", path.display()))]
    ConfigIo {
        path: PathBuf,
        source: std::io::Error,
    },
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
    let mut service = http_proxy_service(&server.configuration, Gateway::with_raw_config(content)?);
    service.add_tcp("127.0.0.1:8080");
    server.add_service(service);
    server.run_forever()
}
