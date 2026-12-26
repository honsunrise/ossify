//! GetDataPipelineConfiguration.
//!
//! Official document:
//! <https://help.aliyun.com/zh/oss/developer-reference/getdatapipelineconfiguration>

use std::future::Future;

use http::Method;

use super::common::{ACTION_GET, DataPipelineNameParams};
use super::configuration::DataPipelineConfiguration;
use crate::body::NoneBody;
use crate::error::Result;
use crate::response::XmlResponseProcessor;
use crate::{Client, OperationScope, Ops, Prepared, Request};

/// The `GetDataPipelineConfiguration` operation
/// (`POST /?action=getDataPipelineConfiguration&dataPipeline&...`).
pub struct GetDataPipelineConfiguration {
    pub data_pipeline_name: String,
}

impl Ops for GetDataPipelineConfiguration {
    type Response = XmlResponseProcessor<DataPipelineConfiguration>;
    type Body = NoneBody;
    type Query = DataPipelineNameParams;

    const SCOPE: OperationScope = OperationScope::Service;

    fn prepare(self) -> Result<Prepared<DataPipelineNameParams>> {
        Ok(Prepared {
            method: Method::POST,
            query: Some(DataPipelineNameParams::try_new(ACTION_GET, self.data_pipeline_name)?),
            ..Default::default()
        })
    }
}

pub trait GetDataPipelineConfigurationOps {
    /// Fetch a DataPipeline configuration and its runtime status/phase.
    ///
    /// The response may contain a Bailian embedding configuration or an AI
    /// VibeStudio data-process configuration, never both. API keys are masked.
    ///
    /// Official document:
    /// <https://help.aliyun.com/zh/oss/developer-reference/getdatapipelineconfiguration>
    fn get_data_pipeline_configuration(
        &self,
        data_pipeline_name: impl Into<String>,
    ) -> impl Future<Output = Result<DataPipelineConfiguration>>;
}

impl GetDataPipelineConfigurationOps for Client {
    async fn get_data_pipeline_configuration(
        &self,
        data_pipeline_name: impl Into<String>,
    ) -> Result<DataPipelineConfiguration> {
        self.request(GetDataPipelineConfiguration {
            data_pipeline_name: data_pipeline_name.into(),
        })
        .await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_data_pipeline_name_is_rejected() {
        let err = GetDataPipelineConfiguration {
            data_pipeline_name: String::new(),
        }
        .prepare()
        .unwrap_err();
        assert!(matches!(err, crate::Error::InvalidArgument(_)));
    }
}
