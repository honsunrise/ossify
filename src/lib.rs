#![doc = include_str!("../README.md")]

macro_rules! impl_string_enum_deserialize {
    (
        $ty:ident {
            $($wire:literal => $variant:ident),+ $(,)?
        }
        other => $other:ident
    ) => {
        impl<'de> ::serde::Deserialize<'de> for $ty {
            fn deserialize<D>(deserializer: D) -> ::std::result::Result<Self, D::Error>
            where
                D: ::serde::Deserializer<'de>,
            {
                let value = String::deserialize(deserializer)?;
                Ok(match value.as_str() {
                    $($wire => Self::$variant,)+
                    _ => Self::$other(value),
                })
            }
        }
    };
    (
        $ty:ident {
            $($wire:literal => $variant:ident),+ $(,)?
        }
    ) => {
        impl<'de> ::serde::Deserialize<'de> for $ty {
            fn deserialize<D>(deserializer: D) -> ::std::result::Result<Self, D::Error>
            where
                D: ::serde::Deserializer<'de>,
            {
                let value = String::deserialize(deserializer)?;
                match value.as_str() {
                    $($wire => Ok(Self::$variant),)+
                    other => Err(::serde::de::Error::unknown_variant(other, &[$($wire),+])),
                }
            }
        }
    };
}
pub(crate) use impl_string_enum_deserialize;

pub mod body;
mod credential;
pub mod credentials;
mod endpoint;
mod error;
pub mod ops;
mod query_auth_option;
pub mod response;
mod ser;
mod utils;

use std::collections::HashSet;
use std::time::Duration;

use http::HeaderMap;
use serde::Serialize;
use tracing::trace;
use url::Url;

pub use self::body::MakeBody;
use self::credential::SignContext;
use self::credentials::{
    CredentialsProvider,
    DefaultCredentialsChain,
    DynCredentialsProvider,
    StaticCredentialsProvider,
};
pub use self::endpoint::OperationScope;
pub use self::error::{Error, Result};
pub use self::query_auth_option::{QueryAuthOptions, QueryAuthOptionsBuilder};
pub use self::response::ResponseProcessor;
pub use self::utils::escape_path;

/// Alias for a type-erased error type.
pub type BoxError = Box<dyn std::error::Error + Send + Sync>;

#[derive(Debug, Clone)]
pub struct Prepared<Q = (), B = ()> {
    /// The HTTP Method used for this operation (e.g. GET, PATCH, DELETE)
    pub method: http::Method,
    /// The Key for this operation
    pub key: Option<String>,
    /// Additional headers used for signature calculation
    pub additional_headers: HashSet<String>,
    /// The headers for the request, if any
    pub headers: Option<HeaderMap>,
    /// The query string for the request, if any
    pub query: Option<Q>,
    /// The body of the request, if any
    pub body: Option<B>,
}

impl<Q, B> Default for Prepared<Q, B> {
    fn default() -> Self {
        Self {
            method: http::Method::GET,
            key: None,
            additional_headers: HashSet::new(),
            headers: None,
            query: None,
            body: None,
        }
    }
}

pub trait Ops: Sized {
    const PRODUCT: &'static str = "oss";
    const SCOPE: OperationScope = OperationScope::Bucket;

    type Query;
    type Body: MakeBody;
    type Response;

    fn prepare(self) -> Result<Prepared<Self::Query, <Self::Body as MakeBody>::Body>>;
}

pub(crate) trait Request<P> {
    type Response;

    fn request(&self, ops: P) -> impl Future<Output = Result<Self::Response>>;

    fn presign(
        &self,
        ops: P,
        public: bool,
        query_auth_options: Option<QueryAuthOptions>,
    ) -> impl Future<Output = Result<String>>;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum UrlStyle {
    #[default]
    VirtualHosted,
    Path,
    CName,
}

/// Configuration for the API client.
/// Allows users to customize its behaviors.
pub struct ClientConfig {
    /// The maximum time limit for an request.
    pub http_timeout: Duration,
    /// A default set of HTTP headers which will be sent with each API request.
    pub default_headers: http::HeaderMap,
    /// The URL style to use for the API client that uses internal endpoint.
    pub url_style: UrlStyle,
    /// The URL style to use for the API client that uses public endpoint.
    pub public_url_style: UrlStyle,
}

impl Default for ClientConfig {
    fn default() -> Self {
        ClientConfig {
            http_timeout: Duration::from_secs(30),
            default_headers: http::HeaderMap::default(),
            url_style: UrlStyle::default(),
            public_url_style: UrlStyle::default(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct Client {
    http_client: reqwest::Client,
    default_headers: HeaderMap,

    raw_internal_host: String,
    raw_internal_scheme: String,
    raw_public_host: String,
    raw_public_scheme: String,
    region: String,
    bucket: Option<String>,
    account_id: Option<String>,
    url_style: UrlStyle,
    public_url_style: UrlStyle,
    credentials_provider: DynCredentialsProvider,
}

impl Client {
    pub fn builder() -> ClientBuilder {
        ClientBuilder::new()
    }

    async fn prepare_request<P>(
        &self,
        ops: P,
        public: bool,
        query_auth_options: Option<QueryAuthOptions>,
    ) -> Result<reqwest::Request>
    where
        P: Ops + Send + 'static,
        P::Query: Serialize + Clone + Send,
        P::Response: ResponseProcessor + Send,
        P::Body: MakeBody + Send,
    {
        let Prepared {
            method,
            key,
            additional_headers,
            headers: extra_headers,
            query,
            body,
        } = ops.prepare()?;

        let (mut request, canonical_uri) = self.object_request_with_defaults(
            P::SCOPE,
            method,
            key.as_deref(),
            public,
            query_auth_options.is_none(),
        )?;
        // Fill the headers if any
        if let Some(extra_headers) = extra_headers {
            request.headers_mut().extend(extra_headers);
        }

        // Fill the body if any
        if let Some(body) = body {
            P::Body::make_body(body, &mut request)?;
        }

        // Prepare sign context
        let sign_context = SignContext {
            region: &self.region,
            product: P::PRODUCT,
            canonical_uri: &canonical_uri,
            query: query.as_ref(),
            additional_headers,
        };

        self.sign(&mut request, sign_context, query_auth_options).await?;

        Ok(request)
    }

    async fn sign<Q: Serialize + ?Sized>(
        &self,
        request: &mut reqwest::Request,
        context: SignContext<'_, Q>,
        options: Option<QueryAuthOptions>,
    ) -> Result<()> {
        let credentials = self.credentials_provider.get_credentials().await?;
        credential::auth_to(&credentials, request, context, options, jiff::Timestamp::now())
            .map_err(|err| err.downcast::<Error>().unwrap_or_else(Error::Unexpected))
    }

    async fn execute<R: ResponseProcessor>(&self, request: reqwest::Request) -> Result<R::Output> {
        trace!(method = %request.method(), "Sending OSS request");
        R::from_response(self.http_client.execute(request).await?).await
    }
}

impl<P> Request<P> for Client
where
    P: Ops + Send + 'static,
    P::Query: Clone + Serialize + Send,
    P::Response: ResponseProcessor + Send,
    P::Body: MakeBody + Send,
{
    type Response = <P::Response as ResponseProcessor>::Output;

    async fn request(&self, ops: P) -> Result<Self::Response> {
        let request = self.prepare_request(ops, false, None).await?;

        self.execute::<P::Response>(request).await
    }

    async fn presign(
        &self,
        ops: P,
        public: bool,
        query_auth_options: Option<QueryAuthOptions>,
    ) -> Result<String> {
        let request = self.prepare_request(ops, public, query_auth_options).await?;

        let sign_url = request.url().to_string();
        Ok(sign_url)
    }
}

pub struct ClientBuilder {
    config: ClientConfig,
    endpoint: Option<String>,
    public_endpoint: Option<String>,
    region: Option<String>,
    bucket: Option<String>,
    account_id: Option<String>,
    access_key_id: Option<String>,
    access_key_secret: Option<String>,
    security_token: Option<String>,
    credentials_provider: Option<DynCredentialsProvider>,
}

impl ClientBuilder {
    pub fn new() -> Self {
        Self {
            config: ClientConfig::default(),
            endpoint: None,
            public_endpoint: None,
            region: None,
            bucket: None,
            account_id: None,
            access_key_id: None,
            access_key_secret: None,
            security_token: None,
            credentials_provider: None,
        }
    }

    /// Set the OSS endpoint URL
    pub fn endpoint<T: AsRef<str>>(mut self, endpoint: T) -> Self {
        self.endpoint = Some(endpoint.as_ref().to_string());
        self
    }

    /// Set the public OSS endpoint URL (optional, defaults to endpoint if not set)
    pub fn public_endpoint<T: AsRef<str>>(mut self, public_endpoint: T) -> Self {
        self.public_endpoint = Some(public_endpoint.as_ref().to_string());
        self
    }

    /// Set the OSS region
    pub fn region<T: AsRef<str>>(mut self, region: T) -> Self {
        self.region = Some(region.as_ref().to_string());
        self
    }

    /// Set the bucket for bucket and object operations. Omit it for an account-level client.
    pub fn bucket<T: AsRef<str>>(mut self, bucket: T) -> Self {
        self.bucket = Some(bucket.as_ref().to_string());
        self
    }

    /// Set the owning Alibaba Cloud account ID for bucket-scoped OSS Vectors operations.
    pub fn account_id(mut self, account_id: impl Into<String>) -> Self {
        self.account_id = Some(account_id.into());
        self
    }

    /// Set the access key ID for authentication.
    ///
    /// When combined with [`Self::access_key_secret`] (and optionally
    /// [`Self::security_token`]) this installs a
    /// [`StaticCredentialsProvider`]. For dynamic credentials (RRSA, ECS RAM
    /// role, …) use [`Self::credentials_provider`] instead.
    pub fn access_key_id<T: AsRef<str>>(mut self, access_key_id: T) -> Self {
        self.access_key_id = Some(access_key_id.as_ref().to_string());
        self
    }

    /// Set the access key secret for authentication. See
    /// [`Self::access_key_id`].
    pub fn access_key_secret<T: AsRef<str>>(mut self, access_key_secret: T) -> Self {
        self.access_key_secret = Some(access_key_secret.as_ref().to_string());
        self
    }

    /// Set the security token (optional, for temporary STS credentials
    /// supplied out-of-band).
    pub fn security_token<T: AsRef<str>>(mut self, security_token: T) -> Self {
        self.security_token = Some(security_token.as_ref().to_string());
        self
    }

    /// Use a custom [`CredentialsProvider`]. This takes precedence over
    /// [`Self::access_key_id`] / [`Self::access_key_secret`] /
    /// [`Self::security_token`].
    ///
    /// For RRSA (RAM Roles for Service Accounts) pass an instance of
    /// [`credentials::RrsaCredentialsProvider`]; for a zero-config setup that
    /// also reads credentials from environment variables use
    /// [`credentials::DefaultCredentialsChain`].
    pub fn credentials_provider<P>(mut self, provider: P) -> Self
    where
        P: CredentialsProvider + 'static,
    {
        self.credentials_provider = Some(DynCredentialsProvider::new(provider));
        self
    }

    /// Set the HTTP timeout for requests
    pub fn http_timeout(mut self, timeout: Duration) -> Self {
        self.config.http_timeout = timeout;
        self
    }

    /// Set default headers to be sent with each request
    pub fn default_headers(mut self, headers: http::HeaderMap) -> Self {
        self.config.default_headers = headers;
        self
    }

    /// Set the URL style for requests that use internal endpoint
    pub fn url_style(mut self, style: UrlStyle) -> Self {
        self.config.url_style = style;
        self
    }

    /// Set the URL style for requests that use public endpoint
    pub fn public_url_style(mut self, style: UrlStyle) -> Self {
        self.config.public_url_style = style;
        self
    }

    /// Build the Client with the configured parameters
    pub fn build(self) -> Result<Client> {
        // Validate required fields
        let endpoint = self
            .endpoint
            .ok_or_else(|| Error::InvalidArgument("endpoint is required".to_string()))?;
        let region = self
            .region
            .ok_or_else(|| Error::InvalidArgument("region is required".to_string()))?;
        if self
            .bucket
            .as_deref()
            .is_some_and(|name| !endpoint::valid_bucket_label(name))
        {
            return Err(Error::InvalidArgument("invalid bucket name".into()));
        }
        if self
            .account_id
            .as_deref()
            .is_some_and(|id| !endpoint::valid_account_id(id))
        {
            return Err(Error::InvalidArgument("account ID must contain decimal digits".into()));
        }

        // Parse endpoint URL
        let endpoint_url = Url::parse(&endpoint)?;
        let raw_internal_host = endpoint_authority(&endpoint_url)?;
        let raw_internal_scheme = endpoint_url.scheme().to_owned();

        // Parse public endpoint URL (use internal endpoint if not specified)
        let public_endpoint_str = self.public_endpoint.as_ref().unwrap_or(&endpoint);
        let public_endpoint_url = Url::parse(public_endpoint_str)?;
        let raw_public_host = endpoint_authority(&public_endpoint_url)?;
        let raw_public_scheme = public_endpoint_url.scheme().to_owned();

        let http_timeout = self.config.http_timeout;
        let http_client_builder = || reqwest::Client::builder().timeout(http_timeout);

        // Resolve credentials provider:
        // 1. explicit provider wins
        // 2. explicit AK/SK (+ optional token) falls back to a StaticCredentialsProvider
        // 3. otherwise: DefaultCredentialsChain (env vars, RRSA, …)
        let credentials_provider = if let Some(provider) = self.credentials_provider {
            provider
        } else {
            match (self.access_key_id, self.access_key_secret) {
                (Some(ak), Some(sk)) => {
                    let provider = if let Some(token) = self.security_token {
                        StaticCredentialsProvider::with_security_token(ak, sk, token)
                    } else {
                        StaticCredentialsProvider::new(ak, sk)
                    };
                    DynCredentialsProvider::new(provider)
                },
                _ => {
                    let build_sts_client = || {
                        http_client_builder()
                            .default_headers(self.config.default_headers.clone())
                            .build()
                            .map_err(Error::from)
                    };

                    let chain = DefaultCredentialsChain::try_with_sts_client(build_sts_client)?;
                    DynCredentialsProvider::new(chain)
                },
            }
        };

        // Do not replay credential-bearing OSS requests at redirect targets.
        let http_client = http_client_builder()
            .redirect(reqwest::redirect::Policy::none())
            .build()?;

        Ok(Client {
            region,
            bucket: self.bucket,
            account_id: self.account_id,
            raw_internal_host,
            raw_internal_scheme,
            raw_public_host,
            raw_public_scheme,
            url_style: self.config.url_style,
            public_url_style: self.config.public_url_style,
            credentials_provider,
            default_headers: self.config.default_headers,
            http_client,
        })
    }
}

fn endpoint_authority(url: &Url) -> Result<String> {
    let mut host = url.host().ok_or(Error::MissingHost)?.to_string();
    if let Some(port) = url.port() {
        host.push(':');
        host.push_str(&port.to_string());
    }
    Ok(host)
}

impl Default for ClientBuilder {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use http::header::HOST;

    use super::*;
    use crate::body::NoneBody;
    use crate::response::EmptyResponseProcessor;

    #[derive(Clone, Serialize)]
    struct Empty;

    struct TestOps;

    impl Ops for TestOps {
        type Body = NoneBody;
        type Query = Empty;
        type Response = EmptyResponseProcessor;

        fn prepare(self) -> Result<Prepared<Self::Query, <Self::Body as MakeBody>::Body>> {
            Ok(Prepared {
                method: http::Method::GET,
                ..Default::default()
            })
        }
    }

    #[cfg(feature = "default-tls")]
    #[test]
    fn default_client_builds_with_default_tls() {
        Client::builder()
            .endpoint("https://oss-cn-hangzhou.aliyuncs.com")
            .region("cn-hangzhou")
            .bucket("test-bucket")
            .build()
            .unwrap();
    }

    #[test]
    fn endpoint_authority_preserves_ipv6_endpoint_port() {
        let url = Url::parse("http://[::1]:9000").unwrap();

        assert_eq!(endpoint_authority(&url).unwrap(), "[::1]:9000");
    }

    #[tokio::test]
    async fn prepare_request_preserves_custom_endpoint_port_in_host_header() {
        let client = Client::builder()
            .endpoint("http://127.0.0.1:9000")
            .region("cn-hangzhou")
            .bucket("test-bucket")
            .access_key_id("test-ak")
            .access_key_secret("test-sk")
            .url_style(UrlStyle::Path)
            .build()
            .unwrap();

        let request = client.prepare_request(TestOps, false, None).await.unwrap();

        assert_eq!(request.url().as_str(), "http://127.0.0.1:9000/test-bucket/");
        assert_eq!(request.headers().get(HOST).unwrap().to_str().unwrap(), "127.0.0.1:9000");
    }

    #[tokio::test]
    async fn delete_object_checks_status_without_following_redirects() {
        use http::StatusCode;
        use tokio::io::{AsyncBufReadExt, AsyncWriteExt};

        use crate::ops::object::base::DeleteObjectOperations as _;

        for (status, response) in [
            (StatusCode::NO_CONTENT, "HTTP/1.1 204 No Content\r\nConnection: close\r\n\r\n"),
            (
                StatusCode::FORBIDDEN,
                "HTTP/1.1 403 Forbidden\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
            ),
            (
                StatusCode::TEMPORARY_REDIRECT,
                "HTTP/1.1 307 Temporary Redirect\r\nLocation: /elsewhere\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
            ),
        ] {
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let client = Client::builder()
                .endpoint(format!("http://{}", listener.local_addr().unwrap()))
                .region("cn-hangzhou")
                .bucket("test-bucket")
                .url_style(UrlStyle::Path)
                .http_timeout(Duration::from_secs(2))
                .access_key_id("test-ak")
                .access_key_secret("test-sk")
                .build()
                .unwrap();
            let server = tokio::spawn(async move {
                let (mut stream, _) = tokio::time::timeout(Duration::from_secs(5), listener.accept())
                    .await
                    .expect("mock server accept timed out")
                    .unwrap();
                let mut request = tokio::io::BufReader::new(&mut stream);
                let mut line = Vec::new();
                loop {
                    line.clear();
                    assert_ne!(request.read_until(b'\n', &mut line).await.unwrap(), 0);
                    if line == b"\r\n" {
                        break;
                    }
                }
                stream.write_all(response.as_bytes()).await.unwrap();
            });
            let result = client.delete_object("test-key", None).await;
            tokio::time::timeout(Duration::from_secs(5), server)
                .await
                .expect("mock server task timed out")
                .unwrap();
            if status.is_success() {
                result.unwrap();
            } else {
                assert!(
                    matches!(result, Err(Error::ApiError { status_code, .. }) if status_code == status),
                    "{result:?}"
                );
            }
        }
    }

    #[tokio::test]
    async fn invalid_authorization_value_returns_a_signing_error() {
        let client = Client::builder()
            .endpoint("https://example.test")
            .region("cn-hangzhou")
            .bucket("test-bucket")
            .access_key_id("invalid\nkey")
            .access_key_secret("test-sk")
            .build()
            .unwrap();
        let result = client.prepare_request(TestOps, false, None).await;
        assert!(
            matches!(result, Err(Error::Unexpected(error)) if error.is::<http::header::InvalidHeaderValue>())
        );
    }

    #[tokio::test]
    async fn presign_excludes_client_default_headers_while_direct_request_signs_them() {
        use http::header::{HeaderName, HeaderValue};

        use crate::ops::object::base::{GetObjectOperations, GetObjectParams};

        let mut defaults = HeaderMap::new();
        defaults.insert(HeaderName::from_static("x-oss-meta-tenant"), HeaderValue::from_static("acme"));

        let plain = Client::builder()
            .endpoint("https://example.test")
            .region("cn-hangzhou")
            .bucket("test-bucket")
            .access_key_id("test-ak")
            .access_key_secret("test-sk")
            .build()
            .unwrap();
        let with_defaults = Client::builder()
            .endpoint("https://example.test")
            .region("cn-hangzhou")
            .bucket("test-bucket")
            .default_headers(defaults)
            .access_key_id("test-ak")
            .access_key_secret("test-sk")
            .build()
            .unwrap();

        // Direct request includes and signs client default_headers.
        let direct = with_defaults.prepare_request(TestOps, false, None).await.unwrap();
        assert_eq!(direct.headers().get("x-oss-meta-tenant").unwrap(), "acme");

        // Presign omits client default_headers so URL-only callers remain valid.
        let presign_req = with_defaults
            .prepare_request(TestOps, false, Some(QueryAuthOptions::builder().x_oss_expires(60).build()))
            .await
            .unwrap();
        assert!(!presign_req.headers().contains_key("x-oss-meta-tenant"));

        // Presign also rejects conflicting versionId between GetObjectParams and QueryAuthOptions.
        let conflict = plain
            .presign_get_object(
                "item",
                false,
                GetObjectParams::new().version_id("v1"),
                None,
                QueryAuthOptions::builder()
                    .x_oss_expires(60)
                    .version_id("v2")
                    .build(),
            )
            .await
            .unwrap_err();
        assert!(matches!(conflict, Error::InvalidArgument(_)));

        let deduped = plain
            .presign_get_object(
                "item",
                false,
                GetObjectParams::new().version_id("v1"),
                None,
                QueryAuthOptions::builder()
                    .x_oss_expires(60)
                    .version_id("v1")
                    .build(),
            )
            .await
            .unwrap();
        let parsed = Url::parse(&deduped).unwrap();
        let version_ids: Vec<_> = parsed
            .query_pairs()
            .filter(|(k, _)| k == "versionId")
            .map(|(_, v)| v.into_owned())
            .collect();
        assert_eq!(version_ids, vec!["v1"]);
    }
}
