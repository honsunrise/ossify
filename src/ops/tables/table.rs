//! Table operations for OSS Tables.
//!
//! Every request is scoped to a Table Bucket ARN, which is signed as the
//! bucket and encoded as a single path segment. Table names use lowercase
//! letters, digits and underscores and are unique inside a namespace.
//!
//! Official documents:
//! - <https://help.aliyun.com/zh/oss/developer-reference/createtable>
//! - <https://help.aliyun.com/zh/oss/developer-reference/gettable>
//! - <https://help.aliyun.com/zh/oss/developer-reference/listtables>
//! - <https://help.aliyun.com/zh/oss/developer-reference/deletetable>
//! - <https://help.aliyun.com/zh/oss/developer-reference/renametable>
//! - <https://help.aliyun.com/zh/oss/developer-reference/gettableencryption>
//! - <https://help.aliyun.com/zh/oss/developer-reference/puttablepolicy>
//! - <https://help.aliyun.com/zh/oss/developer-reference/gettablepolicy>
//! - <https://help.aliyun.com/zh/oss/developer-reference/deletetablepolicy>
//! - <https://help.aliyun.com/zh/oss/developer-reference/puttablelogging>
//! - <https://help.aliyun.com/zh/oss/developer-reference/gettablelogging>
//! - <https://help.aliyun.com/zh/oss/developer-reference/deletetablelogging>

use std::collections::BTreeMap;
use std::future::Future;

use http::Method;
use serde::{Deserialize, Serialize};
use serde_with::skip_serializing_none;

use super::EncryptionConfiguration;
use crate::Client;
use crate::error::{Error, Result};
use crate::response::{BodyResponseProcessor, EmptyResponseProcessor};

/// Table format accepted by `CreateTable`.
///
/// OSS Tables currently creates Iceberg tables only; unknown future values
/// are preserved through [`TableFormat::Other`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum TableFormat {
    /// Apache Iceberg table (`ICEBERG` on the wire).
    #[serde(rename = "ICEBERG")]
    Iceberg,
    /// Forward-compatibility escape hatch.
    #[serde(untagged)]
    Other(String),
}

impl Default for TableFormat {
    fn default() -> Self {
        Self::Iceberg
    }
}

/// Type of a column in an Iceberg schema.
///
/// Iceberg primitive type names are open-ended (`decimal(10,2)`,
/// `fixed(16)`, and the V3 type set are all expressed as strings), so
/// [`IcebergFieldType::Primitive`] keeps the wire string. Struct, list and
/// map types are modelled explicitly and may nest recursively through
/// [`IcebergFieldType::Nested`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum IcebergFieldType {
    /// A primitive type name, for example `long` or `decimal(10,2)`.
    Primitive(String),
    /// A structured, list or map type.
    Nested(IcebergNestedType),
    /// Forward-compatibility escape hatch for a future nested type.
    Other(serde_json::Value),
}

impl IcebergFieldType {
    /// Create a primitive type from its wire name.
    pub fn primitive(field_type: impl Into<String>) -> Self {
        Self::Primitive(field_type.into())
    }

    /// Create a `struct` type with the given fields.
    pub fn structure(fields: Vec<IcebergSchemaField>) -> Self {
        Self::Nested(IcebergNestedType::Struct { fields })
    }

    /// Create a `list` type.
    pub fn list(element_id: i32, element: IcebergFieldType, element_required: bool) -> Self {
        Self::Nested(IcebergNestedType::List {
            element_id,
            element: Box::new(element),
            element_required,
        })
    }

    /// Create a `map` type. Map keys are never nullable in Iceberg.
    pub fn map(
        key_id: i32,
        key: IcebergFieldType,
        value_id: i32,
        value: IcebergFieldType,
        value_required: bool,
    ) -> Self {
        Self::Nested(IcebergNestedType::Map {
            key_id,
            key: Box::new(key),
            value_id,
            value: Box::new(value),
            value_required,
        })
    }
}

/// A `struct`, `list` or `map` Iceberg type.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum IcebergNestedType {
    /// A struct with named child fields.
    Struct {
        /// Child fields.
        fields: Vec<IcebergSchemaField>,
    },
    /// A list of one element type.
    List {
        /// Field id of the element.
        #[serde(rename = "element-id")]
        element_id: i32,
        /// Element type.
        element: Box<IcebergFieldType>,
        /// Whether elements may be `null`.
        #[serde(rename = "element-required", default)]
        element_required: bool,
    },
    /// A map from keys to values.
    Map {
        /// Field id of the key.
        #[serde(rename = "key-id")]
        key_id: i32,
        /// Key type.
        key: Box<IcebergFieldType>,
        /// Field id of the value.
        #[serde(rename = "value-id")]
        value_id: i32,
        /// Value type.
        value: Box<IcebergFieldType>,
        /// Whether values may be `null`.
        #[serde(rename = "value-required", default)]
        value_required: bool,
    },
}

/// One field of an Iceberg schema (`schema.fields[]`).
#[skip_serializing_none]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IcebergSchemaField {
    /// Iceberg field id.
    pub id: i32,
    /// Column name.
    pub name: String,
    /// Column type.
    #[serde(rename = "type")]
    pub field_type: IcebergFieldType,
    /// Whether the column is required. Defaults to `false` on the wire.
    #[serde(default)]
    pub required: bool,
}

impl IcebergSchemaField {
    /// Create a schema field.
    pub fn new(id: i32, name: impl Into<String>, field_type: IcebergFieldType) -> Self {
        Self {
            id,
            name: name.into(),
            field_type,
            required: false,
        }
    }

    /// Mark the field as required.
    pub fn required(mut self, required: bool) -> Self {
        self.required = required;
        self
    }
}

/// Iceberg V1 schema object (`metadata.iceberg.schema`).
#[skip_serializing_none]
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct IcebergSchema {
    /// Schema fields.
    #[serde(default)]
    pub fields: Vec<IcebergSchemaField>,
}

/// Iceberg V2 schema object (`metadata.iceberg.schemaV2`).
///
/// This form also carries `schema-id` and `identifier-field-ids` and supports
/// nested struct/list/map column types.
#[skip_serializing_none]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub struct IcebergSchemaV2 {
    /// Always `struct`.
    #[serde(rename = "type", default = "struct_type")]
    pub schema_type: String,
    /// Schema id.
    pub schema_id: Option<i32>,
    /// Field ids that form the identifier.
    pub identifier_field_ids: Option<Vec<i32>>,
    /// Top-level fields.
    #[serde(default)]
    pub fields: Vec<IcebergSchemaField>,
}

impl IcebergSchemaV2 {
    /// Create a V2 schema of type `struct`.
    pub fn new(fields: Vec<IcebergSchemaField>) -> Self {
        Self {
            schema_type: struct_type(),
            schema_id: None,
            identifier_field_ids: None,
            fields,
        }
    }
}

fn struct_type() -> String {
    "struct".to_string()
}

/// One field of an Iceberg partition spec.
#[skip_serializing_none]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IcebergPartitionField {
    /// Source column id.
    pub source_id: i32,
    /// Partition field id.
    pub field_id: Option<i32>,
    /// Transform name, for example `identity`, `day` or `bucket[256]`.
    pub transform: String,
    /// Partition field name.
    pub name: String,
}

/// Iceberg partition spec (`metadata.iceberg.partitionSpec`).
#[skip_serializing_none]
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IcebergPartitionSpec {
    /// Spec id.
    pub spec_id: Option<i32>,
    /// Partition fields.
    #[serde(default)]
    pub fields: Vec<IcebergPartitionField>,
}

/// Iceberg sort direction (`asc` or `desc`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum IcebergSortDirection {
    /// Ascending.
    Asc,
    /// Descending.
    Desc,
    /// Forward-compatibility escape hatch.
    #[serde(untagged)]
    Other(String),
}

/// Iceberg null ordering (`nulls-first` or `nulls-last`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum IcebergNullOrder {
    /// Null values precede non-null values.
    NullsFirst,
    /// Null values follow non-null values.
    NullsLast,
    /// Forward-compatibility escape hatch.
    #[serde(untagged)]
    Other(String),
}

/// One field of an Iceberg write order.
#[skip_serializing_none]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IcebergSortField {
    /// Source column id.
    pub source_id: i32,
    /// Transform name.
    pub transform: String,
    /// Sort direction.
    pub direction: IcebergSortDirection,
    /// Null ordering.
    pub null_order: IcebergNullOrder,
}

/// Iceberg write order (`metadata.iceberg.writeOrder`).
#[skip_serializing_none]
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IcebergWriteOrder {
    /// Order id.
    pub order_id: Option<i32>,
    /// Sort fields.
    #[serde(default)]
    pub fields: Vec<IcebergSortField>,
}

/// Iceberg table metadata supplied to `CreateTable`.
#[skip_serializing_none]
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IcebergMetadata {
    /// V1 schema definition.
    pub schema: Option<IcebergSchema>,
    /// V2 schema definition with nested type support.
    pub schema_v2: Option<IcebergSchemaV2>,
    /// Partition spec.
    pub partition_spec: Option<IcebergPartitionSpec>,
    /// Write order.
    pub write_order: Option<IcebergWriteOrder>,
    /// Table properties, for example `format-version`.
    pub properties: Option<BTreeMap<String, String>>,
}

/// Table metadata supplied to `CreateTable`.
#[skip_serializing_none]
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TableMetadata {
    /// Iceberg metadata. OSS Tables currently creates Iceberg tables only.
    pub iceberg: Option<IcebergMetadata>,
}

/// Request body of `CreateTable`
/// (`PUT /tables/{tableBucketARN}/{namespace}`).
#[skip_serializing_none]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateTableParams {
    /// Table name. 1-255 characters of lowercase letters, digits and
    /// underscores; must not start or end with `_` or use the `oss`, `acs`,
    /// `aliyun`, `alibaba` or `aws` prefixes.
    pub name: String,
    /// Table format. Defaults to `ICEBERG`.
    pub format: TableFormat,
    /// Optional encryption configuration. `AES256` is currently the only
    /// supported algorithm.
    pub encryption_configuration: Option<EncryptionConfiguration>,
    /// Optional Iceberg schema, partition spec, write order and properties.
    pub metadata: Option<TableMetadata>,
}

impl CreateTableParams {
    /// Create an Iceberg table with the given name and no metadata.
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            format: TableFormat::Iceberg,
            encryption_configuration: None,
            metadata: None,
        }
    }

    /// Attach table metadata.
    pub fn metadata(mut self, metadata: TableMetadata) -> Self {
        self.metadata = Some(metadata);
        self
    }

    /// Attach an encryption configuration.
    pub fn encryption_configuration(mut self, encryption_configuration: EncryptionConfiguration) -> Self {
        self.encryption_configuration = Some(encryption_configuration);
        self
    }
}

/// Response body of `CreateTable`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateTableResult {
    /// ARN of the created table.
    #[serde(rename = "tableARN")]
    pub table_arn: String,
    /// Version token used for optimistic concurrency control.
    pub version_token: String,
}

/// Table selector for `GetTable`.
///
/// The service exposes the same information by name or by table ARN. A table
/// ARN embeds its Table Bucket ARN, so the request is routed and signed with
/// that bucket.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GetTableParams {
    /// Look up a table inside a namespace.
    ByName {
        /// ARN of the containing Table Bucket.
        table_bucket_arn: String,
        /// Namespace name.
        namespace: String,
        /// Table name.
        name: String,
    },
    /// Look up a table by its full table ARN.
    ByArn {
        /// ARN of the table.
        table_arn: String,
    },
}

impl GetTableParams {
    /// Select a table by Table Bucket ARN, namespace and name.
    pub fn by_name(
        table_bucket_arn: impl Into<String>,
        namespace: impl Into<String>,
        name: impl Into<String>,
    ) -> Self {
        Self::ByName {
            table_bucket_arn: table_bucket_arn.into(),
            namespace: namespace.into(),
            name: name.into(),
        }
    }

    /// Select a table by its full table ARN.
    pub fn by_arn(table_arn: impl Into<String>) -> Self {
        Self::ByArn {
            table_arn: table_arn.into(),
        }
    }

    fn bucket_arn(&self) -> Result<&str> {
        match self {
            Self::ByName { table_bucket_arn, .. } => Ok(table_bucket_arn),
            Self::ByArn { table_arn } => table_bucket_arn_from_table_arn(table_arn),
        }
    }
}

fn table_bucket_arn_from_table_arn(table_arn: &str) -> Result<&str> {
    let invalid = || {
        Error::InvalidArgument(
            "expected a table ARN of the form \
             acs:osstables:{region}:{uid}:bucket/{bucketName}/table/{tableId}"
                .into(),
        )
    };
    let (bucket_arn, table_id) = match table_arn.rsplit_once("/table/") {
        Some(parts) => parts,
        None => return Err(invalid()),
    };
    if table_id.is_empty() || !bucket_arn.starts_with("acs:osstables:") || !bucket_arn.contains(":bucket/") {
        return Err(invalid());
    }
    Ok(bucket_arn)
}

#[skip_serializing_none]
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct GetTableQuery<'a> {
    #[serde(rename = "tableBucketARN")]
    table_bucket_arn: Option<&'a str>,
    namespace: Option<&'a str>,
    name: Option<&'a str>,
    #[serde(rename = "tableArn")]
    table_arn: Option<&'a str>,
}

/// Response body of `GetTable`.
#[skip_serializing_none]
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GetTableResult {
    /// Table name.
    pub name: String,
    /// Namespace path. OSS Tables currently returns one element.
    #[serde(default)]
    pub namespace: Vec<String>,
    /// Table ARN.
    #[serde(rename = "tableARN")]
    pub table_arn: String,
    /// Table format.
    pub format: TableFormat,
    /// Version token used for optimistic concurrency control.
    pub version_token: String,
    /// Current Iceberg metadata JSON location.
    pub metadata_location: Option<String>,
    /// Table warehouse location.
    pub warehouse_location: Option<String>,
    /// Table type, for example `customer`.
    #[serde(rename = "type")]
    pub table_type: String,
    /// Creation time in ISO 8601 format.
    pub created_at: Option<String>,
    /// Creator account id.
    pub created_by: Option<String>,
    /// Last modification time in ISO 8601 format.
    pub modified_at: Option<String>,
    /// Account id of the last modifier.
    pub modified_by: Option<String>,
    /// Owner account id.
    pub owner_account_id: Option<String>,
    /// Table Bucket id.
    pub table_bucket_id: Option<String>,
    /// Namespace id.
    pub namespace_id: Option<String>,
}

/// Query parameters of `ListTables`
/// (`GET /tables/{tableBucketARN}`).
#[skip_serializing_none]
#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ListTablesParams {
    /// Continuation token returned by a previous `ListTables` call.
    pub continuation_token: Option<String>,
    /// Maximum number of tables to return, between 1 and 1000. The service
    /// default is 1000.
    pub max_tables: Option<u32>,
    /// Restrict the listing to one namespace.
    pub namespace: Option<String>,
    /// Return only table names that start with this prefix.
    pub prefix: Option<String>,
}

impl ListTablesParams {
    /// Create empty query parameters.
    pub fn new() -> Self {
        Self::default()
    }

    /// Continue a previous listing.
    pub fn continuation_token(mut self, continuation_token: impl Into<String>) -> Self {
        self.continuation_token = Some(continuation_token.into());
        self
    }

    /// Limit the number of returned tables (1-1000).
    pub fn max_tables(mut self, max_tables: u32) -> Self {
        self.max_tables = Some(max_tables);
        self
    }

    /// Restrict the listing to one namespace.
    pub fn namespace(mut self, namespace: impl Into<String>) -> Self {
        self.namespace = Some(namespace.into());
        self
    }

    /// Filter tables by name prefix.
    pub fn prefix(mut self, prefix: impl Into<String>) -> Self {
        self.prefix = Some(prefix.into());
        self
    }
}

/// Summary element returned by `ListTables`.
#[skip_serializing_none]
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TableSummary {
    /// Table name.
    pub name: String,
    /// Namespace path.
    #[serde(default)]
    pub namespace: Vec<String>,
    /// Table ARN.
    #[serde(rename = "tableARN")]
    pub table_arn: String,
    /// Table type, for example `customer`.
    #[serde(rename = "type")]
    pub table_type: String,
    /// Creation time in ISO 8601 format.
    pub created_at: Option<String>,
    /// Last modification time in ISO 8601 format.
    pub modified_at: Option<String>,
}

/// Response body of `ListTables`.
#[skip_serializing_none]
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ListTablesResult {
    /// Tables in the current page.
    #[serde(default)]
    pub tables: Vec<TableSummary>,
    /// Token for the next page; absent when the listing is complete.
    pub continuation_token: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct VersionTokenQuery<'a> {
    #[serde(skip_serializing_if = "Option::is_none")]
    version_token: Option<&'a str>,
}

/// Request body of `RenameTable`.
#[skip_serializing_none]
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RenameTableParams {
    /// New namespace. At least one of `new_name` and `new_namespace_name`
    /// must be supplied.
    pub new_namespace_name: Option<String>,
    /// New table name. At least one of `new_name` and `new_namespace_name`
    /// must be supplied.
    pub new_name: Option<String>,
    /// Version token for optimistic concurrency control.
    pub version_token: Option<String>,
}

impl RenameTableParams {
    /// Create an empty rename request.
    pub fn new() -> Self {
        Self::default()
    }

    /// Move the table to another namespace.
    pub fn new_namespace_name(mut self, new_namespace_name: impl Into<String>) -> Self {
        self.new_namespace_name = Some(new_namespace_name.into());
        self
    }

    /// Rename the table.
    pub fn new_name(mut self, new_name: impl Into<String>) -> Self {
        self.new_name = Some(new_name.into());
        self
    }

    /// Require the table to still be at this version.
    pub fn version_token(mut self, version_token: impl Into<String>) -> Self {
        self.version_token = Some(version_token.into());
        self
    }
}

/// Response body of `GetTableEncryption`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GetTableEncryptionResult {
    /// Encryption inherited from the Table Bucket.
    pub encryption_configuration: EncryptionConfiguration,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ResourcePolicyBody<'a> {
    resource_policy: &'a str,
}

/// Response body of `GetTablePolicy`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GetTablePolicyResult {
    /// IAM-policy JSON document.
    pub resource_policy: String,
}

/// Table-level logging override returned by `GetTableLogging`.
///
/// `disabled` explicitly disables access logging for the table.
/// `not_configured` means the table follows the Table Bucket logging
/// configuration; it does not mean that logging is enabled.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum TableLoggingStatus {
    /// Access logging is explicitly disabled for this table.
    Disabled,
    /// No table-level override exists; the Table Bucket setting applies.
    NotConfigured,
    /// Forward-compatibility escape hatch.
    #[serde(untagged)]
    Other(String),
}

/// Request body of `PutTableLogging`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PutTableLoggingParams {
    /// The service currently accepts `disabled` only.
    pub status: TableLoggingStatus,
}

impl PutTableLoggingParams {
    /// Explicitly disable access logging for the table.
    pub fn disabled() -> Self {
        Self {
            status: TableLoggingStatus::Disabled,
        }
    }
}

/// Response body of `GetTableLogging`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GetTableLoggingResult {
    /// Table-level logging override.
    pub status: TableLoggingStatus,
}

/// Operations on OSS Tables tables.
///
/// All methods are implemented on [`Client`] and send requests to the
/// `osstables` endpoint of the client's region. `table_bucket_arn` is both the
/// signing bucket and a single URL-encoded path segment.
pub trait TableOperations {
    /// Create an Iceberg table
    /// (`PUT /tables/{tableBucketARN}/{namespace}`).
    ///
    /// Supplying `metadata` additionally requires `oss:PutTableData`;
    /// supplying `encryption_configuration` additionally requires
    /// `oss:PutTableEncryption`.
    ///
    /// Official document: <https://help.aliyun.com/zh/oss/developer-reference/createtable>
    fn create_table(
        &self,
        table_bucket_arn: &str,
        namespace: &str,
        params: CreateTableParams,
    ) -> impl Future<Output = Result<CreateTableResult>>;

    /// Get table details (`GET /get-table`).
    ///
    /// `by_name` sends `tableBucketARN`, `namespace` and `name`; `by_arn`
    /// sends only `tableArn` and derives the Table Bucket for routing and
    /// signing.
    ///
    /// Official document: <https://help.aliyun.com/zh/oss/developer-reference/gettable>
    fn get_table(&self, params: GetTableParams) -> impl Future<Output = Result<GetTableResult>>;

    /// List tables in a Table Bucket
    /// (`GET /tables/{tableBucketARN}?continuationToken=&maxTables=&namespace=&prefix=`).
    ///
    /// Pass `None` for the service defaults (up to 1000 tables per page).
    /// When the response contains a
    /// [`continuation_token`](ListTablesResult::continuation_token), pass it
    /// to [`ListTablesParams::continuation_token`] to fetch the next page.
    ///
    /// Official document: <https://help.aliyun.com/zh/oss/developer-reference/listtables>
    fn list_tables(
        &self,
        table_bucket_arn: &str,
        params: Option<ListTablesParams>,
    ) -> impl Future<Output = Result<ListTablesResult>>;

    /// Delete a table
    /// (`DELETE /tables/{tableBucketARN}/{namespace}/{name}?versionToken=`).
    ///
    /// Deleting removes both data and metadata and is irreversible. When
    /// `version_token` is supplied the service returns `409 Conflict` if the
    /// table has moved to another version.
    ///
    /// Official document: <https://help.aliyun.com/zh/oss/developer-reference/deletetable>
    fn delete_table(
        &self,
        table_bucket_arn: &str,
        namespace: &str,
        name: &str,
        version_token: Option<&str>,
    ) -> impl Future<Output = Result<()>>;

    /// Rename a table or move it to another namespace
    /// (`PUT /tables/{tableBucketARN}/{namespace}/{name}/rename`).
    ///
    /// At least one of [`RenameTableParams::new_name`] and
    /// [`RenameTableParams::new_namespace_name`] must be supplied.
    ///
    /// Official document: <https://help.aliyun.com/zh/oss/developer-reference/renametable>
    fn rename_table(
        &self,
        table_bucket_arn: &str,
        namespace: &str,
        name: &str,
        params: RenameTableParams,
    ) -> impl Future<Output = Result<()>>;

    /// Get the table encryption configuration
    /// (`GET /tables/{tableBucketARN}/{namespace}/{name}/encryption`).
    ///
    /// Supported for both Iceberg and Lance tables. `AES256` is currently the
    /// only algorithm; `kmsKeyArn` is an empty string for AES256 and set for
    /// KMS-managed keys.
    ///
    /// Official document: <https://help.aliyun.com/zh/oss/developer-reference/gettableencryption>
    fn get_table_encryption(
        &self,
        table_bucket_arn: &str,
        namespace: &str,
        name: &str,
    ) -> impl Future<Output = Result<GetTableEncryptionResult>>;

    /// Replace the table resource policy
    /// (`PUT /tables/{tableBucketARN}/{namespace}/{name}/policy`).
    ///
    /// `resource_policy` is a raw IAM-policy JSON string. Supported for both
    /// Iceberg and Lance tables.
    ///
    /// Official document: <https://help.aliyun.com/zh/oss/developer-reference/puttablepolicy>
    fn put_table_policy(
        &self,
        table_bucket_arn: &str,
        namespace: &str,
        name: &str,
        resource_policy: impl Into<String>,
    ) -> impl Future<Output = Result<()>>;

    /// Get the table resource policy
    /// (`GET /tables/{tableBucketARN}/{namespace}/{name}/policy`).
    ///
    /// Returns a `404` API error when no policy is configured.
    ///
    /// Official document: <https://help.aliyun.com/zh/oss/developer-reference/gettablepolicy>
    fn get_table_policy(
        &self,
        table_bucket_arn: &str,
        namespace: &str,
        name: &str,
    ) -> impl Future<Output = Result<GetTablePolicyResult>>;

    /// Delete the table resource policy
    /// (`DELETE /tables/{tableBucketARN}/{namespace}/{name}/policy`).
    ///
    /// Returns a `404` API error when no policy is configured.
    ///
    /// Official document: <https://help.aliyun.com/zh/oss/developer-reference/deletetablepolicy>
    fn delete_table_policy(
        &self,
        table_bucket_arn: &str,
        namespace: &str,
        name: &str,
    ) -> impl Future<Output = Result<()>>;

    /// Explicitly disable access logging for a table
    /// (`PUT /tables/{tableBucketARN}/{namespace}/{name}/logging`).
    ///
    /// The service currently accepts `disabled` only; log delivery
    /// destination and prefix come from the Table Bucket configuration.
    ///
    /// Official document: <https://help.aliyun.com/zh/oss/developer-reference/puttablelogging>
    fn put_table_logging(
        &self,
        table_bucket_arn: &str,
        namespace: &str,
        name: &str,
        params: PutTableLoggingParams,
    ) -> impl Future<Output = Result<()>>;

    /// Get the table-level logging override
    /// (`GET /tables/{tableBucketARN}/{namespace}/{name}/logging`).
    ///
    /// Official document: <https://help.aliyun.com/zh/oss/developer-reference/gettablelogging>
    fn get_table_logging(
        &self,
        table_bucket_arn: &str,
        namespace: &str,
        name: &str,
    ) -> impl Future<Output = Result<GetTableLoggingResult>>;

    /// Remove the table-level logging override, restoring the Table Bucket
    /// logging configuration
    /// (`DELETE /tables/{tableBucketARN}/{namespace}/{name}/logging`).
    ///
    /// Succeeds even when no table-level override exists.
    ///
    /// Official document: <https://help.aliyun.com/zh/oss/developer-reference/deletetablelogging>
    fn delete_table_logging(
        &self,
        table_bucket_arn: &str,
        namespace: &str,
        name: &str,
    ) -> impl Future<Output = Result<()>>;
}

impl TableOperations for Client {
    async fn create_table(
        &self,
        table_bucket_arn: &str,
        namespace: &str,
        params: CreateTableParams,
    ) -> Result<CreateTableResult> {
        super::send::<BodyResponseProcessor<CreateTableResult>, (), _>(
            self,
            Method::PUT,
            Some(table_bucket_arn),
            &["tables", table_bucket_arn, namespace],
            None,
            Some(&params),
        )
        .await
    }

    async fn get_table(&self, params: GetTableParams) -> Result<GetTableResult> {
        let table_bucket_arn = params.bucket_arn()?;
        let query = match &params {
            GetTableParams::ByName {
                table_bucket_arn,
                namespace,
                name,
            } => GetTableQuery {
                table_bucket_arn: Some(table_bucket_arn.as_str()),
                namespace: Some(namespace.as_str()),
                name: Some(name.as_str()),
                table_arn: None,
            },
            GetTableParams::ByArn { table_arn } => GetTableQuery {
                table_bucket_arn: None,
                namespace: None,
                name: None,
                table_arn: Some(table_arn.as_str()),
            },
        };
        super::send::<BodyResponseProcessor<GetTableResult>, _, ()>(
            self,
            Method::GET,
            Some(table_bucket_arn),
            &["get-table"],
            Some(&query),
            None,
        )
        .await
    }

    async fn list_tables(
        &self,
        table_bucket_arn: &str,
        params: Option<ListTablesParams>,
    ) -> Result<ListTablesResult> {
        let params = params.unwrap_or_default();
        super::send::<BodyResponseProcessor<ListTablesResult>, _, ()>(
            self,
            Method::GET,
            Some(table_bucket_arn),
            &["tables", table_bucket_arn],
            Some(&params),
            None,
        )
        .await
    }

    async fn delete_table(
        &self,
        table_bucket_arn: &str,
        namespace: &str,
        name: &str,
        version_token: Option<&str>,
    ) -> Result<()> {
        let query = VersionTokenQuery { version_token };
        super::send::<EmptyResponseProcessor, _, ()>(
            self,
            Method::DELETE,
            Some(table_bucket_arn),
            &["tables", table_bucket_arn, namespace, name],
            Some(&query),
            None,
        )
        .await
    }

    async fn rename_table(
        &self,
        table_bucket_arn: &str,
        namespace: &str,
        name: &str,
        params: RenameTableParams,
    ) -> Result<()> {
        super::send::<EmptyResponseProcessor, (), _>(
            self,
            Method::PUT,
            Some(table_bucket_arn),
            &["tables", table_bucket_arn, namespace, name, "rename"],
            None,
            Some(&params),
        )
        .await
    }

    async fn get_table_encryption(
        &self,
        table_bucket_arn: &str,
        namespace: &str,
        name: &str,
    ) -> Result<GetTableEncryptionResult> {
        super::send::<BodyResponseProcessor<GetTableEncryptionResult>, (), ()>(
            self,
            Method::GET,
            Some(table_bucket_arn),
            &["tables", table_bucket_arn, namespace, name, "encryption"],
            None,
            None,
        )
        .await
    }

    async fn put_table_policy(
        &self,
        table_bucket_arn: &str,
        namespace: &str,
        name: &str,
        resource_policy: impl Into<String>,
    ) -> Result<()> {
        let resource_policy: String = resource_policy.into();
        let body = ResourcePolicyBody {
            resource_policy: &resource_policy,
        };
        super::send::<EmptyResponseProcessor, (), _>(
            self,
            Method::PUT,
            Some(table_bucket_arn),
            &["tables", table_bucket_arn, namespace, name, "policy"],
            None,
            Some(&body),
        )
        .await
    }

    async fn get_table_policy(
        &self,
        table_bucket_arn: &str,
        namespace: &str,
        name: &str,
    ) -> Result<GetTablePolicyResult> {
        super::send::<BodyResponseProcessor<GetTablePolicyResult>, (), ()>(
            self,
            Method::GET,
            Some(table_bucket_arn),
            &["tables", table_bucket_arn, namespace, name, "policy"],
            None,
            None,
        )
        .await
    }

    async fn delete_table_policy(&self, table_bucket_arn: &str, namespace: &str, name: &str) -> Result<()> {
        super::send::<EmptyResponseProcessor, (), ()>(
            self,
            Method::DELETE,
            Some(table_bucket_arn),
            &["tables", table_bucket_arn, namespace, name, "policy"],
            None,
            None,
        )
        .await
    }

    async fn put_table_logging(
        &self,
        table_bucket_arn: &str,
        namespace: &str,
        name: &str,
        params: PutTableLoggingParams,
    ) -> Result<()> {
        super::send::<EmptyResponseProcessor, (), _>(
            self,
            Method::PUT,
            Some(table_bucket_arn),
            &["tables", table_bucket_arn, namespace, name, "logging"],
            None,
            Some(&params),
        )
        .await
    }

    async fn get_table_logging(
        &self,
        table_bucket_arn: &str,
        namespace: &str,
        name: &str,
    ) -> Result<GetTableLoggingResult> {
        super::send::<BodyResponseProcessor<GetTableLoggingResult>, (), ()>(
            self,
            Method::GET,
            Some(table_bucket_arn),
            &["tables", table_bucket_arn, namespace, name, "logging"],
            None,
            None,
        )
        .await
    }

    async fn delete_table_logging(&self, table_bucket_arn: &str, namespace: &str, name: &str) -> Result<()> {
        super::send::<EmptyResponseProcessor, (), ()>(
            self,
            Method::DELETE,
            Some(table_bucket_arn),
            &["tables", table_bucket_arn, namespace, name, "logging"],
            None,
            None,
        )
        .await
    }
}
