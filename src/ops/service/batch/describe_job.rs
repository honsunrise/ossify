//! DescribeJob: query the details and status of a batch-operation job.
//!
//! `GET /?batchJob&batchJobId=...` on the regional OSS host.
//!
//! Official document:
//! <https://help.aliyun.com/zh/oss/developer-reference/describejob>

use std::future::Future;

use http::Method;

use super::{DescribeJobParams, DescribeJobResult};
use crate::body::NoneBody;
use crate::error::{Error, Result};
use crate::response::XmlResponseProcessor;
use crate::{Client, OperationScope, Ops, Prepared, Request};

/// The `DescribeJob` operation.
pub struct DescribeJob {
    pub batch_job_id: String,
}

impl Ops for DescribeJob {
    const SCOPE: OperationScope = OperationScope::Service;

    type Response = XmlResponseProcessor<DescribeJobResult>;
    type Body = NoneBody;
    type Query = DescribeJobParams;

    fn prepare(self) -> Result<Prepared<DescribeJobParams>> {
        let params = DescribeJobParams::new(self.batch_job_id);
        params.validate().map_err(Error::InvalidArgument)?;
        Ok(Prepared {
            method: Method::GET,
            query: Some(params),
            ..Default::default()
        })
    }
}

/// Trait for `DescribeJob`.
pub trait DescribeJobOps {
    /// Query a batch-operation job, including its status, progress, failure
    /// reasons, and original configuration.
    ///
    /// Official document:
    /// <https://help.aliyun.com/zh/oss/developer-reference/describejob>
    fn describe_job(
        &self,
        batch_job_id: impl Into<String>,
    ) -> impl Future<Output = Result<DescribeJobResult>>;
}

impl DescribeJobOps for Client {
    async fn describe_job(&self, batch_job_id: impl Into<String>) -> Result<DescribeJobResult> {
        self.request(DescribeJob {
            batch_job_id: batch_job_id.into(),
        })
        .await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prepare_uses_service_scope_and_job_query() {
        let prepared = DescribeJob {
            batch_job_id: "job-id".to_string(),
        }
        .prepare()
        .unwrap();
        assert_eq!(prepared.method, Method::GET);
        assert!(prepared.body.is_none());
        assert_eq!(
            crate::ser::to_string(prepared.query.as_ref().unwrap()).unwrap(),
            "batchJob&batchJobId=job-id"
        );
    }

    #[test]
    fn prepare_rejects_empty_batch_job_id() {
        let error = DescribeJob {
            batch_job_id: String::new(),
        }
        .prepare()
        .unwrap_err();
        assert!(matches!(error, Error::InvalidArgument(_)));
    }
}
