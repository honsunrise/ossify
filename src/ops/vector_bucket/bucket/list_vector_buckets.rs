//! ListVectorBuckets: list vector buckets in the current account/region.
//!
//! This is an account-level operation; the request targets the regional
//! `{region}.oss-vectors.aliyuncs.com` endpoint without a bucket in the host.
//!
//! Official document: <https://www.alibabacloud.com/help/en/oss/developer-reference/listvectorbuckets>

use std::future::Future;

use http::header::HeaderName;
use http::{HeaderMap, Method};
use serde::{Deserialize, Deserializer, Serialize};
use serde_with::skip_serializing_none;

use super::get_vector_bucket::VectorBucketInfo;
use crate::body::NoneBody;
use crate::error::Result;
use crate::response::JsonResponseProcessor;
use crate::{Client, OperationScope, Ops, Prepared, Request};

/// Query parameters for [`ListVectorBuckets`].
#[skip_serializing_none]
#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "kebab-case")]
pub struct ListVectorBucketsParams {
    pub prefix: Option<String>,
    pub marker: Option<String>,
    pub max_keys: Option<u32>,
    /// Restrict the result to a resource group. Sent as the
    /// `x-oss-resource-group-id` header, not as a query parameter.
    #[serde(skip)]
    pub resource_group_id: Option<String>,
}

impl ListVectorBucketsParams {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn prefix(mut self, prefix: impl Into<String>) -> Self {
        self.prefix = Some(prefix.into());
        self
    }

    pub fn marker(mut self, marker: impl Into<String>) -> Self {
        self.marker = Some(marker.into());
        self
    }

    pub fn max_keys(mut self, max_keys: u32) -> Self {
        self.max_keys = Some(max_keys);
        self
    }

    pub fn resource_group_id(mut self, resource_group_id: impl Into<String>) -> Self {
        self.resource_group_id = Some(resource_group_id.into());
        self
    }
}

/// Flat list result, matching the official Go and Python vector SDKs. The
/// service wraps these fields in a `ListAllMyBucketsResult` object on the
/// wire; [`Deserialize`] unwraps it so callers can access `buckets`
/// directly, just like the ordinary [`ListBuckets`](crate::ops::service::ListBuckets)
/// result.
#[derive(Debug, Clone, Default)]
pub struct ListVectorBucketsResult {
    pub prefix: Option<String>,
    pub marker: Option<String>,
    pub max_keys: Option<u32>,
    pub is_truncated: bool,
    pub next_marker: Option<String>,
    pub buckets: Vec<VectorBucketInfo>,
}

struct ListVectorBucketsPayload {
    prefix: Option<String>,
    marker: Option<String>,
    max_keys: Option<u32>,
    is_truncated: bool,
    next_marker: Option<String>,
    buckets: Vec<VectorBucketInfo>,
}

impl<'de> Deserialize<'de> for ListVectorBucketsPayload {
    fn deserialize<D>(deserializer: D) -> std::result::Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        #[derive(Deserialize)]
        #[serde(rename_all = "PascalCase")]
        struct Wire {
            prefix: Option<String>,
            marker: Option<String>,
            max_keys: Option<u32>,
            #[serde(default)]
            is_truncated: bool,
            next_marker: Option<String>,
            #[serde(default)]
            buckets: Vec<VectorBucketInfo>,
        }
        let wire = Wire::deserialize(crate::response::MapOnlyStructDeserializer(deserializer))?;
        Ok(Self {
            prefix: wire.prefix,
            marker: wire.marker,
            max_keys: wire.max_keys,
            is_truncated: wire.is_truncated,
            next_marker: wire.next_marker,
            buckets: wire.buckets,
        })
    }
}

#[derive(Deserialize)]
struct ListVectorBucketsEnvelope {
    #[serde(rename = "ListAllMyBucketsResult")]
    list_all_my_buckets_result: ListVectorBucketsPayload,
}

impl<'de> Deserialize<'de> for ListVectorBucketsResult {
    fn deserialize<D>(deserializer: D) -> std::result::Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        let ListVectorBucketsEnvelope {
            list_all_my_buckets_result,
        } = ListVectorBucketsEnvelope::deserialize(crate::response::MapOnlyStructDeserializer(deserializer))?;
        Ok(Self {
            prefix: list_all_my_buckets_result.prefix,
            marker: list_all_my_buckets_result.marker,
            max_keys: list_all_my_buckets_result.max_keys,
            is_truncated: list_all_my_buckets_result.is_truncated,
            next_marker: list_all_my_buckets_result.next_marker,
            buckets: list_all_my_buckets_result.buckets,
        })
    }
}

pub struct ListVectorBuckets {
    pub params: ListVectorBucketsParams,
}

impl Ops for ListVectorBuckets {
    type Response = JsonResponseProcessor<ListVectorBucketsResult>;
    type Body = NoneBody;
    type Query = ListVectorBucketsParams;

    const SCOPE: OperationScope = OperationScope::VectorService;

    fn prepare(self) -> Result<Prepared<ListVectorBucketsParams>> {
        let mut headers = HeaderMap::new();
        if let Some(resource_group_id) = self.params.resource_group_id.as_deref() {
            headers.insert(HeaderName::from_static("x-oss-resource-group-id"), resource_group_id.parse()?);
        }
        Ok(Prepared {
            method: Method::GET,
            headers: (!headers.is_empty()).then_some(headers),
            query: Some(self.params),
            ..Default::default()
        })
    }
}

pub trait ListVectorBucketsOps {
    /// List vector buckets belonging to the current account/region.
    ///
    /// Requires a regional endpoint (do not call on a bucket-scoped
    /// [`UrlStyle::CName`](crate::UrlStyle::CName) client).
    ///
    /// Official document: <https://www.alibabacloud.com/help/en/oss/developer-reference/listvectorbuckets>
    fn list_vector_buckets(
        &self,
        params: Option<ListVectorBucketsParams>,
    ) -> impl Future<Output = Result<ListVectorBucketsResult>>;
}

impl ListVectorBucketsOps for Client {
    async fn list_vector_buckets(
        &self,
        params: Option<ListVectorBucketsParams>,
    ) -> Result<ListVectorBucketsResult> {
        self.request(ListVectorBuckets {
            params: params.unwrap_or_default(),
        })
        .await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn params_serialize_defaults() {
        assert_eq!(crate::ser::to_string(&ListVectorBucketsParams::new()).unwrap(), "");
    }

    #[test]
    fn params_serialize_full() {
        let q = crate::ser::to_string(
            &ListVectorBucketsParams::new()
                .prefix("my")
                .marker("mybucket")
                .max_keys(10),
        )
        .unwrap();
        assert_eq!(q, "marker=mybucket&max-keys=10&prefix=my");
    }

    #[test]
    fn prepare_sends_resource_group_header() {
        let prepared = ListVectorBuckets {
            params: ListVectorBucketsParams::new().resource_group_id("rg-xyz"),
        }
        .prepare()
        .unwrap();
        assert_eq!(
            prepared
                .headers
                .as_ref()
                .unwrap()
                .get("x-oss-resource-group-id")
                .unwrap(),
            "rg-xyz"
        );
        assert_eq!(crate::ser::to_string(prepared.query.as_ref().unwrap()).unwrap(), "");
    }

    #[test]
    fn parse_response() {
        let json = r#"{
          "ListAllMyBucketsResult": {
            "Prefix": "my",
            "Marker": "mybucket",
            "MaxKeys": 10,
            "IsTruncated": true,
            "NextMarker": "mybucket10",
            "Buckets": [
              {
                "CreationDate": "2014-02-07T18:12:43.000Z",
                "ExtranetEndpoint": "cn-shanghai.oss-vectors.aliyuncs.com",
                "IntranetEndpoint": "cn-shanghai-internal.oss-vectors.aliyuncs.com",
                "Location": "oss-cn-shanghai",
                "Name": "acs:ossvector:cn-shanghai:103735**********:test-bucket-3",
                "Region": "cn-shanghai",
                "ResourceGroupId": "rg-xyz"
              }
            ]
          }
        }"#;
        let r: ListVectorBucketsResult = serde_json::from_str(json).unwrap();
        assert!(r.is_truncated);
        assert_eq!(r.next_marker.as_deref(), Some("mybucket10"));
        assert_eq!(r.buckets.len(), 1);
        assert_eq!(r.buckets[0].region.as_deref(), Some("cn-shanghai"));
        assert_eq!(r.buckets[0].resource_group_id.as_deref(), Some("rg-xyz"));
    }

    #[test]
    fn parse_response_empty() {
        let json = r#"{ "ListAllMyBucketsResult": { "Buckets": [] } }"#;
        let parsed: ListVectorBucketsResult = serde_json::from_str(json).unwrap();
        assert!(!parsed.is_truncated);
        assert!(parsed.buckets.is_empty());
    }
}
