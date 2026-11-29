//! GetObjectRetention: query the retention policy of an object version.
//!
//! `GET /ObjectName?retention[&versionId=<id>]`.
//!
//! The bucket must have object-level WORM enabled through
//! `PutBucketObjectWormConfiguration`.
//!
//! Official document: <https://www.alibabacloud.com/help/en/oss/developer-reference/getobjectretention>

use std::future::Future;

use http::Method;
use serde::Serialize;

use super::Retention;
use crate::body::NoneBody;
use crate::error::Result;
use crate::response::BodyResponseProcessor;
use crate::ser::OnlyKeyField;
use crate::{Client, Ops, Prepared, Request};

/// GetObjectRetention query parameters: `?retention[&versionId=<id>]`.
#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GetObjectRetentionParams {
    pub(crate) retention: OnlyKeyField,
    /// Object version to query. Defaults to the latest version when omitted.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub version_id: Option<String>,
}

impl GetObjectRetentionParams {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn version_id(mut self, version_id: impl Into<String>) -> Self {
        self.version_id = Some(version_id.into());
        self
    }
}

/// GetObjectRetention operation.
pub struct GetObjectRetention {
    pub object_key: String,
    pub params: GetObjectRetentionParams,
}

impl Ops for GetObjectRetention {
    type Response = BodyResponseProcessor<Retention>;
    type Body = NoneBody;
    type Query = GetObjectRetentionParams;

    fn prepare(self) -> Result<Prepared<GetObjectRetentionParams>> {
        Ok(Prepared {
            method: Method::GET,
            key: Some(self.object_key),
            query: Some(self.params),
            ..Default::default()
        })
    }
}

/// Trait for GetObjectRetention operations.
pub trait GetObjectRetentionOperations {
    /// Query the retention policy of an object version.
    ///
    /// If neither the object nor the bucket has a retention policy, OSS
    /// returns an empty [`Retention`] with both fields set to `None`.
    ///
    /// Official document: <https://www.alibabacloud.com/help/en/oss/developer-reference/getobjectretention>
    fn get_object_retention(
        &self,
        object_key: impl Into<String>,
        params: Option<GetObjectRetentionParams>,
    ) -> impl Future<Output = Result<Retention>>;
}

impl GetObjectRetentionOperations for Client {
    async fn get_object_retention(
        &self,
        object_key: impl Into<String>,
        params: Option<GetObjectRetentionParams>,
    ) -> Result<Retention> {
        self.request(GetObjectRetention {
            object_key: object_key.into(),
            params: params.unwrap_or_default(),
        })
        .await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ops::object::retention::ObjectRetentionMode;

    #[test]
    fn params_serialize_subresource() {
        let q = crate::ser::to_string(&GetObjectRetentionParams::default()).unwrap();
        assert_eq!(q, "retention");
    }

    #[test]
    fn params_serialize_version_id() {
        let q = crate::ser::to_string(&GetObjectRetentionParams::new().version_id("v1")).unwrap();
        assert_eq!(q, "retention&versionId=v1");
    }

    #[test]
    fn params_percent_encode_version_id() {
        // Version IDs are Base64-like and commonly contain '+', '/', and '='.
        let q = crate::ser::to_string(&GetObjectRetentionParams::new().version_id("CAEQ+/=")).unwrap();
        assert_eq!(q, "retention&versionId=CAEQ%2B%2F%3D");
    }

    #[test]
    fn prepared_uses_get_and_object_key() {
        let prepared = GetObjectRetention {
            object_key: "dir/example object.txt".into(),
            params: GetObjectRetentionParams::default(),
        }
        .prepare()
        .unwrap();
        assert_eq!(prepared.method, Method::GET);
        assert_eq!(prepared.key.as_deref(), Some("dir/example object.txt"));
        assert!(prepared.body.is_none());
        assert!(prepared.headers.is_none());
    }

    #[test]
    fn parse_retention_response() {
        let xml = r#"<?xml version="1.0" encoding="UTF-8"?>
<Retention>
  <Mode>COMPLIANCE</Mode>
  <RetainUntilDate>2026-10-11T00:00:00.000Z</RetainUntilDate>
</Retention>"#;
        let parsed: Retention = quick_xml::de::from_str(xml).unwrap();
        assert_eq!(parsed.mode, Some(ObjectRetentionMode::Compliance));
        assert_eq!(parsed.retain_until_date.as_deref(), Some("2026-10-11T00:00:00.000Z"));
    }
}
