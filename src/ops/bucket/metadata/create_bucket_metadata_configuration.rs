//! CreateBucketMetadataConfiguration: enable metadata management for a
//! bucket.
//!
//! `POST /?metadataConfiguration` with a `<MetadataConfiguration>` XML body.
//! The body is sent with `Content-MD5`.
//!
//! Official document:
//! <https://help.aliyun.com/zh/oss/developer-reference/createbucketmetadataconfiguration>

use std::future::Future;

use http::Method;

use super::{MetadataConfiguration, MetadataConfigurationOptions, MetadataConfigurationParams};
use crate::body::ChecksummedXmlBody;
use crate::error::{Error, Result};
use crate::response::EmptyResponseProcessor;
use crate::{Client, Ops, Prepared, Request};

/// The `CreateBucketMetadataConfiguration` operation.
pub struct CreateBucketMetadataConfiguration {
    pub config: MetadataConfiguration,
    pub options: MetadataConfigurationOptions,
}

impl Ops for CreateBucketMetadataConfiguration {
    type Response = EmptyResponseProcessor;
    type Body = ChecksummedXmlBody<MetadataConfiguration>;
    type Query = MetadataConfigurationParams;

    fn prepare(self) -> Result<Prepared<MetadataConfigurationParams, MetadataConfiguration>> {
        self.config
            .validate()
            .map_err(|message| Error::InvalidArgument(message.to_string()))?;
        Ok(Prepared {
            method: Method::POST,
            query: Some(MetadataConfigurationParams::default()),
            headers: Some(self.options.into_headers()?),
            body: Some(self.config),
            ..Default::default()
        })
    }
}

/// Trait for `CreateBucketMetadataConfiguration`.
pub trait CreateBucketMetadataConfigurationOps {
    /// Enable metadata management on the bucket and create its managed
    /// journal table.
    ///
    /// `JournalTableConfiguration.RecordExpiration` is required.
    /// `InventoryTableConfiguration` is optional and enables the
    /// live-inventory table at the same time.
    ///
    /// The service returns `409 MetadataConfigurationAlreadyExists` when the
    /// feature is already enabled and `404 NoSuchBucket` for an unknown
    /// bucket; both surface as [`Error::ApiError`](crate::Error::ApiError).
    ///
    /// Official document:
    /// <https://help.aliyun.com/zh/oss/developer-reference/createbucketmetadataconfiguration>
    fn create_bucket_metadata_configuration(
        &self,
        config: MetadataConfiguration,
        options: Option<MetadataConfigurationOptions>,
    ) -> impl Future<Output = Result<()>>;
}

impl CreateBucketMetadataConfigurationOps for Client {
    async fn create_bucket_metadata_configuration(
        &self,
        config: MetadataConfiguration,
        options: Option<MetadataConfigurationOptions>,
    ) -> Result<()> {
        self.request(CreateBucketMetadataConfiguration {
            config,
            options: options.unwrap_or_default(),
        })
        .await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::body::{ChecksummedXmlBody, MakeBody};
    use crate::ops::bucket::metadata::{
        InventoryTableConfiguration,
        JournalTableConfiguration,
        MetadataTableRecordExpiration,
    };

    fn config() -> MetadataConfiguration {
        MetadataConfiguration::new(JournalTableConfiguration::new(MetadataTableRecordExpiration::enabled(7)))
            .inventory_table_configuration(InventoryTableConfiguration::enabled())
    }

    #[test]
    fn params_serialize_subresource() {
        assert_eq!(
            crate::ser::to_string(&MetadataConfigurationParams::default()).unwrap(),
            "metadataConfiguration"
        );
    }

    #[test]
    fn prepare_sets_post_body_and_owner_header() {
        let prepared = CreateBucketMetadataConfiguration {
            config: config(),
            options: MetadataConfigurationOptions::default().expected_bucket_owner("1234567890123456"),
        }
        .prepare()
        .unwrap();

        assert_eq!(prepared.method, Method::POST);
        assert!(prepared.key.is_none());
        assert!(prepared.body.is_some());
        assert_eq!(
            prepared
                .headers
                .as_ref()
                .unwrap()
                .get("x-oss-expected-bucket-owner")
                .unwrap(),
            "1234567890123456"
        );
    }

    #[test]
    fn checksummed_body_matches_documented_xml() {
        let mut request = reqwest::Request::new(Method::POST, "https://example.test/".parse().unwrap());
        ChecksummedXmlBody::<MetadataConfiguration>::make_body(config(), &mut request).unwrap();

        assert_eq!(request.headers().get("content-md5").unwrap(), "j43gvrkbjye5H7CEeZcisw==");
        assert_eq!(request.headers().get("content-type").unwrap(), "application/xml");
        assert_eq!(
            request.body().unwrap().as_bytes().unwrap(),
            b"<MetadataConfiguration><JournalTableConfiguration><RecordExpiration><Expiration>ENABLED</Expiration><Days>7</Days></RecordExpiration></JournalTableConfiguration><InventoryTableConfiguration><ConfigurationState>ENABLED</ConfigurationState></InventoryTableConfiguration></MetadataConfiguration>"
        );
    }

    #[test]
    fn prepare_rejects_missing_days() {
        let invalid =
            MetadataConfiguration::new(JournalTableConfiguration::new(MetadataTableRecordExpiration {
                expiration: crate::ops::bucket::metadata::MetadataConfigurationState::Enabled,
                days: None,
            }));
        let error = CreateBucketMetadataConfiguration {
            config: invalid,
            options: MetadataConfigurationOptions::default(),
        }
        .prepare()
        .unwrap_err();
        assert!(matches!(error, Error::InvalidArgument(_)));
    }
}
