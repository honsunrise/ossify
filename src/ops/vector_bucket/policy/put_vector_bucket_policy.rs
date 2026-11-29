//! PutBucketPolicy on a vector bucket.
//!
//! The vector service reuses the ordinary bucket policy API. Only the host
//! (an `oss-vectors` endpoint) and the JSON transport differ; this operation
//! already carried a JSON body on the ordinary endpoint, so the request is
//! byte-for-byte compatible.
//!
//! Official documents:
//! - <https://help.aliyun.com/zh/oss/developer-reference/apis-for-operations-on-vector-buckets/>
//! - <https://help.aliyun.com/zh/oss/developer-reference/putbucketpolicy>

use std::future::Future;

use bytes::Bytes;
use http::Method;

use crate::body::ChecksummedBytesBody;
use crate::error::Result;
use crate::ops::bucket::policy::PutBucketPolicyParams;
use crate::response::EmptyResponseProcessor;
use crate::{Client, OperationScope, Ops, Prepared, Request};

/// The `PutBucketPolicy` operation for a vector bucket.
pub struct PutVectorBucketPolicy {
    /// Raw JSON policy document. The resource ARNs must use the
    /// `acs:ossvector:<region>:<uid>:bucket/<name>/*` form.
    pub policy: Bytes,
}

impl Ops for PutVectorBucketPolicy {
    const SCOPE: OperationScope = OperationScope::VectorBucket;

    type Response = EmptyResponseProcessor;
    type Body = ChecksummedBytesBody;
    type Query = PutBucketPolicyParams;

    fn prepare(self) -> Result<Prepared<PutBucketPolicyParams, (Bytes, &'static str)>> {
        Ok(Prepared {
            method: Method::PUT,
            query: Some(PutBucketPolicyParams::default()),
            body: Some((self.policy, "application/json")),
            ..Default::default()
        })
    }
}

pub trait PutVectorBucketPolicyOps {
    /// Set the authorization policy of the current vector bucket.
    ///
    /// The payload is the same JSON policy document accepted by
    /// [`PutBucketPolicy`](crate::ops::bucket::policy::PutBucketPolicy), but
    /// resources normally use `acs:ossvector:...` ARNs.
    ///
    /// Official documents:
    /// - <https://help.aliyun.com/zh/oss/developer-reference/apis-for-operations-on-vector-buckets/>
    /// - <https://help.aliyun.com/zh/oss/developer-reference/putbucketpolicy>
    fn put_vector_bucket_policy(&self, policy: impl Into<Bytes>) -> impl Future<Output = Result<()>>;
}

impl PutVectorBucketPolicyOps for Client {
    async fn put_vector_bucket_policy(&self, policy: impl Into<Bytes>) -> Result<()> {
        self.request(PutVectorBucketPolicy {
            policy: policy.into(),
        })
        .await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn params_serialize_policy_key() {
        assert_eq!(crate::ser::to_string(&PutBucketPolicyParams::default()).unwrap(), "policy");
    }

    #[test]
    fn prepared_uses_put_with_json_body() {
        let json = br#"{"Version":"1","Statement":[]}"#;
        let prepared = PutVectorBucketPolicy {
            policy: Bytes::from_static(json),
        }
        .prepare()
        .unwrap();
        assert_eq!(prepared.method, Method::PUT);
        let (bytes, content_type) = prepared.body.unwrap();
        assert_eq!(content_type, "application/json");
        assert_eq!(bytes.as_ref(), json);
    }
}
