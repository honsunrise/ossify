//! WriteGetObjectResponse.
//!
//! Official document: <https://help.aliyun.com/zh/oss/developer-reference/write-get-object-response>

use std::fmt;
use std::future::Future;

use bytes::Bytes;
use http::header::{CONTENT_LENGTH, HeaderName};
use http::{HeaderMap, HeaderValue, Method};
use reqwest::Body;
use serde::Serialize;

use crate::body::MakeBody;
use crate::error::Result;
use crate::response::EmptyResponseProcessor;
use crate::ser::OnlyKeyField;
use crate::{Client, Error, OperationScope, Ops, Prepared, Request};

#[derive(Debug, Clone, Default, Serialize)]
pub struct WriteGetObjectResponseParams {
    #[serde(rename = "x-oss-write-get-object-response")]
    write_get_object_response: OnlyKeyField,
}

/// Request body for [`WriteGetObjectResponse`].
///
/// OSS requires the size of the forwarded payload in `Content-Length`; the
/// length is computed from the bytes themselves so it can never disagree with
/// the body.
pub struct WriteGetObjectResponseBody;

impl MakeBody for WriteGetObjectResponseBody {
    type Body = Bytes;

    fn make_body(body: Self::Body, request: &mut reqwest::Request) -> Result<()> {
        let headers = request.headers_mut();
        headers.insert(CONTENT_LENGTH, body.len().into());
        request.body_mut().replace(Body::from(body));
        Ok(())
    }
}

/// Response headers forwarded from the function-compute backend to the
/// client that requested the object.
///
/// These map to the `x-oss-fwd-header-*` headers of
/// [`WriteGetObjectResponse`]. The forwarded payload length is intentionally
/// absent: `Content-Length` is derived from the body and is not a forwarded
/// header.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct WriteGetObjectResponseForwardHeaders {
    pub accept_ranges: Option<String>,
    pub cache_control: Option<String>,
    pub content_disposition: Option<String>,
    pub content_encoding: Option<String>,
    pub content_language: Option<String>,
    pub content_range: Option<String>,
    pub content_type: Option<String>,
    pub etag: Option<String>,
    pub expires: Option<String>,
    pub last_modified: Option<String>,
}

impl WriteGetObjectResponseForwardHeaders {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn accept_ranges(mut self, accept_ranges: impl Into<String>) -> Self {
        self.accept_ranges = Some(accept_ranges.into());
        self
    }

    pub fn cache_control(mut self, cache_control: impl Into<String>) -> Self {
        self.cache_control = Some(cache_control.into());
        self
    }

    pub fn content_disposition(mut self, content_disposition: impl Into<String>) -> Self {
        self.content_disposition = Some(content_disposition.into());
        self
    }

    pub fn content_encoding(mut self, content_encoding: impl Into<String>) -> Self {
        self.content_encoding = Some(content_encoding.into());
        self
    }

    pub fn content_language(mut self, content_language: impl Into<String>) -> Self {
        self.content_language = Some(content_language.into());
        self
    }

    pub fn content_range(mut self, content_range: impl Into<String>) -> Self {
        self.content_range = Some(content_range.into());
        self
    }

    pub fn content_type(mut self, content_type: impl Into<String>) -> Self {
        self.content_type = Some(content_type.into());
        self
    }

    pub fn etag(mut self, etag: impl Into<String>) -> Self {
        self.etag = Some(etag.into());
        self
    }

    pub fn expires(mut self, expires: impl Into<String>) -> Self {
        self.expires = Some(expires.into());
        self
    }

    pub fn last_modified(mut self, last_modified: impl Into<String>) -> Self {
        self.last_modified = Some(last_modified.into());
        self
    }

    fn append_to(self, headers: &mut HeaderMap) -> Result<()> {
        for (name, value) in [
            ("x-oss-fwd-header-accept-ranges", self.accept_ranges),
            ("x-oss-fwd-header-cache-control", self.cache_control),
            ("x-oss-fwd-header-content-disposition", self.content_disposition),
            ("x-oss-fwd-header-content-encoding", self.content_encoding),
            ("x-oss-fwd-header-content-language", self.content_language),
            ("x-oss-fwd-header-content-range", self.content_range),
            ("x-oss-fwd-header-content-type", self.content_type),
            ("x-oss-fwd-header-etag", self.etag),
            ("x-oss-fwd-header-expires", self.expires),
            ("x-oss-fwd-header-last-modified", self.last_modified),
        ] {
            if let Some(value) = value {
                headers.insert(HeaderName::from_static(name), value.parse()?);
            }
        }
        Ok(())
    }
}

/// Forward the response generated for a `GetObject` that was routed through
/// an Object FC access point back to OSS.
///
/// The operation is sent to the Function Compute event's `outputRoute`, which
/// must be the endpoint of a dedicated [`Client`]; the same host is written to
/// `x-oss-request-route`, so the request host and route header cannot diverge.
/// No route override is accepted.
///
/// The request token is never included in this type's `Debug` output.
pub struct WriteGetObjectResponse {
    route: String,
    request_token: String,
    forward_status: u16,
    forward_headers: WriteGetObjectResponseForwardHeaders,
    body: Bytes,
}

impl fmt::Debug for WriteGetObjectResponse {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("WriteGetObjectResponse")
            .field("route", &self.route)
            .field("request_token", &"<redacted>")
            .field("forward_status", &self.forward_status)
            .field("forward_headers", &self.forward_headers)
            .field("body_len", &self.body.len())
            .finish()
    }
}

impl Ops for WriteGetObjectResponse {
    type Response = EmptyResponseProcessor;
    type Body = WriteGetObjectResponseBody;
    type Query = WriteGetObjectResponseParams;

    const SCOPE: OperationScope = OperationScope::Service;

    fn prepare(self) -> Result<Prepared<WriteGetObjectResponseParams, Bytes>> {
        if !is_allowed_forward_status(self.forward_status) {
            return Err(Error::InvalidArgument(format!(
                "invalid x-oss-fwd-status {}; expected one of 200, 206, 301, 302, 303, 304, 400, \
                 401, 403, 404, 405, 409, 411, 412, 416, 500, 503",
                self.forward_status
            )));
        }

        let mut headers = HeaderMap::new();
        headers.insert(HeaderName::from_static("x-oss-request-route"), self.route.parse()?);
        headers.insert(HeaderName::from_static("x-oss-request-token"), self.request_token.parse()?);
        headers.insert(
            HeaderName::from_static("x-oss-fwd-status"),
            HeaderValue::from(self.forward_status),
        );
        self.forward_headers.append_to(&mut headers)?;

        Ok(Prepared {
            method: Method::POST,
            query: Some(WriteGetObjectResponseParams::default()),
            headers: Some(headers),
            body: Some(self.body),
            ..Default::default()
        })
    }
}

/// Status codes documented for `x-oss-fwd-status`.
fn is_allowed_forward_status(status: u16) -> bool {
    matches!(
        status,
        200 | 206 | 301 | 302 | 303 | 304 | 400 | 401 | 403 | 404 | 405 | 409 | 411 | 412 | 416 | 500 | 503
    )
}

pub trait WriteGetObjectResponseOps {
    /// Forward a transformed `GetObject` response to OSS.
    ///
    /// `request_token` and `forward_status` come from the Function Compute
    /// event; `body` is the exact payload returned to the original `GetObject`
    /// caller. The client must be built with the event's `outputRoute` as its
    /// endpoint. `Content-Length` is computed from `body`.
    ///
    /// Official document: <https://help.aliyun.com/zh/oss/developer-reference/write-get-object-response>
    fn write_get_object_response(
        &self,
        request_token: impl Into<String>,
        forward_status: u16,
        body: impl Into<Bytes>,
        forward_headers: Option<WriteGetObjectResponseForwardHeaders>,
    ) -> impl Future<Output = Result<()>>;
}

impl WriteGetObjectResponseOps for Client {
    async fn write_get_object_response(
        &self,
        request_token: impl Into<String>,
        forward_status: u16,
        body: impl Into<Bytes>,
        forward_headers: Option<WriteGetObjectResponseForwardHeaders>,
    ) -> Result<()> {
        let ops = WriteGetObjectResponse {
            route: self.raw_internal_host.clone(),
            request_token: request_token.into(),
            forward_status,
            forward_headers: forward_headers.unwrap_or_default(),
            body: body.into(),
        };
        self.request(ops).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn op() -> WriteGetObjectResponse {
        WriteGetObjectResponse {
            route: "fc-ap.internal.oss-object-process.aliyuncs.com".to_string(),
            request_token: "OSSV1#secret-token".to_string(),
            forward_status: 206,
            forward_headers: WriteGetObjectResponseForwardHeaders {
                accept_ranges: Some("bytes".to_string()),
                cache_control: Some("no-cache".to_string()),
                content_disposition: Some("attachment".to_string()),
                content_encoding: Some("gzip".to_string()),
                content_language: Some("en".to_string()),
                content_range: Some("bytes 0-9/67589".to_string()),
                content_type: Some("application/octet-stream".to_string()),
                etag: Some("etag-value".to_string()),
                expires: Some("Fri, 10 Nov 2023 03:17:58 GMT".to_string()),
                last_modified: Some("Tue, 10 Oct 2023 03:17:58 GMT".to_string()),
            },
            body: Bytes::from_static(b"\x00binary\xff"),
        }
    }

    fn header<'a>(headers: &'a HeaderMap, name: &'static str) -> &'a str {
        headers.get(name).unwrap().to_str().unwrap()
    }

    #[test]
    fn scope_is_service() {
        assert!(matches!(<WriteGetObjectResponse as Ops>::SCOPE, OperationScope::Service));
    }

    #[test]
    fn query_is_valueless() {
        assert_eq!(
            crate::ser::to_string(&WriteGetObjectResponseParams::default()).unwrap(),
            "x-oss-write-get-object-response"
        );
    }

    #[test]
    fn prepare_uses_root_post_and_forwarding_headers() {
        let prepared = op().prepare().unwrap();
        assert_eq!(prepared.method, Method::POST);
        assert!(prepared.key.is_none());
        assert_eq!(
            crate::ser::to_string(prepared.query.as_ref().unwrap()).unwrap(),
            "x-oss-write-get-object-response"
        );

        let headers = prepared.headers.unwrap();
        assert_eq!(
            header(&headers, "x-oss-request-route"),
            "fc-ap.internal.oss-object-process.aliyuncs.com"
        );
        assert_eq!(header(&headers, "x-oss-request-token"), "OSSV1#secret-token");
        assert_eq!(header(&headers, "x-oss-fwd-status"), "206");
        assert_eq!(header(&headers, "x-oss-fwd-header-accept-ranges"), "bytes");
        assert_eq!(header(&headers, "x-oss-fwd-header-cache-control"), "no-cache");
        assert_eq!(header(&headers, "x-oss-fwd-header-content-disposition"), "attachment");
        assert_eq!(header(&headers, "x-oss-fwd-header-content-encoding"), "gzip");
        assert_eq!(header(&headers, "x-oss-fwd-header-content-language"), "en");
        assert_eq!(header(&headers, "x-oss-fwd-header-content-range"), "bytes 0-9/67589");
        assert_eq!(header(&headers, "x-oss-fwd-header-content-type"), "application/octet-stream");
        assert_eq!(header(&headers, "x-oss-fwd-header-etag"), "etag-value");
        assert_eq!(header(&headers, "x-oss-fwd-header-expires"), "Fri, 10 Nov 2023 03:17:58 GMT");
        assert_eq!(
            header(&headers, "x-oss-fwd-header-last-modified"),
            "Tue, 10 Oct 2023 03:17:58 GMT"
        );
        assert!(!headers.contains_key("x-oss-fwd-header-content-length"));
        assert_eq!(prepared.body.unwrap(), Bytes::from_static(b"\x00binary\xff"));
    }

    #[test]
    fn body_sets_content_length_from_actual_bytes() {
        let mut request =
            reqwest::Request::new(Method::POST, "http://fc-ap.internal.example.com/".parse().unwrap());
        WriteGetObjectResponseBody::make_body(Bytes::from_static(b"\x00binary\xff"), &mut request).unwrap();

        assert_eq!(request.headers().get(CONTENT_LENGTH).unwrap(), HeaderValue::from_static("8"));
        assert_eq!(request.body().unwrap().as_bytes().unwrap(), b"\x00binary\xff");
    }

    #[test]
    fn accepts_documented_forward_statuses() {
        for status in [
            200u16, 206, 301, 302, 303, 304, 400, 401, 403, 404, 405, 409, 411, 412, 416, 500, 503,
        ] {
            let prepared = WriteGetObjectResponse {
                forward_status: status,
                forward_headers: WriteGetObjectResponseForwardHeaders::default(),
                ..op()
            }
            .prepare();
            assert!(prepared.is_ok(), "status {status} should be accepted");
        }
    }

    #[test]
    fn rejects_undocumented_forward_status() {
        let error = WriteGetObjectResponse {
            forward_status: 204,
            ..op()
        }
        .prepare()
        .unwrap_err();
        assert!(matches!(error, Error::InvalidArgument(_)));
    }

    #[test]
    fn debug_redacts_request_token() {
        let debug = format!("{:?}", op());
        assert!(debug.contains("<redacted>"));
        assert!(!debug.contains("OSSV1#secret-token"));
    }
}
