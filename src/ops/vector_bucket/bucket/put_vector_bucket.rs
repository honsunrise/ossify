//! PutVectorBucket: create a new vector bucket.
//!
//! Official document: <https://help.aliyun.com/zh/oss/developer-reference/putvectorbucket>

use std::future::Future;

use http::header::HeaderName;
use http::{HeaderMap, Method};

use crate::body::NoneBody;
use crate::error::Result;
use crate::response::EmptyResponseProcessor;
use crate::{Client, OperationScope, Ops, Prepared, Request};

/// Optional creation settings for [`PutVectorBucket`].
///
/// Both values are sent as headers; the service ignores absent options.
#[derive(Debug, Clone, Default)]
pub struct PutVectorBucketOptions {
    /// Resource group that owns the new bucket
    /// (`x-oss-resource-group-id`).
    pub resource_group_id: Option<String>,
    /// Bucket tagging header (`x-oss-bucket-tagging`), encoded as the
    /// service expects.
    pub bucket_tagging: Option<String>,
}

impl PutVectorBucketOptions {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn resource_group_id(mut self, resource_group_id: impl Into<String>) -> Self {
        self.resource_group_id = Some(resource_group_id.into());
        self
    }

    pub fn bucket_tagging(mut self, bucket_tagging: impl Into<String>) -> Self {
        self.bucket_tagging = Some(bucket_tagging.into());
        self
    }
}

/// The `PutVectorBucket` operation. Creates a new vector bucket on the
/// dedicated `oss-vectors` endpoint.
pub struct PutVectorBucket {
    pub options: PutVectorBucketOptions,
}

impl Ops for PutVectorBucket {
    type Response = EmptyResponseProcessor;
    type Body = NoneBody;
    type Query = ();

    const SCOPE: OperationScope = OperationScope::VectorBucket;

    fn prepare(self) -> Result<Prepared<()>> {
        let mut headers = HeaderMap::new();
        if let Some(resource_group_id) = self.options.resource_group_id.as_deref() {
            headers.insert(HeaderName::from_static("x-oss-resource-group-id"), resource_group_id.parse()?);
        }
        if let Some(bucket_tagging) = self.options.bucket_tagging.as_deref() {
            headers.insert(HeaderName::from_static("x-oss-bucket-tagging"), bucket_tagging.parse()?);
        }
        Ok(Prepared {
            method: Method::PUT,
            headers: (!headers.is_empty()).then_some(headers),
            ..Default::default()
        })
    }
}

pub trait PutVectorBucketOps {
    /// Create a new vector bucket. The bucket name is taken from the
    /// `Client` configuration; each account is capped at 100 vector buckets
    /// per region.
    ///
    /// Official document: <https://help.aliyun.com/zh/oss/developer-reference/putvectorbucket>
    fn put_vector_bucket(&self, options: Option<PutVectorBucketOptions>) -> impl Future<Output = Result<()>>;
}

impl PutVectorBucketOps for Client {
    async fn put_vector_bucket(&self, options: Option<PutVectorBucketOptions>) -> Result<()> {
        self.request(PutVectorBucket {
            options: options.unwrap_or_default(),
        })
        .await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prepare_method_without_options() {
        let prepared = PutVectorBucket {
            options: PutVectorBucketOptions::default(),
        }
        .prepare()
        .unwrap();
        assert_eq!(prepared.method, Method::PUT);
        assert!(prepared.query.is_none());
        assert!(prepared.headers.is_none());
    }

    #[test]
    fn prepare_sends_optional_headers() {
        let prepared = PutVectorBucket {
            options: PutVectorBucketOptions::new()
                .resource_group_id("rg-xyz")
                .bucket_tagging("tag1=value1"),
        }
        .prepare()
        .unwrap();
        let headers = prepared.headers.unwrap();
        assert_eq!(headers.get("x-oss-resource-group-id").unwrap(), "rg-xyz");
        assert_eq!(headers.get("x-oss-bucket-tagging").unwrap(), "tag1=value1");
    }
}
