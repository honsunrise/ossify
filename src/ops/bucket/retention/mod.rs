//! Bucket retention (WORM) policy operations.
//!
//! OSS has two mutually exclusive retention families:
//!
//! **Bucket-wide WORM (`?worm`)** creates one retention policy for the whole
//! bucket. The policy goes through these states:
//!
//! 1. [`InitiateBucketWorm`]: create the policy. Returns a `WormId`. The policy
//!    is `InProgress` for 24 hours.
//! 2. [`AbortBucketWorm`]: cancel an unlocked (InProgress) policy.
//! 3. [`CompleteBucketWorm`]: lock the policy so it can no longer be deleted.
//! 4. [`ExtendBucketWorm`]: extend the retention period of a locked policy.
//! 5. [`GetBucketWorm`]: query the current policy.
//!
//! **Object-level WORM (`?objectWorm`)** enables per-version retention and
//! legal hold. Buckets opt in with
//! [`PutBucketObjectWormConfiguration`] and query the configuration with
//! [`GetBucketObjectWormConfiguration`]. Individual object versions are then
//! protected by [`PutObjectRetention`](crate::ops::object::retention::PutObjectRetention),
//! [`GetObjectRetention`](crate::ops::object::retention::GetObjectRetention),
//! [`PutObjectLegalHold`](crate::ops::object::legal_hold::PutObjectLegalHold),
//! and [`GetObjectLegalHold`](crate::ops::object::legal_hold::GetObjectLegalHold).
//!
//! See the top-level "Retention policy" API index at
//! <https://www.alibabacloud.com/help/en/oss/developer-reference/retention-policy/>
//! and the ObjectWorm overview at
//! <https://www.alibabacloud.com/help/en/oss/developer-reference/object-level-retention-policy>.

mod abort_bucket_worm;
mod complete_bucket_worm;
mod extend_bucket_worm;
mod get_bucket_object_worm_configuration;
mod get_bucket_worm;
mod initiate_bucket_worm;
mod put_bucket_object_worm_configuration;
mod types;

pub use abort_bucket_worm::*;
pub use complete_bucket_worm::*;
pub use extend_bucket_worm::*;
pub use get_bucket_object_worm_configuration::*;
pub use get_bucket_worm::*;
pub use initiate_bucket_worm::*;
pub use put_bucket_object_worm_configuration::*;
pub use types::*;

/// Aggregate trait for all bucket-wide WORM retention-policy operations.
pub trait BucketWormOperations:
    InitiateBucketWormOps + AbortBucketWormOps + CompleteBucketWormOps + ExtendBucketWormOps + GetBucketWormOps
{
}

impl<T> BucketWormOperations for T where
    T: InitiateBucketWormOps
        + AbortBucketWormOps
        + CompleteBucketWormOps
        + ExtendBucketWormOps
        + GetBucketWormOps
{
}

/// Aggregate trait for bucket-level ObjectWorm configuration operations.
pub trait BucketObjectWormConfigurationOps:
    GetBucketObjectWormConfigurationOps + PutBucketObjectWormConfigurationOps
{
}

impl<T> BucketObjectWormConfigurationOps for T where
    T: GetBucketObjectWormConfigurationOps + PutBucketObjectWormConfigurationOps
{
}
