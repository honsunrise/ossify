//! Iceberg table maintenance operations for OSS Tables.
//!
//! These APIs configure and inspect the automatic maintenance jobs of an
//! Iceberg table: compaction, snapshot management and unreferenced-file
//! removal. Lance maintenance is a separate asynchronous task API in
//! [`super::lance`].
//!
//! Official documents:
//! - <https://help.aliyun.com/zh/oss/developer-reference/gettablemaintenancejobstatus>
//! - <https://help.aliyun.com/zh/oss/developer-reference/gettablemetadatalocation>
//! - <https://help.aliyun.com/zh/oss/developer-reference/updatetablemetadatalocation>
//! - <https://help.aliyun.com/zh/oss/developer-reference/puttablemaintenanceconfiguration>
//! - <https://help.aliyun.com/zh/oss/developer-reference/gettablemaintenanceconfiguration>

use std::future::Future;

use http::{HeaderMap, Method};
use serde::Serialize;

use crate::Client;
use crate::error::Result;
use crate::response::{EmptyResponseProcessor, JsonResponseProcessor};

/// Run status of one automatic maintenance job.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub enum MaintenanceJobRunStatus {
    /// The maintenance type is disabled for this table.
    #[serde(rename = "Disabled")]
    Disabled,
    /// Enabled, but the background service has not run it yet.
    #[serde(rename = "Not_Yet_Run")]
    NotYetRun,
    /// The last run succeeded.
    #[serde(rename = "Successful")]
    Successful,
    /// The last run failed.
    #[serde(rename = "Failed")]
    Failed,
    /// Forward-compatibility escape hatch.
    #[serde(untagged)]
    Other(String),
}

crate::impl_string_enum_deserialize!(MaintenanceJobRunStatus {
    "Disabled" => Disabled,
    "Not_Yet_Run" => NotYetRun,
    "Successful" => Successful,
    "Failed" => Failed,
} other => Other);

impl Default for MaintenanceJobRunStatus {
    fn default() -> Self {
        Self::Disabled
    }
}

crate::map_only_json_struct! {
    /// Last-run information for one automatic maintenance job.
    #[skip_serializing_none]
    #[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
    #[serde(rename_all = "camelCase")]
    pub struct MaintenanceJobStatusDetail {
        /// Run status.
        pub status: MaintenanceJobRunStatus,
        /// Failure reason; present only for failed runs.
        pub failure_message: Option<String>,
        /// Last run time in ISO 8601 format.
        pub last_run_timestamp: Option<String>,
    }
}

crate::map_only_json_struct! {
    /// The `status` object of `GetTableMaintenanceJobStatus`.
    #[skip_serializing_none]
    #[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
    #[serde(rename_all = "camelCase")]
    pub struct MaintenanceJobStatus {
        /// Iceberg compaction status.
        pub iceberg_compaction: Option<MaintenanceJobStatusDetail>,
        /// Iceberg snapshot management status.
        pub iceberg_snapshot_management: Option<MaintenanceJobStatusDetail>,
        /// Iceberg unreferenced-file removal status.
        pub iceberg_unreferenced_file_removal: Option<MaintenanceJobStatusDetail>,
    }
}

crate::map_only_json_struct! {
    /// Response body of `GetTableMaintenanceJobStatus`.
    #[skip_serializing_none]
    #[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
    #[serde(rename_all = "camelCase")]
    pub struct GetTableMaintenanceJobStatusResult {
        /// Table ARN.
        #[serde(rename = "tableARN")]
        pub table_arn: String,
        /// Status of each automatic maintenance type.
        pub status: MaintenanceJobStatus,
    }
}

crate::map_only_json_struct! {
    /// Response body of `GetTableMetadataLocation`.
    #[skip_serializing_none]
    #[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
    #[serde(rename_all = "camelCase")]
    pub struct GetTableMetadataLocationResult {
        /// Current Iceberg metadata JSON location.
        pub metadata_location: String,
        /// Version token used by `UpdateTableMetadataLocation`.
        pub version_token: String,
        /// Table warehouse location.
        pub warehouse_location: Option<String>,
    }
}

crate::map_only_json_struct! {
    /// Request body of `UpdateTableMetadataLocation`.
    #[skip_serializing_none]
    #[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
    #[serde(rename_all = "camelCase")]
    pub struct UpdateTableMetadataLocationParams {
        /// Current version token. The service rejects a stale token with
        /// `409 Conflict`.
        pub version_token: String,
        /// New metadata JSON location. Must point at a valid Iceberg metadata
        /// file.
        pub metadata_location: String,
    }
}

crate::map_only_json_struct! {
    /// Response body of `UpdateTableMetadataLocation`.
    #[skip_serializing_none]
    #[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
    #[serde(rename_all = "camelCase")]
    pub struct UpdateTableMetadataLocationResult {
        /// Updated metadata location.
        pub metadata_location: String,
        /// Table name.
        pub name: String,
        /// Namespace path.
        #[serde(default)]
        pub namespace: Vec<String>,
        /// Table ARN.
        #[serde(rename = "tableARN")]
        pub table_arn: String,
        /// New version token.
        pub version_token: String,
    }
}

/// Enabled/disabled state of an automatic maintenance type.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum MaintenanceConfigurationStatus {
    /// Enabled.
    Enabled,
    /// Disabled.
    Disabled,
    /// Forward-compatibility escape hatch.
    #[serde(untagged)]
    Other(String),
}

crate::impl_string_enum_deserialize!(MaintenanceConfigurationStatus {
    "enabled" => Enabled,
    "disabled" => Disabled,
} other => Other);

impl Default for MaintenanceConfigurationStatus {
    fn default() -> Self {
        Self::Disabled
    }
}

/// Compaction strategy.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum IcebergCompactionStrategy {
    /// Let the service choose.
    Auto,
    /// Bin-packing compaction.
    Binpack,
    /// Sort-based compaction.
    Sort,
    /// Z-order compaction.
    ZOrder,
    /// Forward-compatibility escape hatch.
    #[serde(untagged)]
    Other(String),
}

crate::impl_string_enum_deserialize!(IcebergCompactionStrategy {
    "auto" => Auto,
    "binpack" => Binpack,
    "sort" => Sort,
    "z-order" => ZOrder,
} other => Other);

crate::map_only_json_struct! {
    /// Parameters of the `icebergCompaction` maintenance type.
    #[skip_serializing_none]
    #[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
    #[serde(rename_all = "camelCase")]
    pub struct IcebergCompactionSettings {
        /// Target file size in MiB (1-2147483647).
        #[serde(rename = "targetFileSizeMB")]
        pub target_file_size_mb: Option<i32>,
        /// Compaction strategy.
        pub strategy: Option<IcebergCompactionStrategy>,
    }
}

crate::map_only_json_struct! {
    /// Parameters of the `icebergSnapshotManagement` maintenance type.
    #[skip_serializing_none]
    #[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
    #[serde(rename_all = "camelCase")]
    pub struct IcebergSnapshotManagementSettings {
        /// Minimum number of snapshots to keep (1-2147483647).
        pub min_snapshots_to_keep: Option<i32>,
        /// Maximum snapshot age in hours (1-2147483647).
        pub max_snapshot_age_hours: Option<i32>,
    }
}

crate::map_only_json_struct! {
    /// The `settings` object of a `PutTableMaintenanceConfiguration` value.
    #[skip_serializing_none]
    #[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
    #[serde(rename_all = "camelCase")]
    pub struct TableMaintenanceSettings {
        /// Iceberg compaction parameters.
        pub iceberg_compaction: Option<IcebergCompactionSettings>,
        /// Iceberg snapshot management parameters.
        pub iceberg_snapshot_management: Option<IcebergSnapshotManagementSettings>,
    }
}

crate::map_only_json_struct! {
    /// The `value` object of `PutTableMaintenanceConfiguration`.
    #[skip_serializing_none]
    #[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
    #[serde(rename_all = "camelCase")]
    pub struct TableMaintenanceValue {
        /// `enabled` or `disabled`.
        pub status: MaintenanceConfigurationStatus,
        /// Type-specific settings.
        pub settings: Option<TableMaintenanceSettings>,
    }
}

/// Maintenance type accepted by `PutTableMaintenanceConfiguration`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum TableMaintenanceType {
    /// Iceberg compaction.
    IcebergCompaction,
    /// Iceberg snapshot management.
    IcebergSnapshotManagement,
}

crate::impl_string_enum_deserialize!(TableMaintenanceType {
    "icebergCompaction" => IcebergCompaction,
    "icebergSnapshotManagement" => IcebergSnapshotManagement,
});

impl TableMaintenanceType {
    /// Wire name used as the final path segment.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::IcebergCompaction => "icebergCompaction",
            Self::IcebergSnapshotManagement => "icebergSnapshotManagement",
        }
    }
}

crate::map_only_json_struct! {
    /// The `settings` wrapper returned by
    /// `GetTableMaintenanceConfiguration` for `icebergCompaction`.
    #[skip_serializing_none]
    #[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
    #[serde(rename_all = "camelCase")]
    pub struct IcebergCompactionConfigurationSettings {
        /// Compaction parameters.
        pub iceberg_compaction: Option<IcebergCompactionSettings>,
    }
}

crate::map_only_json_struct! {
    /// The `icebergCompaction` entry returned by
    /// `GetTableMaintenanceConfiguration`.
    #[skip_serializing_none]
    #[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
    #[serde(rename_all = "camelCase")]
    pub struct IcebergCompactionConfiguration {
        /// `enabled` or `disabled`.
        pub status: MaintenanceConfigurationStatus,
        /// Nested compaction settings.
        pub settings: Option<IcebergCompactionConfigurationSettings>,
    }
}

crate::map_only_json_struct! {
    /// The `settings` wrapper returned by
    /// `GetTableMaintenanceConfiguration` for `icebergSnapshotManagement`.
    #[skip_serializing_none]
    #[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
    #[serde(rename_all = "camelCase")]
    pub struct IcebergSnapshotManagementConfigurationSettings {
        /// Snapshot management parameters.
        pub iceberg_snapshot_management: Option<IcebergSnapshotManagementSettings>,
    }
}

crate::map_only_json_struct! {
    /// The `icebergSnapshotManagement` entry returned by
    /// `GetTableMaintenanceConfiguration`.
    #[skip_serializing_none]
    #[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
    #[serde(rename_all = "camelCase")]
    pub struct IcebergSnapshotManagementConfiguration {
        /// `enabled` or `disabled`.
        pub status: MaintenanceConfigurationStatus,
        /// Nested snapshot management settings.
        pub settings: Option<IcebergSnapshotManagementConfigurationSettings>,
    }
}

crate::map_only_json_struct! {
    /// The `configuration` object returned by
    /// `GetTableMaintenanceConfiguration`.
    #[skip_serializing_none]
    #[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
    #[serde(rename_all = "camelCase")]
    pub struct TableMaintenanceConfiguration {
        /// Compaction configuration.
        pub iceberg_compaction: Option<IcebergCompactionConfiguration>,
        /// Snapshot management configuration.
        pub iceberg_snapshot_management: Option<IcebergSnapshotManagementConfiguration>,
    }
}

crate::map_only_json_struct! {
    /// Response body of `GetTableMaintenanceConfiguration`.
    #[skip_serializing_none]
    #[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
    #[serde(rename_all = "camelCase")]
    pub struct GetTableMaintenanceConfigurationResult {
        /// Table ARN.
        #[serde(rename = "tableARN")]
        pub table_arn: String,
        /// Maintenance configuration.
        pub configuration: TableMaintenanceConfiguration,
    }
}

#[derive(Serialize)]
struct TableMaintenanceValueBody<'a> {
    value: &'a TableMaintenanceValue,
}

fn table_arn_headers(table_arn: Option<&str>) -> Result<HeaderMap> {
    let mut headers = HeaderMap::new();
    if let Some(table_arn) = table_arn {
        headers.insert("x-oss-table-arn", table_arn.parse()?);
    }
    Ok(headers)
}

/// Operations for the automatic maintenance of Iceberg tables.
///
/// All methods are implemented on [`Client`] and send requests to the
/// `osstables` endpoint of the client's region.
pub trait TableMaintenanceOperations {
    /// Get the automatic maintenance job status
    /// (`GET /tables/{tableBucketARN}/{namespace}/{name}/maintenance-job-status`).
    ///
    /// `table_arn` is optional for regular callers and required for admin
    /// callers; it is sent as the `x-oss-table-arn` header.
    ///
    /// Official document: <https://help.aliyun.com/zh/oss/developer-reference/gettablemaintenancejobstatus>
    fn get_table_maintenance_job_status(
        &self,
        table_bucket_arn: &str,
        namespace: &str,
        name: &str,
        table_arn: Option<&str>,
    ) -> impl Future<Output = Result<GetTableMaintenanceJobStatusResult>>;

    /// Get the current Iceberg metadata location
    /// (`GET /tables/{tableBucketARN}/{namespace}/{name}/metadata-location`).
    ///
    /// Official document: <https://help.aliyun.com/zh/oss/developer-reference/gettablemetadatalocation>
    fn get_table_metadata_location(
        &self,
        table_bucket_arn: &str,
        namespace: &str,
        name: &str,
    ) -> impl Future<Output = Result<GetTableMetadataLocationResult>>;

    /// Point the table at a new Iceberg metadata file
    /// (`PUT /tables/{tableBucketARN}/{namespace}/{name}/metadata-location`).
    ///
    /// The current version token is mandatory; a stale token returns `409
    /// Conflict`.
    ///
    /// Official document: <https://help.aliyun.com/zh/oss/developer-reference/updatetablemetadatalocation>
    fn update_table_metadata_location(
        &self,
        table_bucket_arn: &str,
        namespace: &str,
        name: &str,
        params: UpdateTableMetadataLocationParams,
    ) -> impl Future<Output = Result<UpdateTableMetadataLocationResult>>;

    /// Set the automatic maintenance configuration for one maintenance type
    /// (`PUT /tables/{tableBucketARN}/{namespace}/{name}/maintenance/{type}`).
    ///
    /// Each call configures exactly one of `icebergCompaction` and
    /// `icebergSnapshotManagement`.
    ///
    /// Official document: <https://help.aliyun.com/zh/oss/developer-reference/puttablemaintenanceconfiguration>
    fn put_table_maintenance_configuration(
        &self,
        table_bucket_arn: &str,
        namespace: &str,
        name: &str,
        maintenance_type: TableMaintenanceType,
        value: TableMaintenanceValue,
    ) -> impl Future<Output = Result<()>>;

    /// Get the automatic maintenance configuration
    /// (`GET /tables/{tableBucketARN}/{namespace}/{name}/maintenance`).
    ///
    /// `table_arn` is optional for regular callers and required for admin
    /// callers; it is sent as the `x-oss-table-arn` header.
    ///
    /// Official document: <https://help.aliyun.com/zh/oss/developer-reference/gettablemaintenanceconfiguration>
    fn get_table_maintenance_configuration(
        &self,
        table_bucket_arn: &str,
        namespace: &str,
        name: &str,
        table_arn: Option<&str>,
    ) -> impl Future<Output = Result<GetTableMaintenanceConfigurationResult>>;
}

impl TableMaintenanceOperations for Client {
    async fn get_table_maintenance_job_status(
        &self,
        table_bucket_arn: &str,
        namespace: &str,
        name: &str,
        table_arn: Option<&str>,
    ) -> Result<GetTableMaintenanceJobStatusResult> {
        let headers = table_arn_headers(table_arn)?;
        super::send_with_headers::<JsonResponseProcessor<GetTableMaintenanceJobStatusResult>, (), ()>(
            self,
            Method::GET,
            Some(table_bucket_arn),
            &[
                "tables",
                table_bucket_arn,
                namespace,
                name,
                "maintenance-job-status",
            ],
            None,
            None,
            headers,
        )
        .await
    }

    async fn get_table_metadata_location(
        &self,
        table_bucket_arn: &str,
        namespace: &str,
        name: &str,
    ) -> Result<GetTableMetadataLocationResult> {
        super::send::<JsonResponseProcessor<GetTableMetadataLocationResult>, (), ()>(
            self,
            Method::GET,
            Some(table_bucket_arn),
            &["tables", table_bucket_arn, namespace, name, "metadata-location"],
            None,
            None,
        )
        .await
    }

    async fn update_table_metadata_location(
        &self,
        table_bucket_arn: &str,
        namespace: &str,
        name: &str,
        params: UpdateTableMetadataLocationParams,
    ) -> Result<UpdateTableMetadataLocationResult> {
        super::send::<JsonResponseProcessor<UpdateTableMetadataLocationResult>, (), _>(
            self,
            Method::PUT,
            Some(table_bucket_arn),
            &["tables", table_bucket_arn, namespace, name, "metadata-location"],
            None,
            Some(&params),
        )
        .await
    }

    async fn put_table_maintenance_configuration(
        &self,
        table_bucket_arn: &str,
        namespace: &str,
        name: &str,
        maintenance_type: TableMaintenanceType,
        value: TableMaintenanceValue,
    ) -> Result<()> {
        let body = TableMaintenanceValueBody { value: &value };
        super::send::<EmptyResponseProcessor, (), _>(
            self,
            Method::PUT,
            Some(table_bucket_arn),
            &[
                "tables",
                table_bucket_arn,
                namespace,
                name,
                "maintenance",
                maintenance_type.as_str(),
            ],
            None,
            Some(&body),
        )
        .await
    }

    async fn get_table_maintenance_configuration(
        &self,
        table_bucket_arn: &str,
        namespace: &str,
        name: &str,
        table_arn: Option<&str>,
    ) -> Result<GetTableMaintenanceConfigurationResult> {
        let headers = table_arn_headers(table_arn)?;
        super::send_with_headers::<JsonResponseProcessor<GetTableMaintenanceConfigurationResult>, (), ()>(
            self,
            Method::GET,
            Some(table_bucket_arn),
            &["tables", table_bucket_arn, namespace, name, "maintenance"],
            None,
            None,
            headers,
        )
        .await
    }
}
