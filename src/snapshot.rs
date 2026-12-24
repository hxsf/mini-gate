use crate::rawconfig::RawConfig;
use serde::Serialize;

pub(crate) type Revision = String;

#[derive(Debug, Clone, Serialize)]
pub(crate) struct ConfigSnapshot {
    pub revision: Revision,
    pub config: RawConfig,
}
