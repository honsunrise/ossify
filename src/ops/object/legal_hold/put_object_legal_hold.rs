//! PutObjectLegalHold: set or clear the legal hold of an object version.
//!
//! `PUT /ObjectName?legalHold[&versionId=<id>]` with a `<LegalHold>` XML body.
//!
//! OSS does not publish a dedicated help-center page for this operation; the
//! protocol follows the OSS OpenAPI definition:
//! <https://api.alibabacloud.com/document/Oss/2019-05-17/PutObjectLegalHold>

use std::future::Future;

use http::Method;
use serde::Serialize;

use super::LegalHold;
use crate::body::ChecksummedXmlBody;
use crate::error::Result;
use crate::response::EmptyResponseProcessor;
use crate::ser::OnlyKeyField;
use crate::{Client, Ops, Prepared, Request};

/// PutObjectLegalHold query parameters: `?legalHold[&versionId=<id>]`.
#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PutObjectLegalHoldParams {
    pub(crate) legal_hold: OnlyKeyField,
    /// Object version to update. Defaults to the latest version when omitted.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub version_id: Option<String>,
}

impl PutObjectLegalHoldParams {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn version_id(mut self, version_id: impl Into<String>) -> Self {
        self.version_id = Some(version_id.into());
        self
    }
}

/// PutObjectLegalHold operation.
pub struct PutObjectLegalHold {
    pub object_key: String,
    pub params: PutObjectLegalHoldParams,
    pub legal_hold: LegalHold,
}

impl Ops for PutObjectLegalHold {
    type Response = EmptyResponseProcessor;
    type Body = ChecksummedXmlBody<LegalHold>;
    type Query = PutObjectLegalHoldParams;

    fn prepare(self) -> Result<Prepared<PutObjectLegalHoldParams, LegalHold>> {
        crate::ops::object::validate_optional_version_id(self.params.version_id.as_deref())?;
        Ok(Prepared {
            method: Method::PUT,
            key: Some(self.object_key),
            query: Some(self.params),
            body: Some(self.legal_hold),
            ..Default::default()
        })
    }
}

/// Trait for PutObjectLegalHold operations.
pub trait PutObjectLegalHoldOperations {
    /// Set or clear the legal hold of an object version.
    ///
    /// The request body is sent with its `Content-MD5` computed automatically.
    ///
    /// OSS OpenAPI definition:
    /// <https://api.alibabacloud.com/document/Oss/2019-05-17/PutObjectLegalHold>
    fn put_object_legal_hold(
        &self,
        object_key: impl Into<String>,
        legal_hold: LegalHold,
        params: Option<PutObjectLegalHoldParams>,
    ) -> impl Future<Output = Result<()>>;
}

impl PutObjectLegalHoldOperations for Client {
    async fn put_object_legal_hold(
        &self,
        object_key: impl Into<String>,
        legal_hold: LegalHold,
        params: Option<PutObjectLegalHoldParams>,
    ) -> Result<()> {
        self.request(PutObjectLegalHold {
            object_key: object_key.into(),
            params: params.unwrap_or_default(),
            legal_hold,
        })
        .await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::body::{ChecksummedXmlBody, MakeBody};

    #[test]
    fn params_serialize_subresource_and_version() {
        let params = PutObjectLegalHoldParams::new().version_id("v1");
        assert_eq!(crate::ser::to_string(&params).unwrap(), "legalHold&versionId=v1");
    }

    #[test]
    fn params_percent_encode_version_id() {
        let params = PutObjectLegalHoldParams::new().version_id("CAEQ+/=");
        assert_eq!(crate::ser::to_string(&params).unwrap(), "legalHold&versionId=CAEQ%2B%2F%3D");
    }

    #[test]
    fn body_serializes_to_legal_hold_xml() {
        assert_eq!(
            quick_xml::se::to_string(&LegalHold::on()).unwrap(),
            "<LegalHold><Status>ON</Status></LegalHold>"
        );
    }

    #[test]
    fn body_sets_content_md5_from_single_serialization() {
        let mut request = reqwest::Request::new(Method::PUT, "https://example.test/".parse().unwrap());
        ChecksummedXmlBody::<LegalHold>::make_body(LegalHold::on(), &mut request).unwrap();

        assert_eq!(request.headers().get("content-md5").unwrap(), "oK1+ndJbG6HuGA87LDxznw==");
        assert_eq!(
            request.body().unwrap().as_bytes().unwrap(),
            b"<LegalHold><Status>ON</Status></LegalHold>"
        );
    }

    #[test]
    fn prepare_uses_put_without_manual_headers() {
        let prepared = PutObjectLegalHold {
            object_key: "exampleobject".into(),
            params: PutObjectLegalHoldParams::new().version_id("v1"),
            legal_hold: LegalHold::on(),
        }
        .prepare()
        .unwrap();
        assert_eq!(prepared.method, Method::PUT);
        assert_eq!(prepared.key.as_deref(), Some("exampleobject"));
        assert!(prepared.body.is_some());
        assert!(prepared.headers.is_none());
        assert_eq!(
            crate::ser::to_string(prepared.query.as_ref().unwrap()).unwrap(),
            "legalHold&versionId=v1"
        );
    }

    #[test]
    fn prepare_off_body() {
        let prepared = PutObjectLegalHold {
            object_key: "exampleobject".into(),
            params: PutObjectLegalHoldParams::default(),
            legal_hold: LegalHold::off(),
        }
        .prepare()
        .unwrap();
        assert_eq!(prepared.body.unwrap().status, super::super::ObjectLegalHoldStatus::Off);
    }

    #[test]
    fn prepare_rejects_empty_version_id() {
        let err = PutObjectLegalHold {
            object_key: "exampleobject".into(),
            params: PutObjectLegalHoldParams::new().version_id(""),
            legal_hold: LegalHold::off(),
        }
        .prepare()
        .unwrap_err();
        assert!(matches!(err, crate::Error::InvalidArgument(_)));
    }
}
