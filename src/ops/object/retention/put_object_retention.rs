//! PutObjectRetention: set the retention policy of an object version.
//!
//! `PUT /ObjectName?retention[&versionId=<id>]` with a `<Retention>` XML body.
//!
//! The bucket must have object-level WORM enabled. In `COMPLIANCE` mode the
//! retain-until date can only be extended, never shortened or bypassed.
//!
//! Official document: <https://www.alibabacloud.com/help/en/oss/developer-reference/putobjectretention>

use std::future::Future;

use http::{HeaderMap, HeaderName, Method};
use serde::{Deserialize, Serialize};

use super::Retention;
use crate::body::ChecksummedXmlBody;
use crate::error::{Error, Result};
use crate::response::EmptyHeaderResponseProcessor;
use crate::ser::OnlyKeyField;
use crate::{Client, Ops, Prepared, Request};

/// PutObjectRetention query parameters: `?retention[&versionId=<id>]`.
#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PutObjectRetentionParams {
    pub(crate) retention: OnlyKeyField,
    /// Object version to update. Defaults to the latest version when omitted.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub version_id: Option<String>,
}

impl PutObjectRetentionParams {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn version_id(mut self, version_id: impl Into<String>) -> Self {
        self.version_id = Some(version_id.into());
        self
    }
}

/// Optional headers accepted by [`PutObjectRetention`].
#[derive(Debug, Clone, Default)]
pub struct PutObjectRetentionOptions {
    /// Send `x-oss-bypass-governance-retention: true` (or `false`).
    ///
    /// This header allows a caller with the required permission to bypass or
    /// shorten a `GOVERNANCE`-mode retention. It has no effect on
    /// `COMPLIANCE` retention. Omit the header by leaving this as `None`.
    pub bypass_governance_retention: Option<bool>,
}

impl PutObjectRetentionOptions {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn bypass_governance_retention(mut self, bypass: bool) -> Self {
        self.bypass_governance_retention = Some(bypass);
        self
    }
}

/// Response headers returned by [`PutObjectRetention`].
#[derive(Debug, Clone, Deserialize)]
pub struct PutObjectRetentionResponse {
    /// Version ID of the object whose retention was updated.
    #[serde(rename = "x-oss-version-id")]
    pub version_id: Option<String>,
}

/// PutObjectRetention operation.
pub struct PutObjectRetention {
    pub object_key: String,
    pub params: PutObjectRetentionParams,
    pub retention: Retention,
    pub options: PutObjectRetentionOptions,
}

fn validate(retention: &Retention) -> Result<()> {
    if !retention.is_complete() {
        return Err(Error::InvalidArgument(
            "PutObjectRetention requires both Mode and RetainUntilDate".to_string(),
        ));
    }
    Ok(())
}

impl Ops for PutObjectRetention {
    type Response = EmptyHeaderResponseProcessor<PutObjectRetentionResponse>;
    type Body = ChecksummedXmlBody<Retention>;
    type Query = PutObjectRetentionParams;

    fn prepare(self) -> Result<Prepared<PutObjectRetentionParams, Retention>> {
        crate::ops::object::validate_optional_version_id(self.params.version_id.as_deref())?;
        validate(&self.retention)?;

        let mut headers = HeaderMap::new();
        if let Some(bypass) = self.options.bypass_governance_retention {
            headers.insert(
                HeaderName::from_static("x-oss-bypass-governance-retention"),
                bypass.to_string().parse()?,
            );
        }

        Ok(Prepared {
            method: Method::PUT,
            key: Some(self.object_key),
            query: Some(self.params),
            headers: Some(headers),
            body: Some(self.retention),
            ..Default::default()
        })
    }
}

/// Trait for PutObjectRetention operations.
pub trait PutObjectRetentionOperations {
    /// Set (or extend) the retention policy of an object version.
    ///
    /// The request body is sent with its `Content-MD5` computed automatically.
    /// `RetainUntilDate` must be later than the current time and can only be
    /// extended in `COMPLIANCE` mode. Appendable objects are not supported.
    /// The service returns `InvalidRequest` if object-level WORM is not enabled
    /// and `AccessDenied` when a `COMPLIANCE` retain-until date would be
    /// shortened; both surface as [`Error::ApiError`](crate::Error::ApiError).
    ///
    /// Official document: <https://www.alibabacloud.com/help/en/oss/developer-reference/putobjectretention>
    fn put_object_retention(
        &self,
        object_key: impl Into<String>,
        retention: Retention,
        params: Option<PutObjectRetentionParams>,
        options: Option<PutObjectRetentionOptions>,
    ) -> impl Future<Output = Result<PutObjectRetentionResponse>>;
}

impl PutObjectRetentionOperations for Client {
    async fn put_object_retention(
        &self,
        object_key: impl Into<String>,
        retention: Retention,
        params: Option<PutObjectRetentionParams>,
        options: Option<PutObjectRetentionOptions>,
    ) -> Result<PutObjectRetentionResponse> {
        self.request(PutObjectRetention {
            object_key: object_key.into(),
            params: params.unwrap_or_default(),
            retention,
            options: options.unwrap_or_default(),
        })
        .await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::body::{ChecksummedXmlBody, MakeBody};
    use crate::ops::object::retention::ObjectRetentionMode;

    fn retention() -> Retention {
        Retention::new(ObjectRetentionMode::Compliance, "2026-10-11T00:00:00.000Z")
    }

    #[test]
    fn params_serialize_subresource_and_version() {
        let params = PutObjectRetentionParams::new().version_id("v1");
        assert_eq!(crate::ser::to_string(&params).unwrap(), "retention&versionId=v1");
    }

    #[test]
    fn body_serializes_to_retention_xml() {
        let xml = quick_xml::se::to_string(&retention()).unwrap();
        assert_eq!(
            xml,
            "<Retention><Mode>COMPLIANCE</Mode>\
             <RetainUntilDate>2026-10-11T00:00:00.000Z</RetainUntilDate></Retention>"
        );
    }

    #[test]
    fn body_sets_content_md5_from_single_serialization() {
        let mut request = reqwest::Request::new(Method::PUT, "https://example.test/".parse().unwrap());
        ChecksummedXmlBody::<Retention>::make_body(retention(), &mut request).unwrap();

        assert_eq!(request.headers().get("content-md5").unwrap(), "eS/XIUWQqzMNOgs+7WWJRw==");
        assert_eq!(
            request.body().unwrap().as_bytes().unwrap(),
            b"<Retention><Mode>COMPLIANCE</Mode><RetainUntilDate>2026-10-11T00:00:00.000Z</RetainUntilDate></Retention>"
        );
    }

    #[test]
    fn prepare_sets_bypass_header() {
        let prepared = PutObjectRetention {
            object_key: "exampleobject".into(),
            params: PutObjectRetentionParams::new().version_id("v1"),
            retention: retention(),
            options: PutObjectRetentionOptions::new().bypass_governance_retention(true),
        }
        .prepare()
        .unwrap();
        assert_eq!(prepared.method, Method::PUT);
        assert_eq!(prepared.key.as_deref(), Some("exampleobject"));
        assert!(prepared.body.is_some());
        let headers = prepared.headers.unwrap();
        assert_eq!(headers.get("x-oss-bypass-governance-retention").unwrap(), "true");
        assert!(headers.get("content-md5").is_none());
        assert_eq!(
            crate::ser::to_string(prepared.query.as_ref().unwrap()).unwrap(),
            "retention&versionId=v1"
        );
    }

    #[test]
    fn prepare_omits_bypass_header_when_unset() {
        let prepared = PutObjectRetention {
            object_key: "exampleobject".into(),
            params: PutObjectRetentionParams::default(),
            retention: retention(),
            options: PutObjectRetentionOptions::default(),
        }
        .prepare()
        .unwrap();
        assert!(
            prepared
                .headers
                .unwrap()
                .get("x-oss-bypass-governance-retention")
                .is_none()
        );
    }

    #[test]
    fn prepare_rejects_incomplete_retention() {
        let err = PutObjectRetention {
            object_key: "exampleobject".into(),
            params: PutObjectRetentionParams::default(),
            retention: Retention::default(),
            options: PutObjectRetentionOptions::default(),
        }
        .prepare()
        .unwrap_err();
        assert!(matches!(err, Error::InvalidArgument(_)));
    }

    #[test]
    fn prepare_rejects_empty_version_id() {
        let err = PutObjectRetention {
            object_key: "exampleobject".into(),
            params: PutObjectRetentionParams::new().version_id(""),
            retention: retention(),
            options: PutObjectRetentionOptions::default(),
        }
        .prepare()
        .unwrap_err();
        assert!(matches!(err, Error::InvalidArgument(_)));
    }

    #[test]
    fn parse_version_id_response_header() {
        let response: PutObjectRetentionResponse = serde_json::from_value(serde_json::json!({
            "x-oss-version-id": "CAEQNhiBgMDJgZCA0BYiIDc4MGZj****",
            "x-oss-request-id": "ignored"
        }))
        .unwrap();
        assert_eq!(response.version_id.as_deref(), Some("CAEQNhiBgMDJgZCA0BYiIDc4MGZj****"));

        let response: PutObjectRetentionResponse = serde_json::from_value(serde_json::json!({})).unwrap();
        assert!(response.version_id.is_none());
    }

    #[tokio::test]
    async fn response_processor_enforces_empty_body_and_preserves_version_id() {
        use http::header::{CONTENT_LENGTH, CONTENT_TYPE};
        use http::{Response, StatusCode};

        use crate::response::ResponseProcessor;

        let ok_with_version: reqwest::Response = Response::builder()
            .status(StatusCode::OK)
            .header("x-oss-version-id", "v1")
            .header("x-proxy-description", http::HeaderValue::from_bytes("café".as_bytes()).unwrap())
            .body("")
            .unwrap()
            .into();
        let parsed = <PutObjectRetention as Ops>::Response::from_response(ok_with_version)
            .await
            .unwrap();
        assert_eq!(parsed.version_id.as_deref(), Some("v1"));

        // Non-ASCII bytes in the consumed x-oss-version-id header must still fail conversion.
        let bad_version: reqwest::Response = Response::builder()
            .status(StatusCode::OK)
            .header("x-oss-version-id", http::HeaderValue::from_bytes("café".as_bytes()).unwrap())
            .body("")
            .unwrap()
            .into();
        let err = <PutObjectRetention as Ops>::Response::from_response(bad_version)
            .await
            .unwrap_err();
        assert!(
            matches!(err, Error::ConvertHeaderValue(_)),
            "unexpected error: {err:?}"
        );

        let ok_without_version: reqwest::Response = Response::builder()
            .status(StatusCode::OK)
            .body("")
            .unwrap()
            .into();
        let parsed = <PutObjectRetention as Ops>::Response::from_response(ok_without_version)
            .await
            .unwrap();
        assert!(parsed.version_id.is_none());

        let xml_error_on_200: reqwest::Response = Response::builder()
            .status(StatusCode::OK)
            .header(CONTENT_TYPE, "application/xml")
            .body("<Error><Code>AccessDenied</Code><Message>denied</Message></Error>")
            .unwrap()
            .into();
        let err = <PutObjectRetention as Ops>::Response::from_response(xml_error_on_200)
            .await
            .unwrap_err();
        assert!(matches!(err, Error::Other(_)), "unexpected error: {err:?}");

        let bad_204: reqwest::Response = Response::builder()
            .status(StatusCode::NO_CONTENT)
            .header(CONTENT_LENGTH, "2")
            .body("")
            .unwrap()
            .into();
        let err = <PutObjectRetention as Ops>::Response::from_response(bad_204)
            .await
            .unwrap_err();
        assert!(matches!(err, Error::Other(_)), "unexpected error: {err:?}");
    }
}
