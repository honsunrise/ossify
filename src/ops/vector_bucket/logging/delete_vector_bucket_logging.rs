//! DeleteBucketLogging on a vector bucket.
//!
//! Official documents:
//! - <https://help.aliyun.com/zh/oss/developer-reference/apis-for-operations-on-vector-buckets/>
//! - <https://help.aliyun.com/zh/oss/developer-reference/deletebucketlogging>

use std::future::Future;

use http::Method;
use http::header::{CONTENT_TYPE, HeaderValue};

use crate::body::NoneBody;
use crate::error::Result;
use crate::ops::bucket::logging::DeleteBucketLoggingParams;
use crate::response::EmptyResponseProcessor;
use crate::{Client, OperationScope, Ops, Prepared, Request};

/// The `DeleteBucketLogging` operation for a vector bucket.
pub struct DeleteVectorBucketLogging;

impl Ops for DeleteVectorBucketLogging {
    const SCOPE: OperationScope = OperationScope::VectorBucket;

    type Response = EmptyResponseProcessor;
    type Body = NoneBody;
    type Query = DeleteBucketLoggingParams;

    fn prepare(self) -> Result<Prepared<DeleteBucketLoggingParams>> {
        let mut headers = http::HeaderMap::new();
        headers.insert(CONTENT_TYPE, HeaderValue::from_static("application/json"));
        Ok(Prepared {
            method: Method::DELETE,
            headers: Some(headers),
            query: Some(DeleteBucketLoggingParams::default()),
            ..Default::default()
        })
    }
}

pub trait DeleteVectorBucketLoggingOps {
    /// Disable access logging for the current vector bucket. The service
    /// returns `204 No Content` when logging was already disabled.
    ///
    /// Official documents:
    /// - <https://help.aliyun.com/zh/oss/developer-reference/apis-for-operations-on-vector-buckets/>
    /// - <https://help.aliyun.com/zh/oss/developer-reference/deletebucketlogging>
    fn delete_vector_bucket_logging(&self) -> impl Future<Output = Result<()>>;
}

impl DeleteVectorBucketLoggingOps for Client {
    async fn delete_vector_bucket_logging(&self) -> Result<()> {
        self.request(DeleteVectorBucketLogging).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn params_serialize_logging_key() {
        assert_eq!(crate::ser::to_string(&DeleteBucketLoggingParams::default()).unwrap(), "logging");
    }

    #[test]
    fn prepared_uses_delete_with_json_content_type() {
        let prepared = DeleteVectorBucketLogging.prepare().unwrap();
        assert_eq!(prepared.method, Method::DELETE);
        assert_eq!(prepared.headers.unwrap().get(CONTENT_TYPE).unwrap(), "application/json");
    }
}
