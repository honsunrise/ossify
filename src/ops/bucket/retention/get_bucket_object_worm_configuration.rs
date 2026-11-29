//! GetBucketObjectWormConfiguration: query a bucket's object-level WORM
//! configuration.
//!
//! `GET /?objectWorm`.
//!
//! This is distinct from `GetBucketWorm` (`?worm`), which queries the legacy
//! bucket-wide retention policy. The two features are mutually exclusive.
//!
//! Official document: <https://www.alibabacloud.com/help/en/oss/developer-reference/getbucketobjectwormconfiguration>

use std::future::Future;

use http::Method;
use serde::Serialize;

use super::ObjectWormConfiguration;
use crate::body::NoneBody;
use crate::error::Result;
use crate::response::BodyResponseProcessor;
use crate::ser::OnlyKeyField;
use crate::{Client, Ops, Prepared, Request};

/// GetBucketObjectWormConfiguration query parameters (`?objectWorm`).
#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GetBucketObjectWormConfigurationParams {
    pub(crate) object_worm: OnlyKeyField,
}

impl GetBucketObjectWormConfigurationParams {
    pub fn new() -> Self {
        Self::default()
    }
}

/// GetBucketObjectWormConfiguration operation.
pub struct GetBucketObjectWormConfiguration;

impl Ops for GetBucketObjectWormConfiguration {
    type Response = BodyResponseProcessor<ObjectWormConfiguration>;
    type Body = NoneBody;
    type Query = GetBucketObjectWormConfigurationParams;

    fn prepare(self) -> Result<Prepared<GetBucketObjectWormConfigurationParams>> {
        Ok(Prepared {
            method: Method::GET,
            query: Some(GetBucketObjectWormConfigurationParams::default()),
            ..Default::default()
        })
    }
}

/// Trait for GetBucketObjectWormConfiguration operations.
pub trait GetBucketObjectWormConfigurationOps {
    /// Query the bucket's object-level WORM configuration.
    ///
    /// Returns a `404` API error if object-level WORM is not enabled on the
    /// bucket.
    ///
    /// Official document: <https://www.alibabacloud.com/help/en/oss/developer-reference/getbucketobjectwormconfiguration>
    fn get_bucket_object_worm_configuration(&self) -> impl Future<Output = Result<ObjectWormConfiguration>>;
}

impl GetBucketObjectWormConfigurationOps for Client {
    async fn get_bucket_object_worm_configuration(&self) -> Result<ObjectWormConfiguration> {
        self.request(GetBucketObjectWormConfiguration).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ops::bucket::retention::{DefaultRetention, ObjectRetentionMode};

    #[test]
    fn params_serialize_subresource() {
        assert_eq!(
            crate::ser::to_string(&GetBucketObjectWormConfigurationParams::default()).unwrap(),
            "objectWorm"
        );
    }

    #[test]
    fn prepared_uses_get_without_body_or_key() {
        let prepared = GetBucketObjectWormConfiguration.prepare().unwrap();
        assert_eq!(prepared.method, Method::GET);
        assert!(prepared.key.is_none());
        assert!(prepared.body.is_none());
    }

    #[test]
    fn parse_configuration_with_days() {
        let xml = r#"<?xml version="1.0" encoding="UTF-8"?>
<ObjectWormConfiguration>
  <ObjectWormEnabled>Enabled</ObjectWormEnabled>
  <Rule>
    <DefaultRetention>
      <Mode>COMPLIANCE</Mode>
      <Days>1</Days>
    </DefaultRetention>
  </Rule>
</ObjectWormConfiguration>"#;
        let parsed: ObjectWormConfiguration = quick_xml::de::from_str(xml).unwrap();
        let default_retention = parsed.rule.unwrap().default_retention.unwrap();
        assert_eq!(default_retention.mode, ObjectRetentionMode::Compliance);
        assert_eq!(default_retention.days, Some(1));
        assert!(default_retention.years.is_none());
        assert_eq!(
            quick_xml::se::to_string(&default_retention).unwrap(),
            "<DefaultRetention><Mode>COMPLIANCE</Mode><Days>1</Days></DefaultRetention>"
        );
        assert_eq!(DefaultRetention::days(ObjectRetentionMode::Compliance, 1).days, Some(1));
    }

    #[test]
    fn parse_configuration_without_rule() {
        let xml = "<ObjectWormConfiguration>\
                   <ObjectWormEnabled>Enabled</ObjectWormEnabled>\
                   </ObjectWormConfiguration>";
        let parsed: ObjectWormConfiguration = quick_xml::de::from_str(xml).unwrap();
        assert_eq!(parsed, ObjectWormConfiguration::enabled());
    }
}
