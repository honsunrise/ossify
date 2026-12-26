//! OSS Tables resource APIs. Use a client configured for `{region}.oss-tables.aliyuncs.com`.
//! A table bucket ARN, not the classic OSS default bucket, identifies the signing resource.

pub mod bucket;
pub mod lance;
pub mod maintenance;
pub mod namespace;
pub mod table;

use std::borrow::Cow;

pub use bucket::TableBucketOperations;
use http::Method;
use http::header::{CONTENT_LENGTH, CONTENT_TYPE, HeaderValue};
pub use lance::LanceTableMaintenanceOperations;
pub use maintenance::TableMaintenanceOperations;
pub use namespace::NamespaceOperations;
use serde::{Deserialize, Serialize};
pub use table::TableOperations;

use crate::body::content_md5;
use crate::credential::SignContext;
use crate::endpoint::{valid_account_id, valid_bucket_label};
use crate::ser::percent_encode;
use crate::utils::encoded_path;
use crate::{Client, Error, ResponseProcessor, Result, UrlStyle};

/// Encryption settings used by table buckets and tables.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EncryptionConfiguration {
    pub sse_algorithm: String,
    #[serde(rename = "kmsKeyArn", skip_serializing_if = "Option::is_none")]
    pub kms_key_arn: Option<String>,
}

impl<'de> Deserialize<'de> for EncryptionConfiguration {
    fn deserialize<D>(deserializer: D) -> std::result::Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Wire {
            sse_algorithm: String,
            #[serde(rename = "kmsKeyArn", alias = "kmsKeyARN", default)]
            kms_key_arn: Option<String>,
        }
        let wire = Wire::deserialize(crate::response::MapOnlyStructDeserializer(deserializer))?;
        Ok(Self {
            sse_algorithm: wire.sse_algorithm,
            kms_key_arn: wire.kms_key_arn,
        })
    }
}

fn bucket_identity<'a>(arn: &'a str, region: &str) -> Result<(&'a str, &'a str)> {
    let parse = || {
        let (arn_region, rest) = arn.strip_prefix("acs:osstables:")?.split_once(':')?;
        let (account, bucket) = rest.split_once(":bucket/")?;
        (arn_region == region && valid_account_id(account) && valid_bucket_label(bucket))
            .then_some((account, bucket))
    };
    parse()
        .ok_or_else(|| Error::InvalidArgument("expected a table bucket ARN in the configured region".into()))
}

// The HTTP path escapes each identifier separately (including the slash in an ARN).
// Tables V4 signs the *decoded* path, escaped again with all slashes preserved.
fn prepare(
    client: &Client,
    method: Method,
    arn: Option<&str>,
    segments: &[&str],
) -> Result<(reqwest::Request, String)> {
    let host = match arn.map(|a| bucket_identity(a, &client.region)).transpose()? {
        Some((account, bucket)) if client.url_style == UrlStyle::VirtualHosted => {
            Cow::Owned(format!("{bucket}-{account}.{}", client.raw_internal_host))
        },
        _ => Cow::Borrowed(client.raw_internal_host.as_str()),
    };
    let mut canonical = match arn {
        Some(arn) => format!("/{}", encoded_path(arn)),
        None => format!("/acs%3Aosstables%3A{}%3A%3Abucket/", percent_encode(&client.region)),
    };
    let mut path = String::new();
    for segment in segments {
        if segment.is_empty() {
            return Err(Error::InvalidArgument("OSS Tables path segment must not be empty".into()));
        }
        path.push('/');
        path.push_str(&percent_encode(segment));
        canonical.push('/');
        canonical.extend(encoded_path(segment));
    }
    Ok((client.request_at(method, &client.raw_internal_scheme, &host, &path)?, canonical))
}

async fn send<R: ResponseProcessor, Q: Serialize + ?Sized, B: Serialize + ?Sized>(
    client: &Client,
    method: Method,
    bucket_arn: Option<&str>,
    segments: &[&str],
    query: Option<&Q>,
    body: Option<&B>,
) -> Result<R::Output> {
    send_with_headers::<R, Q, B>(client, method, bucket_arn, segments, query, body, http::HeaderMap::new())
        .await
}

async fn send_with_headers<R: ResponseProcessor, Q: Serialize + ?Sized, B: Serialize + ?Sized>(
    client: &Client,
    method: Method,
    bucket_arn: Option<&str>,
    segments: &[&str],
    query: Option<&Q>,
    body: Option<&B>,
    headers: http::HeaderMap,
) -> Result<R::Output> {
    let (mut request, canonical_uri) = prepare(client, method, bucket_arn, segments)?;
    request.headers_mut().extend(headers);
    request
        .headers_mut()
        .insert(CONTENT_TYPE, HeaderValue::from_static("application/json"));
    if let Some(body) = body {
        let bytes = serde_json::to_vec(body)?;
        request.headers_mut().insert("content-md5", content_md5(&bytes));
        request.headers_mut().insert(CONTENT_LENGTH, bytes.len().into());
        *request.body_mut() = Some(bytes.into());
    }
    client
        .sign(
            &mut request,
            SignContext {
                region: &client.region,
                product: "osstables",
                canonical_uri: &canonical_uri,
                query,
                additional_headers: Default::default(),
            },
            None,
        )
        .await?;
    client.execute::<R>(request).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn table_hosts_and_canonical_paths_match_the_two_oss_tables_scopes() {
        let client = Client::builder()
            .endpoint("https://tables.example:8443")
            .region("cn-hangzhou")
            .bucket("not-a-table-bucket")
            .build()
            .unwrap();
        let arn = "acs:osstables:cn-hangzhou:1234:bucket/photos";
        let (req, uri) = prepare(&client, Method::GET, Some(arn), &["namespaces", arn, "x/y%"]).unwrap();
        assert_eq!(
            req.url().as_str(),
            "https://photos-1234.tables.example:8443/namespaces/acs%3Aosstables%3Acn-hangzhou%3A1234%3Abucket%2Fphotos/x%2Fy%25"
        );
        assert_eq!(
            uri,
            "/acs%3Aosstables%3Acn-hangzhou%3A1234%3Abucket/photos/namespaces/acs%3Aosstables%3Acn-hangzhou%3A1234%3Abucket/photos/x/y%25"
        );
        let (req, uri) = prepare(&client, Method::GET, None, &["buckets"]).unwrap();
        assert_eq!(req.url().as_str(), "https://tables.example:8443/buckets");
        assert_eq!(uri, "/acs%3Aosstables%3Acn-hangzhou%3A%3Abucket//buckets");
        assert!(
            prepare(
                &client,
                Method::GET,
                Some("acs:osstables:cn-beijing:1234:bucket/photos"),
                &["buckets"]
            )
            .is_err()
        );
        assert!(matches!(
            prepare(&client, Method::DELETE, Some(arn), &["tables", arn, "prod", ""]),
            Err(Error::InvalidArgument(_))
        ));
        assert!(matches!(
            prepare(&client, Method::DELETE, Some(arn), &["namespaces", arn, ""]),
            Err(Error::InvalidArgument(_))
        ));
    }

    // Reference signatures from the Aliyun Go SDK v2 v1.6.1, with the same date and headers.
    #[test]
    fn scoped_requests_match_the_official_vector_and_tables_signers() {
        use crate::OperationScope;
        use crate::credential::auth_to;
        use crate::credentials::Credentials;

        let mut headers = http::HeaderMap::new();
        headers.insert(CONTENT_TYPE, HeaderValue::from_static("application/json"));
        headers.insert("x-oss-meta-test", HeaderValue::from_static("verify"));
        let client = Client::builder()
            .endpoint("https://regional.example")
            .region("cn-hangzhou")
            .bucket("photos")
            .account_id("1234")
            .default_headers(headers)
            .build()
            .unwrap();
        let arn = "acs:osstables:cn-hangzhou:1234:bucket/photos";
        let credentials = Credentials::new("ak", "sk");
        let time = "2024-01-02T03:04:05Z".parse().unwrap();
        for ((mut request, uri), product, signature) in [
            (
                client
                    .object_request(OperationScope::VectorBucket, Method::GET, None, false)
                    .unwrap(),
                "oss",
                "027cf55e32fb247c888ac0987c07a24f1a719b640f5fafb61543ceeb3710556a",
            ),
            (
                prepare(&client, Method::GET, Some(arn), &["namespaces", arn, "x/y%"]).unwrap(),
                "osstables",
                "4a3158df110455de9d598d42f5f29ed16ecb4bc196a9954dcd26752fad0bad60",
            ),
            (
                prepare(&client, Method::GET, None, &["buckets"]).unwrap(),
                "osstables",
                "b759caf86992b4871988e854c472ebb6e5f5c1c7d9e4d5feab6e452ae7d25e45",
            ),
        ] {
            let context = SignContext::<()> {
                region: "cn-hangzhou",
                product,
                canonical_uri: &uri,
                query: None,
                additional_headers: Default::default(),
            };
            auth_to(&credentials, &mut request, context, None, time).unwrap();
            assert_eq!(
                request.headers()[http::header::AUTHORIZATION],
                format!(
                    "OSS4-HMAC-SHA256 Credential=ak/20240102/cn-hangzhou/{product}/aliyun_v4_request,Signature={signature}"
                )
            );
        }
    }
}
