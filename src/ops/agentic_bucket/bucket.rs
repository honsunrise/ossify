//! Agentic Bucket lifecycle and Bucket Space listing.
//!
//! All operations in this module except [`ListAgenticBuckets`] use the
//! bucket-level Host and therefore require the client to be configured with
//! the complete Agentic Bucket name
//! `{prefix}-{uid}-{region}-ab-apsr`. `ListAgenticBuckets` is account/regional
//! and ignores the configured bucket.
//!
//! Official documents:
//! - <https://help.aliyun.com/zh/oss/developer-reference/apis-for-oss-agentic-bucket>
//! - <https://help.aliyun.com/zh/oss/developer-reference/createagenticbucket>
//! - <https://help.aliyun.com/zh/oss/developer-reference/getagenticbucket>
//! - <https://help.aliyun.com/zh/oss/developer-reference/listagenticbuckets>
//! - <https://help.aliyun.com/zh/oss/developer-reference/putagenticbucketstatus>
//! - <https://help.aliyun.com/zh/oss/developer-reference/deleteagenticbucket>
//! - <https://help.aliyun.com/zh/oss/developer-reference/listbucketspaces>

use std::future::Future;

use http::Method;
use serde::{Deserialize, Deserializer, Serialize};
use serde_with::skip_serializing_none;

use super::common::{
    AgenticBucketParams,
    AgenticBucketStatus,
    PutAgenticBucketStatusParams,
    empty_string_as_none,
};
use crate::body::{NoneBody, XMLBody};
use crate::error::Result;
use crate::ops::Owner;
use crate::ops::bucket::{ApplyServerSideEncryptionByDefault, ServerSideEncryptionRule};
use crate::ops::common::{DataRedundancyType, StorageClass};
use crate::response::{EmptyResponseProcessor, XmlResponseProcessor, XmlRoot};
use crate::ser::OnlyKeyField;
use crate::{Client, OperationScope, Ops, Prepared, Request};

/// Request body for [`CreateAgenticBucket`]. An empty body (or omitted
/// fields) selects the service defaults: `Standard` storage and `LRS`
/// redundancy.
///
/// Official document: <https://help.aliyun.com/zh/oss/developer-reference/createagenticbucket>
#[skip_serializing_none]
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename = "CreateAgenticBucketConfiguration", rename_all = "PascalCase")]
pub struct CreateAgenticBucketConfiguration {
    /// `Standard`, `IA`, or `Archive`. Default: `Standard`.
    pub storage_class: Option<StorageClass>,
    /// `LRS` or `ZRS`. Default: `LRS`.
    pub data_redundancy_type: Option<DataRedundancyType>,
}

/// The `CreateAgenticBucket` operation (`PUT /?agenticBucket`).
pub struct CreateAgenticBucket {
    pub config: CreateAgenticBucketConfiguration,
}

impl Ops for CreateAgenticBucket {
    type Response = EmptyResponseProcessor;
    type Body = XMLBody<CreateAgenticBucketConfiguration>;
    type Query = AgenticBucketParams;

    fn prepare(self) -> Result<Prepared<AgenticBucketParams, CreateAgenticBucketConfiguration>> {
        Ok(Prepared {
            method: Method::PUT,
            query: Some(AgenticBucketParams::default()),
            body: Some(self.config),
            ..Default::default()
        })
    }
}

pub trait CreateAgenticBucketOps {
    /// Create an Agentic Bucket in the configured region.
    ///
    /// The client bucket must be the complete name
    /// `{prefix}-{uid}-{region}-ab-apsr`. Pass `None` to use the service
    /// defaults for storage class and redundancy.
    ///
    /// Official document: <https://help.aliyun.com/zh/oss/developer-reference/createagenticbucket>
    fn create_agentic_bucket(
        &self,
        config: Option<CreateAgenticBucketConfiguration>,
    ) -> impl Future<Output = Result<()>>;
}

impl CreateAgenticBucketOps for Client {
    async fn create_agentic_bucket(&self, config: Option<CreateAgenticBucketConfiguration>) -> Result<()> {
        self.request(CreateAgenticBucket {
            config: config.unwrap_or_default(),
        })
        .await
    }
}

/// Template configuration and metadata returned by [`GetAgenticBucket`].
///
/// The ACL, encryption, versioning, Block Public Access, and policy fields are
/// the defaults inherited by *future* Bucket Spaces; they do not affect
/// existing spaces.
///
/// Official document: <https://help.aliyun.com/zh/oss/developer-reference/getagenticbucket>
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename = "AgenticBucketInfo", rename_all = "PascalCase")]
pub struct AgenticBucketInfo {
    /// Complete Agentic Bucket name.
    #[serde(default)]
    pub name: String,
    /// Owning Alibaba Cloud account UID (a bare string on the wire).
    #[serde(default)]
    pub owner: String,
    #[serde(default)]
    pub region: String,
    #[serde(default)]
    pub storage_class: String,
    #[serde(default)]
    pub data_redundancy_type: String,
    /// `Enabled` or `Disabled`.
    #[serde(default)]
    pub status: String,
    /// The service may return this additional resource-type field.
    #[serde(default)]
    pub bucket_resource_type: Option<String>,
    /// ISO-8601 creation time.
    #[serde(default)]
    pub create_time: String,
    /// `private`, `public-read`, or `public-read-write`.
    #[serde(rename = "ACL", alias = "Acl", default)]
    pub acl: String,
    /// String `true`/`false`, matching the REST schema.
    #[serde(default)]
    pub public_access_block: String,
    /// Empty node when no default encryption is configured. The classic
    /// [`ServerSideEncryptionRule`] requires its inner container, so an empty
    /// `<ServerSideEncryptionRule/>` is mapped to `None` here.
    #[serde(default, deserialize_with = "deserialize_optional_encryption_rule")]
    pub server_side_encryption_rule: Option<ServerSideEncryptionRule>,
    /// `Enabled` or `Disabled` for the template setting.
    #[serde(default)]
    pub versioning: String,
    /// Default policy document; empty when no policy is configured.
    #[serde(default)]
    pub bucket_policy: String,
}

impl XmlRoot for AgenticBucketInfo {
    const ROOT_TAG: &'static str = "AgenticBucketInfo";
}

fn deserialize_optional_encryption_rule<'de, D>(
    deserializer: D,
) -> std::result::Result<Option<ServerSideEncryptionRule>, D::Error>
where
    D: Deserializer<'de>,
{
    #[derive(Deserialize)]
    #[serde(rename_all = "PascalCase")]
    struct FlexibleRule {
        #[serde(default)]
        apply_server_side_encryption_by_default: Option<ApplyServerSideEncryptionByDefault>,
    }

    let rule = FlexibleRule::deserialize(deserializer)?;
    Ok(rule
        .apply_server_side_encryption_by_default
        .map(|apply_server_side_encryption_by_default| ServerSideEncryptionRule {
            apply_server_side_encryption_by_default,
        }))
}

/// The `GetAgenticBucket` operation (`GET /?agenticBucket`).
pub struct GetAgenticBucket;

impl Ops for GetAgenticBucket {
    type Response = XmlResponseProcessor<AgenticBucketInfo>;
    type Body = NoneBody;
    type Query = AgenticBucketParams;

    fn prepare(self) -> Result<Prepared<AgenticBucketParams>> {
        Ok(Prepared {
            method: Method::GET,
            query: Some(AgenticBucketParams::default()),
            ..Default::default()
        })
    }
}

pub trait GetAgenticBucketOps {
    /// Fetch the Agentic Bucket metadata and its Bucket Space template
    /// configuration.
    ///
    /// Official document: <https://help.aliyun.com/zh/oss/developer-reference/getagenticbucket>
    fn get_agentic_bucket(&self) -> impl Future<Output = Result<AgenticBucketInfo>>;
}

impl GetAgenticBucketOps for Client {
    async fn get_agentic_bucket(&self) -> Result<AgenticBucketInfo> {
        self.request(GetAgenticBucket).await
    }
}

/// Query parameters for [`ListAgenticBuckets`].
///
/// This is a region-level request (`Host: oss-{region}.aliyuncs.com`) and does
/// not carry a bucket.
#[skip_serializing_none]
#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "kebab-case")]
pub struct ListAgenticBucketsParams {
    #[serde(rename = "agenticBucket")]
    agentic_bucket: OnlyKeyField,
    /// Token returned as `NextContinuationToken` by the previous page.
    pub continuation_token: Option<String>,
    /// Maximum number of Agentic Buckets in this page. Default: 100.
    pub max_keys: Option<u32>,
}

impl ListAgenticBucketsParams {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn continuation_token(mut self, token: impl Into<String>) -> Self {
        self.continuation_token = Some(token.into());
        self
    }

    pub fn max_keys(mut self, max_keys: u32) -> Self {
        self.max_keys = Some(max_keys);
        self
    }
}

/// Summary of one Agentic Bucket in [`ListAgenticBucketsResult`].
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct AgenticBucketSummary {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub storage_class: String,
    #[serde(default)]
    pub data_redundancy_type: String,
    #[serde(default)]
    pub create_time: String,
}

fn unwrap_agentic_buckets<'de, D>(deserializer: D) -> std::result::Result<Vec<AgenticBucketSummary>, D::Error>
where
    D: Deserializer<'de>,
{
    #[derive(Deserialize)]
    #[serde(rename_all = "PascalCase")]
    struct AgenticBuckets {
        #[serde(rename = "AgenticBucket", default)]
        buckets: Vec<AgenticBucketSummary>,
    }

    Ok(Vec::<AgenticBuckets>::deserialize(deserializer)?
        .into_iter()
        .flat_map(|wrapper| wrapper.buckets)
        .collect())
}

/// Response for [`ListAgenticBuckets`].
///
/// Official document: <https://help.aliyun.com/zh/oss/developer-reference/listagenticbuckets>
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename = "ListAgenticBucketsResult", rename_all = "PascalCase")]
pub struct ListAgenticBucketsResult {
    #[serde(default)]
    pub region: Option<String>,
    /// Owning account UID (a bare string on the wire).
    #[serde(default)]
    pub owner: Option<String>,
    #[serde(default, deserialize_with = "empty_string_as_none")]
    pub continuation_token: Option<String>,
    /// Present only when `is_truncated` is true.
    #[serde(default, deserialize_with = "empty_string_as_none")]
    pub next_continuation_token: Option<String>,
    #[serde(default)]
    pub is_truncated: bool,
    #[serde(default, deserialize_with = "unwrap_agentic_buckets")]
    pub agentic_buckets: Vec<AgenticBucketSummary>,
}

impl XmlRoot for ListAgenticBucketsResult {
    const ROOT_TAG: &'static str = "ListAgenticBucketsResult";
}

/// The `ListAgenticBuckets` operation (`GET /?agenticBucket` on the regional
/// host).
pub struct ListAgenticBuckets {
    pub params: ListAgenticBucketsParams,
}

impl Ops for ListAgenticBuckets {
    type Response = XmlResponseProcessor<ListAgenticBucketsResult>;
    type Body = NoneBody;
    type Query = ListAgenticBucketsParams;

    const SCOPE: OperationScope = OperationScope::Service;

    fn prepare(self) -> Result<Prepared<ListAgenticBucketsParams>> {
        Ok(Prepared {
            method: Method::GET,
            query: Some(self.params),
            ..Default::default()
        })
    }
}

pub trait ListAgenticBucketsOps {
    /// List the Agentic Buckets that belong to the current account in the
    /// configured region.
    ///
    /// Official document: <https://help.aliyun.com/zh/oss/developer-reference/listagenticbuckets>
    fn list_agentic_buckets(
        &self,
        params: Option<ListAgenticBucketsParams>,
    ) -> impl Future<Output = Result<ListAgenticBucketsResult>>;
}

impl ListAgenticBucketsOps for Client {
    async fn list_agentic_buckets(
        &self,
        params: Option<ListAgenticBucketsParams>,
    ) -> Result<ListAgenticBucketsResult> {
        self.request(ListAgenticBuckets {
            params: params.unwrap_or_default(),
        })
        .await
    }
}

/// The `DeleteAgenticBucket` operation (`DELETE /?agenticBucket`).
///
/// Two-step deletion: first set the status to `Disabled` with
/// [`PutAgenticBucketStatus`], then delete after the service reports the
/// bucket is ready and all Bucket Spaces are gone.
pub struct DeleteAgenticBucket;

impl Ops for DeleteAgenticBucket {
    type Response = EmptyResponseProcessor;
    type Body = NoneBody;
    type Query = AgenticBucketParams;

    fn prepare(self) -> Result<Prepared<AgenticBucketParams>> {
        Ok(Prepared {
            method: Method::DELETE,
            query: Some(AgenticBucketParams::default()),
            ..Default::default()
        })
    }
}

pub trait DeleteAgenticBucketOps {
    /// Delete the Agentic Bucket. The service returns 409
    /// `AgenticBucketNotDisabled`, `AgenticBucketNotReady`, or
    /// `AgenticBucketNotEmpty` while the two-step deletion is not ready.
    ///
    /// Official document: <https://help.aliyun.com/zh/oss/developer-reference/deleteagenticbucket>
    fn delete_agentic_bucket(&self) -> impl Future<Output = Result<()>>;
}

impl DeleteAgenticBucketOps for Client {
    async fn delete_agentic_bucket(&self) -> Result<()> {
        self.request(DeleteAgenticBucket).await
    }
}

/// The `PutAgenticBucketStatus` operation
/// (`PUT /?agenticBucket&status=Enabled|Disabled`).
pub struct PutAgenticBucketStatus {
    pub status: AgenticBucketStatus,
}

impl Ops for PutAgenticBucketStatus {
    type Response = EmptyResponseProcessor;
    type Body = NoneBody;
    type Query = PutAgenticBucketStatusParams;

    fn prepare(self) -> Result<Prepared<PutAgenticBucketStatusParams>> {
        Ok(Prepared {
            method: Method::PUT,
            query: Some(PutAgenticBucketStatusParams::new(self.status)),
            ..Default::default()
        })
    }
}

pub trait PutAgenticBucketStatusOps {
    /// Enable or disable the Agentic Bucket. Disabling is required before
    /// deletion and prevents creation of new Bucket Spaces.
    ///
    /// Official document: <https://help.aliyun.com/zh/oss/developer-reference/putagenticbucketstatus>
    fn put_agentic_bucket_status(&self, status: AgenticBucketStatus) -> impl Future<Output = Result<()>>;
}

impl PutAgenticBucketStatusOps for Client {
    async fn put_agentic_bucket_status(&self, status: AgenticBucketStatus) -> Result<()> {
        self.request(PutAgenticBucketStatus { status }).await
    }
}

/// Query parameters for [`ListBucketSpaces`].
#[skip_serializing_none]
#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "kebab-case")]
pub struct ListBucketSpacesParams {
    #[serde(rename = "agenticBucket")]
    agentic_bucket: OnlyKeyField,
    #[serde(rename = "bucketSpace")]
    bucket_space: OnlyKeyField,
    pub prefix: Option<String>,
    pub continuation_token: Option<String>,
    /// Ignored by the service when `continuation_token` is also present.
    pub start_after: Option<String>,
    /// Maximum number of Bucket Spaces in this page. Default: 100.
    pub max_keys: Option<u32>,
}

impl ListBucketSpacesParams {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn prefix(mut self, prefix: impl Into<String>) -> Self {
        self.prefix = Some(prefix.into());
        self
    }

    pub fn continuation_token(mut self, token: impl Into<String>) -> Self {
        self.continuation_token = Some(token.into());
        self
    }

    pub fn start_after(mut self, name: impl Into<String>) -> Self {
        self.start_after = Some(name.into());
        self
    }

    pub fn max_keys(mut self, max_keys: u32) -> Self {
        self.max_keys = Some(max_keys);
        self
    }
}

/// Summary of one Bucket Space in [`ListBucketSpacesResult`].
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct BucketSpaceSummary {
    /// Complete Bucket Space name (`{prefix}-{uid}-{region}-bs-apsr`).
    #[serde(default)]
    pub name: String,
    /// Location in `oss-{region}` form.
    #[serde(default)]
    pub location: String,
    #[serde(default)]
    pub creation_date: String,
    #[serde(default)]
    pub storage_class: String,
}

fn unwrap_bucket_spaces<'de, D>(deserializer: D) -> std::result::Result<Vec<BucketSpaceSummary>, D::Error>
where
    D: Deserializer<'de>,
{
    #[derive(Deserialize)]
    #[serde(rename_all = "PascalCase")]
    struct BucketSpaces {
        #[serde(rename = "BucketSpace", default)]
        spaces: Vec<BucketSpaceSummary>,
    }

    Ok(Vec::<BucketSpaces>::deserialize(deserializer)?
        .into_iter()
        .flat_map(|wrapper| wrapper.spaces)
        .collect())
}

/// Response for [`ListBucketSpaces`].
///
/// Official document: <https://help.aliyun.com/zh/oss/developer-reference/listbucketspaces>
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename = "ListBucketSpacesResult", rename_all = "PascalCase")]
pub struct ListBucketSpacesResult {
    #[serde(default)]
    pub owner: Owner,
    #[serde(default, deserialize_with = "unwrap_bucket_spaces")]
    pub bucket_spaces: Vec<BucketSpaceSummary>,
    #[serde(default)]
    pub prefix: Option<String>,
    #[serde(default)]
    pub max_keys: Option<u32>,
    #[serde(default, deserialize_with = "empty_string_as_none")]
    pub continuation_token: Option<String>,
    #[serde(default, deserialize_with = "empty_string_as_none")]
    pub next_continuation_token: Option<String>,
    /// The service may echo this even though it is not in the primary schema.
    #[serde(default)]
    pub start_after: Option<String>,
    #[serde(default)]
    pub is_truncated: bool,
}

impl XmlRoot for ListBucketSpacesResult {
    const ROOT_TAG: &'static str = "ListBucketSpacesResult";
}

/// The `ListBucketSpaces` operation (`GET /?agenticBucket&bucketSpace`).
pub struct ListBucketSpaces {
    pub params: ListBucketSpacesParams,
}

impl Ops for ListBucketSpaces {
    type Response = XmlResponseProcessor<ListBucketSpacesResult>;
    type Body = NoneBody;
    type Query = ListBucketSpacesParams;

    fn prepare(self) -> Result<Prepared<ListBucketSpacesParams>> {
        Ok(Prepared {
            method: Method::GET,
            query: Some(self.params),
            ..Default::default()
        })
    }
}

pub trait ListBucketSpacesOps {
    /// List the Bucket Spaces owned by the configured Agentic Bucket.
    ///
    /// Official document: <https://help.aliyun.com/zh/oss/developer-reference/listbucketspaces>
    fn list_bucket_spaces(
        &self,
        params: Option<ListBucketSpacesParams>,
    ) -> impl Future<Output = Result<ListBucketSpacesResult>>;
}

impl ListBucketSpacesOps for Client {
    async fn list_bucket_spaces(
        &self,
        params: Option<ListBucketSpacesParams>,
    ) -> Result<ListBucketSpacesResult> {
        self.request(ListBucketSpaces {
            params: params.unwrap_or_default(),
        })
        .await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_agentic_bucket_info_uppercase_acl_element() {
        let xml = r#"<AgenticBucketInfo>
  <Name>demo-123-cn-hangzhou-ab-apsr</Name>
  <ACL>public-read</ACL>
</AgenticBucketInfo>"#;
        let parsed: AgenticBucketInfo = quick_xml::de::from_str(xml).unwrap();
        assert_eq!(parsed.acl, "public-read");
    }
}
