use pingora::lb::Backend;
use pingora::prelude::{LoadBalancer, RoundRobin};
use pingora::services::ServiceWithDependents;
use std::fmt::Debug;
use std::sync::Arc;

#[derive(Clone)]
pub struct Upstream {
    pub(crate) name: String,
    lb: Arc<LoadBalancer<RoundRobin>>,
}

impl Debug for Upstream {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let mut s = f.debug_struct("Upstream");
        s.field("name", &self.name);
        s.field(
            "address",
            &self
                .lb
                .backends()
                .get_backend()
                .iter()
                .map(|b| b.addr.clone()),
        );
        s.finish()
    }
}

impl Upstream {
    pub fn new(name: String, address: Vec<std::net::SocketAddr>) -> Self {
        let lb = Arc::new(LoadBalancer::try_from_iter(address).unwrap());
        Self { name, lb }
    }
    pub(crate) fn rolling_pick(&self) -> Result<Backend, pingora::BError> {
        self.lb
            .select(b"", 1)
            .ok_or_else(|| pingora::Error::new(pingora::ErrorType::HTTPStatus(503)))
    }
}
