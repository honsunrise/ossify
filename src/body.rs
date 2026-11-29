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
use crate::error::Result;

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

pub struct XMLBody<T>(PhantomData<T>);

impl<T> MakeBody for XMLBody<T>
where
    T: Serialize,
{
    type Body = T;

    fn make_body(body: Self::Body, request: &mut reqwest::Request) -> Result<()> {
        BytesBody::make_body((quick_xml::se::to_string(&body)?.into(), "application/xml"), request)
    }
}

/// An XML operation whose protocol requires a base64 Content-MD5 header.
pub struct ChecksummedXmlBody<T>(PhantomData<T>);

impl<T: Serialize> MakeBody for ChecksummedXmlBody<T> {
    type Body = T;

    fn make_body(body: T, request: &mut reqwest::Request) -> Result<()> {
        let xml = quick_xml::se::to_string(&body)?;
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
