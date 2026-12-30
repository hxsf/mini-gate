use crate::api::helpers::{ApiResponseError, ETag, IntoResponse, Json};
use crate::api::read::{Health, ReadApi, Status};
use crate::api::{ApiError, ApiResult, PublishApi};
use crate::background::ManagerCommand;
use crate::background::config::ConfigError;
use crate::background::update::UpdateConfig;
use crate::config::Config;
use crate::rawconfig::RawConfig;
use crate::snapshot::{ConfigSnapshot, Revision};
use async_trait::async_trait;
use bytes::Buf;
use http::header::{CACHE_CONTROL, CONTENT_LENGTH, CONTENT_TYPE, IF_MATCH};
use http::{Method, Response, StatusCode};
use pingora::apps::http_app::ServeHttp;
use pingora::protocols::http::ServerSession;
use std::sync::Arc;
use std::time::Instant;
use tokio::sync::{mpsc, oneshot, watch};
use tracing::error;

pub(crate) struct AdminService {
    start_time: Instant,
    config: watch::Receiver<Arc<Config>>,
    handle: mpsc::Sender<ManagerCommand>,
}

use bytes_utils::SegmentedBuf;
use pingora::BError;
use serde::de::DeserializeOwned;
use serde_json::json;
use snafu::{ResultExt, Snafu};

#[derive(Debug, Snafu)]
pub enum ReadBodyError {
    PingoraReadError { source: BError },
    DeserializeError { source: serde_json::Error },
    BodyTooLargeError { limit: usize },
}

impl<T: IntoResponse, E> IntoResponse for Result<T, E> {
    fn into_response(self) -> Result<Response<Vec<u8>>, ApiResponseError> {
        if let Ok(mut resp) = self {
            resp.into_response()
        } else {
            Ok(Response::builder()
                .status(StatusCode::INTERNAL_SERVER_ERROR)
                .body(Vec::new())
                .unwrap())
        }
    }
}
impl IntoResponse for ReadBodyError {
    fn into_response(self) -> Result<Response<Vec<u8>>, ApiResponseError> {
        Ok(match self {
            ReadBodyError::PingoraReadError { .. } => Response::builder()
                .status(StatusCode::INTERNAL_SERVER_ERROR)
                .body(vec![])
                .unwrap(),
            ReadBodyError::DeserializeError { .. } => Response::builder()
                .status(StatusCode::BAD_REQUEST)
                .body(vec![])
                .unwrap(),
            ReadBodyError::BodyTooLargeError { .. } => Response::builder()
                .status(StatusCode::PAYLOAD_TOO_LARGE)
                .body(vec![])
                .unwrap(),
        })
    }
}

async fn read_json_body<'de, T: DeserializeOwned>(
    http_session: &mut ServerSession,
    limit: Option<usize>,
) -> Result<T, ReadBodyError> {
    let mut size = 0;
    let mut buf = SegmentedBuf::new();
    while let Some(chunk) = http_session.read_request_body().await.context(PingoraReadSnafu)? {
        size += chunk.len();
        if let Some(limit) = limit
            && size > limit
        {
            return Err(ReadBodyError::BodyTooLargeError { limit });
        }
        buf.push(chunk);
    }
    let body: T = serde_json::from_reader(buf.reader()).context(DeserializeSnafu)?;
    Ok(body)
}
#[async_trait]
impl ServeHttp for AdminService {
    async fn response(&self, http_session: &mut ServerSession) -> Response<Vec<u8>> {
        let req = http_session.req_header();
        let result = match (&req.method, req.uri.path()) {
            // read API
            (&Method::GET, "/api/status") => self.current_view().status().into_response(),
            (&Method::GET, "/api/healthz") => self.current_view().healthz().into_response(),
            (&Method::GET, "/api/config") => self.current_view().config().into_response(),
            // publish API
            (&Method::PUT, "/api/config") => {
                let expect = req
                    .headers
                    .get(IF_MATCH)
                    .map(|x| x.to_str().unwrap_or(""))
                    .unwrap_or_default()
                    .parse()
                    .ok()
                    .map(|x: ETag<Revision>| x.into_inner())
                    .unwrap_or_default();
                match read_json_body(http_session, None).await {
                    Ok(body) => {
                        let n = self.publish(expect, body).await;
                        match n {
                            Ok(n) => {
                                Json(json!({ "status": n })).into_response()
                            },
                            Err(e) => {
                                e.into_response()
                            }
                        }
                    }
                    Err(err) => err.into_response(),
                }
            }

            // static pwa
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

impl AdminService {
    pub fn new(handle: mpsc::Sender<ManagerCommand>, config: watch::Receiver<Arc<Config>>) -> Self {
        Self {
            start_time: Instant::now(),
            handle,
            config,
        }
    }
    pub(crate) fn current_view(&self) -> SnapshotView {
        let config = self.config.borrow().clone();
        SnapshotView(config, self.start_time)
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
impl PublishApi for AdminService {
    async fn publish(&self, expected: Revision, candidate: RawConfig) -> ApiResult<Revision> {
        let config = Config::from_raw(candidate).map_err(|e| ApiError::InvalidInput(e.to_string()))?;
        let (handle, rx) = oneshot::channel::<Result<Revision, ConfigError>>();
        self.handle
            .send(ManagerCommand::UpdateConfig(UpdateConfig {
                expected,
                config,
                handle,
            }))
            .await
            .map_err(|_e| ApiError::Internal)?;
        match rx.await.map_err(|_e| ApiError::Internal)? {
            Ok(revision) => Ok(revision),
            Err(ConfigError::Outdated { current }) => Err(ApiError::RevisionConflict { current }),
            Err(e) => {
                error!("Failed to publish revision: {}", e);
                Err(ApiError::Internal)
            }
        }
    }
}
