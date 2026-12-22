use crate::upstream::Upstream;
use pingora::http::{Method, RequestHeader};
use regex::Regex;
use std::sync::Arc;

#[derive(Debug, Clone)]
pub struct Rule {
    matcher: RuleMatcher,
    pub(crate) upstream: Arc<Upstream>,
}

impl Rule {
    pub(crate) fn new(rule_matcher: RuleMatcher, upstream: Upstream) -> Self {
        Self {
            matcher: rule_matcher,
            upstream: Arc::new(upstream),
        }
    }
    pub(crate) fn is_match(&self, request_header: &RequestHeader) -> bool {
        self.matcher.is_match(request_header)
    }
}

fn build_i_case_regex(regex: impl AsRef<str>) -> Result<Regex, regex::Error> {
    regex::RegexBuilder::new(regex.as_ref())
        .case_insensitive(true)
        .build()
}
#[derive(Debug, Default, Clone)]
pub struct RuleMatcher {
    pub(crate) method: Option<Vec<Method>>,
    pub(crate) domain: Option<DomainMatcher>,
    pub(crate) path: Option<PathMatcher>,
}

impl RuleMatcher {
    pub(crate) fn is_match(&self, request_header: &RequestHeader) -> bool {
        match &self.method {
            Some(method) if !method.is_empty() && !method.contains(&request_header.method) => {
                return false;
            }
            _ => {}
        }

        if let Some(domain_matcher) = &self.domain {
            let host = request_header
                .headers
                .get("Host")
                .and_then(|x| x.to_str().ok())
                .or_else(|| request_header.uri.host())
                .unwrap_or_default();
            let domain = host
                .split_once(':')
                .map_or(host, |(s, _)| s)
                .to_ascii_lowercase();
            if !domain_matcher.is_match(domain.as_str()) {
                return false;
            }
        }
        if let Some(path_matcher) = &self.path
            && !path_matcher.is_match(request_header.uri.path())
        {
            return false;
        }
        true
    }
}

#[derive(Debug, Clone)]
pub enum DomainMatcher {
    // Full Eq
    Exact(String),
    // "abc.com" match "abc.com" and "cc.abc.com", but not "aabc.com" and "a.aabc.com"
    Suffix(String),
    Regex(regex::Regex),
}

impl DomainMatcher {
    pub fn exact(s: impl Into<String>) -> Self {
        Self::Exact(s.into().to_ascii_lowercase())
    }
    pub fn suffix(s: impl AsRef<str>) -> Self {
        let s = s.as_ref();
        let mut suffix = String::with_capacity(s.len() + 1);
        suffix.push('.');
        suffix.push_str(s);
        suffix.make_ascii_lowercase();
        Self::Suffix(suffix)
    }
    pub fn regex(regex: impl AsRef<str>) -> Self {
        Self::Regex(build_i_case_regex(regex).unwrap())
    }

    pub(crate) fn is_match(&self, host: &str) -> bool {
        match self {
            DomainMatcher::Exact(expect) => host == expect,
            DomainMatcher::Suffix(suffix) => suffix_domain_match(suffix, host),
            DomainMatcher::Regex(regex) => regex.is_match(host),
        }
    }
}

fn suffix_domain_match(suffix: &str, value: &str) -> bool {
    value.starts_with(suffix) || &suffix[1..] == value
}

#[derive(Debug, Clone)]
pub enum PathMatcher {
    Exact(String, bool),
    Prefix(String, bool),
    Regex(regex::Regex),
}
impl PathMatcher {
    pub fn exact(s: impl Into<String>, case_insensitive: bool) -> Self {
        let mut s = s.into();
        if case_insensitive {
            s.make_ascii_lowercase()
        }
        Self::Exact(s, case_insensitive)
    }
    pub fn prefix(s: impl AsRef<str>, case_insensitive: bool) -> Self {
        let s = s.as_ref();
        let mut prefix = String::with_capacity(s.len() + 1);
        prefix.push_str(s);
        if case_insensitive {
            prefix.make_ascii_lowercase();
        }
        if !s.ends_with('/') {
            prefix.push('/');
        }
        Self::Prefix(prefix, case_insensitive)
    }
    pub fn regex(regex: impl AsRef<str>) -> Self {
        Self::Regex(build_i_case_regex(regex).unwrap())
    }

    pub(crate) fn is_match(&self, path: &str) -> bool {
        match self {
            PathMatcher::Exact(expect, case_insensitive) => {
                if *case_insensitive {
                    path.eq_ignore_ascii_case(expect)
                } else {
                    path == expect
                }
            }
            PathMatcher::Prefix(expect, case_insensitive) => {
                if *case_insensitive {
                    path_prefix_match(path.to_ascii_lowercase().as_str(), expect)
                } else {
                    path_prefix_match(path, expect)
                }
            }
            PathMatcher::Regex(expect) => expect.is_match(path),
        }
    }
}

fn path_prefix_match(path: &str, prefix: &str) -> bool {
    path.starts_with(prefix) || path == &prefix[0..prefix.len() - 1]
}
