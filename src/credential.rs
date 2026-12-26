use std::borrow::Cow;
use std::collections::HashSet;
use std::fmt::Write;

use anyhow::Result;
use http::header::{AUTHORIZATION, DATE};
use http::{HeaderMap, HeaderValue};
use jiff::Timestamp;
use jiff::fmt::rfc2822;
use serde::Serialize;

use crate::credentials::Credentials;
use crate::{Error, QueryAuthOptions, ser};

const UNSIGNED_PAYLOAD: &str = "UNSIGNED-PAYLOAD";
const SIGNATURE_VERSION: &str = "OSS4-HMAC-SHA256";
const SDK_CLIENT: &str = concat!("ossify/", env!("CARGO_PKG_VERSION"));

pub(crate) struct SignContext<'a, Q: ?Sized> {
    pub region: &'a str,
    pub product: &'a str,
    pub canonical_uri: &'a str,
    pub query: Option<&'a Q>,
    pub additional_headers: HashSet<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "kebab-case")]
struct WithCredentialQuery<'a, Q>
where
    Q: Serialize,
{
    x_oss_client: &'a str,
    x_oss_date: &'a str,
    x_oss_signature_version: &'a str,
    x_oss_credential: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    x_oss_security_token: Option<&'a str>,
    #[serde(skip_serializing_if = "str::is_empty")]
    x_oss_additional_headers: &'a str,
    #[serde(flatten)]
    query: Option<Q>,
    #[serde(flatten)]
    query_auth_options: QueryAuthOptions,
}

pub(crate) fn auth_to<Q>(
    credentials: &Credentials,
    request: &mut reqwest::Request,
    SignContext {
        region,
        product,
        canonical_uri,
        additional_headers,
        query,
    }: SignContext<'_, Q>,
    query_auth_options: Option<QueryAuthOptions>,
    datetime: Timestamp,
) -> Result<()>
where
    Q: Serialize + ?Sized,
{
    let is_query_auth = query_auth_options.is_some();

    let datetime_iso8601_str = datetime.strftime("%Y%m%dT%H%M%SZ").to_string();

    // Prepare scope
    let date_iso8601_str = &datetime_iso8601_str[..8];
    let scope = build_scope(date_iso8601_str, region, product);

    if !is_query_auth {
        set_signing_headers(request.headers_mut(), credentials, datetime, &datetime_iso8601_str)?;
    }
    let payload = resolve_content_sha256(request.headers_mut(), is_query_auth)?;
    let headers = request.headers();
    let names = signed_additional_names(headers, additional_headers);
    let canonical_additional_headers_str = names.join(";");
    let canonical_headers_str = canonical_headers(headers, &names)?;

    // Canonical query
    let mut canonical_query = if let Some(query_auth_options) = query_auth_options {
        validate_query_auth_options(&query_auth_options)?;
        let has_security_token = credentials.security_token.is_some();
        let has_additional_headers = !canonical_additional_headers_str.is_empty();
        let with_credential = WithCredentialQuery {
            x_oss_credential: format!("{}/{scope}", credentials.access_key_id),
            x_oss_client: SDK_CLIENT,
            x_oss_date: &datetime_iso8601_str,
            x_oss_signature_version: SIGNATURE_VERSION,
            x_oss_security_token: credentials.security_token.as_deref(),
            x_oss_additional_headers: &canonical_additional_headers_str,
            query_auth_options,
            query,
        };
        let serialized = ser::to_string(&with_credential)?;
        dedup_presign_query(&serialized, has_security_token, has_additional_headers)?
    } else if let Some(query) = query {
        ser::to_string(query)?
    } else {
        String::new()
    };

    // Prepare Authorization
    let method = request.method();
    let canonical_request = format!(
        "{}\n{canonical_uri}\n{canonical_query}\n{canonical_headers_str}\n{canonical_additional_headers_str}\n{payload}",
        method.as_str(),
    );

    // Prepare string to sign
    let string_to_sign = format!(
        "{SIGNATURE_VERSION}\n{datetime_iso8601_str}\n{scope}\n{}",
        sha256_hex(&canonical_request)
    );

    let signature = hex::encode(calculate_signature(
        &credentials.access_key_secret,
        date_iso8601_str,
        region,
        product,
        &string_to_sign,
    )?);

    if is_query_auth {
        write!(canonical_query, "&x-oss-signature={signature}")?;
    } else {
        let mut credential_header =
            format!("{SIGNATURE_VERSION} Credential={}/{scope}", credentials.access_key_id);
        if !canonical_additional_headers_str.is_empty() {
            write!(&mut credential_header, ",AdditionalHeaders={canonical_additional_headers_str}")?;
        }
        write!(&mut credential_header, ",Signature={signature}")?;
        let authorization = HeaderValue::from_str(&credential_header)?;
        let headers = request.headers_mut();
        headers.insert(AUTHORIZATION, authorization);
    }

    if !canonical_query.is_empty() {
        request.url_mut().set_query(Some(&canonical_query));
    }

    Ok(())
}

fn is_reserved_presign_param(key: &str) -> bool {
    key.eq_ignore_ascii_case("x-oss-signature")
        || key.eq_ignore_ascii_case("x-oss-signature-version")
        || key.eq_ignore_ascii_case("x-oss-credential")
        || key.eq_ignore_ascii_case("x-oss-date")
        || key.eq_ignore_ascii_case("x-oss-expires")
        || key.eq_ignore_ascii_case("x-oss-security-token")
        || key.eq_ignore_ascii_case("x-oss-additional-headers")
        || key.eq_ignore_ascii_case("x-oss-client")
}

fn validate_query_auth_options(options: &QueryAuthOptions) -> Result<()> {
    if options.version_id.as_deref() == Some("") {
        return Err(Error::InvalidArgument(
            "version_id must not be empty; omit it to target the latest version".into(),
        )
        .into());
    }
    for (key, value) in &options.additional_parameters {
        if is_reserved_presign_param(key) {
            return Err(Error::InvalidArgument(format!(
                "query parameter '{key}' is managed by the signer and cannot be set via additional_parameters"
            ))
            .into());
        }
        if key == "versionId" && value.is_empty() {
            return Err(Error::InvalidArgument(
                "versionId must not be empty; omit it to target the latest version".into(),
            )
            .into());
        }
    }
    Ok(())
}

fn dedup_presign_query(
    query: &str,
    has_security_token: bool,
    has_additional_headers: bool,
) -> Result<String> {
    if query.is_empty() {
        return Ok(String::new());
    }
    let mut output = String::with_capacity(query.len());
    let mut prev: Option<(&str, Option<&str>)> = None;
    for pair in query.split('&') {
        let (key, value) = match pair.split_once('=') {
            Some((k, v)) => (k, Some(v)),
            None => (pair, None),
        };
        if key.eq_ignore_ascii_case("x-oss-signature")
            || (!has_security_token && key.eq_ignore_ascii_case("x-oss-security-token"))
            || (!has_additional_headers && key.eq_ignore_ascii_case("x-oss-additional-headers"))
        {
            return Err(Error::InvalidArgument(format!(
                "query parameter '{key}' is reserved for signing and cannot be set manually"
            ))
            .into());
        }
        if let Some((prev_key, prev_value)) = prev {
            if key == prev_key {
                if value == prev_value {
                    continue;
                }
                return Err(Error::InvalidArgument(format!("conflicting query parameter '{key}'")).into());
            }
        }
        if !output.is_empty() {
            output.push('&');
        }
        output.push_str(pair);
        prev = Some((key, value));
    }
    Ok(output)
}

fn resolve_content_sha256(headers: &mut HeaderMap, is_query_auth: bool) -> Result<Cow<'static, str>> {
    let mut values = headers.get_all("x-oss-content-sha256").iter();
    let Some(first) = values.next() else {
        if !is_query_auth {
            headers.insert("x-oss-content-sha256", HeaderValue::from_static(UNSIGNED_PAYLOAD));
        }
        return Ok(Cow::Borrowed(UNSIGNED_PAYLOAD));
    };
    if values.next().is_some() {
        return Err(Error::InvalidArgument(
            "x-oss-content-sha256 header must not have multiple values".into(),
        )
        .into());
    }
    let raw = first.to_str()?;
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(Error::InvalidArgument("x-oss-content-sha256 header must not be empty".into()).into());
    }
    let normalized = trimmed.to_owned();
    if trimmed.len() != raw.len() {
        headers.insert("x-oss-content-sha256", HeaderValue::from_str(&normalized)?);
    }
    Ok(Cow::Owned(normalized))
}

fn set_signing_headers(
    headers: &mut HeaderMap,
    credentials: &Credentials,
    datetime: Timestamp,
    iso_date: &str,
) -> Result<()> {
    static HTTP_DATE: rfc2822::DateTimePrinter = rfc2822::DateTimePrinter::new();
    headers.insert("x-sdk-client", HeaderValue::from_static(SDK_CLIENT));
    headers.insert("x-oss-date", iso_date.parse()?);
    headers.insert(DATE, HTTP_DATE.timestamp_to_string(&datetime)?.parse()?);
    if let Some(token) = &credentials.security_token {
        headers.insert("x-oss-security-token", token.parse()?);
    }
    Ok(())
}

fn signed_additional_names(headers: &HeaderMap, additional: HashSet<String>) -> Vec<String> {
    let mut names: Vec<_> = additional
        .into_iter()
        .filter_map(|mut name| {
            name.make_ascii_lowercase();
            (headers.get(&name).is_some_and(|v| !v.is_empty()) && !is_default_signed_header(&name))
                .then_some(name)
        })
        .collect();
    names.sort_unstable();
    names.dedup();
    names
}

#[inline]
fn build_scope(date_iso8601_str: &str, region: &str, product: &str) -> String {
    format!("{date_iso8601_str}/{region}/{product}/aliyun_v4_request")
}

#[inline]
pub(crate) fn sha256_hex(message: &str) -> String {
    use sha2::{Digest, Sha256};

    let mut hasher = Sha256::new();
    hasher.update(message);
    hex::encode(hasher.finalize())
}

#[inline]
pub(crate) fn hmac256(key: &[u8], message: &str) -> Result<Vec<u8>> {
    use hmac::{Hmac, KeyInit, Mac};
    use sha2::Sha256;

    let mut mac = Hmac::<Sha256>::new_from_slice(key)?;
    mac.update(message.as_bytes());
    let signature = mac.finalize();
    Ok(signature.into_bytes().to_vec())
}

fn calculate_signature(
    access_key_secret: &str,
    date_iso8601_str: &str,
    region: &str,
    product: &str,
    string_to_sign: &str,
) -> Result<Vec<u8>> {
    let key_string = format!("aliyun_v4{access_key_secret}");
    let date_key = hmac256(key_string.as_bytes(), date_iso8601_str)?;
    let date_region_key = hmac256(&date_key, region)?;
    let date_region_service_key = hmac256(&date_region_key, product)?;
    let signing_key = hmac256(&date_region_service_key, "aliyun_v4_request")?;
    let signature = hmac256(&signing_key, string_to_sign)?;
    Ok(signature)
}

fn is_default_signed_header(name: &str) -> bool {
    name.starts_with("x-oss-") || matches!(name, "content-md5" | "content-type")
}

fn canonical_headers(input: &HeaderMap, additional_headers: &[String]) -> Result<String> {
    let mut names: Vec<_> = input
        .keys()
        .map(|k| k.as_str())
        .filter(|name| {
            is_default_signed_header(name)
                || additional_headers
                    .binary_search_by(|s| s.as_str().cmp(name))
                    .is_ok()
        })
        .collect();
    names.sort_unstable();
    let mut output = String::new();
    for name in names {
        output.push_str(name);
        output.push(':');
        for (index, value) in input.get_all(name).iter().enumerate() {
            if index != 0 {
                output.push(',');
            }
            output.push_str(value.to_str()?.trim());
        }
        output.push('\n');
    }
    Ok(output)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_build_scope() {
        assert_eq!(
            build_scope("20240101", "cn-hangzhou", "oss"),
            "20240101/cn-hangzhou/oss/aliyun_v4_request"
        );
    }

    #[test]
    fn test_sha256_hex_empty() {
        // SHA-256 of empty string
        assert_eq!(
            sha256_hex(""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
    }

    #[test]
    fn test_sha256_hex_known_value() {
        // SHA-256 of "hello"
        assert_eq!(
            sha256_hex("hello"),
            "2cf24dba5fb0a30e26e83b2ac5b9e29e1b161e5c1fa7425e73043362938b9824"
        );
    }

    #[test]
    fn test_hmac256() {
        let result = hmac256(b"key", "message").unwrap();
        assert_eq!(result.len(), 32); // HMAC-SHA256 always produces 32 bytes
        assert_eq!(
            hex::encode(&result),
            "6e9ef29b75fffc5b7abae527d58fdadb2fe42e7219011976917343065f58ed4a"
        );
    }

    #[test]
    fn test_calculate_signature_deterministic() {
        let sig1 = calculate_signature("secret", "20240101", "cn-hangzhou", "oss", "test-string").unwrap();
        let sig2 = calculate_signature("secret", "20240101", "cn-hangzhou", "oss", "test-string").unwrap();
        assert_eq!(sig1, sig2);
    }

    #[test]
    fn test_calculate_signature_different_secrets() {
        let sig1 = calculate_signature("secret1", "20240101", "cn-hangzhou", "oss", "test").unwrap();
        let sig2 = calculate_signature("secret2", "20240101", "cn-hangzhou", "oss", "test").unwrap();
        assert_ne!(sig1, sig2);
    }

    #[test]
    fn test_calculate_signature_different_dates() {
        let sig1 = calculate_signature("secret", "20240101", "cn-hangzhou", "oss", "test").unwrap();
        let sig2 = calculate_signature("secret", "20240202", "cn-hangzhou", "oss", "test").unwrap();
        assert_ne!(sig1, sig2);
    }

    #[test]
    fn test_calculate_signature_different_regions() {
        let sig1 = calculate_signature("secret", "20240101", "cn-hangzhou", "oss", "test").unwrap();
        let sig2 = calculate_signature("secret", "20240101", "cn-beijing", "oss", "test").unwrap();
        assert_ne!(sig1, sig2);
    }

    #[test]
    fn test_canonical_headers_filters_x_oss_prefix() {
        let mut headers = HeaderMap::new();
        headers.insert("x-oss-date", HeaderValue::from_static("20240101T000000Z"));
        headers.insert("x-oss-content-sha256", HeaderValue::from_static("UNSIGNED-PAYLOAD"));
        headers.insert("host", HeaderValue::from_static("example.com"));

        let result = canonical_headers(&headers, &[]).unwrap();

        assert!(result.contains("x-oss-content-sha256:UNSIGNED-PAYLOAD\n"));
        assert!(result.contains("x-oss-date:20240101T000000Z\n"));
        assert!(!result.contains("host"));
    }

    #[test]
    fn test_canonical_headers_includes_content_type() {
        let mut headers = HeaderMap::new();
        headers.insert("content-type", HeaderValue::from_static("application/json"));
        headers.insert("accept", HeaderValue::from_static("*/*"));

        let result = canonical_headers(&headers, &[]).unwrap();

        assert!(result.contains("content-type:application/json\n"));
        assert!(!result.contains("accept"));
    }

    #[test]
    fn test_canonical_headers_includes_content_md5() {
        let mut headers = HeaderMap::new();
        headers.insert("content-md5", HeaderValue::from_static("abc123"));

        let result = canonical_headers(&headers, &[]).unwrap();

        assert!(result.contains("content-md5:abc123\n"));
    }

    #[test]
    fn test_canonical_headers_includes_additional_headers() {
        let mut headers = HeaderMap::new();
        headers.insert("host", HeaderValue::from_static("example.com"));
        headers.insert("x-custom", HeaderValue::from_static("value"));

        let result = canonical_headers(&headers, &[String::from("host")]).unwrap();

        assert!(result.contains("host:example.com\n"));
        assert!(!result.contains("x-custom"));
    }

    #[test]
    fn test_canonical_headers_sorted() {
        let mut headers = HeaderMap::new();
        headers.insert("x-oss-z", HeaderValue::from_static("z"));
        headers.insert("x-oss-a", HeaderValue::from_static("a"));
        headers.insert("x-oss-m", HeaderValue::from_static("m"));

        let result = canonical_headers(&headers, &[]).unwrap();

        let lines: Vec<&str> = result.trim_end().split('\n').collect();
        assert_eq!(lines, vec!["x-oss-a:a", "x-oss-m:m", "x-oss-z:z"]);
    }

    #[test]
    fn test_canonical_headers_trims_values() {
        let mut headers = HeaderMap::new();
        headers.insert("x-oss-test", HeaderValue::from_static("  value  "));

        let result = canonical_headers(&headers, &[]).unwrap();

        assert!(result.contains("x-oss-test:value\n"));
    }

    #[test]
    fn test_canonical_headers_empty() {
        let headers = HeaderMap::new();
        let result = canonical_headers(&headers, &[]).unwrap();
        assert_eq!(result, "");
    }

    fn build_test_request(url: &str) -> reqwest::Request {
        let client = reqwest::Client::new();
        client.get(url).build().unwrap()
    }

    #[test]
    fn test_auth_to_adds_authorization_header() {
        let credentials = Credentials {
            access_key_id: "test-ak-id".to_string(),
            access_key_secret: "test-ak-secret".to_string(),
            security_token: None,
            expiration: None,
        };

        let mut request = build_test_request("https://example.oss-cn-hangzhou.aliyuncs.com/");

        let sign_context: SignContext<'_, ()> = SignContext {
            region: "cn-hangzhou",
            product: "oss",
            canonical_uri: "/test-bucket/test-key",
            query: None,
            additional_headers: HashSet::new(),
        };

        auth_to(&credentials, &mut request, sign_context, None, Timestamp::now()).unwrap();

        let headers = request.headers();
        assert!(headers.contains_key(AUTHORIZATION));
        let auth_value = headers.get(AUTHORIZATION).unwrap().to_str().unwrap();
        assert!(auth_value.starts_with("OSS4-HMAC-SHA256 Credential=test-ak-id/"));
        assert!(auth_value.contains(",Signature="));

        assert!(headers.contains_key("x-oss-date"));
        assert!(headers.contains_key("x-oss-content-sha256"));
        assert!(headers.contains_key("x-sdk-client"));
        assert!(headers.contains_key(DATE));
    }

    #[test]
    fn test_auth_to_with_security_token() {
        let credentials = Credentials {
            access_key_id: "test-ak-id".to_string(),
            access_key_secret: "test-ak-secret".to_string(),
            security_token: Some("test-security-token".to_string()),
            expiration: None,
        };

        let mut request = build_test_request("https://example.oss-cn-hangzhou.aliyuncs.com/");

        let sign_context: SignContext<'_, ()> = SignContext {
            region: "cn-hangzhou",
            product: "oss",
            canonical_uri: "/test-bucket/",
            query: None,
            additional_headers: HashSet::new(),
        };

        auth_to(&credentials, &mut request, sign_context, None, Timestamp::now()).unwrap();

        let headers = request.headers();
        assert_eq!(
            headers.get("x-oss-security-token").unwrap().to_str().unwrap(),
            "test-security-token"
        );
    }

    #[test]
    fn test_auth_to_query_auth_sets_query_string() {
        let credentials = Credentials {
            access_key_id: "test-ak-id".to_string(),
            access_key_secret: "test-ak-secret".to_string(),
            security_token: None,
            expiration: None,
        };

        let mut request = build_test_request("https://example.oss-cn-hangzhou.aliyuncs.com/");

        let sign_context: SignContext<'_, ()> = SignContext {
            region: "cn-hangzhou",
            product: "oss",
            canonical_uri: "/test-bucket/test-key",
            query: None,
            additional_headers: HashSet::new(),
        };

        let query_auth_options = QueryAuthOptions::builder().x_oss_expires(3600).build();
        auth_to(
            &credentials,
            &mut request,
            sign_context,
            Some(query_auth_options),
            Timestamp::now(),
        )
        .unwrap();

        // In query auth mode, no Authorization header should be set
        assert!(!request.headers().contains_key(AUTHORIZATION));
        // Query string should contain the signature
        let query = request.url().query().unwrap();
        assert!(query.contains("x-oss-signature="));
        assert!(query.contains("x-oss-credential="));
        assert!(query.contains("x-oss-signature-version=OSS4-HMAC-SHA256"));
        // No STS token was provided so it must not appear in the query string
        assert!(!query.contains("x-oss-security-token"));
    }

    #[test]
    fn presigned_version_and_arbitrary_keys_round_trip_and_headers_affect_signature() {
        let sign = |value| {
            let mut request = build_test_request("https://example.test/key");
            request
                .headers_mut()
                .append("x-custom", HeaderValue::from_static("first"));
            request
                .headers_mut()
                .append("x-custom", HeaderValue::from_static(value));
            let context = SignContext::<()> {
                region: "cn-hangzhou",
                product: "oss",
                canonical_uri: "/test/key",
                query: None,
                additional_headers: HashSet::from(["X-Custom".into(), "x-custom".into()]),
            };
            let options = QueryAuthOptions::builder()
                .x_oss_expires(60)
                .version_id("42")
                .additional_parameter("a&b", " / ")
                .build();
            auth_to(
                &Credentials::new("ak", "sk"),
                &mut request,
                context,
                Some(options),
                "2024-01-02T03:04:05Z".parse().unwrap(),
            )
            .unwrap();
            request
                .url()
                .query_pairs()
                .into_owned()
                .collect::<std::collections::HashMap<_, _>>()
        };
        let query = sign("second");
        assert_eq!(query["versionId"], "42");
        assert_eq!(query["a&b"], " / ");
        assert_eq!(query["x-oss-additional-headers"], "x-custom");
        assert_ne!(query["x-oss-signature"], sign("other")["x-oss-signature"]);
    }

    #[test]
    fn test_auth_to_query_auth_with_security_token() {
        // When STS credentials are used, the security token must appear in
        // the presigned URL query string so the server can look up the
        // temporary key pair.
        let credentials = Credentials {
            access_key_id: "STS.test-sts-ak".to_string(),
            access_key_secret: "test-sts-secret".to_string(),
            security_token: Some("test-security-token".to_string()),
            expiration: None,
        };

        let mut request = build_test_request("https://example.oss-cn-hangzhou.aliyuncs.com/");

        let sign_context: SignContext<'_, ()> = SignContext {
            region: "cn-hangzhou",
            product: "oss",
            canonical_uri: "/test-bucket/test-key",
            query: None,
            additional_headers: HashSet::new(),
        };

        let query_auth_options = QueryAuthOptions::builder().x_oss_expires(3600).build();
        auth_to(
            &credentials,
            &mut request,
            sign_context,
            Some(query_auth_options),
            Timestamp::now(),
        )
        .unwrap();

        let query = request.url().query().unwrap();
        // STS token must be present in the query string
        assert!(
            query.contains("x-oss-security-token=test-security-token"),
            "query missing x-oss-security-token: {query}"
        );
        // Signature fields must still be present
        assert!(query.contains("x-oss-signature="));
        assert!(query.contains("x-oss-credential=STS.test-sts-ak"));
    }

    #[test]
    fn header_auth_preserves_caller_content_sha256_in_signature() {
        let credentials = Credentials::new("ak", "sk");
        let ts: Timestamp = "2024-01-02T03:04:05Z".parse().unwrap();

        let sign = |sha: Option<&'static str>| {
            let mut request = build_test_request("https://example.oss-cn-hangzhou.aliyuncs.com/key");
            if let Some(sha) = sha {
                request
                    .headers_mut()
                    .insert("x-oss-content-sha256", HeaderValue::from_static(sha));
            }
            let context = SignContext::<()> {
                region: "cn-hangzhou",
                product: "oss",
                canonical_uri: "/test-bucket/key",
                query: None,
                additional_headers: HashSet::new(),
            };
            auth_to(&credentials, &mut request, context, None, ts).unwrap();
            (
                request
                    .headers()
                    .get("x-oss-content-sha256")
                    .unwrap()
                    .to_str()
                    .unwrap()
                    .to_string(),
                request
                    .headers()
                    .get(AUTHORIZATION)
                    .unwrap()
                    .to_str()
                    .unwrap()
                    .to_string(),
            )
        };

        let empty_sha = "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855";
        let (default_hash, default_auth) = sign(None);
        let (custom_hash, custom_auth) = sign(Some(empty_sha));
        let (padded_hash, padded_auth) =
            sign(Some("  e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855  "));
        assert_eq!(default_hash, UNSIGNED_PAYLOAD);
        assert_eq!(custom_hash, empty_sha);
        assert_eq!(padded_hash, empty_sha);
        assert_eq!(padded_auth, custom_auth);
        assert_ne!(default_auth, custom_auth);

        // Empty or whitespace-only x-oss-content-sha256 is rejected.
        for bad_sha in ["", "   "] {
            let mut request = build_test_request("https://example.oss-cn-hangzhou.aliyuncs.com/key");
            request
                .headers_mut()
                .insert("x-oss-content-sha256", HeaderValue::from_str(bad_sha).unwrap());
            let context = SignContext::<()> {
                region: "cn-hangzhou",
                product: "oss",
                canonical_uri: "/test-bucket/key",
                query: None,
                additional_headers: HashSet::new(),
            };
            let err = auth_to(&credentials, &mut request, context, None, ts)
                .unwrap_err()
                .downcast::<Error>()
                .unwrap();
            assert!(matches!(err, Error::InvalidArgument(_)), "bad_sha={bad_sha:?}");
        }

        // Duplicate x-oss-content-sha256 headers are rejected so payload and canonical headers cannot diverge.
        let mut request = build_test_request("https://example.oss-cn-hangzhou.aliyuncs.com/key");
        request
            .headers_mut()
            .append("x-oss-content-sha256", HeaderValue::from_static(empty_sha));
        request
            .headers_mut()
            .append("x-oss-content-sha256", HeaderValue::from_static(UNSIGNED_PAYLOAD));
        let context = SignContext::<()> {
            region: "cn-hangzhou",
            product: "oss",
            canonical_uri: "/test-bucket/key",
            query: None,
            additional_headers: HashSet::new(),
        };
        let err = auth_to(&credentials, &mut request, context, None, ts)
            .unwrap_err()
            .downcast::<Error>()
            .unwrap();
        assert!(matches!(err, Error::InvalidArgument(_)));
    }

    #[test]
    fn presign_deduplicates_identical_query_keys_and_rejects_conflicts() {
        #[derive(Serialize)]
        struct Params {
            #[serde(rename = "versionId")]
            version_id: &'static str,
        }

        let credentials = Credentials::new("ak", "sk");
        let ts: Timestamp = "2024-01-02T03:04:05Z".parse().unwrap();

        // Identical versionId on both sides deduplicates to a single query pair.
        let mut req = build_test_request("https://example.test/key");
        let options = QueryAuthOptions::builder()
            .x_oss_expires(60)
            .version_id("v1")
            .build();
        let params = Params { version_id: "v1" };
        auth_to(
            &credentials,
            &mut req,
            SignContext {
                region: "cn-hangzhou",
                product: "oss",
                canonical_uri: "/bucket/key",
                query: Some(&params),
                additional_headers: HashSet::new(),
            },
            Some(options),
            ts,
        )
        .unwrap();
        let version_values: Vec<_> = req
            .url()
            .query_pairs()
            .filter(|(k, _)| k == "versionId")
            .map(|(_, v)| v.into_owned())
            .collect();
        assert_eq!(version_values, vec!["v1"]);

        // Conflicting versionId values fail with InvalidArgument.
        let mut req = build_test_request("https://example.test/key");
        let options = QueryAuthOptions::builder()
            .x_oss_expires(60)
            .version_id("v2")
            .build();
        let err = auth_to(
            &credentials,
            &mut req,
            SignContext {
                region: "cn-hangzhou",
                product: "oss",
                canonical_uri: "/bucket/key",
                query: Some(&params),
                additional_headers: HashSet::new(),
            },
            Some(options),
            ts,
        )
        .unwrap_err()
        .downcast::<Error>()
        .unwrap();
        assert!(matches!(err, Error::InvalidArgument(_)));

        // Reserved signer-managed parameters in additional_parameters are rejected,
        // even when the signer would not otherwise emit them (e.g. no STS token or no additional headers).
        for (key, value) in [
            ("x-oss-signature", "forged"),
            ("X-OSS-Signature", "forged"),
            ("x-oss-security-token", "forged-token"),
            ("x-oss-additional-headers", "host"),
            ("x-oss-expires", "9999"),
            ("x-oss-date", "20240102T030405Z"),
        ] {
            let mut req = build_test_request("https://example.test/key");
            let options = QueryAuthOptions::builder()
                .x_oss_expires(60)
                .additional_parameter(key, value)
                .build();
            let err = auth_to(
                &credentials,
                &mut req,
                SignContext::<()> {
                    region: "cn-hangzhou",
                    product: "oss",
                    canonical_uri: "/bucket/key",
                    query: None,
                    additional_headers: HashSet::new(),
                },
                Some(options),
                ts,
            )
            .unwrap_err()
            .downcast::<Error>()
            .unwrap();
            assert!(matches!(err, Error::InvalidArgument(_)), "key={key}");
        }

        // Empty versionId on QueryAuthOptions or additional_parameters is rejected
        // (both standalone and when paired with a non-empty operation query versionId).
        for (query, options) in [
            (
                None,
                QueryAuthOptions::builder()
                    .x_oss_expires(60)
                    .version_id("")
                    .build(),
            ),
            (
                Some(&params),
                QueryAuthOptions::builder()
                    .x_oss_expires(60)
                    .version_id("")
                    .build(),
            ),
            (
                None,
                QueryAuthOptions::builder()
                    .x_oss_expires(60)
                    .additional_parameter("versionId", "")
                    .build(),
            ),
        ] {
            let mut req = build_test_request("https://example.test/key");
            let err = auth_to(
                &credentials,
                &mut req,
                SignContext {
                    region: "cn-hangzhou",
                    product: "oss",
                    canonical_uri: "/bucket/key",
                    query,
                    additional_headers: HashSet::new(),
                },
                Some(options),
                ts,
            )
            .unwrap_err()
            .downcast::<Error>()
            .unwrap();
            assert!(matches!(err, Error::InvalidArgument(_)));
        }
    }
}
