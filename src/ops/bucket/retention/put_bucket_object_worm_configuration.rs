//! PutBucketObjectWormConfiguration: enable object-level WORM on a bucket and
//! optionally configure default retention.
//!
//! `PUT /?objectWorm` with an `<ObjectWormConfiguration>` XML body.
//!
//! This is distinct from `InitiateBucketWorm` (`?worm`), which creates the
//! legacy bucket-wide retention policy. The two features are mutually
//! exclusive, and enabling object-level WORM is irreversible.
//!
//! Official document: <https://www.alibabacloud.com/help/en/oss/developer-reference/putbucketobjectwormconfiguration>

use std::future::Future;

use http::Method;
use serde::Serialize;

use super::ObjectWormConfiguration;
use crate::body::ChecksummedXmlBody;
use crate::error::{Error, Result};
use crate::response::EmptyResponseProcessor;
use crate::ser::OnlyKeyField;
use crate::{Client, Ops, Prepared, Request};

/// PutBucketObjectWormConfiguration query parameters (`?objectWorm`).
#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PutBucketObjectWormConfigurationParams {
    pub(crate) object_worm: OnlyKeyField,
}

impl PutBucketObjectWormConfigurationParams {
    pub fn new() -> Self {
        Self::default()
    }
}

/// PutBucketObjectWormConfiguration operation.
pub struct PutBucketObjectWormConfiguration {
    pub config: ObjectWormConfiguration,
}

fn validate(config: &ObjectWormConfiguration) -> Result<()> {
    if let Some(default_retention) = config
        .rule
        .as_ref()
        .and_then(|rule| rule.default_retention.as_ref())
    {
        default_retention
            .validate()
            .map_err(|message| Error::InvalidArgument(message.to_string()))?;
    }
    Ok(())
}

impl Ops for PutBucketObjectWormConfiguration {
    type Response = EmptyResponseProcessor;
    type Body = ChecksummedXmlBody<ObjectWormConfiguration>;
    type Query = PutBucketObjectWormConfigurationParams;

    fn prepare(self) -> Result<Prepared<PutBucketObjectWormConfigurationParams, ObjectWormConfiguration>> {
        validate(&self.config)?;

        Ok(Prepared {
            method: Method::PUT,
            query: Some(PutBucketObjectWormConfigurationParams::default()),
            body: Some(self.config),
            ..Default::default()
        })
    }
}

/// Trait for PutBucketObjectWormConfiguration operations.
pub trait PutBucketObjectWormConfigurationOps {
    /// Enable object-level WORM on the bucket and optionally set a default
    /// retention rule. The bucket must have versioning enabled, and this
    /// operation cannot be undone.
    ///
    /// The request body is sent with its `Content-MD5` computed automatically.
    /// The service returns `InvalidBucketState` if versioning is off and
    /// `BucketWormAlreadyEnabled` if the legacy bucket-wide retention policy is
    /// active; both surface as [`Error::ApiError`](crate::Error::ApiError).
    ///
    /// Official document: <https://www.alibabacloud.com/help/en/oss/developer-reference/putbucketobjectwormconfiguration>
    fn put_bucket_object_worm_configuration(
        &self,
        config: ObjectWormConfiguration,
    ) -> impl Future<Output = Result<()>>;
}

impl PutBucketObjectWormConfigurationOps for Client {
    async fn put_bucket_object_worm_configuration(&self, config: ObjectWormConfiguration) -> Result<()> {
        self.request(PutBucketObjectWormConfiguration { config }).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::body::{ChecksummedXmlBody, MakeBody};
    use crate::ops::bucket::retention::{DefaultRetention, ObjectRetentionMode};

    fn config_days() -> ObjectWormConfiguration {
        ObjectWormConfiguration::with_default_retention(DefaultRetention::days(
            ObjectRetentionMode::Compliance,
            1,
        ))
    }

    #[test]
    fn params_serialize_subresource() {
        assert_eq!(
            crate::ser::to_string(&PutBucketObjectWormConfigurationParams::default()).unwrap(),
            "objectWorm"
        );
    }

    #[test]
    fn body_serializes_expected_xml() {
        let xml = quick_xml::se::to_string(&config_days()).unwrap();
        assert_eq!(
            xml,
            "<ObjectWormConfiguration>\
             <ObjectWormEnabled>Enabled</ObjectWormEnabled>\
             <Rule><DefaultRetention><Mode>COMPLIANCE</Mode><Days>1</Days></DefaultRetention></Rule>\
             </ObjectWormConfiguration>"
        );
    }

    #[test]
    fn body_sets_content_md5_from_single_serialization() {
        let mut request = reqwest::Request::new(Method::PUT, "https://example.test/".parse().unwrap());
        ChecksummedXmlBody::<ObjectWormConfiguration>::make_body(config_days(), &mut request).unwrap();

        assert_eq!(request.headers().get("content-md5").unwrap(), "u7E+zw4b/llmanzQKhAfxg==");
        assert_eq!(
            request.body().unwrap().as_bytes().unwrap(),
            b"<ObjectWormConfiguration><ObjectWormEnabled>Enabled</ObjectWormEnabled><Rule><DefaultRetention><Mode>COMPLIANCE</Mode><Days>1</Days></DefaultRetention></Rule></ObjectWormConfiguration>"
        );
    }

    #[test]
    fn prepare_sets_body_without_manual_headers() {
        let prepared = PutBucketObjectWormConfiguration {
            config: config_days(),
        }
        .prepare()
        .unwrap();
        assert_eq!(prepared.method, Method::PUT);
        assert!(prepared.key.is_none());
        assert!(prepared.body.is_some());
        assert!(prepared.headers.is_none());
    }

    #[test]
    fn prepare_accepts_enabled_without_default_retention() {
        let prepared = PutBucketObjectWormConfiguration {
            config: ObjectWormConfiguration::enabled(),
        }
        .prepare()
        .unwrap();
        assert!(prepared.body.is_some());
    }

    #[test]
    fn prepare_rejects_both_days_and_years() {
        let config = ObjectWormConfiguration::with_default_retention(DefaultRetention {
            mode: ObjectRetentionMode::Compliance,
            days: Some(1),
            years: Some(1),
        });
        let err = PutBucketObjectWormConfiguration { config }.prepare().unwrap_err();
        assert!(matches!(err, Error::InvalidArgument(_)));
    }

    #[test]
    fn prepare_rejects_missing_days_and_years() {
        let config = ObjectWormConfiguration::with_default_retention(DefaultRetention {
            mode: ObjectRetentionMode::Compliance,
            days: None,
            years: None,
        });
        let err = PutBucketObjectWormConfiguration { config }.prepare().unwrap_err();
        assert!(matches!(err, Error::InvalidArgument(_)));
    }

    #[test]
    fn prepare_enforces_days_and_years_bounds() {
        for config in [
            ObjectWormConfiguration::with_default_retention(DefaultRetention::days(
                ObjectRetentionMode::Compliance,
                1,
            )),
            ObjectWormConfiguration::with_default_retention(DefaultRetention::days(
                ObjectRetentionMode::Compliance,
                36_500,
            )),
            ObjectWormConfiguration::with_default_retention(DefaultRetention::years(
                ObjectRetentionMode::Governance,
                1,
            )),
            ObjectWormConfiguration::with_default_retention(DefaultRetention::years(
                ObjectRetentionMode::Governance,
                100,
            )),
        ] {
            assert!(PutBucketObjectWormConfiguration { config }.prepare().is_ok());
        }

        for config in [
            ObjectWormConfiguration::with_default_retention(DefaultRetention::days(
                ObjectRetentionMode::Compliance,
                0,
            )),
            ObjectWormConfiguration::with_default_retention(DefaultRetention::days(
                ObjectRetentionMode::Compliance,
                36_501,
            )),
            ObjectWormConfiguration::with_default_retention(DefaultRetention::years(
                ObjectRetentionMode::Governance,
                0,
            )),
            ObjectWormConfiguration::with_default_retention(DefaultRetention::years(
                ObjectRetentionMode::Governance,
                101,
            )),
        ] {
            let err = PutBucketObjectWormConfiguration { config }.prepare().unwrap_err();
            assert!(matches!(err, Error::InvalidArgument(_)));
        }
    }
}
