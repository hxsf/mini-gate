use crate::rule;
use std::sync::Arc;

#[derive(Debug)]
pub struct RuntimeConfig {
    pub(crate) rules: Vec<Arc<rule::Rule>>,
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
