//! GetBucketPolicy on a vector bucket.
//!
//! The vector service returns the same raw JSON policy document as the
//! ordinary bucket API.
//!
//! Official documents:
//! - <https://help.aliyun.com/zh/oss/developer-reference/apis-for-operations-on-vector-buckets/>
//! - <https://help.aliyun.com/zh/oss/developer-reference/getbucketpolicy>

use std::future::Future;

use bytes::Bytes;
use http::Method;
use http::header::{CONTENT_TYPE, HeaderValue};

use crate::body::NoneBody;
use crate::error::Result;
use crate::ops::bucket::policy::GetBucketPolicyParams;
use crate::response::BinaryResponseProcessor;
use crate::{Client, OperationScope, Ops, Prepared, Request};

/// The `GetBucketPolicy` operation for a vector bucket.
pub struct GetVectorBucketPolicy;

impl Ops for GetVectorBucketPolicy {
    const SCOPE: OperationScope = OperationScope::VectorBucket;

    type Response = BinaryResponseProcessor;
    type Body = NoneBody;
    type Query = GetBucketPolicyParams;

    fn prepare(self) -> Result<Prepared<GetBucketPolicyParams>> {
        let mut headers = http::HeaderMap::new();
        headers.insert(CONTENT_TYPE, HeaderValue::from_static("application/json"));
        Ok(Prepared {
            method: Method::GET,
            headers: Some(headers),
            query: Some(GetBucketPolicyParams::default()),
            ..Default::default()
        })
    }
}

pub trait GetVectorBucketPolicyOps {
    /// Retrieve the raw JSON policy document configured on the current vector
    /// bucket. Returns `NoSuchBucketPolicy` when no policy is configured.
    ///
    /// Official documents:
    /// - <https://help.aliyun.com/zh/oss/developer-reference/apis-for-operations-on-vector-buckets/>
    /// - <https://help.aliyun.com/zh/oss/developer-reference/getbucketpolicy>
    fn get_vector_bucket_policy(&self) -> impl Future<Output = Result<Bytes>>;
}

impl GetVectorBucketPolicyOps for Client {
    async fn get_vector_bucket_policy(&self) -> Result<Bytes> {
        self.request(GetVectorBucketPolicy).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn params_serialize_policy_key() {
        assert_eq!(crate::ser::to_string(&GetBucketPolicyParams::default()).unwrap(), "policy");
    }

    #[test]
    fn prepared_uses_get_with_json_content_type() {
        let prepared = GetVectorBucketPolicy.prepare().unwrap();
        assert_eq!(prepared.method, Method::GET);
        assert_eq!(prepared.headers.unwrap().get(CONTENT_TYPE).unwrap(), "application/json");
    }
}
