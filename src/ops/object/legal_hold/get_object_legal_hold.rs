//! GetObjectLegalHold: query the legal hold status of an object version.
//!
//! `GET /ObjectName?legalHold[&versionId=<id>]` (note the capital `H` in the
//! sub-resource name).
//!
//! OSS does not publish a dedicated help-center page for this operation; the
//! protocol follows the OSS OpenAPI definition:
//! <https://api.alibabacloud.com/document/Oss/2019-05-17/GetObjectLegalHold>

use std::future::Future;

use http::Method;
use serde::Serialize;

use super::LegalHold;
use crate::body::NoneBody;
use crate::error::Result;
use crate::response::BodyResponseProcessor;
use crate::ser::OnlyKeyField;
use crate::{Client, Ops, Prepared, Request};

/// GetObjectLegalHold query parameters: `?legalHold[&versionId=<id>]`.
#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GetObjectLegalHoldParams {
    pub(crate) legal_hold: OnlyKeyField,
    /// Object version to query. Defaults to the latest version when omitted.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub version_id: Option<String>,
}

impl GetObjectLegalHoldParams {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn version_id(mut self, version_id: impl Into<String>) -> Self {
        self.version_id = Some(version_id.into());
        self
    }
}

/// GetObjectLegalHold operation.
pub struct GetObjectLegalHold {
    pub object_key: String,
    pub params: GetObjectLegalHoldParams,
}

impl Ops for GetObjectLegalHold {
    type Response = BodyResponseProcessor<LegalHold>;
    type Body = NoneBody;
    type Query = GetObjectLegalHoldParams;

    fn prepare(self) -> Result<Prepared<GetObjectLegalHoldParams>> {
        Ok(Prepared {
            method: Method::GET,
            key: Some(self.object_key),
            query: Some(self.params),
            ..Default::default()
        })
    }
}

/// Trait for GetObjectLegalHold operations.
pub trait GetObjectLegalHoldOperations {
    /// Query whether an object version is under legal hold.
    ///
    /// The bucket must have object-level WORM enabled.
    ///
    /// OSS OpenAPI definition:
    /// <https://api.alibabacloud.com/document/Oss/2019-05-17/GetObjectLegalHold>
    fn get_object_legal_hold(
        &self,
        object_key: impl Into<String>,
        params: Option<GetObjectLegalHoldParams>,
    ) -> impl Future<Output = Result<LegalHold>>;
}

impl GetObjectLegalHoldOperations for Client {
    async fn get_object_legal_hold(
        &self,
        object_key: impl Into<String>,
        params: Option<GetObjectLegalHoldParams>,
    ) -> Result<LegalHold> {
        self.request(GetObjectLegalHold {
            object_key: object_key.into(),
            params: params.unwrap_or_default(),
        })
        .await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ops::object::legal_hold::ObjectLegalHoldStatus;

    #[test]
    fn params_serialize_subresource() {
        let q = crate::ser::to_string(&GetObjectLegalHoldParams::default()).unwrap();
        assert_eq!(q, "legalHold");
    }

    #[test]
    fn params_serialize_version_id() {
        let q = crate::ser::to_string(&GetObjectLegalHoldParams::new().version_id("v1")).unwrap();
        assert_eq!(q, "legalHold&versionId=v1");
    }

    #[test]
    fn prepared_uses_get_and_object_key() {
        let prepared = GetObjectLegalHold {
            object_key: "exampleobject".into(),
            params: GetObjectLegalHoldParams::default(),
        }
        .prepare()
        .unwrap();
        assert_eq!(prepared.method, Method::GET);
        assert_eq!(prepared.key.as_deref(), Some("exampleobject"));
        assert!(prepared.body.is_none());
        assert!(prepared.headers.is_none());
    }

    #[test]
    fn parse_legal_hold_response() {
        let xml = "<LegalHold><Status>OFF</Status></LegalHold>";
        let parsed: LegalHold = quick_xml::de::from_str(xml).unwrap();
        assert_eq!(parsed.status, ObjectLegalHoldStatus::Off);
    }
}
