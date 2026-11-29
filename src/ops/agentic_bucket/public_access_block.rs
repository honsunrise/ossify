//! Agentic Bucket Block Public Access template
//! (`PUT|GET|DELETE /?agenticBucket&publicAccessBlock`).
//!
//! Bodies and responses reuse the shared
//! [`PublicAccessBlockConfiguration`] model.
//!
//! Official documents:
//! - <https://help.aliyun.com/zh/oss/developer-reference/agenticbucket-attribute-apis>
//! - <https://help.aliyun.com/zh/oss/developer-reference/putbucketpublicaccessblock>
//! - <https://help.aliyun.com/zh/oss/developer-reference/getbucketpublicaccessblock>
//! - <https://help.aliyun.com/zh/oss/developer-reference/deletebucketpublicaccessblock>

use std::future::Future;

use http::Method;
use serde::Serialize;

use crate::body::{NoneBody, XMLBody};
use crate::error::Result;
use crate::ops::common::PublicAccessBlockConfiguration;
use crate::response::{BodyResponseProcessor, EmptyResponseProcessor};
use crate::ser::OnlyKeyField;
use crate::{Client, Ops, Prepared, Request};

/// Compound query (`?agenticBucket&publicAccessBlock`).
#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AgenticBucketPublicAccessBlockParams {
    agentic_bucket: OnlyKeyField,
    public_access_block: OnlyKeyField,
}

/// The `PutAgenticBucketPublicAccessBlock` operation.
pub struct PutAgenticBucketPublicAccessBlock {
    pub block_public_access: bool,
}

impl Ops for PutAgenticBucketPublicAccessBlock {
    type Response = EmptyResponseProcessor;
    type Body = XMLBody<PublicAccessBlockConfiguration>;
    type Query = AgenticBucketPublicAccessBlockParams;

    fn prepare(
        self,
    ) -> Result<Prepared<AgenticBucketPublicAccessBlockParams, PublicAccessBlockConfiguration>> {
        Ok(Prepared {
            method: Method::PUT,
            query: Some(AgenticBucketPublicAccessBlockParams::default()),
            body: Some(PublicAccessBlockConfiguration {
                block_public_access: self.block_public_access,
            }),
            ..Default::default()
        })
    }
}

pub trait PutAgenticBucketPublicAccessBlockOps {
    /// Enable or disable Block Public Access for future Bucket Spaces.
    ///
    /// Official document:
    /// <https://help.aliyun.com/zh/oss/developer-reference/agenticbucket-attribute-apis>
    fn put_agentic_bucket_public_access_block(
        &self,
        block_public_access: bool,
    ) -> impl Future<Output = Result<()>>;
}

impl PutAgenticBucketPublicAccessBlockOps for Client {
    async fn put_agentic_bucket_public_access_block(&self, block_public_access: bool) -> Result<()> {
        self.request(PutAgenticBucketPublicAccessBlock { block_public_access })
            .await
    }
}

/// The `GetAgenticBucketPublicAccessBlock` operation.
pub struct GetAgenticBucketPublicAccessBlock;

impl Ops for GetAgenticBucketPublicAccessBlock {
    type Response = BodyResponseProcessor<PublicAccessBlockConfiguration>;
    type Body = NoneBody;
    type Query = AgenticBucketPublicAccessBlockParams;

    fn prepare(self) -> Result<Prepared<AgenticBucketPublicAccessBlockParams>> {
        Ok(Prepared {
            method: Method::GET,
            query: Some(AgenticBucketPublicAccessBlockParams::default()),
            ..Default::default()
        })
    }
}

pub trait GetAgenticBucketPublicAccessBlockOps {
    /// Fetch the Block Public Access template.
    ///
    /// Official document:
    /// <https://help.aliyun.com/zh/oss/developer-reference/agenticbucket-attribute-apis>
    fn get_agentic_bucket_public_access_block(
        &self,
    ) -> impl Future<Output = Result<PublicAccessBlockConfiguration>>;
}

impl GetAgenticBucketPublicAccessBlockOps for Client {
    async fn get_agentic_bucket_public_access_block(&self) -> Result<PublicAccessBlockConfiguration> {
        self.request(GetAgenticBucketPublicAccessBlock).await
    }
}

/// The `DeleteAgenticBucketPublicAccessBlock` operation.
pub struct DeleteAgenticBucketPublicAccessBlock;

impl Ops for DeleteAgenticBucketPublicAccessBlock {
    type Response = EmptyResponseProcessor;
    type Body = NoneBody;
    type Query = AgenticBucketPublicAccessBlockParams;

    fn prepare(self) -> Result<Prepared<AgenticBucketPublicAccessBlockParams>> {
        Ok(Prepared {
            method: Method::DELETE,
            query: Some(AgenticBucketPublicAccessBlockParams::default()),
            ..Default::default()
        })
    }
}

pub trait DeleteAgenticBucketPublicAccessBlockOps {
    /// Remove the Block Public Access template.
    ///
    /// Official document:
    /// <https://help.aliyun.com/zh/oss/developer-reference/agenticbucket-attribute-apis>
    fn delete_agentic_bucket_public_access_block(&self) -> impl Future<Output = Result<()>>;
}

impl DeleteAgenticBucketPublicAccessBlockOps for Client {
    async fn delete_agentic_bucket_public_access_block(&self) -> Result<()> {
        self.request(DeleteAgenticBucketPublicAccessBlock).await
    }
}
