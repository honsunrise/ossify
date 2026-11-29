//! UpdateBucketMetadataJournalTableConfiguration: update the record-expiration
//! policy of a bucket's managed journal table.
//!
//! `PUT /?metadataJournalTable` with a `<JournalTableConfiguration>` XML body,
//! sent with `Content-MD5`.
//!
//! Official document:
//! <https://help.aliyun.com/zh/oss/developer-reference/updatebucketmetadatajournaltableconfiguration>

use std::future::Future;

use http::Method;

use super::{JournalTableConfiguration, MetadataConfigurationOptions, MetadataJournalTableParams};
use crate::body::ChecksummedXmlBody;
use crate::error::{Error, Result};
use crate::response::EmptyResponseProcessor;
use crate::{Client, Ops, Prepared, Request};

/// The `UpdateBucketMetadataJournalTableConfiguration` operation.
pub struct UpdateBucketMetadataJournalTableConfiguration {
    pub config: JournalTableConfiguration,
    pub options: MetadataConfigurationOptions,
}

impl Ops for UpdateBucketMetadataJournalTableConfiguration {
    type Response = EmptyResponseProcessor;
    type Body = ChecksummedXmlBody<JournalTableConfiguration>;
    type Query = MetadataJournalTableParams;

    fn prepare(self) -> Result<Prepared<MetadataJournalTableParams, JournalTableConfiguration>> {
        self.config
            .validate()
            .map_err(|message| Error::InvalidArgument(message.to_string()))?;
        Ok(Prepared {
            method: Method::PUT,
            query: Some(MetadataJournalTableParams::default()),
            headers: Some(self.options.into_headers()?),
            body: Some(self.config),
            ..Default::default()
        })
    }
}

/// Trait for `UpdateBucketMetadataJournalTableConfiguration`.
pub trait UpdateBucketMetadataJournalTableConfigurationOps {
    /// Update the journal table's record-expiration policy.
    ///
    /// The journal table must be `ACTIVE`. Disabling an already-disabled
    /// expiration policy is idempotent.
    ///
    /// Official document:
    /// <https://help.aliyun.com/zh/oss/developer-reference/updatebucketmetadatajournaltableconfiguration>
    fn update_bucket_metadata_journal_table_configuration(
        &self,
        config: JournalTableConfiguration,
        options: Option<MetadataConfigurationOptions>,
    ) -> impl Future<Output = Result<()>>;
}

impl UpdateBucketMetadataJournalTableConfigurationOps for Client {
    async fn update_bucket_metadata_journal_table_configuration(
        &self,
        config: JournalTableConfiguration,
        options: Option<MetadataConfigurationOptions>,
    ) -> Result<()> {
        self.request(UpdateBucketMetadataJournalTableConfiguration {
            config,
            options: options.unwrap_or_default(),
        })
        .await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ops::bucket::metadata::{MetadataConfigurationState, MetadataTableRecordExpiration};

    #[test]
    fn prepare_serializes_record_expiration() {
        let prepared = UpdateBucketMetadataJournalTableConfiguration {
            config: JournalTableConfiguration::new(MetadataTableRecordExpiration::enabled(30)),
            options: MetadataConfigurationOptions::default(),
        }
        .prepare()
        .unwrap();

        assert_eq!(prepared.method, Method::PUT);
        assert_eq!(
            crate::ser::to_string(prepared.query.as_ref().unwrap()).unwrap(),
            "metadataJournalTable"
        );
        assert_eq!(
            quick_xml::se::to_string(prepared.body.as_ref().unwrap()).unwrap(),
            "<JournalTableConfiguration><RecordExpiration><Expiration>ENABLED</Expiration><Days>30</Days></RecordExpiration></JournalTableConfiguration>"
        );
    }

    #[test]
    fn prepare_accepts_disabled_expiration() {
        let prepared = UpdateBucketMetadataJournalTableConfiguration {
            config: JournalTableConfiguration::new(MetadataTableRecordExpiration {
                expiration: MetadataConfigurationState::Disabled,
                days: None,
            }),
            options: MetadataConfigurationOptions::default(),
        }
        .prepare()
        .unwrap();
        assert_eq!(
            quick_xml::se::to_string(prepared.body.as_ref().unwrap()).unwrap(),
            "<JournalTableConfiguration><RecordExpiration><Expiration>DISABLED</Expiration></RecordExpiration></JournalTableConfiguration>"
        );
    }
}
