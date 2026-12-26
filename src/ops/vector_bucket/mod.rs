//! Vector Bucket operations (JSON-based, dedicated `oss-vectors` endpoint).
//!
//! All APIs in this tree target a completely separate endpoint family.
//! Bucket-level calls use
//! `{bucket}-{account-id}.{region}.oss-vectors.aliyuncs.com`; the
//! account-level listing call omits the bucket prefix. Requests use
//! `application/json` bodies with camelCase field names (except the
//! bucket-info responses, which preserve the PascalCase scheme from legacy
//! OSS XML for compatibility), and share nothing with regular OSS APIs
//! besides the V4 signing algorithm.
//!
//! The Policy and Logging APIs are reused from the ordinary bucket service;
//! they keep their original sub-resources (`?policy`, `?logging`) but use the
//! vector host and JSON envelopes.
//!
//! Use a regional endpoint such as `https://cn-hangzhou.oss-vectors.aliyuncs.com`.
//! For bucket calls, also set `ClientBuilder::bucket` and `ClientBuilder::account_id`.
//! If the endpoint is already bucket-scoped, select `UrlStyle::CName` to avoid adding the prefix twice;
//! a bucket-scoped `UrlStyle::CName` client is only for bucket/index/vector operations—use a regional
//! endpoint client for account-level [`ListVectorBuckets`].
//!
//! Official category index:
//! <https://help.aliyun.com/zh/oss/developer-reference/apis-for-operations-on-vector-buckets/>

pub mod bucket;
pub mod index;
pub mod logging;
pub mod policy;
pub mod vectors;

pub use bucket::*;
pub use index::*;
pub use logging::*;
pub use policy::*;
pub use vectors::*;

/// Aggregate supertrait for all vector-bucket APIs.
pub trait VectorBucketOperations:
    PutVectorBucketOps
    + GetVectorBucketOps
    + ListVectorBucketsOps
    + DeleteVectorBucketOps
    + PutVectorIndexOps
    + PutVectorIndexFusionOps
    + GetVectorIndexOps
    + ListVectorIndexesOps
    + DeleteVectorIndexOps
    + PutVectorsOps
    + GetVectorsOps
    + ListVectorsOps
    + DeleteVectorsOps
    + QueryVectorsOps
    + QueryVectorsFusionOps
    + VectorBucketPolicyOperations
    + VectorBucketLoggingOperations
{
}
impl<T> VectorBucketOperations for T where
    T: PutVectorBucketOps
        + GetVectorBucketOps
        + ListVectorBucketsOps
        + DeleteVectorBucketOps
        + PutVectorIndexOps
        + PutVectorIndexFusionOps
        + GetVectorIndexOps
        + ListVectorIndexesOps
        + DeleteVectorIndexOps
        + PutVectorsOps
        + GetVectorsOps
        + ListVectorsOps
        + DeleteVectorsOps
        + QueryVectorsOps
        + QueryVectorsFusionOps
        + VectorBucketPolicyOperations
        + VectorBucketLoggingOperations
{
}
