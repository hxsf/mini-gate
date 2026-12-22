use crate::config::{ParseConfigError, RawConfig};
use crate::rule;
use crate::rule::{Rule, RuleMatcher};
use crate::upstream::Upstream;
use indexmap::IndexMap;
use snafu::ResultExt;
use std::sync::Arc;

#[derive(Debug)]
pub struct RuntimeConfig {
    pub(crate) rules: Vec<Arc<rule::Rule>>,
    raw: String,
}

impl RuntimeConfig {
    pub(crate) fn r#match(
        &self,
        req_header: &pingora::http::RequestHeader,
    ) -> Option<Arc<rule::Rule>> {
        self.rules
            .iter()
            .find(|&rule| rule.is_match(req_header))
            .cloned()
    }
}

impl RuntimeConfig {
    pub fn parse_string(content: String) -> Result<Self, ParseConfigError> {
        let raw: RawConfig =
            serde_json::from_str(&content).context(crate::config::ParseJsonSnafu)?;
        raw.valid()?;

        let upstreams = &raw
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
        let mut rules = Vec::with_capacity(raw.routes.len());
        for raw_rule in &raw.routes {
            let upstream = upstreams
                .get(&raw_rule.upstream)
                .cloned()
                .ok_or(ParseConfigError::MissingUpstream)?;
            let matcher: RuleMatcher = raw_rule.into();
            rules.push(Arc::new(Rule::new(matcher, upstream)));
        }
        Ok(RuntimeConfig {
            rules,
            raw: content,
        })
    }
}
