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
        if self.data_pipeline_name.is_empty() {
            return Err(crate::Error::InvalidArgument(
                "data_pipeline_name must not be empty".into(),
            ));
        }
        if self.role.is_empty() {
            return Err(crate::Error::InvalidArgument("role must not be empty".into()));
        }
        if let Some(fps) = self
            .configuration
            .data_pipeline_embedding_configuration
            .as_ref()
            .and_then(|cfg| cfg.fps)
        {
            if !fps.is_finite() {
                return Err(crate::Error::InvalidArgument("fps must be finite".into()));
            }
        }
        if let Some(interval) = self
            .configuration
            .data_pipeline_data_process_configuration
            .as_ref()
            .and_then(|cfg| cfg.insights.as_ref())
            .and_then(|insights| insights.video.as_ref())
            .and_then(|video| video.frame_embedding.as_ref())
            .and_then(|fe| fe.snapshot.as_ref())
            .and_then(|snapshot| snapshot.interval)
        {
            if !interval.is_finite() {
                return Err(crate::Error::InvalidArgument("interval must be finite".into()));
            }
        }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_name_or_role_is_rejected() {
        for (name, role) in [("", "role-a"), ("pipe-a", ""), ("", "")] {
            let err = PutDataPipelineConfiguration {
                data_pipeline_name: name.to_string(),
                role: role.to_string(),
                configuration: DataPipelineConfiguration::default(),
            }
            .prepare()
            .unwrap_err();
            assert!(matches!(err, crate::Error::InvalidArgument(_)));
        }
    }
}
