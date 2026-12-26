//! UpdateJobStatus: confirm or cancel a batch-operation job.
//!
//! `POST /?batchJobStatus&batchJobId=...&requestedJobStatus=...` on the
//! regional OSS host. The request has no body.
//!
//! Official document:
//! <https://help.aliyun.com/zh/oss/developer-reference/updatejobstatus>

use std::future::Future;

use http::Method;

use super::{RequestedJobStatus, UpdateJobStatusParams, UpdateJobStatusResult};
use crate::body::NoneBody;
use crate::error::{Error, Result};
use crate::response::XmlResponseProcessor;
use crate::{Client, OperationScope, Ops, Prepared, Request};

/// The `UpdateJobStatus` operation.
pub struct UpdateJobStatus {
    pub batch_job_id: String,
    pub requested_job_status: RequestedJobStatus,
    pub status_update_reason: Option<String>,
}

impl Ops for UpdateJobStatus {
    const SCOPE: OperationScope = OperationScope::Service;

    type Response = XmlResponseProcessor<UpdateJobStatusResult>;
    type Body = NoneBody;
    type Query = UpdateJobStatusParams;

    fn prepare(self) -> Result<Prepared<UpdateJobStatusParams>> {
        let mut params = UpdateJobStatusParams::new(self.batch_job_id, self.requested_job_status);
        params.status_update_reason = self.status_update_reason;
        params.validate().map_err(Error::InvalidArgument)?;
        Ok(Prepared {
            method: Method::POST,
            query: Some(params),
            ..Default::default()
        })
    }
}

/// Trait for `UpdateJobStatus`.
pub trait UpdateJobStatusOps {
    /// Request a job status transition.
    ///
    /// `Cancelled` is valid unless the job is already
    /// `Cancelled`/`Cancelling`/`Complete`/`Completing`/`Failed`/`Failing`.
    /// `Ready` confirms a `Suspended` job and is allowed from `Suspended` or
    /// `Preparing`. An optional reason must contain 1–256 characters.
    ///
    /// Official document:
    /// <https://help.aliyun.com/zh/oss/developer-reference/updatejobstatus>
    fn update_job_status(
        &self,
        batch_job_id: impl Into<String>,
        requested_job_status: RequestedJobStatus,
        status_update_reason: Option<String>,
    ) -> impl Future<Output = Result<UpdateJobStatusResult>>;
}

impl UpdateJobStatusOps for Client {
    async fn update_job_status(
        &self,
        batch_job_id: impl Into<String>,
        requested_job_status: RequestedJobStatus,
        status_update_reason: Option<String>,
    ) -> Result<UpdateJobStatusResult> {
        self.request(UpdateJobStatus {
            batch_job_id: batch_job_id.into(),
            requested_job_status,
            status_update_reason,
        })
        .await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prepare_serializes_status_query() {
        let prepared = UpdateJobStatus {
            batch_job_id: "job-id".to_string(),
            requested_job_status: RequestedJobStatus::Cancelled,
            status_update_reason: Some("user requested cancellation".to_string()),
        }
        .prepare()
        .unwrap();
        assert_eq!(prepared.method, Method::POST);
        assert!(prepared.body.is_none());
        assert_eq!(
            crate::ser::to_string(prepared.query.as_ref().unwrap()).unwrap(),
            "batchJobId=job-id&batchJobStatus&requestedJobStatus=Cancelled&statusUpdateReason=user%20requested%20cancellation"
        );
    }

    #[test]
    fn prepare_rejects_empty_reason() {
        let error = UpdateJobStatus {
            batch_job_id: "job-id".to_string(),
            requested_job_status: RequestedJobStatus::Ready,
            status_update_reason: Some(String::new()),
        }
        .prepare()
        .unwrap_err();
        assert!(matches!(error, Error::InvalidArgument(_)));
    }

    #[test]
    fn prepare_rejects_empty_batch_job_id() {
        let error = UpdateJobStatus {
            batch_job_id: String::new(),
            requested_job_status: RequestedJobStatus::Ready,
            status_update_reason: None,
        }
        .prepare()
        .unwrap_err();
        assert!(matches!(error, Error::InvalidArgument(_)));
    }
}
