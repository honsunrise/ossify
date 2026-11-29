//! UpdateBucketMetadataInventoryTableConfiguration: enable or disable the
//! live-inventory table of a bucket with metadata management enabled.
//!
//! `PUT /?metadataInventoryTable` with an `<InventoryTableConfiguration>` XML
//! body, sent with `Content-MD5`.
//!
//! Official document:
//! <https://help.aliyun.com/zh/oss/developer-reference/updatebucketmetadatainventorytableconfiguration>

use std::future::Future;

use http::Method;

use super::{InventoryTableConfiguration, MetadataConfigurationOptions, MetadataInventoryTableParams};
use crate::body::ChecksummedXmlBody;
use crate::error::{Error, Result};
use crate::response::EmptyResponseProcessor;
use crate::{Client, Ops, Prepared, Request};

/// The `UpdateBucketMetadataInventoryTableConfiguration` operation.
pub struct UpdateBucketMetadataInventoryTableConfiguration {
    pub config: InventoryTableConfiguration,
    pub options: MetadataConfigurationOptions,
}

impl Ops for UpdateBucketMetadataInventoryTableConfiguration {
    type Response = EmptyResponseProcessor;
    type Body = ChecksummedXmlBody<InventoryTableConfiguration>;
    type Query = MetadataInventoryTableParams;

    fn prepare(self) -> Result<Prepared<MetadataInventoryTableParams, InventoryTableConfiguration>> {
        self.config
            .validate()
            .map_err(|message| Error::InvalidArgument(message.to_string()))?;
        Ok(Prepared {
            method: Method::PUT,
            query: Some(MetadataInventoryTableParams::default()),
            headers: Some(self.options.into_headers()?),
            body: Some(self.config),
            ..Default::default()
        })
    }
}

/// Trait for `UpdateBucketMetadataInventoryTableConfiguration`.
pub trait UpdateBucketMetadataInventoryTableConfigurationOps {
    /// Enable or disable the live-inventory table.
    ///
    /// The create call must already have enabled metadata management.
    /// `EncryptionConfiguration` is valid only while enabling; the service
    /// rejects it with `400` when the state is `DISABLED`.
    ///
    /// The operation is idempotent when disabling an already-disabled table.
    ///
    /// Official document:
    /// <https://help.aliyun.com/zh/oss/developer-reference/updatebucketmetadatainventorytableconfiguration>
    fn update_bucket_metadata_inventory_table_configuration(
        &self,
        config: InventoryTableConfiguration,
        options: Option<MetadataConfigurationOptions>,
    ) -> impl Future<Output = Result<()>>;
}

impl UpdateBucketMetadataInventoryTableConfigurationOps for Client {
    async fn update_bucket_metadata_inventory_table_configuration(
        &self,
        config: InventoryTableConfiguration,
        options: Option<MetadataConfigurationOptions>,
    ) -> Result<()> {
        self.request(UpdateBucketMetadataInventoryTableConfiguration {
            config,
            options: options.unwrap_or_default(),
        })
        .await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::body::MakeBody;
    use crate::ops::bucket::metadata::{MetadataConfigurationState, MetadataTableEncryptionConfiguration};

    #[test]
    fn prepare_serializes_documented_body() {
        let prepared = UpdateBucketMetadataInventoryTableConfiguration {
            config: InventoryTableConfiguration::enabled(),
            options: MetadataConfigurationOptions::default(),
        }
        .prepare()
        .unwrap();

        assert_eq!(prepared.method, Method::PUT);
        assert_eq!(
            crate::ser::to_string(prepared.query.as_ref().unwrap()).unwrap(),
            "metadataInventoryTable"
        );
        assert_eq!(
            quick_xml::se::to_string(prepared.body.as_ref().unwrap()).unwrap(),
            "<InventoryTableConfiguration><ConfigurationState>ENABLED</ConfigurationState></InventoryTableConfiguration>"
        );
    }

    #[test]
    fn checksummed_body_has_content_md5() {
        let mut request = reqwest::Request::new(Method::PUT, "https://example.test/".parse().unwrap());
        ChecksummedXmlBody::<InventoryTableConfiguration>::make_body(
            InventoryTableConfiguration {
                configuration_state: MetadataConfigurationState::Enabled,
                encryption_configuration: Some(MetadataTableEncryptionConfiguration::new("AES256")),
            },
            &mut request,
        )
        .unwrap();
        assert!(request.headers().get("content-md5").is_some());
        assert_eq!(
            request.body().unwrap().as_bytes().unwrap(),
            b"<InventoryTableConfiguration><ConfigurationState>ENABLED</ConfigurationState><EncryptionConfiguration><SseAlgorithm>AES256</SseAlgorithm></EncryptionConfiguration></InventoryTableConfiguration>"
        );
    }

    #[test]
    fn prepare_rejects_encryption_when_disabled() {
        let error = UpdateBucketMetadataInventoryTableConfiguration {
            config: InventoryTableConfiguration::disabled()
                .encryption_configuration(MetadataTableEncryptionConfiguration::new("AES256")),
            options: MetadataConfigurationOptions::default(),
        }
        .prepare()
        .unwrap_err();
        assert!(matches!(error, Error::InvalidArgument(_)));
    }
}
