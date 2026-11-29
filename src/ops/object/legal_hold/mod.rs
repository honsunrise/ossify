//! Object legal hold operations.
//!
//! Legal hold is part of ObjectWorm. It prevents an object version from being
//! deleted regardless of its retention date and is toggled with the
//! `?legalHold` sub-resource. This is separate from both the bucket-wide WORM
//! policy (`?worm`) and object-level retention (`?retention`).
//!
//! OSS does not publish a dedicated help-center page for these operations;
//! they are defined in the OSS OpenAPI metadata:
//! - <https://api.alibabacloud.com/document/Oss/2019-05-17/GetObjectLegalHold>
//! - <https://api.alibabacloud.com/document/Oss/2019-05-17/PutObjectLegalHold>

mod get_object_legal_hold;
mod put_object_legal_hold;
mod types;

pub use get_object_legal_hold::*;
pub use put_object_legal_hold::*;
pub use types::*;
