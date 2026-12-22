use crate::rule::Rule;
use std::sync::Arc;
use std::time::Instant;

pub struct Context {
    pub(crate) id: u64,
    pub(crate) start_time: Instant,
    pub(crate) attempts: usize,
    pub(crate) route: Option<Arc<Rule>>,
}

impl Context {
    pub fn new(id: u64) -> Self {
        Self {
            id,
            attempts: 0,
            start_time: Instant::now(),
            route: None,
        }
    }
}
