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
    LanceCompactTaskParams,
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

fn lance_client(addr: SocketAddr) -> Result<Client> {
    Ok(Client::builder()
        .endpoint(format!("http://{addr}"))
        .region("cn-hangzhou")
        .access_key_id("test-ak")
        .access_key_secret("test-sk")
        .url_style(UrlStyle::CName)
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

    // Nested Iceberg schemas round-trip cleanly and reject positional arrays, duplicate keys,
    // and non-object/array values in IcebergFieldType while preserving forward-compatible objects.
    let decoded: ossify::ops::tables::table::IcebergSchemaV2 =
        serde_json::from_value(expected["metadata"]["iceberg"]["schemaV2"].clone())?;
    assert_eq!(decoded.fields.len(), 4);
    for invalid_nested in [
        r#"{"type":"struct","fields":[[1,"id","long",true]]}"#,
        r#"{"type":"list","element-id":1,"element-id":999,"element":"long"}"#,
        r#"{"type":"struct","fields":[{"id":1,"id":2,"name":"customer","type":"long"}]}"#,
        r#"{"type":"list","element-id":1,"element":["struct",[]]}"#,
        r#"{"type":"map","key-id":1,"key":["long"],"value-id":2,"value":"string"}"#,
        r#"{"type":"map","key-id":1,"key":"string","value-id":2,"value":["string"]}"#,
        r#"{"type":"list","element-id":{"$serde_json::private::Number":"7"},"element":"long"}"#,
        r#"{"element-id":{"$serde_json::private::Number":"7"},"type":"list","element":"long"}"#,
        r#"{"type":"list","element-id":{"$serde_json::private::Number":" 7"},"element":"long"}"#,
        r#"{"element-id":{"$serde_json::private::Number":" 7"},"type":"list","element":"long"}"#,
        r#"{"element-id":{"$serde_json::private::Number":"7 "},"type":"list","element":"long"}"#,
    ] {
        assert!(
            serde_json::from_str::<ossify::ops::tables::table::IcebergNestedType>(invalid_nested).is_err(),
            "IcebergNestedType should reject {invalid_nested}"
        );
        assert!(
            serde_json::from_str::<IcebergFieldType>(invalid_nested).is_err(),
            "IcebergFieldType should reject {invalid_nested}"
        );
    }
    // Member order independence for unknown/unrelated fields on struct, list, and map nested types.
    for (first, second) in [
        (
            r#"{"type":"struct","fields":[],"element-id":null}"#,
            r#"{"element-id":null,"type":"struct","fields":[]}"#,
        ),
        (
            r#"{"type":"list","element-id":1,"element":"long","fields":null}"#,
            r#"{"fields":null,"type":"list","element-id":1,"element":"long"}"#,
        ),
        (
            r#"{"type":"map","key-id":1,"key":"string","value-id":2,"value":"long","element-id":null}"#,
            r#"{"element-id":null,"type":"map","key-id":1,"key":"string","value-id":2,"value":"long"}"#,
        ),
    ] {
        let a: ossify::ops::tables::table::IcebergNestedType = serde_json::from_str(first)?;
        let b: ossify::ops::tables::table::IcebergNestedType = serde_json::from_str(second)?;
        assert_eq!(a, b);
        let fa: IcebergFieldType = serde_json::from_str(first)?;
        let fb: IcebergFieldType = serde_json::from_str(second)?;
        assert_eq!(fa, fb);
    }
    // Unrelated out-of-range float fields, duplicate unknown child keys, and negative-zero IDs
    // must behave identically regardless of JSON member ordering.
    for (first, second) in [
        (
            r#"{"type":"struct","fields":[],"element-id":1e400}"#,
            r#"{"element-id":1e400,"type":"struct","fields":[]}"#,
        ),
        (
            r#"{"type":"struct","fields":[{"id":1,"name":"x","type":"long","extra":1,"extra":2}]}"#,
            r#"{"fields":[{"id":1,"name":"x","type":"long","extra":1,"extra":2}],"type":"struct"}"#,
        ),
        (
            r#"{"type":"struct","fields":[{"id":1,"name":"x","type":"long","extra":1e400}]}"#,
            r#"{"fields":[{"id":1,"name":"x","type":"long","extra":1e400}],"type":"struct"}"#,
        ),
        (
            r#"{"type":"list","element-id":-0,"element":"long"}"#,
            r#"{"element-id":-0,"type":"list","element":"long"}"#,
        ),
        (
            r#"{"type":"map","key-id":-0,"key":"string","value-id":2,"value":"long"}"#,
            r#"{"key-id":-0,"type":"map","key":"string","value-id":2,"value":"long"}"#,
        ),
    ] {
        assert_eq!(
            serde_json::from_str::<ossify::ops::tables::table::IcebergNestedType>(first).is_ok(),
            serde_json::from_str::<ossify::ops::tables::table::IcebergNestedType>(second).is_ok(),
            "IcebergNestedType order mismatch: {first} vs {second}"
        );
        assert_eq!(
            serde_json::from_str::<IcebergFieldType>(first).is_ok(),
            serde_json::from_str::<IcebergFieldType>(second).is_ok(),
            "IcebergFieldType order mismatch: {first} vs {second}"
        );
    }
    assert!(
        serde_json::from_str::<ossify::ops::tables::table::IcebergNestedType>(
            r#"{"type":"struct","fields":[{"id":1,"name":"x","type":"long","extra":1,"extra":2}]}"#,
        )
        .is_err()
    );
    for invalid_field_type in [
        r#"["list",1,"long",false]"#,
        r#"123"#,
        r#"true"#,
        r#"null"#,
        r#"{"foo":"bar"}"#,
        r#"{"type":"list","type":"custom","element-id":1,"element":"long"}"#,
    ] {
        assert!(
            serde_json::from_str::<IcebergFieldType>(invalid_field_type).is_err(),
            "IcebergFieldType should reject {invalid_field_type}"
        );
    }
    // Opaque forward-compatible objects preserve literal `$serde_json::private::Number` keys verbatim
    // for integer-shaped and padded strings (and for all shapes when arbitrary_precision is disabled).
    for (opaque, expected_val) in [
        (
            r#"{"type":"variant","metadata":{"$serde_json::private::Number":"7"}}"#,
            serde_json::json!({"type":"variant","metadata":{"$serde_json::private::Number":"7"}}),
        ),
        (
            r#"{"type":"variant","metadata":{"$serde_json::private::Number":" 7"}}"#,
            serde_json::json!({"type":"variant","metadata":{"$serde_json::private::Number":" 7"}}),
        ),
        (
            r#"{"metadata":{"$serde_json::private::Number":" 7"},"type":"variant"}"#,
            serde_json::json!({"type":"variant","metadata":{"$serde_json::private::Number":" 7"}}),
        ),
    ] {
        let parsed: IcebergFieldType = serde_json::from_str(opaque)?;
        assert_eq!(serde_json::to_value(&parsed)?, expected_val);
        let rt_owned: IcebergFieldType = serde_json::from_value(expected_val.clone())?;
        assert_eq!(serde_json::to_value(&rt_owned)?, expected_val);
        let rt_ref = <IcebergFieldType as serde::Deserialize>::deserialize(&expected_val)?;
        assert_eq!(serde_json::to_value(&rt_ref)?, expected_val);
    }
    {
        let dec_sentinel = r#"{"type":"variant","metadata":{"$serde_json::private::Number":"1.5"}}"#;
        let expected_val =
            serde_json::json!({"type":"variant","metadata":{"$serde_json::private::Number":"1.5"}});
        let parsed: IcebergFieldType = serde_json::from_str(dec_sentinel)?;
        assert_eq!(serde_json::to_value(&parsed)?, expected_val);
        let rt_owned: IcebergFieldType = serde_json::from_value(expected_val.clone())?;
        assert_eq!(serde_json::to_value(&rt_owned)?, expected_val);
        let rt_ref = <IcebergFieldType as serde::Deserialize>::deserialize(&expected_val)?;
        assert_eq!(serde_json::to_value(&rt_ref)?, expected_val);
    }
    // Embedded inside a Serde untagged wrapper:
    // - through JsonResponseProcessor, genuine decimals stay numeric and literal sentinel objects
    //   (escaped or unescaped) stay objects under both default serde_json and arbitrary_precision;
    // - standalone serde_json::from_str preserves decimals under default serde_json and fails closed
    //   on ambiguous buffered floats under arbitrary_precision;
    // - nested standalone deserialize_with inside JsonResponseProcessor never silently converts a
    //   decimal into a sentinel object.
    #[derive(serde::Deserialize)]
    #[serde(untagged)]
    enum Wrapper {
        Field(IcebergFieldType),
        #[allow(dead_code)]
        Flag(bool),
    }
    #[derive(serde::Deserialize)]
    struct WrapperEnv {
        result: Wrapper,
    }
    let wrapped_resp: reqwest::Response = http::Response::builder()
        .status(http::StatusCode::OK)
        .header(http::header::CONTENT_TYPE, "application/json")
        .body(r#"{"result":{"type":"variant","metadata":1.5}}"#)
        .unwrap()
        .into();
    use ossify::response::ResponseProcessor;
    let wrapped_env =
        ossify::response::JsonResponseProcessor::<WrapperEnv>::from_response(wrapped_resp).await?;
    let Wrapper::Field(wrapped_proc) = wrapped_env.result else {
        panic!("expected IcebergFieldType variant");
    };
    assert_eq!(
        serde_json::to_value(&wrapped_proc)?,
        serde_json::json!({"type":"variant","metadata":1.5})
    );
    for lit_env_json in [
        r#"{"result":{"type":"variant","metadata":{"$serde_json::private::Number":"1.5"}}}"#,
        r#"{"result":{"type":"variant","metadata":{"$serde_json::private::Number":"1\u002e5"}}}"#,
        r#"{"result":{"type":"variant","metadata":{"\u0024serde_json::private::Number":"1\u002e5"}}}"#,
    ] {
        let lit_resp: reqwest::Response = http::Response::builder()
            .status(http::StatusCode::OK)
            .header(http::header::CONTENT_TYPE, "application/json")
            .body(lit_env_json)
            .unwrap()
            .into();
        let lit_env =
            ossify::response::JsonResponseProcessor::<WrapperEnv>::from_response(lit_resp).await?;
        let Wrapper::Field(lit_proc) = lit_env.result else {
            panic!("expected IcebergFieldType variant");
        };
        assert_eq!(
            serde_json::to_value(&lit_proc)?,
            serde_json::json!({"type":"variant","metadata":{"$serde_json::private::Number":"1.5"}})
        );
    }
    let arbitrary_precision = serde_json::from_str::<serde_json::Number>("1e400").is_ok();
    let standalone_wrapped = serde_json::from_str::<Wrapper>(r#"{"type":"variant","metadata":1.5}"#);
    if arbitrary_precision {
        assert!(standalone_wrapped.is_err());
    } else {
        let Wrapper::Field(wrapped) = standalone_wrapped? else {
            panic!("expected IcebergFieldType variant");
        };
        assert_eq!(
            serde_json::to_value(&wrapped)?,
            serde_json::json!({"type":"variant","metadata":1.5})
        );
    }
    // Nested standalone deserialize_with synchronously inside JsonResponseProcessor must obey
    // the exact same contract as top-level standalone deserialization (never silently turning
    // numeric 1.5 into an object).
    fn deserialize_embedded_wrapper<'de, D>(deserializer: D) -> Result<Wrapper, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        let raw = <String as serde::Deserialize>::deserialize(deserializer)?;
        serde_json::from_str::<Wrapper>(&raw).map_err(serde::de::Error::custom)
    }
    #[derive(serde::Deserialize)]
    struct NestedPayloadEnv {
        #[serde(deserialize_with = "deserialize_embedded_wrapper")]
        payload: Wrapper,
    }
    let nested_resp: reqwest::Response = http::Response::builder()
        .status(http::StatusCode::OK)
        .header(http::header::CONTENT_TYPE, "application/json")
        .body(r#"{"payload":"{\"type\":\"variant\",\"metadata\":1.5}"}"#)
        .unwrap()
        .into();
    let nested_res =
        ossify::response::JsonResponseProcessor::<NestedPayloadEnv>::from_response(nested_resp).await;
    if arbitrary_precision {
        assert!(nested_res.is_err());
    } else {
        let Wrapper::Field(nested_field) = nested_res?.payload else {
            panic!("expected IcebergFieldType variant");
        };
        assert_eq!(
            serde_json::to_value(&nested_field)?,
            serde_json::json!({"type":"variant","metadata":1.5})
        );
    }
    // Literal "0" is always preserved in standalone untagged; literal "-0" is preserved whenever
    // the linked serde_json version delivers genuine `-0` as an integer rather than a buffered map.
    let Wrapper::Field(lit_zero) = serde_json::from_str(
        r#"{"type":"variant","metadata":{"$serde_json::private::Number":"0"}}"#,
    )? else {
        panic!("expected IcebergFieldType variant");
    };
    assert_eq!(
        serde_json::to_value(&lit_zero)?,
        serde_json::json!({"type":"variant","metadata":{"$serde_json::private::Number":"0"}})
    );
    let buffers_neg_zero = {
        struct NegZeroProbe;
        impl<'de> serde::de::Visitor<'de> for NegZeroProbe {
            type Value = bool;
            fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str("a JSON number")
            }
            fn visit_i64<E: serde::de::Error>(self, _: i64) -> Result<bool, E> {
                Ok(false)
            }
            fn visit_u64<E: serde::de::Error>(self, _: u64) -> Result<bool, E> {
                Ok(false)
            }
            fn visit_f64<E: serde::de::Error>(self, _: f64) -> Result<bool, E> {
                Ok(false)
            }
            fn visit_map<A: serde::de::MapAccess<'de>>(self, mut map: A) -> Result<bool, A::Error> {
                while map
                    .next_entry::<serde::de::IgnoredAny, serde::de::IgnoredAny>()?
                    .is_some()
                {}
                Ok(true)
            }
        }
        let mut de = serde_json::Deserializer::from_str("-0");
        serde::Deserializer::deserialize_any(&mut de, NegZeroProbe).unwrap_or(false)
    };
    let lit_neg_zero = serde_json::from_str::<Wrapper>(
        r#"{"type":"variant","metadata":{"$serde_json::private::Number":"-0"}}"#,
    );
    let real_neg_zero = serde_json::from_str::<Wrapper>(r#"{"type":"variant","metadata":-0}"#);
    if arbitrary_precision && buffers_neg_zero {
        assert!(lit_neg_zero.is_err());
        assert!(real_neg_zero.is_err());
    } else {
        let Wrapper::Field(lit_neg) = lit_neg_zero? else {
            panic!("expected IcebergFieldType variant");
        };
        assert_eq!(
            serde_json::to_value(&lit_neg)?,
            serde_json::json!({"type":"variant","metadata":{"$serde_json::private::Number":"-0"}})
        );
        let Wrapper::Field(real_neg) = real_neg_zero? else {
            panic!("expected IcebergFieldType variant");
        };
        assert!(serde_json::to_value(&real_neg)?["metadata"].is_number());
    }
    // Nested opaque IcebergFieldType::Other inside list / struct / map must preserve exact
    // numeric representation (including `-0` sign bit on serde_json versions that preserve `-0`,
    // matching top-level IcebergFieldType).
    use ossify::ops::tables::table::IcebergNestedType;
    let top_neg_zero: IcebergFieldType =
        serde_json::from_str(r#"{"type":"variant","metadata":-0}"#)?;
    let nested_list_neg_zero: IcebergFieldType = serde_json::from_str(
        r#"{"type":"list","element-id":1,"element":{"type":"variant","metadata":-0}}"#,
    )?;
    let nested_struct_neg_zero: IcebergFieldType = serde_json::from_str(
        r#"{"type":"struct","fields":[{"id":1,"name":"v","type":{"type":"variant","metadata":-0}}]}"#,
    )?;
    let nested_map_neg_zero: IcebergFieldType = serde_json::from_str(
        r#"{"type":"map","key-id":1,"key":{"type":"variant","metadata":-0},"value-id":2,"value":{"type":"variant","metadata":-0}}"#,
    )?;
    let top_neg_str = serde_json::to_string(&top_neg_zero)?;
    assert_eq!(
        serde_json::to_string(&match nested_list_neg_zero {
            IcebergFieldType::Nested(IcebergNestedType::List { element, .. }) => *element,
            other => panic!("expected list, got {other:?}"),
        })?,
        top_neg_str
    );
    assert_eq!(
        serde_json::to_string(&match nested_struct_neg_zero {
            IcebergFieldType::Nested(IcebergNestedType::Struct { mut fields }) => fields.remove(0).field_type,
            other => panic!("expected struct, got {other:?}"),
        })?,
        top_neg_str
    );
    let (map_k, map_v) = match nested_map_neg_zero {
        IcebergFieldType::Nested(IcebergNestedType::Map { key, value, .. }) => (*key, *value),
        other => panic!("expected map, got {other:?}"),
    };
    assert_eq!(serde_json::to_string(&map_k)?, top_neg_str);
    assert_eq!(serde_json::to_string(&map_v)?, top_neg_str);
    let unknown_nested: IcebergFieldType = serde_json::from_str(r#"{"type":"variant","version":3}"#)?;
    assert!(matches!(unknown_nested, IcebergFieldType::Other(_)));

    // Enclosing Iceberg schema containers and CreateTableParams/EncryptionConfiguration reject positional arrays.
    assert!(
        serde_json::from_str::<CreateTableParams>(
            r#"{"name":"orders","format":"ICEBERG","encryptionConfiguration":["AES256",null]}"#,
        )
        .is_err()
    );
    let enc_lower: ossify::ops::tables::EncryptionConfiguration =
        serde_json::from_str(r#"{"sseAlgorithm":"KMS","kmsKeyArn":"arn:k1"}"#)?;
    let enc_upper: ossify::ops::tables::EncryptionConfiguration =
        serde_json::from_str(r#"{"sseAlgorithm":"KMS","kmsKeyARN":"arn:k1"}"#)?;
    assert_eq!(enc_lower, enc_upper);
    assert_eq!(enc_lower.kms_key_arn.as_deref(), Some("arn:k1"));
    assert!(
        serde_json::from_str::<ossify::ops::tables::table::IcebergSchema>(
            r#"[[{"id":1,"name":"id","type":"long"}]]"#,
        )
        .is_err()
    );
    assert!(
        serde_json::from_str::<ossify::ops::tables::table::IcebergSchemaV2>(
            r#"["struct",1,null,[{"id":1,"name":"id","type":"long"}]]"#,
        )
        .is_err()
    );
    assert!(
        serde_json::from_str::<ossify::ops::tables::table::IcebergSchema>(
            r#"{"fields":[{"id":1,"name":"id","type":"long"}]}"#,
        )
        .is_ok()
    );
    assert!(
        serde_json::from_str::<ossify::ops::tables::table::IcebergSchemaV2>(
            r#"{"type":"struct","schema-id":1,"fields":[{"id":1,"name":"id","type":"long"}]}"#,
        )
        .is_ok()
    );
    // IcebergSchemaV2 rejects non-struct root types, keeps omitted-type default,
    // and matches IcebergNestedType on `-0` field IDs.
    assert!(
        serde_json::from_str::<ossify::ops::tables::table::IcebergSchemaV2>(
            r#"{"type":"list","element-id":12,"element":"long","element-required":true}"#,
        )
        .is_err()
    );
    let default_type_v2: ossify::ops::tables::table::IcebergSchemaV2 =
        serde_json::from_str(r#"{"fields":[{"id":1,"name":"id","type":"long"}]}"#)?;
    assert_eq!(default_type_v2.schema_type, "struct");
    let neg_zero_struct = r#"{"type":"struct","fields":[{"id":-0,"name":"x","type":"long"}]}"#;
    assert_eq!(
        serde_json::from_str::<ossify::ops::tables::table::IcebergSchemaV2>(neg_zero_struct).is_ok(),
        serde_json::from_str::<ossify::ops::tables::table::IcebergNestedType>(neg_zero_struct).is_ok(),
    );
    let mut bad_schema_v2 = ossify::ops::tables::table::IcebergSchemaV2::new(vec![]);
    bad_schema_v2.schema_type = "list".to_string();
    let bad_create_err = client
        .create_table(
            TABLE_BUCKET_ARN,
            "prod",
            CreateTableParams::new("orders").metadata(TableMetadata {
                iceberg: Some(IcebergMetadata {
                    schema_v2: Some(bad_schema_v2),
                    ..Default::default()
                }),
            }),
        )
        .await
        .unwrap_err();
    assert!(matches!(bad_create_err, ossify::Error::InvalidArgument(_)));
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

    // An explicit empty namespace must be rejected rather than silently dropped to list all namespaces.
    let err = client
        .list_tables(TABLE_BUCKET_ARN, Some(ListTablesParams::new().namespace("")))
        .await
        .unwrap_err();
    assert!(matches!(err, Error::InvalidArgument(_)));

    // GetTableParams::by_name rejects empty namespace or table name locally.
    for (ns, tbl) in [("", "orders"), ("prod", "")] {
        let err = client
            .get_table(GetTableParams::by_name(TABLE_BUCKET_ARN, ns, tbl))
            .await
            .unwrap_err();
        assert!(matches!(err, Error::InvalidArgument(_)));
    }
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

    let err = test_client(addr)?
        .delete_table(TABLE_BUCKET_ARN, "prod", "orders", Some(""))
        .await
        .unwrap_err();
    assert!(matches!(err, Error::InvalidArgument(_)));

    let (addr, server) = start_server(empty_response()).await?;
    let client = test_client(addr)?;
    client
        .delete_table(TABLE_BUCKET_ARN, "prod", "orders", None)
        .await?;
    let request = server.await??;
    assert_eq!(request.method, "DELETE");
    assert_eq!(
        request.target,
        "/tables/acs%3Aosstables%3Acn-hangzhou%3A1234567890%3Abucket%2Fmy-table-bucket/prod/orders"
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
    let path_err = test_client(addr)?
        .list_lance_tasks(
            TABLE_BUCKET_ARN,
            "prod$documents",
            ListLanceTasksParams::new(LanceTaskType::Compact),
        )
        .await
        .unwrap_err();
    assert!(matches!(path_err, Error::InvalidArgument(_)));

    let client = lance_client(addr)?;
    let empty_type_err = client
        .list_lance_tasks(
            TABLE_BUCKET_ARN,
            "prod__documents",
            ListLanceTasksParams::new(LanceTaskType::Other(String::new())),
        )
        .await
        .unwrap_err();
    assert!(matches!(empty_type_err, Error::InvalidArgument(_)));
    assert_eq!(
        ossify::ops::tables::lance::ListLanceTasksParams::new(LanceTaskType::Other("future_task".into()))
            .task_type,
        LanceTaskType::Other("future_task".into())
    );
    let params = ListLanceTasksParams::new(LanceTaskType::Compact)
        .max_results(2)
        .marker("marker-1")
        .delimiter("__");
    let listed = client
        .list_lance_tasks(TABLE_BUCKET_ARN, "prod__documents", params)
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
    assert_eq!(request.header("host"), Some(addr.to_string().as_str()));
    assert_eq!(
        request.target.split('?').next().unwrap(),
        "/lance/oss/v1/table/prod__documents/tasks"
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
    let client = lance_client(addr)?;
    let failed = client
        .get_lance_task_status(TABLE_BUCKET_ARN, "prod$documents", "task-2", None)
        .await?;
    assert_eq!(failed.table_id.as_deref(), Some("table-uid-2"));
    assert_eq!(failed.task_info.status, LanceTaskStatus::Failed);
    assert_eq!(failed.task_info.error.as_ref().unwrap()["error"], json!("InternalError"));
    let request = server.await??;
    assert_eq!(request.target, "/lance/oss/v1/table/prod%24documents/tasks/task-2");

    let (addr, server) = start_server(empty_response_with_table_id("table-uid-3")).await?;
    let client = lance_client(addr)?;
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
    let client = lance_client(addr)?;
    for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        let err = client
            .submit_lance_table_compact_task(
                TABLE_BUCKET_ARN,
                "prod__documents",
                Some(LanceCompactTaskParams::new().materialize_deletions_threshold(bad)),
                Some("__"),
            )
            .await
            .unwrap_err();
        assert!(matches!(err, Error::InvalidArgument(_)));
    }
    let result = client
        .submit_lance_table_compact_task(TABLE_BUCKET_ARN, "prod__documents", None, Some("__"))
        .await?;
    assert_eq!(result.task_id, "task-9");
    let request = server.await??;
    assert_eq!(request.method, "POST");
    assert_eq!(
        request.target.split('?').next().unwrap(),
        "/lance/oss/v1/table/prod__documents/compact"
    );
    assert_eq!(request.query().get("delimiter").map(String::as_str), Some("__"));
    assert_eq!(request.json_body()?, json!({}));

    let (addr, server) = start_server(json_response_with_table_id(submitted, "table-uid")).await?;
    let client = lance_client(addr)?;
    client
        .submit_lance_table_compact_task(
            TABLE_BUCKET_ARN,
            "prod$documents",
            Some(LanceCompactTaskParams::new().materialize_deletions_threshold(0.1)),
            None,
        )
        .await?;
    let request = server.await??;
    assert_eq!(request.json_body()?, json!({"materialize_deletions_threshold": 0.1}));

    let (addr, server) = start_server(json_response_with_table_id(submitted, "table-uid")).await?;
    let client = lance_client(addr)?;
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
    let client = lance_client(addr)?;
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
    let client = lance_client(addr)?;
    client
        .submit_lance_table_optimize_indices_task(TABLE_BUCKET_ARN, "prod$documents", None, None)
        .await?;
    let request = server.await??;
    assert_eq!(request.target, "/lance/oss/v1/table/prod%24documents/optimize_indices");
    assert_eq!(request.json_body()?, json!({}));

    let (addr, server) = start_server(json_response_with_table_id(submitted, "table-uid")).await?;
    let client = lance_client(addr)?;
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
    let client = lance_client(addr)?;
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

#[tokio::test]
async fn list_tables_and_lance_tasks_reject_200_error_envelopes_and_xml() -> Result<()> {
    // 1. ListTables rejects HTTP 200 OSS JSON error envelope and HTTP 200 XML error.
    let (addr, server) = start_server(json_response(
        r#"{"Code":"InternalError","Message":"upstream failure"}"#,
    ))
    .await?;
    let client = test_client(addr)?;
    let err = client.list_tables(TABLE_BUCKET_ARN, None).await.unwrap_err();
    let _ = server.await??;
    assert!(matches!(err, Error::Other(_)), "unexpected error: {err:?}");

    let xml_body = "<Error><Code>InternalError</Code><Message>upstream</Message></Error>";
    let xml_200 = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: application/xml\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{xml_body}",
        xml_body.len()
    );
    let (addr, server) = start_server(xml_200).await?;
    let client = test_client(addr)?;
    let err = client.list_tables(TABLE_BUCKET_ARN, None).await.unwrap_err();
    let _ = server.await??;
    assert!(matches!(err, Error::InvalidContentType(_)), "unexpected error: {err:?}");

    let (addr, server) = start_server(json_response(r#"{"tables":[]}"#)).await?;
    let client = test_client(addr)?;
    let empty = client.list_tables(TABLE_BUCKET_ARN, None).await?;
    let _ = server.await??;
    assert!(empty.tables.is_empty());

    let (addr, server) = start_server(json_response(r#"[null,null]"#)).await?;
    let client = test_client(addr)?;
    let err = client.list_tables(TABLE_BUCKET_ARN, None).await.unwrap_err();
    let _ = server.await??;
    assert!(matches!(err, Error::Other(_)), "unexpected error: {err:?}");

    let (addr, server) = start_server(json_response(r#"{"tables":[],"tables":null}"#)).await?;
    let client = test_client(addr)?;
    let err = client.list_tables(TABLE_BUCKET_ARN, None).await.unwrap_err();
    let _ = server.await??;
    assert!(matches!(err, Error::InvalidJson(_)), "unexpected error: {err:?}");

    // 2. ListLanceTasks rejects HTTP 200 Lance error envelope while accepting empty task list.
    let (addr, server) = start_server(json_response(
        r#"{"error":"TaskNotFound","code":10000,"detail":"missing","instance":"req-9"}"#,
    ))
    .await?;
    let client = lance_client(addr)?;
    let err = client
        .list_lance_tasks(
            TABLE_BUCKET_ARN,
            "prod__documents",
            ListLanceTasksParams::new(LanceTaskType::Compact),
        )
        .await
        .unwrap_err();
    let _ = server.await??;
    assert!(matches!(err, Error::Other(_)), "unexpected error: {err:?}");

    let (addr, server) = start_server(json_response(r#"{"tasks":[]}"#)).await?;
    let client = lance_client(addr)?;
    let empty = client
        .list_lance_tasks(
            TABLE_BUCKET_ARN,
            "prod__documents",
            ListLanceTasksParams::new(LanceTaskType::Compact),
        )
        .await?;
    let _ = server.await??;
    assert!(empty.tasks.is_empty());

    // String-only enums like LanceTaskStatus must reject JSON object representations like {"completed":null}
    // while accepting known strings and preserving unknown future strings in Other(String).
    let (addr, server) = start_server(json_response(
        r#"{"task_info":{"task_id":"task-1","task_type":"lance_compact","status":{"completed":null}}}"#,
    ))
    .await?;
    let client = lance_client(addr)?;
    let err = client
        .get_lance_task_status(TABLE_BUCKET_ARN, "prod__documents", "task-1", None)
        .await
        .unwrap_err();
    let _ = server.await??;
    assert!(matches!(err, Error::InvalidJson(_)), "unexpected error: {err:?}");

    let (addr, server) = start_server(json_response(
        r#"{"task_info":{"task_id":"task-1","task_type":"lance_compact","status":"completed"}}"#,
    ))
    .await?;
    let client = lance_client(addr)?;
    let ok = client
        .get_lance_task_status(TABLE_BUCKET_ARN, "prod__documents", "task-1", None)
        .await?;
    let _ = server.await??;
    assert_eq!(ok.task_info.status, LanceTaskStatus::Completed);

    let (addr, server) = start_server(json_response(
        r#"{"task_info":{"task_id":"task-1","task_type":"lance_compact","status":"queued_future"}}"#,
    ))
    .await?;
    let client = lance_client(addr)?;
    let future = client
        .get_lance_task_status(TABLE_BUCKET_ARN, "prod__documents", "task-1", None)
        .await?;
    let _ = server.await??;
    assert_eq!(
        future.task_info.status,
        LanceTaskStatus::Other("queued_future".to_string())
    );

    // 3. DeleteLanceTask rejects HTTP 200 Lance error envelopes and contradictory 204 framing.
    let (addr, server) = start_server(json_response(
        r#"{"error":"TaskNotFound","code":10000,"detail":"missing","instance":"req-9"}"#,
    ))
    .await?;
    let client = lance_client(addr)?;
    let err = client
        .delete_lance_task(TABLE_BUCKET_ARN, "prod$documents", "task-x", None)
        .await
        .unwrap_err();
    let _ = server.await??;
    assert!(matches!(err, Error::Other(_)), "unexpected error: {err:?}");

    let bad_204 = "HTTP/1.1 204 No Content\r\nContent-Length: 2\r\nConnection: close\r\n\r\n{}";
    let (addr, server) = start_server(bad_204.to_string()).await?;
    let client = lance_client(addr)?;
    let err = client
        .delete_lance_task(TABLE_BUCKET_ARN, "prod$documents", "task-x", None)
        .await
        .unwrap_err();
    let _ = server.await??;
    assert!(matches!(err, Error::Other(_)), "unexpected error: {err:?}");

    // 4. Tables mutation APIs (delete_table, rename_table) reject HTTP 200 JSON error bodies.
    let (addr, server) = start_server(json_response(
        r#"{"Code":"InternalError","Message":"upstream failure"}"#,
    ))
    .await?;
    let client = test_client(addr)?;
    let err = client
        .delete_table(TABLE_BUCKET_ARN, "prod", "orders", Some("v1"))
        .await
        .unwrap_err();
    let _ = server.await??;
    assert!(matches!(err, Error::Other(_)), "unexpected error: {err:?}");

    let (addr, server) = start_server(json_response(
        r#"{"Code":"InternalError","Message":"upstream failure"}"#,
    ))
    .await?;
    let client = test_client(addr)?;
    let err = client
        .rename_table(
            TABLE_BUCKET_ARN,
            "prod",
            "orders",
            RenameTableParams::new().new_name("orders_v2"),
        )
        .await
        .unwrap_err();
    let _ = server.await??;
    assert!(matches!(err, Error::Other(_)), "unexpected error: {err:?}");
    Ok(())
}
