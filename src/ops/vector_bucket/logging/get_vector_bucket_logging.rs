//! GetBucketLogging on a vector bucket.
//!
//! The vector service returns a JSON root object:
//!
//! ```json
//! {
//!   "BucketLoggingStatus": {
//!     "LoggingEnabled": { ... }
//!   }
//! }
//! ```
//!
//! When logging is disabled the root object is still returned with an empty
//! `BucketLoggingStatus` value.
//!
//! Official documents:
//! - <https://help.aliyun.com/zh/oss/developer-reference/apis-for-operations-on-vector-buckets/>
//! - <https://help.aliyun.com/zh/oss/developer-reference/getbucketlogging>

use std::future::Future;

use http::Method;
use http::header::{CONTENT_TYPE, HeaderValue};

pub use super::put_vector_bucket_logging::VectorBucketLoggingStatus;
use crate::body::NoneBody;
use crate::error::Result;
use crate::ops::bucket::logging::GetBucketLoggingParams;
use crate::response::BodyResponseProcessor;
use crate::{Client, OperationScope, Ops, Prepared, Request};

/// The `GetBucketLogging` operation for a vector bucket.
pub struct GetVectorBucketLogging;

impl Ops for GetVectorBucketLogging {
    const SCOPE: OperationScope = OperationScope::VectorBucket;

    type Response = BodyResponseProcessor<VectorBucketLoggingStatus>;
    type Body = NoneBody;
    type Query = GetBucketLoggingParams;

    fn prepare(self) -> Result<Prepared<GetBucketLoggingParams>> {
        let mut headers = http::HeaderMap::new();
        headers.insert(CONTENT_TYPE, HeaderValue::from_static("application/json"));
        Ok(Prepared {
            method: Method::GET,
            headers: Some(headers),
            query: Some(GetBucketLoggingParams::default()),
            ..Default::default()
        })
    }
}

pub trait GetVectorBucketLoggingOps {
    /// Query the access-logging configuration of the current vector bucket.
    /// The returned root object contains an empty
    /// [`VectorBucketLoggingStatus::bucket_logging_status`] when logging is
    /// disabled.
    ///
    /// Official documents:
    /// - <https://help.aliyun.com/zh/oss/developer-reference/apis-for-operations-on-vector-buckets/>
    /// - <https://help.aliyun.com/zh/oss/developer-reference/getbucketlogging>
    fn get_vector_bucket_logging(&self) -> impl Future<Output = Result<VectorBucketLoggingStatus>>;
}

impl GetVectorBucketLoggingOps for Client {
    async fn get_vector_bucket_logging(&self) -> Result<VectorBucketLoggingStatus> {
        self.request(GetVectorBucketLogging).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ops::bucket::logging::LoggingEnabled;

    #[test]
    fn params_serialize_logging_key() {
        assert_eq!(crate::ser::to_string(&GetBucketLoggingParams::default()).unwrap(), "logging");
    }

    #[test]
    fn parses_json_root_object() {
        let json = r#"{
          "BucketLoggingStatus": {
            "LoggingEnabled": {
              "TargetBucket": "mybucketlogs",
              "TargetPrefix": "mybucket-access_log/",
              "LoggingRole": "AliyunOSSLoggingDefaultRole"
            }
          }
        }"#;
        let parsed: VectorBucketLoggingStatus = serde_json::from_str(json).unwrap();
        let enabled: LoggingEnabled = parsed.bucket_logging_status.logging_enabled.unwrap();
        assert_eq!(enabled.target_bucket, "mybucketlogs");
        assert_eq!(enabled.target_prefix.as_deref(), Some("mybucket-access_log/"));
    }

    #[test]
    fn parses_disabled_root_object() {
        let json = r#"{"BucketLoggingStatus":{}}"#;
        let parsed: VectorBucketLoggingStatus = serde_json::from_str(json).unwrap();
        assert!(parsed.bucket_logging_status.logging_enabled.is_none());
    }
}
