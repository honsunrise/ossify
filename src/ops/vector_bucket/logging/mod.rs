//! Vector bucket access-log operations.
//!
//! The vector service exposes `PutBucketLogging`, `GetBucketLogging`, and
//! `DeleteBucketLogging`, with JSON bodies. The custom log-field APIs
//! (`*UserDefinedLogFieldsConfig`) are not part of the vector API surface in
//! the official Go and Python SDKs and their detail pages do not document a
//! vector bucket example, so they are intentionally absent here.
//!
//! Official document:
//! <https://help.aliyun.com/zh/oss/developer-reference/apis-for-operations-on-vector-buckets/>

mod delete_vector_bucket_logging;
mod get_vector_bucket_logging;
mod put_vector_bucket_logging;

pub use delete_vector_bucket_logging::*;
pub use get_vector_bucket_logging::*;
pub use put_vector_bucket_logging::*;

// The vector APIs reuse these ordinary-bucket models unchanged.
pub use crate::ops::bucket::logging::{BucketLoggingStatus, LoggingEnabled};

pub trait VectorBucketLoggingOperations:
    PutVectorBucketLoggingOps + GetVectorBucketLoggingOps + DeleteVectorBucketLoggingOps
{
}
impl<T> VectorBucketLoggingOperations for T where
    T: PutVectorBucketLoggingOps + GetVectorBucketLoggingOps + DeleteVectorBucketLoggingOps
{
}
