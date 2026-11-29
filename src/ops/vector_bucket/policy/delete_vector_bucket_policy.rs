//! DeleteBucketPolicy on a vector bucket.
//!
//! Official documents:
//! - <https://help.aliyun.com/zh/oss/developer-reference/apis-for-operations-on-vector-buckets/>
//! - <https://help.aliyun.com/zh/oss/developer-reference/deletebucketpolicy>

use std::future::Future;

use http::Method;
use http::header::{CONTENT_TYPE, HeaderValue};

use crate::body::NoneBody;
use crate::error::Result;
use crate::ops::bucket::policy::DeleteBucketPolicyParams;
use crate::response::EmptyResponseProcessor;
use crate::{Client, OperationScope, Ops, Prepared, Request};

/// The `DeleteBucketPolicy` operation for a vector bucket.
pub struct DeleteVectorBucketPolicy;

impl Ops for DeleteVectorBucketPolicy {
    const SCOPE: OperationScope = OperationScope::VectorBucket;

    type Response = EmptyResponseProcessor;
    type Body = NoneBody;
    type Query = DeleteBucketPolicyParams;

    fn prepare(self) -> Result<Prepared<DeleteBucketPolicyParams>> {
        let mut headers = http::HeaderMap::new();
        headers.insert(CONTENT_TYPE, HeaderValue::from_static("application/json"));
        Ok(Prepared {
            method: Method::DELETE,
            headers: Some(headers),
            query: Some(DeleteBucketPolicyParams::default()),
            ..Default::default()
        })
    }
}

pub trait DeleteVectorBucketPolicyOps {
    /// Delete the authorization policy of the current vector bucket.
    ///
    /// Official documents:
    /// - <https://help.aliyun.com/zh/oss/developer-reference/apis-for-operations-on-vector-buckets/>
    /// - <https://help.aliyun.com/zh/oss/developer-reference/deletebucketpolicy>
    fn delete_vector_bucket_policy(&self) -> impl Future<Output = Result<()>>;
}

impl DeleteVectorBucketPolicyOps for Client {
    async fn delete_vector_bucket_policy(&self) -> Result<()> {
        self.request(DeleteVectorBucketPolicy).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn params_serialize_policy_key() {
        assert_eq!(crate::ser::to_string(&DeleteBucketPolicyParams::default()).unwrap(), "policy");
    }

    #[test]
    fn prepared_uses_delete_with_json_content_type() {
        let prepared = DeleteVectorBucketPolicy.prepare().unwrap();
        assert_eq!(prepared.method, Method::DELETE);
        assert_eq!(prepared.headers.unwrap().get(CONTENT_TYPE).unwrap(), "application/json");
    }
}
