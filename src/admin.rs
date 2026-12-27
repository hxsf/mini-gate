use crate::api::helpers::{ApiResponseError, IntoResponse};
use crate::api::read::{Health, ReadApi, Status};
use crate::api::{ApiError, ApiResult, PublishApi};
use crate::config::{Config, ConfigManager};
use crate::rawconfig::{RawConfig, parse_config};
use crate::snapshot::{ConfigSnapshot, Revision};
use crate::store::ConfigStore;
use async_trait::async_trait;
use http::header::{CACHE_CONTROL, CONTENT_LENGTH, CONTENT_TYPE};
use http::{Method, Response, StatusCode};
use pingora::apps::http_app::ServeHttp;
use pingora::protocols::http::ServerSession;
use std::sync::Arc;
use std::time::Instant;

pub(crate) struct AdminService<Store: ConfigStore> {
    start_time: Instant,
    config_manager: Arc<ConfigManager>,
    store: Store,
}

#[async_trait]
impl<S: ConfigStore> ServeHttp for AdminService<S> {
    async fn response(&self, http_session: &mut ServerSession) -> Response<Vec<u8>> {
        let req = http_session.req_header();
        let result = match (&req.method, req.uri.path()) {
            (&Method::GET, "/api/status") => self.current_view().status().into_response(),
            (&Method::GET, "/api/healthz") => self.current_view().healthz().into_response(),
            (&Method::GET, "/api/config") => self.current_view().config().into_response(),
            (&Method::GET, "/" | "/index.html") => {
                asset("text/html; charset=utf-8", include_bytes!("../web/index.html"))
            }
            (&Method::GET, "/style.css") => asset("text/css; charset=utf-8", include_bytes!("../web/style.css")),
            (&Method::GET, "/app.js") => asset("text/javascript; charset=utf-8", include_bytes!("../web/app.js")),
            (&Method::GET, "/favicon.svg") => asset("image/svg+xml", include_bytes!("../web/favicon.svg")),
            _ => StatusCode::NOT_FOUND.into_response(),
        };
        result.unwrap_or_else(|e| {
            Response::builder()
                .status(StatusCode::INTERNAL_SERVER_ERROR)
                .body(e.to_string().into_bytes())
                .unwrap()
        })
    }
}

fn asset(content_type: &'static str, bytes: &[u8]) -> Result<Response<Vec<u8>>, ApiResponseError> {
    Response::builder()
        .header(CONTENT_TYPE, content_type)
        .header(CONTENT_LENGTH, bytes.len())
        .header(CACHE_CONTROL, "no-cache")
        .body(bytes.to_vec())
        .map_err(|source| ApiResponseError::InvalidPart { source })
}

impl<S: ConfigStore> AdminService<S> {
    pub fn new(config_manager: Arc<ConfigManager>, store: S) -> Self {
        Self {
            config_manager,
            store,
            start_time: Instant::now(),
        }
    }
    pub(crate) fn current_view(&self) -> SnapshotView {
        SnapshotView(self.config_manager.current(), self.start_time)
    }
}

pub(crate) struct SnapshotView(Arc<Config>, Instant);

impl ReadApi for SnapshotView {
    fn healthz(&self) -> Health {
        Health::ok()
    }
    fn status(&'_ self) -> Status<'_> {
        Status {
            uptime_secs: self.1.elapsed().as_secs(),
            revision: self.0.snapshot.revision.as_str(),
        }
    }
    fn config(&self) -> &ConfigSnapshot {
        &self.0.snapshot
    }
}

#[async_trait]
impl<S: ConfigStore> PublishApi for AdminService<S> {
    async fn publish(&self, expected: Revision, candidate: RawConfig) -> ApiResult<Revision> {
        let config = Config::from_raw(candidate).map_err(|e| ApiError::InvalidInput(e.to_string()))?;
        let curr = self.config_manager.update(&expected, config);
        Ok(curr)
    }
}