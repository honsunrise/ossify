use std::borrow::Cow;

use http::Method;
use http::header::HOST;
use reqwest::Request;
use url::Url;

use crate::ser::percent_encode;
use crate::utils::encoded_path;
use crate::{Client, Error, Result, UrlStyle};

/// The resource used to address and sign an OSS operation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OperationScope {
    Service,
    Bucket,
    /// Account-wide on a service client, bucket-specific on a bucket client.
    OptionalBucket,
    VectorService,
    VectorBucket,
}

pub(crate) fn valid_account_id(id: &str) -> bool {
    !id.is_empty() && id.bytes().all(|b| b.is_ascii_digit())
}

pub(crate) fn valid_bucket_label(name: &str) -> bool {
    !name.is_empty() && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
}

impl Client {
    pub(crate) fn request_at(&self, method: Method, scheme: &str, host: &str, path: &str) -> Result<Request> {
        self.request_at_with_defaults(method, scheme, host, path, true)
    }

    fn request_at_with_defaults(
        &self,
        method: Method,
        scheme: &str,
        host: &str,
        path: &str,
        include_default_headers: bool,
    ) -> Result<Request> {
        let url = Url::parse(&format!("{scheme}://{host}{path}"))?;
        if url.path() != path {
            return Err(Error::InvalidArgument(
                "request path would be normalized before transmission".into(),
            ));
        }
        let mut req = Request::new(method, url);
        if include_default_headers {
            req.headers_mut().clone_from(&self.default_headers);
        }
        req.headers_mut().insert(HOST, host.parse()?);
        Ok(req)
    }

    /// The wire path depends on URL style; the canonical resource does not.
    pub(crate) fn object_request(
        &self,
        scope: OperationScope,
        method: Method,
        key: Option<&str>,
        public: bool,
    ) -> Result<(Request, String)> {
        self.object_request_with_defaults(scope, method, key, public, true)
    }

    pub(crate) fn object_request_with_defaults(
        &self,
        scope: OperationScope,
        method: Method,
        key: Option<&str>,
        public: bool,
        include_default_headers: bool,
    ) -> Result<(Request, String)> {
        use OperationScope::{Bucket, OptionalBucket, Service, VectorBucket, VectorService};

        let (scheme, host, style) = if public {
            (&self.raw_public_scheme, self.raw_public_host.as_str(), self.public_url_style)
        } else {
            (&self.raw_internal_scheme, self.raw_internal_host.as_str(), self.url_style)
        };
        let bucket = match scope {
            Service | VectorService => None,
            OptionalBucket => self.bucket.as_deref(),
            Bucket | VectorBucket => Some(
                self.bucket
                    .as_deref()
                    .ok_or_else(|| Error::InvalidArgument("operation requires a bucket".into()))?,
            ),
        };
        let vector_account = if scope == VectorBucket {
            Some(self.account_id.as_deref().ok_or_else(|| {
                Error::InvalidArgument("vector bucket operations require an account ID".into())
            })?)
        } else {
            None
        };
        let mut canonical = match scope {
            VectorService | VectorBucket => format!(
                "/acs%3Aossvector%3A{}%3A{}%3A{}",
                percent_encode(&self.region),
                vector_account.unwrap_or(""),
                bucket.unwrap_or("")
            ),
            _ => bucket.map_or_else(String::new, |b| format!("/{b}")),
        };
        let offset = canonical.len();
        canonical.push('/');
        if let Some(key) = key {
            canonical.extend(encoded_path(key));
        }
        let key_path = &canonical[offset..];
        let target_host = match (style, bucket, vector_account) {
            (UrlStyle::VirtualHosted, Some(b), Some(id)) => Cow::Owned(format!("{b}-{id}.{host}")),
            (UrlStyle::VirtualHosted, Some(b), None) => Cow::Owned(format!("{b}.{host}")),
            _ => Cow::Borrowed(host),
        };
        let path = match (style, bucket, scope) {
            (UrlStyle::Path, Some(b), VectorBucket) => Cow::Owned(format!("/{b}{key_path}")),
            (UrlStyle::Path, Some(_), _) => Cow::Borrowed(canonical.as_str()),
            _ => Cow::Borrowed(key_path),
        };
        Ok((
            self.request_at_with_defaults(method, scheme, &target_host, &path, include_default_headers)?,
            canonical,
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ops::bucket::access_point::ListAccessPoints;
    use crate::ops::vector_bucket::{ListVectorBuckets, PutVectorBucket};

    fn client() -> crate::ClientBuilder {
        Client::builder()
            .endpoint("https://regional.example:8443")
            .region("cn-hangzhou")
            .access_key_id("test")
            .access_key_secret("secret")
    }

    #[tokio::test]
    async fn listing_access_points_uses_the_configured_resource() {
        for (builder, expected) in [
            (client(), "regional.example"),
            (client().bucket("photos"), "photos.regional.example"),
        ] {
            let req = builder
                .build()
                .unwrap()
                .prepare_request(
                    ListAccessPoints {
                        max_keys: Some(10),
                        continuation_token: None,
                    },
                    false,
                    None,
                )
                .await
                .unwrap();
            assert_eq!(req.url().host_str(), Some(expected));
            assert_eq!(req.url().query(), Some("accessPoint&max-keys=10"));
        }
    }

    #[tokio::test]
    async fn vector_listing_needs_no_bucket_or_account_but_bucket_calls_need_both() {
        let build_put = || PutVectorBucket {
            options: Default::default(),
        };
        let service = client().build().unwrap();
        let list = ListVectorBuckets {
            params: Default::default(),
        };
        let req = service.prepare_request(list, false, None).await.unwrap();
        assert_eq!(req.url().as_str(), "https://regional.example:8443/");
        assert!(matches!(
            service.prepare_request(build_put(), false, None).await,
            Err(Error::InvalidArgument(_))
        ));
        let missing_id = client().bucket("photos").build().unwrap();
        assert!(matches!(
            missing_id.prepare_request(build_put(), false, None).await,
            Err(Error::InvalidArgument(_))
        ));
        let scoped = client().bucket("photos").account_id("1234").build().unwrap();
        let req = scoped.prepare_request(build_put(), false, None).await.unwrap();
        assert_eq!(req.url().as_str(), "https://photos-1234.regional.example:8443/");
        assert_eq!(req.headers()[HOST], "photos-1234.regional.example:8443");
        let (_, uri) = scoped
            .object_request(OperationScope::VectorBucket, Method::GET, None, false)
            .unwrap();
        assert_eq!(uri, "/acs%3Aossvector%3Acn-hangzhou%3A1234%3Aphotos/");
        let (_, uri) = scoped
            .object_request(OperationScope::VectorService, Method::GET, None, false)
            .unwrap();
        assert_eq!(uri, "/acs%3Aossvector%3Acn-hangzhou%3A%3A/");

        // UrlStyle::CName preserves the configured host verbatim for both VectorBucket and VectorService.
        let cname_bucket = Client::builder()
            .endpoint("https://photos-1234.regional.example:8443")
            .region("cn-hangzhou")
            .bucket("photos")
            .account_id("1234")
            .url_style(UrlStyle::CName)
            .access_key_id("test")
            .access_key_secret("secret")
            .build()
            .unwrap();
        let (req, uri) = cname_bucket
            .object_request(OperationScope::VectorBucket, Method::GET, None, false)
            .unwrap();
        assert_eq!(req.url().as_str(), "https://photos-1234.regional.example:8443/");
        assert_eq!(uri, "/acs%3Aossvector%3Acn-hangzhou%3A1234%3Aphotos/");

        let cname_regional = client().url_style(UrlStyle::CName).build().unwrap();
        let (req, uri) = cname_regional
            .object_request(OperationScope::VectorService, Method::GET, None, false)
            .unwrap();
        assert_eq!(req.url().as_str(), "https://regional.example:8443/");
        assert_eq!(uri, "/acs%3Aossvector%3Acn-hangzhou%3A%3A/");
    }

    #[test]
    fn object_keys_are_not_trimmed_or_double_encoded() {
        let service = client()
            .bucket("photos")
            .url_style(UrlStyle::Path)
            .build()
            .unwrap();
        let key = " /prefix//a%2Fb #雪 ";
        let (req, uri) = service
            .object_request(OperationScope::Bucket, Method::GET, Some(key), false)
            .unwrap();
        assert_eq!(req.url().path(), "/photos/%20/prefix//a%252Fb%20%23%E9%9B%AA%20");
        assert_eq!(uri, req.url().path());
        assert!(
            service
                .object_request(OperationScope::Bucket, Method::GET, Some("prefix/../file"), false)
                .is_err()
        );
    }
}
