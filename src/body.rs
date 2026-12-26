use std::marker::PhantomData;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use bytes::Bytes;
use futures::TryStream;
use http::HeaderValue;
use http::header::{CONTENT_LENGTH, CONTENT_TYPE};
use md5::{Digest, Md5};
use reqwest::Body;
use serde::Serialize;

use crate::BoxError;
use crate::error::{Error, Result};

pub trait MakeBody {
    type Body;

    fn make_body(body: Self::Body, request: &mut reqwest::Request) -> Result<()>;
}

pub struct NoneBody;

impl MakeBody for NoneBody {
    type Body = ();

    fn make_body(_body: Self::Body, _request: &mut reqwest::Request) -> Result<()> {
        Ok(())
    }
}

pub struct ZeroBody;

impl MakeBody for ZeroBody {
    type Body = ();

    fn make_body(_body: Self::Body, request: &mut reqwest::Request) -> Result<()> {
        let headers = request.headers_mut();
        headers.insert(CONTENT_LENGTH, HeaderValue::from_static("0"));
        Ok(())
    }
}

fn serialize_xml<T: Serialize>(body: &T) -> Result<String> {
    let xml = quick_xml::se::to_string(body)?;
    if let Some(ch) = xml.chars().find(|&c| !crate::response::is_xml10_char(c)) {
        return Err(Error::InvalidArgument(format!(
            "forbidden XML 1.0 character U+{:04X} in XML request body",
            ch as u32
        )));
    }
    // XML 1.0 Section 2.11 normalizes literal CR/CRLF to LF on parse, while quick-xml
    // does not escape '\r' in text nodes; encode CR explicitly before hashing or sending.
    if xml.contains('\r') {
        Ok(xml.replace('\r', "&#13;"))
    } else {
        Ok(xml)
    }
}

pub struct XMLBody<T>(PhantomData<T>);

impl<T> MakeBody for XMLBody<T>
where
    T: Serialize,
{
    type Body = T;

    fn make_body(body: Self::Body, request: &mut reqwest::Request) -> Result<()> {
        BytesBody::make_body((serialize_xml(&body)?.into(), "application/xml"), request)
    }
}

/// An XML operation whose protocol requires a base64 Content-MD5 header.
pub struct ChecksummedXmlBody<T>(PhantomData<T>);

impl<T: Serialize> MakeBody for ChecksummedXmlBody<T> {
    type Body = T;

    fn make_body(body: T, request: &mut reqwest::Request) -> Result<()> {
        let xml = serialize_xml(&body)?;
        ChecksummedBytesBody::make_body((Bytes::from(xml), "application/xml"), request)
    }
}

pub(crate) fn content_md5(bytes: &[u8]) -> HeaderValue {
    let mut encoded = [0; 24];
    STANDARD
        .encode_slice(Md5::digest(bytes), &mut encoded)
        .expect("16 bytes encode to 24 base64 bytes");
    HeaderValue::from_bytes(&encoded).expect("base64 is a valid header value")
}

/// JSON-encoded request body. Used by Vector Bucket operations, which always
/// accept `application/json` bodies with camelCase field names.
pub struct JSONBody<T>(PhantomData<T>);

impl<T> MakeBody for JSONBody<T>
where
    T: Serialize,
{
    type Body = T;

    fn make_body(body: Self::Body, request: &mut reqwest::Request) -> Result<()> {
        ChecksummedBytesBody::make_body((serde_json::to_vec(&body)?.into(), "application/json"), request)
    }
}

/// Byte payload whose digest must cover exactly what is sent.
pub struct ChecksummedBytesBody;

impl MakeBody for ChecksummedBytesBody {
    type Body = (Bytes, &'static str);

    fn make_body(body: Self::Body, request: &mut reqwest::Request) -> Result<()> {
        request.headers_mut().insert("content-md5", content_md5(&body.0));
        BytesBody::make_body(body, request)
    }
}

/// Body of pre-serialized bytes with an explicit Content-Type. Useful for
/// operations like `PutBucketPolicy` that accept a raw JSON payload.
pub struct BytesBody;

impl MakeBody for BytesBody {
    type Body = (Bytes, &'static str);

    fn make_body(body: Self::Body, request: &mut reqwest::Request) -> Result<()> {
        let (bytes, content_type) = body;
        let headers = request.headers_mut();
        headers.insert(CONTENT_LENGTH, bytes.len().into());
        headers.insert(CONTENT_TYPE, HeaderValue::from_static(content_type));
        request.body_mut().replace(Body::from(bytes));
        Ok(())
    }
}

pub struct StreamBody<S>(PhantomData<S>);

impl<S> MakeBody for StreamBody<S>
where
    S: TryStream + Send + 'static,
    S::Error: Into<BoxError>,
    Bytes: From<S::Ok>,
{
    type Body = S;

    fn make_body(body: Self::Body, request: &mut reqwest::Request) -> Result<()> {
        request.body_mut().replace(Body::wrap_stream(body));
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use http::Method;
    use serde::{Deserialize, Serialize};

    use super::*;

    #[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
    #[serde(rename = "Rule", rename_all = "PascalCase")]
    struct SampleRule {
        prefix: String,
    }

    #[test]
    fn xml_bodies_preserve_carriage_returns_and_hash_escaped_bytes() {
        for raw in ["a\rb", "a\r\nb", "a\nb"] {
            let rule = SampleRule {
                prefix: raw.to_string(),
            };
            let mut req = reqwest::Request::new(Method::PUT, "https://example.test/".parse().unwrap());
            ChecksummedXmlBody::<SampleRule>::make_body(rule, &mut req).unwrap();

            let sent = req.body().unwrap().as_bytes().unwrap();
            assert!(!sent.contains(&b'\r'), "literal CR must be escaped in XML body");
            assert_eq!(req.headers().get("content-md5").unwrap(), &content_md5(sent));
            assert_eq!(
                req.headers().get(CONTENT_LENGTH).unwrap().to_str().unwrap(),
                sent.len().to_string()
            );

            let decoded: SampleRule = quick_xml::de::from_reader(sent).unwrap();
            assert_eq!(decoded.prefix, raw);
        }

        // Forbidden XML 1.0 characters (control chars outside TAB/LF/CR and U+FFFE/U+FFFF)
        // must be rejected locally before checksumming or sending.
        for bad in ["logs/\0", "logs/\u{000B}", "logs/\u{000C}", "logs/\u{FFFE}", "logs/\u{FFFF}"] {
            let mut req = reqwest::Request::new(Method::PUT, "https://example.test/".parse().unwrap());
            let err = ChecksummedXmlBody::<SampleRule>::make_body(
                SampleRule {
                    prefix: bad.to_string(),
                },
                &mut req,
            )
            .unwrap_err();
            assert!(
                matches!(err, Error::InvalidArgument(_)),
                "bad={bad:?}, err={err:?}"
            );

            let mut req2 = reqwest::Request::new(Method::PUT, "https://example.test/".parse().unwrap());
            let err2 = XMLBody::<SampleRule>::make_body(
                SampleRule {
                    prefix: bad.to_string(),
                },
                &mut req2,
            )
            .unwrap_err();
            assert!(
                matches!(err2, Error::InvalidArgument(_)),
                "bad={bad:?}, err={err2:?}"
            );
        }
    }
}
