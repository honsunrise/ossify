use std::collections::HashMap;
use std::fmt;
use std::marker::PhantomData;

use bytes::Bytes;
use http::header::CONTENT_TYPE;
use serde::Deserialize;
use serde::de::DeserializeOwned;

use crate::{Error, Result};

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct ErrorResponse {
    #[serde(alias = "code")]
    pub code: String,
    #[serde(alias = "message")]
    pub message: String,
    #[serde(default, alias = "requestId", alias = "RequestID")]
    pub request_id: String,
    #[serde(default, alias = "hostId")]
    pub host_id: String,
    #[serde(rename = "EC", default, alias = "ec")]
    pub ec: String,
    #[serde(default, alias = "recommendDoc")]
    pub recommend_doc: String,
}

impl fmt::Display for ErrorResponse {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "code={}, message={}, request_id={}, host_id={}, ec={}, recommend_doc={}",
            self.code, self.message, self.request_id, self.host_id, self.ec, self.recommend_doc
        )
    }
}

impl std::error::Error for ErrorResponse {}

async fn process_response_error(resp: reqwest::Response) -> Result<Error> {
    let status = resp.status();
    #[derive(Deserialize)]
    struct LanceError {
        error: String,
        code: i64,
        detail: String,
        instance: String,
    }
    let body = resp.bytes().await?;
    let error = match body.iter().copied().find(|b| !b.is_ascii_whitespace()) {
        Some(b'<') => quick_xml::de::from_reader(body.as_ref()).ok(),
        Some(b'{') => serde_json::from_slice(&body).ok().or_else(|| {
            let e: LanceError = serde_json::from_slice(&body).ok()?;
            Some(ErrorResponse {
                code: e.error,
                message: e.detail,
                request_id: e.instance,
                ec: e.code.to_string(),
                ..Default::default()
            })
        }),
        _ => None,
    };
    Ok(Error::ApiError {
        status_code: status,
        message: error.map(Box::new),
    })
}

pub trait ResponseProcessor {
    type Output;

    fn from_response(response: reqwest::Response) -> impl Future<Output = Result<Self::Output>>;
}

pub struct EmptyResponseProcessor;

impl ResponseProcessor for EmptyResponseProcessor {
    type Output = ();

    async fn from_response(resp: reqwest::Response) -> Result<()> {
        if resp.status().is_success() {
            Ok(())
        } else {
            Err(process_response_error(resp).await?)
        }
    }
}

pub struct BinaryResponseProcessor;

impl ResponseProcessor for BinaryResponseProcessor {
    type Output = Bytes;

    async fn from_response(resp: reqwest::Response) -> Result<Self::Output> {
        let status = resp.status();
        if status.is_success() {
            Ok(resp.bytes().await?)
        } else {
            Err(process_response_error(resp).await?)
        }
    }
}

/// Response processor that hands back the underlying `reqwest::Response` so
/// callers can stream the body themselves. Used by APIs such as `SelectObject`
/// that return a custom framed binary protocol the SDK then decodes lazily.
pub struct StreamResponseProcessor;

impl ResponseProcessor for StreamResponseProcessor {
    type Output = reqwest::Response;

    async fn from_response(resp: reqwest::Response) -> Result<Self::Output> {
        let status = resp.status();
        // `SelectObject` signals "data is still being returned" with
        // `206 Partial Content`; treat any 2xx as success and leave body
        // parsing up to the caller.
        if status.is_success() {
            Ok(resp)
        } else {
            Err(process_response_error(resp).await?)
        }
    }
}

pub struct HeaderResponseProcessor<T>(PhantomData<T>);

impl<T> ResponseProcessor for HeaderResponseProcessor<T>
where
    T: DeserializeOwned,
{
    type Output = T;

    async fn from_response(resp: reqwest::Response) -> Result<Self::Output> {
        let status = resp.status();
        if status.is_success() {
            let headers = resp.headers();
            let mut map = HashMap::with_capacity(headers.len());
            for (key, value) in headers.iter() {
                map.insert(key.as_str().to_string(), value.to_str()?.to_string());
            }
            let value = serde_json::to_value(map)?;
            Ok(serde_json::from_value(value)?)
        } else {
            Err(process_response_error(resp).await?)
        }
    }
}

pub struct BodyResponseProcessor<T>(PhantomData<T>);

impl<T> ResponseProcessor for BodyResponseProcessor<T>
where
    T: DeserializeOwned,
{
    type Output = T;

    async fn from_response(resp: reqwest::Response) -> Result<Self::Output> {
        let status = resp.status();
        if status.is_success() {
            let headers = resp.headers();
            let content_type = headers
                .get(CONTENT_TYPE)
                .and_then(|v| v.to_str().ok())
                .unwrap_or("application/xml");
            let media_type = content_type.split(';').next().unwrap_or_default().trim();
            if media_type.eq_ignore_ascii_case("application/json") {
                Ok(resp.json::<T>().await?)
            } else if media_type.eq_ignore_ascii_case("application/xml")
                || media_type.eq_ignore_ascii_case("text/xml")
            {
                let bytes = resp.bytes().await?;
                Ok(quick_xml::de::from_reader(bytes.as_ref())?)
            } else {
                Err(Error::InvalidContentType(content_type.to_owned()))
            }
        } else {
            Err(process_response_error(resp).await?)
        }
    }
}

#[cfg(test)]
mod tests {
    use http::{Response, StatusCode};

    use super::*;

    fn response(status: StatusCode, media_type: &str, body: &'static str) -> reqwest::Response {
        Response::builder()
            .status(status)
            .header(CONTENT_TYPE, media_type)
            .body(body)
            .unwrap()
            .into()
    }

    #[tokio::test]
    async fn json_with_charset_and_a_lance_task_error_are_not_misread_as_xml() {
        #[derive(Deserialize)]
        struct Task {
            task_id: String,
        }
        let success = response(StatusCode::OK, "application/json; charset=utf-8", r#"{"task_id":"42"}"#);
        assert_eq!(
            BodyResponseProcessor::<Task>::from_response(success)
                .await
                .unwrap()
                .task_id,
            "42"
        );

        let failure = response(
            StatusCode::NOT_FOUND,
            "application/json",
            r#"{"error":"TaskNotFound","code":10000,"detail":"no such task","instance":"request42"}"#,
        );
        let Err(Error::ApiError {
            status_code,
            message: Some(e),
        }) = EmptyResponseProcessor::from_response(failure).await
        else {
            panic!("expected the Lance service error")
        };
        assert_eq!(status_code, StatusCode::NOT_FOUND);
        assert_eq!(
            (e.code.as_str(), e.ec.as_str(), e.request_id.as_str()),
            ("TaskNotFound", "10000", "request42")
        );
    }

    #[tokio::test]
    async fn minimal_oss_error_and_non_oss_gateway_body_preserve_http_status() {
        let denied = response(
            StatusCode::FORBIDDEN,
            "application/xml",
            "<Error><Code>AccessDenied</Code><Message>denied</Message></Error>",
        );
        let Err(Error::ApiError {
            status_code,
            message: Some(e),
        }) = BinaryResponseProcessor::from_response(denied).await
        else {
            panic!("expected the OSS service error")
        };
        assert_eq!(status_code, StatusCode::FORBIDDEN);
        assert_eq!(e.code, "AccessDenied");
        let bad_gateway = response(StatusCode::BAD_GATEWAY, "text/html", "<html>Bad Gateway</html>");
        assert!(matches!(
            EmptyResponseProcessor::from_response(bad_gateway).await,
            Err(Error::ApiError {
                status_code: StatusCode::BAD_GATEWAY,
                message: None
            })
        ));
    }
}
