//! 管理面的业务接口。HTTP 路由、头部和 JSON 编解码由 ServeHttp 层负责。
//! 第 06 轮只实现 ReadApi，其他能力独立接入。

use crate::config::RawConfig;
use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use std::net::SocketAddr;
use std::sync::Arc;

pub(crate) type Revision = u64;

#[derive(Debug, Serialize)]
pub(crate) struct Status {
    pub uptime_secs: u64,
    pub revision: Revision,
}

/// 从同一次快照读取版本和声明配置。响应体只序列化 config，revision 用于 ETag。
#[derive(Debug)]
pub(crate) struct ConfigSnapshot {
    pub revision: Revision,
    pub config: RawConfig,
}

pub(crate) trait ReadApi: Send + Sync {
    /// GET /healthz，表示管理服务自身是否可用。
    fn healthz(&self) -> bool;

    /// GET /api/status
    fn status(&self) -> Status;

    /// GET /api/config，返回当前生效的完整声明，包括未被路由引用的组。
    fn config(&self) -> Arc<ConfigSnapshot>;
}

pub(crate) type ApiResult<T> = Result<T, ApiError>;

#[derive(Debug)]
pub(crate) enum ApiError {
    InvalidInput(String),
    RevisionConflict { current: Revision },
    NotFound,
    Internal,
}

#[async_trait]
pub(crate) trait PublishApi: Send + Sync {
    /// PUT /api/config。expected 来自 If-Match。校验、按原格式写回、发布后返回新版本。
    async fn publish(&self, expected: Revision, candidate: RawConfig) -> ApiResult<Revision>;
}

#[derive(Debug, Deserialize)]
pub(crate) struct PreviewRequest {
    pub host: String,
    pub path: String,
    /// 省略时预览生效配置，提供时预览浏览器草稿。
    pub candidate: Option<RawConfig>,
}

#[derive(Debug, Serialize)]
pub(crate) struct RouteMatch {
    /// 在 routes 声明序列中的下标，从 0 开始。
    pub route_index: usize,
    /// 直连时为 None。
    pub upstream: Option<String>,
    pub servers: Vec<SocketAddr>,
}

pub(crate) trait ToolsApi: Send + Sync {
    /// POST /api/config/validate，只做预检，发布时仍需校验。
    fn validate(&self, candidate: &RawConfig) -> ApiResult<()>;

    /// POST /api/routes/preview。未命中返回 Ok(None)，预览不得推进 RR 游标。
    fn preview(&self, request: &PreviewRequest) -> ApiResult<Option<RouteMatch>>;
}

#[derive(Debug, Serialize)]
pub(crate) struct RevisionSummary {
    pub revision: Revision,
    pub published_at_unix_secs: u64,
}

#[async_trait]
pub(crate) trait HistoryApi: Send + Sync {
    /// GET /api/history，最近发布的版本排在前面。
    async fn history(&self) -> ApiResult<Vec<RevisionSummary>>;

    /// GET /api/history/{revision}。回滚时将取出的配置作为新候选提交给 publish。
    async fn revision(&self, revision: Revision) -> ApiResult<RawConfig>;
}
