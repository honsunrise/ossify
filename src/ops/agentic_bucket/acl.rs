//! Agentic Bucket ACL template (`PUT|GET /?agenticBucket&acl`).
//!
//! The request and response formats are identical to the classic bucket ACL
//! APIs, but the configuration is a template for *future* Bucket Spaces.
//!
//! Official documents:
//! - <https://help.aliyun.com/zh/oss/developer-reference/agenticbucket-attribute-apis>
//! - <https://help.aliyun.com/zh/oss/developer-reference/putbucketacl>
//! - <https://help.aliyun.com/zh/oss/developer-reference/getbucketacl>

use std::future::Future;

use http::{HeaderMap, HeaderName, Method};
use serde::Serialize;

use crate::body::ZeroBody;
use crate::error::Result;
use crate::ops::bucket::AccessControlPolicy;
use crate::ops::common::BucketAcl;
use crate::response::{BodyResponseProcessor, EmptyResponseProcessor};
use crate::ser::OnlyKeyField;
use crate::{Client, Ops, Prepared, Request};

/// Compound query (`?agenticBucket&acl`).
#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AgenticBucketAclParams {
    agentic_bucket: OnlyKeyField,
    acl: OnlyKeyField,
}

/// The `PutAgenticBucketAcl` operation. The ACL is supplied in the
/// `x-oss-acl` header, not the body.
pub struct PutAgenticBucketAcl {
    pub acl: BucketAcl,
}

impl Ops for PutAgenticBucketAcl {
    type Response = EmptyResponseProcessor;
    type Body = ZeroBody;
    type Query = AgenticBucketAclParams;

    fn prepare(self) -> Result<Prepared<AgenticBucketAclParams>> {
        let mut headers = HeaderMap::new();
        headers.insert(HeaderName::from_static("x-oss-acl"), self.acl.as_str().parse()?);

        Ok(Prepared {
            method: Method::PUT,
            query: Some(AgenticBucketAclParams::default()),
            headers: Some(headers),
            body: Some(()),
            ..Default::default()
        })
    }
}

pub trait PutAgenticBucketAclOps {
    /// Set the ACL template inherited by future Bucket Spaces.
    ///
    /// Official document:
    /// <https://help.aliyun.com/zh/oss/developer-reference/agenticbucket-attribute-apis>
    fn put_agentic_bucket_acl(&self, acl: BucketAcl) -> impl Future<Output = Result<()>>;
}

impl PutAgenticBucketAclOps for Client {
    async fn put_agentic_bucket_acl(&self, acl: BucketAcl) -> Result<()> {
        self.request(PutAgenticBucketAcl { acl }).await
    }
}

/// The `GetAgenticBucketAcl` operation.
pub struct GetAgenticBucketAcl;

impl Ops for GetAgenticBucketAcl {
    type Response = BodyResponseProcessor<AccessControlPolicy>;
    type Body = crate::body::NoneBody;
    type Query = AgenticBucketAclParams;

    fn prepare(self) -> Result<Prepared<AgenticBucketAclParams>> {
        Ok(Prepared {
            method: Method::GET,
            query: Some(AgenticBucketAclParams::default()),
            ..Default::default()
        })
    }
}

pub trait GetAgenticBucketAclOps {
    /// Fetch the ACL template. The response has the classic
    /// `<AccessControlPolicy>` shape.
    ///
    /// Official document:
    /// <https://help.aliyun.com/zh/oss/developer-reference/agenticbucket-attribute-apis>
    fn get_agentic_bucket_acl(&self) -> impl Future<Output = Result<AccessControlPolicy>>;
}

impl GetAgenticBucketAclOps for Client {
    async fn get_agentic_bucket_acl(&self) -> Result<AccessControlPolicy> {
        self.request(GetAgenticBucketAcl).await
    }
}
