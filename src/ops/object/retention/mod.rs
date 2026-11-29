//! Object-level retention (ObjectWorm) operations.
//!
//! These are distinct from the bucket-wide retention policy operations
//! exposed by [`crate::ops::bucket::retention`] (`?worm`). Object-level WORM
//! is enabled per bucket with `PutBucketObjectWormConfiguration` (`?objectWorm`)
//! and configured per object version with `PutObjectRetention` (`?retention`).
//! Upload-time retention headers on `PutObject`, `CopyObject`, and
//! `InitiateMultipartUpload` are supported through their options structs.
//!
//! Official ObjectWorm overview:
//! <https://www.alibabacloud.com/help/en/oss/developer-reference/object-level-retention-policy>

use http::{HeaderMap, HeaderName};

mod get_object_retention;
mod put_object_retention;
mod types;

pub use get_object_retention::*;
pub use put_object_retention::*;
pub use types::*;

/// Insert the ObjectWorm upload-time retention headers used by `PutObject`,
/// `CopyObject`, and `InitiateMultipartUpload`.
///
/// Either header is omitted when its option is `None`; OSS validates that both
/// are supplied together.
pub(crate) fn insert_object_worm_upload_headers(
    headers: &mut HeaderMap,
    mode: Option<ObjectRetentionMode>,
    retain_until_date: Option<&str>,
) -> crate::Result<()> {
    if let Some(mode) = mode {
        headers.insert(HeaderName::from_static("x-oss-object-worm-mode"), mode.as_ref().parse()?);
    }
    if let Some(retain_until_date) = retain_until_date {
        headers.insert(
            HeaderName::from_static("x-oss-object-worm-retain-until-date"),
            retain_until_date.parse()?,
        );
    }
    Ok(())
}
