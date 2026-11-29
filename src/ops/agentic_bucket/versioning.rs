//! Agentic Bucket versioning template
//! (`PUT|GET /?agenticBucket&versioning`).
//!
//! Bodies and responses reuse the classic bucket versioning models.
//!
//! Official documents:
//! - <https://help.aliyun.com/zh/oss/developer-reference/agenticbucket-attribute-apis>
//! - <https://help.aliyun.com/zh/oss/developer-reference/putbucketversioning>
//! - <https://help.aliyun.com/zh/oss/developer-reference/getbucketversioning>

use std::future::Future;

use http::Method;
use serde::Serialize;

use crate::body::{NoneBody, XMLBody};
use crate::error::Result;
use crate::ops::bucket::{VersioningConfiguration, VersioningStatus};
use crate::response::{BodyResponseProcessor, EmptyResponseProcessor};
use crate::ser::OnlyKeyField;
use crate::{Client, Ops, Prepared, Request};

/// Compound query (`?agenticBucket&versioning`).
#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AgenticBucketVersioningParams {
    agentic_bucket: OnlyKeyField,
    versioning: OnlyKeyField,
}

/// The `PutAgenticBucketVersioning` operation.
pub struct PutAgenticBucketVersioning {
    pub config: VersioningConfiguration,
}

impl Ops for PutAgenticBucketVersioning {
    type Response = EmptyResponseProcessor;
    type Body = XMLBody<VersioningConfiguration>;
    type Query = AgenticBucketVersioningParams;

    fn prepare(self) -> Result<Prepared<AgenticBucketVersioningParams, VersioningConfiguration>> {
        Ok(Prepared {
            method: Method::PUT,
            query: Some(AgenticBucketVersioningParams::default()),
            body: Some(self.config),
            ..Default::default()
        })
    }
}

pub trait PutAgenticBucketVersioningOps {
    /// Enable or suspend versioning for future Bucket Spaces.
    ///
    /// Official document:
    /// <https://help.aliyun.com/zh/oss/developer-reference/agenticbucket-attribute-apis>
    fn put_agentic_bucket_versioning(&self, status: VersioningStatus) -> impl Future<Output = Result<()>>;
}

impl PutAgenticBucketVersioningOps for Client {
    async fn put_agentic_bucket_versioning(&self, status: VersioningStatus) -> Result<()> {
        self.request(PutAgenticBucketVersioning {
            config: VersioningConfiguration::new(status),
        })
        .await
    }
}

/// The `GetAgenticBucketVersioning` operation.
pub struct GetAgenticBucketVersioning;

impl Ops for GetAgenticBucketVersioning {
    type Response = BodyResponseProcessor<VersioningConfiguration>;
    type Body = NoneBody;
    type Query = AgenticBucketVersioningParams;

    fn prepare(self) -> Result<Prepared<AgenticBucketVersioningParams>> {
        Ok(Prepared {
            method: Method::GET,
            query: Some(AgenticBucketVersioningParams::default()),
            ..Default::default()
        })
    }
}

pub trait GetAgenticBucketVersioningOps {
    /// Fetch the versioning template. `status` is `None` when versioning has
    /// never been enabled.
    ///
    /// Official document:
    /// <https://help.aliyun.com/zh/oss/developer-reference/agenticbucket-attribute-apis>
    fn get_agentic_bucket_versioning(&self) -> impl Future<Output = Result<VersioningConfiguration>>;
}

impl GetAgenticBucketVersioningOps for Client {
    async fn get_agentic_bucket_versioning(&self) -> Result<VersioningConfiguration> {
        self.request(GetAgenticBucketVersioning).await
    }
}
