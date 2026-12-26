use std::borrow::Cow;
use std::collections::HashMap;
use std::fmt;
use std::marker::PhantomData;

use bytes::Bytes;
use http::StatusCode;
use http::header::{CONTENT_LENGTH, CONTENT_TYPE, HeaderMap, HeaderValue, TRANSFER_ENCODING};
use serde::de::{
    self,
    DeserializeOwned,
    DeserializeSeed,
    EnumAccess,
    IgnoredAny,
    IntoDeserializer,
    MapAccess,
    SeqAccess,
    Unexpected,
    VariantAccess,
    Visitor,
};
use serde::{Deserialize, Deserializer};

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

const MAX_ERROR_BODY_BYTES: usize = 64 * 1024;

async fn process_response_error(mut resp: reqwest::Response) -> Error {
    let status = resp.status();
    #[derive(Deserialize)]
    struct LanceError {
        error: String,
        code: i64,
        detail: String,
        instance: String,
    }
    // Read error body best-effort within a bounded budget so transport errors
    // or oversized gateway pages never discard the received HTTP status code.
    let mut body = Vec::new();
    let complete = loop {
        match resp.chunk().await {
            Ok(Some(chunk)) => {
                if body.len().saturating_add(chunk.len()) > MAX_ERROR_BODY_BYTES {
                    break false;
                }
                body.extend_from_slice(&chunk);
            },
            Ok(None) => break true,
            Err(_) => break false,
        }
    };
    let error = if complete {
        let body = body.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(body.as_slice());
        match body.iter().copied().find(|b| !b.is_ascii_whitespace()) {
            Some(b'<') => {
                if std::str::from_utf8(body).is_ok_and(|s| ensure_xml10_chars(s).is_ok())
                    && ensure_xml_document(body, Some("Error")).is_ok()
                {
                    deserialize_validated_xml(body).ok()
                } else {
                    None
                }
            },
            Some(b'{') => serde_json::from_slice(body).ok().or_else(|| {
                let e: LanceError = serde_json::from_slice(body).ok()?;
                Some(ErrorResponse {
                    code: e.error,
                    message: e.detail,
                    request_id: e.instance,
                    ec: e.code.to_string(),
                    ..Default::default()
                })
            }),
            _ => None,
        }
    } else {
        None
    };
    Error::ApiError {
        status_code: status,
        message: error.map(Box::new),
    }
}

pub trait ResponseProcessor {
    type Output;

    fn from_response(response: reqwest::Response) -> impl Future<Output = Result<Self::Output>>;
}

pub(crate) fn ensure_no_content_framing(headers: &HeaderMap) -> Result<()> {
    for value in headers.get_all(CONTENT_LENGTH) {
        let raw = value
            .to_str()
            .map_err(|_| Error::Other("invalid Content-Length header on 204 No Content response".to_string()))?;
        if raw.trim() != "0" {
            return Err(Error::Other(format!(
                "contradictory Content-Length '{raw}' on 204 No Content response"
            )));
        }
    }
    if headers.contains_key(TRANSFER_ENCODING) {
        return Err(Error::Other(
            "contradictory Transfer-Encoding header on 204 No Content response".to_string(),
        ));
    }
    Ok(())
}

pub(crate) async fn ensure_empty_response_body(mut resp: reqwest::Response) -> Result<()> {
    let status = resp.status();
    if status == StatusCode::NO_CONTENT {
        ensure_no_content_framing(resp.headers())?;
    }
    while let Some(chunk) = resp.chunk().await? {
        if !chunk.is_empty() {
            return Err(Error::Other(format!(
                "unexpected non-empty response body on {status} empty-body operation"
            )));
        }
    }
    Ok(())
}

pub struct EmptyResponseProcessor;

impl ResponseProcessor for EmptyResponseProcessor {
    type Output = ();

    async fn from_response(resp: reqwest::Response) -> Result<()> {
        if resp.status().is_success() {
            ensure_empty_response_body(resp).await
        } else {
            Err(process_response_error(resp).await)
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
            Err(process_response_error(resp).await)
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
            Err(process_response_error(resp).await)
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
            Err(process_response_error(resp).await)
        }
    }
}

#[derive(Debug)]
enum HeaderDeError {
    Convert(http::header::ToStrError),
    Custom(String),
}

impl fmt::Display for HeaderDeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Convert(err) => fmt::Display::fmt(err, f),
            Self::Custom(msg) => f.write_str(msg),
        }
    }
}

impl std::error::Error for HeaderDeError {}

impl de::Error for HeaderDeError {
    fn custom<T: fmt::Display>(msg: T) -> Self {
        Self::Custom(msg.to_string())
    }
}

impl From<HeaderDeError> for Error {
    fn from(err: HeaderDeError) -> Self {
        match err {
            HeaderDeError::Convert(err) => Error::ConvertHeaderValue(err),
            HeaderDeError::Custom(msg) => Error::Other(msg),
        }
    }
}

struct HeaderValueDeserializer<'a>(&'a HeaderValue);

impl<'de> Deserializer<'de> for HeaderValueDeserializer<'de> {
    type Error = HeaderDeError;

    fn deserialize_any<V: Visitor<'de>>(self, visitor: V) -> std::result::Result<V::Value, Self::Error> {
        let s = self.0.to_str().map_err(HeaderDeError::Convert)?;
        visitor.visit_borrowed_str(s)
    }

    fn deserialize_option<V: Visitor<'de>>(self, visitor: V) -> std::result::Result<V::Value, Self::Error> {
        visitor.visit_some(self)
    }

    fn deserialize_ignored_any<V: Visitor<'de>>(
        self,
        visitor: V,
    ) -> std::result::Result<V::Value, Self::Error> {
        // Ignore unrecognized headers without failing on opaque non-ASCII bytes.
        visitor.visit_unit()
    }

    serde::forward_to_deserialize_any! {
        bool i8 i16 i32 i64 i128 u8 u16 u32 u64 u128 f32 f64 char str string
        bytes byte_buf unit unit_struct newtype_struct seq tuple
        tuple_struct map struct enum identifier
    }
}

struct HeaderMapAccess<'a> {
    iter: http::header::Iter<'a, HeaderValue>,
    pending: Option<&'a HeaderValue>,
}

impl<'de> MapAccess<'de> for HeaderMapAccess<'de> {
    type Error = HeaderDeError;

    fn next_key_seed<K>(&mut self, seed: K) -> std::result::Result<Option<K::Value>, Self::Error>
    where
        K: DeserializeSeed<'de>,
    {
        match self.iter.next() {
            Some((name, value)) => {
                self.pending = Some(value);
                seed.deserialize(name.as_str().into_deserializer()).map(Some)
            },
            None => Ok(None),
        }
    }

    fn next_value_seed<V>(&mut self, seed: V) -> std::result::Result<V::Value, Self::Error>
    where
        V: DeserializeSeed<'de>,
    {
        let value = self
            .pending
            .take()
            .ok_or_else(|| HeaderDeError::Custom("missing header value".to_string()))?;
        seed.deserialize(HeaderValueDeserializer(value))
    }
}

struct HeaderMapDeserializer<'a>(&'a HeaderMap);

impl<'de> Deserializer<'de> for HeaderMapDeserializer<'de> {
    type Error = HeaderDeError;

    fn deserialize_any<V: Visitor<'de>>(self, visitor: V) -> std::result::Result<V::Value, Self::Error> {
        visitor.visit_map(HeaderMapAccess {
            iter: self.0.iter(),
            pending: None,
        })
    }

    serde::forward_to_deserialize_any! {
        bool i8 i16 i32 i64 i128 u8 u16 u32 u64 u128 f32 f64 char str string
        bytes byte_buf option unit unit_struct newtype_struct seq tuple
        tuple_struct map struct enum identifier ignored_any
    }
}

fn deserialize_headers<T: DeserializeOwned>(headers: &HeaderMap) -> Result<T> {
    T::deserialize(HeaderMapDeserializer(headers)).map_err(Error::from)
}

/// Response processor for header-bearing operations whose HTTP contract
/// requires an empty response body (and valid 204 framing when status is 204).
/// Unrecognized headers are ignored without requiring ASCII conversion.
pub struct EmptyHeaderResponseProcessor<T>(PhantomData<T>);

impl<T> ResponseProcessor for EmptyHeaderResponseProcessor<T>
where
    T: DeserializeOwned,
{
    type Output = T;

    async fn from_response(resp: reqwest::Response) -> Result<Self::Output> {
        if resp.status().is_success() {
            let headers = resp.headers().clone();
            ensure_empty_response_body(resp).await?;
            deserialize_headers(&headers)
        } else {
            Err(process_response_error(resp).await)
        }
    }
}

/// Expected XML root element name for a deserialized response body.
pub trait XmlRoot {
    /// Local name of the required XML root element (for example `"Retention"`).
    const ROOT_TAG: &'static str;
}

/// `quick-xml` serde deserialization uses XML 1.1 line-ending normalization,
/// which turns literal U+0085 (`\xC2\x85`) and U+2028 (`\xE2\x80\xA8`) into
/// `\n`. OSS responses are XML 1.0, where those characters must be preserved.
/// Rewrite literal U+0085/U+2028 into character references in text, CDATA, and
/// quoted attribute values so `quick-xml` decodes them verbatim.
fn contains_xml11_only_eol(bytes: &[u8]) -> bool {
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            0xC2 if i + 1 < bytes.len() && bytes[i + 1] == 0x85 => return true,
            0xE2 if i + 2 < bytes.len() && bytes[i + 1] == 0x80 && bytes[i + 2] == 0xA8 => return true,
            _ => i += 1,
        }
    }
    false
}

fn push_escaped_xml10_eols(slice: &[u8], out: &mut Vec<u8>, nel_repl: &[u8], ls_repl: &[u8]) {
    let mut chunk_start = 0;
    let mut i = 0;
    while i < slice.len() {
        if slice[i] == 0xC2 && i + 1 < slice.len() && slice[i + 1] == 0x85 {
            out.extend_from_slice(&slice[chunk_start..i]);
            out.extend_from_slice(nel_repl);
            i += 2;
            chunk_start = i;
        } else if slice[i] == 0xE2
            && i + 2 < slice.len()
            && slice[i + 1] == 0x80
            && slice[i + 2] == 0xA8
        {
            out.extend_from_slice(&slice[chunk_start..i]);
            out.extend_from_slice(ls_repl);
            i += 3;
            chunk_start = i;
        } else {
            i += 1;
        }
    }
    out.extend_from_slice(&slice[chunk_start..]);
}

fn find_bytes(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack.windows(needle.len()).position(|w| w == needle)
}

fn preserve_xml10_eols(bytes: &[u8]) -> Cow<'_, [u8]> {
    if !contains_xml11_only_eol(bytes) {
        return Cow::Borrowed(bytes);
    }

    let mut out = Vec::with_capacity(bytes.len() + 16);
    let mut i = 0;
    while i < bytes.len() {
        let lt = bytes[i..]
            .iter()
            .position(|&b| b == b'<')
            .map_or(bytes.len(), |pos| i + pos);
        push_escaped_xml10_eols(&bytes[i..lt], &mut out, b"&#x85;", b"&#x2028;");
        if lt == bytes.len() {
            break;
        }

        let rest = &bytes[lt..];
        if rest.starts_with(b"<!--") {
            if let Some(end) = find_bytes(&rest[4..], b"-->") {
                let next = lt + 4 + end + 3;
                out.extend_from_slice(&bytes[lt..next]);
                i = next;
            } else {
                out.extend_from_slice(rest);
                break;
            }
        } else if rest.starts_with(b"<![CDATA[") {
            if let Some(end) = find_bytes(&rest[9..], b"]]>") {
                out.extend_from_slice(b"<![CDATA[");
                push_escaped_xml10_eols(
                    &rest[9..9 + end],
                    &mut out,
                    b"]]>&#x85;<![CDATA[",
                    b"]]>&#x2028;<![CDATA[",
                );
                out.extend_from_slice(b"]]>");
                i = lt + 9 + end + 3;
            } else {
                out.extend_from_slice(rest);
                break;
            }
        } else if rest.starts_with(b"<?") {
            if let Some(end) = find_bytes(&rest[2..], b"?>") {
                let next = lt + 2 + end + 2;
                out.extend_from_slice(&bytes[lt..next]);
                i = next;
            } else {
                out.extend_from_slice(rest);
                break;
            }
        } else if rest.starts_with(b"<!") {
            let mut j = lt + 2;
            let mut in_quote: Option<u8> = None;
            let mut bracket_depth: usize = 0;
            let mut closed = false;
            while j < bytes.len() {
                let b = bytes[j];
                if let Some(q) = in_quote {
                    if b == q {
                        in_quote = None;
                    }
                } else if bytes[j..].starts_with(b"<!--") {
                    if let Some(end) = find_bytes(&bytes[j + 4..], b"-->") {
                        j = j + 4 + end + 3;
                        continue;
                    }
                    break;
                } else if bytes[j..].starts_with(b"<?") {
                    if let Some(end) = find_bytes(&bytes[j + 2..], b"?>") {
                        j = j + 2 + end + 2;
                        continue;
                    }
                    break;
                } else {
                    match b {
                        b'"' | b'\'' => in_quote = Some(b),
                        b'[' => bracket_depth += 1,
                        b']' => bracket_depth = bracket_depth.saturating_sub(1),
                        b'>' if bracket_depth == 0 => {
                            out.extend_from_slice(&bytes[lt..=j]);
                            i = j + 1;
                            closed = true;
                            break;
                        },
                        _ => {},
                    }
                }
                j += 1;
            }
            if !closed {
                out.extend_from_slice(rest);
                break;
            }
        } else {
            out.push(b'<');
            let mut j = lt + 1;
            let mut in_quote: Option<u8> = None;
            let mut val_start = j;
            let mut closed = false;
            while j < bytes.len() {
                let b = bytes[j];
                if let Some(q) = in_quote {
                    if b == q {
                        push_escaped_xml10_eols(&bytes[val_start..j], &mut out, b"&#x85;", b"&#x2028;");
                        out.push(b);
                        in_quote = None;
                    }
                } else {
                    match b {
                        b'"' | b'\'' => {
                            out.push(b);
                            in_quote = Some(b);
                            val_start = j + 1;
                        },
                        b'>' => {
                            out.push(b);
                            i = j + 1;
                            closed = true;
                            break;
                        },
                        _ => out.push(b),
                    }
                }
                j += 1;
            }
            if !closed {
                if in_quote.is_some() {
                    out.extend_from_slice(&bytes[val_start..]);
                }
                break;
            }
        }
    }

    Cow::Owned(out)
}

fn is_xml10_whitespace(b: &u8) -> bool {
    matches!(b, b' ' | b'\t' | b'\r' | b'\n')
}

fn consume_xml10_ws(bytes: &[u8]) -> (&[u8], usize) {
    let count = bytes.iter().take_while(|b| is_xml10_whitespace(b)).count();
    (&bytes[count..], count)
}

fn parse_xml_decl_attr<'a>(bytes: &'a [u8], name: &[u8]) -> Result<(&'a [u8], &'a [u8])> {
    let rest = bytes
        .strip_prefix(name)
        .ok_or_else(|| Error::Other("invalid attribute in XML declaration".to_string()))?;
    let (rest, _) = consume_xml10_ws(rest);
    let rest = rest
        .strip_prefix(b"=")
        .ok_or_else(|| Error::Other("expected '=' in XML declaration".to_string()))?;
    let (rest, _) = consume_xml10_ws(rest);
    let (&quote, rest) = rest
        .split_first()
        .filter(|(b, _)| matches!(b, b'"' | b'\''))
        .ok_or_else(|| Error::Other("expected quoted value in XML declaration".to_string()))?;
    let end = rest
        .iter()
        .position(|&b| b == quote)
        .ok_or_else(|| Error::Other("unterminated attribute value in XML declaration".to_string()))?;
    Ok((&rest[..end], &rest[end + 1..]))
}

fn validate_xml_decl(decl: &quick_xml::events::BytesDecl<'_>) -> Result<()> {
    let raw = decl.as_ref();
    let rest = raw
        .strip_prefix(b"xml")
        .ok_or_else(|| Error::Other("invalid XML declaration target".to_string()))?;

    // XML 1.0 [23] XMLDecl ::= '<?xml' VersionInfo EncodingDecl? SDDecl? S? '?>'
    let (rest, ws) = consume_xml10_ws(rest);
    if ws == 0 {
        return Err(Error::Other("XML declaration missing version attribute".to_string()));
    }
    let (version, rest) = parse_xml_decl_attr(rest, b"version")?;
    if version != b"1.0" {
        let version = String::from_utf8_lossy(version);
        return Err(Error::Other(format!(
            "unsupported XML declaration version: {version}"
        )));
    }

    let (mut rest, mut ws) = consume_xml10_ws(rest);
    if rest.starts_with(b"encoding") {
        if ws == 0 {
            return Err(Error::Other(
                "missing required whitespace before encoding in XML declaration".to_string(),
            ));
        }
        let (encoding, next) = parse_xml_decl_attr(rest, b"encoding")?;
        if !encoding.eq_ignore_ascii_case(b"UTF-8") {
            let encoding = String::from_utf8_lossy(encoding);
            return Err(Error::Other(format!(
                "unsupported XML declaration encoding: {encoding}"
            )));
        }
        (rest, ws) = consume_xml10_ws(next);
    }

    if rest.starts_with(b"standalone") {
        if ws == 0 {
            return Err(Error::Other(
                "missing required whitespace before standalone in XML declaration".to_string(),
            ));
        }
        let (standalone, next) = parse_xml_decl_attr(rest, b"standalone")?;
        if standalone != b"yes" && standalone != b"no" {
            return Err(Error::Other("invalid XML declaration standalone flag".to_string()));
        }
        (rest, _) = consume_xml10_ws(next);
    }

    if !rest.is_empty() {
        return Err(Error::Other(
            "unexpected or misordered content in XML declaration".to_string(),
        ));
    }
    Ok(())
}

pub(crate) fn is_xml10_char(c: char) -> bool {
    matches!(
        c,
        '\u{0009}'
            | '\u{000A}'
            | '\u{000D}'
            | '\u{0020}'..='\u{D7FF}'
            | '\u{E000}'..='\u{FFFD}'
            | '\u{10000}'..='\u{10FFFF}'
    )
}

fn ensure_xml10_chars(xml: &str) -> Result<()> {
    if let Some(ch) = xml.chars().find(|&c| !is_xml10_char(c)) {
        return Err(Error::Other(format!(
            "forbidden XML 1.0 character U+{:04X} in XML response",
            ch as u32
        )));
    }
    Ok(())
}

fn is_xml10_name_start_char(c: char) -> bool {
    matches!(
        c,
        ':' | 'A'..='Z'
            | '_'
            | 'a'..='z'
            | '\u{C0}'..='\u{D6}'
            | '\u{D8}'..='\u{F6}'
            | '\u{F8}'..='\u{2FF}'
            | '\u{370}'..='\u{37D}'
            | '\u{37F}'..='\u{1FFF}'
            | '\u{200C}'..='\u{200D}'
            | '\u{2070}'..='\u{218F}'
            | '\u{2C00}'..='\u{2FEF}'
            | '\u{3001}'..='\u{D7FF}'
            | '\u{F900}'..='\u{FDCF}'
            | '\u{FDF0}'..='\u{FFFD}'
            | '\u{10000}'..='\u{EFFFF}'
    )
}

fn is_xml10_name_char(c: char) -> bool {
    is_xml10_name_start_char(c)
        || matches!(
            c,
            '-' | '.' | '0'..='9' | '\u{B7}' | '\u{0300}'..='\u{036F}' | '\u{203F}'..='\u{2040}'
        )
}

fn is_xml10_ncname_start_char(c: char) -> bool {
    c != ':' && is_xml10_name_start_char(c)
}

fn is_xml10_ncname_char(c: char) -> bool {
    c != ':' && is_xml10_name_char(c)
}

fn is_valid_xml_ncname(s: &str) -> bool {
    let mut chars = s.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    is_xml10_ncname_start_char(first) && chars.all(is_xml10_ncname_char)
}

fn validate_xml_qname(bytes: &[u8]) -> Result<()> {
    let name = std::str::from_utf8(bytes)
        .map_err(|err| Error::Other(format!("invalid UTF-8 in XML name: {err}")))?;
    let valid = match name.split_once(':') {
        None => is_valid_xml_ncname(name),
        Some((prefix, local)) => is_valid_xml_ncname(prefix) && is_valid_xml_ncname(local),
    };
    if !valid {
        return Err(Error::Other(format!("invalid XML name: {name}")));
    }
    Ok(())
}

fn validate_xml_ref(body: &[u8]) -> Result<()> {
    let raw = std::str::from_utf8(body)
        .map_err(|err| Error::Other(format!("invalid UTF-8 in XML reference: {err}")))?;
    let Some(num) = raw.strip_prefix('#') else {
        if matches!(raw, "amp" | "lt" | "gt" | "quot" | "apos") {
            return Ok(());
        }
        return Err(Error::Other(format!("invalid or undeclared XML entity reference: &{raw};")));
    };
    let code = if let Some(hex) = num.strip_prefix('x') {
        if hex.is_empty() || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(Error::Other(format!("invalid XML hex character reference: &{raw};")));
        }
        u32::from_str_radix(hex, 16)
    } else {
        if num.is_empty() || !num.bytes().all(|b| b.is_ascii_digit()) {
            return Err(Error::Other(format!(
                "invalid XML decimal character reference: &{raw};"
            )));
        }
        num.parse::<u32>()
    }
    .map_err(|_| Error::Other(format!("out-of-range XML character reference: &{raw};")))?;
    if !char::from_u32(code).is_some_and(is_xml10_char) {
        return Err(Error::Other(format!(
            "forbidden XML 1.0 character reference U+{code:04X}"
        )));
    }
    Ok(())
}

fn validate_xml_attr_refs(value: &[u8]) -> Result<()> {
    if value.contains(&b'<') {
        return Err(Error::Other(
            "forbidden '<' in XML attribute value".to_string(),
        ));
    }
    let mut i = 0;
    while let Some(pos) = value[i..].iter().position(|&b| b == b'&') {
        let start = i + pos + 1;
        let Some(end_rel) = value[start..].iter().position(|&b| b == b';') else {
            return Err(Error::Other(
                "unterminated reference in XML attribute value".to_string(),
            ));
        };
        let end = start + end_rel;
        validate_xml_ref(&value[start..end])?;
        i = end + 1;
    }
    Ok(())
}

fn validate_xml_attr_spacing(raw: &[u8]) -> Result<()> {
    let mut rest = raw;
    let mut need_ws = false;
    loop {
        let (after_ws, ws) = consume_xml10_ws(rest);
        if after_ws.is_empty() {
            return Ok(());
        }
        if need_ws && ws == 0 {
            return Err(Error::Other(
                "missing required whitespace between XML attributes".to_string(),
            ));
        }
        let Some(eq_pos) = after_ws.iter().position(|&b| b == b'=') else {
            return Err(Error::Other("invalid XML attribute syntax".to_string()));
        };
        let (after_eq, _) = consume_xml10_ws(&after_ws[eq_pos + 1..]);
        let Some((&quote, after_quote)) = after_eq
            .split_first()
            .filter(|(b, _)| matches!(b, b'"' | b'\''))
        else {
            return Err(Error::Other("expected quoted XML attribute value".to_string()));
        };
        let Some(close_pos) = after_quote.iter().position(|&b| b == quote) else {
            return Err(Error::Other("unterminated XML attribute value".to_string()));
        };
        rest = &after_quote[close_pos + 1..];
        need_ws = true;
    }
}

const XML_NS_URI: &str = "http://www.w3.org/XML/1998/namespace";
const XMLNS_NS_URI: &str = "http://www.w3.org/2000/xmlns/";
const XSI_NS_URI: &str = "http://www.w3.org/2001/XMLSchema-instance";

/// Applies W3C XML 1.0 §3.3.3 literal attribute-value whitespace normalization
/// (`\r\n`, `\r`, `\n`, `\t` -> `' '`) before expanding character/entity
/// references so literal control characters normalize to space while character
/// references such as `&#10;` or `&#9;` remain distinct control characters.
fn normalize_and_unescape_xml_attr(raw: &[u8]) -> Result<Cow<'_, str>> {
    let raw_str = std::str::from_utf8(raw)
        .map_err(|err| Error::Other(format!("invalid UTF-8 in XML attribute value: {err}")))?;
    let normalized: Cow<'_, str> = if raw
        .iter()
        .any(|b| matches!(b, b'\r' | b'\n' | b'\t'))
    {
        let mut s = String::with_capacity(raw_str.len());
        let bytes = raw_str.as_bytes();
        let mut k = 0;
        while k < bytes.len() {
            match bytes[k] {
                b'\r' => {
                    s.push(' ');
                    if k + 1 < bytes.len() && bytes[k + 1] == b'\n' {
                        k += 2;
                    } else {
                        k += 1;
                    }
                },
                b'\n' | b'\t' => {
                    s.push(' ');
                    k += 1;
                },
                _ => {
                    let ch = raw_str[k..].chars().next().ok_or_else(|| {
                        Error::Other("invalid UTF-8 boundary in XML attribute value".to_string())
                    })?;
                    s.push(ch);
                    k += ch.len_utf8();
                },
            }
        }
        Cow::Owned(s)
    } else {
        Cow::Borrowed(raw_str)
    };
    let unescaped = quick_xml::escape::unescape(normalized.as_ref())
        .map_err(|err| Error::Other(format!("invalid XML attribute reference: {err}")))?;
    match unescaped {
        Cow::Borrowed(_) => Ok(normalized),
        Cow::Owned(owned) => Ok(Cow::Owned(owned)),
    }
}

fn resolve_xml_ns_prefix<'a>(ns_stack: &'a [Vec<(String, String)>], prefix: &str) -> Option<&'a str> {
    if prefix == "xml" {
        return Some(XML_NS_URI);
    }
    for frame in ns_stack.iter().rev() {
        for (bound_prefix, uri) in frame {
            if bound_prefix == prefix {
                return Some(uri.as_str());
            }
        }
    }
    None
}

fn validate_xml_element_with_ns(
    e: &quick_xml::events::BytesStart<'_>,
    ns_stack: &mut Vec<Vec<(String, String)>>,
    push_scope: bool,
) -> Result<()> {
    let elem_qname = e.name();
    let elem_name = std::str::from_utf8(elem_qname.into_inner())
        .map_err(|err| Error::Other(format!("invalid UTF-8 in XML element name: {err}")))?;
    validate_xml_qname(elem_name.as_bytes())?;
    validate_xml_attr_spacing(e.attributes_raw())?;

    let mut frame: Vec<(String, String)> = Vec::new();
    let mut regular_attrs: Vec<&str> = Vec::new();
    for attr in e.attributes() {
        let attr = attr.map_err(|err| Error::Other(format!("invalid XML attribute: {err}")))?;
        validate_xml_qname(attr.key.as_ref())?;
        validate_xml_attr_refs(attr.value.as_ref())?;
        let key_str = std::str::from_utf8(attr.key.into_inner())
            .map_err(|err| Error::Other(format!("invalid UTF-8 in XML attribute name: {err}")))?;
        if key_str == "xmlns" {
            let uri = normalize_and_unescape_xml_attr(attr.value.as_ref())?;
            if uri == XML_NS_URI || uri == XMLNS_NS_URI {
                return Err(Error::Other(format!(
                    "reserved XML namespace URI '{uri}' cannot be bound as default namespace"
                )));
            }
        } else if let Some(prefix) = key_str.strip_prefix("xmlns:") {
            let uri = normalize_and_unescape_xml_attr(attr.value.as_ref())?;
            if prefix == "xmlns" {
                return Err(Error::Other(
                    "reserved 'xmlns' prefix cannot be declared".to_string(),
                ));
            }
            if uri.is_empty() {
                return Err(Error::Other(format!(
                    "empty namespace URI is forbidden for prefix '{prefix}' in XML Namespaces 1.0"
                )));
            }
            if prefix == "xml" && uri != XML_NS_URI {
                return Err(Error::Other(
                    "reserved 'xml' prefix must only be bound to http://www.w3.org/XML/1998/namespace"
                        .to_string(),
                ));
            }
            if prefix != "xml" && uri == XML_NS_URI {
                return Err(Error::Other(
                    "reserved 'xml' namespace URI cannot be bound to another prefix".to_string(),
                ));
            }
            if uri == XMLNS_NS_URI {
                return Err(Error::Other(
                    "reserved 'xmlns' namespace URI cannot be bound".to_string(),
                ));
            }
            frame.push((prefix.to_owned(), uri.into_owned()));
        } else {
            regular_attrs.push(key_str);
        }
    }

    ns_stack.push(frame);
    let check_result = (|| -> Result<()> {
        if let Some((prefix, _)) = elem_name.split_once(':') {
            if prefix == "xmlns" {
                return Err(Error::Other(
                    "reserved 'xmlns' prefix cannot be used on an XML element".to_string(),
                ));
            }
            if resolve_xml_ns_prefix(ns_stack, prefix).is_none() {
                return Err(Error::Other(format!(
                    "undeclared XML namespace prefix '{prefix}' on element '{elem_name}'"
                )));
            }
        }

        let mut seen_expanded: Vec<(&str, &str)> = Vec::new();
        for key_str in regular_attrs {
            if let Some((prefix, local)) = key_str.split_once(':') {
                let Some(uri) = resolve_xml_ns_prefix(ns_stack, prefix) else {
                    return Err(Error::Other(format!(
                        "undeclared XML namespace prefix '{prefix}' on attribute '{key_str}'"
                    )));
                };
                if seen_expanded.iter().any(|&(u, l)| u == uri && l == local) {
                    return Err(Error::Other(format!(
                        "duplicate expanded XML attribute '{{{uri}}}{local}'"
                    )));
                }
                seen_expanded.push((uri, local));
            }
        }
        Ok(())
    })();

    if !push_scope || check_result.is_err() {
        ns_stack.pop();
    }
    check_result
}

fn validate_xml_pi(pi: &[u8]) -> Result<()> {
    let target_end = pi.iter().position(is_xml10_whitespace).unwrap_or(pi.len());
    let target = &pi[..target_end];
    let target_str = std::str::from_utf8(target)
        .map_err(|err| Error::Other(format!("invalid UTF-8 in XML PI target: {err}")))?;
    if !is_valid_xml_ncname(target_str) {
        return Err(Error::Other(format!(
            "invalid XML processing instruction target: {target_str}"
        )));
    }
    if target_str.eq_ignore_ascii_case("xml") {
        return Err(Error::Other(
            "reserved 'xml' processing instruction target".to_string(),
        ));
    }
    Ok(())
}

fn is_xml10_pubid_char(b: u8) -> bool {
    matches!(
        b,
        b' ' | b'\r'
            | b'\n'
            | b'a'..=b'z'
            | b'A'..=b'Z'
            | b'0'..=b'9'
            | b'-'
            | b'\''
            | b'('
            | b')'
            | b'+'
            | b','
            | b'.'
            | b'/'
            | b':'
            | b'='
            | b'?'
            | b';'
            | b'!'
            | b'*'
            | b'#'
            | b'@'
            | b'$'
            | b'_'
            | b'%'
    )
}

fn parse_xml_pubid_literal(bytes: &[u8]) -> Result<&[u8]> {
    let (&quote, rest) = bytes
        .split_first()
        .filter(|(b, _)| matches!(b, b'"' | b'\''))
        .ok_or_else(|| Error::Other("expected quoted PUBLIC identifier in DOCTYPE".to_string()))?;
    let end = rest
        .iter()
        .position(|&b| b == quote)
        .ok_or_else(|| Error::Other("unterminated PUBLIC identifier in DOCTYPE".to_string()))?;
    let content = &rest[..end];
    if !content
        .iter()
        .copied()
        .all(|b| is_xml10_pubid_char(b) && (quote != b'\'' || b != b'\''))
    {
        return Err(Error::Other(
            "invalid character in DOCTYPE PUBLIC identifier".to_string(),
        ));
    }
    Ok(&rest[end + 1..])
}

fn parse_xml_quoted_literal(bytes: &[u8]) -> Result<&[u8]> {
    let (&quote, rest) = bytes
        .split_first()
        .filter(|(b, _)| matches!(b, b'"' | b'\''))
        .ok_or_else(|| Error::Other("expected quoted literal in DOCTYPE".to_string()))?;
    let end = rest
        .iter()
        .position(|&b| b == quote)
        .ok_or_else(|| Error::Other("unterminated quoted literal in DOCTYPE".to_string()))?;
    Ok(&rest[end + 1..])
}

fn validate_doctype_decl(raw: &[u8]) -> Result<()> {
    let (trimmed, _) = consume_xml10_ws(raw);
    let rest = trimmed
        .strip_prefix(b"<!DOCTYPE")
        .ok_or_else(|| Error::Other("invalid DOCTYPE keyword casing".to_string()))?;
    let rest = rest
        .strip_suffix(b">")
        .ok_or_else(|| Error::Other("unterminated DOCTYPE declaration".to_string()))?;

    let (rest, ws) = consume_xml10_ws(rest);
    if ws == 0 {
        return Err(Error::Other("missing whitespace after DOCTYPE".to_string()));
    }
    let name_end = rest
        .iter()
        .position(|b| is_xml10_whitespace(b) || *b == b'[')
        .unwrap_or(rest.len());
    let name_str = std::str::from_utf8(&rest[..name_end])
        .map_err(|err| Error::Other(format!("invalid UTF-8 in DOCTYPE name: {err}")))?;
    let mut name_chars = name_str.chars();
    let Some(first) = name_chars.next() else {
        return Err(Error::Other("missing DOCTYPE name".to_string()));
    };
    if !is_xml10_name_start_char(first) || !name_chars.all(is_xml10_name_char) {
        return Err(Error::Other(format!("invalid DOCTYPE name: {name_str}")));
    }

    let (mut rest, mut ws) = consume_xml10_ws(&rest[name_end..]);
    if rest.starts_with(b"SYSTEM") {
        if ws == 0 {
            return Err(Error::Other("missing whitespace before SYSTEM in DOCTYPE".to_string()));
        }
        let (after_kw, kw_ws) = consume_xml10_ws(&rest[6..]);
        if kw_ws == 0 {
            return Err(Error::Other("missing whitespace after SYSTEM in DOCTYPE".to_string()));
        }
        let after_lit = parse_xml_quoted_literal(after_kw)?;
        (rest, ws) = consume_xml10_ws(after_lit);
    } else if rest.starts_with(b"PUBLIC") {
        if ws == 0 {
            return Err(Error::Other("missing whitespace before PUBLIC in DOCTYPE".to_string()));
        }
        let (after_kw, kw_ws) = consume_xml10_ws(&rest[6..]);
        if kw_ws == 0 {
            return Err(Error::Other("missing whitespace after PUBLIC in DOCTYPE".to_string()));
        }
        let after_pub = parse_xml_pubid_literal(after_kw)?;
        let (after_pub_ws, pub_ws) = consume_xml10_ws(after_pub);
        if pub_ws == 0 {
            return Err(Error::Other(
                "missing whitespace between PUBLIC and SYSTEM literals in DOCTYPE".to_string(),
            ));
        }
        let after_sys = parse_xml_quoted_literal(after_pub_ws)?;
        (rest, ws) = consume_xml10_ws(after_sys);
    }
    let _ = ws;

    if rest.is_empty() {
        return Ok(());
    }
    if let Some(subset) = rest.strip_prefix(b"[") {
        let after_subset = validate_doctype_internal_subset(subset)?;
        let (trailing, _) = consume_xml10_ws(after_subset);
        if !trailing.is_empty() {
            return Err(Error::Other(
                "unexpected trailing content after DOCTYPE internal subset".to_string(),
            ));
        }
        return Ok(());
    }
    Err(Error::Other("invalid DOCTYPE declaration syntax".to_string()))
}

fn validate_doctype_internal_subset(subset: &[u8]) -> Result<&[u8]> {
    let mut j = 0;
    while j < subset.len() {
        if is_xml10_whitespace(&subset[j]) {
            j += 1;
            continue;
        }
        if subset[j..].starts_with(b"<!--") {
            let Some(end) = find_bytes(&subset[j + 4..], b"-->") else {
                return Err(Error::Other("unterminated comment in DOCTYPE".to_string()));
            };
            let comment_body = &subset[j + 4..j + 4 + end];
            if find_bytes(comment_body, b"--").is_some() || comment_body.ends_with(b"-") {
                return Err(Error::Other("invalid '--' inside DOCTYPE comment".to_string()));
            }
            j = j + 4 + end + 3;
            continue;
        }
        if subset[j..].starts_with(b"<?") {
            let Some(end) = find_bytes(&subset[j + 2..], b"?>") else {
                return Err(Error::Other(
                    "unterminated processing instruction in DOCTYPE".to_string(),
                ));
            };
            validate_xml_pi(&subset[j + 2..j + 2 + end])?;
            j = j + 2 + end + 2;
            continue;
        }
        if subset[j] == b']' {
            return Ok(&subset[j + 1..]);
        }
        return Err(Error::Other(
            "unsupported or invalid declaration in DOCTYPE internal subset".to_string(),
        ));
    }
    Err(Error::Other(
        "unterminated DOCTYPE internal subset".to_string(),
    ))
}

fn trim_http_ows(mut bytes: &[u8]) -> &[u8] {
    while let Some((&first, rest)) = bytes.split_first() {
        if matches!(first, b' ' | b'\t') {
            bytes = rest;
        } else {
            break;
        }
    }
    while let Some((&last, rest)) = bytes.split_last() {
        if matches!(last, b' ' | b'\t') {
            bytes = rest;
        } else {
            break;
        }
    }
    bytes
}

fn is_http_tchar(b: u8) -> bool {
    matches!(
        b,
        b'!' | b'#'
            | b'$'
            | b'%'
            | b'&'
            | b'\''
            | b'*'
            | b'+'
            | b'-'
            | b'.'
            | b'^'
            | b'_'
            | b'`'
            | b'|'
            | b'~'
            | b'0'..=b'9'
            | b'A'..=b'Z'
            | b'a'..=b'z'
    )
}

fn is_http_qdtext(b: u8) -> bool {
    matches!(b, b'\t' | b' ' | 0x21 | 0x23..=0x5B | 0x5D..=0x7E | 0x80..=0xFF)
}

fn is_http_quoted_pair_char(b: u8) -> bool {
    matches!(b, b'\t' | b' ' | 0x21..=0x7E | 0x80..=0xFF)
}

fn decode_http_param_value(value: &[u8]) -> Option<Cow<'_, [u8]>> {
    let Some(inner) = value.strip_prefix(b"\"") else {
        return (!value.is_empty() && value.iter().copied().all(is_http_tchar))
            .then_some(Cow::Borrowed(value));
    };
    let mut out = Vec::with_capacity(inner.len());
    let mut i = 0;
    let mut closed = false;
    while i < inner.len() {
        match inner[i] {
            b'\\' => {
                let &escaped = inner.get(i + 1)?;
                if !is_http_quoted_pair_char(escaped) {
                    return None;
                }
                out.push(escaped);
                i += 2;
            },
            b'"' => {
                closed = i + 1 == inner.len();
                break;
            },
            b if is_http_qdtext(b) => {
                out.push(b);
                i += 1;
            },
            _ => return None,
        }
    }
    if closed {
        Some(Cow::Owned(out))
    } else {
        None
    }
}

#[derive(Copy, Clone, Eq, PartialEq)]
enum BodyFormat {
    Json,
    Xml,
}

fn validate_utf8_content_type(raw: &http::HeaderValue, allowed_media_types: &[&str]) -> Result<BodyFormat> {
    let bytes = raw.as_bytes();
    let invalid = || Error::InvalidContentType(String::from_utf8_lossy(bytes).into_owned());

    let mut segments: Vec<&[u8]> = Vec::new();
    let mut start = 0;
    let mut in_quotes = false;
    let mut escaped = false;
    for (idx, &b) in bytes.iter().enumerate() {
        if in_quotes {
            if escaped {
                escaped = false;
            } else if b == b'\\' {
                escaped = true;
            } else if b == b'"' {
                in_quotes = false;
            }
        } else if b == b'"' {
            in_quotes = true;
        } else if b == b';' {
            segments.push(&bytes[start..idx]);
            start = idx + 1;
        }
    }
    if in_quotes || escaped {
        return Err(invalid());
    }
    segments.push(&bytes[start..]);

    let media_type = trim_http_ows(segments.first().copied().unwrap_or_default());
    if !allowed_media_types
        .iter()
        .any(|allowed| media_type.eq_ignore_ascii_case(allowed.as_bytes()))
    {
        return Err(invalid());
    }
    for &param in &segments[1..] {
        let param = trim_http_ows(param);
        if param.is_empty() {
            continue;
        }
        let Some(eq_pos) = param.iter().position(|&b| b == b'=') else {
            return Err(invalid());
        };
        let name = trim_http_ows(&param[..eq_pos]);
        let value = trim_http_ows(&param[eq_pos + 1..]);
        if name.is_empty() || !name.iter().copied().all(is_http_tchar) {
            return Err(invalid());
        }
        let decoded = decode_http_param_value(value).ok_or_else(invalid)?;
        if name.eq_ignore_ascii_case(b"charset") && !decoded.eq_ignore_ascii_case(b"utf-8") {
            return Err(invalid());
        }
    }
    if media_type.eq_ignore_ascii_case(b"application/json") {
        Ok(BodyFormat::Json)
    } else {
        Ok(BodyFormat::Xml)
    }
}

fn strip_single_utf8_bom(bytes: &[u8]) -> Result<&[u8]> {
    let stripped = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bytes);
    if stripped.starts_with(&[0xEF, 0xBB, 0xBF]) {
        return Err(Error::Other(
            "unexpected repeated UTF-8 BOM in response".to_string(),
        ));
    }
    Ok(stripped)
}

fn validate_utf8_content_type_headers(
    headers: &HeaderMap,
    allowed_media_types: &[&str],
    default_format: BodyFormat,
) -> Result<BodyFormat> {
    let mut iter = headers.get_all(CONTENT_TYPE).iter();
    let Some(first) = iter.next() else {
        return Ok(default_format);
    };
    if iter.next().is_some() {
        return Err(Error::InvalidContentType(
            "multiple Content-Type headers in response".to_string(),
        ));
    }
    validate_utf8_content_type(first, allowed_media_types)
}

fn ensure_xml_document(bytes: &[u8], expected_root: Option<&str>) -> Result<()> {
    use quick_xml::Reader;
    use quick_xml::events::Event;

    #[derive(Copy, Clone, Eq, PartialEq)]
    enum DocState {
        Prolog,
        Element(usize),
        Epilog,
    }

    if bytes.starts_with(&[0xEF, 0xBB, 0xBF]) {
        return Err(Error::Other(
            "unexpected repeated UTF-8 BOM in XML response".to_string(),
        ));
    }
    let mut reader = Reader::from_reader(bytes);
    reader.config_mut().check_comments = true;
    let mut buf = Vec::new();
    let mut ns_stack: Vec<Vec<(String, String)>> = Vec::new();
    let mut state = DocState::Prolog;
    let mut at_start = true;
    let mut seen_doctype = false;
    loop {
        buf.clear();
        let event_start = reader.buffer_position() as usize;
        match (state, reader.read_event_into(&mut buf)) {
            (DocState::Prolog, Ok(Event::Start(e))) => {
                validate_xml_element_with_ns(&e, &mut ns_stack, true)?;
                let local = e.local_name();
                if let Some(expected_root) = expected_root {
                    if local.as_ref() != expected_root.as_bytes() {
                        let actual = String::from_utf8_lossy(local.as_ref());
                        return Err(Error::Other(format!(
                            "unexpected XML root element: expected <{expected_root}>, got <{actual}>"
                        )));
                    }
                } else if local.as_ref() == b"Error" {
                    return Err(Error::Other(
                        "unexpected XML <Error> envelope in successful response".to_string(),
                    ));
                }
                state = DocState::Element(1);
            },
            (DocState::Prolog, Ok(Event::Empty(e))) => {
                validate_xml_element_with_ns(&e, &mut ns_stack, false)?;
                let local = e.local_name();
                if let Some(expected_root) = expected_root {
                    if local.as_ref() != expected_root.as_bytes() {
                        let actual = String::from_utf8_lossy(local.as_ref());
                        return Err(Error::Other(format!(
                            "unexpected XML root element: expected <{expected_root}>, got <{actual}>"
                        )));
                    }
                } else if local.as_ref() == b"Error" {
                    return Err(Error::Other(
                        "unexpected XML <Error> envelope in successful response".to_string(),
                    ));
                }
                state = DocState::Epilog;
            },
            (DocState::Prolog, Ok(Event::Eof)) => {
                return Err(Error::Other(match expected_root {
                    Some(root) => format!("empty XML response: expected <{root}>"),
                    None => "empty XML response".to_string(),
                }));
            },
            (DocState::Prolog, Ok(Event::Decl(d))) if at_start => {
                validate_xml_decl(&d)?;
                at_start = false;
            },
            (DocState::Prolog, Ok(Event::Decl(_))) => {
                return Err(Error::Other(
                    "misplaced or repeated XML declaration in prolog".to_string(),
                ));
            },
            (DocState::Prolog, Ok(Event::DocType(_))) if !seen_doctype => {
                let event_end = reader.buffer_position() as usize;
                validate_doctype_decl(&bytes[event_start..event_end])?;
                at_start = false;
                seen_doctype = true;
            },
            (DocState::Prolog, Ok(Event::DocType(_))) => {
                return Err(Error::Other("repeated DOCTYPE declaration in prolog".to_string()));
            },
            (DocState::Prolog, Ok(Event::Comment(_))) => {
                at_start = false;
            },
            (DocState::Prolog, Ok(Event::PI(pi))) => {
                validate_xml_pi(pi.as_ref())?;
                at_start = false;
            },
            (DocState::Prolog, Ok(Event::Text(t))) if t.as_ref().iter().all(is_xml10_whitespace) => {
                if !t.is_empty() {
                    at_start = false;
                }
            },
            (DocState::Prolog, Ok(_)) => {
                return Err(Error::Other("unexpected XML content before root element".to_string()));
            },
            (DocState::Element(depth), Ok(Event::Start(e))) => {
                validate_xml_element_with_ns(&e, &mut ns_stack, true)?;
                state = DocState::Element(
                    depth
                        .checked_add(1)
                        .ok_or_else(|| Error::Other("XML nesting depth overflow".to_string()))?,
                );
            },
            (DocState::Element(_), Ok(Event::Empty(e))) => {
                validate_xml_element_with_ns(&e, &mut ns_stack, false)?;
            },
            (DocState::Element(depth), Ok(Event::End(_))) => {
                ns_stack.pop();
                state = if depth == 1 {
                    DocState::Epilog
                } else {
                    DocState::Element(depth - 1)
                };
            },
            (DocState::Element(_), Ok(Event::Decl(_)) | Ok(Event::DocType(_))) => {
                return Err(Error::Other(
                    "misplaced XML declaration inside root element".to_string(),
                ));
            },
            (DocState::Element(_), Ok(Event::PI(pi))) => {
                validate_xml_pi(pi.as_ref())?;
            },
            (DocState::Element(_), Ok(Event::GeneralRef(r))) => {
                validate_xml_ref(r.as_ref())?;
            },
            (DocState::Element(_), Ok(Event::Text(t))) => {
                if find_bytes(t.as_ref(), b"]]>").is_some() {
                    return Err(Error::Other(
                        "forbidden ']]>' sequence in XML character data".to_string(),
                    ));
                }
            },
            (DocState::Element(_), Ok(Event::Eof)) => {
                return Err(Error::Other("truncated XML response: unclosed root element".to_string()));
            },
            (DocState::Element(_), Ok(_)) => {},
            (DocState::Epilog, Ok(Event::Eof)) => return Ok(()),
            (DocState::Epilog, Ok(Event::Comment(_))) => {},
            (DocState::Epilog, Ok(Event::PI(pi))) => {
                validate_xml_pi(pi.as_ref())?;
            },
            (DocState::Epilog, Ok(Event::Text(t))) if t.as_ref().iter().all(is_xml10_whitespace) => {},
            (DocState::Epilog, Ok(_)) => {
                return Err(Error::Other("unexpected trailing XML content after root element".to_string()));
            },
            (_, Err(err)) => {
                return Err(Error::Other(format!("invalid XML response: {err}")));
            },
        }
    }
}

const XSI_NS_URI_ESCAPED: &[u8] = b"http://www.w3.org/2001/XMLSchema-instanc&#101;";

fn encode_xml_attr_value(s: &str, quote: u8) -> Vec<u8> {
    let mut encoded = Vec::with_capacity(s.len());
    for &b in s.as_bytes() {
        match b {
            b'&' => encoded.extend_from_slice(b"&amp;"),
            b'<' => encoded.extend_from_slice(b"&lt;"),
            b'"' if quote == b'"' => encoded.extend_from_slice(b"&quot;"),
            b'\'' if quote == b'\'' => encoded.extend_from_slice(b"&apos;"),
            b'\r' => encoded.extend_from_slice(b"&#13;"),
            b'\n' => encoded.extend_from_slice(b"&#10;"),
            b'\t' => encoded.extend_from_slice(b"&#9;"),
            other => encoded.push(other),
        }
    }
    encoded
}

fn canonicalize_xml_ns_attr_value(
    raw: &[u8],
    quote: u8,
    neutralize_xsi_uri: bool,
) -> Option<Vec<u8>> {
    if !neutralize_xsi_uri && !raw.iter().any(|b| matches!(b, b'&' | b'\r' | b'\n' | b'\t')) {
        return None;
    }
    let normalized = normalize_and_unescape_xml_attr(raw).ok()?;
    if neutralize_xsi_uri && normalized.as_ref() == XSI_NS_URI {
        return (raw != XSI_NS_URI_ESCAPED).then(|| XSI_NS_URI_ESCAPED.to_vec());
    }
    if !raw.iter().any(|b| matches!(b, b'&' | b'\r' | b'\n' | b'\t')) {
        return None;
    }
    let encoded = encode_xml_attr_value(normalized.as_ref(), quote);
    (encoded.as_slice() != raw).then_some(encoded)
}

fn xsi_nil_true_canonical_token(raw: &[u8]) -> Option<&'static [u8]> {
    let normalized = normalize_and_unescape_xml_attr(raw).ok()?;
    // XML Schema `boolean` has fixed `whiteSpace="collapse"`. Since valid
    // lexical booleans contain no internal spaces, trimming XML 1.0 whitespace
    // matches `collapse` exactly.
    match normalized.trim_matches(|c| matches!(c, ' ' | '\t' | '\r' | '\n')) {
        "true" => Some(b"true"),
        "1" => Some(b"1"),
        _ => None,
    }
}

fn allocate_unique_xml_prefix(bytes: &[u8]) -> String {
    let base = "__ossify_xsi";
    if find_bytes(bytes, base.as_bytes()).is_none() {
        return base.to_string();
    }
    let mut n: usize = 0;
    loop {
        let candidate = format!("{base}{n}");
        if find_bytes(bytes, candidate.as_bytes()).is_none() {
            return candidate;
        }
        n += 1;
    }
}

struct CanonicalXml<'a> {
    bytes: Cow<'a, [u8]>,
    synthetic_xmlns_key: Option<String>,
}

/// `quick-xml` 0.39.4 has three XML namespace / `xsi:nil` limitations:
/// 1. It compares `xmlns`/`xmlns:*` URIs and `xsi:nil` values using raw,
///    unexpanded bytes without XML 1.0 §3.3.3 whitespace normalization or
///    XML Schema `boolean` whitespace collapsing.
/// 2. `ElementMapAccess::should_skip_subtree` evaluates `has_nil_attr` on
///    parent elements using the child's active namespace resolver, so a child
///    rebinding `p` to `XSI_NS_URI` can misinterpret an unrelated parent
///    `p:nil="1"` as `xsi:nil="true"`.
/// 3. Skipping an unknown subtree with `NsReader::read_to_end` under-pops
///    nested namespace scopes when a lookahead start tag is buffered, leaking
///    an ignored subtree's `xmlns:p` shadowing onto subsequent siblings.
///
/// When `:nil` appears in the document, we isolate genuine `{XSI_NS_URI}nil`
/// true attributes onto a collision-free dedicated prefix declared directly on
/// each nil element, while preserving user `xmlns:*` Infoset strings (escaping
/// the last byte of `XSI_NS_URI` so raw-byte `has_nil` only ever matches our
/// dedicated prefix) and leaving all non-XSI `*:nil` lexical values untouched.
/// The returned `synthetic_xmlns_key` (if any) is filtered from Serde map keys
/// so synthetic namespace declarations are never observable by strict
/// (`#[serde(deny_unknown_fields)]`) or map-capturing response models.
/// Call only after `ensure_xml_document` has verified XML 1.0 and Namespaces
/// 1.0 well-formedness. Allocates lazily only when a rewrite is actually needed.
fn normalize_xml_attr_literal_ws(raw: &[u8]) -> Option<Vec<u8>> {
    if !raw.iter().any(|b| matches!(b, b'\r' | b'\n' | b'\t')) {
        return None;
    }
    let mut out = Vec::with_capacity(raw.len());
    let mut k = 0;
    while k < raw.len() {
        match raw[k] {
            b'\r' => {
                out.push(b' ');
                if k + 1 < raw.len() && raw[k + 1] == b'\n' {
                    k += 2;
                } else {
                    k += 1;
                }
            },
            b'\n' | b'\t' => {
                out.push(b' ');
                k += 1;
            },
            other => {
                out.push(other);
                k += 1;
            },
        }
    }
    Some(out)
}

fn canonicalize_validated_xml_attrs(bytes: &[u8]) -> CanonicalXml<'_> {
    if !bytes.contains(&b'=') {
        return CanonicalXml {
            bytes: Cow::Borrowed(bytes),
            synthetic_xmlns_key: None,
        };
    }
    let has_xmlns = find_bytes(bytes, b"xmlns").is_some();
    let has_nil = has_xmlns && find_bytes(bytes, b":nil").is_some();
    let has_ws_chars = bytes.iter().any(|b| matches!(b, b'\r' | b'\n' | b'\t'));
    let has_amp = bytes.contains(&b'&');
    if !has_ws_chars
        && (!has_xmlns
            || (!has_amp && (!has_nil || find_bytes(bytes, b"XMLSchema-instance").is_none())))
    {
        return CanonicalXml {
            bytes: Cow::Borrowed(bytes),
            synthetic_xmlns_key: None,
        };
    }

    struct ParsedAttr<'a> {
        name: &'a [u8],
        name_start: usize,
        quote: u8,
        val_start: usize,
        val_end: usize,
    }

    let mut out: Option<Vec<u8>> = None;
    let mut copied_up_to = 0;
    let mut xsi_prefix: Option<String> = None;
    let mut ns_stack: Vec<Vec<(String, String)>> = Vec::new();
    let mut attrs: Vec<ParsedAttr<'_>> = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        let lt = bytes[i..]
            .iter()
            .position(|&b| b == b'<')
            .map_or(bytes.len(), |pos| i + pos);
        if lt == bytes.len() {
            break;
        }

        let rest = &bytes[lt..];
        if rest.starts_with(b"<!--") {
            i = find_bytes(&rest[4..], b"-->").map_or(bytes.len(), |end| lt + 4 + end + 3);
        } else if rest.starts_with(b"<![CDATA[") {
            i = find_bytes(&rest[9..], b"]]>").map_or(bytes.len(), |end| lt + 9 + end + 3);
        } else if rest.starts_with(b"<?") {
            i = find_bytes(&rest[2..], b"?>").map_or(bytes.len(), |end| lt + 2 + end + 2);
        } else if rest.starts_with(b"<!") {
            let mut j = lt + 2;
            let mut in_quote: Option<u8> = None;
            let mut bracket_depth: usize = 0;
            while j < bytes.len() {
                let b = bytes[j];
                if let Some(q) = in_quote {
                    if b == q {
                        in_quote = None;
                    }
                } else if bytes[j..].starts_with(b"<!--") {
                    if let Some(end) = find_bytes(&bytes[j + 4..], b"-->") {
                        j = j + 4 + end + 3;
                        continue;
                    }
                    j = bytes.len();
                    break;
                } else if bytes[j..].starts_with(b"<?") {
                    if let Some(end) = find_bytes(&bytes[j + 2..], b"?>") {
                        j = j + 2 + end + 2;
                        continue;
                    }
                    j = bytes.len();
                    break;
                } else {
                    match b {
                        b'"' | b'\'' => in_quote = Some(b),
                        b'[' => bracket_depth += 1,
                        b']' => bracket_depth = bracket_depth.saturating_sub(1),
                        b'>' if bracket_depth == 0 => {
                            j += 1;
                            break;
                        },
                        _ => {},
                    }
                }
                j += 1;
            }
            i = j;
        } else if rest.starts_with(b"</") {
            ns_stack.pop();
            i = rest
                .iter()
                .position(|&b| b == b'>')
                .map_or(bytes.len(), |pos| lt + pos + 1);
        } else {
            // Start or empty-element tag: collect all attributes first so
            // namespace declarations on this element apply to all its
            // attributes regardless of source order.
            attrs.clear();
            let mut is_empty_element = false;
            let mut j = lt + 1;
            while j < bytes.len() && !is_xml10_whitespace(&bytes[j]) && !matches!(bytes[j], b'/' | b'>') {
                j += 1;
            }

            while j < bytes.len() {
                while j < bytes.len() && is_xml10_whitespace(&bytes[j]) {
                    j += 1;
                }
                if j >= bytes.len() {
                    break;
                }
                if bytes[j] == b'>' {
                    j += 1;
                    break;
                }
                if bytes[j] == b'/' {
                    is_empty_element = true;
                    j = if j + 1 < bytes.len() && bytes[j + 1] == b'>' {
                        j + 2
                    } else {
                        j + 1
                    };
                    break;
                }

                let name_start = j;
                while j < bytes.len() && !is_xml10_whitespace(&bytes[j]) && bytes[j] != b'=' {
                    j += 1;
                }
                let attr_name = &bytes[name_start..j];
                while j < bytes.len() && is_xml10_whitespace(&bytes[j]) {
                    j += 1;
                }
                if j >= bytes.len() || bytes[j] != b'=' {
                    break;
                }
                j += 1;
                while j < bytes.len() && is_xml10_whitespace(&bytes[j]) {
                    j += 1;
                }
                if j >= bytes.len() || !matches!(bytes[j], b'"' | b'\'') {
                    break;
                }
                let quote = bytes[j];
                let val_start = j + 1;
                let Some(val_rel_end) = bytes[val_start..].iter().position(|&b| b == quote) else {
                    j = bytes.len();
                    break;
                };
                let val_end = val_start + val_rel_end;
                attrs.push(ParsedAttr {
                    name: attr_name,
                    name_start,
                    quote,
                    val_start,
                    val_end,
                });
                j = val_end + 1;
            }

            let mut frame: Vec<(String, String)> = Vec::new();
            for attr in &attrs {
                if let Some(prefix_bytes) = attr.name.strip_prefix(b"xmlns:")
                    && let Ok(prefix) = std::str::from_utf8(prefix_bytes)
                    && let Ok(uri) = normalize_and_unescape_xml_attr(&bytes[attr.val_start..attr.val_end])
                {
                    frame.push((prefix.to_owned(), uri.into_owned()));
                }
            }
            ns_stack.push(frame);

            for attr in &attrs {
                let attr_val = &bytes[attr.val_start..attr.val_end];
                if attr.name == b"xmlns" || attr.name.starts_with(b"xmlns:") {
                    let neutralize_xsi_uri = has_nil && attr.name.starts_with(b"xmlns:");
                    if let Some(replacement) =
                        canonicalize_xml_ns_attr_value(attr_val, attr.quote, neutralize_xsi_uri)
                    {
                        let buf = out.get_or_insert_with(|| Vec::with_capacity(bytes.len()));
                        buf.extend_from_slice(&bytes[copied_up_to..attr.val_start]);
                        buf.extend_from_slice(&replacement);
                        copied_up_to = attr.val_end;
                    }
                } else if has_nil
                    && let Some(prefix_bytes) = attr.name.strip_suffix(b":nil")
                    && let Ok(prefix) = std::str::from_utf8(prefix_bytes)
                    && resolve_xml_ns_prefix(&ns_stack, prefix) == Some(XSI_NS_URI)
                    && let Some(canonical_true) = xsi_nil_true_canonical_token(attr_val)
                {
                    let prefix = xsi_prefix.get_or_insert_with(|| allocate_unique_xml_prefix(bytes));
                    let buf = out.get_or_insert_with(|| Vec::with_capacity(bytes.len() + 96));
                    buf.extend_from_slice(&bytes[copied_up_to..attr.name_start]);
                    buf.extend_from_slice(b"xmlns:");
                    buf.extend_from_slice(prefix.as_bytes());
                    buf.extend_from_slice(b"=\"");
                    buf.extend_from_slice(XSI_NS_URI.as_bytes());
                    buf.extend_from_slice(b"\" ");
                    buf.extend_from_slice(prefix.as_bytes());
                    buf.extend_from_slice(b":nil=\"");
                    buf.extend_from_slice(canonical_true);
                    buf.push(b'"');
                    copied_up_to = attr.val_end + 1;
                } else if let Some(replacement) = normalize_xml_attr_literal_ws(attr_val) {
                    let buf = out.get_or_insert_with(|| Vec::with_capacity(bytes.len()));
                    buf.extend_from_slice(&bytes[copied_up_to..attr.val_start]);
                    buf.extend_from_slice(&replacement);
                    copied_up_to = attr.val_end;
                }
            }

            if is_empty_element {
                ns_stack.pop();
            }
            i = j;
        }
    }

    let bytes = match out {
        Some(mut buf) => {
            buf.extend_from_slice(&bytes[copied_up_to..]);
            Cow::Owned(buf)
        },
        None => Cow::Borrowed(bytes),
    };
    let synthetic_xmlns_key = xsi_prefix.map(|prefix| format!("@xmlns:{prefix}"));
    CanonicalXml {
        bytes,
        synthetic_xmlns_key,
    }
}

struct XmlKeyUnitVariant<E>(PhantomData<E>);

impl<'de, E: serde::de::Error> serde::de::VariantAccess<'de> for XmlKeyUnitVariant<E> {
    type Error = E;

    fn unit_variant(self) -> std::result::Result<(), Self::Error> {
        Ok(())
    }

    fn newtype_variant_seed<T: serde::de::DeserializeSeed<'de>>(
        self,
        _seed: T,
    ) -> std::result::Result<T::Value, Self::Error> {
        Err(E::invalid_type(serde::de::Unexpected::UnitVariant, &"newtype variant"))
    }

    fn tuple_variant<V: Visitor<'de>>(
        self,
        _len: usize,
        _visitor: V,
    ) -> std::result::Result<V::Value, Self::Error> {
        Err(E::invalid_type(serde::de::Unexpected::UnitVariant, &"tuple variant"))
    }

    fn struct_variant<V: Visitor<'de>>(
        self,
        _fields: &'static [&'static str],
        _visitor: V,
    ) -> std::result::Result<V::Value, Self::Error> {
        Err(E::invalid_type(serde::de::Unexpected::UnitVariant, &"struct variant"))
    }
}

struct XmlKeyDeserializer<E> {
    key: String,
    _error: PhantomData<E>,
}

impl<E> XmlKeyDeserializer<E> {
    fn new(key: String) -> Self {
        Self {
            key,
            _error: PhantomData,
        }
    }
}

macro_rules! xml_key_parse_num {
    ($method:ident, $visit:ident, $ty:ty) => {
        fn $method<V: Visitor<'de>>(self, visitor: V) -> std::result::Result<V::Value, Self::Error> {
            match self.key.parse::<$ty>() {
                Ok(parsed) => visitor.$visit(parsed),
                Err(_) => visitor.visit_string(self.key),
            }
        }
    };
}

impl<'de, E: serde::de::Error> Deserializer<'de> for XmlKeyDeserializer<E> {
    type Error = E;

    serde::forward_to_deserialize_any! {
        char str string
        bytes byte_buf
        seq tuple tuple_struct
        map struct
        ignored_any
    }

    fn deserialize_any<V: Visitor<'de>>(self, visitor: V) -> std::result::Result<V::Value, Self::Error> {
        self.deserialize_identifier(visitor)
    }

    fn deserialize_identifier<V: Visitor<'de>>(
        self,
        visitor: V,
    ) -> std::result::Result<V::Value, Self::Error> {
        visitor.visit_string(self.key)
    }

    fn deserialize_bool<V: Visitor<'de>>(
        self,
        visitor: V,
    ) -> std::result::Result<V::Value, Self::Error> {
        match self.key.as_str() {
            "true" | "1" => visitor.visit_bool(true),
            "false" | "0" => visitor.visit_bool(false),
            _ => visitor.visit_string(self.key),
        }
    }

    xml_key_parse_num!(deserialize_i8, visit_i8, i8);
    xml_key_parse_num!(deserialize_i16, visit_i16, i16);
    xml_key_parse_num!(deserialize_i32, visit_i32, i32);
    xml_key_parse_num!(deserialize_i64, visit_i64, i64);
    xml_key_parse_num!(deserialize_i128, visit_i128, i128);
    xml_key_parse_num!(deserialize_u8, visit_u8, u8);
    xml_key_parse_num!(deserialize_u16, visit_u16, u16);
    xml_key_parse_num!(deserialize_u32, visit_u32, u32);
    xml_key_parse_num!(deserialize_u64, visit_u64, u64);
    xml_key_parse_num!(deserialize_u128, visit_u128, u128);
    xml_key_parse_num!(deserialize_f32, visit_f32, f32);
    xml_key_parse_num!(deserialize_f64, visit_f64, f64);

    fn deserialize_unit<V: Visitor<'de>>(
        self,
        visitor: V,
    ) -> std::result::Result<V::Value, Self::Error> {
        visitor.visit_unit()
    }

    fn deserialize_unit_struct<V: Visitor<'de>>(
        self,
        _name: &'static str,
        visitor: V,
    ) -> std::result::Result<V::Value, Self::Error> {
        visitor.visit_unit()
    }

    fn deserialize_option<V: Visitor<'de>>(
        self,
        visitor: V,
    ) -> std::result::Result<V::Value, Self::Error> {
        if self.key.is_empty() {
            visitor.visit_none()
        } else {
            visitor.visit_some(self)
        }
    }

    fn deserialize_newtype_struct<V: Visitor<'de>>(
        self,
        _name: &'static str,
        visitor: V,
    ) -> std::result::Result<V::Value, Self::Error> {
        visitor.visit_newtype_struct(self)
    }

    fn deserialize_enum<V: Visitor<'de>>(
        self,
        _name: &'static str,
        _variants: &'static [&'static str],
        visitor: V,
    ) -> std::result::Result<V::Value, Self::Error> {
        visitor.visit_enum(self)
    }
}

impl<'de, E: serde::de::Error> serde::de::EnumAccess<'de> for XmlKeyDeserializer<E> {
    type Error = E;
    type Variant = XmlKeyUnitVariant<E>;

    fn variant_seed<V: serde::de::DeserializeSeed<'de>>(
        self,
        seed: V,
    ) -> std::result::Result<(V::Value, Self::Variant), Self::Error> {
        let val = seed.deserialize(self)?;
        Ok((val, XmlKeyUnitVariant(PhantomData)))
    }
}

struct SyntheticXmlnsFilterSeed<'a, S> {
    inner: S,
    skip_key: &'a str,
}

impl<'de, 'a, S> serde::de::DeserializeSeed<'de> for SyntheticXmlnsFilterSeed<'a, S>
where
    S: serde::de::DeserializeSeed<'de>,
{
    type Value = S::Value;

    fn deserialize<D>(self, deserializer: D) -> std::result::Result<Self::Value, D::Error>
    where
        D: Deserializer<'de>,
    {
        self.inner.deserialize(SyntheticXmlnsFilterDeserializer {
            inner: deserializer,
            skip_key: self.skip_key,
        })
    }
}

struct SyntheticXmlnsFilterMapAccess<'a, A> {
    inner: A,
    skip_key: &'a str,
}

impl<'de, 'a, A> MapAccess<'de> for SyntheticXmlnsFilterMapAccess<'a, A>
where
    A: MapAccess<'de>,
{
    type Error = A::Error;

    fn next_key_seed<K>(&mut self, seed: K) -> std::result::Result<Option<K::Value>, Self::Error>
    where
        K: serde::de::DeserializeSeed<'de>,
    {
        loop {
            let Some(key) = self.inner.next_key::<String>()? else {
                return Ok(None);
            };
            if key == self.skip_key {
                let _ = self.inner.next_value::<serde::de::IgnoredAny>()?;
                continue;
            }
            return seed.deserialize(XmlKeyDeserializer::new(key)).map(Some);
        }
    }

    fn next_value_seed<V>(&mut self, seed: V) -> std::result::Result<V::Value, Self::Error>
    where
        V: serde::de::DeserializeSeed<'de>,
    {
        self.inner.next_value_seed(SyntheticXmlnsFilterSeed {
            inner: seed,
            skip_key: self.skip_key,
        })
    }
}

struct SyntheticXmlnsFilterSeqAccess<'a, A> {
    inner: A,
    skip_key: &'a str,
}

impl<'de, 'a, A> serde::de::SeqAccess<'de> for SyntheticXmlnsFilterSeqAccess<'a, A>
where
    A: serde::de::SeqAccess<'de>,
{
    type Error = A::Error;

    fn next_element_seed<T>(&mut self, seed: T) -> std::result::Result<Option<T::Value>, Self::Error>
    where
        T: serde::de::DeserializeSeed<'de>,
    {
        self.inner.next_element_seed(SyntheticXmlnsFilterSeed {
            inner: seed,
            skip_key: self.skip_key,
        })
    }

    fn size_hint(&self) -> Option<usize> {
        self.inner.size_hint()
    }
}

struct SyntheticXmlnsFilterVariantAccess<'a, V> {
    inner: V,
    skip_key: &'a str,
}

impl<'de, 'a, A> serde::de::VariantAccess<'de> for SyntheticXmlnsFilterVariantAccess<'a, A>
where
    A: serde::de::VariantAccess<'de>,
{
    type Error = A::Error;

    fn unit_variant(self) -> std::result::Result<(), Self::Error> {
        self.inner.unit_variant()
    }

    fn newtype_variant_seed<T>(self, seed: T) -> std::result::Result<T::Value, Self::Error>
    where
        T: serde::de::DeserializeSeed<'de>,
    {
        self.inner.newtype_variant_seed(SyntheticXmlnsFilterSeed {
            inner: seed,
            skip_key: self.skip_key,
        })
    }

    fn tuple_variant<V>(self, len: usize, visitor: V) -> std::result::Result<V::Value, Self::Error>
    where
        V: Visitor<'de>,
    {
        self.inner.tuple_variant(
            len,
            SyntheticXmlnsFilterVisitor {
                inner: visitor,
                skip_key: self.skip_key,
            },
        )
    }

    fn struct_variant<V>(
        self,
        fields: &'static [&'static str],
        visitor: V,
    ) -> std::result::Result<V::Value, Self::Error>
    where
        V: Visitor<'de>,
    {
        self.inner.struct_variant(
            fields,
            SyntheticXmlnsFilterVisitor {
                inner: visitor,
                skip_key: self.skip_key,
            },
        )
    }
}

struct SyntheticXmlnsFilterEnumAccess<'a, A> {
    inner: A,
    skip_key: &'a str,
}

impl<'de, 'a, A> serde::de::EnumAccess<'de> for SyntheticXmlnsFilterEnumAccess<'a, A>
where
    A: serde::de::EnumAccess<'de>,
{
    type Error = A::Error;
    type Variant = SyntheticXmlnsFilterVariantAccess<'a, A::Variant>;

    fn variant_seed<V>(self, seed: V) -> std::result::Result<(V::Value, Self::Variant), Self::Error>
    where
        V: serde::de::DeserializeSeed<'de>,
    {
        let (val, variant) = self.inner.variant_seed(seed)?;
        Ok((
            val,
            SyntheticXmlnsFilterVariantAccess {
                inner: variant,
                skip_key: self.skip_key,
            },
        ))
    }
}

struct SyntheticXmlnsFilterVisitor<'a, V> {
    inner: V,
    skip_key: &'a str,
}

impl<'de, 'a, V> Visitor<'de> for SyntheticXmlnsFilterVisitor<'a, V>
where
    V: Visitor<'de>,
{
    type Value = V::Value;

    fn expecting(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.inner.expecting(formatter)
    }

    fn visit_bool<E: serde::de::Error>(self, v: bool) -> std::result::Result<Self::Value, E> {
        self.inner.visit_bool(v)
    }

    fn visit_i8<E: serde::de::Error>(self, v: i8) -> std::result::Result<Self::Value, E> {
        self.inner.visit_i8(v)
    }

    fn visit_i16<E: serde::de::Error>(self, v: i16) -> std::result::Result<Self::Value, E> {
        self.inner.visit_i16(v)
    }

    fn visit_i32<E: serde::de::Error>(self, v: i32) -> std::result::Result<Self::Value, E> {
        self.inner.visit_i32(v)
    }

    fn visit_i64<E: serde::de::Error>(self, v: i64) -> std::result::Result<Self::Value, E> {
        self.inner.visit_i64(v)
    }

    fn visit_i128<E: serde::de::Error>(self, v: i128) -> std::result::Result<Self::Value, E> {
        self.inner.visit_i128(v)
    }

    fn visit_u8<E: serde::de::Error>(self, v: u8) -> std::result::Result<Self::Value, E> {
        self.inner.visit_u8(v)
    }

    fn visit_u16<E: serde::de::Error>(self, v: u16) -> std::result::Result<Self::Value, E> {
        self.inner.visit_u16(v)
    }

    fn visit_u32<E: serde::de::Error>(self, v: u32) -> std::result::Result<Self::Value, E> {
        self.inner.visit_u32(v)
    }

    fn visit_u64<E: serde::de::Error>(self, v: u64) -> std::result::Result<Self::Value, E> {
        self.inner.visit_u64(v)
    }

    fn visit_u128<E: serde::de::Error>(self, v: u128) -> std::result::Result<Self::Value, E> {
        self.inner.visit_u128(v)
    }

    fn visit_f32<E: serde::de::Error>(self, v: f32) -> std::result::Result<Self::Value, E> {
        self.inner.visit_f32(v)
    }

    fn visit_f64<E: serde::de::Error>(self, v: f64) -> std::result::Result<Self::Value, E> {
        self.inner.visit_f64(v)
    }

    fn visit_char<E: serde::de::Error>(self, v: char) -> std::result::Result<Self::Value, E> {
        self.inner.visit_char(v)
    }

    fn visit_str<E: serde::de::Error>(self, v: &str) -> std::result::Result<Self::Value, E> {
        self.inner.visit_str(v)
    }

    fn visit_borrowed_str<E: serde::de::Error>(
        self,
        v: &'de str,
    ) -> std::result::Result<Self::Value, E> {
        self.inner.visit_borrowed_str(v)
    }

    fn visit_string<E: serde::de::Error>(self, v: String) -> std::result::Result<Self::Value, E> {
        self.inner.visit_string(v)
    }

    fn visit_bytes<E: serde::de::Error>(self, v: &[u8]) -> std::result::Result<Self::Value, E> {
        self.inner.visit_bytes(v)
    }

    fn visit_borrowed_bytes<E: serde::de::Error>(
        self,
        v: &'de [u8],
    ) -> std::result::Result<Self::Value, E> {
        self.inner.visit_borrowed_bytes(v)
    }

    fn visit_byte_buf<E: serde::de::Error>(self, v: Vec<u8>) -> std::result::Result<Self::Value, E> {
        self.inner.visit_byte_buf(v)
    }

    fn visit_none<E: serde::de::Error>(self) -> std::result::Result<Self::Value, E> {
        self.inner.visit_none()
    }

    fn visit_some<D: Deserializer<'de>>(
        self,
        deserializer: D,
    ) -> std::result::Result<Self::Value, D::Error> {
        self.inner.visit_some(SyntheticXmlnsFilterDeserializer {
            inner: deserializer,
            skip_key: self.skip_key,
        })
    }

    fn visit_unit<E: serde::de::Error>(self) -> std::result::Result<Self::Value, E> {
        self.inner.visit_unit()
    }

    fn visit_newtype_struct<D: Deserializer<'de>>(
        self,
        deserializer: D,
    ) -> std::result::Result<Self::Value, D::Error> {
        self.inner.visit_newtype_struct(SyntheticXmlnsFilterDeserializer {
            inner: deserializer,
            skip_key: self.skip_key,
        })
    }

    fn visit_seq<A: serde::de::SeqAccess<'de>>(
        self,
        seq: A,
    ) -> std::result::Result<Self::Value, A::Error> {
        self.inner.visit_seq(SyntheticXmlnsFilterSeqAccess {
            inner: seq,
            skip_key: self.skip_key,
        })
    }

    fn visit_map<A: MapAccess<'de>>(self, map: A) -> std::result::Result<Self::Value, A::Error> {
        self.inner.visit_map(SyntheticXmlnsFilterMapAccess {
            inner: map,
            skip_key: self.skip_key,
        })
    }

    fn visit_enum<A: serde::de::EnumAccess<'de>>(
        self,
        data: A,
    ) -> std::result::Result<Self::Value, A::Error> {
        self.inner.visit_enum(SyntheticXmlnsFilterEnumAccess {
            inner: data,
            skip_key: self.skip_key,
        })
    }
}

struct SyntheticXmlnsFilterDeserializer<'a, D> {
    inner: D,
    skip_key: &'a str,
}

macro_rules! forward_filtered_xml_de {
    ($($method:ident),* $(,)?) => {
        $(
            fn $method<V: Visitor<'de>>(self, visitor: V) -> std::result::Result<V::Value, Self::Error> {
                self.inner.$method(SyntheticXmlnsFilterVisitor {
                    inner: visitor,
                    skip_key: self.skip_key,
                })
            }
        )*
    };
}

impl<'de, 'a, D> Deserializer<'de> for SyntheticXmlnsFilterDeserializer<'a, D>
where
    D: Deserializer<'de>,
{
    type Error = D::Error;

    forward_filtered_xml_de!(
        deserialize_any,
        deserialize_bool,
        deserialize_i8,
        deserialize_i16,
        deserialize_i32,
        deserialize_i64,
        deserialize_i128,
        deserialize_u8,
        deserialize_u16,
        deserialize_u32,
        deserialize_u64,
        deserialize_u128,
        deserialize_f32,
        deserialize_f64,
        deserialize_char,
        deserialize_str,
        deserialize_string,
        deserialize_bytes,
        deserialize_byte_buf,
        deserialize_option,
        deserialize_unit,
        deserialize_seq,
        deserialize_map,
        deserialize_identifier,
        deserialize_ignored_any,
    );

    fn deserialize_unit_struct<V: Visitor<'de>>(
        self,
        name: &'static str,
        visitor: V,
    ) -> std::result::Result<V::Value, Self::Error> {
        self.inner.deserialize_unit_struct(
            name,
            SyntheticXmlnsFilterVisitor {
                inner: visitor,
                skip_key: self.skip_key,
            },
        )
    }

    fn deserialize_newtype_struct<V: Visitor<'de>>(
        self,
        name: &'static str,
        visitor: V,
    ) -> std::result::Result<V::Value, Self::Error> {
        self.inner.deserialize_newtype_struct(
            name,
            SyntheticXmlnsFilterVisitor {
                inner: visitor,
                skip_key: self.skip_key,
            },
        )
    }

    fn deserialize_tuple<V: Visitor<'de>>(
        self,
        len: usize,
        visitor: V,
    ) -> std::result::Result<V::Value, Self::Error> {
        self.inner.deserialize_tuple(
            len,
            SyntheticXmlnsFilterVisitor {
                inner: visitor,
                skip_key: self.skip_key,
            },
        )
    }

    fn deserialize_tuple_struct<V: Visitor<'de>>(
        self,
        name: &'static str,
        len: usize,
        visitor: V,
    ) -> std::result::Result<V::Value, Self::Error> {
        self.inner.deserialize_tuple_struct(
            name,
            len,
            SyntheticXmlnsFilterVisitor {
                inner: visitor,
                skip_key: self.skip_key,
            },
        )
    }

    fn deserialize_struct<V: Visitor<'de>>(
        self,
        name: &'static str,
        fields: &'static [&'static str],
        visitor: V,
    ) -> std::result::Result<V::Value, Self::Error> {
        self.inner.deserialize_struct(
            name,
            fields,
            SyntheticXmlnsFilterVisitor {
                inner: visitor,
                skip_key: self.skip_key,
            },
        )
    }

    fn deserialize_enum<V: Visitor<'de>>(
        self,
        name: &'static str,
        variants: &'static [&'static str],
        visitor: V,
    ) -> std::result::Result<V::Value, Self::Error> {
        self.inner.deserialize_enum(
            name,
            variants,
            SyntheticXmlnsFilterVisitor {
                inner: visitor,
                skip_key: self.skip_key,
            },
        )
    }
}

fn deserialize_validated_xml<T: DeserializeOwned>(xml: &[u8]) -> std::result::Result<T, quick_xml::DeError> {
    let canonical = canonicalize_validated_xml_attrs(xml);
    let xml = preserve_xml10_eols(canonical.bytes.as_ref());
    match canonical.synthetic_xmlns_key {
        Some(ref skip_key) => {
            let mut de = quick_xml::de::Deserializer::from_reader(xml.as_ref());
            T::deserialize(SyntheticXmlnsFilterDeserializer {
                inner: &mut de,
                skip_key: skip_key.as_str(),
            })
        },
        None => quick_xml::de::from_reader(xml.as_ref()),
    }
}

async fn decode_strict_xml<T: DeserializeOwned>(
    resp: reqwest::Response,
    expected_root: Option<&str>,
) -> Result<T> {
    let bytes = resp.bytes().await?;
    let xml = strip_single_utf8_bom(bytes.as_ref())?;
    let xml_str = std::str::from_utf8(xml)
        .map_err(|err| Error::Other(format!("invalid UTF-8 in XML response: {err}")))?;
    ensure_xml10_chars(xml_str)?;
    ensure_xml_document(xml, expected_root)?;
    Ok(deserialize_validated_xml(xml)?)
}

/// Response processor for XML responses whose root element name and single-root
/// document boundaries must be verified before deserializing into `T`.
pub struct XmlResponseProcessor<T>(PhantomData<T>);

impl<T> ResponseProcessor for XmlResponseProcessor<T>
where
    T: DeserializeOwned + XmlRoot,
{
    type Output = T;

    async fn from_response(resp: reqwest::Response) -> Result<Self::Output> {
        let status = resp.status();
        if status.is_success() {
            validate_utf8_content_type_headers(
                resp.headers(),
                &["application/xml", "text/xml"],
                BodyFormat::Xml,
            )?;
            decode_strict_xml(resp, Some(T::ROOT_TAG)).await
        } else {
            Err(process_response_error(resp).await)
        }
    }
}

fn skip_json_ws(bytes: &[u8], pos: &mut usize) {
    while *pos < bytes.len() && matches!(bytes[*pos], b' ' | b'\t' | b'\r' | b'\n') {
        *pos += 1;
    }
}

fn skip_validated_json_string(bytes: &[u8], pos: &mut usize) {
    debug_assert_eq!(bytes.get(*pos), Some(&b'"'));
    *pos += 1;
    while *pos < bytes.len() {
        match bytes[*pos] {
            b'\\' => *pos += 2,
            b'"' => {
                *pos += 1;
                return;
            },
            _ => *pos += 1,
        }
    }
}

fn skip_validated_json_value(bytes: &[u8], pos: &mut usize) {
    match bytes.get(*pos) {
        Some(&b'"') => skip_validated_json_string(bytes, pos),
        Some(&b'{' | &b'[') => {
            let mut depth = 0usize;
            while *pos < bytes.len() {
                match bytes[*pos] {
                    b'"' => skip_validated_json_string(bytes, pos),
                    b'{' | b'[' => {
                        depth += 1;
                        *pos += 1;
                    },
                    b'}' | b']' => {
                        depth -= 1;
                        *pos += 1;
                        if depth == 0 {
                            return;
                        }
                    },
                    _ => *pos += 1,
                }
            }
        },
        _ => {
            while *pos < bytes.len()
                && !matches!(bytes[*pos], b' ' | b'\t' | b'\r' | b'\n' | b',' | b'}' | b']')
            {
                *pos += 1;
            }
        },
    }
}

fn ensure_json_not_error(json_str: &str, require_object_root: bool) -> Result<()> {
    // Validate full RFC 8259 JSON syntax via `IgnoredAny` (which uses `serde_json`'s
    // `ignore_value` without forcing arbitrary numeric tokens like `1e400` through `f64`,
    // keeping `serde_json/raw_value` payloads decodable when `arbitrary_precision` is off).
    let mut de = serde_json::Deserializer::from_str(json_str);
    IgnoredAny::deserialize(&mut de)?;
    de.end()?;

    let bytes = json_str.as_bytes();
    let mut pos = 0;
    skip_json_ws(bytes, &mut pos);
    if bytes.get(pos) != Some(&b'{') {
        return if require_object_root {
            Err(Error::Other(
                "unexpected non-object JSON response body".to_string(),
            ))
        } else {
            Ok(())
        };
    }

    const BIT_CODE_UPPER: u8 = 1 << 0;
    const BIT_CODE_LOWER: u8 = 1 << 1;
    const BIT_MSG_UPPER: u8 = 1 << 2;
    const BIT_MSG_LOWER: u8 = 1 << 3;
    const BIT_ERROR: u8 = 1 << 4;
    const BIT_DETAIL: u8 = 1 << 5;

    let mut seen_bits = 0u8;
    let mut oss_code_json: Option<&str> = None;
    let mut has_oss_message = false;
    let mut lance_error_json: Option<&str> = None;
    let mut has_lance_detail = false;
    let mut duplicate_envelope_key: Option<&'static str> = None;

    pos += 1; // consume '{'
    skip_json_ws(bytes, &mut pos);
    while pos < bytes.len() && bytes[pos] != b'}' {
        let key_start = pos;
        skip_validated_json_string(bytes, &mut pos);
        let key_json = &json_str[key_start..pos];

        skip_json_ws(bytes, &mut pos);
        if bytes.get(pos) == Some(&b':') {
            pos += 1;
        }
        skip_json_ws(bytes, &mut pos);

        let val_start = pos;
        skip_validated_json_value(bytes, &mut pos);
        let val_json = &json_str[val_start..pos];

        let decoded_key: Option<std::borrow::Cow<'_, str>> = if key_json.contains('\\') {
            serde_json::from_str::<String>(key_json).ok().map(std::borrow::Cow::Owned)
        } else {
            Some(std::borrow::Cow::Borrowed(&key_json[1..key_json.len() - 1]))
        };
        if let Some(key) = decoded_key.as_deref()
            && let Some((bit, canonical)) = match key {
                "Code" => Some((BIT_CODE_UPPER, "Code")),
                "code" => Some((BIT_CODE_LOWER, "code")),
                "Message" => Some((BIT_MSG_UPPER, "Message")),
                "message" => Some((BIT_MSG_LOWER, "message")),
                "error" => Some((BIT_ERROR, "error")),
                "detail" => Some((BIT_DETAIL, "detail")),
                _ => None,
            }
        {
            if seen_bits & bit != 0 {
                duplicate_envelope_key.get_or_insert(canonical);
            }
            seen_bits |= bit;

            if val_json.starts_with('"') {
                match canonical {
                    "Code" | "code" => {
                        oss_code_json.get_or_insert(val_json);
                    },
                    "Message" => {
                        has_oss_message = true;
                    },
                    "message" => {
                        has_oss_message = true;
                        has_lance_detail = true;
                    },
                    "error" => {
                        lance_error_json.get_or_insert(val_json);
                    },
                    "detail" => {
                        has_lance_detail = true;
                    },
                    _ => {},
                }
            } else if canonical == "code"
                && (val_json.parse::<i64>().is_ok() || val_json.parse::<u64>().is_ok())
            {
                has_lance_detail = true;
            }
        }

        skip_json_ws(bytes, &mut pos);
        if bytes.get(pos) == Some(&b',') {
            pos += 1;
            skip_json_ws(bytes, &mut pos);
        }
    }

    if let Some(code_json) = oss_code_json.filter(|_| has_oss_message) {
        let code = serde_json::from_str::<String>(code_json).unwrap_or_else(|_| code_json.to_owned());
        return Err(Error::Other(format!(
            "unexpected OSS error envelope in successful JSON response: {code}"
        )));
    }
    if let Some(error_json) = lance_error_json.filter(|_| has_lance_detail) {
        let error =
            serde_json::from_str::<String>(error_json).unwrap_or_else(|_| error_json.to_owned());
        return Err(Error::Other(format!(
            "unexpected Lance error envelope in successful JSON response: {error}"
        )));
    }
    if let Some(key) = duplicate_envelope_key {
        return Err(Error::Other(format!(
            "duplicate error-envelope key '{key}' in successful JSON response"
        )));
    }
    Ok(())
}

static OSSIFY_NUMBER_TOKEN: std::sync::LazyLock<Box<str>> =
    std::sync::LazyLock::new(|| "$serde_json::private::Number".into());

static OSSIFY_LITERAL_TOKEN: std::sync::LazyLock<Box<str>> =
    std::sync::LazyLock::new(|| "$serde_json::private::Number".into());

fn ossify_number_token() -> &'static str {
    &OSSIFY_NUMBER_TOKEN
}

fn ossify_literal_token() -> &'static str {
    &OSSIFY_LITERAL_TOKEN
}

pub(crate) fn is_serde_json_number_map_access<A>() -> bool {
    std::any::type_name::<A>().contains("NumberDeserializer")
}

fn is_serde_json_raw_map_access<A>() -> bool {
    let name = std::any::type_name::<A>();
    name.starts_with("serde_json::")
        && (name.ends_with("::OwnedRawDeserializer") || name.contains("::BorrowedRawDeserializer"))
}

pub(crate) fn is_serde_content_map_access<A>() -> bool {
    let name = std::any::type_name::<A>();
    (name.contains("::private::de::") || name.contains("::__private::de::"))
        && (name.contains("MapRefDeserializer<")
            || name.contains("MapDeserializer<")
            || name.contains("FlatMapAccess<")
            || name.contains("FlatStructAccess<"))
}

pub(crate) struct ProvenanceKey {
    pub(crate) key: String,
    pub(crate) is_ossify_stamped_number: bool,
    pub(crate) is_ossify_stamped_literal: bool,
}

impl<'de> Deserialize<'de> for ProvenanceKey {
    fn deserialize<D>(deserializer: D) -> std::result::Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        struct KeyVisitor;

        impl<'de> Visitor<'de> for KeyVisitor {
            type Value = ProvenanceKey;

            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("a JSON object key")
            }

            fn visit_borrowed_str<E: de::Error>(
                self,
                v: &'de str,
            ) -> std::result::Result<Self::Value, E> {
                let num_tok = ossify_number_token();
                let lit_tok = ossify_literal_token();
                let is_num = std::ptr::eq(v.as_ptr(), num_tok.as_ptr()) && v.len() == num_tok.len();
                let is_lit = std::ptr::eq(v.as_ptr(), lit_tok.as_ptr()) && v.len() == lit_tok.len();
                Ok(ProvenanceKey {
                    key: v.to_owned(),
                    is_ossify_stamped_number: is_num,
                    is_ossify_stamped_literal: is_lit,
                })
            }

            fn visit_str<E: de::Error>(self, v: &str) -> std::result::Result<Self::Value, E> {
                Ok(ProvenanceKey {
                    key: v.to_owned(),
                    is_ossify_stamped_number: false,
                    is_ossify_stamped_literal: false,
                })
            }

            fn visit_string<E: de::Error>(self, v: String) -> std::result::Result<Self::Value, E> {
                Ok(ProvenanceKey {
                    key: v,
                    is_ossify_stamped_number: false,
                    is_ossify_stamped_literal: false,
                })
            }
        }

        deserializer.deserialize_str(KeyVisitor)
    }
}

pub(crate) fn serde_json_arbitrary_precision_enabled() -> bool {
    static ENABLED: std::sync::LazyLock<bool> =
        std::sync::LazyLock::new(|| serde_json::from_str::<serde_json::Number>("1e400").is_ok());
    *ENABLED
}

fn serde_json_buffers_negative_zero() -> bool {
    static BUFFERS_NEG_ZERO: std::sync::LazyLock<bool> = std::sync::LazyLock::new(|| {
        struct ProbeVisitor;

        impl<'de> Visitor<'de> for ProbeVisitor {
            type Value = bool;

            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("a JSON number")
            }

            fn visit_i64<E: de::Error>(self, _: i64) -> std::result::Result<bool, E> {
                Ok(false)
            }

            fn visit_u64<E: de::Error>(self, _: u64) -> std::result::Result<bool, E> {
                Ok(false)
            }

            fn visit_f64<E: de::Error>(self, _: f64) -> std::result::Result<bool, E> {
                Ok(false)
            }

            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> std::result::Result<bool, A::Error> {
                while map.next_entry::<de::IgnoredAny, de::IgnoredAny>()?.is_some() {}
                Ok(true)
            }
        }

        let mut de = serde_json::Deserializer::from_str("-0");
        de.deserialize_any(ProbeVisitor).unwrap_or(false)
    });
    *BUFFERS_NEG_ZERO
}

pub(crate) fn is_arbitrary_precision_number_token(raw: &str) -> bool {
    if raw == "-0" {
        return serde_json_buffers_negative_zero();
    }
    if raw.is_empty() || raw.trim() != raw || raw.parse::<i64>().is_ok() || raw.parse::<u64>().is_ok() {
        return false;
    }
    raw.parse::<serde_json::Number>()
        .is_ok_and(|n| !n.is_i64() && !n.is_u64() && n.to_string() == raw)
}

struct RejectStampedNumberMapAccess<A> {
    inner: A,
    checked: bool,
}

impl<A> RejectStampedNumberMapAccess<A> {
    fn new(inner: A) -> Self {
        Self { inner, checked: false }
    }
}

impl<'de, A: MapAccess<'de>> MapAccess<'de> for RejectStampedNumberMapAccess<A> {
    type Error = A::Error;

    fn next_key_seed<K: DeserializeSeed<'de>>(
        &mut self,
        seed: K,
    ) -> std::result::Result<Option<K::Value>, Self::Error> {
        if !self.checked {
            self.checked = true;
            let Some(first_key) = self.inner.next_key::<ProvenanceKey>()? else {
                return Ok(None);
            };
            if first_key.is_ossify_stamped_number {
                return Err(de::Error::invalid_type(
                    Unexpected::Other("a JSON number"),
                    &"a JSON object",
                ));
            }
            return seed
                .deserialize(de::value::StringDeserializer::new(first_key.key))
                .map(Some);
        }
        self.inner.next_key_seed(seed)
    }

    fn next_value_seed<V: DeserializeSeed<'de>>(
        &mut self,
        seed: V,
    ) -> std::result::Result<V::Value, Self::Error> {
        self.inner.next_value_seed(seed)
    }
}

struct StampedNumberMapAccess<A>(A);

impl<'de, A: MapAccess<'de>> MapAccess<'de> for StampedNumberMapAccess<A> {
    type Error = A::Error;

    fn next_key_seed<K: DeserializeSeed<'de>>(
        &mut self,
        seed: K,
    ) -> std::result::Result<Option<K::Value>, Self::Error> {
        let Some(_) = self.0.next_key::<de::IgnoredAny>()? else {
            return Ok(None);
        };
        seed.deserialize(de::value::BorrowedStrDeserializer::new(ossify_number_token()))
            .map(Some)
    }

    fn next_value_seed<V: DeserializeSeed<'de>>(
        &mut self,
        seed: V,
    ) -> std::result::Result<V::Value, Self::Error> {
        self.0.next_value_seed(StrictSeed(seed))
    }
}

fn is_serde_content_buffer_deserializer<D>() -> bool {
    let name = std::any::type_name::<D>();
    name.contains("ContentRefDeserializer<")
        || name.contains("ContentDeserializer<")
        || name.contains("FlatMapDeserializer<")
}

/// Non-recursive deserializer wrapper that forbids positional JSON array
/// (`visit_seq`) deserialization for a single named-field Rust struct without
/// wrapping nested elements (preventing polymorphic type recursion on
/// self-referential types).
pub(crate) struct MapOnlyStructDeserializer<D>(pub(crate) D);

struct MapOnlyStructVisitor<V> {
    inner: V,
    reject_buffered_numbers: bool,
}

impl<'de, V: Visitor<'de>> Visitor<'de> for MapOnlyStructVisitor<V> {
    type Value = V::Value;

    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("a JSON object")
    }

    fn visit_map<A: MapAccess<'de>>(self, map: A) -> std::result::Result<Self::Value, A::Error> {
        if self.reject_buffered_numbers {
            self.inner.visit_map(RejectStampedNumberMapAccess::new(map))
        } else {
            self.inner.visit_map(map)
        }
    }

    fn visit_seq<A: SeqAccess<'de>>(self, _seq: A) -> std::result::Result<Self::Value, A::Error> {
        Err(de::Error::invalid_type(Unexpected::Seq, &"a JSON object"))
    }
}

impl<'de, D: Deserializer<'de>> Deserializer<'de> for MapOnlyStructDeserializer<D> {
    type Error = D::Error;

    fn deserialize_any<V: Visitor<'de>>(self, visitor: V) -> std::result::Result<V::Value, Self::Error> {
        self.0.deserialize_any(visitor)
    }

    fn deserialize_map<V: Visitor<'de>>(self, visitor: V) -> std::result::Result<V::Value, Self::Error> {
        let reject_buffered_numbers =
            serde_json_arbitrary_precision_enabled() && is_serde_content_buffer_deserializer::<D>();
        self.0.deserialize_map(MapOnlyStructVisitor {
            inner: visitor,
            reject_buffered_numbers,
        })
    }

    fn deserialize_struct<V: Visitor<'de>>(
        self,
        name: &'static str,
        fields: &'static [&'static str],
        visitor: V,
    ) -> std::result::Result<V::Value, Self::Error> {
        let reject_buffered_numbers =
            serde_json_arbitrary_precision_enabled() && is_serde_content_buffer_deserializer::<D>();
        self.0.deserialize_struct(
            name,
            fields,
            MapOnlyStructVisitor {
                inner: visitor,
                reject_buffered_numbers,
            },
        )
    }

    serde::forward_to_deserialize_any! {
        bool i8 i16 i32 i64 i128 u8 u16 u32 u64 u128 f32 f64 char str string
        bytes byte_buf option unit unit_struct newtype_struct seq tuple
        tuple_struct enum identifier ignored_any
    }
}

/// Defines a `pub struct` that derives `Serialize` (plus other requested traits)
/// while enforcing map-only JSON object deserialization via
/// [`MapOnlyStructDeserializer`] even across Serde `#[serde(untagged)]`
/// content-buffering boundaries.
#[macro_export]
#[doc(hidden)]
macro_rules! map_only_json_struct {
    (
        $(#[doc = $doc:expr])*
        #[skip_serializing_none]
        #[derive($($derive:path),* $(,)?)]
        $(#[serde($($struct_serde:tt)*)])?
        pub struct $name:ident {
            $(
                $(#[$field_meta:meta])*
                pub $field:ident : $ty:ty
            ),* $(,)?
        }
    ) => {
        $(#[doc = $doc])*
        #[::serde_with::skip_serializing_none]
        #[derive($($derive),*)]
        $(#[serde($($struct_serde)*)])?
        pub struct $name {
            $(
                $(#[$field_meta])*
                pub $field: $ty,
            )*
        }

        impl<'de> ::serde::Deserialize<'de> for $name {
            fn deserialize<D>(deserializer: D) -> ::std::result::Result<Self, D::Error>
            where
                D: ::serde::Deserializer<'de>,
            {
                #[derive(::serde::Deserialize)]
                $(#[serde($($struct_serde)*)])?
                struct Wire {
                    $(
                        $(#[$field_meta])*
                        $field: $ty,
                    )*
                }

                let wire = Wire::deserialize($crate::response::MapOnlyStructDeserializer(deserializer))?;
                Ok(Self {
                    $( $field: wire.$field, )*
                })
            }
        }
    };
    (
        $(#[doc = $doc:expr])*
        #[derive($($derive:path),* $(,)?)]
        $(#[serde($($struct_serde:tt)*)])?
        pub struct $name:ident {
            $(
                $(#[$field_meta:meta])*
                pub $field:ident : $ty:ty
            ),* $(,)?
        }
    ) => {
        $(#[doc = $doc])*
        #[derive($($derive),*)]
        $(#[serde($($struct_serde)*)])?
        pub struct $name {
            $(
                $(#[$field_meta])*
                pub $field: $ty,
            )*
        }

        impl<'de> ::serde::Deserialize<'de> for $name {
            fn deserialize<D>(deserializer: D) -> ::std::result::Result<Self, D::Error>
            where
                D: ::serde::Deserializer<'de>,
            {
                #[derive(::serde::Deserialize)]
                $(#[serde($($struct_serde)*)])?
                struct Wire {
                    $(
                        $(#[$field_meta])*
                        $field: $ty,
                    )*
                }

                let wire = Wire::deserialize($crate::response::MapOnlyStructDeserializer(deserializer))?;
                Ok(Self {
                    $( $field: wire.$field, )*
                })
            }
        }
    };
}

/// Deserializer wrapper that forbids positional JSON array (`visit_seq`)
/// deserialization for named-field Rust structs at every nesting depth while
/// preserving normal JSON array handling for `Vec`, tuples, and `Value`.
pub(crate) struct StrictObjectStructDeserializer<D>(pub(crate) D);

struct StrictSeed<T>(T);

impl<'de, T: DeserializeSeed<'de>> DeserializeSeed<'de> for StrictSeed<T> {
    type Value = T::Value;

    fn deserialize<D>(self, deserializer: D) -> std::result::Result<Self::Value, D::Error>
    where
        D: Deserializer<'de>,
    {
        self.0.deserialize(StrictObjectStructDeserializer(deserializer))
    }
}

struct StrictSeqAccess<A>(A);

impl<'de, A: SeqAccess<'de>> SeqAccess<'de> for StrictSeqAccess<A> {
    type Error = A::Error;

    fn next_element_seed<T>(&mut self, seed: T) -> std::result::Result<Option<T::Value>, Self::Error>
    where
        T: DeserializeSeed<'de>,
    {
        self.0.next_element_seed(StrictSeed(seed))
    }

    fn size_hint(&self) -> Option<usize> {
        self.0.size_hint()
    }
}

struct StampLiteralKeySeed<T>(T);

impl<'de, T: DeserializeSeed<'de>> DeserializeSeed<'de> for StampLiteralKeySeed<T> {
    type Value = T::Value;

    fn deserialize<D>(self, deserializer: D) -> std::result::Result<Self::Value, D::Error>
    where
        D: Deserializer<'de>,
    {
        self.0.deserialize(StampLiteralKeyDeserializer(deserializer))
    }
}

struct StampLiteralKeyVisitor<V>(V);

impl<'de, V: Visitor<'de>> Visitor<'de> for StampLiteralKeyVisitor<V> {
    type Value = V::Value;

    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.expecting(formatter)
    }

    fn visit_bool<E: de::Error>(self, v: bool) -> std::result::Result<Self::Value, E> {
        self.0.visit_bool(v)
    }

    fn visit_i8<E: de::Error>(self, v: i8) -> std::result::Result<Self::Value, E> {
        self.0.visit_i8(v)
    }

    fn visit_i16<E: de::Error>(self, v: i16) -> std::result::Result<Self::Value, E> {
        self.0.visit_i16(v)
    }

    fn visit_i32<E: de::Error>(self, v: i32) -> std::result::Result<Self::Value, E> {
        self.0.visit_i32(v)
    }

    fn visit_i64<E: de::Error>(self, v: i64) -> std::result::Result<Self::Value, E> {
        self.0.visit_i64(v)
    }

    fn visit_i128<E: de::Error>(self, v: i128) -> std::result::Result<Self::Value, E> {
        self.0.visit_i128(v)
    }

    fn visit_u8<E: de::Error>(self, v: u8) -> std::result::Result<Self::Value, E> {
        self.0.visit_u8(v)
    }

    fn visit_u16<E: de::Error>(self, v: u16) -> std::result::Result<Self::Value, E> {
        self.0.visit_u16(v)
    }

    fn visit_u32<E: de::Error>(self, v: u32) -> std::result::Result<Self::Value, E> {
        self.0.visit_u32(v)
    }

    fn visit_u64<E: de::Error>(self, v: u64) -> std::result::Result<Self::Value, E> {
        self.0.visit_u64(v)
    }

    fn visit_u128<E: de::Error>(self, v: u128) -> std::result::Result<Self::Value, E> {
        self.0.visit_u128(v)
    }

    fn visit_f32<E: de::Error>(self, v: f32) -> std::result::Result<Self::Value, E> {
        self.0.visit_f32(v)
    }

    fn visit_f64<E: de::Error>(self, v: f64) -> std::result::Result<Self::Value, E> {
        self.0.visit_f64(v)
    }

    fn visit_char<E: de::Error>(self, v: char) -> std::result::Result<Self::Value, E> {
        self.0.visit_char(v)
    }

    fn visit_borrowed_str<E: de::Error>(self, v: &'de str) -> std::result::Result<Self::Value, E> {
        let lit = ossify_literal_token();
        if v == lit {
            self.0.visit_borrowed_str(lit)
        } else {
            self.0.visit_borrowed_str(v)
        }
    }

    fn visit_str<E: de::Error>(self, v: &str) -> std::result::Result<Self::Value, E> {
        let lit = ossify_literal_token();
        if v == lit {
            self.0.visit_borrowed_str(lit)
        } else {
            self.0.visit_str(v)
        }
    }

    fn visit_string<E: de::Error>(self, v: String) -> std::result::Result<Self::Value, E> {
        let lit = ossify_literal_token();
        if v == lit {
            self.0.visit_borrowed_str(lit)
        } else {
            self.0.visit_string(v)
        }
    }

    fn visit_bytes<E: de::Error>(self, v: &[u8]) -> std::result::Result<Self::Value, E> {
        self.0.visit_bytes(v)
    }

    fn visit_borrowed_bytes<E: de::Error>(
        self,
        v: &'de [u8],
    ) -> std::result::Result<Self::Value, E> {
        self.0.visit_borrowed_bytes(v)
    }

    fn visit_byte_buf<E: de::Error>(self, v: Vec<u8>) -> std::result::Result<Self::Value, E> {
        self.0.visit_byte_buf(v)
    }

    fn visit_unit<E: de::Error>(self) -> std::result::Result<Self::Value, E> {
        self.0.visit_unit()
    }

    fn visit_none<E: de::Error>(self) -> std::result::Result<Self::Value, E> {
        self.0.visit_none()
    }

    fn visit_some<D: Deserializer<'de>>(self, deserializer: D) -> std::result::Result<Self::Value, D::Error> {
        self.0.visit_some(StampLiteralKeyDeserializer(deserializer))
    }

    fn visit_newtype_struct<D: Deserializer<'de>>(
        self,
        deserializer: D,
    ) -> std::result::Result<Self::Value, D::Error> {
        self.0
            .visit_newtype_struct(StampLiteralKeyDeserializer(deserializer))
    }

    fn visit_seq<A: SeqAccess<'de>>(self, seq: A) -> std::result::Result<Self::Value, A::Error> {
        self.0.visit_seq(seq)
    }

    fn visit_map<A: MapAccess<'de>>(self, map: A) -> std::result::Result<Self::Value, A::Error> {
        self.0.visit_map(map)
    }

    fn visit_enum<A: EnumAccess<'de>>(self, data: A) -> std::result::Result<Self::Value, A::Error> {
        self.0.visit_enum(data)
    }
}

struct StampLiteralKeyDeserializer<D>(D);

impl<'de, D: Deserializer<'de>> Deserializer<'de> for StampLiteralKeyDeserializer<D> {
    type Error = D::Error;

    fn deserialize_any<V: Visitor<'de>>(self, visitor: V) -> std::result::Result<V::Value, Self::Error> {
        self.0.deserialize_any(StampLiteralKeyVisitor(visitor))
    }

    fn deserialize_bool<V: Visitor<'de>>(self, visitor: V) -> std::result::Result<V::Value, Self::Error> {
        self.0.deserialize_bool(visitor)
    }

    fn deserialize_i8<V: Visitor<'de>>(self, visitor: V) -> std::result::Result<V::Value, Self::Error> {
        self.0.deserialize_i8(visitor)
    }

    fn deserialize_i16<V: Visitor<'de>>(self, visitor: V) -> std::result::Result<V::Value, Self::Error> {
        self.0.deserialize_i16(visitor)
    }

    fn deserialize_i32<V: Visitor<'de>>(self, visitor: V) -> std::result::Result<V::Value, Self::Error> {
        self.0.deserialize_i32(visitor)
    }

    fn deserialize_i64<V: Visitor<'de>>(self, visitor: V) -> std::result::Result<V::Value, Self::Error> {
        self.0.deserialize_i64(visitor)
    }

    fn deserialize_i128<V: Visitor<'de>>(self, visitor: V) -> std::result::Result<V::Value, Self::Error> {
        self.0.deserialize_i128(visitor)
    }

    fn deserialize_u8<V: Visitor<'de>>(self, visitor: V) -> std::result::Result<V::Value, Self::Error> {
        self.0.deserialize_u8(visitor)
    }

    fn deserialize_u16<V: Visitor<'de>>(self, visitor: V) -> std::result::Result<V::Value, Self::Error> {
        self.0.deserialize_u16(visitor)
    }

    fn deserialize_u32<V: Visitor<'de>>(self, visitor: V) -> std::result::Result<V::Value, Self::Error> {
        self.0.deserialize_u32(visitor)
    }

    fn deserialize_u64<V: Visitor<'de>>(self, visitor: V) -> std::result::Result<V::Value, Self::Error> {
        self.0.deserialize_u64(visitor)
    }

    fn deserialize_u128<V: Visitor<'de>>(self, visitor: V) -> std::result::Result<V::Value, Self::Error> {
        self.0.deserialize_u128(visitor)
    }

    fn deserialize_f32<V: Visitor<'de>>(self, visitor: V) -> std::result::Result<V::Value, Self::Error> {
        self.0.deserialize_f32(visitor)
    }

    fn deserialize_f64<V: Visitor<'de>>(self, visitor: V) -> std::result::Result<V::Value, Self::Error> {
        self.0.deserialize_f64(visitor)
    }

    fn deserialize_char<V: Visitor<'de>>(self, visitor: V) -> std::result::Result<V::Value, Self::Error> {
        self.0.deserialize_char(visitor)
    }

    fn deserialize_str<V: Visitor<'de>>(self, visitor: V) -> std::result::Result<V::Value, Self::Error> {
        self.0.deserialize_str(StampLiteralKeyVisitor(visitor))
    }

    fn deserialize_string<V: Visitor<'de>>(self, visitor: V) -> std::result::Result<V::Value, Self::Error> {
        self.0.deserialize_string(StampLiteralKeyVisitor(visitor))
    }

    fn deserialize_bytes<V: Visitor<'de>>(self, visitor: V) -> std::result::Result<V::Value, Self::Error> {
        self.0.deserialize_bytes(visitor)
    }

    fn deserialize_byte_buf<V: Visitor<'de>>(self, visitor: V) -> std::result::Result<V::Value, Self::Error> {
        self.0.deserialize_byte_buf(visitor)
    }

    fn deserialize_option<V: Visitor<'de>>(self, visitor: V) -> std::result::Result<V::Value, Self::Error> {
        self.0.deserialize_option(StampLiteralKeyVisitor(visitor))
    }

    fn deserialize_unit<V: Visitor<'de>>(self, visitor: V) -> std::result::Result<V::Value, Self::Error> {
        self.0.deserialize_unit(visitor)
    }

    fn deserialize_unit_struct<V: Visitor<'de>>(
        self,
        name: &'static str,
        visitor: V,
    ) -> std::result::Result<V::Value, Self::Error> {
        self.0.deserialize_unit_struct(name, visitor)
    }

    fn deserialize_newtype_struct<V: Visitor<'de>>(
        self,
        name: &'static str,
        visitor: V,
    ) -> std::result::Result<V::Value, Self::Error> {
        self.0
            .deserialize_newtype_struct(name, StampLiteralKeyVisitor(visitor))
    }

    fn deserialize_seq<V: Visitor<'de>>(self, visitor: V) -> std::result::Result<V::Value, Self::Error> {
        self.0.deserialize_seq(visitor)
    }

    fn deserialize_tuple<V: Visitor<'de>>(
        self,
        len: usize,
        visitor: V,
    ) -> std::result::Result<V::Value, Self::Error> {
        self.0.deserialize_tuple(len, visitor)
    }

    fn deserialize_tuple_struct<V: Visitor<'de>>(
        self,
        name: &'static str,
        len: usize,
        visitor: V,
    ) -> std::result::Result<V::Value, Self::Error> {
        self.0.deserialize_tuple_struct(name, len, visitor)
    }

    fn deserialize_map<V: Visitor<'de>>(self, visitor: V) -> std::result::Result<V::Value, Self::Error> {
        self.0.deserialize_map(visitor)
    }

    fn deserialize_struct<V: Visitor<'de>>(
        self,
        name: &'static str,
        fields: &'static [&'static str],
        visitor: V,
    ) -> std::result::Result<V::Value, Self::Error> {
        self.0.deserialize_struct(name, fields, visitor)
    }

    fn deserialize_enum<V: Visitor<'de>>(
        self,
        name: &'static str,
        variants: &'static [&'static str],
        visitor: V,
    ) -> std::result::Result<V::Value, Self::Error> {
        self.0.deserialize_enum(name, variants, visitor)
    }

    fn deserialize_identifier<V: Visitor<'de>>(
        self,
        visitor: V,
    ) -> std::result::Result<V::Value, Self::Error> {
        self.0.deserialize_identifier(StampLiteralKeyVisitor(visitor))
    }

    fn deserialize_ignored_any<V: Visitor<'de>>(
        self,
        visitor: V,
    ) -> std::result::Result<V::Value, Self::Error> {
        self.0.deserialize_ignored_any(visitor)
    }
}

struct StrictMapAccess<A>(A);

impl<'de, A: MapAccess<'de>> MapAccess<'de> for StrictMapAccess<A> {
    type Error = A::Error;

    fn next_key_seed<K>(&mut self, seed: K) -> std::result::Result<Option<K::Value>, Self::Error>
    where
        K: DeserializeSeed<'de>,
    {
        if serde_json_arbitrary_precision_enabled() {
            self.0.next_key_seed(StampLiteralKeySeed(seed))
        } else {
            self.0.next_key_seed(StrictSeed(seed))
        }
    }

    fn next_value_seed<V>(&mut self, seed: V) -> std::result::Result<V::Value, Self::Error>
    where
        V: DeserializeSeed<'de>,
    {
        self.0.next_value_seed(StrictSeed(seed))
    }

    fn next_entry_seed<K, V>(
        &mut self,
        kseed: K,
        vseed: V,
    ) -> std::result::Result<Option<(K::Value, V::Value)>, Self::Error>
    where
        K: DeserializeSeed<'de>,
        V: DeserializeSeed<'de>,
    {
        if serde_json_arbitrary_precision_enabled() {
            self.0
                .next_entry_seed(StampLiteralKeySeed(kseed), StrictSeed(vseed))
        } else {
            self.0.next_entry_seed(StrictSeed(kseed), StrictSeed(vseed))
        }
    }

    fn size_hint(&self) -> Option<usize> {
        self.0.size_hint()
    }
}

struct StrictVariantAccess<A>(A);

impl<'de, A: VariantAccess<'de>> VariantAccess<'de> for StrictVariantAccess<A> {
    type Error = A::Error;

    fn unit_variant(self) -> std::result::Result<(), Self::Error> {
        self.0.unit_variant()
    }

    fn newtype_variant_seed<T>(self, seed: T) -> std::result::Result<T::Value, Self::Error>
    where
        T: DeserializeSeed<'de>,
    {
        self.0.newtype_variant_seed(StrictSeed(seed))
    }

    fn tuple_variant<V>(self, len: usize, visitor: V) -> std::result::Result<V::Value, Self::Error>
    where
        V: Visitor<'de>,
    {
        self.0.tuple_variant(len, StrictVisitor {
            inner: visitor,
            reject_seq: false,
        })
    }

    fn struct_variant<V>(
        self,
        fields: &'static [&'static str],
        visitor: V,
    ) -> std::result::Result<V::Value, Self::Error>
    where
        V: Visitor<'de>,
    {
        self.0.struct_variant(fields, StrictVisitor {
            inner: visitor,
            reject_seq: true,
        })
    }
}

struct StrictEnumAccess<A>(A);

impl<'de, A: EnumAccess<'de>> EnumAccess<'de> for StrictEnumAccess<A> {
    type Error = A::Error;
    type Variant = StrictVariantAccess<A::Variant>;

    fn variant_seed<V>(self, seed: V) -> std::result::Result<(V::Value, Self::Variant), Self::Error>
    where
        V: DeserializeSeed<'de>,
    {
        self.0
            .variant_seed(StrictSeed(seed))
            .map(|(v, variant)| (v, StrictVariantAccess(variant)))
    }
}

struct StrictVisitor<V> {
    inner: V,
    reject_seq: bool,
}

impl<'de, V: Visitor<'de>> Visitor<'de> for StrictVisitor<V> {
    type Value = V::Value;

    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.reject_seq {
            formatter.write_str("a JSON object")
        } else {
            self.inner.expecting(formatter)
        }
    }

    fn visit_bool<E: de::Error>(self, v: bool) -> std::result::Result<Self::Value, E> {
        self.inner.visit_bool(v)
    }

    fn visit_i8<E: de::Error>(self, v: i8) -> std::result::Result<Self::Value, E> {
        self.inner.visit_i8(v)
    }

    fn visit_i16<E: de::Error>(self, v: i16) -> std::result::Result<Self::Value, E> {
        self.inner.visit_i16(v)
    }

    fn visit_i32<E: de::Error>(self, v: i32) -> std::result::Result<Self::Value, E> {
        self.inner.visit_i32(v)
    }

    fn visit_i64<E: de::Error>(self, v: i64) -> std::result::Result<Self::Value, E> {
        self.inner.visit_i64(v)
    }

    fn visit_i128<E: de::Error>(self, v: i128) -> std::result::Result<Self::Value, E> {
        self.inner.visit_i128(v)
    }

    fn visit_u8<E: de::Error>(self, v: u8) -> std::result::Result<Self::Value, E> {
        self.inner.visit_u8(v)
    }

    fn visit_u16<E: de::Error>(self, v: u16) -> std::result::Result<Self::Value, E> {
        self.inner.visit_u16(v)
    }

    fn visit_u32<E: de::Error>(self, v: u32) -> std::result::Result<Self::Value, E> {
        self.inner.visit_u32(v)
    }

    fn visit_u64<E: de::Error>(self, v: u64) -> std::result::Result<Self::Value, E> {
        self.inner.visit_u64(v)
    }

    fn visit_u128<E: de::Error>(self, v: u128) -> std::result::Result<Self::Value, E> {
        self.inner.visit_u128(v)
    }

    fn visit_f32<E: de::Error>(self, v: f32) -> std::result::Result<Self::Value, E> {
        self.inner.visit_f32(v)
    }

    fn visit_f64<E: de::Error>(self, v: f64) -> std::result::Result<Self::Value, E> {
        self.inner.visit_f64(v)
    }

    fn visit_char<E: de::Error>(self, v: char) -> std::result::Result<Self::Value, E> {
        self.inner.visit_char(v)
    }

    fn visit_str<E: de::Error>(self, v: &str) -> std::result::Result<Self::Value, E> {
        self.inner.visit_str(v)
    }

    fn visit_borrowed_str<E: de::Error>(self, v: &'de str) -> std::result::Result<Self::Value, E> {
        self.inner.visit_borrowed_str(v)
    }

    fn visit_string<E: de::Error>(self, v: String) -> std::result::Result<Self::Value, E> {
        self.inner.visit_string(v)
    }

    fn visit_bytes<E: de::Error>(self, v: &[u8]) -> std::result::Result<Self::Value, E> {
        self.inner.visit_bytes(v)
    }

    fn visit_borrowed_bytes<E: de::Error>(self, v: &'de [u8]) -> std::result::Result<Self::Value, E> {
        self.inner.visit_borrowed_bytes(v)
    }

    fn visit_byte_buf<E: de::Error>(self, v: Vec<u8>) -> std::result::Result<Self::Value, E> {
        self.inner.visit_byte_buf(v)
    }

    fn visit_none<E: de::Error>(self) -> std::result::Result<Self::Value, E> {
        self.inner.visit_none()
    }

    fn visit_some<D: Deserializer<'de>>(self, deserializer: D) -> std::result::Result<Self::Value, D::Error> {
        self.inner.visit_some(StrictObjectStructDeserializer(deserializer))
    }

    fn visit_unit<E: de::Error>(self) -> std::result::Result<Self::Value, E> {
        self.inner.visit_unit()
    }

    fn visit_newtype_struct<D: Deserializer<'de>>(
        self,
        deserializer: D,
    ) -> std::result::Result<Self::Value, D::Error> {
        self.inner
            .visit_newtype_struct(StrictObjectStructDeserializer(deserializer))
    }

    fn visit_seq<A: SeqAccess<'de>>(self, seq: A) -> std::result::Result<Self::Value, A::Error> {
        if self.reject_seq {
            Err(de::Error::invalid_type(Unexpected::Seq, &"a JSON object"))
        } else {
            self.inner.visit_seq(StrictSeqAccess(seq))
        }
    }

    fn visit_map<A: MapAccess<'de>>(self, map: A) -> std::result::Result<Self::Value, A::Error> {
        if serde_json_arbitrary_precision_enabled() && is_serde_json_number_map_access::<A>() {
            self.inner.visit_map(StampedNumberMapAccess(map))
        } else if is_serde_json_raw_map_access::<A>() {
            self.inner.visit_map(map)
        } else {
            self.inner.visit_map(StrictMapAccess(map))
        }
    }

    fn visit_enum<A: EnumAccess<'de>>(self, data: A) -> std::result::Result<Self::Value, A::Error> {
        self.inner.visit_enum(StrictEnumAccess(data))
    }
}

impl<'de, D: Deserializer<'de>> Deserializer<'de> for StrictObjectStructDeserializer<D> {
    type Error = D::Error;

    fn deserialize_any<V: Visitor<'de>>(self, visitor: V) -> std::result::Result<V::Value, Self::Error> {
        self.0.deserialize_any(StrictVisitor {
            inner: visitor,
            reject_seq: false,
        })
    }

    fn deserialize_bool<V: Visitor<'de>>(self, visitor: V) -> std::result::Result<V::Value, Self::Error> {
        self.0.deserialize_bool(visitor)
    }

    fn deserialize_i8<V: Visitor<'de>>(self, visitor: V) -> std::result::Result<V::Value, Self::Error> {
        self.0.deserialize_i8(visitor)
    }

    fn deserialize_i16<V: Visitor<'de>>(self, visitor: V) -> std::result::Result<V::Value, Self::Error> {
        self.0.deserialize_i16(visitor)
    }

    fn deserialize_i32<V: Visitor<'de>>(self, visitor: V) -> std::result::Result<V::Value, Self::Error> {
        self.0.deserialize_i32(visitor)
    }

    fn deserialize_i64<V: Visitor<'de>>(self, visitor: V) -> std::result::Result<V::Value, Self::Error> {
        self.0.deserialize_i64(visitor)
    }

    fn deserialize_i128<V: Visitor<'de>>(self, visitor: V) -> std::result::Result<V::Value, Self::Error> {
        self.0.deserialize_i128(visitor)
    }

    fn deserialize_u8<V: Visitor<'de>>(self, visitor: V) -> std::result::Result<V::Value, Self::Error> {
        self.0.deserialize_u8(visitor)
    }

    fn deserialize_u16<V: Visitor<'de>>(self, visitor: V) -> std::result::Result<V::Value, Self::Error> {
        self.0.deserialize_u16(visitor)
    }

    fn deserialize_u32<V: Visitor<'de>>(self, visitor: V) -> std::result::Result<V::Value, Self::Error> {
        self.0.deserialize_u32(visitor)
    }

    fn deserialize_u64<V: Visitor<'de>>(self, visitor: V) -> std::result::Result<V::Value, Self::Error> {
        self.0.deserialize_u64(visitor)
    }

    fn deserialize_u128<V: Visitor<'de>>(self, visitor: V) -> std::result::Result<V::Value, Self::Error> {
        self.0.deserialize_u128(visitor)
    }

    fn deserialize_f32<V: Visitor<'de>>(self, visitor: V) -> std::result::Result<V::Value, Self::Error> {
        self.0.deserialize_f32(StrictF32Visitor {
            inner: visitor,
            allow_buffered_number: false,
        })
    }

    fn deserialize_f64<V: Visitor<'de>>(self, visitor: V) -> std::result::Result<V::Value, Self::Error> {
        self.0.deserialize_f64(visitor)
    }

    fn deserialize_char<V: Visitor<'de>>(self, visitor: V) -> std::result::Result<V::Value, Self::Error> {
        self.0.deserialize_char(visitor)
    }

    fn deserialize_str<V: Visitor<'de>>(self, visitor: V) -> std::result::Result<V::Value, Self::Error> {
        self.0.deserialize_str(visitor)
    }

    fn deserialize_string<V: Visitor<'de>>(self, visitor: V) -> std::result::Result<V::Value, Self::Error> {
        self.0.deserialize_string(visitor)
    }

    fn deserialize_bytes<V: Visitor<'de>>(self, visitor: V) -> std::result::Result<V::Value, Self::Error> {
        self.0.deserialize_bytes(visitor)
    }

    fn deserialize_byte_buf<V: Visitor<'de>>(self, visitor: V) -> std::result::Result<V::Value, Self::Error> {
        self.0.deserialize_byte_buf(visitor)
    }

    fn deserialize_option<V: Visitor<'de>>(self, visitor: V) -> std::result::Result<V::Value, Self::Error> {
        self.0.deserialize_option(StrictVisitor {
            inner: visitor,
            reject_seq: false,
        })
    }

    fn deserialize_unit<V: Visitor<'de>>(self, visitor: V) -> std::result::Result<V::Value, Self::Error> {
        self.0.deserialize_unit(visitor)
    }

    fn deserialize_unit_struct<V: Visitor<'de>>(
        self,
        name: &'static str,
        visitor: V,
    ) -> std::result::Result<V::Value, Self::Error> {
        self.0.deserialize_unit_struct(name, visitor)
    }

    fn deserialize_newtype_struct<V: Visitor<'de>>(
        self,
        name: &'static str,
        visitor: V,
    ) -> std::result::Result<V::Value, Self::Error> {
        self.0.deserialize_newtype_struct(name, StrictVisitor {
            inner: visitor,
            reject_seq: false,
        })
    }

    fn deserialize_seq<V: Visitor<'de>>(self, visitor: V) -> std::result::Result<V::Value, Self::Error> {
        self.0.deserialize_seq(StrictVisitor {
            inner: visitor,
            reject_seq: false,
        })
    }

    fn deserialize_tuple<V: Visitor<'de>>(
        self,
        len: usize,
        visitor: V,
    ) -> std::result::Result<V::Value, Self::Error> {
        self.0.deserialize_tuple(len, StrictVisitor {
            inner: visitor,
            reject_seq: false,
        })
    }

    fn deserialize_tuple_struct<V: Visitor<'de>>(
        self,
        name: &'static str,
        len: usize,
        visitor: V,
    ) -> std::result::Result<V::Value, Self::Error> {
        self.0.deserialize_tuple_struct(name, len, StrictVisitor {
            inner: visitor,
            reject_seq: false,
        })
    }

    fn deserialize_map<V: Visitor<'de>>(self, visitor: V) -> std::result::Result<V::Value, Self::Error> {
        self.0.deserialize_map(StrictVisitor {
            inner: visitor,
            reject_seq: false,
        })
    }

    fn deserialize_struct<V: Visitor<'de>>(
        self,
        name: &'static str,
        fields: &'static [&'static str],
        visitor: V,
    ) -> std::result::Result<V::Value, Self::Error> {
        self.0.deserialize_struct(name, fields, StrictVisitor {
            inner: visitor,
            reject_seq: true,
        })
    }

    fn deserialize_enum<V: Visitor<'de>>(
        self,
        name: &'static str,
        variants: &'static [&'static str],
        visitor: V,
    ) -> std::result::Result<V::Value, Self::Error> {
        self.0.deserialize_enum(name, variants, StrictVisitor {
            inner: visitor,
            reject_seq: false,
        })
    }

    fn deserialize_identifier<V: Visitor<'de>>(
        self,
        visitor: V,
    ) -> std::result::Result<V::Value, Self::Error> {
        self.0.deserialize_identifier(visitor)
    }

    fn deserialize_ignored_any<V: Visitor<'de>>(
        self,
        visitor: V,
    ) -> std::result::Result<V::Value, Self::Error> {
        self.0.deserialize_ignored_any(visitor)
    }
}

struct StrictF32Visitor<V> {
    inner: V,
    allow_buffered_number: bool,
}

impl<'de, V: Visitor<'de>> Visitor<'de> for StrictF32Visitor<V> {
    type Value = V::Value;

    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("a finite f32 number")
    }

    fn visit_i8<E: de::Error>(self, v: i8) -> std::result::Result<Self::Value, E> {
        self.inner.visit_i8(v)
    }

    fn visit_i16<E: de::Error>(self, v: i16) -> std::result::Result<Self::Value, E> {
        self.inner.visit_i16(v)
    }

    fn visit_i32<E: de::Error>(self, v: i32) -> std::result::Result<Self::Value, E> {
        self.inner.visit_i32(v)
    }

    fn visit_i64<E: de::Error>(self, v: i64) -> std::result::Result<Self::Value, E> {
        self.inner.visit_i64(v)
    }

    fn visit_i128<E: de::Error>(self, v: i128) -> std::result::Result<Self::Value, E> {
        let narrowed = v as f32;
        if narrowed.is_finite() {
            self.inner.visit_f32(narrowed)
        } else {
            Err(E::custom(format!("f32 value out of finite range: {v}")))
        }
    }

    fn visit_u8<E: de::Error>(self, v: u8) -> std::result::Result<Self::Value, E> {
        self.inner.visit_u8(v)
    }

    fn visit_u16<E: de::Error>(self, v: u16) -> std::result::Result<Self::Value, E> {
        self.inner.visit_u16(v)
    }

    fn visit_u32<E: de::Error>(self, v: u32) -> std::result::Result<Self::Value, E> {
        self.inner.visit_u32(v)
    }

    fn visit_u64<E: de::Error>(self, v: u64) -> std::result::Result<Self::Value, E> {
        self.inner.visit_u64(v)
    }

    fn visit_u128<E: de::Error>(self, v: u128) -> std::result::Result<Self::Value, E> {
        let narrowed = v as f32;
        if narrowed.is_finite() {
            self.inner.visit_f32(narrowed)
        } else {
            Err(E::custom(format!("f32 value out of finite range: {v}")))
        }
    }

    fn visit_f32<E: de::Error>(self, v: f32) -> std::result::Result<Self::Value, E> {
        if v.is_finite() {
            self.inner.visit_f32(v)
        } else {
            Err(E::custom("non-finite f32 value"))
        }
    }

    fn visit_f64<E: de::Error>(self, v: f64) -> std::result::Result<Self::Value, E> {
        let narrowed = v as f32;
        if v.is_finite() && narrowed.is_finite() {
            self.inner.visit_f32(narrowed)
        } else {
            Err(E::custom(format!("f32 value out of finite range: {v}")))
        }
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> std::result::Result<Self::Value, A::Error> {
        if !self.allow_buffered_number {
            return Err(de::Error::invalid_type(Unexpected::Map, &"a finite f32 number"));
        }
        let Some(first_key) = map.next_key::<ProvenanceKey>()? else {
            return Err(de::Error::invalid_type(Unexpected::Map, &"a finite f32 number"));
        };
        if !first_key.is_ossify_stamped_number {
            return Err(de::Error::invalid_type(Unexpected::Map, &"a finite f32 number"));
        }
        let raw = map.next_value::<String>()?;
        if map.next_key::<de::IgnoredAny>()?.is_some() {
            return Err(de::Error::invalid_type(Unexpected::Map, &"a finite f32 number"));
        }
        let parsed = raw
            .parse::<f32>()
            .map_err(|_| de::Error::custom(format!("invalid f32 number: {raw}")))?;
        if parsed.is_finite() {
            self.inner.visit_f32(parsed)
        } else {
            Err(de::Error::custom(format!("f32 value out of finite range: {raw}")))
        }
    }
}

struct FiniteF32(f32);

impl<'de> Deserialize<'de> for FiniteF32 {
    fn deserialize<D>(deserializer: D) -> std::result::Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        struct FiniteF32InnerVisitor;

        impl<'de> Visitor<'de> for FiniteF32InnerVisitor {
            type Value = FiniteF32;

            fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                formatter.write_str("a finite f32 number")
            }

            fn visit_i64<E: de::Error>(self, v: i64) -> std::result::Result<Self::Value, E> {
                Ok(FiniteF32(v as f32))
            }

            fn visit_u64<E: de::Error>(self, v: u64) -> std::result::Result<Self::Value, E> {
                Ok(FiniteF32(v as f32))
            }

            fn visit_f32<E: de::Error>(self, v: f32) -> std::result::Result<Self::Value, E> {
                Ok(FiniteF32(v))
            }
        }

        let allow_buffered_number =
            serde_json_arbitrary_precision_enabled() && is_serde_content_buffer_deserializer::<D>();
        let visitor = StrictF32Visitor {
            inner: FiniteF32InnerVisitor,
            allow_buffered_number,
        };
        if allow_buffered_number {
            deserializer.deserialize_any(visitor)
        } else {
            deserializer.deserialize_f32(visitor)
        }
    }
}

struct FiniteF64(f64);

impl<'de> Deserialize<'de> for FiniteF64 {
    fn deserialize<D>(deserializer: D) -> std::result::Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        let value = f64::deserialize(deserializer)?;
        if value.is_finite() {
            Ok(FiniteF64(value))
        } else {
            Err(de::Error::custom(format!("non-finite f64 value: {value}")))
        }
    }
}

struct FiniteJsonF64(f64);

impl<'de> Deserialize<'de> for FiniteJsonF64 {
    fn deserialize<D>(deserializer: D) -> std::result::Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        struct FiniteJsonF64Visitor {
            allow_buffered_number: bool,
        }

        impl<'de> Visitor<'de> for FiniteJsonF64Visitor {
            type Value = FiniteJsonF64;

            fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                formatter.write_str("a finite f64 number")
            }

            fn visit_i64<E: de::Error>(self, v: i64) -> std::result::Result<Self::Value, E> {
                Ok(FiniteJsonF64(v as f64))
            }

            fn visit_u64<E: de::Error>(self, v: u64) -> std::result::Result<Self::Value, E> {
                Ok(FiniteJsonF64(v as f64))
            }

            fn visit_i128<E: de::Error>(self, v: i128) -> std::result::Result<Self::Value, E> {
                let f = v as f64;
                if f.is_finite() {
                    Ok(FiniteJsonF64(f))
                } else {
                    Err(E::custom(format!("f64 value out of finite range: {v}")))
                }
            }

            fn visit_u128<E: de::Error>(self, v: u128) -> std::result::Result<Self::Value, E> {
                let f = v as f64;
                if f.is_finite() {
                    Ok(FiniteJsonF64(f))
                } else {
                    Err(E::custom(format!("f64 value out of finite range: {v}")))
                }
            }

            fn visit_f64<E: de::Error>(self, v: f64) -> std::result::Result<Self::Value, E> {
                if v.is_finite() {
                    Ok(FiniteJsonF64(v))
                } else {
                    Err(E::custom(format!("non-finite f64 value: {v}")))
                }
            }

            fn visit_map<A: MapAccess<'de>>(
                self,
                mut map: A,
            ) -> std::result::Result<Self::Value, A::Error> {
                if !self.allow_buffered_number {
                    return Err(de::Error::invalid_type(Unexpected::Map, &"a finite f64 number"));
                }
                let Some(first_key) = map.next_key::<ProvenanceKey>()? else {
                    return Err(de::Error::invalid_type(Unexpected::Map, &"a finite f64 number"));
                };
                if !first_key.is_ossify_stamped_number {
                    return Err(de::Error::invalid_type(Unexpected::Map, &"a finite f64 number"));
                }
                let raw = map.next_value::<String>()?;
                if map.next_key::<de::IgnoredAny>()?.is_some() {
                    return Err(de::Error::invalid_type(Unexpected::Map, &"a finite f64 number"));
                }
                let parsed = raw
                    .parse::<f64>()
                    .map_err(|_| de::Error::custom(format!("invalid f64 number: {raw}")))?;
                if parsed.is_finite() {
                    Ok(FiniteJsonF64(parsed))
                } else {
                    Err(de::Error::custom(format!("f64 value out of finite range: {raw}")))
                }
            }
        }

        let allow_buffered_number =
            serde_json_arbitrary_precision_enabled() && is_serde_content_buffer_deserializer::<D>();
        let visitor = FiniteJsonF64Visitor {
            allow_buffered_number,
        };
        if allow_buffered_number {
            deserializer.deserialize_any(visitor)
        } else {
            deserializer.deserialize_f64(visitor)
        }
    }
}

pub(crate) fn deserialize_finite_f32_option<'de, D>(
    deserializer: D,
) -> std::result::Result<Option<f32>, D::Error>
where
    D: Deserializer<'de>,
{
    Ok(Option::<FiniteF32>::deserialize(deserializer)?.map(|v| v.0))
}

pub(crate) fn deserialize_finite_f32_vec<'de, D>(deserializer: D) -> std::result::Result<Vec<f32>, D::Error>
where
    D: Deserializer<'de>,
{
    let values = Vec::<FiniteF32>::deserialize(deserializer)?;
    Ok(values.into_iter().map(|v| v.0).collect())
}

pub(crate) fn deserialize_finite_f64_option<'de, D>(
    deserializer: D,
) -> std::result::Result<Option<f64>, D::Error>
where
    D: Deserializer<'de>,
{
    Ok(Option::<FiniteF64>::deserialize(deserializer)?.map(|v| v.0))
}

pub(crate) fn deserialize_finite_json_f64_option<'de, D>(
    deserializer: D,
) -> std::result::Result<Option<f64>, D::Error>
where
    D: Deserializer<'de>,
{
    Ok(Option::<FiniteJsonF64>::deserialize(deserializer)?.map(|v| v.0))
}

pub(crate) fn deserialize_strict_json_map_option<'de, D, M>(
    deserializer: D,
) -> std::result::Result<Option<M>, D::Error>
where
    D: Deserializer<'de>,
    M: Deserialize<'de>,
{
    struct StrictMap<M>(M);

    impl<'de, M: Deserialize<'de>> Deserialize<'de> for StrictMap<M> {
        fn deserialize<D>(deserializer: D) -> std::result::Result<Self, D::Error>
        where
            D: Deserializer<'de>,
        {
            M::deserialize(MapOnlyStructDeserializer(deserializer)).map(StrictMap)
        }
    }

    Ok(Option::<StrictMap<M>>::deserialize(deserializer)?.map(|v| v.0))
}

/// Deserialize a required JSON field while still accepting an explicit `null`
/// as `T::default()`. Unlike `#[serde(default)]`, omitting the key fails
/// deserialization so unrelated objects cannot silently decode as empty lists.
pub(crate) fn deserialize_null_default<'de, D, T>(deserializer: D) -> std::result::Result<T, D::Error>
where
    T: Default + Deserialize<'de>,
    D: Deserializer<'de>,
{
    Ok(Option::<T>::deserialize(deserializer)?.unwrap_or_default())
}

async fn decode_strict_json<T: DeserializeOwned>(
    resp: reqwest::Response,
    require_object_root: bool,
) -> Result<T> {
    let bytes = resp.bytes().await?;
    let json_bytes = strip_single_utf8_bom(bytes.as_ref())?;
    let json_str = std::str::from_utf8(json_bytes)
        .map_err(|err| Error::Other(format!("invalid UTF-8 in JSON response: {err}")))?;
    ensure_json_not_error(json_str, require_object_root)?;
    // Deserialize directly from validated UTF-8 JSON with map-only named-field
    // structs so duplicate fields, positional nested arrays, and f32 overflows
    // are rejected.
    let mut de = serde_json::Deserializer::from_str(json_str);
    let output = T::deserialize(StrictObjectStructDeserializer(&mut de))?;
    de.end()?;
    Ok(output)
}

/// Response processor for object-rooted JSON-only APIs that rejects non-JSON
/// content types, non-object JSON roots, duplicate typed fields, recognized
/// OSS/Lance error envelopes returned on 2xx responses, and positional JSON
/// arrays for named-field structs deserialized directly through the wrapper.
///
/// Built-in SDK JSON models also enforce map-only deserialization at their own
/// `Deserialize` boundaries. Consumer-defined `#[derive(Deserialize)]` structs
/// nested inside `#[serde(untagged)]` enums or other `deserialize_any`-buffering
/// adapters bypass the outer deserializer wrapper and must enforce map-only
/// deserialization in their own `Deserialize` implementation if positional
/// arrays must be rejected across that boundary.
pub struct JsonResponseProcessor<T>(PhantomData<T>);

impl<T> ResponseProcessor for JsonResponseProcessor<T>
where
    T: DeserializeOwned,
{
    type Output = T;

    async fn from_response(resp: reqwest::Response) -> Result<Self::Output> {
        let status = resp.status();
        if status.is_success() {
            validate_utf8_content_type_headers(resp.headers(), &["application/json"], BodyFormat::Json)?;
            decode_strict_json(resp, true).await
        } else {
            Err(process_response_error(resp).await)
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
            match validate_utf8_content_type_headers(
                resp.headers(),
                &["application/json", "application/xml", "text/xml"],
                BodyFormat::Xml,
            )? {
                BodyFormat::Json => decode_strict_json(resp, false).await,
                BodyFormat::Xml => decode_strict_xml(resp, None).await,
            }
        } else {
            Err(process_response_error(resp).await)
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

        // UTF-8 BOM-prefixed XML and JSON error bodies still decode their service error details.
        let mut bom_xml = vec![0xEF, 0xBB, 0xBF];
        bom_xml.extend_from_slice(b"<Error><Code>AccessDenied</Code><Message>denied</Message></Error>");
        let bom_xml_resp: reqwest::Response = Response::builder()
            .status(StatusCode::FORBIDDEN)
            .header(CONTENT_TYPE, "application/xml")
            .body(bom_xml)
            .unwrap()
            .into();
        let Err(Error::ApiError {
            status_code: bom_status,
            message: Some(bom_err),
        }) = EmptyResponseProcessor::from_response(bom_xml_resp).await
        else {
            panic!("expected BOM-prefixed XML error to parse");
        };
        assert_eq!(bom_status, StatusCode::FORBIDDEN);
        assert_eq!(bom_err.code, "AccessDenied");
        assert_eq!(bom_err.message, "denied");

        let mut bom_json = vec![0xEF, 0xBB, 0xBF];
        bom_json.extend_from_slice(br#"{"code":"AccessDenied","message":"denied"}"#);
        let bom_json_resp: reqwest::Response = Response::builder()
            .status(StatusCode::FORBIDDEN)
            .header(CONTENT_TYPE, "application/json")
            .body(bom_json)
            .unwrap()
            .into();
        let Err(Error::ApiError {
            status_code: bom_json_status,
            message: Some(bom_json_err),
        }) = EmptyResponseProcessor::from_response(bom_json_resp).await
        else {
            panic!("expected BOM-prefixed JSON error to parse");
        };
        assert_eq!(bom_json_status, StatusCode::FORBIDDEN);
        assert_eq!(bom_json_err.code, "AccessDenied");
        assert_eq!(bom_json_err.message, "denied");

        let bad_gateway = response(StatusCode::BAD_GATEWAY, "text/html", "<html>Bad Gateway</html>");
        assert!(matches!(
            EmptyResponseProcessor::from_response(bad_gateway).await,
            Err(Error::ApiError {
                status_code: StatusCode::BAD_GATEWAY,
                message: None
            })
        ));
    }

    #[tokio::test]
    async fn truncated_or_oversized_error_body_preserves_http_status() {
        use tokio::io::{AsyncBufReadExt, AsyncWriteExt};

        // 1. Valid XML at the exact MAX_ERROR_BODY_BYTES limit parses; 1 byte over drops the body
        //    while still preserving the HTTP status code.
        let xml_prefix = "<Error><Code>AccessDenied</Code><Message>";
        let xml_suffix = "</Message></Error>";
        let exact_padding = MAX_ERROR_BODY_BYTES - xml_prefix.len() - xml_suffix.len();

        let exact_xml = format!("{xml_prefix}{}{xml_suffix}", "a".repeat(exact_padding));
        assert_eq!(exact_xml.len(), MAX_ERROR_BODY_BYTES);
        let at_limit: reqwest::Response = Response::builder()
            .status(StatusCode::FORBIDDEN)
            .header(CONTENT_TYPE, "application/xml")
            .body(exact_xml)
            .unwrap()
            .into();
        let Err(Error::ApiError {
            status_code,
            message: Some(parsed),
        }) = EmptyResponseProcessor::from_response(at_limit).await
        else {
            panic!("expected parsed ApiError at exact MAX_ERROR_BODY_BYTES limit");
        };
        assert_eq!(status_code, StatusCode::FORBIDDEN);
        assert_eq!(parsed.code, "AccessDenied");

        let oversized_xml = format!("{xml_prefix}{}{xml_suffix}", "a".repeat(exact_padding + 1));
        assert_eq!(oversized_xml.len(), MAX_ERROR_BODY_BYTES + 1);
        let oversized: reqwest::Response = Response::builder()
            .status(StatusCode::FORBIDDEN)
            .header(CONTENT_TYPE, "application/xml")
            .body(oversized_xml)
            .unwrap()
            .into();
        assert!(matches!(
            EmptyResponseProcessor::from_response(oversized).await,
            Err(Error::ApiError {
                status_code: StatusCode::FORBIDDEN,
                message: None,
            })
        ));

        // 2. Truncated error response body (EOF before Content-Length) still returns ApiError(403).
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let server = tokio::spawn(async move {
            let (mut stream, _) = listener.accept().await.unwrap();
            let mut reader = tokio::io::BufReader::new(&mut stream);
            let mut line = Vec::new();
            loop {
                line.clear();
                if reader.read_until(b'\n', &mut line).await.unwrap() == 0 || line == b"\r\n" {
                    break;
                }
            }
            stream
                .write_all(
                    b"HTTP/1.1 403 Forbidden\r\nContent-Type: application/xml\r\nContent-Length: 200\r\nConnection: close\r\n\r\n<Error><Code>AccessDenied",
                )
                .await
                .unwrap();
            stream.shutdown().await.unwrap();
        });
        let resp = reqwest::Client::builder()
            .no_proxy()
            .timeout(std::time::Duration::from_secs(5))
            .build()
            .unwrap()
            .get(format!("http://{addr}/"))
            .send()
            .await
            .unwrap();
        let err = EmptyResponseProcessor::from_response(resp).await.unwrap_err();
        tokio::time::timeout(std::time::Duration::from_secs(5), server)
            .await
            .expect("mock server task timed out")
            .unwrap();
        assert!(
            matches!(
                err,
                Error::ApiError {
                    status_code: StatusCode::FORBIDDEN,
                    message: None,
                }
            ),
            "unexpected error: {err:?}"
        );
    }

    #[tokio::test]
    async fn xml_response_processor_verifies_root_element_name() {
        #[derive(Debug, Default, Deserialize, PartialEq, Eq)]
        #[serde(rename_all = "PascalCase")]
        struct EmptyAllowed {
            #[serde(default)]
            value: Option<String>,
        }

        impl XmlRoot for EmptyAllowed {
            const ROOT_TAG: &'static str = "Retention";
        }

        // Valid self-closing root and populated root with XML declaration/BOM both succeed.
        let empty = response(StatusCode::OK, "application/xml", "<Retention/>");
        assert_eq!(
            XmlResponseProcessor::<EmptyAllowed>::from_response(empty).await.unwrap(),
            EmptyAllowed { value: None }
        );

        let mut bom_doc = vec![0xEF, 0xBB, 0xBF];
        bom_doc.extend_from_slice(
            b"<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<!-- note --><Retention><Value>ok</Value></Retention>",
        );
        let bom_resp: reqwest::Response = Response::builder()
            .status(StatusCode::OK)
            .header(CONTENT_TYPE, "application/xml; charset=utf-8")
            .body(bom_doc)
            .unwrap()
            .into();
        assert_eq!(
            XmlResponseProcessor::<EmptyAllowed>::from_response(bom_resp).await.unwrap(),
            EmptyAllowed {
                value: Some("ok".to_string()),
            }
        );

        // Mismatched root elements, concatenated documents, repeated/misplaced declarations,
        // non-XML-1.0 boundary whitespace, and trailing content must all be rejected.
        for wrong in [
            "<Error><Code>InternalError</Code><Message>failed</Message></Error>",
            "<Unexpected/>",
            "",
            "<Retention/><Error><Code>InternalError</Code><Message>failed</Message></Error>",
            "<Retention></Retention><Error><Code>InternalError</Code></Error>",
            "<Retention/>trailing-text",
            "<Retention><Value>ok</Value>",
            "<Retention/><",
            "<?xml version=\"1.0\"?><?xml version=\"1.0\"?><Retention/>",
            "<?xml?><Retention/>",
            "<?xml version=\"1.1\"?><Retention/>",
            "<?xml encoding=\"UTF-8\"?><Retention/>",
            "<?xml version=\"1.0\"encoding=\"UTF-8\"?><Retention/>",
            "<?xml version=\"1.0\"standalone=\"yes\"?><Retention/>",
            "<?xml version=\"1.0\" encoding=\"UTF-8\"standalone=\"no\"?><Retention/>",
            "<?xml version=\"1.0\" encoding=\"ISO-8859-1\"?><Retention/>",
            "<?xml version=\"1.0\" standalone=\"maybe\"?><Retention/>",
            "<?XML version=\"1.1\" encoding=\"ISO-8859-1\"?><Retention/>",
            "<?XmL version=\"1.0\"?><Retention/>",
            "<Retention><?XML version=\"1.0\"?></Retention>",
            "<Retention/><?XML version=\"1.0\"?>",
            "<?1invalid?><Retention/>",
            "<?a=b?><Retention/>",
            "<!DOCTYPE Retention [<?XML version=\"1.0\"?>]><Retention/>",
            "<!DOCTYPE Retention [<?1invalid?>]><Retention/>",
            "<!DOCTYPE Retention [<!-- bad--comment -->]><Retention/>",
            "<?note \x00?><Retention/>",
            "<?note \x0C?><Retention/>",
            "<?note \u{FFFE}?><Retention/>",
            "<?note \u{FFFF}?><Retention/>",
            "<1:Retention/>",
            "<:Retention/>",
            "<Retention><1bad/></Retention>",
            "<Retention attr=\"&#x1;\"/>",
            "<Retention attr=\"&;\"/>",
            "<Retention attr=\"&bad name;\"/>",
            "<Retention attr=\"&undeclared;\"/>",
            "<Retention attr=\"a<b\"/>",
            "<Retention a=\"1\"b=\"2\"/>",
            "<Retention a='1'b='2'/>",
            "<!doctype Retention><Retention/>",
            "<!DOCTYPE 1invalid><Retention/>",
            "<!DOCTYPE Retention garbage><Retention/>",
            "<!DOCTYPE Retention PUBLIC \"invalid^identifier\" \"example.dtd\"><Retention/>",
            "<!DOCTYPE Retention PUBLIC \"bad&amp\" \"example.dtd\"><Retention/>",
            "<!DOCTYPE Retention PUBLIC \"bad\ttab\" \"example.dtd\"><Retention/>",
            "<!DOCTYPE Retention [not-a-declaration]><Retention/>",
            "<Retention><Value>archive]]>2026/</Value></Retention>",
            "<Retention><Value>abc&#x1;def</Value></Retention>",
            "<Retention><Value>abc&#1;def</Value></Retention>",
            "<Retention><Value>abc&#x0C;def</Value></Retention>",
            "<Retention><Value>abc&#xFFFE;def</Value></Retention>",
            "<Retention><Value>abc&#xFFFF;def</Value></Retention>",
            "<missing:Retention/>",
            "<Retention missing:a=\"1\"/>",
            "<Retention><missing:Value/></Retention>",
            "<Retention><Child xmlns:ns=\"urn:x\"/><ns:Sibling/></Retention>",
            "<Retention><Child xmlns:ns=\"urn:x\"><ns:Ok/></Child><ns:OutOfScope/></Retention>",
            "<Retention xmlns:a=\"urn:x\" xmlns:b=\"urn:x\" a:k=\"1\" b:k=\"2\"/>",
            "<Retention xmlns:a=\"\"/>",
            "<Retention xmlns:xmlns=\"urn:x\"/>",
            "<Retention xmlns:xml=\"urn:wrong\"/>",
            "<Retention xmlns:xml=\"http://www.w3.org/XML/1998/namespac&#102;\"/>",
            "<Retention xmlns:a=\"http://www.w3.org/XML/1998/namespace\"/>",
            "<Retention xmlns=\"http://www.w3.org/XML/1998/namespace\"/>",
            "<Retention xmlns=\"http://www.w3.org/2000/xmlns/\"/>",
            "<xmlns:Retention/>",
            "<?bad:pi?><Retention/>",
            " <?xml version=\"1.0\"?><Retention/>",
            "<!-- note --><?xml version=\"1.0\"?><Retention/>",
            "<Retention/><!-- invalid--comment -->",
            "<Retention><?xml version=\"1.0\"?></Retention>",
            "<Retention><!DOCTYPE foo></Retention>",
            "\x0C<Retention/>",
            "<Retention/>\x0C",
        ] {
            let resp = response(StatusCode::OK, "application/xml", wrong);
            let err = XmlResponseProcessor::<EmptyAllowed>::from_response(resp)
                .await
                .unwrap_err();
            assert!(matches!(err, Error::Other(_)), "wrong={wrong:?}, err={err:?}");
        }

        // Legal trailing comments, processing instructions (including xml-* and non-ASCII XML Name targets),
        // and RFC 9110 quoted-pair / obs-text in unrelated quoted Content-Type parameters remain accepted.
        let trailing_comment: reqwest::Response = Response::builder()
            .status(StatusCode::OK)
            .header(
                CONTENT_TYPE,
                HeaderValue::from_bytes(b"application/xml; note=\"caf\xE9\"; charset=\"UTF\\-8\"").unwrap(),
            )
            .body(
                "<?xml version=\"1.0\" encoding=\"utf-8\" standalone=\"yes\" ?>\n\
                 <?xml-stylesheet type=\"text/xsl\" href=\"style.xsl\"?>\
                 <?\u{5904}\u{7406} ok?>\
                 <Retention><Value>ok</Value></Retention><!-- trailing -->\n<?pi ok?> ",
            )
            .unwrap()
            .into();
        assert_eq!(
            XmlResponseProcessor::<EmptyAllowed>::from_response(trailing_comment)
                .await
                .unwrap(),
            EmptyAllowed {
                value: Some("ok".to_string()),
            }
        );

        // Non-UTF-8 HTTP charset parameters (plain, quoted-pair escaped, or conflicting duplicate headers) must be rejected.
        for bad_ct in [
            "application/xml; charset=ISO-8859-1",
            "application/xml; charset=\"ISO\\-8859\\-1\"",
        ] {
            let latin1_header_resp: reqwest::Response = Response::builder()
                .status(StatusCode::OK)
                .header(CONTENT_TYPE, bad_ct)
                .body(b"<Retention><Value>\xC2\xA3</Value></Retention>".as_slice())
                .unwrap()
                .into();
            assert!(
                matches!(
                    XmlResponseProcessor::<EmptyAllowed>::from_response(latin1_header_resp).await,
                    Err(Error::InvalidContentType(_))
                ),
                "bad_ct={bad_ct}"
            );
        }

        let conflicting_ct_resp: reqwest::Response = Response::builder()
            .status(StatusCode::OK)
            .header(CONTENT_TYPE, "application/xml; charset=UTF-8")
            .header(CONTENT_TYPE, "application/xml; charset=ISO-8859-1")
            .body("<Retention/>")
            .unwrap()
            .into();
        assert!(matches!(
            XmlResponseProcessor::<EmptyAllowed>::from_response(conflicting_ct_resp).await,
            Err(Error::InvalidContentType(_))
        ));

        // Double UTF-8 BOM must be rejected in both XmlResponseProcessor and BodyResponseProcessor,
        // while zero or one BOM continues to succeed.
        let double_bom_resp: reqwest::Response = Response::builder()
            .status(StatusCode::OK)
            .header(CONTENT_TYPE, "application/xml")
            .body(b"\xEF\xBB\xBF\xEF\xBB\xBF<Retention/>".as_slice())
            .unwrap()
            .into();
        assert!(matches!(
            XmlResponseProcessor::<EmptyAllowed>::from_response(double_bom_resp).await,
            Err(Error::Other(_))
        ));

        for (body, expect_ok) in [
            (b"<Retention/>".as_slice(), true),
            (b"\xEF\xBB\xBF<Retention/>".as_slice(), true),
            (b"\xEF\xBB\xBF\xEF\xBB\xBF<Retention/>".as_slice(), false),
        ] {
            let resp: reqwest::Response = Response::builder()
                .status(StatusCode::OK)
                .header(CONTENT_TYPE, "application/xml")
                .body(body)
                .unwrap()
                .into();
            let result = BodyResponseProcessor::<EmptyAllowed>::from_response(resp).await;
            assert_eq!(result.is_ok(), expect_ok, "body={body:?}, result={result:?}");
        }

        // Non-UTF-8 declared encodings (where bytes would decode differently under ISO-8859-1 vs UTF-8)
        // must be rejected rather than silently misdecoded as UTF-8.
        let latin1_resp: reqwest::Response = Response::builder()
            .status(StatusCode::OK)
            .header(CONTENT_TYPE, "application/xml")
            .body(
                b"<?xml version=\"1.0\" encoding=\"ISO-8859-1\"?><Retention><Value>\xC2\xA3</Value></Retention>"
                    .as_slice(),
            )
            .unwrap()
            .into();
        assert!(matches!(
            XmlResponseProcessor::<EmptyAllowed>::from_response(latin1_resp).await,
            Err(Error::Other(_))
        ));

        // BodyResponseProcessor must also reject non-UTF-8 XML charsets (preventing pagination marker corruption)
        // and reject parameterized JSON error envelopes across vector bucket result models.
        let body_latin1_xml: reqwest::Response = Response::builder()
            .status(StatusCode::OK)
            .header(CONTENT_TYPE, "application/xml; charset=ISO-8859-1")
            .body(
                b"<ListBucketResult><Name>example</Name><IsTruncated>true</IsTruncated><NextMarker>\xC2\xA3</NextMarker></ListBucketResult>"
                    .as_slice(),
            )
            .unwrap()
            .into();
        assert!(matches!(
            BodyResponseProcessor::<crate::ops::bucket::ListObjectsV1Result>::from_response(body_latin1_xml)
                .await,
            Err(Error::InvalidContentType(_))
        ));
        let body_utf8_xml: reqwest::Response = Response::builder()
            .status(StatusCode::OK)
            .header(CONTENT_TYPE, "application/xml; charset=UTF-8")
            .body(
                b"<ListBucketResult><Name>example</Name><IsTruncated>true</IsTruncated><NextMarker>\xC2\xA3</NextMarker></ListBucketResult>"
                    .as_slice(),
            )
            .unwrap()
            .into();
        let parsed_list = BodyResponseProcessor::<crate::ops::bucket::ListObjectsV1Result>::from_response(
            body_utf8_xml,
        )
        .await
        .unwrap();
        assert_eq!(parsed_list.next_marker.as_deref(), Some("\u{00A3}"));

        // Valid namespace-qualified root, spaced attributes, valid DOCTYPE, legal predefined/numeric references,
        // escaped ]]&gt;, and literal ref-like text inside CDATA/comments must remain accepted.
        let ns_and_refs = response(
            StatusCode::OK,
            "application/xml",
            "<!DOCTYPE Retention PUBLIC \"-//OSS//DTD Retention 1.0//EN\" \"retention.dtd\" [<!-- ok --><?note ok?>]><!-- &#x1; --><ns:Retention ns:before=\"1\" xmlns:ns=\"http://oss.aliyuncs.com/doc/2012-03-01/\" xml:lang=\"en\" attr=\"&amp;&#13;\" other='ok'><Value>a&#9;b&#13;c&#x85;]]&gt;<![CDATA[&#x1;]]></Value></ns:Retention>",
        );
        assert_eq!(
            XmlResponseProcessor::<EmptyAllowed>::from_response(ns_and_refs)
                .await
                .unwrap(),
            EmptyAllowed {
                value: Some("a\tb\rc\u{0085}]]>&#x1;".to_string()),
            }
        );

        // Explicit `xmlns:xml` declarations using character references or literal spelling
        // must both succeed without mutating text nodes or unrelated attributes.
        for xml_ns_doc in [
            "<Retention xmlns:xml=\"http://www.w3.org/XML/1998/namespac&#101;\"><Value>xmlns:xml=\"&#101;\"</Value></Retention>",
            "<Retention xmlns:xml='http://www.w3.org/XML/1998/namespac&#x65;'><Value>xmlns:xml=\"&#101;\"</Value></Retention>",
            "<Retention xmlns:xml=\"http://www.w3.org/XML/1998/namespace\"><Value>xmlns:xml=\"&#101;\"</Value></Retention>",
        ] {
            let parsed = XmlResponseProcessor::<EmptyAllowed>::from_response(response(
                StatusCode::OK,
                "application/xml",
                xml_ns_doc,
            ))
            .await
            .unwrap();
            assert_eq!(parsed.value.as_deref(), Some("xmlns:xml=\"e\""));
        }
        let retention_xml_ns = XmlResponseProcessor::<crate::ops::object::retention::Retention>::from_response(
            response(
                StatusCode::OK,
                "application/xml",
                "<Retention xmlns:xml=\"http://www.w3.org/XML/1998/namespac&#101;\"><Mode>COMPLIANCE</Mode><RetainUntilDate>2030-01-01T00:00:00Z</RetainUntilDate></Retention>",
            ),
        )
        .await
        .unwrap();
        assert_eq!(
            retention_xml_ns.mode,
            Some(crate::ops::object::retention::ObjectRetentionMode::Compliance)
        );
        assert_eq!(
            retention_xml_ns.retain_until_date.as_deref(),
            Some("2030-01-01T00:00:00Z")
        );

        // XML error responses preserve service details for decimal, hex, and literal `xmlns:xml`
        // spellings, while invalid `xmlns:xml` bindings fall back cleanly to status-only ApiError.
        for valid_err_xml in [
            "<Error xmlns:xml=\"http://www.w3.org/XML/1998/namespac&#101;\"><Code>AccessDenied</Code><Message>denied</Message><RequestId>req-1</RequestId></Error>",
            "<Error xmlns:xml='http://www.w3.org/XML/1998/namespac&#x65;'><Code>AccessDenied</Code><Message>denied</Message><RequestId>req-1</RequestId></Error>",
            "<Error xmlns:xml=\"http://www.w3.org/XML/1998/namespace\"><Code>AccessDenied</Code><Message>denied</Message><RequestId>req-1</RequestId></Error>",
        ] {
            let Err(Error::ApiError {
                status_code,
                message: Some(err_detail),
            }) = XmlResponseProcessor::<crate::ops::object::retention::Retention>::from_response(response(
                StatusCode::FORBIDDEN,
                "application/xml",
                valid_err_xml,
            ))
            .await
            else {
                panic!("expected decoded ApiError for {valid_err_xml}");
            };
            assert_eq!(status_code, StatusCode::FORBIDDEN);
            assert_eq!(err_detail.code, "AccessDenied");
            assert_eq!(err_detail.message, "denied");
            assert_eq!(err_detail.request_id, "req-1");
        }
        let Err(Error::ApiError {
            status_code: bad_ns_status,
            message: bad_ns_detail,
        }) = XmlResponseProcessor::<crate::ops::object::retention::Retention>::from_response(response(
            StatusCode::FORBIDDEN,
            "application/xml",
            "<Error xmlns:xml=\"http://www.w3.org/XML/1998/namespac&#102;\"><Code>AccessDenied</Code><Message>denied</Message></Error>",
        ))
        .await
        else {
            panic!("expected ApiError for invalid xmlns:xml error body");
        };
        assert_eq!(bad_ns_status, StatusCode::FORBIDDEN);
        assert!(bad_ns_detail.is_none());

        // Equivalent XML Schema-instance (`xsi`) namespace spellings (literal vs character
        // references, any prefix, character-referenced `nil` values, whitespace-padded
        // XSD booleans, and `p:nil` appearing before `xmlns:p`) must decode identically.
        for xsi_doc in [
            "<ListBucketSpacesResult xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\"><Prefix xsi:nil=\"true\"/><MaxKeys xsi:nil=\"true\"/></ListBucketSpacesResult>",
            "<ListBucketSpacesResult xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instanc&#101;\"><Prefix xsi:nil=\"true\"/><MaxKeys xsi:nil=\"true\"/></ListBucketSpacesResult>",
            "<ListBucketSpacesResult xmlns:custom='http://www.w3.org/2001/XMLSchema-instanc&#x65;'><Prefix custom:nil=\"&#x74;rue\"/><MaxKeys custom:nil=\"&#49;\"/></ListBucketSpacesResult>",
            "<ListBucketSpacesResult xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\"><Prefix xsi:nil=\" true \"/><MaxKeys xsi:nil=\"&#x20;1&#x20;\"/></ListBucketSpacesResult>",
            "<ListBucketSpacesResult xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\"><Prefix xsi:nil=\"\t\r\ntrue\n\"/><MaxKeys xsi:nil=\"&#9;1&#10;\"/></ListBucketSpacesResult>",
            "<ListBucketSpacesResult><Prefix p:nil=\" true \" xmlns:p=\"http://www.w3.org/2001/XMLSchema-instance\"/><MaxKeys nil:nil=\"&#x20;1&#x20;\" xmlns:nil=\"http://www.w3.org/2001/XMLSchema-instance\"/></ListBucketSpacesResult>",
        ] {
            let spaces = XmlResponseProcessor::<crate::ops::agentic_bucket::ListBucketSpacesResult>::from_response(
                response(StatusCode::OK, "application/xml", xsi_doc),
            )
            .await
            .unwrap();
            assert_eq!(spaces.prefix, None, "doc={xsi_doc}");
            assert_eq!(spaces.max_keys, None, "doc={xsi_doc}");
        }

        // Whitespace-padded false `xsi:nil` booleans and non-XSI whitespace-padded URIs must NOT be nil.
        let non_nil_xsi = XmlResponseProcessor::<crate::ops::agentic_bucket::ListBucketSpacesResult>::from_response(
            response(
                StatusCode::OK,
                "application/xml",
                "<ListBucketSpacesResult xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\"><Prefix xsi:nil=\" false \">abc/</Prefix><MaxKeys xsi:nil=\"&#x20;0&#x20;\">42</MaxKeys></ListBucketSpacesResult>",
            ),
        )
        .await
        .unwrap();
        assert_eq!(non_nil_xsi.prefix.as_deref(), Some("abc/"));
        assert_eq!(non_nil_xsi.max_keys, Some(42));

        let padded_ns_uri = XmlResponseProcessor::<crate::ops::agentic_bucket::ListBucketSpacesResult>::from_response(
            response(
                StatusCode::OK,
                "application/xml",
                "<ListBucketSpacesResult xmlns:xsi=\" http://www.w3.org/2001/XMLSchema-instance \"><Prefix xsi:nil=\"true\">abc/</Prefix></ListBucketSpacesResult>",
            ),
        )
        .await
        .unwrap();
        assert_eq!(padded_ns_uri.prefix.as_deref(), Some("abc/"));

        // Unrelated parent `p:nil` attributes must never be misinterpreted as `xsi:nil="true"`
        // even when a child element legitimately rebinds `p` to `XSI_NS_URI`.
        for shadowed_doc in [
            "<ListBucketSpacesResult xmlns:p=\"urn:vendor\" p:nil=\"&#49;\"><IsTruncated>true</IsTruncated><NextContinuationToken xmlns:p=\"http://www.w3.org/2001/XMLSchema-instance\">page-2</NextContinuationToken></ListBucketSpacesResult>",
            "<ListBucketSpacesResult xmlns:p=\"urn:vendor\" p:nil=\"1\"><IsTruncated>true</IsTruncated><NextContinuationToken xmlns:p=\"http://www.w3.org/2001/XMLSchema-instance\">page-2</NextContinuationToken></ListBucketSpacesResult>",
            "<ListBucketSpacesResult xmlns:p=\"urn:vendor\" p:nil=\"true\"><IsTruncated>true</IsTruncated><NextContinuationToken xmlns:p=\"http://www.w3.org/2001/XMLSchema-instance\">page-2</NextContinuationToken></ListBucketSpacesResult>",
        ] {
            let spaces = XmlResponseProcessor::<crate::ops::agentic_bucket::ListBucketSpacesResult>::from_response(
                response(StatusCode::OK, "application/xml", shadowed_doc),
            )
            .await
            .unwrap();
            assert!(spaces.is_truncated, "doc={shadowed_doc}");
            assert_eq!(
                spaces.next_continuation_token.as_deref(),
                Some("page-2"),
                "doc={shadowed_doc}"
            );
        }

        // Neutralizing `xmlns:*="XSI_NS_URI"` leaves unrelated non-XSI `p:nil` lexical
        // values untouched so both String and numeric (`u8`) `@nil` fields decode cleanly
        // with or without descendant rebinding of `p` to `XSI_NS_URI` (and `@xmlns:p` still
        // decodes to the exact XSI URI string).
        #[derive(Debug, Deserialize)]
        struct ShadowedAttrModel {
            #[serde(rename = "@nil")]
            vendor_nil: String,
            #[serde(rename = "NextContinuationToken")]
            next_token: Option<String>,
        }
        impl XmlRoot for ShadowedAttrModel {
            const ROOT_TAG: &'static str = "ShadowedAttrModel";
        }
        for (xml, expected_val) in [
            (
                "<ShadowedAttrModel xmlns:p=\"urn:vendor\" p:nil=\"1\"><NextContinuationToken xmlns:p=\"http://www.w3.org/2001/XMLSchema-instance\">page-2</NextContinuationToken></ShadowedAttrModel>",
                "1",
            ),
            (
                "<ShadowedAttrModel xmlns:p=\"urn:vendor\" p:nil=\"true\"><NextContinuationToken xmlns:p=\"http://www.w3.org/2001/XMLSchema-instance\">page-2</NextContinuationToken></ShadowedAttrModel>",
                "true",
            ),
            (
                "<ShadowedAttrModel xmlns:p=\"urn:vendor\" p:nil=\"&#49;\"><NextContinuationToken xmlns:p=\"http://www.w3.org/2001/XMLSchema-instance\">page-2</NextContinuationToken></ShadowedAttrModel>",
                "1",
            ),
        ] {
            let parsed = XmlResponseProcessor::<ShadowedAttrModel>::from_response(response(
                StatusCode::OK,
                "application/xml",
                xml,
            ))
            .await
            .unwrap();
            assert_eq!(parsed.vendor_nil, expected_val);
            assert_eq!(parsed.next_token.as_deref(), Some("page-2"));
        }

        #[derive(Debug, Deserialize)]
        struct NumericVendorNilModel {
            #[serde(rename = "@nil")]
            vendor_nil: u8,
            #[serde(rename = "Prefix")]
            prefix: Option<String>,
            #[serde(rename = "NextContinuationToken")]
            next_token: Option<String>,
        }
        impl XmlRoot for NumericVendorNilModel {
            const ROOT_TAG: &'static str = "NumericVendorNilModel";
        }
        // Without descendant rebinding (both XmlResponseProcessor and BodyResponseProcessor):
        let plain_numeric_xml = "<NumericVendorNilModel xmlns:p=\"urn:vendor\" p:nil=\"1\"/>";
        let plain_numeric = XmlResponseProcessor::<NumericVendorNilModel>::from_response(response(
            StatusCode::OK,
            "application/xml",
            plain_numeric_xml,
        ))
        .await
        .unwrap();
        assert_eq!(plain_numeric.vendor_nil, 1);
        let plain_numeric_body = BodyResponseProcessor::<NumericVendorNilModel>::from_response(response(
            StatusCode::OK,
            "application/xml",
            plain_numeric_xml,
        ))
        .await
        .unwrap();
        assert_eq!(plain_numeric_body.vendor_nil, 1);

        // With descendant rebinding `p` to XSI (both XmlResponseProcessor and BodyResponseProcessor):
        let shadowed_numeric_xml = "<NumericVendorNilModel xmlns:p=\"urn:vendor\" p:nil=\"1\"><Prefix xmlns:p=\"http://www.w3.org/2001/XMLSchema-instance\" p:nil=\" true \"/><NextContinuationToken xmlns:p=\"http://www.w3.org/2001/XMLSchema-instance\">page-2</NextContinuationToken></NumericVendorNilModel>";
        let shadowed_numeric = XmlResponseProcessor::<NumericVendorNilModel>::from_response(response(
            StatusCode::OK,
            "application/xml",
            shadowed_numeric_xml,
        ))
        .await
        .unwrap();
        assert_eq!(shadowed_numeric.vendor_nil, 1);
        assert_eq!(shadowed_numeric.prefix, None);
        assert_eq!(shadowed_numeric.next_token.as_deref(), Some("page-2"));
        let shadowed_numeric_body = BodyResponseProcessor::<NumericVendorNilModel>::from_response(response(
            StatusCode::OK,
            "application/xml",
            shadowed_numeric_xml,
        ))
        .await
        .unwrap();
        assert_eq!(shadowed_numeric_body.vendor_nil, 1);
        assert_eq!(shadowed_numeric_body.prefix, None);
        assert_eq!(shadowed_numeric_body.next_token.as_deref(), Some("page-2"));

        // Synthetic XSI namespace declarations must stay completely invisible to
        // strict (`#[serde(deny_unknown_fields)]`) and map-capturing response models
        // on BOTH `XmlResponseProcessor` and `BodyResponseProcessor`, while genuine
        // user declarations (including `xmlns:__ossify_xsi`) are preserved intact.
        #[derive(Debug, Deserialize)]
        #[serde(deny_unknown_fields)]
        struct StrictXsiRootModel {
            #[serde(rename = "@xmlns:p")]
            namespace: String,
            #[serde(rename = "@nil")]
            nil: String,
        }
        impl XmlRoot for StrictXsiRootModel {
            const ROOT_TAG: &'static str = "StrictXsiRootModel";
        }
        let strict_root_xml =
            "<StrictXsiRootModel xmlns:p=\"http://www.w3.org/2001/XMLSchema-instance\" p:nil=\"true\"/>";
        let strict_root = XmlResponseProcessor::<StrictXsiRootModel>::from_response(response(
            StatusCode::OK,
            "application/xml",
            strict_root_xml,
        ))
        .await
        .unwrap();
        assert_eq!(strict_root.namespace, XSI_NS_URI);
        assert_eq!(strict_root.nil, "true");
        let strict_root_body = BodyResponseProcessor::<StrictXsiRootModel>::from_response(response(
            StatusCode::OK,
            "application/xml",
            strict_root_xml,
        ))
        .await
        .unwrap();
        assert_eq!(strict_root_body.namespace, XSI_NS_URI);
        assert_eq!(strict_root_body.nil, "true");

        #[derive(Debug, Deserialize)]
        struct MapCapturingRoot(std::collections::BTreeMap<String, String>);
        impl XmlRoot for MapCapturingRoot {
            const ROOT_TAG: &'static str = "MapCapturingRoot";
        }
        let map_xml = "<MapCapturingRoot xmlns:p=\"http://www.w3.org/2001/XMLSchema-instance\" p:nil=\"true\"/>";
        let expected_map = std::collections::BTreeMap::from([
            ("@nil".to_string(), "true".to_string()),
            ("@xmlns:p".to_string(), XSI_NS_URI.to_string()),
        ]);
        let map_xml_res = XmlResponseProcessor::<MapCapturingRoot>::from_response(response(
            StatusCode::OK,
            "application/xml",
            map_xml,
        ))
        .await
        .unwrap();
        assert_eq!(map_xml_res.0, expected_map);
        let map_body_res = BodyResponseProcessor::<MapCapturingRoot>::from_response(response(
            StatusCode::OK,
            "application/xml",
            map_xml,
        ))
        .await
        .unwrap();
        assert_eq!(map_body_res.0, expected_map);

        // User-declared `xmlns:__ossify_xsi` must be preserved while our allocated
        // synthetic prefix (`__ossify_xsi0`) stays hidden from strict & map models.
        let user_collision_xml = "<MapCapturingRoot xmlns:__ossify_xsi=\"urn:user\" xmlns:p=\"http://www.w3.org/2001/XMLSchema-instance\" p:nil=\"true\"/>";
        let expected_collision_map = std::collections::BTreeMap::from([
            ("@nil".to_string(), "true".to_string()),
            ("@xmlns:__ossify_xsi".to_string(), "urn:user".to_string()),
            ("@xmlns:p".to_string(), XSI_NS_URI.to_string()),
        ]);
        let col_xml_res = XmlResponseProcessor::<MapCapturingRoot>::from_response(response(
            StatusCode::OK,
            "application/xml",
            user_collision_xml,
        ))
        .await
        .unwrap();
        assert_eq!(col_xml_res.0, expected_collision_map);
        let col_body_res = BodyResponseProcessor::<MapCapturingRoot>::from_response(response(
            StatusCode::OK,
            "application/xml",
            user_collision_xml,
        ))
        .await
        .unwrap();
        assert_eq!(col_body_res.0, expected_collision_map);

        // XML 1.0 §3.3.3 literal attribute-value whitespace normalization must apply
        // to ordinary attributes (with or without `xmlns`), replacing literal TAB,
        // LF, CR, and CRLF with a single space while preserving explicit character
        // references (`&#9;`, `&#10;`, `&#13;`).
        for (doc, expected_label) in [
            ("<MapCapturingRoot label=\"a\tb\"/>", "a b"),
            ("<MapCapturingRoot label=\"a&#9;b\"/>", "a\tb"),
            ("<MapCapturingRoot label=\"a\r\nb\rc\nd&#13;&#10;\"/>", "a b c d\r\n"),
            ("<MapCapturingRoot xmlns:v=\"urn:vendor\" label=\"a\tb\"/>", "a b"),
            ("<MapCapturingRoot xmlns:v=\"urn:vendor\" label=\"a&#9;b\"/>", "a\tb"),
        ] {
            let xml_attr_res = XmlResponseProcessor::<MapCapturingRoot>::from_response(response(
                StatusCode::OK,
                "application/xml",
                doc,
            ))
            .await
            .unwrap();
            assert_eq!(
                xml_attr_res.0.get("@label").map(String::as_str),
                Some(expected_label),
                "xml doc={doc:?}"
            );
            let body_attr_res = BodyResponseProcessor::<MapCapturingRoot>::from_response(response(
                StatusCode::OK,
                "application/xml",
                doc,
            ))
            .await
            .unwrap();
            assert_eq!(
                body_attr_res.0.get("@label").map(String::as_str),
                Some(expected_label),
                "body doc={doc:?}"
            );
        }

        // Nested non-optional strict child struct with `p:nil="true"` also filters
        // the synthetic xmlns key at any depth.
        #[derive(Debug, Deserialize)]
        #[serde(deny_unknown_fields)]
        struct StrictChild {
            #[serde(rename = "@nil")]
            nil: String,
        }
        #[derive(Debug, Deserialize)]
        #[serde(deny_unknown_fields)]
        struct StrictOuter {
            #[serde(rename = "@xmlns:p")]
            namespace: String,
            #[serde(rename = "Inner")]
            inner: StrictChild,
        }
        impl XmlRoot for StrictOuter {
            const ROOT_TAG: &'static str = "StrictOuter";
        }
        let nested_strict = XmlResponseProcessor::<StrictOuter>::from_response(response(
            StatusCode::OK,
            "application/xml",
            "<StrictOuter xmlns:p=\"http://www.w3.org/2001/XMLSchema-instance\"><Inner p:nil=\" true \"/></StrictOuter>",
        ))
        .await
        .unwrap();
        assert_eq!(nested_strict.namespace, XSI_NS_URI);
        assert_eq!(nested_strict.inner.nil, "true");

        // Synthetic XML namespace filtering must preserve `quick-xml`'s boolean
        // and numeric key fallback to string visitors on unrelated nested maps.
        #[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
        enum FlagOrName {
            Flag(bool),
            Name(String),
        }
        impl<'de> Deserialize<'de> for FlagOrName {
            fn deserialize<D>(deserializer: D) -> std::result::Result<Self, D::Error>
            where
                D: Deserializer<'de>,
            {
                struct FlagOrNameVisitor;
                impl<'de> Visitor<'de> for FlagOrNameVisitor {
                    type Value = FlagOrName;
                    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                        f.write_str("a boolean or string key")
                    }
                    fn visit_bool<E: de::Error>(self, v: bool) -> std::result::Result<Self::Value, E> {
                        Ok(FlagOrName::Flag(v))
                    }
                    fn visit_str<E: de::Error>(self, v: &str) -> std::result::Result<Self::Value, E> {
                        Ok(FlagOrName::Name(v.to_owned()))
                    }
                    fn visit_string<E: de::Error>(self, v: String) -> std::result::Result<Self::Value, E> {
                        Ok(FlagOrName::Name(v))
                    }
                }
                deserializer.deserialize_bool(FlagOrNameVisitor)
            }
        }
        #[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
        enum NumOrName {
            Num(u32),
            Name(String),
        }
        impl<'de> Deserialize<'de> for NumOrName {
            fn deserialize<D>(deserializer: D) -> std::result::Result<Self, D::Error>
            where
                D: Deserializer<'de>,
            {
                struct NumOrNameVisitor;
                impl<'de> Visitor<'de> for NumOrNameVisitor {
                    type Value = NumOrName;
                    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                        f.write_str("a u32 or string key")
                    }
                    fn visit_u32<E: de::Error>(self, v: u32) -> std::result::Result<Self::Value, E> {
                        Ok(NumOrName::Num(v))
                    }
                    fn visit_str<E: de::Error>(self, v: &str) -> std::result::Result<Self::Value, E> {
                        Ok(NumOrName::Name(v.to_owned()))
                    }
                    fn visit_string<E: de::Error>(self, v: String) -> std::result::Result<Self::Value, E> {
                        Ok(NumOrName::Name(v))
                    }
                }
                deserializer.deserialize_u32(NumOrNameVisitor)
            }
        }
        #[derive(Debug, PartialEq, Eq, Deserialize)]
        struct FallbackMapsRoot {
            #[serde(rename = "Labels")]
            labels: std::collections::BTreeMap<FlagOrName, String>,
            #[serde(rename = "Counters")]
            counters: std::collections::BTreeMap<NumOrName, String>,
            #[serde(rename = "Prefix")]
            prefix: Option<String>,
        }
        impl XmlRoot for FallbackMapsRoot {
            const ROOT_TAG: &'static str = "FallbackMapsRoot";
        }
        let with_nil_xml = "<FallbackMapsRoot xmlns:p=\"http://www.w3.org/2001/XMLSchema-instance\"><Labels><true>yes</true><mode>manual</mode></Labels><Counters><alpha>one</alpha></Counters><Prefix p:nil=\"true\"/></FallbackMapsRoot>";
        let without_nil_xml = "<FallbackMapsRoot xmlns:p=\"http://www.w3.org/2001/XMLSchema-instance\"><Labels><true>yes</true><mode>manual</mode></Labels><Counters><alpha>one</alpha></Counters><Prefix p:nil=\"false\">abc</Prefix></FallbackMapsRoot>";
        let expected_labels = std::collections::BTreeMap::from([
            (FlagOrName::Flag(true), "yes".to_string()),
            (FlagOrName::Name("mode".to_string()), "manual".to_string()),
        ]);
        let expected_counters = std::collections::BTreeMap::from([
            (NumOrName::Name("alpha".to_string()), "one".to_string()),
        ]);
        for (doc, expected_prefix) in [(with_nil_xml, None), (without_nil_xml, Some("abc"))] {
            let xml_res = XmlResponseProcessor::<FallbackMapsRoot>::from_response(response(
                StatusCode::OK,
                "application/xml",
                doc,
            ))
            .await
            .unwrap();
            assert_eq!(xml_res.labels, expected_labels);
            assert_eq!(xml_res.counters, expected_counters);
            assert_eq!(xml_res.prefix.as_deref(), expected_prefix);

            let body_res = BodyResponseProcessor::<FallbackMapsRoot>::from_response(response(
                StatusCode::OK,
                "application/xml",
                doc,
            ))
            .await
            .unwrap();
            assert_eq!(body_res.labels, expected_labels);
            assert_eq!(body_res.counters, expected_counters);
            assert_eq!(body_res.prefix.as_deref(), expected_prefix);
        }

        // Namespace shadowing inside an ignored unknown subtree must not corrupt
        // subsequent `xsi:nil` decoding (even when `quick-xml`'s `read_to_end`
        // under-pops the ignored subtree's namespace scope, and even if the
        // document already mentions `__ossify_xsi`).
        for ignored_subtree_doc in [
            "<ListBucketSpacesResult xmlns:p=\"http://www.w3.org/2001/XMLSchema-instance\"><Extension xmlns:p=\"urn:vendor\"><A></A><B></B></Extension><MaxKeys p:nil=\" true \"/><Prefix p:nil=\"true\"/></ListBucketSpacesResult>",
            "<ListBucketSpacesResult xmlns:p=\"http://www.w3.org/2001/XMLSchema-instance\" xmlns:__ossify_xsi=\"urn:collision\"><Extension xmlns:p=\"urn:vendor\"><A></A><B></B></Extension><MaxKeys p:nil=\"&#x20;1&#x20;\"/><Prefix p:nil=\" true \"/></ListBucketSpacesResult>",
        ] {
            let spaces = XmlResponseProcessor::<crate::ops::agentic_bucket::ListBucketSpacesResult>::from_response(
                response(StatusCode::OK, "application/xml", ignored_subtree_doc),
            )
            .await
            .unwrap();
            assert_eq!(spaces.max_keys, None, "doc={ignored_subtree_doc}");
            assert_eq!(spaces.prefix, None, "doc={ignored_subtree_doc}");
        }

        // XML 1.0 §3.3.3 attribute whitespace normalization must apply BEFORE
        // namespace comparison: literal TAB, LF, CR, and CRLF normalize to a single
        // space (matching `&#32;`), while character-referenced `&#9;` remains distinct.
        for (dup_ws_err, dup_ws_ok) in [
            (
                "<Error xmlns:a=\"urn:vendor\tx\" xmlns:b=\"urn:vendor&#32;x\" a:id=\"1\" b:id=\"2\"><Code>AccessDenied</Code><Message>denied</Message></Error>",
                "<Retention xmlns:a=\"urn:vendor\tx\" xmlns:b=\"urn:vendor&#32;x\" a:id=\"1\" b:id=\"2\"><Mode>GOVERNANCE</Mode></Retention>",
            ),
            (
                "<Error xmlns:a=\"urn:vendor\nx\" xmlns:b=\"urn:vendor&#32;x\" a:id=\"1\" b:id=\"2\"><Code>AccessDenied</Code><Message>denied</Message></Error>",
                "<Retention xmlns:a=\"urn:vendor\nx\" xmlns:b=\"urn:vendor&#32;x\" a:id=\"1\" b:id=\"2\"><Mode>GOVERNANCE</Mode></Retention>",
            ),
            (
                "<Error xmlns:a=\"urn:vendor\rx\" xmlns:b=\"urn:vendor&#32;x\" a:id=\"1\" b:id=\"2\"><Code>AccessDenied</Code><Message>denied</Message></Error>",
                "<Retention xmlns:a=\"urn:vendor\rx\" xmlns:b=\"urn:vendor&#32;x\" a:id=\"1\" b:id=\"2\"><Mode>GOVERNANCE</Mode></Retention>",
            ),
            (
                "<Error xmlns:a=\"urn:vendor\r\nx\" xmlns:b=\"urn:vendor&#32;x\" a:id=\"1\" b:id=\"2\"><Code>AccessDenied</Code><Message>denied</Message></Error>",
                "<Retention xmlns:a=\"urn:vendor\r\nx\" xmlns:b=\"urn:vendor&#32;x\" a:id=\"1\" b:id=\"2\"><Mode>GOVERNANCE</Mode></Retention>",
            ),
        ] {
            let Err(Error::ApiError {
                status_code,
                message,
            }) = XmlResponseProcessor::<crate::ops::object::retention::Retention>::from_response(response(
                StatusCode::FORBIDDEN,
                "application/xml",
                dup_ws_err,
            ))
            .await
            else {
                panic!("expected ApiError for {dup_ws_err:?}");
            };
            assert_eq!(status_code, StatusCode::FORBIDDEN);
            assert!(
                message.is_none(),
                "expected status-only ApiError for duplicate normalized NS attr: {dup_ws_err:?}"
            );

            assert!(
                matches!(
                    XmlResponseProcessor::<crate::ops::object::retention::Retention>::from_response(
                        response(StatusCode::OK, "application/xml", dup_ws_ok),
                    )
                    .await,
                    Err(Error::Other(_))
                ),
                "expected 200 XML rejection for duplicate normalized NS attr: {dup_ws_ok:?}"
            );
        }

        // Character-referenced TAB (`&#9;`) stays distinct from space (`&#32;`).
        let Err(Error::ApiError {
            status_code: distinct_status,
            message: Some(distinct_err),
        }) = XmlResponseProcessor::<crate::ops::object::retention::Retention>::from_response(response(
            StatusCode::FORBIDDEN,
            "application/xml",
            "<Error xmlns:a=\"urn:vendor&#9;x\" xmlns:b=\"urn:vendor&#32;x\" a:id=\"1\" b:id=\"2\"><Code>AccessDenied</Code><Message>denied</Message></Error>",
        ))
        .await
        else {
            panic!("expected decoded ApiError when &#9; and &#32; namespace URIs remain distinct");
        };
        assert_eq!(distinct_status, StatusCode::FORBIDDEN);
        assert_eq!(distinct_err.code, "AccessDenied");
        assert_eq!(distinct_err.message, "denied");

        // BodyResponseProcessor keeps JSON scalar and array support while still rejecting
        // error envelopes and positional arrays for named-field structs.
        let scalar_json = response(StatusCode::OK, "application/json", r#""oss-cn-hangzhou""#);
        assert_eq!(
            BodyResponseProcessor::<String>::from_response(scalar_json)
                .await
                .unwrap(),
            "oss-cn-hangzhou"
        );
        let array_json = response(StatusCode::OK, "application/json", r#"["a","b"]"#);
        assert_eq!(
            BodyResponseProcessor::<Vec<String>>::from_response(array_json)
                .await
                .unwrap(),
            vec!["a".to_string(), "b".to_string()]
        );
        let positional_struct_json = response(StatusCode::OK, "application/json", r#"["oss-cn-hangzhou"]"#);
        assert!(matches!(
            BodyResponseProcessor::<EmptyAllowed>::from_response(positional_struct_json).await,
            Err(Error::InvalidJson(_))
        ));
        let numeric_json = response(StatusCode::OK, "application/json", "1.25");
        assert_eq!(
            BodyResponseProcessor::<f64>::from_response(numeric_json).await.unwrap(),
            1.25
        );
        let numeric_obj_only = response(StatusCode::OK, "application/json", "1.25");
        assert!(matches!(
            JsonResponseProcessor::<f64>::from_response(numeric_obj_only).await,
            Err(Error::Other(_))
        ));
        let positional_fusion_knn = response(
            StatusCode::OK,
            "application/json",
            r#"{"indexName":"idx","knn":["embedding",[0.25],null,null,null,null]}"#,
        );
        assert!(matches!(
            BodyResponseProcessor::<crate::ops::vector_bucket::QueryVectorsFusionRequest>::from_response(
                positional_fusion_knn
            )
            .await,
            Err(Error::InvalidJson(_))
        ));

        let err_json = r#"{"Code":"InternalError","Message":"upstream failure"}"#;
        let err_xml = "<Error><Code>InternalError</Code><Message>upstream failure</Message></Error>";
        let query_err = response(StatusCode::OK, "application/json; charset=utf-8", err_json);
        assert!(matches!(
            JsonResponseProcessor::<crate::ops::vector_bucket::QueryVectorsResult>::from_response(query_err)
                .await,
            Err(Error::Other(_))
        ));
        let query_xml_err = response(StatusCode::OK, "application/xml; charset=UTF-8", err_xml);
        assert!(matches!(
            JsonResponseProcessor::<crate::ops::vector_bucket::QueryVectorsResult>::from_response(
                query_xml_err
            )
            .await,
            Err(Error::InvalidContentType(_))
        ));
        let body_xml_err = response(StatusCode::OK, "application/xml; charset=UTF-8", err_xml);
        assert!(matches!(
            BodyResponseProcessor::<EmptyAllowed>::from_response(body_xml_err).await,
            Err(Error::Other(_))
        ));
        let query_ok = response(StatusCode::OK, "application/json; charset=utf-8", r#"{"vectors":[]}"#);
        assert!(
            JsonResponseProcessor::<crate::ops::vector_bucket::QueryVectorsResult>::from_response(query_ok)
                .await
                .unwrap()
                .vectors
                .is_empty()
        );
        let get_err = response(StatusCode::OK, "application/json; charset=utf-8", err_json);
        assert!(matches!(
            JsonResponseProcessor::<crate::ops::vector_bucket::GetVectorsResult>::from_response(get_err)
                .await,
            Err(Error::Other(_))
        ));
        let list_vec_err = response(StatusCode::OK, "application/json; charset=utf-8", err_json);
        assert!(matches!(
            JsonResponseProcessor::<crate::ops::vector_bucket::ListVectorsResult>::from_response(list_vec_err)
                .await,
            Err(Error::Other(_))
        ));
        let list_idx_err = response(StatusCode::OK, "application/json; charset=utf-8", err_json);
        assert!(matches!(
            JsonResponseProcessor::<crate::ops::vector_bucket::ListVectorIndexesResult>::from_response(
                list_idx_err
            )
            .await,
            Err(Error::Other(_))
        ));

        // Unrelated JSON objects (even without Content-Type) must not silently decode as empty vector results,
        // while explicit empty arrays remain accepted.
        for body in [r#"{"unexpected":true}"#, r#"{}"#] {
            let r1: reqwest::Response = Response::builder().status(StatusCode::OK).body(body).unwrap().into();
            assert!(matches!(
                JsonResponseProcessor::<crate::ops::vector_bucket::QueryVectorsResult>::from_response(r1)
                    .await,
                Err(Error::InvalidJson(_))
            ));
            let r2: reqwest::Response = Response::builder().status(StatusCode::OK).body(body).unwrap().into();
            assert!(matches!(
                JsonResponseProcessor::<crate::ops::vector_bucket::GetVectorsResult>::from_response(r2).await,
                Err(Error::InvalidJson(_))
            ));
            let r3: reqwest::Response = Response::builder().status(StatusCode::OK).body(body).unwrap().into();
            assert!(matches!(
                JsonResponseProcessor::<crate::ops::vector_bucket::ListVectorsResult>::from_response(r3)
                    .await,
                Err(Error::InvalidJson(_))
            ));
            let r4: reqwest::Response = Response::builder().status(StatusCode::OK).body(body).unwrap().into();
            assert!(matches!(
                JsonResponseProcessor::<crate::ops::vector_bucket::ListVectorIndexesResult>::from_response(
                    r4
                )
                .await,
                Err(Error::InvalidJson(_))
            ));
        }
        let ok_no_ct_vectors: reqwest::Response = Response::builder()
            .status(StatusCode::OK)
            .body(r#"{"vectors":[]}"#)
            .unwrap()
            .into();
        assert!(
            JsonResponseProcessor::<crate::ops::vector_bucket::ListVectorsResult>::from_response(
                ok_no_ct_vectors
            )
            .await
            .unwrap()
            .vectors
            .is_empty()
        );
        let ok_no_ct_indexes: reqwest::Response = Response::builder()
            .status(StatusCode::OK)
            .body(r#"{"indexes":[]}"#)
            .unwrap()
            .into();
        assert!(
            JsonResponseProcessor::<crate::ops::vector_bucket::ListVectorIndexesResult>::from_response(
                ok_no_ct_indexes
            )
            .await
            .unwrap()
            .indexes
            .is_empty()
        );
    }

    #[tokio::test]
    async fn xml_response_preserves_xml10_line_separators_and_standard_eols() {
        #[derive(Debug, Default, Deserialize, PartialEq, Eq)]
        #[serde(rename_all = "PascalCase")]
        struct PrefixHolder {
            prefix: String,
        }

        impl XmlRoot for PrefixHolder {
            const ROOT_TAG: &'static str = "Rule";
        }

        let cases = [
            (
                "<?xml version=\"1.0\"?><Rule><Prefix>a\u{2028}b</Prefix></Rule>",
                "a\u{2028}b",
            ),
            (
                "<?xml version=\"1.0\"?><Rule><Prefix>a\u{0085}b</Prefix></Rule>",
                "a\u{0085}b",
            ),
            (
                "<?xml version=\"1.0\"?><Rule><Prefix>a\r\u{0085}b</Prefix></Rule>",
                "a\n\u{0085}b",
            ),
            (
                "<?xml version=\"1.0\"?><Rule><Prefix><![CDATA[a\u{2028}b\u{0085}c]]></Prefix></Rule>",
                "a\u{2028}b\u{0085}c",
            ),
            (
                "<?xml version=\"1.0\"?><Rule><Prefix>a&#13;b\r\nc\rd\ne</Prefix></Rule>",
                "a\rb\nc\nd\ne",
            ),
            (
                "<!DOCTYPE Rule [<?note [?><?quote '?>]><Rule><Prefix>a\u{2028}b\u{0085}c</Prefix></Rule>",
                "a\u{2028}b\u{0085}c",
            ),
        ];

        for (xml, expected) in cases {
            let resp = response(StatusCode::OK, "application/xml", xml);
            let parsed = XmlResponseProcessor::<PrefixHolder>::from_response(resp)
                .await
                .unwrap();
            assert_eq!(parsed.prefix, expected, "xml={xml:?}");

            let body_resp = response(StatusCode::OK, "application/xml", xml);
            let parsed_body = BodyResponseProcessor::<PrefixHolder>::from_response(body_resp)
                .await
                .unwrap();
            assert_eq!(parsed_body.prefix, expected, "body xml={xml:?}");
        }
    }

    #[tokio::test]
    async fn json_response_processor_rejects_xml_and_error_envelopes() {
        #[derive(Debug, Default, Deserialize, PartialEq, Eq)]
        struct Listing {
            #[serde(deserialize_with = "deserialize_null_default")]
            items: Vec<String>,
        }

        let ok_empty = response(StatusCode::OK, "application/json", r#"{"items":[]}"#);
        assert_eq!(
            JsonResponseProcessor::<Listing>::from_response(ok_empty).await.unwrap(),
            Listing { items: vec![] }
        );

        let ok_null = response(StatusCode::OK, "application/json", r#"{"items":null}"#);
        assert_eq!(
            JsonResponseProcessor::<Listing>::from_response(ok_null).await.unwrap(),
            Listing { items: vec![] }
        );

        let xml_on_200 = response(
            StatusCode::OK,
            "application/xml",
            "<Error><Code>InternalError</Code><Message>upstream failure</Message></Error>",
        );
        assert!(matches!(
            JsonResponseProcessor::<Listing>::from_response(xml_on_200).await,
            Err(Error::InvalidContentType(_))
        ));

        for envelope in [
            r#"{"Code":"InternalError","Message":"upstream failure"}"#,
            r#"{"code":"InternalError","message":"upstream failure"}"#,
            r#"{"Code":null,"code":"AccessDenied","message":"denied","items":[]}"#,
            r#"{"Code":123,"code":"AccessDenied","Message":null,"message":"denied","items":[]}"#,
            r#"{"Code":"AccessDenied","Message":"denied","Code":null,"items":[]}"#,
            r#"{"Code":"AccessDenied","Message":"denied","Message":null,"items":[]}"#,
            r#"{"error":"TaskNotFound","code":10000,"detail":"no such task","instance":"req-1"}"#,
            r#"{"error":"TaskNotFound","code":10000,"error":null,"items":[]}"#,
        ] {
            let resp = response(StatusCode::OK, "application/json", envelope);
            assert!(
                matches!(
                    JsonResponseProcessor::<Listing>::from_response(resp).await,
                    Err(Error::Other(_))
                ),
                "envelope={envelope}"
            );
        }

        let unrelated = response(StatusCode::OK, "application/json", r#"{"unexpected":true}"#);
        assert!(matches!(
            JsonResponseProcessor::<Listing>::from_response(unrelated).await,
            Err(Error::InvalidJson(_))
        ));

        // JSON arrays must not bypass object-root / named-field validation via positional serde decoding.
        let array_root = response(StatusCode::OK, "application/json", r#"[null]"#);
        assert!(matches!(
            JsonResponseProcessor::<Listing>::from_response(array_root).await,
            Err(Error::Other(_))
        ));

        // Nested named-field structs must also reject positional JSON arrays.
        #[derive(Debug, Deserialize, PartialEq, Eq)]
        struct NestedRecord {
            key: String,
        }
        #[derive(Debug, Deserialize, PartialEq, Eq)]
        struct NestedContainer {
            records: Vec<NestedRecord>,
            single: Option<NestedRecord>,
        }
        let nested_ok = response(
            StatusCode::OK,
            "application/json",
            r#"{"records":[{"key":"k1"}],"single":{"key":"k2"}}"#,
        );
        assert_eq!(
            JsonResponseProcessor::<NestedContainer>::from_response(nested_ok)
                .await
                .unwrap(),
            NestedContainer {
                records: vec![NestedRecord { key: "k1".into() }],
                single: Some(NestedRecord { key: "k2".into() }),
            }
        );
        for nested_bad in [
            r#"{"records":[["k1"]],"single":null}"#,
            r#"{"records":[],"single":["k2"]}"#,
        ] {
            let resp = response(StatusCode::OK, "application/json", nested_bad);
            assert!(
                matches!(
                    JsonResponseProcessor::<NestedContainer>::from_response(resp).await,
                    Err(Error::InvalidJson(_))
                ),
                "nested_bad={nested_bad}"
            );
        }

        // Built-in SDK JSON models enforce map-only deserialization at their own
        // Deserialize boundaries, so positional JSON arrays are rejected even
        // across Serde's `#[serde(untagged)]` Content buffering boundary.
        #[derive(Debug, Deserialize, PartialEq, Eq)]
        #[serde(untagged)]
        enum UntaggedOutcome {
            Created(crate::ops::tables::bucket::CreateTableBucketResult),
            Message(String),
        }
        #[derive(Debug, Deserialize, PartialEq, Eq)]
        struct UntaggedEnvelope {
            result: UntaggedOutcome,
        }
        let untagged_bad = response(
            StatusCode::OK,
            "application/json",
            r#"{"result":["acs:osstables:cn-hangzhou:1234:bucket/photos"]}"#,
        );
        assert!(matches!(
            JsonResponseProcessor::<UntaggedEnvelope>::from_response(untagged_bad).await,
            Err(Error::InvalidJson(_))
        ));
        let untagged_ok_obj = response(
            StatusCode::OK,
            "application/json",
            r#"{"result":{"arn":"acs:osstables:cn-hangzhou:1234:bucket/photos"}}"#,
        );
        assert_eq!(
            JsonResponseProcessor::<UntaggedEnvelope>::from_response(untagged_ok_obj)
                .await
                .unwrap(),
            UntaggedEnvelope {
                result: UntaggedOutcome::Created(crate::ops::tables::bucket::CreateTableBucketResult {
                    arn: "acs:osstables:cn-hangzhou:1234:bucket/photos".to_string(),
                }),
            }
        );
        let untagged_ok_str = response(StatusCode::OK, "application/json", r#"{"result":"ok"}"#);
        assert_eq!(
            JsonResponseProcessor::<UntaggedEnvelope>::from_response(untagged_ok_str)
                .await
                .unwrap(),
            UntaggedEnvelope {
                result: UntaggedOutcome::Message("ok".to_string()),
            }
        );

        // `ListVectorBucketsResult` and `VectorBucketLoggingStatus` must also enforce
        // map-only deserialization at both outer and nested struct boundaries across
        // `#[serde(untagged)]` Content buffering.
        #[derive(Debug, Deserialize)]
        #[serde(untagged)]
        #[allow(dead_code)]
        enum UntaggedVectorBuckets {
            Listed(crate::ops::vector_bucket::ListVectorBucketsResult),
            Message(String),
        }
        #[derive(Debug, Deserialize)]
        struct UntaggedVectorBucketsEnvelope {
            result: UntaggedVectorBuckets,
        }
        for bad_vb_list in [
            r#"{"result":{"ListAllMyBucketsResult":[null,null,10,true,"next",[]]}}"#,
            r#"{"result":[{}]}"#,
            r#"{"result":{"ListAllMyBucketsResult":1.5}}"#,
            r#"{"result":1.5}"#,
        ] {
            let resp = response(StatusCode::OK, "application/json", bad_vb_list);
            assert!(
                matches!(
                    JsonResponseProcessor::<UntaggedVectorBucketsEnvelope>::from_response(resp).await,
                    Err(Error::InvalidJson(_))
                ),
                "bad_vb_list={bad_vb_list}"
            );
        }
        let ok_vb_list = response(
            StatusCode::OK,
            "application/json",
            r#"{"result":{"ListAllMyBucketsResult":{"MaxKeys":10,"IsTruncated":true,"NextMarker":"next","Buckets":[]}}}"#,
        );
        match JsonResponseProcessor::<UntaggedVectorBucketsEnvelope>::from_response(ok_vb_list)
            .await
            .unwrap()
            .result
        {
            UntaggedVectorBuckets::Listed(listed) => {
                assert_eq!(listed.max_keys, Some(10));
                assert!(listed.is_truncated);
                assert_eq!(listed.next_marker.as_deref(), Some("next"));
                assert!(listed.buckets.is_empty());
            },
            other => panic!("expected Listed variant, got {other:?}"),
        }

        #[derive(Debug, Deserialize, PartialEq, Eq)]
        #[serde(untagged)]
        enum UntaggedVectorLogging {
            Logging(crate::ops::vector_bucket::VectorBucketLoggingStatus),
            Message(String),
        }
        #[derive(Debug, Deserialize, PartialEq, Eq)]
        struct UntaggedVectorLoggingEnvelope {
            result: UntaggedVectorLogging,
        }
        for bad_vb_log in [
            r#"{"result":[{}]}"#,
            r#"{"result":{"BucketLoggingStatus":[null]}}"#,
            r#"{"result":{"BucketLoggingStatus":{"LoggingEnabled":["logs-bucket","prefix/",null]}}}"#,
            r#"{"result":{"BucketLoggingStatus":1.5}}"#,
            r#"{"result":1.5}"#,
        ] {
            let resp = response(StatusCode::OK, "application/json", bad_vb_log);
            assert!(
                matches!(
                    JsonResponseProcessor::<UntaggedVectorLoggingEnvelope>::from_response(resp).await,
                    Err(Error::InvalidJson(_))
                ),
                "bad_vb_log={bad_vb_log}"
            );
        }
        let ok_vb_log_disabled = response(
            StatusCode::OK,
            "application/json",
            r#"{"result":{"BucketLoggingStatus":{}}}"#,
        );
        assert_eq!(
            JsonResponseProcessor::<UntaggedVectorLoggingEnvelope>::from_response(ok_vb_log_disabled)
                .await
                .unwrap(),
            UntaggedVectorLoggingEnvelope {
                result: UntaggedVectorLogging::Logging(
                    crate::ops::vector_bucket::VectorBucketLoggingStatus::default()
                ),
            }
        );
        let ok_vb_log_enabled = response(
            StatusCode::OK,
            "application/json",
            r#"{"result":{"BucketLoggingStatus":{"LoggingEnabled":{"TargetBucket":"logs-bucket","TargetPrefix":"prefix/"}}}}"#,
        );
        assert_eq!(
            JsonResponseProcessor::<UntaggedVectorLoggingEnvelope>::from_response(ok_vb_log_enabled)
                .await
                .unwrap(),
            UntaggedVectorLoggingEnvelope {
                result: UntaggedVectorLogging::Logging(
                    crate::ops::vector_bucket::VectorBucketLoggingStatus {
                        bucket_logging_status: crate::ops::bucket::logging::BucketLoggingStatus {
                            logging_enabled: Some(crate::ops::bucket::logging::LoggingEnabled {
                                target_bucket: "logs-bucket".to_string(),
                                target_prefix: Some("prefix/".to_string()),
                                logging_role: None,
                            }),
                        },
                    }
                ),
            }
        );

        // `LanceTaskParams`, `FusionVector`, `Vector`, and `IcebergMetadata` inside
        // `#[serde(untagged)]` must accept valid fractional floats and legitimate
        // maps while rejecting buffered numeric values for struct/map positions.
        #[derive(Debug, Deserialize)]
        #[serde(untagged)]
        #[allow(dead_code)]
        enum UntaggedLanceParams {
            Params(Box<crate::ops::tables::lance::LanceTaskParams>),
            Message(String),
        }
        #[derive(Debug, Deserialize)]
        struct UntaggedLanceParamsEnv {
            result: UntaggedLanceParams,
        }
        assert!(matches!(
            JsonResponseProcessor::<UntaggedLanceParamsEnv>::from_response(response(
                StatusCode::OK,
                "application/json",
                r#"{"result":1.5}"#,
            ))
            .await,
            Err(Error::InvalidJson(_))
        ));
        let ok_lance_params = JsonResponseProcessor::<UntaggedLanceParamsEnv>::from_response(response(
            StatusCode::OK,
            "application/json",
            r#"{"result":{"materialize_deletions_threshold":0.1}}"#,
        ))
        .await
        .unwrap();
        match ok_lance_params.result {
            UntaggedLanceParams::Params(params) => {
                assert_eq!(params.materialize_deletions_threshold, Some(0.1));
            },
            other => panic!("expected Params variant, got {other:?}"),
        }

        #[derive(Debug, Deserialize)]
        #[serde(untagged)]
        #[allow(dead_code)]
        enum UntaggedFusionHit {
            Hit(crate::ops::vector_bucket::FusionVector),
            Message(String),
        }
        #[derive(Debug, Deserialize)]
        struct UntaggedFusionHitEnv {
            result: UntaggedFusionHit,
        }
        let ok_fusion_hit = JsonResponseProcessor::<UntaggedFusionHitEnv>::from_response(response(
            StatusCode::OK,
            "application/json",
            r#"{"result":{"key":"doc-1","score":0.75,"metadata":{"tag":"a"}}}"#,
        ))
        .await
        .unwrap();
        match ok_fusion_hit.result {
            UntaggedFusionHit::Hit(hit) => {
                assert_eq!(hit.key, "doc-1");
                assert_eq!(hit.score, Some(0.75));
                assert_eq!(
                    hit.metadata.as_ref().and_then(|m| m.get("tag")),
                    Some(&serde_json::json!("a"))
                );
            },
            other => panic!("expected Hit variant, got {other:?}"),
        }
        for bad_fusion_hit in [
            r#"{"result":{"key":"doc-1","score":1e40}}"#,
            r#"{"result":{"key":"doc-1","score":{"$serde_json::private::Number":"1.5"}}}"#,
            r#"{"result":{"key":"doc-1","score":{"$serde_json::private::Number":"1\u002e5"}}}"#,
            r#"{"result":{"key":"doc-1","score":{"$serde_json::private::Number":"1e+2"}}}"#,
            r#"{"result":{"key":"doc-1","score":{"$serde_json::private::Number":"1e-2"}}}"#,
            r#"{"result":{"key":"doc-1","score":{"$serde_json::private::Number":"1E2"}}}"#,
            r#"{"result":{"key":"doc-1","score":{"$serde_json::private::Number":"1e2"}}}"#,
            r#"{"result":{"key":"doc-1","score":{"$serde_json::private::Number":"1E-2"}}}"#,
            r#"{"result":{"key":"doc-1","metadata":1.5}}"#,
            r#"{"result":{"key":"doc-1","metadata":-0}}"#,
        ] {
            assert!(
                matches!(
                    JsonResponseProcessor::<UntaggedFusionHitEnv>::from_response(response(
                        StatusCode::OK,
                        "application/json",
                        bad_fusion_hit,
                    ))
                    .await,
                    Err(Error::InvalidJson(_))
                ),
                "bad_fusion_hit={bad_fusion_hit}"
            );
        }
        for bad_standalone_untagged in [
            r#"{"result":{"key":"doc-1","score":{"$serde_json::private::Number":"1.5"}}}"#,
            r#"{"result":{"key":"doc-1","score":{"$serde_json::private::Number":"1\u002e5"}}}"#,
        ] {
            assert!(
                serde_json::from_str::<UntaggedFusionHitEnv>(bad_standalone_untagged).is_err(),
                "bad_standalone_untagged={bad_standalone_untagged}"
            );
        }
        assert!(
            serde_json::from_str::<UntaggedLanceParamsEnv>(
                r#"{"result":{"materialize_deletions_threshold":{"$serde_json::private::Number":"1\u002e5"}}}"#,
            )
            .is_err()
        );
        let ok_untagged_literal_meta = JsonResponseProcessor::<UntaggedFusionHitEnv>::from_response(
            response(
                StatusCode::OK,
                "application/json",
                r#"{"result":{"key":"doc-1","score":1.5,"metadata":{"$serde_json::private::Number":"1\u002e5"}}}"#,
            ),
        )
        .await
        .unwrap();
        match ok_untagged_literal_meta.result {
            UntaggedFusionHit::Hit(hit) => {
                assert_eq!(hit.score, Some(1.5));
                assert_eq!(
                    hit.metadata
                        .as_ref()
                        .and_then(|m| m.get("$serde_json::private::Number")),
                    Some(&serde_json::json!("1.5"))
                );
            },
            other => panic!("expected Hit variant, got {other:?}"),
        }
        assert!(
            serde_json::from_str::<crate::ops::vector_bucket::QueryVectorsFusionRequest>(
                r#"{"indexName":"idx","sort":[{"$serde_json::private::Number":{"order":"asc","order":"desc"}}]}"#,
            )
            .is_err()
        );
        #[derive(Debug, Deserialize, PartialEq, Eq, Hash)]
        struct NewtypeMapKey(String);
        #[derive(Debug, Deserialize, PartialEq, Eq, Hash)]
        enum EnumMapKey {
            Alpha,
            Beta,
        }
        #[derive(Debug, Deserialize)]
        struct TypedKeyMapsEnv {
            by_newtype: std::collections::HashMap<NewtypeMapKey, String>,
            by_u64: std::collections::HashMap<u64, String>,
            by_enum: std::collections::HashMap<EnumMapKey, String>,
        }
        let typed_keys = JsonResponseProcessor::<TypedKeyMapsEnv>::from_response(response(
            StatusCode::OK,
            "application/json",
            r#"{"by_newtype":{"$serde_json::private::Number":"v1"},"by_u64":{"42":"v2"},"by_enum":{"Alpha":"v3"}}"#,
        ))
        .await
        .unwrap();
        assert_eq!(
            typed_keys
                .by_newtype
                .get(&NewtypeMapKey("$serde_json::private::Number".to_string()))
                .map(String::as_str),
            Some("v1")
        );
        assert_eq!(typed_keys.by_u64.get(&42).map(String::as_str), Some("v2"));
        assert_eq!(
            typed_keys.by_enum.get(&EnumMapKey::Alpha).map(String::as_str),
            Some("v3")
        );
        // Also simulate a custom map key deserialized via `deserialize_newtype_struct` whose
        // underlying deserializer delivers a `visit_map` (matching `Box<serde_json::value::RawValue>`
        // under `serde_json/raw_value`).
        #[derive(Debug)]
        struct RawKeyMap(Vec<(String, u32)>);
        impl<'de> Deserialize<'de> for RawKeyMap {
            fn deserialize<D: Deserializer<'de>>(deserializer: D) -> std::result::Result<Self, D::Error> {
                struct RawLikeKey(String);
                impl<'de> Deserialize<'de> for RawLikeKey {
                    fn deserialize<D2: Deserializer<'de>>(
                        deserializer: D2,
                    ) -> std::result::Result<Self, D2::Error> {
                        struct V;
                        impl<'de> Visitor<'de> for V {
                            type Value = RawLikeKey;
                            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                                f.write_str("a raw-like map key")
                            }
                            fn visit_newtype_struct<D3: Deserializer<'de>>(
                                self,
                                d: D3,
                            ) -> std::result::Result<Self::Value, D3::Error> {
                                String::deserialize(d).map(RawLikeKey)
                            }
                            fn visit_str<E: de::Error>(self, v: &str) -> std::result::Result<Self::Value, E> {
                                Ok(RawLikeKey(v.to_owned()))
                            }
                            fn visit_map<A: MapAccess<'de>>(
                                self,
                                mut map: A,
                            ) -> std::result::Result<Self::Value, A::Error> {
                                let mut out = String::new();
                                while let Some((_, v)) = map.next_entry::<String, String>()? {
                                    out = v;
                                }
                                Ok(RawLikeKey(out))
                            }
                        }
                        deserializer.deserialize_newtype_struct("$serde_json::private::RawValue", V)
                    }
                }
                struct MapV;
                impl<'de> Visitor<'de> for MapV {
                    type Value = RawKeyMap;
                    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                        f.write_str("a map with raw-like keys")
                    }
                    fn visit_map<A: MapAccess<'de>>(
                        self,
                        mut map: A,
                    ) -> std::result::Result<Self::Value, A::Error> {
                        let mut out = Vec::new();
                        while let Some((k, v)) = map.next_entry::<RawLikeKey, u32>()? {
                            out.push((k.0, v));
                        }
                        Ok(RawKeyMap(out))
                    }
                }
                deserializer.deserialize_map(MapV)
            }
        }
        let raw_key_map = JsonResponseProcessor::<RawKeyMap>::from_response(response(
            StatusCode::OK,
            "application/json",
            r#"{"alpha":1}"#,
        ))
        .await
        .unwrap();
        assert_eq!(raw_key_map.0.len(), 1);
        assert_eq!(raw_key_map.0[0].1, 1);
        assert!(
            raw_key_map.0[0].0 == "alpha" || raw_key_map.0[0].0 == "\"alpha\"",
            "unexpected raw-like key: {:?}",
            raw_key_map.0[0].0
        );
        // Round-42 F1: Error-envelope inspection must NOT force arbitrary numeric tokens like
        // `1e400` through `f64` conversion even under envelope-named keys (`detail`, `code`, etc.),
        // so `raw_value` (without `arbitrary_precision`) and `IgnoredAny` consumers decode both
        // `{"detail":1e400}` and `{"payload":1e400}` cleanly.
        let detail_big: std::collections::BTreeMap<String, IgnoredAny> =
            JsonResponseProcessor::from_response(response(
                StatusCode::OK,
                "application/json",
                r#"{"detail":1e400}"#,
            ))
            .await
            .unwrap();
        assert!(detail_big.contains_key("detail"));
        let payload_big: std::collections::BTreeMap<String, IgnoredAny> =
            JsonResponseProcessor::from_response(response(
                StatusCode::OK,
                "application/json",
                r#"{"payload":1e400}"#,
            ))
            .await
            .unwrap();
        assert!(payload_big.contains_key("payload"));
        let raw_like_detail = JsonResponseProcessor::<
            std::collections::BTreeMap<String, RawLikeKeyOrVal>,
        >::from_response(response(
            StatusCode::OK,
            "application/json",
            r#"{"detail":1e400}"#,
        ))
        .await;
        let raw_like_payload = JsonResponseProcessor::<
            std::collections::BTreeMap<String, RawLikeKeyOrVal>,
        >::from_response(response(
            StatusCode::OK,
            "application/json",
            r#"{"payload":1e400}"#,
        ))
        .await;
        #[derive(Debug)]
        struct RawLikeKeyOrVal(String);
        impl<'de> Deserialize<'de> for RawLikeKeyOrVal {
            fn deserialize<D: Deserializer<'de>>(deserializer: D) -> std::result::Result<Self, D::Error> {
                struct V;
                impl<'de> Visitor<'de> for V {
                    type Value = RawLikeKeyOrVal;
                    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                        f.write_str("a raw-like value")
                    }
                    fn visit_newtype_struct<D2: Deserializer<'de>>(
                        self,
                        d: D2,
                    ) -> std::result::Result<Self::Value, D2::Error> {
                        let _ = IgnoredAny::deserialize(d)?;
                        Ok(RawLikeKeyOrVal("ignored".to_string()))
                    }
                    fn visit_map<A: MapAccess<'de>>(
                        self,
                        mut map: A,
                    ) -> std::result::Result<Self::Value, A::Error> {
                        let mut out = String::new();
                        while let Some((_, v)) = map.next_entry::<String, String>()? {
                            out = v;
                        }
                        Ok(RawLikeKeyOrVal(out))
                    }
                }
                deserializer.deserialize_newtype_struct("$serde_json::private::RawValue", V)
            }
        }
        assert_eq!(
            raw_like_detail.unwrap().get("detail").map(|v| v.0.as_str()),
            raw_like_payload.unwrap().get("payload").map(|v| v.0.as_str())
        );

        // Round-42 F2: A newtype named `$serde_json::private::RawValue` must NOT bypass strict
        // named-field object validation when `serde_json/raw_value` is disabled (positional array
        // `[42]` is rejected).
        #[derive(Debug, Deserialize)]
        #[allow(dead_code)]
        struct RawCompatInner {
            value: u32,
        }
        #[derive(Debug, Deserialize)]
        #[serde(rename = "$serde_json::private::RawValue")]
        #[allow(dead_code)]
        struct RawCompat(RawCompatInner);
        #[derive(Debug, Deserialize)]
        #[allow(dead_code)]
        struct RawCompatEnv {
            data: RawCompat,
        }
        assert!(
            JsonResponseProcessor::<RawCompatEnv>::from_response(response(
                StatusCode::OK,
                "application/json",
                r#"{"data":[42]}"#,
            ))
            .await
            .is_err(),
            "RawCompat positional array must be rejected"
        );

        // Round-43 F1: Envelope inspection must NOT reject syntactically valid JSON containing
        // unpaired UTF-16 surrogate escapes (`\uDEAD`) in ignored envelope-named fields or keys
        // when the payload is NOT an error envelope, while still rejecting actual error envelopes
        // and malformed escape syntax (`\uDEAG`).
        for ok_surrogate in [
            r#"{"vectors":[],"detail":"\uDEAD"}"#,
            r#"{"vectors":[],"payload":"\uDEAD"}"#,
            r#"{"vectors":[],"code":"\uDEAD"}"#,
        ] {
            let parsed =
                JsonResponseProcessor::<crate::ops::vector_bucket::ListVectorsResult>::from_response(
                    response(StatusCode::OK, "application/json", ok_surrogate),
                )
                .await
                .unwrap_or_else(|e| panic!("expected ok for {ok_surrogate}, got {e:?}"));
            assert!(parsed.vectors.is_empty());

            let ignored = JsonResponseProcessor::<IgnoredAny>::from_response(response(
                StatusCode::OK,
                "application/json",
                ok_surrogate,
            ))
            .await;
            assert!(ignored.is_ok(), "IgnoredAny failed for {ok_surrogate}: {ignored:?}");
        }
        assert!(
            JsonResponseProcessor::<IgnoredAny>::from_response(response(
                StatusCode::OK,
                "application/json",
                r#"{"vectors":[],"\uDEAD":1}"#,
            ))
            .await
            .is_ok()
        );
        assert!(
            matches!(
                JsonResponseProcessor::<crate::ops::vector_bucket::ListVectorsResult>::from_response(
                    response(
                        StatusCode::OK,
                        "application/json",
                        r#"{"Code":"AccessDenied","Message":"\uDEAD"}"#,
                    ),
                )
                .await,
                Err(Error::Other(msg)) if msg.contains("AccessDenied")
            )
        );
        assert!(
            matches!(
                JsonResponseProcessor::<crate::ops::vector_bucket::ListVectorsResult>::from_response(
                    response(
                        StatusCode::OK,
                        "application/json",
                        r#"{"vectors":[],"detail":"\uDEAG"}"#,
                    ),
                )
                .await,
                Err(Error::InvalidJson(_))
            )
        );
        for bad_direct_score in [
            r#"{"vectors":[{"key":"doc-1","score":{"$serde_json::private::Number":"1.5"}}]}"#,
            r#"{"vectors":[{"key":"doc-1","score":{"$serde_json::private::Number":"1e+2"}}]}"#,
            r#"{"vectors":[{"key":"doc-1","score":{"$serde_json::private::Number":"1e-2"}}]}"#,
        ] {
            assert!(
                matches!(
                    JsonResponseProcessor::<crate::ops::vector_bucket::QueryVectorsFusionResult>::from_response(
                        response(StatusCode::OK, "application/json", bad_direct_score),
                    )
                    .await,
                    Err(Error::InvalidJson(_))
                ),
                "bad_direct_score={bad_direct_score}"
            );
        }
        for (ok_direct_score, expected_score) in [
            (r#"{"vectors":[{"key":"doc-1","score":1.5}]}"#, 1.5_f32),
            (r#"{"vectors":[{"key":"doc-1","score":1E2}]}"#, 100.0_f32),
            (r#"{"vectors":[{"key":"doc-1","score":1E-2}]}"#, 0.01_f32),
        ] {
            let parsed =
                JsonResponseProcessor::<crate::ops::vector_bucket::QueryVectorsFusionResult>::from_response(
                    response(StatusCode::OK, "application/json", ok_direct_score),
                )
                .await
                .unwrap();
            assert_eq!(parsed.vectors[0].score, Some(expected_score));
        }
        for bad_direct_thresh in [
            r#"{"materialize_deletions_threshold":{"$serde_json::private::Number":"1.5"}}"#,
            r#"{"materialize_deletions_threshold":{"$serde_json::private::Number":"1e+2"}}"#,
            r#"{"materialize_deletions_threshold":{"$serde_json::private::Number":"1e-2"}}"#,
        ] {
            assert!(
                serde_json::from_str::<crate::ops::tables::lance::LanceTaskParams>(bad_direct_thresh).is_err(),
                "bad_direct_thresh={bad_direct_thresh}"
            );
            assert!(
                serde_json::from_str::<crate::ops::tables::lance::LanceCompactTaskParams>(bad_direct_thresh)
                    .is_err(),
                "bad_direct_thresh compact={bad_direct_thresh}"
            );
        }
        for prop_val in ["1.5", "1e+2", "1e-2", "1E2", "1e2", "1E-2"] {
            let props_json = format!(
                r#"{{"properties":{{"$serde_json::private::Number":"{prop_val}"}}}}"#
            );
            let meta: crate::ops::tables::table::IcebergMetadata =
                serde_json::from_str(&props_json).unwrap();
            assert_eq!(
                meta.properties
                    .unwrap()
                    .get("$serde_json::private::Number")
                    .map(String::as_str),
                Some(prop_val)
            );
        }
        assert!(
            serde_json::from_str::<crate::ops::tables::table::IcebergMetadata>(r#"{"properties":1.5}"#)
                .is_err()
        );

        // Duplicate typed fields must be rejected instead of silently overwritten by an intermediate Value map.
        let duplicate_field = response(
            StatusCode::OK,
            "application/json",
            r#"{"items":["keep"],"items":null}"#,
        );
        assert!(matches!(
            JsonResponseProcessor::<Listing>::from_response(duplicate_field).await,
            Err(Error::InvalidJson(_))
        ));

        // Invalid UTF-8 in ignored JSON fields must be rejected, while valid non-ASCII UTF-8 succeeds.
        let bad_utf8_json: reqwest::Response = Response::builder()
            .status(StatusCode::OK)
            .header(CONTENT_TYPE, "application/json")
            .body(b"{\"items\":[],\"extra\":\"\xFF\"}".as_slice())
            .unwrap()
            .into();
        assert!(matches!(
            JsonResponseProcessor::<Listing>::from_response(bad_utf8_json).await,
            Err(Error::Other(_))
        ));

        let good_utf8_json = response(
            StatusCode::OK,
            "application/json; charset=\"UTF-8\"",
            "{\"items\":[\"中文\"],\"extra\":\"日本語\"}",
        );
        assert_eq!(
            JsonResponseProcessor::<Listing>::from_response(good_utf8_json)
                .await
                .unwrap(),
            Listing {
                items: vec!["中文".to_string()],
            }
        );

        // Non-UTF-8 charset parameter or conflicting Content-Type headers on JSON response must be rejected.
        let latin1_json = response(StatusCode::OK, "application/json; charset=ISO-8859-1", r#"{"items":[]}"#);
        assert!(matches!(
            JsonResponseProcessor::<Listing>::from_response(latin1_json).await,
            Err(Error::InvalidContentType(_))
        ));
        let conflicting_json: reqwest::Response = Response::builder()
            .status(StatusCode::OK)
            .header(CONTENT_TYPE, "application/json; charset=UTF-8")
            .header(CONTENT_TYPE, "application/json; charset=ISO-8859-1")
            .body(r#"{"items":[]}"#)
            .unwrap()
            .into();
        assert!(matches!(
            JsonResponseProcessor::<Listing>::from_response(conflicting_json).await,
            Err(Error::InvalidContentType(_))
        ));
        let escaped_utf8_json: reqwest::Response = Response::builder()
            .status(StatusCode::OK)
            .header(
                CONTENT_TYPE,
                HeaderValue::from_bytes(b"application/json; note=\"caf\xE9\"; charset=\"UTF\\-8\"").unwrap(),
            )
            .body(r#"{"items":["ok"]}"#)
            .unwrap()
            .into();
        assert_eq!(
            JsonResponseProcessor::<Listing>::from_response(escaped_utf8_json)
                .await
                .unwrap(),
            Listing {
                items: vec!["ok".to_string()],
            }
        );
    }

    #[tokio::test]
    async fn empty_response_processor_rejects_first_non_empty_chunk_without_waiting_for_eof() {
        use tokio::io::{AsyncBufReadExt, AsyncWriteExt};

        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let (done_tx, done_rx) = tokio::sync::oneshot::channel::<()>();
        let server = tokio::spawn(async move {
            let (mut stream, _) = tokio::time::timeout(std::time::Duration::from_secs(5), listener.accept())
                .await
                .unwrap()
                .unwrap();
            let mut reader = tokio::io::BufReader::new(&mut stream);
            let mut line = Vec::new();
            loop {
                line.clear();
                if reader.read_until(b'\n', &mut line).await.unwrap() == 0 || line == b"\r\n" {
                    break;
                }
            }
            // Send a single non-empty chunk and keep the stream open without a terminating 0-chunk.
            stream
                .write_all(
                    b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\nContent-Type: application/json\r\n\r\n5\r\n{\"a\":\r\n",
                )
                .await
                .unwrap();
            stream.flush().await.unwrap();
            let _ = tokio::time::timeout(std::time::Duration::from_secs(5), done_rx).await;
        });

        let resp = reqwest::Client::builder()
            .no_proxy()
            .timeout(std::time::Duration::from_secs(10))
            .build()
            .unwrap()
            .delete(format!("http://{addr}/"))
            .send()
            .await
            .unwrap();
        let err = tokio::time::timeout(
            std::time::Duration::from_secs(2),
            EmptyResponseProcessor::from_response(resp),
        )
        .await
        .expect("EmptyResponseProcessor must reject on first non-empty chunk without waiting for EOF")
        .unwrap_err();
        assert!(matches!(err, Error::Other(_)), "unexpected error: {err:?}");
        let _ = done_tx.send(());
        let _ = server.await;
    }
}
