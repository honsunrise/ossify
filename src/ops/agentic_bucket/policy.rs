//! Agentic Bucket policy template (`PUT|GET|DELETE /?agenticBucket&policy`).
//!
//! The policy body is a raw JSON document, exactly like the classic bucket
//! policy API.
//!
//! Official documents:
//! - <https://help.aliyun.com/zh/oss/developer-reference/agenticbucket-attribute-apis>
//! - <https://help.aliyun.com/zh/oss/developer-reference/putbucketpolicy>
//! - <https://help.aliyun.com/zh/oss/developer-reference/getbucketpolicy>
//! - <https://help.aliyun.com/zh/oss/developer-reference/deletebucketpolicy>

use std::future::Future;

use bytes::Bytes;
use http::Method;
use serde::Serialize;

use crate::body::{ChecksummedBytesBody, NoneBody};
use crate::error::Result;
use crate::response::{BinaryResponseProcessor, EmptyResponseProcessor};
use crate::ser::OnlyKeyField;
use crate::{Client, Ops, Prepared, Request};

/// Compound query (`?agenticBucket&policy`).
#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AgenticBucketPolicyParams {
    agentic_bucket: OnlyKeyField,
    policy: OnlyKeyField,
}

/// The `PutAgenticBucketPolicy` operation.
pub struct PutAgenticBucketPolicy {
    pub policy: Bytes,
}

impl Ops for PutAgenticBucketPolicy {
    type Response = EmptyResponseProcessor;
    type Body = ChecksummedBytesBody;
    type Query = AgenticBucketPolicyParams;

    fn prepare(self) -> Result<Prepared<AgenticBucketPolicyParams, (Bytes, &'static str)>> {
        Ok(Prepared {
            method: Method::PUT,
            query: Some(AgenticBucketPolicyParams::default()),
            body: Some((self.policy, "application/json")),
            ..Default::default()
        })
    }
}

pub trait PutAgenticBucketPolicyOps {
    /// Set the policy template inherited by future Bucket Spaces.
    ///
    /// Official document:
    /// <https://help.aliyun.com/zh/oss/developer-reference/agenticbucket-attribute-apis>
    fn put_agentic_bucket_policy(&self, policy: impl Into<Bytes>) -> impl Future<Output = Result<()>>;
}

impl PutAgenticBucketPolicyOps for Client {
    async fn put_agentic_bucket_policy(&self, policy: impl Into<Bytes>) -> Result<()> {
        self.request(PutAgenticBucketPolicy {
            policy: policy.into(),
        })
        .await
    }
}

/// The `GetAgenticBucketPolicy` operation.
pub struct GetAgenticBucketPolicy;

impl Ops for GetAgenticBucketPolicy {
    type Response = BinaryResponseProcessor;
    type Body = NoneBody;
    type Query = AgenticBucketPolicyParams;

    fn prepare(self) -> Result<Prepared<AgenticBucketPolicyParams>> {
        Ok(Prepared {
            method: Method::GET,
            query: Some(AgenticBucketPolicyParams::default()),
            ..Default::default()
        })
    }
}

pub trait GetAgenticBucketPolicyOps {
    /// Fetch the raw JSON policy template.
    ///
    /// Official document:
    /// <https://help.aliyun.com/zh/oss/developer-reference/agenticbucket-attribute-apis>
    fn get_agentic_bucket_policy(&self) -> impl Future<Output = Result<Bytes>>;
}

impl GetAgenticBucketPolicyOps for Client {
    async fn get_agentic_bucket_policy(&self) -> Result<Bytes> {
        self.request(GetAgenticBucketPolicy).await
    }
}

/// The `DeleteAgenticBucketPolicy` operation.
pub struct DeleteAgenticBucketPolicy;

impl Ops for DeleteAgenticBucketPolicy {
    type Response = EmptyResponseProcessor;
    type Body = NoneBody;
    type Query = AgenticBucketPolicyParams;

    fn prepare(self) -> Result<Prepared<AgenticBucketPolicyParams>> {
        Ok(Prepared {
            method: Method::DELETE,
            query: Some(AgenticBucketPolicyParams::default()),
            ..Default::default()
        })
    }
}

pub trait DeleteAgenticBucketPolicyOps {
    /// Remove the policy template.
    ///
    /// Official document:
    /// <https://help.aliyun.com/zh/oss/developer-reference/agenticbucket-attribute-apis>
    fn delete_agentic_bucket_policy(&self) -> impl Future<Output = Result<()>>;
}

impl DeleteAgenticBucketPolicyOps for Client {
    async fn delete_agentic_bucket_policy(&self) -> Result<()> {
        self.request(DeleteAgenticBucketPolicy).await
    }
}
