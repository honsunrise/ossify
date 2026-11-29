//! Wire-level regression tests for OSS Tables table resources.
//!
//! Each test drives a real [`Client`] request against a loopback HTTP server,
//! so path encoding, query casing, JSON bodies, request headers and response
//! decoding are exercised together.

mod support;

use std::collections::{BTreeMap, HashMap};
use std::net::SocketAddr;

use anyhow::{Result, bail};
use http::StatusCode;
use ossify::ops::tables::EncryptionConfiguration;
use ossify::ops::tables::lance::{
    DeleteLanceTaskResult,
    LanceCleanupTaskParams,
    LanceCompactionMode,
    LanceScalarIndexTaskParams,
    LanceScalarIndexType,
    LanceTableMaintenanceOperations,
    LanceTaskStatus,
    LanceTaskType,
    LanceVectorIndexTaskParams,
    LanceVectorIndexType,
    LanceVectorMetric,
    ListLanceTasksParams,
};
use ossify::ops::tables::maintenance::{
    GetTableMaintenanceConfigurationResult,
    IcebergCompactionStrategy,
    IcebergSnapshotManagementSettings,
    MaintenanceConfigurationStatus,
    MaintenanceJobRunStatus,
    TableMaintenanceOperations,
    TableMaintenanceSettings,
    TableMaintenanceType,
    TableMaintenanceValue,
    UpdateTableMetadataLocationParams,
};
use ossify::ops::tables::table::{
    CreateTableParams,
    GetTableParams,
    IcebergFieldType,
    IcebergMetadata,
    IcebergSchemaField,
    IcebergSchemaV2,
    ListTablesParams,
    PutTableLoggingParams,
    RenameTableParams,
    TableFormat,
    TableLoggingStatus,
    TableMetadata,
    TableOperations,
};
use ossify::{Client, Error, UrlStyle};
use serde_json::{Value, json};
use support::{Captured, start_server};

const TABLE_BUCKET_ARN: &str = "acs:osstables:cn-hangzhou:1234567890:bucket/my-table-bucket";
const TABLE_ARN: &str = "acs:osstables:cn-hangzhou:1234567890:bucket/my-table-bucket/table/table-1";

impl Captured {
    fn query(&self) -> HashMap<String, String> {
        let Some((_, query)) = self.target.split_once('?') else {
            return HashMap::new();
        };
        url::form_urlencoded::parse(query.as_bytes())
            .into_owned()
            .collect()
    }

    fn json_body(&self) -> Result<Value> {
        Ok(serde_json::from_slice(&self.body)?)
    }
}

fn test_client(addr: SocketAddr) -> Result<Client> {
    Ok(Client::builder()
        .endpoint(format!("http://{addr}"))
        .region("cn-hangzhou")
        .access_key_id("test-ak")
        .access_key_secret("test-sk")
        .url_style(UrlStyle::Path)
        .build()?)
}

fn json_response(body: &str) -> String {
    format!(
        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )
}

fn json_response_with_table_id(body: &str, table_id: &str) -> String {
    format!(
        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nx-oss-table-id: {table_id}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )
}

fn empty_response() -> String {
    "HTTP/1.1 204 No Content\r\nConnection: close\r\n\r\n".to_string()
}

fn empty_response_with_table_id(table_id: &str) -> String {
    format!("HTTP/1.1 204 No Content\r\nx-oss-table-id: {table_id}\r\nConnection: close\r\n\r\n")
}

#[tokio::test]
async fn create_namespace_uses_the_arn_returned_by_create_table_bucket() -> Result<()> {
    use ossify::ops::tables::bucket::CreateTableBucketParams;
    use ossify::ops::tables::{NamespaceOperations, TableBucketOperations};

    let (addr, server) = start_server(json_response(&format!(r#"{{"arn":"{TABLE_BUCKET_ARN}"}}"#))).await?;
    let bucket = test_client(addr)?
        .create_table_bucket(CreateTableBucketParams::new("my-table-bucket"))
        .await?;
    let creation = server.await??;
    assert_eq!(creation.method, "PUT");
    assert_eq!(creation.target, "/buckets");
    assert_eq!(creation.json_body()?, json!({"name": "my-table-bucket"}));

    let response = json!({"namespace": ["analytics"], "tableBucketARN": TABLE_BUCKET_ARN});
    let (addr, server) = start_server(json_response(&response.to_string())).await?;
    let ns = test_client(addr)?
        .create_namespace(&bucket.arn, vec!["analytics".into()])
        .await?;
    assert_eq!(ns.table_bucket_arn, bucket.arn);
    assert_eq!(ns.namespace, ["analytics"]);
    let scoped = server.await??;
    assert_eq!(scoped.method, "PUT");
    assert_eq!(
        scoped.target,
        "/namespaces/acs%3Aosstables%3Acn-hangzhou%3A1234567890%3Abucket%2Fmy-table-bucket"
    );
    assert_eq!(scoped.json_body()?, json!({"namespace": ["analytics"]}));
    assert!(
        scoped
            .header("authorization")
            .unwrap()
            .contains("/osstables/aliyun_v4_request")
    );
    Ok(())
}

#[tokio::test]
async fn create_table_encodes_arn_and_nested_schema() -> Result<()> {
    let response = json_response(&format!(r#"{{"tableARN":"{TABLE_ARN}","versionToken":"v1"}}"#));
    let (addr, server) = start_server(response).await?;
    let client = test_client(addr)?;

    let schema_v2 = IcebergSchemaV2 {
        schema_type: "struct".to_string(),
        schema_id: Some(0),
        identifier_field_ids: Some(vec![10]),
        fields: vec![
            IcebergSchemaField::new(10, "order_id", IcebergFieldType::primitive("long")).required(true),
            IcebergSchemaField::new(
                20,
                "customer",
                IcebergFieldType::structure(vec![
                    IcebergSchemaField::new(21, "name", IcebergFieldType::primitive("string")),
                    IcebergSchemaField::new(22, "level", IcebergFieldType::primitive("int")),
                ]),
            ),
            IcebergSchemaField::new(
                30,
                "tags",
                IcebergFieldType::list(31, IcebergFieldType::primitive("string"), false),
            ),
            IcebergSchemaField::new(
                40,
                "attributes",
                IcebergFieldType::map(
                    41,
                    IcebergFieldType::primitive("string"),
                    42,
                    IcebergFieldType::primitive("string"),
                    false,
                ),
            ),
        ],
    };
    let params = CreateTableParams {
        name: "orders".to_string(),
        format: TableFormat::Iceberg,
        encryption_configuration: Some(EncryptionConfiguration {
            sse_algorithm: "AES256".to_string(),
            kms_key_arn: None,
        }),
        metadata: Some(TableMetadata {
            iceberg: Some(IcebergMetadata {
                schema_v2: Some(schema_v2),
                properties: Some(BTreeMap::from([("format-version".to_string(), "2".to_string())])),
                ..Default::default()
            }),
        }),
    };

    let result = client.create_table(TABLE_BUCKET_ARN, "prod", params).await?;
    assert_eq!(result.table_arn, TABLE_ARN);
    assert_eq!(result.version_token, "v1");

    let request = server.await??;
    assert_eq!(request.method, "PUT");
    assert_eq!(
        request.target,
        "/tables/acs%3Aosstables%3Acn-hangzhou%3A1234567890%3Abucket%2Fmy-table-bucket/prod"
    );
    assert_eq!(request.header("content-type"), Some("application/json"));
    assert!(request.header("content-md5").is_some());

    let expected = json!({
        "name": "orders",
        "format": "ICEBERG",
        "encryptionConfiguration": {"sseAlgorithm": "AES256"},
        "metadata": {"iceberg": {
            "schemaV2": {
                "type": "struct",
                "schema-id": 0,
                "identifier-field-ids": [10],
                "fields": [
                    {"id": 10, "name": "order_id", "type": "long", "required": true},
                    {"id": 20, "name": "customer", "required": false, "type": {
                        "type": "struct",
                        "fields": [
                            {"id": 21, "name": "name", "type": "string", "required": false},
                            {"id": 22, "name": "level", "type": "int", "required": false}
                        ]
                    }},
                    {"id": 30, "name": "tags", "required": false, "type": {
                        "type": "list",
                        "element-id": 31,
                        "element": "string",
                        "element-required": false
                    }},
                    {"id": 40, "name": "attributes", "required": false, "type": {
                        "type": "map",
                        "key-id": 41,
                        "key": "string",
                        "value-id": 42,
                        "value": "string",
                        "value-required": false
                    }}
                ]
            },
            "properties": {"format-version": "2"}
        }}
    });
    assert_eq!(request.json_body()?, expected);
    Ok(())
}

#[tokio::test]
async fn get_table_by_arn_and_list_query_casing() -> Result<()> {
    let get_body = format!(
        r#"{{
            "name":"orders",
            "namespace":["prod"],
            "tableARN":"{TABLE_ARN}",
            "format":"ICEBERG",
            "versionToken":"v1",
            "metadataLocation":"oss://data/metadata/0.json",
            "warehouseLocation":"oss://data/warehouse/",
            "type":"customer",
            "createdAt":"2026-01-01T00:00:00.000000Z",
            "createdBy":"1234567890",
            "modifiedAt":"2026-01-02T00:00:00.000000Z",
            "modifiedBy":"1234567890",
            "ownerAccountId":"1234567890",
            "tableBucketId":"tb-1",
            "namespaceId":"ns-1"
        }}"#
    );
    let (addr, server) = start_server(json_response(&get_body)).await?;
    let client = test_client(addr)?;

    let table = client.get_table(GetTableParams::by_arn(TABLE_ARN)).await?;
    assert_eq!(table.name, "orders");
    assert_eq!(table.format, TableFormat::Iceberg);
    assert_eq!(table.namespace, vec!["prod"]);
    assert_eq!(table.table_arn, TABLE_ARN);
    assert_eq!(table.table_type, "customer");
    assert_eq!(table.namespace_id.as_deref(), Some("ns-1"));

    let request = server.await??;
    assert_eq!(request.method, "GET");
    let (path, _) = request
        .target
        .split_once('?')
        .expect("get-table must carry a query");
    assert_eq!(path, "/get-table");
    let query = request.query();
    assert_eq!(query.get("tableArn").map(String::as_str), Some(TABLE_ARN));
    assert!(!query.contains_key("tableBucketARN"));
    assert!(!query.contains_key("namespace"));

    let list_body = format!(
        r#"{{
            "continuationToken":"next-token",
            "tables":[{{
                "name":"orders",
                "namespace":["prod"],
                "tableARN":"{TABLE_ARN}",
                "type":"customer",
                "createdAt":"2026-01-01T00:00:00.000000Z",
                "modifiedAt":"2026-01-02T00:00:00.000000Z"
            }}]
        }}"#
    );
    let (addr, server) = start_server(json_response(&list_body)).await?;
    let client = test_client(addr)?;
    let params = ListTablesParams::new()
        .namespace("prod")
        .prefix("ord")
        .max_tables(2)
        .continuation_token("token-1");
    let tables = client.list_tables(TABLE_BUCKET_ARN, Some(params)).await?;
    assert_eq!(tables.tables.len(), 1);
    assert_eq!(tables.continuation_token.as_deref(), Some("next-token"));

    let request = server.await??;
    assert_eq!(request.method, "GET");
    assert_eq!(
        request.target.split('?').next().unwrap(),
        "/tables/acs%3Aosstables%3Acn-hangzhou%3A1234567890%3Abucket%2Fmy-table-bucket"
    );
    let query = request.query();
    assert_eq!(query.get("namespace").map(String::as_str), Some("prod"));
    assert_eq!(query.get("prefix").map(String::as_str), Some("ord"));
    assert_eq!(query.get("maxTables").map(String::as_str), Some("2"));
    assert_eq!(query.get("continuationToken").map(String::as_str), Some("token-1"));
    Ok(())
}

#[tokio::test]
async fn table_configuration_wire_shapes() -> Result<()> {
    let (addr, server) = start_server(json_response(
        r#"{"encryptionConfiguration":{"sseAlgorithm":"AES256","kmsKeyArn":""}}"#,
    ))
    .await?;
    let client = test_client(addr)?;
    let encryption = client
        .get_table_encryption(TABLE_BUCKET_ARN, "prod", "orders")
        .await?;
    assert_eq!(encryption.encryption_configuration.sse_algorithm, "AES256");
    assert_eq!(encryption.encryption_configuration.kms_key_arn.as_deref(), Some(""));
    let request = server.await??;
    assert_eq!(
        request.target,
        "/tables/acs%3Aosstables%3Acn-hangzhou%3A1234567890%3Abucket%2Fmy-table-bucket/prod/orders/encryption"
    );

    let (addr, server) = start_server(json_response(r#"{"status":"notConfigured"}"#)).await?;
    let client = test_client(addr)?;
    let logging = client
        .get_table_logging(TABLE_BUCKET_ARN, "prod", "orders")
        .await?;
    assert_eq!(logging.status, TableLoggingStatus::NotConfigured);
    let request = server.await??;
    assert_eq!(
        request.target,
        "/tables/acs%3Aosstables%3Acn-hangzhou%3A1234567890%3Abucket%2Fmy-table-bucket/prod/orders/logging"
    );

    let (addr, server) = start_server(json_response("")).await?;
    let client = test_client(addr)?;
    client
        .put_table_logging(TABLE_BUCKET_ARN, "prod", "orders", PutTableLoggingParams::disabled())
        .await?;
    let request = server.await??;
    assert_eq!(request.method, "PUT");
    assert_eq!(
        request.target,
        "/tables/acs%3Aosstables%3Acn-hangzhou%3A1234567890%3Abucket%2Fmy-table-bucket/prod/orders/logging"
    );
    assert_eq!(request.json_body()?, json!({"status": "disabled"}));

    let policy = r#"{"Version":"1","Statement":[]}"#;
    let (addr, server) = start_server(json_response("")).await?;
    let client = test_client(addr)?;
    client
        .put_table_policy(TABLE_BUCKET_ARN, "prod", "orders", policy)
        .await?;
    let request = server.await??;
    assert_eq!(
        request.target,
        "/tables/acs%3Aosstables%3Acn-hangzhou%3A1234567890%3Abucket%2Fmy-table-bucket/prod/orders/policy"
    );
    assert_eq!(request.json_body()?, json!({"resourcePolicy": policy}));

    let (addr, server) =
        start_server(json_response(r#"{"resourcePolicy":"{\"Version\":\"1\",\"Statement\":[]}"}"#)).await?;
    let client = test_client(addr)?;
    let policy = client
        .get_table_policy(TABLE_BUCKET_ARN, "prod", "orders")
        .await?;
    assert_eq!(policy.resource_policy, r#"{"Version":"1","Statement":[]}"#);
    let _ = server.await??;

    let (addr, server) = start_server(empty_response()).await?;
    let client = test_client(addr)?;
    client
        .delete_table_policy(TABLE_BUCKET_ARN, "prod", "orders")
        .await?;
    let request = server.await??;
    assert_eq!(request.method, "DELETE");
    assert_eq!(
        request.target,
        "/tables/acs%3Aosstables%3Acn-hangzhou%3A1234567890%3Abucket%2Fmy-table-bucket/prod/orders/policy"
    );

    let (addr, server) = start_server(empty_response()).await?;
    let client = test_client(addr)?;
    client
        .delete_table(TABLE_BUCKET_ARN, "prod", "orders", Some("v1"))
        .await?;
    let request = server.await??;
    assert_eq!(request.method, "DELETE");
    assert_eq!(
        request.target.split('?').next().unwrap(),
        "/tables/acs%3Aosstables%3Acn-hangzhou%3A1234567890%3Abucket%2Fmy-table-bucket/prod/orders"
    );
    assert_eq!(request.query().get("versionToken").map(String::as_str), Some("v1"));

    let (addr, server) = start_server(empty_response()).await?;
    let client = test_client(addr)?;
    client
        .rename_table(
            TABLE_BUCKET_ARN,
            "prod",
            "orders",
            RenameTableParams::new()
                .new_namespace_name("archive")
                .new_name("orders_v2")
                .version_token("v1"),
        )
        .await?;
    let request = server.await??;
    assert_eq!(request.method, "PUT");
    assert_eq!(
        request.target,
        "/tables/acs%3Aosstables%3Acn-hangzhou%3A1234567890%3Abucket%2Fmy-table-bucket/prod/orders/rename"
    );
    assert_eq!(
        request.json_body()?,
        json!({
            "newNamespaceName": "archive",
            "newName": "orders_v2",
            "versionToken": "v1"
        })
    );
    Ok(())
}

#[tokio::test]
async fn iceberg_maintenance_wire_shapes() -> Result<()> {
    let job_status_body = format!(
        r#"{{
            "tableARN":"{TABLE_ARN}",
            "status":{{
                "icebergCompaction":{{
                    "status":"Successful",
                    "failureMessage":"",
                    "lastRunTimestamp":"2026-01-15T10:30:00.000000Z"
                }},
                "icebergSnapshotManagement":{{
                    "status":"Not_Yet_Run",
                    "failureMessage":"",
                    "lastRunTimestamp":""
                }},
                "icebergUnreferencedFileRemoval":{{
                    "status":"Disabled",
                    "failureMessage":"",
                    "lastRunTimestamp":""
                }}
            }}
        }}"#
    );
    let (addr, server) = start_server(json_response(&job_status_body)).await?;
    let client = test_client(addr)?;
    let status = client
        .get_table_maintenance_job_status(TABLE_BUCKET_ARN, "prod", "orders", Some(TABLE_ARN))
        .await?;
    assert_eq!(status.table_arn, TABLE_ARN);
    assert_eq!(
        status.status.iceberg_snapshot_management.as_ref().unwrap().status,
        MaintenanceJobRunStatus::NotYetRun
    );
    assert_eq!(
        status
            .status
            .iceberg_unreferenced_file_removal
            .as_ref()
            .unwrap()
            .status,
        MaintenanceJobRunStatus::Disabled
    );
    let request = server.await??;
    assert_eq!(request.header("x-oss-table-arn"), Some(TABLE_ARN));
    assert_eq!(
        request.target,
        "/tables/acs%3Aosstables%3Acn-hangzhou%3A1234567890%3Abucket%2Fmy-table-bucket/prod/orders/maintenance-job-status"
    );

    let (addr, server) = start_server(empty_response()).await?;
    let client = test_client(addr)?;
    client
        .put_table_maintenance_configuration(
            TABLE_BUCKET_ARN,
            "prod",
            "orders",
            TableMaintenanceType::IcebergSnapshotManagement,
            TableMaintenanceValue {
                status: MaintenanceConfigurationStatus::Enabled,
                settings: Some(TableMaintenanceSettings {
                    iceberg_compaction: None,
                    iceberg_snapshot_management: Some(IcebergSnapshotManagementSettings {
                        min_snapshots_to_keep: Some(3),
                        max_snapshot_age_hours: Some(72),
                    }),
                }),
            },
        )
        .await?;
    let request = server.await??;
    assert_eq!(request.method, "PUT");
    assert_eq!(
        request.target,
        "/tables/acs%3Aosstables%3Acn-hangzhou%3A1234567890%3Abucket%2Fmy-table-bucket/prod/orders/maintenance/icebergSnapshotManagement"
    );
    assert_eq!(
        request.json_body()?,
        json!({
            "value": {
                "status": "enabled",
                "settings": {
                    "icebergSnapshotManagement": {
                        "minSnapshotsToKeep": 3,
                        "maxSnapshotAgeHours": 72
                    }
                }
            }
        })
    );

    let config_body = format!(
        r#"{{
            "tableARN":"{TABLE_ARN}",
            "configuration":{{
                "icebergCompaction":{{
                    "status":"enabled",
                    "settings":{{"icebergCompaction":{{"targetFileSizeMB":512,"strategy":"auto"}}}}
                }},
                "icebergSnapshotManagement":{{
                    "status":"enabled",
                    "settings":{{"icebergSnapshotManagement":{{"minSnapshotsToKeep":1,"maxSnapshotAgeHours":120}}}}
                }}
            }}
        }}"#
    );
    let (addr, server) = start_server(json_response(&config_body)).await?;
    let client = test_client(addr)?;
    let config = client
        .get_table_maintenance_configuration(TABLE_BUCKET_ARN, "prod", "orders", None)
        .await?;
    let parsed: &GetTableMaintenanceConfigurationResult = &config;
    assert_eq!(parsed.table_arn, TABLE_ARN);
    let compaction = parsed
        .configuration
        .iceberg_compaction
        .as_ref()
        .unwrap()
        .settings
        .as_ref()
        .unwrap()
        .iceberg_compaction
        .as_ref()
        .unwrap();
    assert_eq!(compaction.target_file_size_mb, Some(512));
    assert_eq!(compaction.strategy, Some(IcebergCompactionStrategy::Auto));
    let _ = server.await??;

    let metadata_body = r#"{
        "metadataLocation":"oss://data/metadata/1.json",
        "versionToken":"v2",
        "warehouseLocation":"oss://data/warehouse/"
    }"#;
    let (addr, server) = start_server(json_response(metadata_body)).await?;
    let client = test_client(addr)?;
    let metadata = client
        .get_table_metadata_location(TABLE_BUCKET_ARN, "prod", "orders")
        .await?;
    assert_eq!(metadata.metadata_location, "oss://data/metadata/1.json");
    assert_eq!(metadata.version_token, "v2");
    let request = server.await??;
    assert_eq!(
        request.target,
        "/tables/acs%3Aosstables%3Acn-hangzhou%3A1234567890%3Abucket%2Fmy-table-bucket/prod/orders/metadata-location"
    );

    let updated_body = format!(
        r#"{{
            "metadataLocation":"oss://data/metadata/2.json",
            "name":"orders",
            "namespace":["prod"],
            "tableARN":"{TABLE_ARN}",
            "versionToken":"v3"
        }}"#
    );
    let (addr, server) = start_server(json_response(&updated_body)).await?;
    let client = test_client(addr)?;
    let updated = client
        .update_table_metadata_location(
            TABLE_BUCKET_ARN,
            "prod",
            "orders",
            UpdateTableMetadataLocationParams {
                version_token: "v2".to_string(),
                metadata_location: "oss://data/metadata/2.json".to_string(),
            },
        )
        .await?;
    assert_eq!(updated.version_token, "v3");
    let request = server.await??;
    assert_eq!(request.method, "PUT");
    assert_eq!(
        request.json_body()?,
        json!({
            "versionToken": "v2",
            "metadataLocation": "oss://data/metadata/2.json"
        })
    );
    Ok(())
}

#[tokio::test]
async fn lance_status_list_and_delete_preserve_task_state() -> Result<()> {
    let list_body = r#"{
        "tasks":[{
            "task_id":"task-1",
            "task_type":"lance_compact",
            "params":{
                "target_rows_per_fragment":1048576,
                "materialize_deletions":true,
                "materialize_deletions_threshold":0.1,
                "max_rows_per_group":1024,
                "max_bytes_per_file":0,
                "compaction_mode":"reencode",
                "future_param":7
            },
            "status":"paused",
            "created_at":"2026-09-18T04:00:00.000000+00:00",
            "started_at":"",
            "completed_at":"",
            "result":{},
            "error":null
        }],
        "next_marker":"marker-2",
        "is_truncated":true
    }"#;
    let (addr, server) = start_server(json_response_with_table_id(list_body, "table-uid-1")).await?;
    let client = test_client(addr)?;
    let params = ListLanceTasksParams::new(LanceTaskType::Compact)
        .max_results(2)
        .marker("marker-1")
        .delimiter("__");
    let listed = client
        .list_lance_tasks(TABLE_BUCKET_ARN, "prod$documents", params)
        .await?;
    assert_eq!(listed.table_id.as_deref(), Some("table-uid-1"));
    assert_eq!(listed.next_marker, "marker-2");
    assert!(listed.is_truncated);
    assert_eq!(listed.tasks.len(), 1);
    let task = &listed.tasks[0];
    assert_eq!(task.status, LanceTaskStatus::Other("paused".to_string()));
    assert_eq!(task.params.extra.get("future_param"), Some(&json!(7)));
    assert_eq!(task.params.compaction_mode, Some(LanceCompactionMode::Reencode));

    let request = server.await??;
    assert_eq!(request.method, "GET");
    assert_eq!(
        request.target.split('?').next().unwrap(),
        "/lance/oss/v1/table/prod%24documents/tasks"
    );
    let query = request.query();
    assert_eq!(query.get("task_type").map(String::as_str), Some("lance_compact"));
    assert_eq!(query.get("max_results").map(String::as_str), Some("2"));
    assert_eq!(query.get("marker").map(String::as_str), Some("marker-1"));
    assert_eq!(query.get("delimiter").map(String::as_str), Some("__"));

    let failed_body = r#"{
        "task_info":{
            "task_id":"task-2",
            "task_type":"lance_vector_index",
            "params":{"column":"embedding"},
            "status":"failed",
            "created_at":"2026-09-18T04:00:00.000000+00:00",
            "started_at":"2026-09-18T04:00:01.000000+00:00",
            "completed_at":"2026-09-18T04:00:02.000000+00:00",
            "result":{},
            "error":{"error":"InternalError","code":18,"detail":"boom","instance":"req-1"}
        }
    }"#;
    let (addr, server) = start_server(json_response_with_table_id(failed_body, "table-uid-2")).await?;
    let client = test_client(addr)?;
    let failed = client
        .get_lance_task_status(TABLE_BUCKET_ARN, "prod$documents", "task-2", None)
        .await?;
    assert_eq!(failed.table_id.as_deref(), Some("table-uid-2"));
    assert_eq!(failed.task_info.status, LanceTaskStatus::Failed);
    assert_eq!(failed.task_info.error.as_ref().unwrap()["error"], json!("InternalError"));
    let request = server.await??;
    assert_eq!(request.target, "/lance/oss/v1/table/prod%24documents/tasks/task-2");

    let (addr, server) = start_server(empty_response_with_table_id("table-uid-3")).await?;
    let client = test_client(addr)?;
    let deleted: DeleteLanceTaskResult = client
        .delete_lance_task(TABLE_BUCKET_ARN, "prod$documents", "task-2", None)
        .await?;
    assert_eq!(deleted.table_id.as_deref(), Some("table-uid-3"));
    let request = server.await??;
    assert_eq!(request.method, "DELETE");
    assert_eq!(request.target, "/lance/oss/v1/table/prod%24documents/tasks/task-2");
    Ok(())
}

#[tokio::test]
async fn lance_submission_bodies_and_lance_error_shape() -> Result<()> {
    let submitted = r#"{"task_id":"task-9","status":"submitted"}"#;

    let (addr, server) = start_server(json_response_with_table_id(submitted, "table-uid")).await?;
    let client = test_client(addr)?;
    let result = client
        .submit_lance_table_compact_task(TABLE_BUCKET_ARN, "prod$documents", None, Some("__"))
        .await?;
    assert_eq!(result.task_id, "task-9");
    let request = server.await??;
    assert_eq!(request.method, "POST");
    assert_eq!(
        request.target.split('?').next().unwrap(),
        "/lance/oss/v1/table/prod%24documents/compact"
    );
    assert_eq!(request.query().get("delimiter").map(String::as_str), Some("__"));
    assert_eq!(request.json_body()?, json!({}));

    let (addr, server) = start_server(json_response_with_table_id(submitted, "table-uid")).await?;
    let client = test_client(addr)?;
    client
        .submit_lance_table_scalar_index_task(
            TABLE_BUCKET_ARN,
            "prod$documents",
            LanceScalarIndexTaskParams::new("document_id", LanceScalarIndexType::BTree)
                .name("document_id_idx")
                .replace(false)
                .fragment_ids(vec![1, 2]),
            None,
        )
        .await?;
    let request = server.await??;
    assert_eq!(request.target, "/lance/oss/v1/table/prod%24documents/create_scalar_index");
    assert_eq!(
        request.json_body()?,
        json!({
            "column": "document_id",
            "index_type": "BTREE",
            "name": "document_id_idx",
            "replace": false,
            "fragment_ids": [1, 2]
        })
    );

    let (addr, server) = start_server(json_response_with_table_id(submitted, "table-uid")).await?;
    let client = test_client(addr)?;
    client
        .submit_lance_table_vector_index_task(
            TABLE_BUCKET_ARN,
            "prod$documents",
            LanceVectorIndexTaskParams::new("embedding")
                .index_type(LanceVectorIndexType::IvfPq)
                .metric(LanceVectorMetric::Cosine)
                .replace(true)
                .sample_rate(256),
            None,
        )
        .await?;
    let request = server.await??;
    assert_eq!(request.target, "/lance/oss/v1/table/prod%24documents/create_vector_index");
    assert_eq!(
        request.json_body()?,
        json!({
            "column": "embedding",
            "index_type": "IVF_PQ",
            "metric": "cosine",
            "replace": true,
            "sample_rate": 256
        })
    );

    let (addr, server) = start_server(json_response_with_table_id(submitted, "table-uid")).await?;
    let client = test_client(addr)?;
    client
        .submit_lance_table_optimize_indices_task(TABLE_BUCKET_ARN, "prod$documents", None, None)
        .await?;
    let request = server.await??;
    assert_eq!(request.target, "/lance/oss/v1/table/prod%24documents/optimize_indices");
    assert_eq!(request.json_body()?, json!({}));

    let (addr, server) = start_server(json_response_with_table_id(submitted, "table-uid")).await?;
    let client = test_client(addr)?;
    client
        .submit_lance_table_cleanup_task(
            TABLE_BUCKET_ARN,
            "prod$documents",
            LanceCleanupTaskParams::new().retain_versions(2),
            None,
        )
        .await?;
    let request = server.await??;
    assert_eq!(request.target, "/lance/oss/v1/table/prod%24documents/cleanup");
    assert_eq!(request.json_body()?, json!({"retain_versions": 2}));

    let error_body = r#"{"error":"TaskNotFound","code":10000,"detail":"missing","instance":"req-9"}"#;
    let error_response = format!(
        "HTTP/1.1 404 Not Found\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{error_body}",
        error_body.len()
    );
    let (addr, server) = start_server(error_response).await?;
    let client = test_client(addr)?;
    let error = client
        .delete_lance_task(TABLE_BUCKET_ARN, "prod$documents", "task-x", None)
        .await
        .unwrap_err();
    let message = match error {
        Error::ApiError { status_code, message } => {
            assert_eq!(status_code, StatusCode::NOT_FOUND);
            message.expect("Lance error body must be decoded")
        },
        other => bail!("expected a 404 API error, got {other:?}"),
    };
    assert_eq!(message.code, "TaskNotFound");
    assert_eq!(message.message, "missing");
    assert_eq!(message.ec, "10000");
    assert_eq!(message.request_id, "req-9");
    let _ = server.await??;
    Ok(())
}
