use crate::config::{ParseConfigError, read_file};
use clap::Parser;
use gateway::Gateway;
use pingora::prelude::*;
use tracing::debug;

mod config;
mod context;
mod gateway;
mod rule;
mod runtime;
mod upstream;

#[derive(clap::Parser, Debug)]
struct Args {
    #[clap(short, long)]
    config: String,
}

#[derive(Debug, snafu::Snafu)]
enum AppError {
    #[snafu(transparent)]
    ParseError { source: ParseConfigError },
    #[snafu(transparent)]
    PingoraError { source: pingora::Error },
}
fn main() -> Result<(), AppError> {
    tracing_subscriber::fmt::init();

    let args = Args::parse();

    let content = read_file(&args.config)?;
    debug!("config loaded: {}", &content);
    let mut server = Server::new(None).map_err(|e| *e)?;
    server.bootstrap();
    let mut service = http_proxy_service(&server.configuration, Gateway::with_raw_config(content)?);
    service.add_tcp("127.0.0.1:8080");
    server.add_service(service);
    server.run_forever()
}
