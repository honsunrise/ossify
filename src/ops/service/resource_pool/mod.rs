//! Account-level Resource Pool QoS operations.
//!
//! All APIs in this module are service-scoped (`OperationScope::Service`):
//! requests target the regional service endpoint and never place a bucket in
//! the host. The module covers four sub-groups:
//!
//! - Resource-pool basics: ListResourcePools, GetResourcePoolInfo,
//!   ListResourcePoolBuckets.
//! - Resource-pool per-requester QoS: Put/Get/List/Delete.
//! - Resource-pool bucket-group QoS: ListResourcePoolBucketGroups and
//!   Put/Get/List/Delete ResourcePoolBucketGroupQoSInfo.
//! - Resource-pool priority QoS: bucket/bucket-group and requester priority
//!   documents, see the `priority` submodule.
//!
//! The bucket-to-group assignment itself is a bucket-level API and lives in
//! `ops::bucket::resource_pool_bucket_group::PutBucketResourcePoolBucketGroup`.

mod delete_resource_pool_bucket_group_qos_info;
mod delete_resource_pool_requester_qos_info;
mod get_resource_pool_bucket_group_qos_info;
mod get_resource_pool_info;
mod get_resource_pool_requester_qos_info;
mod list_resource_pool_bucket_group_qos_infos;
mod list_resource_pool_bucket_groups;
mod list_resource_pool_buckets;
mod list_resource_pool_requester_qos_infos;
mod list_resource_pools;
mod priority;
mod put_resource_pool_bucket_group_qos_info;
mod put_resource_pool_requester_qos_info;

pub use delete_resource_pool_bucket_group_qos_info::*;
pub use delete_resource_pool_requester_qos_info::*;
pub use get_resource_pool_bucket_group_qos_info::*;
pub use get_resource_pool_info::*;
pub use get_resource_pool_requester_qos_info::*;
pub use list_resource_pool_bucket_group_qos_infos::*;
pub use list_resource_pool_bucket_groups::*;
pub use list_resource_pool_buckets::*;
pub use list_resource_pool_requester_qos_infos::*;
pub use list_resource_pools::*;
pub use priority::*;
pub use put_resource_pool_bucket_group_qos_info::*;
pub use put_resource_pool_requester_qos_info::*;

pub trait ResourcePoolOperations:
    ListResourcePoolsOps
    + GetResourcePoolInfoOps
    + ListResourcePoolBucketsOps
    + PutResourcePoolRequesterQoSInfoOps
    + GetResourcePoolRequesterQoSInfoOps
    + ListResourcePoolRequesterQoSInfosOps
    + DeleteResourcePoolRequesterQoSInfoOps
    + ListResourcePoolBucketGroupsOps
    + PutResourcePoolBucketGroupQoSInfoOps
    + GetResourcePoolBucketGroupQoSInfoOps
    + ListResourcePoolBucketGroupQoSInfosOps
    + DeleteResourcePoolBucketGroupQoSInfoOps
    + ResourcePoolPriorityQosOperations
    + ResourcePoolRequesterPriorityQosOperations
{
}
impl<T> ResourcePoolOperations for T where
    T: ListResourcePoolsOps
        + GetResourcePoolInfoOps
        + ListResourcePoolBucketsOps
        + PutResourcePoolRequesterQoSInfoOps
        + GetResourcePoolRequesterQoSInfoOps
        + ListResourcePoolRequesterQoSInfosOps
        + DeleteResourcePoolRequesterQoSInfoOps
        + ListResourcePoolBucketGroupsOps
        + PutResourcePoolBucketGroupQoSInfoOps
        + GetResourcePoolBucketGroupQoSInfoOps
        + ListResourcePoolBucketGroupQoSInfosOps
        + DeleteResourcePoolBucketGroupQoSInfoOps
        + ResourcePoolPriorityQosOperations
        + ResourcePoolRequesterPriorityQosOperations
{
}
