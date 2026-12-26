//! PutBucketLogging on a vector bucket.
//!
//! The vector service accepts the same logging configuration as the ordinary
//! bucket API, but wraps it in a JSON root object:
//!
//! ```json
//! {
//!   "BucketLoggingStatus": {
//!     "LoggingEnabled": {
//!       "TargetBucket": "mybucketlogs",
//!       "TargetPrefix": "mybucket-access_log/",
//!       "LoggingRole": "AliyunOSSLoggingDefaultRole"
//!     }
//!   }
//! }
//! ```
//!
//! An empty `BucketLoggingStatus` disables logging.
//!
//! Official documents:
//! - <https://help.aliyun.com/zh/oss/developer-reference/apis-for-operations-on-vector-buckets/>
//! - <https://help.aliyun.com/zh/oss/developer-reference/putbucketlogging>

use std::future::Future;

use http::Method;
use serde::{Deserialize, Serialize};

use crate::body::JSONBody;
use crate::error::Result;
use crate::ops::bucket::logging::{BucketLoggingStatus, LoggingEnabled, PutBucketLoggingParams};
use crate::response::EmptyResponseProcessor;
use crate::{Client, OperationScope, Ops, Prepared, Request};

/// Root JSON document used by the vector logging APIs.
///
/// The inner [`BucketLoggingStatus`] is the shared ordinary-bucket model, so
/// both APIs use the same `LoggingEnabled` representation.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct VectorBucketLoggingStatus {
    #[serde(rename = "BucketLoggingStatus")]
    pub bucket_logging_status: BucketLoggingStatus,
}

impl<'de> Deserialize<'de> for VectorBucketLoggingStatus {
    fn deserialize<D>(deserializer: D) -> std::result::Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        struct LoggingEnabledWire(LoggingEnabled);

        impl<'de> Deserialize<'de> for LoggingEnabledWire {
            fn deserialize<D>(deserializer: D) -> std::result::Result<Self, D::Error>
            where
                D: serde::Deserializer<'de>,
            {
                #[derive(Deserialize)]
                #[serde(rename_all = "PascalCase")]
                struct Wire {
                    target_bucket: String,
                    target_prefix: Option<String>,
                    logging_role: Option<String>,
                }
                let wire = Wire::deserialize(crate::response::MapOnlyStructDeserializer(deserializer))?;
                Ok(Self(LoggingEnabled {
                    target_bucket: wire.target_bucket,
                    target_prefix: wire.target_prefix,
                    logging_role: wire.logging_role,
                }))
            }
        }

        struct BucketLoggingStatusWire(BucketLoggingStatus);

        impl<'de> Deserialize<'de> for BucketLoggingStatusWire {
            fn deserialize<D>(deserializer: D) -> std::result::Result<Self, D::Error>
            where
                D: serde::Deserializer<'de>,
            {
                #[derive(Deserialize)]
                #[serde(rename_all = "PascalCase")]
                struct Wire {
                    logging_enabled: Option<LoggingEnabledWire>,
                }
                let wire = Wire::deserialize(crate::response::MapOnlyStructDeserializer(deserializer))?;
                Ok(Self(BucketLoggingStatus {
                    logging_enabled: wire.logging_enabled.map(|w| w.0),
                }))
            }
        }

        #[derive(Deserialize)]
        struct Wire {
            #[serde(rename = "BucketLoggingStatus")]
            bucket_logging_status: BucketLoggingStatusWire,
        }
        let wire = Wire::deserialize(crate::response::MapOnlyStructDeserializer(deserializer))?;
        Ok(Self {
            bucket_logging_status: wire.bucket_logging_status.0,
        })
    }
}

impl From<BucketLoggingStatus> for VectorBucketLoggingStatus {
    fn from(bucket_logging_status: BucketLoggingStatus) -> Self {
        Self {
            bucket_logging_status,
        }
    }
}

/// The `PutBucketLogging` operation for a vector bucket.
pub struct PutVectorBucketLogging {
    pub status: BucketLoggingStatus,
}

impl Ops for PutVectorBucketLogging {
    const SCOPE: OperationScope = OperationScope::VectorBucket;

    type Response = EmptyResponseProcessor;
    type Body = JSONBody<VectorBucketLoggingStatus>;
    type Query = PutBucketLoggingParams;

    fn prepare(self) -> Result<Prepared<PutBucketLoggingParams, VectorBucketLoggingStatus>> {
        Ok(Prepared {
            method: Method::PUT,
            query: Some(PutBucketLoggingParams::default()),
            body: Some(self.status.into()),
            ..Default::default()
        })
    }
}

pub trait PutVectorBucketLoggingOps {
    /// Enable, update, or disable access logging for the current vector
    /// bucket. Pass [`BucketLoggingStatus::default`] to disable logging.
    ///
    /// Official documents:
    /// - <https://help.aliyun.com/zh/oss/developer-reference/apis-for-operations-on-vector-buckets/>
    /// - <https://help.aliyun.com/zh/oss/developer-reference/putbucketlogging>
    fn put_vector_bucket_logging(&self, status: BucketLoggingStatus) -> impl Future<Output = Result<()>>;
}

impl PutVectorBucketLoggingOps for Client {
    async fn put_vector_bucket_logging(&self, status: BucketLoggingStatus) -> Result<()> {
        self.request(PutVectorBucketLogging { status }).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ops::bucket::logging::LoggingEnabled;

    #[test]
    fn params_serialize_logging_key() {
        assert_eq!(crate::ser::to_string(&PutBucketLoggingParams::default()).unwrap(), "logging");
    }

    #[test]
    fn body_wraps_shared_status_in_root_object() {
        let status = VectorBucketLoggingStatus::from(BucketLoggingStatus {
            logging_enabled: Some(LoggingEnabled {
                target_bucket: "bucket-logs".to_string(),
                target_prefix: Some("access-log/".to_string()),
                logging_role: Some("AliyunOSSLoggingDefaultRole".to_string()),
            }),
        });
        assert_eq!(
            serde_json::to_string(&status).unwrap(),
            r#"{"BucketLoggingStatus":{"LoggingEnabled":{"TargetBucket":"bucket-logs","TargetPrefix":"access-log/","LoggingRole":"AliyunOSSLoggingDefaultRole"}}}"#
        );
    }

    #[test]
    fn empty_status_serializes_as_empty_root_object() {
        let status = VectorBucketLoggingStatus::from(BucketLoggingStatus::default());
        assert_eq!(serde_json::to_string(&status).unwrap(), r#"{"BucketLoggingStatus":{}}"#);
    }
}
