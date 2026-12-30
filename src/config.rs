use crate::rawconfig::{ParseConfigError, RawConfig, SerdeJsonSnafu};
use crate::rule::{Rule, RuleMatcher};
use crate::runtime::RuntimeConfig;
use crate::snapshot::ConfigSnapshot;
use crate::upstream::Upstream;
use indexmap::IndexMap;
use snafu::ResultExt;
use std::sync::Arc;

pub(crate) struct Config {
    pub(crate) runtime: RuntimeConfig,
    pub(crate) snapshot: ConfigSnapshot,
}

impl Config {
    pub fn parse_string(content: String) -> Result<Self, ParseConfigError> {
        let raw_config: RawConfig = serde_json::from_str(&content).context(crate::rawconfig::ParseJsonSnafu)?;
        Self::from_raw(raw_config)
    }
    pub fn from_raw(raw_config: RawConfig) -> Result<Self, ParseConfigError> {
        raw_config.valid()?;
        let upstreams = &raw_config
            .upstreams
            .iter()
            .map(|(k, v)| {
                if v.servers.is_empty() {
                    return Err(ParseConfigError::UpstreamNoServer);
                }
                let upstream = Upstream::new(k.clone(), v.servers.clone());
                Ok((k, upstream))
            })
            .collect::<Result<IndexMap<_, _>, _>>()?;
        let mut rules = Vec::with_capacity(raw_config.routes.len());
        for raw_rule in &raw_config.routes {
            let upstream = upstreams
                .get(&raw_rule.upstream)
                .cloned()
                .ok_or(ParseConfigError::MissingUpstream)?;
            let matcher: RuleMatcher = raw_rule.into();
            rules.push(Arc::new(Rule::new(matcher, upstream)));
        }
        let runtime = RuntimeConfig { rules };
        let raw_json = serde_json_canonicalizer::to_vec(&raw_config).context(SerdeJsonSnafu)?;
        let revision = blake3::hash(&raw_json).to_hex().to_string();
        Ok(Self {
            runtime,
            snapshot: ConfigSnapshot {
                revision,
                config: raw_config,
            },
        })
    }
}
