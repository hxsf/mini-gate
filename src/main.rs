use async_trait::async_trait;
use pingora::prelude::*;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Instant;

#[derive(Default)]
struct Gateway {
    id_gen: AtomicU64,
}

impl Gateway {
    pub fn new() -> Self {
        Self::default()
    }
}

struct Context {
    id: u64,
    start_time: Instant,
    attempts: usize,
}

impl Context {
    pub fn new(id: u64) -> Self {
        Self {
            id,
            attempts: 0,
            start_time: Instant::now(),
        }
    }
}

#[async_trait]
impl ProxyHttp for Gateway {
    type CTX = Context;

    fn new_ctx(&self) -> Self::CTX {
        let id = self.id_gen.fetch_add(1, Ordering::Relaxed);
        eprintln!("[new_ctx] id={}", id);
        Self::CTX::new(id)
    }

    async fn upstream_peer(
        &self,
        session: &mut Session,
        ctx: &mut Self::CTX,
    ) -> Result<Box<HttpPeer>> {
        ctx.attempts += 1;
        eprintln!(
            "[upstream_peer] attempt={}, req-id={}, path={}",
            ctx.attempts,
            ctx.id,
            session.req_header().uri.path()
        );
        Ok(Box::new(HttpPeer::new(
            "127.0.0.1:8001",
            false,
            "".to_string(),
        )))
    }
    async fn logging(&self, session: &mut Session, e: Option<&Error>, ctx: &mut Self::CTX) {
        let total_time = ctx.start_time.elapsed();
        eprintln!(
            "[logging] attempts={} retry={}, req-id={}, path={}, duration={}ms, e={}",
            ctx.attempts,
            ctx.attempts.saturating_sub(1),
            ctx.id,
            session.req_header().uri.path(),
            total_time.as_millis(),
            e.is_some()
        );
    }
}

fn main() -> Result<()> {
    let mut server = Server::new(None)?;
    server.bootstrap();
    let mut service = http_proxy_service(&server.configuration, Gateway::new());
    service.add_tcp("127.0.0.1:8080");
    server.add_service(service);
    server.run_forever()
}
