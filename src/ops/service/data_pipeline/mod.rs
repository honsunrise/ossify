//! OSS AI VibeFlow DataPipeline APIs.
//!
//! VibeFlow transforms objects from a general-purpose source bucket into
//! vectors in an OSS Vectors bucket. All six operations are account/regional:
//! they use the normal OSS service endpoint (`oss-{region}.aliyuncs.com`), not
//! a bucket host, and are addressed with
//! `POST /?dataPipeline&action=<camelCaseAction>` query parameters.
//!
//! The action values are case-sensitive and are the value of the RAM
//! condition key `oss:dataPipelineAction`; the RAM action itself is always
//! `oss:DoDataPipelineAction`.
//!
//! Official documents:
//! - <https://help.aliyun.com/zh/oss/developer-reference/ai-vibeflow-operation>
//! - <https://help.aliyun.com/zh/oss/developer-reference/data-pipeline-api>

pub mod common;
pub mod configuration;
mod get_data_pipeline_configuration;
mod lifecycle;
mod list_data_pipeline_configurations;
mod put_data_pipeline_configuration;

pub use configuration::*;
pub use get_data_pipeline_configuration::*;
pub use lifecycle::*;
pub use list_data_pipeline_configurations::*;
pub use put_data_pipeline_configuration::*;

/// Aggregate supertrait for all AI VibeFlow DataPipeline APIs.
pub trait DataPipelineOperations:
    PutDataPipelineConfigurationOps
    + GetDataPipelineConfigurationOps
    + ListDataPipelineConfigurationsOps
    + DeleteDataPipelineConfigurationOps
    + PauseDataPipelineOps
    + RestartDataPipelineOps
{
}

impl<T> DataPipelineOperations for T where
    T: PutDataPipelineConfigurationOps
        + GetDataPipelineConfigurationOps
        + ListDataPipelineConfigurationsOps
        + DeleteDataPipelineConfigurationOps
        + PauseDataPipelineOps
        + RestartDataPipelineOps
{
}
