use crate::rawconfig::{ParseConfigError, RawConfig, SerdeJsonSnafu, parse_config};
use crate::rule::{Rule, RuleMatcher};
use crate::runtime::RuntimeConfig;
use crate::snapshot::ConfigSnapshot;
use crate::upstream::Upstream;
use arc_swap::ArcSwap;
use indexmap::IndexMap;
use snafu::ResultExt;
use std::sync::Arc;

pub struct ConfigManager(ArcSwap<Config>);

impl ConfigManager {
    pub fn new(config: Config) -> Self {
        Self(ArcSwap::new(Arc::new(config)))
    }
    pub fn parse_string(content: String) -> Result<Self, ParseConfigError> {
        let c = parse_config(content)?;
        Ok(Self::new(c))
    }
    pub fn swap(&self, config_snapshot: Config) {
        self.0.store(Arc::new(config_snapshot));
    }
    pub fn current(&self) -> Arc<Config> {
        self.0.load().clone()
    }
}

pub(crate) struct Config {
    pub(crate) runtime: RuntimeConfig,
    pub(crate) snapshot: ConfigSnapshot,
}

impl Config {
    pub fn parse_string(content: String) -> Result<Self, ParseConfigError> {
        let (runtime, raw_config) = Self::parse(content)?;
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
    fn parse(content: String) -> Result<(RuntimeConfig, RawConfig), ParseConfigError> {
        let raw_config: RawConfig =
            serde_json::from_str(&content).context(crate::rawconfig::ParseJsonSnafu)?;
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
        Ok((RuntimeConfig { rules }, raw_config))
    }
}
