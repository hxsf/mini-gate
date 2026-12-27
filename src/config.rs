use crate::rawconfig::{ParseConfigError, RawConfig, SerdeJsonSnafu, parse_config};
use crate::rule::{Rule, RuleMatcher};
use crate::runtime::RuntimeConfig;
use crate::snapshot::{ConfigSnapshot, Revision};
use crate::upstream::Upstream;
use arc_swap::ArcSwap;
use indexmap::IndexMap;
use parking_lot::Mutex;
use snafu::ResultExt;
use std::sync::Arc;

pub struct ConfigManager {
    current: ArcSwap<Config>,
    write_lock: Mutex<()>,
}

impl ConfigManager {
    pub fn new(config: Config) -> Self {
        Self{ current: ArcSwap::new(Arc::new(config)), write_lock: Mutex::new(()) }
    }
    pub fn parse_string(content: String) -> Result<Self, ParseConfigError> {
        let c = parse_config(content)?;
        Ok(Self::new(c))
    }
    pub fn update(&self, old: &Revision, config_snapshot: Config) -> Revision {
        let _lock = self.write_lock.lock();
        let current = &self.current.load().snapshot.revision;
        if current != old {
            return current.clone();
        }
        let current = config_snapshot.snapshot.revision.clone();
        self.current.store(Arc::new(config_snapshot));
        current
    }
    pub fn current(&self) -> Arc<Config> {
        self.current.load().clone()
    }
}

pub(crate) struct Config {
    pub(crate) runtime: RuntimeConfig,
    pub(crate) snapshot: ConfigSnapshot,
}

impl Config {
    pub fn parse_string(content: String) -> Result<Self, ParseConfigError> {
        let raw_config: RawConfig =
            serde_json::from_str(&content).context(crate::rawconfig::ParseJsonSnafu)?;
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
