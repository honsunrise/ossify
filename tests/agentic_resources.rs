//! External-wire and codec regressions for Agentic Bucket and AI VibeFlow.
//!
//! These tests drive real `Client` requests against a loopback HTTP server so
//! they cover the exact Host/path, compound valueless queries, query-value
//! escaping, XML request bodies, and response decoding.

mod support;

use std::net::SocketAddr;

use anyhow::Result;
use ossify::ops::agentic_bucket::{
    AgenticBucketStatus,
    CreateAgenticBucketConfiguration,
    CreateAgenticBucketOps,
    DeleteAgenticBucketEncryptionOps,
    DeleteAgenticBucketOps,
    DeleteAgenticBucketPolicyOps,
    DeleteAgenticBucketPublicAccessBlockOps,
    GetAgenticBucketAclOps,
    GetAgenticBucketEncryptionOps,
    GetAgenticBucketOps,
    GetAgenticBucketPolicyOps,
    GetAgenticBucketPublicAccessBlockOps,
    GetAgenticBucketVersioningOps,
    ListAgenticBucketsOps,
    ListAgenticBucketsParams,
    ListBucketSpacesOps,
    ListBucketSpacesParams,
    PutAgenticBucketAclOps,
    PutAgenticBucketEncryptionOps,
    PutAgenticBucketPolicyOps,
    PutAgenticBucketPublicAccessBlockOps,
    PutAgenticBucketStatusOps,
    PutAgenticBucketVersioningOps,
};
use ossify::ops::bucket::{ApplyServerSideEncryptionByDefault, ServerSideEncryptionRule, VersioningStatus};
use ossify::ops::common::{BucketAcl, DataRedundancyType, ServerSideEncryption, StorageClass};
use ossify::ops::service::data_pipeline::{
    DataPipelineConfiguration,
    DataPipelineDestination,
    DataPipelineEmbeddingConfiguration,
    DataPipelineError,
    DataPipelineSource,
    DataPipelineSourceFilterConfiguration,
    DeleteDataPipelineConfigurationOps,
    GetDataPipelineConfigurationOps,
    ListDataPipelineConfigurationsOps,
    ListDataPipelineConfigurationsParams,
    PauseDataPipelineOps,
    PutDataPipelineConfigurationOps,
    RestartDataPipelineOps,
};
use ossify::{Client, UrlStyle};
use support::{Captured, start_server};

const FULL_BUCKET: &str = "my-agentic-1234567890123456-cn-hangzhou-ab-apsr";

impl Captured {
    fn text_body(&self) -> Result<&str> {
        Ok(std::str::from_utf8(&self.body)?)
    }
}

fn test_client(addr: SocketAddr) -> Result<Client> {
    Ok(Client::builder()
        .endpoint(format!("http://{addr}"))
        .region("cn-hangzhou")
        .bucket(FULL_BUCKET)
        .access_key_id("test-ak")
        .access_key_secret("test-sk")
        .url_style(UrlStyle::Path)
        .build()?)
}

fn empty_response() -> String {
    "HTTP/1.1 200 OK\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".to_string()
}

fn xml_response(body: &str) -> String {
    format!(
        "HTTP/1.1 200 OK\r\nContent-Type: application/xml\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )
}

fn json_response(body: &str) -> String {
    format!(
        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )
}

fn assert_oss_v4(captured: &Captured) {
    let authorization = captured.header("authorization").expect("authorization header");
    assert!(authorization.contains("/cn-hangzhou/oss/aliyun_v4_request"));
}

#[tokio::test]
async fn create_get_delete_agentic_bucket_wire() -> Result<()> {
    let (addr, server) = start_server(empty_response()).await?;
    let client = test_client(addr)?;
    client
        .create_agentic_bucket(Some(CreateAgenticBucketConfiguration {
            storage_class: Some(StorageClass::Standard),
            data_redundancy_type: Some(DataRedundancyType::LocallyRedundantStorage),
        }))
        .await?;
    let request = server.await??;
    assert_eq!(request.method, "PUT");
    assert_eq!(request.target, format!("/{FULL_BUCKET}/?agenticBucket"));
    assert_eq!(request.header("content-type"), Some("application/xml"));
    assert_eq!(
        request.text_body()?,
        "<CreateAgenticBucketConfiguration><StorageClass>Standard</StorageClass>\
         <DataRedundancyType>LRS</DataRedundancyType></CreateAgenticBucketConfiguration>"
            .replace("         ", "")
    );
    assert_oss_v4(&request);

    let get_body = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<AgenticBucketInfo>
  <Name>{FULL_BUCKET}</Name>
  <Owner>1234567890123456</Owner>
  <Region>cn-hangzhou</Region>
  <StorageClass>Standard</StorageClass>
  <DataRedundancyType>LRS</DataRedundancyType>
  <Status>Enabled</Status>
  <CreateTime>2026-06-13T08:00:00.000Z</CreateTime>
  <ACL>private</ACL>
  <PublicAccessBlock>true</PublicAccessBlock>
  <ServerSideEncryptionRule></ServerSideEncryptionRule>
  <Versioning>Disabled</Versioning>
  <BucketPolicy></BucketPolicy>
</AgenticBucketInfo>"#
    );
    let (addr, server) = start_server(xml_response(&get_body)).await?;
    let client = test_client(addr)?;
    let info = client.get_agentic_bucket().await?;
    let request = server.await??;
    assert_eq!(request.method, "GET");
    assert_eq!(request.target, format!("/{FULL_BUCKET}/?agenticBucket"));
    assert!(request.body.is_empty());
    assert_eq!(info.name, FULL_BUCKET);
    assert_eq!(info.owner, "1234567890123456");
    assert_eq!(info.acl, "private");
    assert_eq!(info.public_access_block, "true");
    assert_eq!(info.versioning, "Disabled");
    assert!(info.bucket_policy.is_empty());
    // The empty encryption node must not fail the classic non-optional model.
    assert!(info.server_side_encryption_rule.is_none());

    let (addr, server) =
        start_server("HTTP/1.1 204 No Content\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".to_string())
            .await?;
    let client = test_client(addr)?;
    client.delete_agentic_bucket().await?;
    let request = server.await??;
    assert_eq!(request.method, "DELETE");
    assert_eq!(request.target, format!("/{FULL_BUCKET}/?agenticBucket"));
    assert!(request.body.is_empty());

    Ok(())
}

#[tokio::test]
async fn create_agentic_bucket_without_options_sends_empty_configuration() -> Result<()> {
    let (addr, server) = start_server(empty_response()).await?;
    let client = test_client(addr)?;
    client.create_agentic_bucket(None).await?;
    let request = server.await??;
    assert_eq!(request.text_body()?, "<CreateAgenticBucketConfiguration/>");
    Ok(())
}

#[tokio::test]
async fn list_agentic_buckets_uses_regional_host_and_pagination() -> Result<()> {
    let body = r#"<?xml version="1.0" encoding="UTF-8"?>
<ListAgenticBucketsResult>
  <Region>cn-hangzhou</Region>
  <Owner>1234567890123456</Owner>
  <ContinuationToken></ContinuationToken>
  <NextContinuationToken>next-page</NextContinuationToken>
  <IsTruncated>true</IsTruncated>
  <AgenticBuckets>
    <AgenticBucket>
      <Name>my-agentic-1234567890123456-cn-hangzhou-ab-apsr</Name>
      <StorageClass>Standard</StorageClass>
      <DataRedundancyType>LRS</DataRedundancyType>
      <CreateTime>2026-06-13T08:00:00.000Z</CreateTime>
    </AgenticBucket>
  </AgenticBuckets>
</ListAgenticBucketsResult>"#;

    let (addr, server) = start_server(xml_response(body)).await?;
    let client = test_client(addr)?;
    let result = client
        .list_agentic_buckets(Some(
            ListAgenticBucketsParams::new()
                .continuation_token("tok")
                .max_keys(2),
        ))
        .await?;
    let request = server.await??;

    assert_eq!(request.method, "GET");
    // Service scope ignores the configured bucket.
    assert_eq!(request.target, "/?agenticBucket&continuation-token=tok&max-keys=2");
    assert!(request.body.is_empty());
    assert_eq!(result.region.as_deref(), Some("cn-hangzhou"));
    assert_eq!(result.owner.as_deref(), Some("1234567890123456"));
    assert!(result.is_truncated);
    assert_eq!(result.next_continuation_token.as_deref(), Some("next-page"));
    assert!(result.continuation_token.is_none());
    assert_eq!(result.agentic_buckets.len(), 1);
    assert_eq!(result.agentic_buckets[0].name, FULL_BUCKET);

    Ok(())
}

#[tokio::test]
async fn put_agentic_bucket_status_uses_query_value_and_no_body() -> Result<()> {
    let (addr, server) = start_server(empty_response()).await?;
    let client = test_client(addr)?;
    client
        .put_agentic_bucket_status(AgenticBucketStatus::Disabled)
        .await?;
    let request = server.await??;
    assert_eq!(request.method, "PUT");
    assert_eq!(request.target, format!("/{FULL_BUCKET}/?agenticBucket&status=Disabled"));
    assert!(request.body.is_empty());

    let (addr, server) = start_server(empty_response()).await?;
    let client = test_client(addr)?;
    client
        .put_agentic_bucket_status(AgenticBucketStatus::Enabled)
        .await?;
    let request = server.await??;
    assert_eq!(request.target, format!("/{FULL_BUCKET}/?agenticBucket&status=Enabled"));
    Ok(())
}

#[tokio::test]
async fn list_bucket_spaces_uses_compound_query() -> Result<()> {
    let body = r#"<?xml version="1.0" encoding="UTF-8"?>
<ListBucketSpacesResult>
  <Owner><ID>1234567890123456</ID><DisplayName>1234567890123456</DisplayName></Owner>
  <BucketSpaces>
    <BucketSpace>
      <Name>my-space-1234567890123456-cn-hangzhou-bs-apsr</Name>
      <Location>oss-cn-hangzhou</Location>
      <CreationDate>2026-06-18T08:00:00.000Z</CreationDate>
      <StorageClass>Standard</StorageClass>
    </BucketSpace>
  </BucketSpaces>
  <Prefix>my</Prefix>
  <MaxKeys>5</MaxKeys>
  <ContinuationToken></ContinuationToken>
  <NextContinuationToken>next</NextContinuationToken>
  <IsTruncated>true</IsTruncated>
</ListBucketSpacesResult>"#;

    let (addr, server) = start_server(xml_response(body)).await?;
    let client = test_client(addr)?;
    let result = client
        .list_bucket_spaces(Some(
            ListBucketSpacesParams::new()
                .prefix("my")
                .continuation_token("next")
                .start_after("my-a")
                .max_keys(5),
        ))
        .await?;
    let request = server.await??;

    assert_eq!(request.method, "GET");
    assert_eq!(
        request.target,
        format!(
            "/{FULL_BUCKET}/?agenticBucket&bucketSpace&continuation-token=next&max-keys=5&prefix=my&start-after=my-a"
        )
    );
    assert_eq!(result.owner.id.as_deref(), Some("1234567890123456"));
    assert_eq!(result.bucket_spaces.len(), 1);
    assert_eq!(result.bucket_spaces[0].name, "my-space-1234567890123456-cn-hangzhou-bs-apsr");
    assert_eq!(result.max_keys, Some(5));
    assert!(result.is_truncated);
    assert!(result.continuation_token.is_none());

    Ok(())
}

#[tokio::test]
async fn agentic_acl_and_encryption_wire() -> Result<()> {
    // Put ACL uses the x-oss-acl header and a zero-length body.
    let (addr, server) = start_server(empty_response()).await?;
    let client = test_client(addr)?;
    client.put_agentic_bucket_acl(BucketAcl::PublicRead).await?;
    let request = server.await??;
    assert_eq!(request.method, "PUT");
    assert_eq!(request.target, format!("/{FULL_BUCKET}/?acl&agenticBucket"));
    assert_eq!(request.header("x-oss-acl"), Some("public-read"));
    assert!(request.body.is_empty());

    let acl_body = r#"<AccessControlPolicy>
  <Owner><ID>1234567890123456</ID><DisplayName>user</DisplayName></Owner>
  <AccessControlList><Grant>public-read</Grant></AccessControlList>
</AccessControlPolicy>"#;
    let (addr, server) = start_server(xml_response(acl_body)).await?;
    let client = test_client(addr)?;
    let acl = client.get_agentic_bucket_acl().await?;
    let request = server.await??;
    assert_eq!(request.target, format!("/{FULL_BUCKET}/?acl&agenticBucket"));
    assert_eq!(acl.access_control_list.grant, BucketAcl::PublicRead);

    let rule = ServerSideEncryptionRule {
        apply_server_side_encryption_by_default: ApplyServerSideEncryptionByDefault {
            sse_algorithm: ServerSideEncryption::Aes256,
            kms_data_encryption: None,
            kms_master_key_id: None,
        },
    };
    let (addr, server) = start_server(empty_response()).await?;
    let client = test_client(addr)?;
    client.put_agentic_bucket_encryption(rule.clone()).await?;
    let request = server.await??;
    assert_eq!(request.method, "PUT");
    assert_eq!(request.target, format!("/{FULL_BUCKET}/?agenticBucket&encryption"));
    assert_eq!(
        request.text_body()?,
        "<ServerSideEncryptionRule><ApplyServerSideEncryptionByDefault>\
         <SSEAlgorithm>AES256</SSEAlgorithm></ApplyServerSideEncryptionByDefault></ServerSideEncryptionRule>"
            .replace("         ", "")
    );

    let encryption_body = r#"<ServerSideEncryptionRule><ApplyServerSideEncryptionByDefault><SSEAlgorithm>KMS</SSEAlgorithm><KMSMasterKeyID>key-1</KMSMasterKeyID></ApplyServerSideEncryptionByDefault></ServerSideEncryptionRule>"#;
    let (addr, server) = start_server(xml_response(encryption_body)).await?;
    let client = test_client(addr)?;
    let parsed = client.get_agentic_bucket_encryption().await?;
    let request = server.await??;
    assert_eq!(request.target, format!("/{FULL_BUCKET}/?agenticBucket&encryption"));
    assert_eq!(
        parsed.apply_server_side_encryption_by_default.sse_algorithm,
        ServerSideEncryption::Kms
    );

    let (addr, server) = start_server(empty_response()).await?;
    let client = test_client(addr)?;
    client.delete_agentic_bucket_encryption().await?;
    let request = server.await??;
    assert_eq!(request.method, "DELETE");
    assert_eq!(request.target, format!("/{FULL_BUCKET}/?agenticBucket&encryption"));

    Ok(())
}

#[tokio::test]
async fn agentic_versioning_policy_and_public_access_block_wire() -> Result<()> {
    let (addr, server) = start_server(empty_response()).await?;
    let client = test_client(addr)?;
    client
        .put_agentic_bucket_versioning(VersioningStatus::Enabled)
        .await?;
    let request = server.await??;
    assert_eq!(request.target, format!("/{FULL_BUCKET}/?agenticBucket&versioning"));
    assert_eq!(
        request.text_body()?,
        "<VersioningConfiguration><Status>Enabled</Status></VersioningConfiguration>"
    );

    let versioning_body = r#"<VersioningConfiguration><Status>Suspended</Status></VersioningConfiguration>"#;
    let (addr, server) = start_server(xml_response(versioning_body)).await?;
    let client = test_client(addr)?;
    let versioning = client.get_agentic_bucket_versioning().await?;
    let request = server.await??;
    assert_eq!(request.target, format!("/{FULL_BUCKET}/?agenticBucket&versioning"));
    assert_eq!(versioning.status, Some(VersioningStatus::Suspended));

    let policy = br#"{"Version":"1","Statement":[]}"#;
    let (addr, server) = start_server(empty_response()).await?;
    let client = test_client(addr)?;
    client.put_agentic_bucket_policy(policy.to_vec()).await?;
    let request = server.await??;
    assert_eq!(request.target, format!("/{FULL_BUCKET}/?agenticBucket&policy"));
    assert_eq!(request.header("content-type"), Some("application/json"));
    assert!(request.header("content-md5").is_some());
    assert_eq!(request.body.as_slice(), policy.as_slice());

    let (addr, server) = start_server(json_response(std::str::from_utf8(policy)?)).await?;
    let client = test_client(addr)?;
    let returned = client.get_agentic_bucket_policy().await?;
    let request = server.await??;
    assert_eq!(request.target, format!("/{FULL_BUCKET}/?agenticBucket&policy"));
    assert_eq!(returned.as_ref(), &policy[..]);

    let (addr, server) = start_server(empty_response()).await?;
    let client = test_client(addr)?;
    client.delete_agentic_bucket_policy().await?;
    let request = server.await??;
    assert_eq!(request.method, "DELETE");
    assert_eq!(request.target, format!("/{FULL_BUCKET}/?agenticBucket&policy"));

    let (addr, server) = start_server(empty_response()).await?;
    let client = test_client(addr)?;
    client.put_agentic_bucket_public_access_block(true).await?;
    let request = server.await??;
    assert_eq!(request.target, format!("/{FULL_BUCKET}/?agenticBucket&publicAccessBlock"));
    assert_eq!(
        request.text_body()?,
        "<PublicAccessBlockConfiguration><BlockPublicAccess>true</BlockPublicAccess></PublicAccessBlockConfiguration>"
    );

    let pab_body = r#"<PublicAccessBlockConfiguration><BlockPublicAccess>false</BlockPublicAccess></PublicAccessBlockConfiguration>"#;
    let (addr, server) = start_server(xml_response(pab_body)).await?;
    let client = test_client(addr)?;
    let pab = client.get_agentic_bucket_public_access_block().await?;
    let request = server.await??;
    assert_eq!(request.target, format!("/{FULL_BUCKET}/?agenticBucket&publicAccessBlock"));
    assert!(!pab.block_public_access);

    let (addr, server) = start_server(empty_response()).await?;
    let client = test_client(addr)?;
    client.delete_agentic_bucket_public_access_block().await?;
    let request = server.await??;
    assert_eq!(request.target, format!("/{FULL_BUCKET}/?agenticBucket&publicAccessBlock"));

    Ok(())
}

fn bailian_configuration() -> DataPipelineConfiguration {
    DataPipelineConfiguration {
        data_pipeline_name: Some("must-not-be-serialized".to_string()),
        data_pipeline_description: Some("vectorize text".to_string()),
        data_pipeline_role: Some("must-not-be-serialized".to_string()),
        status: Some("must-not-be-serialized".to_string()),
        phase: Some("must-not-be-serialized".to_string()),
        model_tier: None,
        sources: vec![DataPipelineSource {
            input_bucket: "source-bucket".to_string(),
            input_data_scope: "All".to_string(),
            ignore_delete: Some(true),
            filter_configuration: Some(DataPipelineSourceFilterConfiguration {
                prefix_set: vec!["prefix1/".to_string(), "prefix2/".to_string()],
                object_media_types: vec!["text".to_string(), "image".to_string()],
            }),
        }],
        data_pipeline_embedding_configuration: Some(DataPipelineEmbeddingConfiguration {
            embedding_provider: "bailian".to_string(),
            api_key: "sk-xxxx".to_string(),
            model: "qwen2.5-vl-embedding".to_string(),
            fps: Some(1.0),
        }),
        data_pipeline_data_process_configuration: None,
        destination: Some(DataPipelineDestination {
            image_embedding: None,
            image_text_embedding: None,
            video_frame_embedding: None,
            video_text_embedding: None,
            document_chunk_embedding: None,
            vector_bucket_name: Some("vector-bucket".to_string()),
            vector_index_names: vec!["my-index".to_string()],
            vector_key_prefix: Some("v1".to_string()),
            object_tag_to_metadata: vec!["tag1".to_string()],
            usermeta_to_metadata: vec!["x-oss-meta-source".to_string()],
        }),
        data_pipeline_error: Some(DataPipelineError {
            error_mode: "ignoreAndRecord".to_string(),
            error_bucket: Some("error-bucket".to_string()),
            error_prefix: Some("errors/".to_string()),
        }),
        create_time: Some("must-not-be-serialized".to_string()),
    }
}

#[tokio::test]
async fn put_data_pipeline_configuration_wire() -> Result<()> {
    let (addr, server) = start_server(empty_response()).await?;
    let client = test_client(addr)?;
    client
        .put_data_pipeline_configuration(
            "my-data-pipeline",
            "acs:ram::1234567890123456:role/my-data-pipeline-role",
            bailian_configuration(),
        )
        .await?;
    let request = server.await??;

    assert_eq!(request.method, "POST");
    assert_eq!(
        request.target,
        "/?action=putDataPipelineConfiguration&dataPipeline&dataPipelineName=my-data-pipeline\
         &role=acs%3Aram%3A%3A1234567890123456%3Arole%2Fmy-data-pipeline-role"
            .replace("         ", "")
    );
    assert_eq!(request.header("content-type"), Some("application/xml"));
    assert_oss_v4(&request);

    let body = request.text_body()?;
    assert!(body.starts_with("<DataPipelineConfiguration>"));
    assert!(body.contains("<DataPipelineDescription>vectorize text</DataPipelineDescription>"));
    assert!(body.contains("<Sources><InputBucket>source-bucket</InputBucket>"));
    assert!(body.contains("<InputDataScope>All</InputDataScope>"));
    assert!(body.contains("<IgnoreDelete>true</IgnoreDelete>"));
    assert!(body.contains("<PrefixSet>prefix1/</PrefixSet><PrefixSet>prefix2/</PrefixSet>"));
    assert!(body.contains("<ObjectMediaTypes>text</ObjectMediaTypes>"));
    assert!(body.contains("<DataPipelineEmbeddingConfiguration>"));
    assert!(body.contains("<EmbeddingProvider>bailian</EmbeddingProvider>"));
    assert!(body.contains("<FPS>1</FPS>") || body.contains("<FPS>1.0</FPS>"));
    assert!(body.contains("<VectorBucketName>vector-bucket</VectorBucketName>"));
    assert!(body.contains("<VectorIndexNames>my-index</VectorIndexNames>"));
    assert!(body.contains("<ObjectTagToMetadata>tag1</ObjectTagToMetadata>"));
    assert!(body.contains("<UsermetaToMetadata>x-oss-meta-source</UsermetaToMetadata>"));
    assert!(body.contains("<DataPipelineError><ErrorMode>ignoreAndRecord</ErrorMode>"));
    // Response-only fields must not leak into the Put body.
    assert!(!body.contains("must-not-be-serialized"));
    assert!(!body.contains("<DataPipelineName>"));
    assert!(!body.contains("<DataPipelineRole>"));
    assert!(!body.contains("<Status>"));
    assert!(!body.contains("<Phase>"));
    assert!(!body.contains("<CreateTime>"));

    Ok(())
}

fn vibestudio_get_response() -> &'static str {
    r#"<?xml version="1.0" encoding="UTF-8"?>
<DataPipelineConfiguration>
  <DataPipelineName>media-pipeline</DataPipelineName>
  <DataPipelineDescription>media vectors</DataPipelineDescription>
  <DataPipelineRole>acs:ram::1234567890123456:role/my-data-pipeline-role</DataPipelineRole>
  <Status>Running</Status>
  <Phase>IncrementalScanning</Phase>
  <Sources>
    <InputBucket>source-bucket</InputBucket>
    <InputDataScope>All</InputDataScope>
    <IgnoreDelete>false</IgnoreDelete>
    <FilterConfiguration>
      <PrefixSet>media/</PrefixSet>
      <ObjectMediaTypes>image</ObjectMediaTypes>
      <ObjectMediaTypes>video</ObjectMediaTypes>
    </FilterConfiguration>
  </Sources>
  <ModelTier>standard</ModelTier>
  <DataPipelineDataProcessConfiguration>
    <SearchMode>balanced</SearchMode>
    <Insights>
      <Image><Caption><Prompt>Describe the image.</Prompt></Caption></Image>
      <Video>
        <Caption><Prompt>Describe each scene.</Prompt></Caption>
        <FrameEmbedding><Snapshot><Mode>interval</Mode><Interval>1.5</Interval><Number>10</Number></Snapshot></FrameEmbedding>
      </Video>
    </Insights>
  </DataPipelineDataProcessConfiguration>
  <Destination>
    <ImageEmbedding><Bucket>vector-bucket</Bucket><IndexName>image</IndexName><Prefix>v2</Prefix></ImageEmbedding>
    <ImageTextEmbedding><Bucket>vector-bucket</Bucket><IndexName>image-text</IndexName></ImageTextEmbedding>
    <VideoFrameEmbedding><Bucket>vector-bucket</Bucket><IndexName>video-frame</IndexName></VideoFrameEmbedding>
    <VideoTextEmbedding><Bucket>vector-bucket</Bucket><IndexName>video-text</IndexName></VideoTextEmbedding>
    <DocumentChunkEmbedding><Bucket>vector-bucket</Bucket><IndexName>document</IndexName></DocumentChunkEmbedding>
    <ObjectTagToMetadata>category</ObjectTagToMetadata>
    <UsermetaToMetadata>x-oss-meta-source</UsermetaToMetadata>
  </Destination>
  <DataPipelineError><ErrorMode>ignore</ErrorMode></DataPipelineError>
  <CreateTime>2026-08-12T08:00:00Z</CreateTime>
  <FutureField>ignored</FutureField>
</DataPipelineConfiguration>"#
}

#[tokio::test]
async fn get_data_pipeline_configuration_parses_both_modes() -> Result<()> {
    let (addr, server) = start_server(xml_response(vibestudio_get_response())).await?;
    let client = test_client(addr)?;
    let configuration = client.get_data_pipeline_configuration("media-pipeline").await?;
    let request = server.await??;

    assert_eq!(request.method, "POST");
    assert_eq!(
        request.target,
        "/?action=getDataPipelineConfiguration&dataPipeline&dataPipelineName=media-pipeline"
    );
    assert!(request.body.is_empty());

    assert_eq!(configuration.data_pipeline_name.as_deref(), Some("media-pipeline"));
    assert_eq!(configuration.status.as_deref(), Some("Running"));
    assert_eq!(configuration.phase.as_deref(), Some("IncrementalScanning"));
    assert_eq!(configuration.model_tier.as_deref(), Some("standard"));
    assert!(configuration.data_pipeline_embedding_configuration.is_none());

    let source = configuration.sources.first().expect("one source");
    assert_eq!(source.input_bucket, "source-bucket");
    assert_eq!(
        source
            .filter_configuration
            .as_ref()
            .expect("filter configuration")
            .object_media_types,
        vec!["image".to_string(), "video".to_string()]
    );

    let data_process = configuration
        .data_pipeline_data_process_configuration
        .as_ref()
        .expect("VibeStudio configuration");
    assert_eq!(data_process.search_mode, "balanced");
    let insights = data_process.insights.as_ref().expect("insights");
    assert_eq!(
        insights
            .image
            .as_ref()
            .and_then(|image| image.caption.as_ref())
            .and_then(|caption| caption.prompt.as_deref()),
        Some("Describe the image.")
    );
    let snapshot = insights
        .video
        .as_ref()
        .and_then(|video| video.frame_embedding.as_ref())
        .and_then(|frame| frame.snapshot.as_ref())
        .expect("snapshot");
    assert_eq!(snapshot.mode.as_deref(), Some("interval"));
    assert_eq!(snapshot.interval, Some(1.5));
    assert_eq!(snapshot.number, Some(10));

    let destination = configuration.destination.as_ref().expect("destination");
    assert_eq!(
        destination
            .image_embedding
            .as_ref()
            .map(|image| image.index_name.as_str()),
        Some("image")
    );
    assert_eq!(
        destination
            .document_chunk_embedding
            .as_ref()
            .map(|document| document.bucket.as_str()),
        Some("vector-bucket")
    );
    assert!(destination.vector_bucket_name.is_none());

    Ok(())
}

#[tokio::test]
async fn list_data_pipeline_configurations_wire_and_flexible_parse() -> Result<()> {
    let body = r#"<?xml version="1.0" encoding="UTF-8"?>
<ListDataPipelineConfigurationsResult>
  <DataPipelineConfigurations>
    <DataPipelineConfiguration>
      <DataPipelineName>pipeline-a</DataPipelineName>
      <Status>Paused</Status>
      <Sources><InputBucket>source-bucket</InputBucket><InputDataScope>Incremental</InputDataScope></Sources>
      <Destination><VectorBucketName>vector-bucket</VectorBucketName><VectorIndexNames>idx</VectorIndexNames></Destination>
    </DataPipelineConfiguration>
    <DataPipelineConfiguration>
      <DataPipelineName>pipeline-b</DataPipelineName>
      <Description>unknown response element is ignored</Description>
      <DataPipelineEmbeddingConfiguration>
        <EmbeddingProvider>bailian</EmbeddingProvider>
        <ApiKey>sk-****</ApiKey>
        <Model>qwen2.5-vl-embedding</Model>
      </DataPipelineEmbeddingConfiguration>
    </DataPipelineConfiguration>
  </DataPipelineConfigurations>
  <NextToken>next-token</NextToken>
</ListDataPipelineConfigurationsResult>"#;

    let (addr, server) = start_server(xml_response(body)).await?;
    let client = test_client(addr)?;
    let result = client
        .list_data_pipeline_configurations(Some(
            ListDataPipelineConfigurationsParams::new()
                .prefix("media/")
                .input_bucket("source-bucket")
                .max_results(50)
                .next_token("token"),
        ))
        .await?;
    let request = server.await??;

    assert_eq!(request.method, "POST");
    assert_eq!(
        request.target,
        "/?action=listDataPipelineConfigurations&dataPipeline&inputBucket=source-bucket\
         &maxResults=50&nextToken=token&prefix=media%2F"
            .replace("         ", "")
    );
    assert!(request.body.is_empty());
    assert_eq!(result.data_pipeline_configurations.len(), 2);
    assert_eq!(
        result.data_pipeline_configurations[0]
            .data_pipeline_name
            .as_deref(),
        Some("pipeline-a")
    );
    assert_eq!(result.data_pipeline_configurations[0].status.as_deref(), Some("Paused"));
    assert_eq!(
        result.data_pipeline_configurations[1]
            .data_pipeline_embedding_configuration
            .as_ref()
            .map(|config| config.api_key.as_str()),
        Some("sk-****")
    );
    assert_eq!(result.next_token.as_deref(), Some("next-token"));

    Ok(())
}

#[tokio::test]
async fn delete_pause_restart_data_pipeline_wire() -> Result<()> {
    let (addr, server) = start_server(empty_response()).await?;
    let client = test_client(addr)?;
    client.delete_data_pipeline_configuration("pipeline-a").await?;
    let request = server.await??;
    assert_eq!(request.method, "POST");
    assert_eq!(
        request.target,
        "/?action=deleteDataPipelineConfiguration&dataPipeline&dataPipelineName=pipeline-a"
    );
    assert!(request.body.is_empty());

    let (addr, server) = start_server(empty_response()).await?;
    let client = test_client(addr)?;
    client.pause_data_pipeline("pipeline-a").await?;
    let request = server.await??;
    assert_eq!(request.method, "POST");
    assert_eq!(
        request.target,
        "/?action=pauseDataPipeline&dataPipeline&dataPipelineName=pipeline-a"
    );

    let (addr, server) = start_server(empty_response()).await?;
    let client = test_client(addr)?;
    client.restart_data_pipeline("pipeline-a").await?;
    let request = server.await??;
    assert_eq!(request.method, "POST");
    assert_eq!(
        request.target,
        "/?action=restartDataPipeline&dataPipeline&dataPipelineName=pipeline-a"
    );

    Ok(())
}
