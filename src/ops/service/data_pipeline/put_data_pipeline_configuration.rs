//! PutDataPipelineConfiguration.
//!
//! Official document:
//! <https://help.aliyun.com/zh/oss/developer-reference/putdatapipelineconfiguration>

use std::future::Future;

use http::Method;
use serde::Serialize;

use super::common::ACTION_PUT;
use super::configuration::DataPipelineConfiguration;
use crate::body::XMLBody;
use crate::error::Result;
use crate::response::EmptyResponseProcessor;
use crate::ser::OnlyKeyField;
use crate::{Client, OperationScope, Ops, Prepared, Request};

/// Query parameters for [`PutDataPipelineConfiguration`].
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PutDataPipelineConfigurationParams {
    data_pipeline: OnlyKeyField,
    action: &'static str,
    /// Pipeline rule name; unique per account and region.
    pub data_pipeline_name: String,
    /// RAM role assumed by OSS to read the source and write vectors.
    pub role: String,
}

impl PutDataPipelineConfigurationParams {
    pub(crate) fn new(data_pipeline_name: impl Into<String>, role: impl Into<String>) -> Self {
        Self {
            data_pipeline: OnlyKeyField,
            action: ACTION_PUT,
            data_pipeline_name: data_pipeline_name.into(),
            role: role.into(),
        }
    }
}

/// The `PutDataPipelineConfiguration` operation
/// (`POST /?dataPipeline&action=putDataPipelineConfiguration&...`).
pub struct PutDataPipelineConfiguration {
    pub data_pipeline_name: String,
    pub role: String,
    pub configuration: DataPipelineConfiguration,
}

impl Ops for PutDataPipelineConfiguration {
    type Response = EmptyResponseProcessor;
    type Body = XMLBody<DataPipelineConfiguration>;
    type Query = PutDataPipelineConfigurationParams;

    const SCOPE: OperationScope = OperationScope::Service;

    fn prepare(self) -> Result<Prepared<PutDataPipelineConfigurationParams, DataPipelineConfiguration>> {
        Ok(Prepared {
            method: Method::POST,
            query: Some(PutDataPipelineConfigurationParams::new(self.data_pipeline_name, self.role)),
            body: Some(self.configuration),
            ..Default::default()
        })
    }
}

pub trait PutDataPipelineConfigurationOps {
    /// Create a DataPipeline rule. Rules cannot be modified after creation;
    /// delete and recreate to change a configuration.
    ///
    /// The configuration must use exactly one of the Bailian embedding mode or
    /// the AI VibeStudio data-process mode. Source and destination buckets must
    /// be in the same region.
    ///
    /// Official document:
    /// <https://help.aliyun.com/zh/oss/developer-reference/putdatapipelineconfiguration>
    fn put_data_pipeline_configuration(
        &self,
        data_pipeline_name: impl Into<String>,
        role: impl Into<String>,
        configuration: DataPipelineConfiguration,
    ) -> impl Future<Output = Result<()>>;
}

impl PutDataPipelineConfigurationOps for Client {
    async fn put_data_pipeline_configuration(
        &self,
        data_pipeline_name: impl Into<String>,
        role: impl Into<String>,
        configuration: DataPipelineConfiguration,
    ) -> Result<()> {
        self.request(PutDataPipelineConfiguration {
            data_pipeline_name: data_pipeline_name.into(),
            role: role.into(),
            configuration,
        })
        .await
    }
}
