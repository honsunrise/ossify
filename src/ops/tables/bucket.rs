//! Table Bucket operations for OSS Tables.
//!
//! OSS Tables is a JSON API served from `{region}.oss-tables.aliyuncs.com` and
//! signed with the `osstables` product. Requests that operate on a single
//! Table Bucket put the raw ARN in the path (`/buckets/{tableBucketARN}/...`)
//! and sign it as the bucket; `CreateTableBucket` and `ListTableBuckets` are
//! account-level operations served from `/buckets`.
//!
//! Official documents:
//! - <https://help.aliyun.com/zh/oss/developer-reference/about-tablebucket-operations>
//! - <https://help.aliyun.com/zh/oss/developer-reference/createtablebucket>
//! - <https://help.aliyun.com/zh/oss/developer-reference/gettablebucket>
//! - <https://help.aliyun.com/zh/oss/developer-reference/listtablebuckets>
//! - <https://help.aliyun.com/zh/oss/developer-reference/deletetablebucket>
//! - <https://help.aliyun.com/zh/oss/developer-reference/puttablebucketencryption>
//! - <https://help.aliyun.com/zh/oss/developer-reference/gettablebucketencryption>
//! - <https://help.aliyun.com/zh/oss/developer-reference/deletetablebucketencryption>
//! - <https://help.aliyun.com/zh/oss/developer-reference/puttablebucketpolicy>
//! - <https://help.aliyun.com/zh/oss/developer-reference/gettablebucketpolicy>
//! - <https://help.aliyun.com/zh/oss/developer-reference/deletetablebucketpolicy>
//! - <https://help.aliyun.com/zh/oss/developer-reference/puttablebucketmaintenanceconfiguration>
//! - <https://help.aliyun.com/zh/oss/developer-reference/gettablebucketmaintenanceconfiguration>
//! - <https://help.aliyun.com/zh/oss/developer-reference/puttablebucketlogging>
//! - <https://help.aliyun.com/zh/oss/developer-reference/gettablebucketlogging>
//! - <https://help.aliyun.com/zh/oss/developer-reference/deletetablebucketlogging>

use std::future::Future;

use http::Method;
use serde::{Deserialize, Deserializer, Serialize};
use serde_with::skip_serializing_none;

use crate::Client;
use crate::error::Result;
use crate::ops::tables::EncryptionConfiguration;
use crate::response::{EmptyResponseProcessor, JsonResponseProcessor};

/// The maintenance type accepted by
/// [`TableBucketOperations::put_table_bucket_maintenance_configuration`].
pub const ICEBERG_UNREFERENCED_FILE_REMOVAL: &str = "icebergUnreferencedFileRemoval";

crate::map_only_json_struct! {
    /// Summary information returned by `GetTableBucket` and `ListTableBuckets`.
    ///
    /// Wire fields: `arn`, `createdAt`, `name`, `ownerAccountId`,
    /// `tableBucketId`, `type`.
    #[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
    #[serde(rename_all = "camelCase")]
    pub struct TableBucketSummary {
        /// Table Bucket ARN, for example
        /// `acs:osstables:cn-hangzhou:1234567890:bucket/my-table-bucket`.
        pub arn: String,
        /// Creation time in ISO 8601 format.
        pub created_at: String,
        /// Table Bucket name.
        pub name: String,
        /// Alibaba Cloud account ID of the owner.
        pub owner_account_id: String,
        /// Stable Table Bucket identifier (UUID).
        pub table_bucket_id: String,
        /// Bucket type, for example `customer` or `oss`.
        #[serde(rename = "type")]
        pub bucket_type: String,
    }
}

crate::map_only_json_struct! {
    /// Request body of `CreateTableBucket`.
    #[skip_serializing_none]
    #[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
    #[serde(rename_all = "camelCase")]
    pub struct CreateTableBucketParams {
        /// Table Bucket name. 3-32 characters, lowercase letters, digits and
        /// hyphens only; must not begin or end with a hyphen or use the `oss`,
        /// `acs`, `aliyun`, `alibaba` or `aws` prefixes.
        pub name: String,
        /// Optional default server-side encryption configuration.
        pub encryption_configuration: Option<EncryptionConfiguration>,
    }
}

impl CreateTableBucketParams {
    /// Create parameters for a Table Bucket with the given name.
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            encryption_configuration: None,
        }
    }

    /// Set the default server-side encryption configuration.
    pub fn encryption_configuration(mut self, encryption_configuration: EncryptionConfiguration) -> Self {
        self.encryption_configuration = Some(encryption_configuration);
        self
    }
}

crate::map_only_json_struct! {
    /// Response body of `CreateTableBucket`.
    #[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
    pub struct CreateTableBucketResult {
        /// ARN of the created Table Bucket.
        pub arn: String,
    }
}

/// Query parameters of `ListTableBuckets`.
#[skip_serializing_none]
#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ListTableBucketsParams {
    /// Continuation token returned by a previous `ListTableBuckets` call.
    pub continuation_token: Option<String>,
    /// Maximum number of buckets to return, between 1 and 1000. The service
    /// default is 1000.
    pub max_buckets: Option<u32>,
    /// Return only buckets whose names start with this prefix.
    pub prefix: Option<String>,
}

impl ListTableBucketsParams {
    /// Create empty query parameters.
    pub fn new() -> Self {
        Self::default()
    }

    /// Continue a previous listing.
    pub fn continuation_token(mut self, continuation_token: impl Into<String>) -> Self {
        self.continuation_token = Some(continuation_token.into());
        self
    }

    /// Limit the number of returned buckets (1-1000).
    pub fn max_buckets(mut self, max_buckets: u32) -> Self {
        self.max_buckets = Some(max_buckets);
        self
    }

    /// Filter buckets by name prefix.
    pub fn prefix(mut self, prefix: impl Into<String>) -> Self {
        self.prefix = Some(prefix.into());
        self
    }
}

crate::map_only_json_struct! {
    /// Response body of `ListTableBuckets`.
    #[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
    #[serde(rename_all = "camelCase")]
    pub struct ListTableBucketsResult {
        /// Buckets in the current page.
        #[serde(deserialize_with = "crate::response::deserialize_null_default")]
        pub table_buckets: Vec<TableBucketSummary>,
        /// Token for the next page; absent when the listing is complete.
        pub continuation_token: Option<String>,
    }
}

crate::map_only_json_struct! {
    /// Response body of `GetTableBucketEncryption`.
    #[derive(Debug, Clone, PartialEq, Eq, Serialize)]
    #[serde(rename_all = "camelCase")]
    pub struct GetTableBucketEncryptionResult {
        /// Encryption configured for new tables in the Table Bucket.
        pub encryption_configuration: EncryptionConfiguration,
    }
}

crate::map_only_json_struct! {
    /// Response body of `GetTableBucketPolicy`.
    #[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
    #[serde(rename_all = "camelCase")]
    pub struct GetTableBucketPolicyResult {
        /// IAM-policy JSON document.
        pub resource_policy: String,
    }
}

crate::map_only_json_struct! {
    /// Maintenance value accepted by `PutTableBucketMaintenanceConfiguration`
    /// and returned inside `configuration` by
    /// `GetTableBucketMaintenanceConfiguration`.
    ///
    /// Wire shape:
    /// ```json
    /// {
    ///   "status": "enabled",
    ///   "settings": {
    ///     "icebergUnreferencedFileRemoval": {
    ///       "unreferencedDays": 5,
    ///       "nonCurrentDays": 15
    ///     }
    ///   }
    /// }
    /// ```
    #[skip_serializing_none]
    #[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
    #[serde(rename_all = "camelCase")]
    pub struct TableBucketMaintenanceValue {
        /// `enabled` or `disabled`.
        pub status: String,
        /// Type-specific settings. Absent when the maintenance type has no
        /// settings.
        pub settings: Option<TableBucketMaintenanceSettings>,
    }
}

crate::map_only_json_struct! {
    /// The `settings` container of a maintenance value.
    #[skip_serializing_none]
    #[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
    #[serde(rename_all = "camelCase")]
    pub struct TableBucketMaintenanceSettings {
        /// Iceberg unreferenced-file removal settings.
        pub iceberg_unreferenced_file_removal: Option<TableBucketIcebergUnreferencedFileRemovalSettings>,
    }
}

crate::map_only_json_struct! {
    /// Parameters of the `icebergUnreferencedFileRemoval` maintenance type.
    #[skip_serializing_none]
    #[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
    #[serde(rename_all = "camelCase")]
    pub struct TableBucketIcebergUnreferencedFileRemovalSettings {
        /// Number of days after which unreferenced files are removed.
        pub unreferenced_days: Option<u32>,
        /// Number of days after which non-current file versions are removed.
        pub non_current_days: Option<u32>,
    }
}

crate::map_only_json_struct! {
    /// The `configuration` object returned by
    /// `GetTableBucketMaintenanceConfiguration`.
    ///
    /// Note the extra nesting required by the wire protocol: `configuration`
    /// contains an `icebergUnreferencedFileRemoval` value whose `settings` again
    /// contains an `icebergUnreferencedFileRemoval` object.
    #[skip_serializing_none]
    #[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
    #[serde(rename_all = "camelCase")]
    pub struct TableBucketMaintenanceConfiguration {
        /// Per-maintenance-type configuration.
        pub iceberg_unreferenced_file_removal: Option<TableBucketMaintenanceValue>,
    }
}

crate::map_only_json_struct! {
    /// Response body of `GetTableBucketMaintenanceConfiguration`.
    #[skip_serializing_none]
    #[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
    #[serde(rename_all = "camelCase")]
    pub struct GetTableBucketMaintenanceConfigurationResult {
        /// ARN of the queried Table Bucket.
        #[serde(rename = "tableBucketARN")]
        pub table_bucket_arn: String,
        /// Maintenance configuration.
        #[serde(default)]
        pub configuration: TableBucketMaintenanceConfiguration,
    }
}

crate::map_only_json_struct! {
    /// Root request/response document of the Table Bucket logging APIs.
    ///
    /// Serializes to `{"BucketLoggingStatus":{...}}`. Use the [`Default`] value to
    /// disable logging: it serializes to `{"BucketLoggingStatus":{}}`.
    #[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
    pub struct TableBucketLoggingStatus {
        /// The `BucketLoggingStatus` container.
        #[serde(rename = "BucketLoggingStatus")]
        pub bucket_logging_status: TableBucketLoggingConfiguration,
    }
}

impl TableBucketLoggingStatus {
    /// Enable logging with the given `LoggingEnabled` configuration.
    pub fn enabled(logging_enabled: TableBucketLoggingEnabled) -> Self {
        Self {
            bucket_logging_status: TableBucketLoggingConfiguration {
                logging_enabled: Some(logging_enabled),
            },
        }
    }

    /// Disable logging. Serializes to `{"BucketLoggingStatus":{}}`.
    pub fn disabled() -> Self {
        Self::default()
    }
}

crate::map_only_json_struct! {
    /// Contents of the `BucketLoggingStatus` object.
    #[skip_serializing_none]
    #[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
    pub struct TableBucketLoggingConfiguration {
        /// Log delivery configuration. `None` means logging is disabled.
        #[serde(
            rename = "LoggingEnabled",
            default,
            deserialize_with = "deserialize_logging_enabled"
        )]
        pub logging_enabled: Option<TableBucketLoggingEnabled>,
    }
}

crate::map_only_json_struct! {
    /// The `LoggingEnabled` object.
    ///
    /// For `GetTableBucketLogging`, the service returns an empty object when
    /// logging has never been enabled; that empty object is decoded as `None` by
    /// [`TableBucketLoggingConfiguration::logging_enabled`]. When enabling logging
    /// with `PutTableBucketLogging`, `target_bucket` is required by the service.
    #[skip_serializing_none]
    #[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
    #[serde(rename_all = "PascalCase")]
    pub struct TableBucketLoggingEnabled {
        /// Destination bucket. Must be an ordinary OSS bucket in the same account
        /// and region; HNS buckets and the Table Bucket itself are rejected.
        pub target_bucket: Option<String>,
        /// Prefix of generated log object names. Must not start with `/` or `\`.
        pub target_prefix: Option<String>,
        /// Optional suffix configuration.
        pub target_suffix: Option<TableBucketLoggingTargetSuffix>,
        /// Whether to emit a success marker object.
        pub push_success_marker: Option<bool>,
        /// Log delivery role. When non-empty it must be a valid role identifier.
        pub logging_role: Option<String>,
        /// Log object naming format: `Flat`, `DateBucket` or `BucketDate`.
        pub object_key_format: Option<String>,
    }
}

crate::map_only_json_struct! {
    /// The `TargetSuffix` object of a logging configuration.
    #[skip_serializing_none]
    #[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
    #[serde(rename_all = "PascalCase")]
    pub struct TableBucketLoggingTargetSuffix {
        /// Whether to append a random part to log object names.
        pub use_random_part: Option<bool>,
    }
}

impl TableBucketLoggingEnabled {
    /// Create an enabled logging configuration targeting `target_bucket`.
    pub fn new(target_bucket: impl Into<String>) -> Self {
        Self {
            target_bucket: Some(target_bucket.into()),
            ..Default::default()
        }
    }

    fn is_empty(&self) -> bool {
        self.target_bucket.is_none()
            && self.target_prefix.is_none()
            && self.target_suffix.is_none()
            && self.push_success_marker.is_none()
            && self.logging_role.is_none()
            && self.object_key_format.is_none()
    }
}

fn deserialize_logging_enabled<'de, D>(
    deserializer: D,
) -> std::result::Result<Option<TableBucketLoggingEnabled>, D::Error>
where
    D: Deserializer<'de>,
{
    let enabled = Option::<TableBucketLoggingEnabled>::deserialize(deserializer)?;
    Ok(enabled.filter(|value| !value.is_empty()))
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct EncryptionConfigurationBody {
    encryption_configuration: EncryptionConfiguration,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ResourcePolicyBody {
    resource_policy: String,
}

#[derive(Serialize)]
struct MaintenanceValueBody<'a> {
    value: &'a TableBucketMaintenanceValue,
}

/// Operations on OSS Tables Table Buckets.
///
/// All methods are implemented on [`Client`] and send requests to the
/// `osstables` endpoint of the client's region. Methods that take
/// `table_bucket_arn` sign the request with that ARN as the bucket and URL
/// encode it as a single path segment.
pub trait TableBucketOperations {
    /// Create a Table Bucket (`PUT /buckets`).
    ///
    /// Each account can have at most 10 Table Buckets per region and names are
    /// unique within an account and region. Supplying
    /// [`CreateTableBucketParams::encryption_configuration`] additionally
    /// requires the `oss:PutTableBucketEncryption` permission.
    ///
    /// Official document: <https://help.aliyun.com/zh/oss/developer-reference/createtablebucket>
    fn create_table_bucket(
        &self,
        params: CreateTableBucketParams,
    ) -> impl Future<Output = Result<CreateTableBucketResult>>;

    /// Get Table Bucket details (`GET /buckets/{tableBucketARN}`).
    ///
    /// Official document: <https://help.aliyun.com/zh/oss/developer-reference/gettablebucket>
    fn get_table_bucket(&self, table_bucket_arn: &str) -> impl Future<Output = Result<TableBucketSummary>>;

    /// List Table Buckets in the account and region
    /// (`GET /buckets?prefix=&continuationToken=&maxBuckets=`).
    ///
    /// Pass `None` for the service defaults (up to 1000 buckets per page).
    /// When the response contains a
    /// [`continuation_token`](ListTableBucketsResult::continuation_token),
    /// pass it to [`ListTableBucketsParams::continuation_token`] to fetch the
    /// next page.
    ///
    /// Official document: <https://help.aliyun.com/zh/oss/developer-reference/listtablebuckets>
    fn list_table_buckets(
        &self,
        params: Option<ListTableBucketsParams>,
    ) -> impl Future<Output = Result<ListTableBucketsResult>>;

    /// Delete a Table Bucket (`DELETE /buckets/{tableBucketARN}`).
    ///
    /// The Table Bucket must not contain any namespaces. Deletion is
    /// irreversible.
    ///
    /// Official document: <https://help.aliyun.com/zh/oss/developer-reference/deletetablebucket>
    fn delete_table_bucket(&self, table_bucket_arn: &str) -> impl Future<Output = Result<()>>;

    /// Set the default server-side encryption of a Table Bucket
    /// (`PUT /buckets/{tableBucketARN}/encryption`).
    ///
    /// `AES256` is currently the only supported algorithm. New tables inherit
    /// this configuration; existing tables are unaffected.
    ///
    /// Official document: <https://help.aliyun.com/zh/oss/developer-reference/puttablebucketencryption>
    fn put_table_bucket_encryption(
        &self,
        table_bucket_arn: &str,
        encryption_configuration: EncryptionConfiguration,
    ) -> impl Future<Output = Result<()>>;

    /// Get the default server-side encryption configuration
    /// (`GET /buckets/{tableBucketARN}/encryption`).
    ///
    /// Official document: <https://help.aliyun.com/zh/oss/developer-reference/gettablebucketencryption>
    fn get_table_bucket_encryption(
        &self,
        table_bucket_arn: &str,
    ) -> impl Future<Output = Result<GetTableBucketEncryptionResult>>;

    /// Delete the default server-side encryption configuration
    /// (`DELETE /buckets/{tableBucketARN}/encryption`).
    ///
    /// Only affects tables created afterwards; existing table encryption is
    /// unchanged.
    ///
    /// Official document: <https://help.aliyun.com/zh/oss/developer-reference/deletetablebucketencryption>
    fn delete_table_bucket_encryption(&self, table_bucket_arn: &str) -> impl Future<Output = Result<()>>;

    /// Replace the Table Bucket resource policy
    /// (`PUT /buckets/{tableBucketARN}/policy`).
    ///
    /// `resource_policy` is a raw IAM-policy JSON string; it is sent as the
    /// `resourcePolicy` field of the JSON body.
    ///
    /// Official document: <https://help.aliyun.com/zh/oss/developer-reference/puttablebucketpolicy>
    fn put_table_bucket_policy(
        &self,
        table_bucket_arn: &str,
        resource_policy: impl Into<String>,
    ) -> impl Future<Output = Result<()>>;

    /// Get the Table Bucket resource policy
    /// (`GET /buckets/{tableBucketARN}/policy`).
    ///
    /// The service returns `404 NotFoundException` when no policy is set.
    ///
    /// Official document: <https://help.aliyun.com/zh/oss/developer-reference/gettablebucketpolicy>
    fn get_table_bucket_policy(
        &self,
        table_bucket_arn: &str,
    ) -> impl Future<Output = Result<GetTableBucketPolicyResult>>;

    /// Delete the Table Bucket resource policy
    /// (`DELETE /buckets/{tableBucketARN}/policy`).
    ///
    /// Deleting a policy that does not exist still succeeds.
    ///
    /// Official document: <https://help.aliyun.com/zh/oss/developer-reference/deletetablebucketpolicy>
    fn delete_table_bucket_policy(&self, table_bucket_arn: &str) -> impl Future<Output = Result<()>>;

    /// Set a Table Bucket maintenance configuration
    /// (`PUT /buckets/{tableBucketARN}/maintenance/{type}`).
    ///
    /// Currently `type` must be
    /// [`ICEBERG_UNREFERENCED_FILE_REMOVAL`]. The request body is
    /// `{"value": value}`.
    ///
    /// Official document: <https://help.aliyun.com/zh/oss/developer-reference/puttablebucketmaintenanceconfiguration>
    fn put_table_bucket_maintenance_configuration(
        &self,
        table_bucket_arn: &str,
        maintenance_type: &str,
        value: TableBucketMaintenanceValue,
    ) -> impl Future<Output = Result<()>>;

    /// Get the Table Bucket maintenance configuration
    /// (`GET /buckets/{tableBucketARN}/maintenance`).
    ///
    /// When no maintenance configuration has been configured, the returned
    /// [`TableBucketMaintenanceValue::status`] is `disabled`.
    ///
    /// Official document: <https://help.aliyun.com/zh/oss/developer-reference/gettablebucketmaintenanceconfiguration>
    fn get_table_bucket_maintenance_configuration(
        &self,
        table_bucket_arn: &str,
    ) -> impl Future<Output = Result<GetTableBucketMaintenanceConfigurationResult>>;

    /// Configure Table Bucket access logging
    /// (`PUT /buckets/{tableBucketARN}/logging`).
    ///
    /// Use [`TableBucketLoggingStatus::default`] to disable logging, or
    /// [`TableBucketOperations::delete_table_bucket_logging`]. The request
    /// carries a `Content-MD5` header computed by the transport.
    ///
    /// Official document: <https://help.aliyun.com/zh/oss/developer-reference/puttablebucketlogging>
    fn put_table_bucket_logging(
        &self,
        table_bucket_arn: &str,
        status: TableBucketLoggingStatus,
    ) -> impl Future<Output = Result<()>>;

    /// Get the Table Bucket access-logging configuration
    /// (`GET /buckets/{tableBucketARN}/logging`).
    ///
    /// Returns `200` with an empty `LoggingEnabled` object when logging is not
    /// enabled; that empty object is exposed as
    /// [`TableBucketLoggingConfiguration::logging_enabled`] being `None`.
    ///
    /// Official document: <https://help.aliyun.com/zh/oss/developer-reference/gettablebucketlogging>
    fn get_table_bucket_logging(
        &self,
        table_bucket_arn: &str,
    ) -> impl Future<Output = Result<TableBucketLoggingStatus>>;

    /// Delete the Table Bucket access-logging configuration
    /// (`DELETE /buckets/{tableBucketARN}/logging`).
    ///
    /// Returns success even when logging is already disabled.
    ///
    /// Official document: <https://help.aliyun.com/zh/oss/developer-reference/deletetablebucketlogging>
    fn delete_table_bucket_logging(&self, table_bucket_arn: &str) -> impl Future<Output = Result<()>>;
}

impl TableBucketOperations for Client {
    async fn create_table_bucket(&self, params: CreateTableBucketParams) -> Result<CreateTableBucketResult> {
        super::send::<JsonResponseProcessor<CreateTableBucketResult>, (), _>(
            self,
            Method::PUT,
            None,
            &["buckets"],
            None,
            Some(&params),
        )
        .await
    }

    async fn get_table_bucket(&self, table_bucket_arn: &str) -> Result<TableBucketSummary> {
        super::send::<JsonResponseProcessor<TableBucketSummary>, (), ()>(
            self,
            Method::GET,
            Some(table_bucket_arn),
            &["buckets", table_bucket_arn],
            None,
            None,
        )
        .await
    }

    async fn list_table_buckets(
        &self,
        params: Option<ListTableBucketsParams>,
    ) -> Result<ListTableBucketsResult> {
        let params = params.unwrap_or_default();
        super::send::<JsonResponseProcessor<ListTableBucketsResult>, _, ()>(
            self,
            Method::GET,
            None,
            &["buckets"],
            Some(&params),
            None,
        )
        .await
    }

    async fn delete_table_bucket(&self, table_bucket_arn: &str) -> Result<()> {
        super::send::<EmptyResponseProcessor, (), ()>(
            self,
            Method::DELETE,
            Some(table_bucket_arn),
            &["buckets", table_bucket_arn],
            None,
            None,
        )
        .await
    }

    async fn put_table_bucket_encryption(
        &self,
        table_bucket_arn: &str,
        encryption_configuration: EncryptionConfiguration,
    ) -> Result<()> {
        let body = EncryptionConfigurationBody {
            encryption_configuration,
        };
        super::send::<EmptyResponseProcessor, (), _>(
            self,
            Method::PUT,
            Some(table_bucket_arn),
            &["buckets", table_bucket_arn, "encryption"],
            None,
            Some(&body),
        )
        .await
    }

    async fn get_table_bucket_encryption(
        &self,
        table_bucket_arn: &str,
    ) -> Result<GetTableBucketEncryptionResult> {
        super::send::<JsonResponseProcessor<GetTableBucketEncryptionResult>, (), ()>(
            self,
            Method::GET,
            Some(table_bucket_arn),
            &["buckets", table_bucket_arn, "encryption"],
            None,
            None,
        )
        .await
    }

    async fn delete_table_bucket_encryption(&self, table_bucket_arn: &str) -> Result<()> {
        super::send::<EmptyResponseProcessor, (), ()>(
            self,
            Method::DELETE,
            Some(table_bucket_arn),
            &["buckets", table_bucket_arn, "encryption"],
            None,
            None,
        )
        .await
    }

    async fn put_table_bucket_policy(
        &self,
        table_bucket_arn: &str,
        resource_policy: impl Into<String>,
    ) -> Result<()> {
        let body = ResourcePolicyBody {
            resource_policy: resource_policy.into(),
        };
        super::send::<EmptyResponseProcessor, (), _>(
            self,
            Method::PUT,
            Some(table_bucket_arn),
            &["buckets", table_bucket_arn, "policy"],
            None,
            Some(&body),
        )
        .await
    }

    async fn get_table_bucket_policy(&self, table_bucket_arn: &str) -> Result<GetTableBucketPolicyResult> {
        super::send::<JsonResponseProcessor<GetTableBucketPolicyResult>, (), ()>(
            self,
            Method::GET,
            Some(table_bucket_arn),
            &["buckets", table_bucket_arn, "policy"],
            None,
            None,
        )
        .await
    }

    async fn delete_table_bucket_policy(&self, table_bucket_arn: &str) -> Result<()> {
        super::send::<EmptyResponseProcessor, (), ()>(
            self,
            Method::DELETE,
            Some(table_bucket_arn),
            &["buckets", table_bucket_arn, "policy"],
            None,
            None,
        )
        .await
    }

    async fn put_table_bucket_maintenance_configuration(
        &self,
        table_bucket_arn: &str,
        maintenance_type: &str,
        value: TableBucketMaintenanceValue,
    ) -> Result<()> {
        let body = MaintenanceValueBody { value: &value };
        super::send::<EmptyResponseProcessor, (), _>(
            self,
            Method::PUT,
            Some(table_bucket_arn),
            &["buckets", table_bucket_arn, "maintenance", maintenance_type],
            None,
            Some(&body),
        )
        .await
    }

    async fn get_table_bucket_maintenance_configuration(
        &self,
        table_bucket_arn: &str,
    ) -> Result<GetTableBucketMaintenanceConfigurationResult> {
        super::send::<JsonResponseProcessor<GetTableBucketMaintenanceConfigurationResult>, (), ()>(
            self,
            Method::GET,
            Some(table_bucket_arn),
            &["buckets", table_bucket_arn, "maintenance"],
            None,
            None,
        )
        .await
    }

    async fn put_table_bucket_logging(
        &self,
        table_bucket_arn: &str,
        status: TableBucketLoggingStatus,
    ) -> Result<()> {
        super::send::<EmptyResponseProcessor, (), _>(
            self,
            Method::PUT,
            Some(table_bucket_arn),
            &["buckets", table_bucket_arn, "logging"],
            None,
            Some(&status),
        )
        .await
    }

    async fn get_table_bucket_logging(&self, table_bucket_arn: &str) -> Result<TableBucketLoggingStatus> {
        super::send::<JsonResponseProcessor<TableBucketLoggingStatus>, (), ()>(
            self,
            Method::GET,
            Some(table_bucket_arn),
            &["buckets", table_bucket_arn, "logging"],
            None,
            None,
        )
        .await
    }

    async fn delete_table_bucket_logging(&self, table_bucket_arn: &str) -> Result<()> {
        super::send::<EmptyResponseProcessor, (), ()>(
            self,
            Method::DELETE,
            Some(table_bucket_arn),
            &["buckets", table_bucket_arn, "logging"],
            None,
            None,
        )
        .await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn create_params_serialize_without_encryption() {
        let params = CreateTableBucketParams {
            name: "my-table-bucket".to_string(),
            encryption_configuration: None,
        };
        assert_eq!(serde_json::to_string(&params).unwrap(), r#"{"name":"my-table-bucket"}"#);
    }

    #[test]
    fn create_params_serialize_encryption_configuration() {
        let params = CreateTableBucketParams {
            name: "my-table-bucket".to_string(),
            encryption_configuration: Some(EncryptionConfiguration {
                sse_algorithm: "AES256".to_string(),
                kms_key_arn: None,
            }),
        };
        let body = serde_json::to_string(&params).unwrap();
        assert!(body.contains(r#""encryptionConfiguration":{"sseAlgorithm":"AES256"}"#));
        assert!(!body.contains("kmsKeyArn"));
    }

    #[test]
    fn list_params_serialize_wire_names() {
        let params = ListTableBucketsParams {
            continuation_token: Some("next".to_string()),
            max_buckets: Some(10),
            prefix: Some("my-".to_string()),
        };
        assert_eq!(
            crate::ser::to_string(&params).unwrap(),
            "continuationToken=next&maxBuckets=10&prefix=my-"
        );
    }

    #[test]
    fn list_params_omit_absent_fields() {
        assert_eq!(crate::ser::to_string(&ListTableBucketsParams::default()).unwrap(), "");
    }

    #[test]
    fn table_bucket_summary_parses_get_response() {
        let json = r#"{
          "arn": "acs:osstables:cn-hangzhou:1234567890:bucket/my-table-bucket",
          "createdAt": "2024-01-01T00:00:00.000000Z",
          "name": "my-table-bucket",
          "ownerAccountId": "1234567890",
          "tableBucketId": "xxxxxxxx-xxxx-xxxx-xxxx-xxxxxxxxxxxx",
          "type": "customer"
        }"#;
        let parsed: TableBucketSummary = serde_json::from_str(json).unwrap();
        assert_eq!(parsed.name, "my-table-bucket");
        assert_eq!(parsed.owner_account_id, "1234567890");
        assert_eq!(parsed.bucket_type, "customer");
    }

    #[test]
    fn list_result_parses_pagination_and_empty_page() {
        let json = r#"{
          "continuationToken": "xxxxx",
          "tableBuckets": [{
            "arn": "acs:osstables:cn-hangzhou:1234567890:bucket/b",
            "createdAt": "2024-01-01T00:00:00.000000Z",
            "name": "b",
            "ownerAccountId": "1234567890",
            "tableBucketId": "id",
            "type": "customer"
          }]
        }"#;
        let parsed: ListTableBucketsResult = serde_json::from_str(json).unwrap();
        assert_eq!(parsed.continuation_token.as_deref(), Some("xxxxx"));
        assert_eq!(parsed.table_buckets.len(), 1);

        let empty: ListTableBucketsResult = serde_json::from_str(r#"{"tableBuckets":[]}"#).unwrap();
        assert!(empty.table_buckets.is_empty());
        assert!(empty.continuation_token.is_none());
    }

    #[test]
    fn encryption_result_parses_envelope() {
        let json = r#"{"encryptionConfiguration":{"sseAlgorithm":"AES256","kmsKeyArn":""}}"#;
        let parsed: GetTableBucketEncryptionResult = serde_json::from_str(json).unwrap();
        assert_eq!(parsed.encryption_configuration.sse_algorithm, "AES256");
    }

    #[test]
    fn policy_result_parses_resource_policy() {
        let json = r#"{"resourcePolicy":"{\"Version\":\"1\",\"Statement\":[]}"}"#;
        let parsed: GetTableBucketPolicyResult = serde_json::from_str(json).unwrap();
        assert!(parsed.resource_policy.starts_with(r#"{"Version":"1""#));
    }

    #[test]
    fn maintenance_value_serializes_put_body() {
        let value = TableBucketMaintenanceValue {
            status: "enabled".to_string(),
            settings: Some(TableBucketMaintenanceSettings {
                iceberg_unreferenced_file_removal: Some(TableBucketIcebergUnreferencedFileRemovalSettings {
                    unreferenced_days: Some(5),
                    non_current_days: Some(15),
                }),
            }),
        };
        let body = MaintenanceValueBody { value: &value };
        assert_eq!(
            serde_json::to_string(&body).unwrap(),
            r#"{"value":{"status":"enabled","settings":{"icebergUnreferencedFileRemoval":{"unreferencedDays":5,"nonCurrentDays":15}}}}"#
        );
    }

    #[test]
    fn maintenance_result_parses_triple_nested_payload() {
        let json = r#"{
          "tableBucketARN": "acs:osstables:cn-hangzhou:1234567890:bucket/my-table-bucket",
          "configuration": {
            "icebergUnreferencedFileRemoval": {
              "status": "enabled",
              "settings": {
                "icebergUnreferencedFileRemoval": {
                  "unreferencedDays": 3,
                  "nonCurrentDays": 10
                }
              }
            }
          }
        }"#;
        let parsed: GetTableBucketMaintenanceConfigurationResult = serde_json::from_str(json).unwrap();
        assert_eq!(
            parsed.table_bucket_arn,
            "acs:osstables:cn-hangzhou:1234567890:bucket/my-table-bucket"
        );
        let value = parsed.configuration.iceberg_unreferenced_file_removal.unwrap();
        assert_eq!(value.status, "enabled");
        let settings = value.settings.unwrap().iceberg_unreferenced_file_removal.unwrap();
        assert_eq!(settings.unreferenced_days, Some(3));
        assert_eq!(settings.non_current_days, Some(10));
    }

    #[test]
    fn logging_status_parses_enabled_configuration() {
        let json = r#"{
          "BucketLoggingStatus": {
            "LoggingEnabled": {
              "TargetBucket": "my-log-bucket",
              "TargetPrefix": "tablelog/",
              "TargetSuffix": {"UseRandomPart": false},
              "PushSuccessMarker": false,
              "LoggingRole": "",
              "ObjectKeyFormat": "Flat"
            }
          }
        }"#;
        let parsed: TableBucketLoggingStatus = serde_json::from_str(json).unwrap();
        let enabled = parsed.bucket_logging_status.logging_enabled.unwrap();
        assert_eq!(enabled.target_bucket.as_deref(), Some("my-log-bucket"));
        assert_eq!(enabled.target_prefix.as_deref(), Some("tablelog/"));
        assert_eq!(enabled.target_suffix.unwrap().use_random_part, Some(false));
        assert_eq!(enabled.push_success_marker, Some(false));
        assert_eq!(enabled.logging_role.as_deref(), Some(""));
        assert_eq!(enabled.object_key_format.as_deref(), Some("Flat"));
    }

    #[test]
    fn logging_status_empty_logging_enabled_decodes_as_none() {
        let json = r#"{"BucketLoggingStatus":{"LoggingEnabled":{}}}"#;
        let parsed: TableBucketLoggingStatus = serde_json::from_str(json).unwrap();
        assert!(parsed.bucket_logging_status.logging_enabled.is_none());
    }

    #[test]
    fn logging_status_default_serializes_empty_status() {
        assert_eq!(
            serde_json::to_string(&TableBucketLoggingStatus::default()).unwrap(),
            r#"{"BucketLoggingStatus":{}}"#
        );
    }

    #[test]
    fn logging_status_serializes_enabled_configuration() {
        let status = TableBucketLoggingStatus {
            bucket_logging_status: TableBucketLoggingConfiguration {
                logging_enabled: Some(TableBucketLoggingEnabled {
                    target_bucket: Some("my-log-bucket".to_string()),
                    target_prefix: Some("tablelog/".to_string()),
                    target_suffix: Some(TableBucketLoggingTargetSuffix {
                        use_random_part: Some(false),
                    }),
                    push_success_marker: None,
                    logging_role: Some("AliyunOSSLoggingDefaultRole".to_string()),
                    object_key_format: Some("Flat".to_string()),
                }),
            },
        };
        assert_eq!(
            serde_json::to_string(&status).unwrap(),
            r#"{"BucketLoggingStatus":{"LoggingEnabled":{"TargetBucket":"my-log-bucket","TargetPrefix":"tablelog/","TargetSuffix":{"UseRandomPart":false},"LoggingRole":"AliyunOSSLoggingDefaultRole","ObjectKeyFormat":"Flat"}}}"#
        );
    }
}
