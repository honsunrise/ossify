//! Shared query helpers for AI VibeFlow DataPipeline operations.
//!
//! Every operation is a `POST` to the regional OSS service endpoint with the
//! valueless `dataPipeline` sub-resource plus an `action` discriminator. The
//! action values are case-sensitive and also participate in RAM authorization
//! through the `oss:dataPipelineAction` condition key.
//!
//! Official documents:
//! - <https://help.aliyun.com/zh/oss/developer-reference/ai-vibeflow-operation>
//! - <https://help.aliyun.com/zh/oss/developer-reference/data-pipeline-api>

use serde::{Deserialize, Deserializer, Serialize};

use crate::ser::OnlyKeyField;

pub(crate) const ACTION_PUT: &str = "putDataPipelineConfiguration";
pub(crate) const ACTION_GET: &str = "getDataPipelineConfiguration";
pub(crate) const ACTION_LIST: &str = "listDataPipelineConfigurations";
pub(crate) const ACTION_DELETE: &str = "deleteDataPipelineConfiguration";
pub(crate) const ACTION_PAUSE: &str = "pauseDataPipeline";
pub(crate) const ACTION_RESTART: &str = "restartDataPipeline";

/// Treat an empty `<NextToken></NextToken>` as no token.
pub(crate) fn empty_string_as_none<'de, D>(deserializer: D) -> std::result::Result<Option<String>, D::Error>
where
    D: Deserializer<'de>,
{
    Ok(Option::<String>::deserialize(deserializer)?.filter(|value| !value.is_empty()))
}

/// Query for the four operations that address one named pipeline.
///
/// Wire form: `?action={action}&dataPipeline&dataPipelineName={name}` (the
/// serializer emits keys in canonical order). `action` is private so callers
/// cannot accidentally send a mismatched verb.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DataPipelineNameParams {
    data_pipeline: OnlyKeyField,
    action: &'static str,
    /// Pipeline rule name, up to 64 characters.
    pub data_pipeline_name: String,
}

impl DataPipelineNameParams {
    pub(crate) fn try_new(
        action: &'static str,
        data_pipeline_name: impl Into<String>,
    ) -> crate::Result<Self> {
        let data_pipeline_name = data_pipeline_name.into();
        if data_pipeline_name.is_empty() {
            return Err(crate::Error::InvalidArgument(
                "data_pipeline_name must not be empty".into(),
            ));
        }
        Ok(Self {
            data_pipeline: OnlyKeyField,
            action,
            data_pipeline_name,
        })
    }
}
