//! GetBucketMetadataConfiguration: query a bucket's metadata-management
//! configuration.
//!
//! `GET /?metadataConfiguration`.
//!
//! Official document:
//! <https://help.aliyun.com/zh/oss/developer-reference/getbucketmetadataconfiguration>

use std::future::Future;

use http::Method;

use super::{
    GetBucketMetadataConfigurationResult,
    MetadataConfigurationOptions,
    MetadataConfigurationParams,
};
use crate::body::NoneBody;
use crate::error::Result;
use crate::response::BodyResponseProcessor;
use crate::{Client, Ops, Prepared, Request};

/// The `GetBucketMetadataConfiguration` operation.
pub struct GetBucketMetadataConfiguration {
    pub options: MetadataConfigurationOptions,
}

impl Ops for GetBucketMetadataConfiguration {
    type Response = BodyResponseProcessor<GetBucketMetadataConfigurationResult>;
    type Body = NoneBody;
    type Query = MetadataConfigurationParams;

    fn prepare(self) -> Result<Prepared<MetadataConfigurationParams>> {
        Ok(Prepared {
            method: Method::GET,
            query: Some(MetadataConfigurationParams::default()),
            headers: Some(self.options.into_bodyless_headers()?),
            ..Default::default()
        })
    }
}

/// Trait for `GetBucketMetadataConfiguration`.
pub trait GetBucketMetadataConfigurationOps {
    /// Query the bucket's metadata-management configuration.
    ///
    /// Returns a `404` API error when metadata management is not enabled on
    /// the bucket.
    ///
    /// Official document:
    /// <https://help.aliyun.com/zh/oss/developer-reference/getbucketmetadataconfiguration>
    fn get_bucket_metadata_configuration(
        &self,
        options: Option<MetadataConfigurationOptions>,
    ) -> impl Future<Output = Result<GetBucketMetadataConfigurationResult>>;
}

impl GetBucketMetadataConfigurationOps for Client {
    async fn get_bucket_metadata_configuration(
        &self,
        options: Option<MetadataConfigurationOptions>,
    ) -> Result<GetBucketMetadataConfigurationResult> {
        self.request(GetBucketMetadataConfiguration {
            options: options.unwrap_or_default(),
        })
        .await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prepare_sends_empty_body_checksum_and_owner() {
        let prepared = GetBucketMetadataConfiguration {
            options: MetadataConfigurationOptions::default().expected_bucket_owner("1234567890123456"),
        }
        .prepare()
        .unwrap();

        assert_eq!(prepared.method, Method::GET);
        assert!(prepared.key.is_none());
        assert!(prepared.body.is_none());
        let headers = prepared.headers.as_ref().unwrap();
        assert_eq!(headers.get("content-md5").unwrap(), "1B2M2Y8AsgTpgAmY7PhCfg==");
        assert_eq!(headers.get("content-type").unwrap(), "application/xml");
        assert_eq!(headers.get("x-oss-expected-bucket-owner").unwrap(), "1234567890123456");
    }

    #[test]
    fn parses_result_with_error_details() {
        let xml = r#"<GetBucketMetadataConfigurationResult>
  <MetadataConfigurationResult>
    <JournalTableConfigurationResult>
      <TableStatus>FAILED</TableStatus>
      <TableName>journal</TableName>
      <Error><ErrorCode>InternalError</ErrorCode><ErrorMessage>failed</ErrorMessage></Error>
    </JournalTableConfigurationResult>
  </MetadataConfigurationResult>
</GetBucketMetadataConfigurationResult>"#;
        let parsed: GetBucketMetadataConfigurationResult = quick_xml::de::from_str(xml).unwrap();
        let journal = parsed
            .metadata_configuration_result
            .journal_table_configuration_result
            .unwrap();
        assert_eq!(journal.table_status.as_deref(), Some("FAILED"));
        assert_eq!(journal.error.unwrap().error_code.as_deref(), Some("InternalError"));
    }
}
