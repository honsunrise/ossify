//! Codec regressions for OSS Tables bucket and namespace wire models.
//!
//! These exercise the public types only. Signing, paths and headers are
//! covered by the crate's request tests; the cases here are the JSON shapes
//! that are easy to get wrong: optional request fields, the triple-nested
//! maintenance configuration, the empty `LoggingEnabled` object and the
//! capitalized `tableBucketARN` response field.

use ossify::ops::tables::EncryptionConfiguration;
use ossify::ops::tables::bucket::{
    CreateTableBucketParams,
    GetTableBucketMaintenanceConfigurationResult,
    TableBucketLoggingStatus,
};
use ossify::ops::tables::namespace::{CreateNamespaceResult, NamespaceSummary};

#[test]
fn create_table_bucket_omits_absent_encryption() {
    let params = CreateTableBucketParams {
        name: "my-table-bucket".to_string(),
        encryption_configuration: None,
    };
    assert_eq!(serde_json::to_string(&params).unwrap(), r#"{"name":"my-table-bucket"}"#);
}

#[test]
fn create_table_bucket_wire_encryption_configuration() {
    let params =
        CreateTableBucketParams::new("my-table-bucket").encryption_configuration(EncryptionConfiguration {
            sse_algorithm: "AES256".to_string(),
            kms_key_arn: None,
        });
    assert_eq!(
        serde_json::to_string(&params).unwrap(),
        r#"{"name":"my-table-bucket","encryptionConfiguration":{"sseAlgorithm":"AES256"}}"#
    );
}

#[test]
fn maintenance_configuration_parses_extra_wire_nesting() {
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
    let value = parsed.configuration.iceberg_unreferenced_file_removal.unwrap();
    let settings = value.settings.unwrap().iceberg_unreferenced_file_removal.unwrap();
    assert_eq!(value.status, "enabled");
    assert_eq!(settings.unreferenced_days, Some(3));
    assert_eq!(settings.non_current_days, Some(10));
}

#[test]
fn empty_logging_enabled_object_means_disabled() {
    let json = r#"{"BucketLoggingStatus":{"LoggingEnabled":{}}}"#;
    let parsed: TableBucketLoggingStatus = serde_json::from_str(json).unwrap();
    assert!(parsed.bucket_logging_status.logging_enabled.is_none());
}

#[test]
fn logging_disable_serializes_empty_status_object() {
    assert_eq!(
        serde_json::to_string(&TableBucketLoggingStatus::disabled()).unwrap(),
        r#"{"BucketLoggingStatus":{}}"#
    );
}

#[test]
fn namespace_result_parses_capitalized_arn_field() {
    let json = r#"{
      "namespace": ["my_namespace"],
      "tableBucketARN": "acs:osstables:cn-hangzhou:1234567890:bucket/my-table-bucket"
    }"#;
    let parsed: CreateNamespaceResult = serde_json::from_str(json).unwrap();
    assert_eq!(parsed.namespace, ["my_namespace"]);
    assert_eq!(
        parsed.table_bucket_arn,
        "acs:osstables:cn-hangzhou:1234567890:bucket/my-table-bucket"
    );
}

#[test]
fn namespace_summary_includes_table_bucket_id() {
    let json = r#"{
      "namespace": ["my_namespace"],
      "namespaceId": "26104520-f117-401a-9c09-94b031352251",
      "tableBucketId": "9cd83fc6-5f1b-420f-b1e0-f77024b7c225",
      "ownerAccountId": "1234567890",
      "createdAt": "2026-01-01T00:00:00.000000+00:00",
      "createdBy": "1234567890"
    }"#;
    let parsed: NamespaceSummary = serde_json::from_str(json).unwrap();
    assert_eq!(parsed.table_bucket_id, "9cd83fc6-5f1b-420f-b1e0-f77024b7c225");
}
