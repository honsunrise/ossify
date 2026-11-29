//! Account-level Resource Pool Priority QoS operations.
//!
//! Priority QoS assigns each priority level (1 is the lowest, `PriorityCount`
//! the highest) a minimum bandwidth commitment and a set of subjects. Two
//! independent documents exist:
//!
//! - **Resource-pool priority QoS** assigns buckets and bucket groups:
//!   `PUT|GET|DELETE /?priorityQos&resourcePool=...`.
//! - **Requester priority QoS** assigns requester UIDs:
//!   `PUT|GET|DELETE /?requesterPriorityQos&resourcePool=...`.
//!
//! Both documents use the same `<PriorityQosConfiguration>` XML body and are
//! account-level operations; requests target the regional service endpoint
//! and carry `resourcePool` in the query string.
//!
//! # Publication and permissions
//!
//! These six operations are documented for the REST API, Go SDK V2
//! (`InvokeOperation`) and ossutil, but are not part of the public
//! `api-docs.json` OpenAPI model. Resource-pool QoS is described as an
//! invitational-preview feature on the bucket-QoS page; the priority pages do
//! not repeat that restriction, so availability may require account
//! enablement. The required RAM actions are:
//!
//! - `oss:PutResourcePoolPriorityQosConfiguration`
//! - `oss:GetResourcePoolPriorityQosConfiguration`
//! - `oss:DeleteResourcePoolPriorityQosConfiguration`
//! - `oss:PutResourcePoolRequesterPriorityQosConfiguration`
//! - `oss:GetResourcePoolRequesterPriorityQosConfiguration`
//! - `oss:DeleteResourcePoolRequesterPriorityQosConfiguration`
//!
//! The ossutil page for
//! `delete-resource-pool-priority-qos-configuration` currently documents the
//! requester permission and command, which conflicts with the API reference
//! (`DELETE /?priorityQos&resourcePool=...`) and with the requester-specific
//! page. This module follows the API reference; the pool-level delete action
//! is therefore named `oss:DeleteResourcePoolPriorityQosConfiguration` by
//! analogy with the other five actions.

mod delete_resource_pool_priority_qos_configuration;
mod delete_resource_pool_requester_priority_qos_configuration;
mod get_resource_pool_priority_qos_configuration;
mod get_resource_pool_requester_priority_qos_configuration;
mod put_resource_pool_priority_qos_configuration;
mod put_resource_pool_requester_priority_qos_configuration;
mod types;

pub use delete_resource_pool_priority_qos_configuration::*;
pub use delete_resource_pool_requester_priority_qos_configuration::*;
pub use get_resource_pool_priority_qos_configuration::*;
pub use get_resource_pool_requester_priority_qos_configuration::*;
pub use put_resource_pool_priority_qos_configuration::*;
pub use put_resource_pool_requester_priority_qos_configuration::*;
pub use types::*;

/// Resource-pool priority QoS, covering bucket and bucket-group subjects.
pub trait ResourcePoolPriorityQosOperations:
    PutResourcePoolPriorityQosConfigurationOps
    + GetResourcePoolPriorityQosConfigurationOps
    + DeleteResourcePoolPriorityQosConfigurationOps
{
}

impl<T> ResourcePoolPriorityQosOperations for T where
    T: PutResourcePoolPriorityQosConfigurationOps
        + GetResourcePoolPriorityQosConfigurationOps
        + DeleteResourcePoolPriorityQosConfigurationOps
{
}

/// Requester priority QoS, covering requester-UID subjects.
pub trait ResourcePoolRequesterPriorityQosOperations:
    PutResourcePoolRequesterPriorityQosConfigurationOps
    + GetResourcePoolRequesterPriorityQosConfigurationOps
    + DeleteResourcePoolRequesterPriorityQosConfigurationOps
{
}

impl<T> ResourcePoolRequesterPriorityQosOperations for T where
    T: PutResourcePoolRequesterPriorityQosConfigurationOps
        + GetResourcePoolRequesterPriorityQosConfigurationOps
        + DeleteResourcePoolRequesterPriorityQosConfigurationOps
{
}
