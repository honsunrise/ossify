//! CreateJob: create an asynchronous batch-operation job.
//!
//! `POST /?batchJob` on the regional OSS host with a `<CreateJobRequest>` XML
//! body. This is an account-level operation, not a bucket operation.
//!
//! Official document:
//! <https://help.aliyun.com/zh/oss/developer-reference/createjob>

use std::future::Future;

use http::Method;

use super::{CreateJobParams, CreateJobRequest, CreateJobResult};
use crate::body::XMLBody;
use crate::error::{Error, Result};
use crate::response::XmlResponseProcessor;
use crate::{Client, OperationScope, Ops, Prepared, Request};

/// The `CreateJob` operation.
pub struct CreateJob {
    pub request: CreateJobRequest,
}

impl Ops for CreateJob {
    const SCOPE: OperationScope = OperationScope::Service;

    type Response = XmlResponseProcessor<CreateJobResult>;
    type Body = XMLBody<CreateJobRequest>;
    type Query = CreateJobParams;

    fn prepare(self) -> Result<Prepared<CreateJobParams, CreateJobRequest>> {
        self.request.validate().map_err(Error::InvalidArgument)?;
        Ok(Prepared {
            method: Method::POST,
            query: Some(CreateJobParams::default()),
            body: Some(self.request),
            ..Default::default()
        })
    }
}

/// Trait for `CreateJob`.
pub trait CreateJobOps {
    /// Create a batch-operation job and return its generated job ID.
    ///
    /// Exactly one `Manifest` or `KeyPrefixManifestGenerator` source is
    /// required, exactly one operation type must be selected, and
    /// `ClientRequestToken` makes retries idempotent. The service rejects
    /// invalid requests with a `4xx` API error.
    ///
    /// Official document:
    /// <https://help.aliyun.com/zh/oss/developer-reference/createjob>
    fn create_job(&self, request: CreateJobRequest) -> impl Future<Output = Result<CreateJobResult>>;
}

impl CreateJobOps for Client {
    async fn create_job(&self, request: CreateJobRequest) -> Result<CreateJobResult> {
        self.request(CreateJob { request }).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ops::common::Tag;
    use crate::ops::service::batch::{
        AddObjectTagging,
        BatchJobManifest,
        BatchJobManifestLocation,
        BatchJobManifestSpec,
        BatchJobReport,
        BatchOperation,
    };

    #[test]
    fn prepare_uses_service_scope_and_post_body() {
        let request = CreateJobRequest {
            confirmation_required: Some(false),
            operation: BatchOperation {
                add_object_tagging: Some(AddObjectTagging::new(vec![Tag::new("a", "b")])),
                ..Default::default()
            },
            report: BatchJobReport {
                bucket: "report-bucket".to_string(),
                enabled: true,
                ..Default::default()
            },
            client_request_token: "token".to_string(),
            manifest: Some(BatchJobManifest {
                location: BatchJobManifestLocation {
                    etag: None,
                    bucket: "manifest-bucket".to_string(),
                    object: "manifest.csv".to_string(),
                    version_id: None,
                },
                spec: BatchJobManifestSpec {
                    fields: Some("Bucket,Key".to_string()),
                    format: "OSS_BatchOperations_CSV_20250611".to_string(),
                },
            }),
            priority: 10,
            role_arn: "arn:acs:ram::1234567890123456:role/BatchRole".to_string(),
            ..Default::default()
        };
        let prepared = CreateJob { request }.prepare().unwrap();
        assert_eq!(prepared.method, Method::POST);
        assert_eq!(crate::ser::to_string(prepared.query.as_ref().unwrap()).unwrap(), "batchJob");
        assert!(prepared.body.is_some());
    }

    #[tokio::test]
    async fn response_processor_rejects_mismatched_batch_xml_root() {
        use http::header::CONTENT_TYPE;
        use http::{Response, StatusCode};

        use crate::response::ResponseProcessor;

        let wrong: reqwest::Response = Response::builder()
            .status(StatusCode::OK)
            .header(CONTENT_TYPE, "application/xml")
            .body("<UpdateJobStatusResult><JobId>existing-job</JobId><Status>Cancelled</Status></UpdateJobStatusResult>")
            .unwrap()
            .into();
        let err = <CreateJob as Ops>::Response::from_response(wrong)
            .await
            .unwrap_err();
        assert!(matches!(err, crate::Error::Other(_)), "unexpected error: {err:?}");
    }
}
