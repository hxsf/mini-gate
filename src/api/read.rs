use crate::api::helpers::{impl_into_response_by_json, ApiResponseError, ETag, IntoResponse, Json};
use crate::snapshot::ConfigSnapshot;
use http::header::ETAG;
use http::{Response, StatusCode};
use serde::Serialize;

#[derive(Debug, Serialize)]
pub(crate) struct Health {
    status: bool,
}

impl Health {
    pub fn ok() -> Self {
        Self { status: true }
    }
}

#[derive(Debug, Serialize)]
pub(crate) struct Status<'a> {
    pub uptime_secs: u64,
    pub revision: &'a str,
}

/// 一次读取期间持有同一版配置，返回值可在该视图存活期间直接序列化。
pub(crate) trait ReadApi: Send + Sync {
    /// GET /api/healthz，表示管理服务自身是否可用。
    fn healthz(&self) -> Health;

    /// GET /api/status
    fn status(&self) -> Status<'_>;

    /// GET /api/config，返回当前生效的完整声明，包括未被路由引用的组。
    fn config(&self) -> &ConfigSnapshot;
}

impl IntoResponse for Health {
    fn into_response(self) -> Result<Response<Vec<u8>>, ApiResponseError> {
        let code = if self.status {
            StatusCode::OK
        } else {
            StatusCode::NO_CONTENT
        };
        (code, Json(self)).into_response()
    }
}

impl_into_response_by_json!(Status<'_>);

impl IntoResponse for &ConfigSnapshot {
    fn into_response(self) -> Result<Response<Vec<u8>>, ApiResponseError> {
        (StatusCode::OK, ETag::Storage(&self.revision), Json(self)).into_response()
    }
}
