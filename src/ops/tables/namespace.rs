//! Namespace operations for OSS Tables.
//!
//! Namespaces are the second level of the Table Bucket > Namespace > Table
//! hierarchy. Every request is scoped to a Table Bucket ARN, which is both
//! signed as the bucket and encoded as a single path segment.
//!
//! Official documents:
//! - <https://help.aliyun.com/zh/oss/developer-reference/about-namespace-operations>
//! - <https://help.aliyun.com/zh/oss/developer-reference/createnamespace>
//! - <https://help.aliyun.com/zh/oss/developer-reference/getnamespace>
//! - <https://help.aliyun.com/zh/oss/developer-reference/listnamespaces>
//! - <https://help.aliyun.com/zh/oss/developer-reference/deletenamespace>

use std::future::Future;

use http::Method;
use serde::Serialize;
use serde_with::skip_serializing_none;

use crate::Client;
use crate::error::Result;
use crate::response::{EmptyResponseProcessor, JsonResponseProcessor};

crate::map_only_json_struct! {
    /// Summary information returned by `GetNamespace` and `ListNamespaces`.
    ///
    /// Wire fields: `namespace`, `namespaceId`, `tableBucketId`,
    /// `ownerAccountId`, `createdAt`, `createdBy`.
    #[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
    #[serde(rename_all = "camelCase")]
    pub struct NamespaceSummary {
        /// Namespace path. OSS Tables currently supports a single element.
        #[serde(default)]
        pub namespace: Vec<String>,
        /// Stable Namespace identifier (UUID).
        pub namespace_id: String,
        /// Identifier of the Table Bucket that contains this namespace.
        pub table_bucket_id: String,
        /// Alibaba Cloud account ID of the owner.
        pub owner_account_id: String,
        /// Creation time in ISO 8601 format.
        pub created_at: String,
        /// Alibaba Cloud account ID of the creator.
        pub created_by: String,
    }
}

crate::map_only_json_struct! {
    /// Response body of `CreateNamespace`.
    #[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
    #[serde(rename_all = "camelCase")]
    pub struct CreateNamespaceResult {
        /// Namespace path that was created.
        #[serde(default)]
        pub namespace: Vec<String>,
        /// ARN of the containing Table Bucket. The wire field capitalizes `ARN`.
        #[serde(rename = "tableBucketARN")]
        pub table_bucket_arn: String,
    }
}

/// Query parameters of `ListNamespaces`.
#[skip_serializing_none]
#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ListNamespacesParams {
    /// Continuation token returned by a previous `ListNamespaces` call.
    pub continuation_token: Option<String>,
    /// Maximum number of namespaces to return, between 1 and 1000. The
    /// service default is 1000.
    pub max_namespaces: Option<u32>,
    /// Return only namespaces whose names start with this prefix.
    pub prefix: Option<String>,
}

impl ListNamespacesParams {
    /// Create empty query parameters.
    pub fn new() -> Self {
        Self::default()
    }

    /// Continue a previous listing.
    pub fn continuation_token(mut self, continuation_token: impl Into<String>) -> Self {
        self.continuation_token = Some(continuation_token.into());
        self
    }

    /// Limit the number of returned namespaces (1-1000).
    pub fn max_namespaces(mut self, max_namespaces: u32) -> Self {
        self.max_namespaces = Some(max_namespaces);
        self
    }

    /// Filter namespaces by name prefix.
    pub fn prefix(mut self, prefix: impl Into<String>) -> Self {
        self.prefix = Some(prefix.into());
        self
    }
}

crate::map_only_json_struct! {
    /// Response body of `ListNamespaces`.
    #[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
    #[serde(rename_all = "camelCase")]
    pub struct ListNamespacesResult {
        /// Namespaces in the current page.
        #[serde(deserialize_with = "crate::response::deserialize_null_default")]
        pub namespaces: Vec<NamespaceSummary>,
        /// Token for the next page; absent when the listing is complete.
        pub continuation_token: Option<String>,
    }
}

#[derive(Serialize)]
struct CreateNamespaceBody {
    namespace: Vec<String>,
}

/// Operations on OSS Tables namespaces.
///
/// All methods are implemented on [`Client`] and send requests to the
/// `osstables` endpoint of the client's region.
pub trait NamespaceOperations {
    /// Create a namespace (`PUT /namespaces/{tableBucketARN}`).
    ///
    /// `namespace` is the wire-format path list; OSS Tables currently accepts
    /// exactly one element. Names are 1-255 characters of lowercase letters,
    /// digits and underscores, must not start or end with an underscore, and
    /// must not use the `oss`, `acs`, `aliyun`, `alibaba` or `aws` prefixes.
    ///
    /// Official document: <https://help.aliyun.com/zh/oss/developer-reference/createnamespace>
    fn create_namespace(
        &self,
        table_bucket_arn: &str,
        namespace: Vec<String>,
    ) -> impl Future<Output = Result<CreateNamespaceResult>>;

    /// Get namespace details
    /// (`GET /namespaces/{tableBucketARN}/{namespace}`).
    ///
    /// Official document: <https://help.aliyun.com/zh/oss/developer-reference/getnamespace>
    fn get_namespace(
        &self,
        table_bucket_arn: &str,
        namespace: &str,
    ) -> impl Future<Output = Result<NamespaceSummary>>;

    /// List namespaces in a Table Bucket
    /// (`GET /namespaces/{tableBucketARN}?prefix=&continuationToken=&maxNamespaces=`).
    ///
    /// Pass `None` for the service defaults (up to 1000 namespaces per page).
    /// When the response contains a
    /// [`continuation_token`](ListNamespacesResult::continuation_token), pass
    /// it to [`ListNamespacesParams::continuation_token`] to fetch the next
    /// page.
    ///
    /// Official document: <https://help.aliyun.com/zh/oss/developer-reference/listnamespaces>
    fn list_namespaces(
        &self,
        table_bucket_arn: &str,
        params: Option<ListNamespacesParams>,
    ) -> impl Future<Output = Result<ListNamespacesResult>>;

    /// Delete a namespace
    /// (`DELETE /namespaces/{tableBucketARN}/{namespace}`).
    ///
    /// The namespace must not contain any tables. Deletion is irreversible.
    ///
    /// Official document: <https://help.aliyun.com/zh/oss/developer-reference/deletenamespace>
    fn delete_namespace(&self, table_bucket_arn: &str, namespace: &str) -> impl Future<Output = Result<()>>;
}

impl NamespaceOperations for Client {
    async fn create_namespace(
        &self,
        table_bucket_arn: &str,
        namespace: Vec<String>,
    ) -> Result<CreateNamespaceResult> {
        let body = CreateNamespaceBody { namespace };
        super::send::<JsonResponseProcessor<CreateNamespaceResult>, (), _>(
            self,
            Method::PUT,
            Some(table_bucket_arn),
            &["namespaces", table_bucket_arn],
            None,
            Some(&body),
        )
        .await
    }

    async fn get_namespace(&self, table_bucket_arn: &str, namespace: &str) -> Result<NamespaceSummary> {
        super::send::<JsonResponseProcessor<NamespaceSummary>, (), ()>(
            self,
            Method::GET,
            Some(table_bucket_arn),
            &["namespaces", table_bucket_arn, namespace],
            None,
            None,
        )
        .await
    }

    async fn list_namespaces(
        &self,
        table_bucket_arn: &str,
        params: Option<ListNamespacesParams>,
    ) -> Result<ListNamespacesResult> {
        let params = params.unwrap_or_default();
        super::send::<JsonResponseProcessor<ListNamespacesResult>, _, ()>(
            self,
            Method::GET,
            Some(table_bucket_arn),
            &["namespaces", table_bucket_arn],
            Some(&params),
            None,
        )
        .await
    }

    async fn delete_namespace(&self, table_bucket_arn: &str, namespace: &str) -> Result<()> {
        super::send::<EmptyResponseProcessor, (), ()>(
            self,
            Method::DELETE,
            Some(table_bucket_arn),
            &["namespaces", table_bucket_arn, namespace],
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
    fn create_namespace_body_serializes_namespace_array() {
        let body = CreateNamespaceBody {
            namespace: vec!["my_namespace".to_string()],
        };
        assert_eq!(serde_json::to_string(&body).unwrap(), r#"{"namespace":["my_namespace"]}"#);
    }

    #[test]
    fn create_namespace_result_parses_capitalized_arn_field() {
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
    fn namespace_summary_parses_all_fields() {
        let json = r#"{
          "namespace": ["my_namespace"],
          "namespaceId": "26104520-f117-401a-9c09-94b031352251",
          "tableBucketId": "9cd83fc6-5f1b-420f-b1e0-f77024b7c225",
          "ownerAccountId": "1234567890",
          "createdAt": "2026-01-01T00:00:00.000000+00:00",
          "createdBy": "1234567890"
        }"#;
        let parsed: NamespaceSummary = serde_json::from_str(json).unwrap();
        assert_eq!(parsed.namespace, ["my_namespace"]);
        assert_eq!(parsed.namespace_id, "26104520-f117-401a-9c09-94b031352251");
        assert_eq!(parsed.table_bucket_id, "9cd83fc6-5f1b-420f-b1e0-f77024b7c225");
        assert_eq!(parsed.owner_account_id, "1234567890");
        assert_eq!(parsed.created_by, "1234567890");
    }

    #[test]
    fn list_namespaces_query_serializes_wire_names() {
        let params = ListNamespacesParams {
            continuation_token: Some("next".to_string()),
            max_namespaces: Some(10),
            prefix: Some("my_".to_string()),
        };
        assert_eq!(
            crate::ser::to_string(&params).unwrap(),
            "continuationToken=next&maxNamespaces=10&prefix=my_"
        );
    }

    #[test]
    fn list_namespaces_query_omits_absent_fields() {
        assert_eq!(crate::ser::to_string(&ListNamespacesParams::default()).unwrap(), "");
    }

    #[test]
    fn list_namespaces_result_parses_page_and_continuation_token() {
        let json = r#"{
          "namespaces": [{
            "namespace": ["my_namespace"],
            "namespaceId": "id",
            "tableBucketId": "bucket-id",
            "ownerAccountId": "1234567890",
            "createdAt": "2026-01-01T00:00:00.000000+00:00",
            "createdBy": "1234567890"
          }],
          "continuationToken": "xxx"
        }"#;
        let parsed: ListNamespacesResult = serde_json::from_str(json).unwrap();
        assert_eq!(parsed.namespaces.len(), 1);
        assert_eq!(parsed.continuation_token.as_deref(), Some("xxx"));

        let empty: ListNamespacesResult = serde_json::from_str(r#"{"namespaces":[]}"#).unwrap();
        assert!(empty.namespaces.is_empty());
        assert!(empty.continuation_token.is_none());
    }
}
