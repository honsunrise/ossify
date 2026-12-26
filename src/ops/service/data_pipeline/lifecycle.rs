//! Delete, pause, and restart DataPipeline rules.
//!
//! All three are account/region-level POST actions on the normal OSS service
//! endpoint. They address the rule by `dataPipelineName` and have no body.
//!
//! Official documents:
//! - <https://help.aliyun.com/zh/oss/developer-reference/deletedatapipelineconfiguration>
//! - <https://help.aliyun.com/zh/oss/developer-reference/pausedatapipeline>
//! - <https://help.aliyun.com/zh/oss/developer-reference/restartdatapipeline>

use std::future::Future;

use http::Method;

use super::common::{ACTION_DELETE, ACTION_PAUSE, ACTION_RESTART, DataPipelineNameParams};
use crate::body::NoneBody;
use crate::error::Result;
use crate::response::EmptyResponseProcessor;
use crate::{Client, OperationScope, Ops, Prepared, Request};

/// The `DeleteDataPipelineConfiguration` operation.
///
/// Only `Ready`, `Paused`, and `Failed` rules can be deleted; pause a
/// `Running` rule first.
pub struct DeleteDataPipelineConfiguration {
    pub data_pipeline_name: String,
}

impl Ops for DeleteDataPipelineConfiguration {
    type Response = EmptyResponseProcessor;
    type Body = NoneBody;
    type Query = DataPipelineNameParams;

    const SCOPE: OperationScope = OperationScope::Service;

    fn prepare(self) -> Result<Prepared<DataPipelineNameParams>> {
        Ok(Prepared {
            method: Method::POST,
            query: Some(DataPipelineNameParams::try_new(ACTION_DELETE, self.data_pipeline_name)?),
            ..Default::default()
        })
    }
}

pub trait DeleteDataPipelineConfigurationOps {
    /// Delete a DataPipeline rule. Deleting a missing rule returns
    /// `NoSuchDataPipeline` (404).
    ///
    /// Official document:
    /// <https://help.aliyun.com/zh/oss/developer-reference/deletedatapipelineconfiguration>
    fn delete_data_pipeline_configuration(
        &self,
        data_pipeline_name: impl Into<String>,
    ) -> impl Future<Output = Result<()>>;
}

impl DeleteDataPipelineConfigurationOps for Client {
    async fn delete_data_pipeline_configuration(&self, data_pipeline_name: impl Into<String>) -> Result<()> {
        self.request(DeleteDataPipelineConfiguration {
            data_pipeline_name: data_pipeline_name.into(),
        })
        .await
    }
}

/// The `PauseDataPipeline` operation. `Ready` and `Running` rules can be
/// paused.
pub struct PauseDataPipeline {
    pub data_pipeline_name: String,
}

impl Ops for PauseDataPipeline {
    type Response = EmptyResponseProcessor;
    type Body = NoneBody;
    type Query = DataPipelineNameParams;

    const SCOPE: OperationScope = OperationScope::Service;

    fn prepare(self) -> Result<Prepared<DataPipelineNameParams>> {
        Ok(Prepared {
            method: Method::POST,
            query: Some(DataPipelineNameParams::try_new(ACTION_PAUSE, self.data_pipeline_name)?),
            ..Default::default()
        })
    }
}

pub trait PauseDataPipelineOps {
    /// Pause a DataPipeline rule.
    ///
    /// Official document:
    /// <https://help.aliyun.com/zh/oss/developer-reference/pausedatapipeline>
    fn pause_data_pipeline(&self, data_pipeline_name: impl Into<String>) -> impl Future<Output = Result<()>>;
}

impl PauseDataPipelineOps for Client {
    async fn pause_data_pipeline(&self, data_pipeline_name: impl Into<String>) -> Result<()> {
        self.request(PauseDataPipeline {
            data_pipeline_name: data_pipeline_name.into(),
        })
        .await
    }
}

/// The `RestartDataPipeline` operation. Only `Paused` rules can be restarted.
pub struct RestartDataPipeline {
    pub data_pipeline_name: String,
}

impl Ops for RestartDataPipeline {
    type Response = EmptyResponseProcessor;
    type Body = NoneBody;
    type Query = DataPipelineNameParams;

    const SCOPE: OperationScope = OperationScope::Service;

    fn prepare(self) -> Result<Prepared<DataPipelineNameParams>> {
        Ok(Prepared {
            method: Method::POST,
            query: Some(DataPipelineNameParams::try_new(ACTION_RESTART, self.data_pipeline_name)?),
            ..Default::default()
        })
    }
}

pub trait RestartDataPipelineOps {
    /// Restart a paused DataPipeline rule.
    ///
    /// Official document:
    /// <https://help.aliyun.com/zh/oss/developer-reference/restartdatapipeline>
    fn restart_data_pipeline(
        &self,
        data_pipeline_name: impl Into<String>,
    ) -> impl Future<Output = Result<()>>;
}

impl RestartDataPipelineOps for Client {
    async fn restart_data_pipeline(&self, data_pipeline_name: impl Into<String>) -> Result<()> {
        self.request(RestartDataPipeline {
            data_pipeline_name: data_pipeline_name.into(),
        })
        .await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_data_pipeline_name_is_rejected_by_lifecycle_ops() {
        assert!(matches!(
            DeleteDataPipelineConfiguration {
                data_pipeline_name: String::new(),
            }
            .prepare(),
            Err(crate::Error::InvalidArgument(_))
        ));
        assert!(matches!(
            PauseDataPipeline {
                data_pipeline_name: String::new(),
            }
            .prepare(),
            Err(crate::Error::InvalidArgument(_))
        ));
        assert!(matches!(
            RestartDataPipeline {
                data_pipeline_name: String::new(),
            }
            .prepare(),
            Err(crate::Error::InvalidArgument(_))
        ));
    }
}
