//! Typed models for the bucket metadata-management (Metadata) APIs.
//!
//! The models follow the XML layouts of:
//!
//! - [`CreateBucketMetadataConfiguration`](super::CreateBucketMetadataConfiguration)
//! - [`GetBucketMetadataConfiguration`](super::GetBucketMetadataConfiguration)
//! - [`DeleteBucketMetadataConfiguration`](super::DeleteBucketMetadataConfiguration)
//! - [`UpdateBucketMetadataInventoryTableConfiguration`](super::UpdateBucketMetadataInventoryTableConfiguration)
//! - [`UpdateBucketMetadataJournalTableConfiguration`](super::UpdateBucketMetadataJournalTableConfiguration)
//!
//! Official documents:
//! - <https://help.aliyun.com/zh/oss/developer-reference/createbucketmetadataconfiguration>
//! - <https://help.aliyun.com/zh/oss/developer-reference/getbucketmetadataconfiguration>
//! - <https://help.aliyun.com/zh/oss/developer-reference/deletebucketmetadataconfiguration>
//! - <https://help.aliyun.com/zh/oss/developer-reference/updatebucketmetadatainventorytableconfiguration>
//! - <https://help.aliyun.com/zh/oss/developer-reference/updatebucketmetadatajournaltableconfiguration>

use http::header::{CONTENT_TYPE, HeaderValue};
use http::{HeaderMap, HeaderName};
use serde::{Deserialize, Serialize};
use serde_with::skip_serializing_none;

use crate::body::content_md5;
use crate::error::Result;
use crate::ser::OnlyKeyField;

/// `ENABLED` / `DISABLED` switches used by the journal record-expiration and
/// inventory-table configuration elements.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize)]
pub enum MetadataConfigurationState {
    #[serde(rename = "ENABLED")]
    Enabled,
    #[serde(rename = "DISABLED")]
    Disabled,
}

crate::impl_string_enum_deserialize!(MetadataConfigurationState {
    "ENABLED" => Enabled,
    "DISABLED" => Disabled,
});

impl MetadataConfigurationState {
    /// Wire representation used by OSS.
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Enabled => "ENABLED",
            Self::Disabled => "DISABLED",
        }
    }
}

impl AsRef<str> for MetadataConfigurationState {
    fn as_ref(&self) -> &str {
        self.as_str()
    }
}

/// Query parameters for the `?metadataConfiguration` sub-resource.
#[derive(Debug, Clone, Default, Serialize)]
pub struct MetadataConfigurationParams {
    #[serde(rename = "metadataConfiguration")]
    metadata_configuration: OnlyKeyField,
}

impl MetadataConfigurationParams {
    pub fn new() -> Self {
        Self::default()
    }
}

/// Query parameters for the `?metadataInventoryTable` sub-resource.
#[derive(Debug, Clone, Default, Serialize)]
pub struct MetadataInventoryTableParams {
    #[serde(rename = "metadataInventoryTable")]
    metadata_inventory_table: OnlyKeyField,
}

impl MetadataInventoryTableParams {
    pub fn new() -> Self {
        Self::default()
    }
}

/// Query parameters for the `?metadataJournalTable` sub-resource.
#[derive(Debug, Clone, Default, Serialize)]
pub struct MetadataJournalTableParams {
    #[serde(rename = "metadataJournalTable")]
    metadata_journal_table: OnlyKeyField,
}

impl MetadataJournalTableParams {
    pub fn new() -> Self {
        Self::default()
    }
}

/// Optional headers accepted by every metadata-configuration operation.
#[derive(Debug, Clone, Default)]
pub struct MetadataConfigurationOptions {
    /// Expected owner of the bucket, sent as
    /// `x-oss-expected-bucket-owner`.
    pub expected_bucket_owner: Option<String>,
}

impl MetadataConfigurationOptions {
    /// Set the expected bucket owner account ID.
    pub fn expected_bucket_owner(mut self, owner: impl Into<String>) -> Self {
        self.expected_bucket_owner = Some(owner.into());
        self
    }

    pub(crate) fn into_headers(self) -> Result<HeaderMap> {
        let mut headers = HeaderMap::new();
        if let Some(owner) = self.expected_bucket_owner {
            headers.insert(HeaderName::from_static("x-oss-expected-bucket-owner"), owner.parse()?);
        }
        Ok(headers)
    }

    /// The official Go and Python SDKs attach the checksum of an empty body to
    /// these bodyless requests as well. Do the same so the signed request
    /// matches their wire format.
    pub(crate) fn into_bodyless_headers(self) -> Result<HeaderMap> {
        let mut headers = self.into_headers()?;
        headers.insert("content-md5", content_md5(b""));
        headers.insert(CONTENT_TYPE, HeaderValue::from_static("application/xml"));
        Ok(headers)
    }
}

/// `<EncryptionConfiguration>` for a managed metadata table.
///
/// `sse_algorithm` is kept as a string because the published examples use
/// both `SSE-KMS` and `oss:kms`; OSS validates the value server-side.
#[skip_serializing_none]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename = "EncryptionConfiguration", rename_all = "PascalCase")]
pub struct MetadataTableEncryptionConfiguration {
    pub sse_algorithm: String,
    pub kms_key_arn: Option<String>,
}

impl MetadataTableEncryptionConfiguration {
    pub fn new(sse_algorithm: impl Into<String>) -> Self {
        Self {
            sse_algorithm: sse_algorithm.into(),
            kms_key_arn: None,
        }
    }

    pub fn kms_key_arn(mut self, kms_key_arn: impl Into<String>) -> Self {
        self.kms_key_arn = Some(kms_key_arn.into());
        self
    }

    pub(crate) fn validate(&self) -> std::result::Result<(), &'static str> {
        if self.sse_algorithm.trim().is_empty() {
            return Err("EncryptionConfiguration requires SseAlgorithm");
        }
        if self.sse_algorithm.to_ascii_uppercase().contains("KMS")
            && self.kms_key_arn.as_deref().is_none_or(str::is_empty)
        {
            return Err("KmsKeyArn is required when SseAlgorithm uses KMS");
        }
        Ok(())
    }
}

/// `<RecordExpiration>` for the change-log (journal) table.
#[skip_serializing_none]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename = "RecordExpiration", rename_all = "PascalCase")]
pub struct MetadataTableRecordExpiration {
    pub expiration: MetadataConfigurationState,
    /// Required when `expiration` is [`MetadataConfigurationState::Enabled`];
    /// must be a positive integer.
    pub days: Option<u32>,
}

impl MetadataTableRecordExpiration {
    /// Enable record expiration with a positive number of days.
    pub fn enabled(days: u32) -> Self {
        Self {
            expiration: MetadataConfigurationState::Enabled,
            days: Some(days),
        }
    }

    /// Disable record expiration.
    pub fn disabled() -> Self {
        Self {
            expiration: MetadataConfigurationState::Disabled,
            days: None,
        }
    }

    pub(crate) fn validate(&self) -> std::result::Result<(), &'static str> {
        if self.expiration == MetadataConfigurationState::Enabled {
            match self.days {
                None => return Err("RecordExpiration requires Days when Expiration is ENABLED"),
                Some(0) => return Err("RecordExpiration Days must be greater than 0"),
                Some(_) => {},
            }
        }
        Ok(())
    }
}

/// `<JournalTableConfiguration>` request body for create and update.
#[skip_serializing_none]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename = "JournalTableConfiguration", rename_all = "PascalCase")]
pub struct JournalTableConfiguration {
    pub record_expiration: MetadataTableRecordExpiration,
    pub encryption_configuration: Option<MetadataTableEncryptionConfiguration>,
}

impl JournalTableConfiguration {
    pub fn new(record_expiration: MetadataTableRecordExpiration) -> Self {
        Self {
            record_expiration,
            encryption_configuration: None,
        }
    }

    pub fn encryption_configuration(
        mut self,
        encryption_configuration: MetadataTableEncryptionConfiguration,
    ) -> Self {
        self.encryption_configuration = Some(encryption_configuration);
        self
    }

    pub(crate) fn validate(&self) -> std::result::Result<(), &'static str> {
        self.record_expiration.validate()?;
        if let Some(encryption) = &self.encryption_configuration {
            encryption.validate()?;
        }
        Ok(())
    }
}

/// `<InventoryTableConfiguration>` for the live-inventory table.
#[skip_serializing_none]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename = "InventoryTableConfiguration", rename_all = "PascalCase")]
pub struct InventoryTableConfiguration {
    pub configuration_state: MetadataConfigurationState,
    pub encryption_configuration: Option<MetadataTableEncryptionConfiguration>,
}

impl InventoryTableConfiguration {
    /// Enable the live-inventory table.
    pub fn enabled() -> Self {
        Self {
            configuration_state: MetadataConfigurationState::Enabled,
            encryption_configuration: None,
        }
    }

    /// Disable the live-inventory table.
    pub fn disabled() -> Self {
        Self {
            configuration_state: MetadataConfigurationState::Disabled,
            encryption_configuration: None,
        }
    }

    pub fn encryption_configuration(
        mut self,
        encryption_configuration: MetadataTableEncryptionConfiguration,
    ) -> Self {
        self.encryption_configuration = Some(encryption_configuration);
        self
    }

    pub(crate) fn validate(&self) -> std::result::Result<(), &'static str> {
        match (&self.configuration_state, &self.encryption_configuration) {
            (MetadataConfigurationState::Disabled, Some(_)) => {
                Err("EncryptionConfiguration is only valid when ConfigurationState is ENABLED")
            },
            (_, Some(encryption)) => encryption.validate(),
            _ => Ok(()),
        }
    }
}

/// Root `<MetadataConfiguration>` request body for
/// `CreateBucketMetadataConfiguration`.
#[skip_serializing_none]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename = "MetadataConfiguration", rename_all = "PascalCase")]
pub struct MetadataConfiguration {
    pub journal_table_configuration: JournalTableConfiguration,
    /// Optional live-inventory table to enable together with the journal table.
    pub inventory_table_configuration: Option<InventoryTableConfiguration>,
}

impl MetadataConfiguration {
    pub fn new(journal_table_configuration: JournalTableConfiguration) -> Self {
        Self {
            journal_table_configuration,
            inventory_table_configuration: None,
        }
    }

    pub fn inventory_table_configuration(
        mut self,
        inventory_table_configuration: InventoryTableConfiguration,
    ) -> Self {
        self.inventory_table_configuration = Some(inventory_table_configuration);
        self
    }

    pub(crate) fn validate(&self) -> std::result::Result<(), &'static str> {
        self.journal_table_configuration.validate()?;
        if let Some(inventory) = &self.inventory_table_configuration {
            inventory.validate()?;
        }
        Ok(())
    }
}

/// `<Error>` reported for a metadata table that failed to be created.
#[skip_serializing_none]
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename = "Error", rename_all = "PascalCase")]
pub struct MetadataTableError {
    pub error_code: Option<String>,
    pub error_message: Option<String>,
}

/// `<DestinationResult>` of `GetBucketMetadataConfiguration`.
#[skip_serializing_none]
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename = "DestinationResult", rename_all = "PascalCase")]
pub struct MetadataTableDestinationResult {
    pub table_bucket_arn: Option<String>,
    pub table_bucket_type: Option<String>,
    pub table_namespace: Option<String>,
}

/// `<JournalTableConfigurationResult>` of `GetBucketMetadataConfiguration`.
#[skip_serializing_none]
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename = "JournalTableConfigurationResult", rename_all = "PascalCase")]
pub struct JournalTableConfigurationResult {
    /// `CREATING`, `ACTIVE`, or `FAILED`.
    pub table_status: Option<String>,
    /// Fixed to `journal`.
    pub table_name: Option<String>,
    pub table_arn: Option<String>,
    pub record_expiration: Option<MetadataTableRecordExpiration>,
    pub encryption_configuration: Option<MetadataTableEncryptionConfiguration>,
    pub error: Option<MetadataTableError>,
}

/// `<InventoryTableConfigurationResult>` of `GetBucketMetadataConfiguration`.
#[skip_serializing_none]
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename = "InventoryTableConfigurationResult", rename_all = "PascalCase")]
pub struct InventoryTableConfigurationResult {
    pub configuration_state: Option<String>,
    /// `CREATING`, `BACKFILLING`, `ACTIVE`, or `FAILED`.
    pub table_status: Option<String>,
    /// Fixed to `inventory`.
    pub table_name: Option<String>,
    pub table_arn: Option<String>,
    pub encryption_configuration: Option<MetadataTableEncryptionConfiguration>,
    pub error: Option<MetadataTableError>,
}

/// `<MetadataConfigurationResult>` container of the get response.
#[skip_serializing_none]
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename = "MetadataConfigurationResult", rename_all = "PascalCase")]
pub struct MetadataConfigurationResult {
    pub destination_result: Option<MetadataTableDestinationResult>,
    pub journal_table_configuration_result: Option<JournalTableConfigurationResult>,
    pub inventory_table_configuration_result: Option<InventoryTableConfigurationResult>,
}

/// Root `<GetBucketMetadataConfigurationResult>` get response.
#[skip_serializing_none]
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename = "GetBucketMetadataConfigurationResult", rename_all = "PascalCase")]
pub struct GetBucketMetadataConfigurationResult {
    #[serde(default)]
    pub metadata_configuration_result: MetadataConfigurationResult,
}

impl crate::response::XmlRoot for GetBucketMetadataConfigurationResult {
    const ROOT_TAG: &'static str = "GetBucketMetadataConfigurationResult";
}

#[cfg(test)]
mod tests {
    use super::*;

    fn configuration() -> MetadataConfiguration {
        MetadataConfiguration::new(JournalTableConfiguration::new(MetadataTableRecordExpiration::enabled(7)))
            .inventory_table_configuration(InventoryTableConfiguration::enabled())
    }

    #[test]
    fn create_body_uses_documented_xml_names() {
        let xml = quick_xml::se::to_string(&configuration()).unwrap();
        assert_eq!(
            xml,
            "<MetadataConfiguration>\
             <JournalTableConfiguration>\
             <RecordExpiration><Expiration>ENABLED</Expiration><Days>7</Days></RecordExpiration>\
             </JournalTableConfiguration>\
             <InventoryTableConfiguration><ConfigurationState>ENABLED</ConfigurationState></InventoryTableConfiguration>\
             </MetadataConfiguration>"
        );
    }

    #[test]
    fn encryption_serializes_documented_names() {
        let encryption = MetadataTableEncryptionConfiguration::new("SSE-KMS")
            .kms_key_arn("acs:kms:cn-hangzhou:1234567890123456:key/key-id");
        let xml = quick_xml::se::to_string(&encryption).unwrap();
        assert_eq!(
            xml,
            "<EncryptionConfiguration><SseAlgorithm>SSE-KMS</SseAlgorithm>\
             <KmsKeyArn>acs:kms:cn-hangzhou:1234567890123456:key/key-id</KmsKeyArn></EncryptionConfiguration>"
        );
    }

    #[test]
    fn validates_record_expiration_days() {
        assert!(MetadataTableRecordExpiration::enabled(7).validate().is_ok());
        assert!(MetadataTableRecordExpiration::disabled().validate().is_ok());
        assert!(
            MetadataTableRecordExpiration {
                expiration: MetadataConfigurationState::Enabled,
                days: None,
            }
            .validate()
            .is_err()
        );
        assert!(
            MetadataTableRecordExpiration {
                expiration: MetadataConfigurationState::Enabled,
                days: Some(0),
            }
            .validate()
            .is_err()
        );
    }

    #[test]
    fn rejects_encryption_when_inventory_is_disabled() {
        let inventory = InventoryTableConfiguration::disabled()
            .encryption_configuration(MetadataTableEncryptionConfiguration::new("AES256"));
        assert!(inventory.validate().is_err());
    }

    #[test]
    fn parses_get_response() {
        let xml = r#"<GetBucketMetadataConfigurationResult>
  <MetadataConfigurationResult>
    <DestinationResult>
      <TableBucketArn>acs:oss:cn-hangzhou:1234567890123456:table-bucket/oss-managed-table-bucket</TableBucketArn>
      <TableBucketType>oss-managed</TableBucketType>
      <TableNamespace>b_examplebucket</TableNamespace>
    </DestinationResult>
    <JournalTableConfigurationResult>
      <TableStatus>ACTIVE</TableStatus>
      <TableName>journal</TableName>
      <TableArn>acs:oss:cn-hangzhou:1234567890123456:table/b_examplebucket/journal</TableArn>
      <RecordExpiration><Expiration>ENABLED</Expiration><Days>7</Days></RecordExpiration>
    </JournalTableConfigurationResult>
    <InventoryTableConfigurationResult>
      <ConfigurationState>ENABLED</ConfigurationState>
      <TableStatus>BACKFILLING</TableStatus>
      <TableName>inventory</TableName>
      <TableArn>acs:oss:cn-hangzhou:1234567890123456:table/b_examplebucket/inventory</TableArn>
    </InventoryTableConfigurationResult>
  </MetadataConfigurationResult>
</GetBucketMetadataConfigurationResult>"#;
        let parsed: GetBucketMetadataConfigurationResult = quick_xml::de::from_str(xml).unwrap();
        let result = parsed.metadata_configuration_result;
        assert_eq!(
            result
                .destination_result
                .as_ref()
                .unwrap()
                .table_namespace
                .as_deref(),
            Some("b_examplebucket")
        );
        let journal = result.journal_table_configuration_result.as_ref().unwrap();
        assert_eq!(journal.table_status.as_deref(), Some("ACTIVE"));
        assert_eq!(journal.record_expiration.as_ref().unwrap().days, Some(7));
        let inventory = result.inventory_table_configuration_result.as_ref().unwrap();
        assert_eq!(inventory.table_status.as_deref(), Some("BACKFILLING"));
    }
}
