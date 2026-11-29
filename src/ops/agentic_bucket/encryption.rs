//! Agentic Bucket default encryption template
//! (`PUT|GET|DELETE /?agenticBucket&encryption`).
//!
//! Bodies and responses reuse the classic bucket encryption models.
//!
//! Official documents:
//! - <https://help.aliyun.com/zh/oss/developer-reference/agenticbucket-attribute-apis>
//! - <https://help.aliyun.com/zh/oss/developer-reference/putbucketencryption>
//! - <https://help.aliyun.com/zh/oss/developer-reference/getbucketencryption>
//! - <https://help.aliyun.com/zh/oss/developer-reference/deletebucketencryption>

use std::future::Future;

use http::Method;
use serde::Serialize;

use crate::body::{NoneBody, XMLBody};
use crate::error::Result;
use crate::ops::bucket::ServerSideEncryptionRule;
use crate::response::{BodyResponseProcessor, EmptyResponseProcessor};
use crate::ser::OnlyKeyField;
use crate::{Client, Ops, Prepared, Request};

/// Compound query (`?agenticBucket&encryption`).
#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AgenticBucketEncryptionParams {
    agentic_bucket: OnlyKeyField,
    encryption: OnlyKeyField,
}

/// The `PutAgenticBucketEncryption` operation.
pub struct PutAgenticBucketEncryption {
    pub rule: ServerSideEncryptionRule,
}

impl Ops for PutAgenticBucketEncryption {
    type Response = EmptyResponseProcessor;
    type Body = XMLBody<ServerSideEncryptionRule>;
    type Query = AgenticBucketEncryptionParams;

    fn prepare(self) -> Result<Prepared<AgenticBucketEncryptionParams, ServerSideEncryptionRule>> {
        Ok(Prepared {
            method: Method::PUT,
            query: Some(AgenticBucketEncryptionParams::default()),
            body: Some(self.rule),
            ..Default::default()
        })
    }
}

pub trait PutAgenticBucketEncryptionOps {
    /// Set the default server-side encryption rule inherited by future Bucket
    /// Spaces.
    ///
    /// Official document:
    /// <https://help.aliyun.com/zh/oss/developer-reference/agenticbucket-attribute-apis>
    fn put_agentic_bucket_encryption(
        &self,
        rule: ServerSideEncryptionRule,
    ) -> impl Future<Output = Result<()>>;
}

impl PutAgenticBucketEncryptionOps for Client {
    async fn put_agentic_bucket_encryption(&self, rule: ServerSideEncryptionRule) -> Result<()> {
        self.request(PutAgenticBucketEncryption { rule }).await
    }
}

/// The `GetAgenticBucketEncryption` operation.
pub struct GetAgenticBucketEncryption;

impl Ops for GetAgenticBucketEncryption {
    type Response = BodyResponseProcessor<ServerSideEncryptionRule>;
    type Body = NoneBody;
    type Query = AgenticBucketEncryptionParams;

    fn prepare(self) -> Result<Prepared<AgenticBucketEncryptionParams>> {
        Ok(Prepared {
            method: Method::GET,
            query: Some(AgenticBucketEncryptionParams::default()),
            ..Default::default()
        })
    }
}

pub trait GetAgenticBucketEncryptionOps {
    /// Fetch the default encryption rule. Returns the service error when no
    /// rule is configured.
    ///
    /// Official document:
    /// <https://help.aliyun.com/zh/oss/developer-reference/agenticbucket-attribute-apis>
    fn get_agentic_bucket_encryption(&self) -> impl Future<Output = Result<ServerSideEncryptionRule>>;
}

impl GetAgenticBucketEncryptionOps for Client {
    async fn get_agentic_bucket_encryption(&self) -> Result<ServerSideEncryptionRule> {
        self.request(GetAgenticBucketEncryption).await
    }
}

/// The `DeleteAgenticBucketEncryption` operation.
pub struct DeleteAgenticBucketEncryption;

impl Ops for DeleteAgenticBucketEncryption {
    type Response = EmptyResponseProcessor;
    type Body = NoneBody;
    type Query = AgenticBucketEncryptionParams;

    fn prepare(self) -> Result<Prepared<AgenticBucketEncryptionParams>> {
        Ok(Prepared {
            method: Method::DELETE,
            query: Some(AgenticBucketEncryptionParams::default()),
            ..Default::default()
        })
    }
}

pub trait DeleteAgenticBucketEncryptionOps {
    /// Remove the default encryption rule from the template.
    ///
    /// Official document:
    /// <https://help.aliyun.com/zh/oss/developer-reference/agenticbucket-attribute-apis>
    fn delete_agentic_bucket_encryption(&self) -> impl Future<Output = Result<()>>;
}

impl DeleteAgenticBucketEncryptionOps for Client {
    async fn delete_agentic_bucket_encryption(&self) -> Result<()> {
        self.request(DeleteAgenticBucketEncryption).await
    }
}
