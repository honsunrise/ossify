//! DeleteBucketMetadataConfiguration: disable metadata management for a
//! bucket.
//!
//! `DELETE /?metadataConfiguration`.
//!
//! Deleting the configuration stops collection but does not delete the
//! existing journal/inventory tables or their namespace.
//!
//! Official document:
//! <https://help.aliyun.com/zh/oss/developer-reference/deletebucketmetadataconfiguration>

use std::future::Future;

use http::Method;

use super::{MetadataConfigurationOptions, MetadataConfigurationParams};
use crate::body::NoneBody;
use crate::error::Result;
use crate::response::EmptyResponseProcessor;
use crate::{Client, Ops, Prepared, Request};

/// The `DeleteBucketMetadataConfiguration` operation.
pub struct DeleteBucketMetadataConfiguration {
    pub options: MetadataConfigurationOptions,
}

impl Ops for DeleteBucketMetadataConfiguration {
    type Response = EmptyResponseProcessor;
    type Body = NoneBody;
    type Query = MetadataConfigurationParams;

    fn prepare(self) -> Result<Prepared<MetadataConfigurationParams>> {
        Ok(Prepared {
            method: Method::DELETE,
            query: Some(MetadataConfigurationParams::default()),
            headers: Some(self.options.into_bodyless_headers()?),
            ..Default::default()
        })
    }
}

/// Trait for `DeleteBucketMetadataConfiguration`.
pub trait DeleteBucketMetadataConfigurationOps {
    /// Delete the bucket's metadata-management configuration.
    ///
    /// The operation is not idempotent: a `404` API error is returned when no
    /// configuration exists. Any table state (`CREATING`, `ACTIVE`, or
    /// `FAILED`) can be deleted.
    ///
    /// Official document:
    /// <https://help.aliyun.com/zh/oss/developer-reference/deletebucketmetadataconfiguration>
    fn delete_bucket_metadata_configuration(
        &self,
        options: Option<MetadataConfigurationOptions>,
    ) -> impl Future<Output = Result<()>>;
}

impl DeleteBucketMetadataConfigurationOps for Client {
    async fn delete_bucket_metadata_configuration(
        &self,
        options: Option<MetadataConfigurationOptions>,
    ) -> Result<()> {
        self.request(DeleteBucketMetadataConfiguration {
            options: options.unwrap_or_default(),
        })
        .await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prepare_sends_delete_with_empty_body_checksum() {
        let prepared = DeleteBucketMetadataConfiguration {
            options: MetadataConfigurationOptions::default(),
        }
        .prepare()
        .unwrap();

        assert_eq!(prepared.method, Method::DELETE);
        assert!(prepared.body.is_none());
        assert_eq!(
            prepared.headers.as_ref().unwrap().get("content-md5").unwrap(),
            "1B2M2Y8AsgTpgAmY7PhCfg=="
        );
    }
}
