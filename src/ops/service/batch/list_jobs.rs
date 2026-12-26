//! ListJobs: list batch-operation jobs.
//!
//! `GET /?batchJob&...` on the regional OSS host. The response is paginated by
//! `NextToken`, which the caller passes back as `continuation-token`.
//!
//! Official document:
//! <https://help.aliyun.com/zh/oss/developer-reference/listjobs>

use std::future::Future;

use http::Method;

use super::{ListJobsParams, ListJobsResult};
use crate::body::NoneBody;
use crate::error::{Error, Result};
use crate::response::XmlResponseProcessor;
use crate::{Client, OperationScope, Ops, Prepared, Request};

/// The `ListJobs` operation.
pub struct ListJobs {
    pub params: ListJobsParams,
}

impl Ops for ListJobs {
    const SCOPE: OperationScope = OperationScope::Service;

    type Response = XmlResponseProcessor<ListJobsResult>;
    type Body = NoneBody;
    type Query = ListJobsParams;

    fn prepare(self) -> Result<Prepared<ListJobsParams>> {
        self.params.validate().map_err(Error::InvalidArgument)?;
        Ok(Prepared {
            method: Method::GET,
            query: Some(self.params),
            ..Default::default()
        })
    }
}

/// Trait for `ListJobs`.
pub trait ListJobsOps {
    /// List batch-operation jobs, newest first.
    ///
    /// `max-keys` accepts 1–1000 (default 100). When
    /// [`ListJobsResult::next_token`] is present, pass it as
    /// [`ListJobsParams::continuation_token`] to fetch the next page.
    ///
    /// Official document:
    /// <https://help.aliyun.com/zh/oss/developer-reference/listjobs>
    fn list_jobs(&self, params: Option<ListJobsParams>) -> impl Future<Output = Result<ListJobsResult>>;
}

impl ListJobsOps for Client {
    async fn list_jobs(&self, params: Option<ListJobsParams>) -> Result<ListJobsResult> {
        self.request(ListJobs {
            params: params.unwrap_or_default(),
        })
        .await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prepare_serializes_all_filters() {
        let prepared = ListJobs {
            params: ListJobsParams::new()
                .batch_job_statuses("Complete")
                .continuation_token("next")
                .max_keys(10),
        }
        .prepare()
        .unwrap();
        assert_eq!(prepared.method, Method::GET);
        assert_eq!(
            crate::ser::to_string(prepared.query.as_ref().unwrap()).unwrap(),
            "batchJob&batchJobStatuses=Complete&continuation-token=next&max-keys=10"
        );
    }

    #[test]
    fn prepare_rejects_out_of_range_max_keys() {
        let error = ListJobs {
            params: ListJobsParams::new().max_keys(0),
        }
        .prepare()
        .unwrap_err();
        assert!(matches!(error, Error::InvalidArgument(_)));
    }

    #[test]
    fn prepare_rejects_empty_batch_job_statuses() {
        let error = ListJobs {
            params: ListJobsParams::new().batch_job_statuses(""),
        }
        .prepare()
        .unwrap_err();
        assert!(matches!(error, Error::InvalidArgument(_)));
    }
}
