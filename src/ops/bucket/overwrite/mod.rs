//! Bucket overwrite-protection configuration.
//!
//! Endpoints:
//!
//! - `PUT /?overwriteConfig` — [`PutBucketOverwriteConfig`]
//! - `GET /?overwriteConfig` — [`GetBucketOverwriteConfig`]
//! - `DELETE /?overwriteConfig` — [`DeleteBucketOverwriteConfig`]
//!
//! A bucket supports at most 100 rules. Each rule has an `Action` (currently
//! only `forbid`), optional `Prefix`/`Suffix` filters of at most 1023
//! characters, and optional `Principals`. A rule matches only when all of its
//! filters match; any matching rule rejects the overwrite.
//!
//! Put sends the XML body with `Content-MD5`. The bodyless Get/Delete
//! requests also carry the checksum of an empty body, matching the official
//! Go and Python SDK wire behavior.

mod delete_bucket_overwrite_config;
mod get_bucket_overwrite_config;
mod put_bucket_overwrite_config;
mod types;

pub use delete_bucket_overwrite_config::*;
pub use get_bucket_overwrite_config::*;
pub use put_bucket_overwrite_config::*;
pub use types::*;

/// Cohesive trait for the bucket overwrite-protection family.
pub trait BucketOverwriteConfigOperations:
    PutBucketOverwriteConfigOps + GetBucketOverwriteConfigOps + DeleteBucketOverwriteConfigOps
{
}

impl<T> BucketOverwriteConfigOperations for T where
    T: PutBucketOverwriteConfigOps + GetBucketOverwriteConfigOps + DeleteBucketOverwriteConfigOps
{
}
