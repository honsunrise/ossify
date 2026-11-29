//! Bucket metadata management (Metadata) configuration.
//!
//! These APIs enable, inspect, update, and delete the managed journal and
//! live-inventory tables that OSS creates for a bucket. The feature is only
//! available for general-purpose buckets in regions where OSS Tables is
//! available.
//!
//! Endpoints:
//!
//! - `POST /?metadataConfiguration` — [`CreateBucketMetadataConfiguration`]
//! - `GET /?metadataConfiguration` — [`GetBucketMetadataConfiguration`]
//! - `DELETE /?metadataConfiguration` — [`DeleteBucketMetadataConfiguration`]
//! - `PUT /?metadataInventoryTable` — [`UpdateBucketMetadataInventoryTableConfiguration`]
//! - `PUT /?metadataJournalTable` — [`UpdateBucketMetadataJournalTableConfiguration`]
//!
//! The create and update requests carry an XML body and a `Content-MD5`
//! header. The get and delete requests have no body but the official SDKs
//! still send the checksum of an empty body, so this module does too.

mod create_bucket_metadata_configuration;
mod delete_bucket_metadata_configuration;
mod get_bucket_metadata_configuration;
mod types;
mod update_bucket_metadata_inventory_table_configuration;
mod update_bucket_metadata_journal_table_configuration;

pub use create_bucket_metadata_configuration::*;
pub use delete_bucket_metadata_configuration::*;
pub use get_bucket_metadata_configuration::*;
pub use types::*;
pub use update_bucket_metadata_inventory_table_configuration::*;
pub use update_bucket_metadata_journal_table_configuration::*;

/// Cohesive trait for the bucket metadata-management family.
pub trait BucketMetadataConfigurationOperations:
    CreateBucketMetadataConfigurationOps
    + GetBucketMetadataConfigurationOps
    + DeleteBucketMetadataConfigurationOps
    + UpdateBucketMetadataInventoryTableConfigurationOps
    + UpdateBucketMetadataJournalTableConfigurationOps
{
}

impl<T> BucketMetadataConfigurationOperations for T where
    T: CreateBucketMetadataConfigurationOps
        + GetBucketMetadataConfigurationOps
        + DeleteBucketMetadataConfigurationOps
        + UpdateBucketMetadataInventoryTableConfigurationOps
        + UpdateBucketMetadataJournalTableConfigurationOps
{
}
