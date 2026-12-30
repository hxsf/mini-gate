use crate::background::config::ConfigManager;
use crate::config::Config;
use crate::context;
use async_trait::async_trait;
use pingora::Error;
use pingora::http::{RequestHeader, ResponseHeader};
use pingora::prelude::{HttpPeer, ProxyHttp, Session};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use tokio::sync::watch;
use tracing::{debug, info};

const X_REQ_ID: &str = "X-Request-ID";
const X_ORIGIN_NODE: &str = "X-Origin-Node";
impl Gateway {
    pub fn with_config_manager(config_watcher: watch::Receiver<Arc<Config>>) -> Self {
        Self {
            id_gen: Default::default(),
            config_watcher,
        }
    }
}

pub struct Gateway {
    id_gen: AtomicU64,
    config_watcher: watch::Receiver<Arc<Config>>,
}

#[async_trait]
impl ProxyHttp for Gateway {
    type CTX = context::Context;

    fn new_ctx(&self) -> Self::CTX {
        let id = self.id_gen.fetch_add(1, Ordering::Relaxed);
        debug!("[new_ctx] id={}", id);
        Self::CTX::new(id)
    }

    async fn upstream_peer(&self, session: &mut Session, ctx: &mut Self::CTX) -> pingora::Result<Box<HttpPeer>> {
        ctx.attempts += 1;
        let upstream = &ctx.route.as_ref().unwrap().upstream;
        // how to pick a server
        let server = upstream.rolling_pick()?;
        debug!(
            "[upstream_peer] attempt={}, req-id={}, path={}, upstream=[{}|{}]",
            ctx.attempts,
            ctx.id,
            session.req_header().uri.path(),
            upstream.name,
            server.addr,
        );
        Ok(Box::new(HttpPeer::new(server, false, "".to_string())))
    }

    async fn request_filter(&self, session: &mut Session, ctx: &mut Self::CTX) -> pingora::Result<bool> {
        let req_header = session.req_header();
        let id = req_header.headers.get(X_REQ_ID);
        debug!("[request_filter] CTX-ID={}, X-Request-ID={:?}", ctx.id, id);

        let gateway_handle = match req_header.uri.path() {
            "/healthz" => Some(ResponseHeader::build(200, None)?),
            "/forbidden" => Some(ResponseHeader::build(403, None)?),
            _ => None,
        };
        if let Some(mut resp) = gateway_handle {
            resp.insert_header(X_REQ_ID, ctx.id)?;
            resp.set_content_length(0)?;
            resp.insert_header("Connection", "close")?;
            session.write_response_header(Box::new(resp), true).await?;
            return Ok(true);
        }
        let config = self.config_watcher.borrow().clone();
        if let Some(route) = config.runtime.r#match(req_header) {
            ctx.route = Some(route);
            Ok(false)
        } else {
            let mut resp = ResponseHeader::build(404, None)?;
            resp.insert_header(X_REQ_ID, ctx.id)?;
            resp.set_content_length(0)?;
            resp.insert_header("Connection", "close")?;
            session.write_response_header(Box::new(resp), true).await?;
            Ok(true)
        }
    }
    async fn upstream_request_filter(
        &self,
        session: &mut Session,
        upstream_request: &mut RequestHeader,
        ctx: &mut Self::CTX,
    ) -> pingora::Result<()> {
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
    ) -> pingora::Result<()> {
        let node = upstream_response.remove_header(X_ORIGIN_NODE);
        debug!("[upstream_response_filter] X-Origin-Node={:?}", node);
        Ok(())
    }
    async fn response_filter(
        &self,
        _session: &mut Session,
        upstream_response: &mut ResponseHeader,
        ctx: &mut Self::CTX,
    ) -> pingora::Result<()> {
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
