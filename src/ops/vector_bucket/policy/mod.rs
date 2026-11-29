//! Vector bucket policy operations.
//!
//! The vector service reuses the ordinary bucket policy API with JSON
//! request and response bodies. `GetBucketPolicyStatus` is not part of the
//! vector API surface: neither the official Go SDK
//! (`oss/vectors/api_op_bucket_policy.go`) nor the Python SDK
//! (`alibabacloud_oss_v2/vectors/client.py`) exposes it, and the detail page
//! does not document a vector bucket example.
//!
//! Official document:
//! <https://help.aliyun.com/zh/oss/developer-reference/apis-for-operations-on-vector-buckets/>

mod delete_vector_bucket_policy;
mod get_vector_bucket_policy;
mod put_vector_bucket_policy;

pub use delete_vector_bucket_policy::*;
pub use get_vector_bucket_policy::*;
pub use put_vector_bucket_policy::*;

pub trait VectorBucketPolicyOperations:
    PutVectorBucketPolicyOps + GetVectorBucketPolicyOps + DeleteVectorBucketPolicyOps
{
}
impl<T> VectorBucketPolicyOperations for T where
    T: PutVectorBucketPolicyOps + GetVectorBucketPolicyOps + DeleteVectorBucketPolicyOps
{
}
