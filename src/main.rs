use async_trait::async_trait;
use pingora::prelude::*;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Instant;
use tracing::{debug, info};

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

const X_REQ_ID: &str = "X-Request-ID";
const X_ORIGIN_NODE: &str = "X-Origin-Node";

#[async_trait]
impl ProxyHttp for Gateway {
    type CTX = Context;

    fn new_ctx(&self) -> Self::CTX {
        let id = self.id_gen.fetch_add(1, Ordering::Relaxed);
        debug!("[new_ctx] id={}", id);
        Self::CTX::new(id)
    }

    async fn upstream_peer(
        &self,
        session: &mut Session,
        ctx: &mut Self::CTX,
    ) -> Result<Box<HttpPeer>> {
        ctx.attempts += 1;
        debug!(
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

    async fn request_filter(&self, session: &mut Session, ctx: &mut Self::CTX) -> Result<bool> {
        let id = session.req_header().headers.get(X_REQ_ID);
        debug!("[request_filter] CTX-ID={}, X-Request-ID={:?}", ctx.id, id);

        let mut resp = match session.req_header().uri.path() {
            "/healthz" => ResponseHeader::build(200, None)?,
            "/forbidden" => ResponseHeader::build(403, None)?,
            _ => return Ok(false),
        };
        resp.insert_header(X_REQ_ID, ctx.id)?;
        resp.set_content_length(0)?;
        resp.insert_header("Connection", "close")?;
        session.write_response_header(Box::new(resp), true).await?;
        Ok(true)
    }
    async fn upstream_request_filter(
        &self,
        session: &mut Session,
        upstream_request: &mut RequestHeader,
        ctx: &mut Self::CTX,
    ) -> Result<()> {
        upstream_request.insert_header(X_REQ_ID, ctx.id)?;
        debug!(
            "[upstream_request_filter] CTX-ID={}, X-Request-ID={:?}",
            ctx.id,
            session.req_header().headers.get(X_REQ_ID)
        );
        Ok(())
    }
    async fn upstream_response_filter(
        &self,
        _session: &mut Session,
        upstream_response: &mut ResponseHeader,
        _ctx: &mut Self::CTX,
    ) -> Result<()> {
        let node = upstream_response.remove_header(X_ORIGIN_NODE);
        debug!("[upstream_response_filter] X-Origin-Node={:?}", node);
        Ok(())
    }
    async fn response_filter(
        &self,
        _session: &mut Session,
        upstream_response: &mut ResponseHeader,
        ctx: &mut Self::CTX,
    ) -> Result<()> {
        let node_exist = upstream_response.headers.get(X_ORIGIN_NODE).is_some();
        upstream_response.insert_header(X_REQ_ID, ctx.id)?;
        debug!("[response_filter] X-Origin-Node={:?}", node_exist);
        Ok(())
    }
    async fn logging(&self, session: &mut Session, e: Option<&Error>, ctx: &mut Self::CTX) {
        let total_time = ctx.start_time.elapsed();
        info!(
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
    tracing_subscriber::fmt::init();

    let mut server = Server::new(None)?;
    server.bootstrap();
    let mut service = http_proxy_service(&server.configuration, Gateway::new());
    service.add_tcp("127.0.0.1:8080");
    server.add_service(service);
    server.run_forever()
}
