//! Wire-level regression tests for vector bucket configuration APIs.
//!
//! These tests drive real `Client` requests against a loopback HTTP server so
//! the assertions cover the serialized path, query sub-resource, headers, and
//! JSON body, plus the response decoder.

mod support;

use std::net::SocketAddr;

use anyhow::Result;
use ossify::ops::bucket::logging::{BucketLoggingStatus, LoggingEnabled};
use ossify::ops::common::{FusionFieldType, VectorIndexMode};
use ossify::ops::vector_bucket::{
    DeleteVectorBucketLoggingOps,
    DeleteVectorBucketPolicyOps,
    FusionAnalyzer,
    FusionAnalyzerParameters,
    FusionDistanceMetric,
    FusionFieldSchema,
    FusionIndexMode,
    FusionKnnQuery,
    FusionNormalizer,
    FusionRetriever,
    FusionRetrieverComponent,
    FusionRrfRetriever,
    FusionSchemaConfiguration,
    FusionSimpleRetriever,
    FusionSort,
    FusionSortOrder,
    FusionTextSchema,
    GetVectorBucketLoggingOps,
    GetVectorBucketOps,
    GetVectorBucketPolicyOps,
    GetVectorIndexOps,
    ListVectorBucketsOps,
    ListVectorBucketsParams,
    ListVectorsOps,
    ListVectorsRequest,
    PutVectorBucketLoggingOps,
    PutVectorBucketOps,
    PutVectorBucketOptions,
    PutVectorBucketPolicyOps,
    PutVectorIndexFusionOps,
    PutVectorIndexFusionRequest,
    QueryVectorsFusionOps,
    QueryVectorsFusionRequest,
    VectorFilter,
};
use ossify::{Client, UrlStyle};
use support::start_server;

fn test_client(addr: SocketAddr) -> Result<Client> {
    Ok(Client::builder()
        .endpoint(format!("http://{addr}"))
        .region("cn-hangzhou")
        .bucket("examplebucket")
        .account_id("1234567890123456")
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

fn empty_response() -> String {
    "HTTP/1.1 204 No Content\r\nConnection: close\r\n\r\n".to_string()
}

#[tokio::test]
async fn vector_policy_put_get_delete_wire() -> Result<()> {
    let policy = br#"{"Version":"1","Statement":[{"Action":["oss:GetVectors"],"Effect":"Allow","Resource":["acs:ossvector:cn-hangzhou:123:bucket/examplebucket/*"]}]}"#;

    let (addr, server) = start_server(empty_response()).await?;
    let client = test_client(addr)?;
    client.put_vector_bucket_policy(policy.to_vec()).await?;
    let request = server.await??;
    assert_eq!(request.method, "PUT");
    assert_eq!(request.target, "/examplebucket/?policy");
    assert_eq!(request.header("content-type"), Some("application/json"));
    assert!(
        request
            .header("authorization")
            .unwrap()
            .contains("/cn-hangzhou/oss/aliyun_v4_request")
    );
    assert_eq!(request.body.as_slice(), policy.as_slice());

    let (addr, server) = start_server(json_response(std::str::from_utf8(policy)?)).await?;
    let client = test_client(addr)?;
    let returned = client.get_vector_bucket_policy().await?;
    let request = server.await??;
    assert_eq!(request.method, "GET");
    assert_eq!(request.target, "/examplebucket/?policy");
    assert_eq!(request.header("content-type"), Some("application/json"));
    assert!(request.body.is_empty());
    assert_eq!(returned.as_ref(), &policy[..]);

    let (addr, server) = start_server(empty_response()).await?;
    let client = test_client(addr)?;
    client.delete_vector_bucket_policy().await?;
    let request = server.await??;
    assert_eq!(request.method, "DELETE");
    assert_eq!(request.target, "/examplebucket/?policy");
    assert_eq!(request.header("content-type"), Some("application/json"));
    assert!(request.body.is_empty());

    Ok(())
}

#[tokio::test]
async fn vector_logging_put_get_delete_wire() -> Result<()> {
    let status = BucketLoggingStatus {
        logging_enabled: Some(LoggingEnabled {
            target_bucket: "log-bucket".to_string(),
            target_prefix: Some("vector-logs/".to_string()),
            logging_role: Some("AliyunOSSLoggingDefaultRole".to_string()),
        }),
    };
    let expected_body = r#"{"BucketLoggingStatus":{"LoggingEnabled":{"TargetBucket":"log-bucket","TargetPrefix":"vector-logs/","LoggingRole":"AliyunOSSLoggingDefaultRole"}}}"#;

    let (addr, server) = start_server(empty_response()).await?;
    let client = test_client(addr)?;
    client.put_vector_bucket_logging(status).await?;
    let request = server.await??;
    assert_eq!(request.method, "PUT");
    assert_eq!(request.target, "/examplebucket/?logging");
    assert_eq!(request.header("content-type"), Some("application/json"));
    assert_eq!(std::str::from_utf8(&request.body)?, expected_body);

    let (addr, server) = start_server(json_response(expected_body)).await?;
    let client = test_client(addr)?;
    let returned = client.get_vector_bucket_logging().await?;
    let request = server.await??;
    assert_eq!(request.method, "GET");
    assert_eq!(request.target, "/examplebucket/?logging");
    assert_eq!(request.header("content-type"), Some("application/json"));
    let enabled = returned
        .bucket_logging_status
        .logging_enabled
        .expect("logging should be enabled");
    assert_eq!(enabled.target_bucket, "log-bucket");
    assert_eq!(enabled.target_prefix.as_deref(), Some("vector-logs/"));

    let (addr, server) = start_server(empty_response()).await?;
    let client = test_client(addr)?;
    client.delete_vector_bucket_logging().await?;
    let request = server.await??;
    assert_eq!(request.method, "DELETE");
    assert_eq!(request.target, "/examplebucket/?logging");
    assert_eq!(request.header("content-type"), Some("application/json"));

    Ok(())
}

#[tokio::test]
async fn fusion_index_and_query_wire() -> Result<()> {
    let put_request = PutVectorIndexFusionRequest::new(
        "docindex",
        FusionSchemaConfiguration::new(vec![
            FusionFieldSchema::vector("content_vector", 4, FusionDistanceMetric::Cosine),
            FusionFieldSchema::new("title", FusionFieldType::String)
                .exact_match(true)
                .text(
                    FusionTextSchema::enabled(FusionAnalyzer::Standard).analyzer_parameters(
                        FusionAnalyzerParameters::new()
                            .case_sensitive(true)
                            .delimit_word(false),
                    ),
                ),
        ]),
    );
    assert_eq!(put_request.mode, FusionIndexMode::Fusion);

    let (addr, server) = start_server(empty_response()).await?;
    let client = test_client(addr)?;
    client.put_vector_index_fusion(put_request).await?;
    let request = server.await??;
    assert_eq!(request.method, "POST");
    assert_eq!(request.target, "/examplebucket/?putVectorIndexFusion");
    assert_eq!(request.header("content-type"), Some("application/json"));
    let body: serde_json::Value = serde_json::from_slice(&request.body)?;
    assert_eq!(body["indexName"], "docindex");
    assert_eq!(body["mode"], "fusion");
    assert_eq!(body["schemaConfiguration"]["fields"][0]["type"], "vector");
    assert_eq!(body["schemaConfiguration"]["fields"][0]["distanceMetric"], "cosine");
    assert_eq!(
        body["schemaConfiguration"]["fields"][1]["text"]["analyzerParameters"]["caseSensitive"],
        true
    );

    let query_request = QueryVectorsFusionRequest::new("docindex")
        .knn(FusionKnnQuery::new("content_vector", vec![0.1, 0.2, 0.3, 0.4]).top_k(2))
        .retriever(FusionRetriever::rrf(
            FusionRrfRetriever::new(vec![
                FusionRetrieverComponent::new(FusionRetriever::knn(
                    FusionKnnQuery::new("content_vector", vec![0.1, 0.2, 0.3, 0.4]).top_k(2),
                ))
                .weight(0.7)
                .normalizer(FusionNormalizer::MinMax),
                FusionRetrieverComponent::new(FusionRetriever::simple(FusionSimpleRetriever::new(
                    VectorFilter::eq("title", "cloud"),
                )))
                .weight(0.3),
            ])
            .k(50),
        ))
        .sort(FusionSort::new("_score", FusionSortOrder::Desc))
        .limit(2);
    let response_body =
        r#"{"vectors":[{"key":"doc-1","score":0.87,"metadata":{"title":"cloud"}}],"nextToken":"tok-2"}"#;

    let (addr, server) = start_server(json_response(response_body)).await?;
    let client = test_client(addr)?;
    let result = client.query_vectors_fusion(query_request).await?;
    let request = server.await??;
    assert_eq!(request.method, "POST");
    assert_eq!(request.target, "/examplebucket/?queryVectorsFusion");
    assert_eq!(request.header("content-type"), Some("application/json"));
    let body: serde_json::Value = serde_json::from_slice(&request.body)?;
    assert_eq!(body["knn"]["field"], "content_vector");
    assert_eq!(body["retriever"]["rrf"]["retrievers"][0]["normalizer"], "minMax");
    assert_eq!(body["sort"][0]["_score"]["order"], "desc");
    assert_eq!(result.vectors.len(), 1);
    assert_eq!(result.vectors[0].key, "doc-1");
    assert_eq!(result.vectors[0].score, Some(0.87));
    assert_eq!(result.next_token.as_deref(), Some("tok-2"));

    Ok(())
}

#[tokio::test]
async fn existing_vector_contracts_wire_and_decode() -> Result<()> {
    let (addr, server) = start_server(empty_response()).await?;
    let client = test_client(addr)?;
    client
        .put_vector_bucket(Some(
            PutVectorBucketOptions::new()
                .resource_group_id("rg-2")
                .bucket_tagging("tag=value"),
        ))
        .await?;
    let request = server.await??;
    assert_eq!(request.method, "PUT");
    assert_eq!(request.target, "/examplebucket/");
    assert_eq!(request.header("x-oss-resource-group-id"), Some("rg-2"));
    assert_eq!(request.header("x-oss-bucket-tagging"), Some("tag=value"));

    let (addr, server) = start_server(json_response(
        r#"{"ListAllMyBucketsResult":{"Prefix":"pre","Marker":"m","MaxKeys":10,"IsTruncated":true,"NextMarker":"n","Buckets":[{"Name":"acs:ossvector:cn-hangzhou:123:bucket/examplebucket","Region":"cn-hangzhou","ResourceGroupId":"rg-1"}]}}"#,
    ))
    .await?;
    let client = test_client(addr)?;
    let result = client
        .list_vector_buckets(Some(
            ListVectorBucketsParams::new()
                .prefix("pre")
                .marker("m")
                .max_keys(10)
                .resource_group_id("rg-1"),
        ))
        .await?;
    let request = server.await??;
    assert_eq!(request.method, "GET");
    assert_eq!(request.target, "/?marker=m&max-keys=10&prefix=pre");
    assert_eq!(request.header("x-oss-resource-group-id"), Some("rg-1"));
    assert!(result.is_truncated);
    assert_eq!(result.next_marker.as_deref(), Some("n"));
    assert_eq!(result.buckets.len(), 1);
    assert_eq!(result.buckets[0].resource_group_id.as_deref(), Some("rg-1"));

    let (addr, server) = start_server(json_response(
        r#"{"BucketInfo":{"Name":"acs:ossvector:cn-hangzhou:123:bucket/examplebucket","Region":"cn-hangzhou","ResourceGroupId":"rg-1"}}"#,
    ))
    .await?;
    let client = test_client(addr)?;
    let result = client.get_vector_bucket().await?;
    let request = server.await??;
    assert_eq!(request.method, "GET");
    assert_eq!(request.target, "/examplebucket/?bucketInfo");
    assert_eq!(result.bucket_info.region.as_deref(), Some("cn-hangzhou"));
    assert_eq!(result.bucket_info.resource_group_id.as_deref(), Some("rg-1"));

    let (addr, server) = start_server(json_response(
        r#"{"index":{"bucketArn":"acs:ossvector:cn-hangzhou:123:vbucket","createTime":"2025-04-17T10:56:21.000Z","indexName":"vectorindex1","mode":"fusion","schemaConfiguration":{"fields":[{"name":"vector_1","type":"vector","dataType":"float32","dimension":4,"distanceMetric":"cosine"},{"name":"tag","type":"string"}]},"status":"enable"}}"#,
    ))
    .await?;
    let client = test_client(addr)?;
    let result = client.get_vector_index("vectorindex1").await?;
    let request = server.await??;
    assert_eq!(request.method, "POST");
    assert_eq!(request.target, "/examplebucket/?getVectorIndex");
    assert_eq!(
        serde_json::from_slice::<serde_json::Value>(&request.body)?,
        serde_json::json!({"indexName": "vectorindex1"})
    );
    assert_eq!(result.index.mode, Some(VectorIndexMode::Fusion));
    let schema = result.index.schema_configuration.expect("fusion schema");
    assert_eq!(schema.fields[0].field_type, FusionFieldType::Vector);
    assert_eq!(schema.fields[0].dimension, Some(4));

    let (addr, server) = start_server(json_response(r#"{"nextToken":"t","vectors":[]}"#)).await?;
    let client = test_client(addr)?;
    let request_body = ListVectorsRequest::new("idx")
        .filter(VectorFilter::is_in("type", vec!["comedy".into()]))
        .raw_filter(serde_json::json!({"year": {"$eq": "2020"}}));
    let result = client.list_vectors(request_body).await?;
    let request = server.await??;
    assert_eq!(request.method, "POST");
    assert_eq!(request.target, "/examplebucket/?listVectors");
    let body: serde_json::Value = serde_json::from_slice(&request.body)?;
    assert_eq!(body["indexName"], "idx");
    assert_eq!(body["filter"]["year"]["$eq"], "2020");
    assert_eq!(result.next_token.as_deref(), Some("t"));
    assert!(result.vectors.is_empty());

    Ok(())
}

#[test]
fn fusion_mode_serializes_as_fusion() {
    assert_eq!(serde_json::to_string(&FusionIndexMode::Fusion).unwrap(), r#""fusion""#);
    assert!(serde_json::from_str::<FusionNormalizer>(r#"{"minMax":null}"#).is_err());
    assert!(serde_json::from_str::<FusionSortOrder>(r#"{"desc":null}"#).is_err());
    assert!(
        serde_json::from_str::<QueryVectorsFusionRequest>(
            r#"{"indexName":"products","sort":[{"price":{"order":{"desc":null}}}]}"#,
        )
        .is_err()
    );
    assert_eq!(
        serde_json::from_str::<FusionNormalizer>(r#""minMax""#).unwrap(),
        FusionNormalizer::MinMax
    );
    assert_eq!(
        serde_json::from_str::<FusionSortOrder>(r#""desc""#).unwrap(),
        FusionSortOrder::Desc
    );

    // FusionKnnQueries and FusionRetriever accept objects/arrays of objects and reject positional arrays.
    for invalid_fusion in [
        r#"{"indexName":"idx","knn":["embedding",[0.25],null,null,null,null]}"#,
        r#"{"indexName":"idx","knn":[["embedding",[0.25],null,null,null,null]]}"#,
        r#"{"indexName":"idx","retriever":{"knn":["embedding",[0.25],null,null,null,null]}}"#,
        r#"{"indexName":"idx","retriever":{"rrf":{"retrievers":[{"retriever":{"knn":["embedding",[0.25],null,null,null,null]}}]}}}"#,
        r#"{"indexName":"idx","retriever":{"weight":[100,[]]}}"#,
    ] {
        assert!(
            serde_json::from_str::<QueryVectorsFusionRequest>(invalid_fusion).is_err(),
            "QueryVectorsFusionRequest should reject {invalid_fusion}"
        );
    }
    assert!(
        serde_json::from_str::<ossify::ops::vector_bucket::FusionKnnQuery>(
            r#"["embedding",[0.25],null,null,null,null]"#,
        )
        .is_err()
    );
    assert!(
        serde_json::from_str::<ossify::ops::vector_bucket::FusionRetriever>(
            r#"{"knn":["embedding",[0.25],null,null,null,null]}"#,
        )
        .is_err()
    );
    let single: QueryVectorsFusionRequest = serde_json::from_str(
        r#"{"indexName":"idx","knn":{"field":"embedding","queryVector":[0.25]}}"#,
    )
    .unwrap();
    assert!(matches!(single.knn, Some(ossify::ops::vector_bucket::FusionKnnQueries::One(_))));
    let multi: QueryVectorsFusionRequest = serde_json::from_str(
        r#"{"indexName":"idx","knn":[{"field":"embedding","queryVector":[0.25]}]}"#,
    )
    .unwrap();
    assert!(matches!(multi.knn, Some(ossify::ops::vector_bucket::FusionKnnQueries::Many(_))));
}

#[tokio::test]
async fn query_vectors_fusion_rejects_200_error_envelopes_and_xml() -> Result<()> {
    let make_req = || {
        QueryVectorsFusionRequest::new("docindex")
            .knn(FusionKnnQuery::new("embedding", vec![0.1, 0.2]).top_k(2))
            .limit(2)
    };

    let (addr, server) = start_server(json_response(
        r#"{"Code":"InternalError","Message":"upstream failure"}"#,
    ))
    .await?;
    let client = test_client(addr)?;
    let err = client.query_vectors_fusion(make_req()).await.unwrap_err();
    let _ = server.await??;
    assert!(matches!(err, ossify::Error::Other(_)), "unexpected error: {err:?}");

    let xml_200 = "HTTP/1.1 200 OK\r\nContent-Type: application/xml\r\nContent-Length: 67\r\nConnection: close\r\n\r\n<Error><Code>InternalError</Code><Message>upstream</Message></Error>";
    let (addr, server) = start_server(xml_200.to_string()).await?;
    let client = test_client(addr)?;
    let err = client.query_vectors_fusion(make_req()).await.unwrap_err();
    let _ = server.await??;
    assert!(
        matches!(err, ossify::Error::InvalidContentType(_)),
        "unexpected error: {err:?}"
    );

    let (addr, server) = start_server(json_response(r#"{"vectors":[]}"#)).await?;
    let client = test_client(addr)?;
    let empty = client.query_vectors_fusion(make_req()).await?;
    let _ = server.await??;
    assert!(empty.vectors.is_empty());

    let (addr, server) = start_server(json_response(r#"{"vectors":null}"#)).await?;
    let client = test_client(addr)?;
    let null_empty = client.query_vectors_fusion(make_req()).await?;
    let _ = server.await??;
    assert!(null_empty.vectors.is_empty());

    let (addr, server) = start_server(json_response(r#"[null,null]"#)).await?;
    let client = test_client(addr)?;
    let err = client.query_vectors_fusion(make_req()).await.unwrap_err();
    let _ = server.await??;
    assert!(matches!(err, ossify::Error::Other(_)), "unexpected error: {err:?}");

    let (addr, server) = start_server(json_response(
        r#"{"vectors":[{"key":"doc-1","score":0.95}],"vectors":null}"#,
    ))
    .await?;
    let client = test_client(addr)?;
    let err = client.query_vectors_fusion(make_req()).await.unwrap_err();
    let _ = server.await??;
    assert!(
        matches!(err, ossify::Error::InvalidJson(_)),
        "unexpected error: {err:?}"
    );

    let (addr, server) = start_server(json_response(r#"{"vectors":[["doc-1",0.95,null]]}"#)).await?;
    let client = test_client(addr)?;
    let err = client.query_vectors_fusion(make_req()).await.unwrap_err();
    let _ = server.await??;
    assert!(
        matches!(err, ossify::Error::InvalidJson(_)),
        "unexpected error: {err:?}"
    );

    let (addr, server) = start_server(json_response(
        r#"{"Code":"AccessDenied","Message":"denied","Code":null,"vectors":[]}"#,
    ))
    .await?;
    let client = test_client(addr)?;
    let err = client.query_vectors_fusion(make_req()).await.unwrap_err();
    let _ = server.await??;
    assert!(matches!(err, ossify::Error::Other(_)), "unexpected error: {err:?}");

    // Out-of-range JSON numbers that would overflow f32 to infinity must be rejected.
    for overflow in [
        r#"{"vectors":[{"key":"doc-1","score":1e40}]}"#,
        r#"{"vectors":[{"key":"doc-1","score":-1e40}]}"#,
    ] {
        assert!(
            serde_json::from_str::<ossify::ops::vector_bucket::QueryVectorsFusionResult>(overflow).is_err()
        );
        let (addr, server) = start_server(json_response(overflow)).await?;
        let client = test_client(addr)?;
        let err = client.query_vectors_fusion(make_req()).await.unwrap_err();
        let _ = server.await??;
        assert!(
            matches!(err, ossify::Error::InvalidJson(_)),
            "overflow={overflow}, err={err:?}"
        );
    }

    // Missing and explicit null scores remain accepted.
    let (addr, server) = start_server(json_response(
        r#"{"vectors":[{"key":"doc-1"},{"key":"doc-2","score":null}]}"#,
    ))
    .await?;
    let client = test_client(addr)?;
    let parsed = client.query_vectors_fusion(make_req()).await?;
    let _ = server.await??;
    assert_eq!(parsed.vectors.len(), 2);
    assert_eq!(parsed.vectors[0].score, None);
    assert_eq!(parsed.vectors[1].score, None);
    Ok(())
}
