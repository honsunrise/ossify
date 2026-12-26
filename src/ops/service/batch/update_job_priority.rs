//! UpdateJobPriority: change a batch-operation job's scheduling priority.
//!
//! `POST /?batchJobPriority&batchJobId=...&targetPriority=...` on the regional
//! OSS host. The request has no body.
//!
//! Official document:
//! <https://help.aliyun.com/zh/oss/developer-reference/updatejobpriority>

use std::future::Future;

use http::Method;

use super::{UpdateJobPriorityParams, UpdateJobPriorityResult};
use crate::body::NoneBody;
use crate::error::{Error, Result};
use crate::response::XmlResponseProcessor;
use crate::{Client, OperationScope, Ops, Prepared, Request};

/// The `UpdateJobPriority` operation.
pub struct UpdateJobPriority {
    pub batch_job_id: String,
    pub target_priority: u32,
}

impl Ops for UpdateJobPriority {
    const SCOPE: OperationScope = OperationScope::Service;

    type Response = XmlResponseProcessor<UpdateJobPriorityResult>;
    type Body = NoneBody;
    type Query = UpdateJobPriorityParams;

    fn prepare(self) -> Result<Prepared<UpdateJobPriorityParams>> {
        let params = UpdateJobPriorityParams::new(self.batch_job_id, self.target_priority);
        params.validate().map_err(Error::InvalidArgument)?;
        Ok(Prepared {
            method: Method::POST,
            query: Some(params),
            ..Default::default()
        })
    }
}

/// Trait for `UpdateJobPriority`.
pub trait UpdateJobPriorityOps {
    /// Set the job priority to `target_priority` (0–2147483647, larger values
    /// run sooner). Priority is best-effort, not a strict ordering guarantee.
    ///
    /// Official document:
    /// <https://help.aliyun.com/zh/oss/developer-reference/updatejobpriority>
    fn update_job_priority(
        &self,
        batch_job_id: impl Into<String>,
        target_priority: u32,
    ) -> impl Future<Output = Result<UpdateJobPriorityResult>>;
}

impl UpdateJobPriorityOps for Client {
    async fn update_job_priority(
        &self,
        batch_job_id: impl Into<String>,
        target_priority: u32,
    ) -> Result<UpdateJobPriorityResult> {
        self.request(UpdateJobPriority {
            batch_job_id: batch_job_id.into(),
            target_priority,
        })
        .await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prepare_serializes_priority_query() {
        let prepared = UpdateJobPriority {
            batch_job_id: "job-id".to_string(),
            target_priority: 20,
        }
        .prepare()
        .unwrap();
        assert_eq!(prepared.method, Method::POST);
        assert!(prepared.body.is_none());
        assert_eq!(
            crate::ser::to_string(prepared.query.as_ref().unwrap()).unwrap(),
            "batchJobId=job-id&batchJobPriority&targetPriority=20"
        );
    }

    #[test]
    fn prepare_rejects_priority_above_i32_max() {
        let error = UpdateJobPriority {
            batch_job_id: "job-id".to_string(),
            target_priority: i32::MAX as u32 + 1,
        }
        .prepare()
        .unwrap_err();
        assert!(matches!(error, Error::InvalidArgument(_)));
    }

    #[test]
    fn prepare_rejects_empty_batch_job_id() {
        let error = UpdateJobPriority {
            batch_job_id: String::new(),
            target_priority: 10,
        }
        .prepare()
        .unwrap_err();
        assert!(matches!(error, Error::InvalidArgument(_)));
    }
}
