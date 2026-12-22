use crate::rule::{DomainMatcher, PathMatcher, RuleMatcher};
use crate::runtime::RuntimeConfig;
use indexmap::IndexMap;
use serde::{Deserialize, Serialize};
use snafu::ResultExt;
use std::net::SocketAddr;
use std::path::Path;

#[derive(Debug, snafu::Snafu)]
pub enum ParseConfigError {
    FileNotFound,
    NotFile,
    MissingUpstream,
    UpstreamNoServer,
    ReadFileError {
        source: std::io::Error,
    },
    #[snafu(visibility(pub(crate)))]
    ParseJsonError {
        source: serde_json::Error,
    },
    PathParseError,
    EmptyRule,
}

pub(crate) fn read_file(path: impl AsRef<Path>) -> Result<String, ParseConfigError> {
    let path = path.as_ref();
    if !path.exists() {
        return Err(ParseConfigError::FileNotFound);
    }
    if !path.is_file() {
        return Err(ParseConfigError::NotFile);
    }
    std::fs::read_to_string(path).context(ReadFileSnafu)
}
pub fn parse_config(content: String) -> Result<RuntimeConfig, ParseConfigError> {
    RuntimeConfig::parse_string(content)
}
#[derive(Debug, Serialize, Deserialize)]
pub(crate) struct RawConfig {
    pub(crate) routes: Vec<Route>,
    pub(crate) upstreams: IndexMap<String, RawUpstream>,
}

impl RawConfig {
    pub fn valid(&self) -> Result<(), ParseConfigError> {
        if self.routes.is_empty() {
            return Err(ParseConfigError::EmptyRule);
        }
        for route in &self.routes {
            if !route.path_prefix.starts_with('/') {
                return Err(ParseConfigError::PathParseError);
            }
        }
        Ok(())
    }
}

#[derive(Debug, Serialize, Deserialize)]
pub struct Route {
    host: String,
    path_prefix: String,
    pub(crate) upstream: String,
}

impl From<&Route> for RuleMatcher {
    fn from(route: &Route) -> Self {
        RuleMatcher {
            domain: if route.host.is_empty() {
                None
            } else {
                Some(DomainMatcher::exact(route.host.clone()))
            },
            method: None,
            path: if route.path_prefix == "/" {
                None
            } else {
                Some(PathMatcher::prefix(route.path_prefix.clone(), false))
            },
        }
    }
}

#[derive(Debug, Serialize, Deserialize)]
pub(crate) struct RawUpstream {
    pub(crate) servers: Vec<SocketAddr>,
}
