//! OSS Agentic Bucket APIs.
//!
//! Agentic Bucket is a logical container that stores an attribute template for
//! its Bucket Spaces. The six lifecycle/space operations and the five
//! attribute-template categories are covered here:
//! ACL, server-side encryption, versioning, policy, and Block Public Access.
//!
//! All bucket-level calls use
//! `{prefix}-{uid}-{region}-ab-apsr.oss-{region}.aliyuncs.com`; configure the
//! [`Client`](crate::Client) bucket with the complete name (see
//! [`full_agentic_bucket_name`]). [`ListAgenticBuckets`] is regional and
//! ignores the bucket.
//!
//! Official category index:
//! <https://help.aliyun.com/zh/oss/developer-reference/apis-for-oss-agentic-bucket>
//! and <https://help.aliyun.com/zh/oss/developer-reference/agenticbucket-attribute-apis>.

pub mod acl;
pub mod bucket;
pub mod common;
pub mod encryption;
pub mod policy;
pub mod public_access_block;
pub mod versioning;

pub use acl::*;
pub use bucket::*;
pub use common::*;
pub use encryption::*;
pub use policy::*;
pub use public_access_block::*;
pub use versioning::*;

/// Aggregate supertrait for the Agentic Bucket APIs.
pub trait AgenticBucketOperations:
    CreateAgenticBucketOps
    + GetAgenticBucketOps
    + ListAgenticBucketsOps
    + DeleteAgenticBucketOps
    + PutAgenticBucketStatusOps
    + ListBucketSpacesOps
    + AgenticBucketAclOperations
    + AgenticBucketEncryptionOperations
    + AgenticBucketVersioningOperations
    + AgenticBucketPolicyOperations
    + AgenticBucketPublicAccessBlockOperations
{
}

impl<T> AgenticBucketOperations for T where
    T: CreateAgenticBucketOps
        + GetAgenticBucketOps
        + ListAgenticBucketsOps
        + DeleteAgenticBucketOps
        + PutAgenticBucketStatusOps
        + ListBucketSpacesOps
        + AgenticBucketAclOperations
        + AgenticBucketEncryptionOperations
        + AgenticBucketVersioningOperations
        + AgenticBucketPolicyOperations
        + AgenticBucketPublicAccessBlockOperations
{
}

/// ACL template operations.
pub trait AgenticBucketAclOperations: PutAgenticBucketAclOps + GetAgenticBucketAclOps {}
impl<T> AgenticBucketAclOperations for T where T: PutAgenticBucketAclOps + GetAgenticBucketAclOps {}

/// Default-encryption template operations.
pub trait AgenticBucketEncryptionOperations:
    PutAgenticBucketEncryptionOps + GetAgenticBucketEncryptionOps + DeleteAgenticBucketEncryptionOps
{
}
impl<T> AgenticBucketEncryptionOperations for T where
    T: PutAgenticBucketEncryptionOps + GetAgenticBucketEncryptionOps + DeleteAgenticBucketEncryptionOps
{
}

/// Versioning template operations.
pub trait AgenticBucketVersioningOperations:
    PutAgenticBucketVersioningOps + GetAgenticBucketVersioningOps
{
}
impl<T> AgenticBucketVersioningOperations for T where
    T: PutAgenticBucketVersioningOps + GetAgenticBucketVersioningOps
{
}

/// Policy template operations.
pub trait AgenticBucketPolicyOperations:
    PutAgenticBucketPolicyOps + GetAgenticBucketPolicyOps + DeleteAgenticBucketPolicyOps
{
}
impl<T> AgenticBucketPolicyOperations for T where
    T: PutAgenticBucketPolicyOps + GetAgenticBucketPolicyOps + DeleteAgenticBucketPolicyOps
{
}

/// Block Public Access template operations.
pub trait AgenticBucketPublicAccessBlockOperations:
    PutAgenticBucketPublicAccessBlockOps
    + GetAgenticBucketPublicAccessBlockOps
    + DeleteAgenticBucketPublicAccessBlockOps
{
}
impl<T> AgenticBucketPublicAccessBlockOperations for T where
    T: PutAgenticBucketPublicAccessBlockOps
        + GetAgenticBucketPublicAccessBlockOps
        + DeleteAgenticBucketPublicAccessBlockOps
{
}
