use crate::config::Config;
use crate::rule::{DomainMatcher, PathMatcher, RuleMatcher};
use indexmap::IndexMap;
use serde::{Deserialize, Serialize};
use std::net::SocketAddr;

#[derive(Debug, snafu::Snafu)]
pub enum ParseConfigError {
    MissingUpstream,
    UpstreamNoServer,
    #[snafu(visibility(pub(crate)))]
    ParseJsonError {
        source: serde_json::Error,
    },
    PathParseError,
    EmptyRule,
    #[snafu(visibility(pub(crate)))]
    SerdeJsonError {
        source: serde_json::Error,
    },
}

pub fn parse_config(content: String) -> Result<Config, ParseConfigError> {
    Config::parse_string(content)
}
#[derive(Debug, Clone, Serialize, Deserialize)]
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

#[derive(Debug, Clone, Serialize, Deserialize)]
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

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct RawUpstream {
    pub(crate) servers: Vec<SocketAddr>,
}
