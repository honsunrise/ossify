//! Shared types for the resource-pool Priority QoS APIs.
//!
//! Two families share the same `<PriorityQosConfiguration>` XML document:
//!
//! - Resource-pool priority QoS: each priority level is assigned to buckets
//!   and bucket groups (`PUT|GET|DELETE /?priorityQos&resourcePool=...`).
//! - Requester priority QoS: each priority level is assigned to requester
//!   UIDs (`PUT|GET|DELETE /?requesterPriorityQos&resourcePool=...`).
//!
//! The `Subjects` container is therefore modelled once, with one list per
//! subject kind. The service only accepts `Bucket`/`BucketGroup` children for
//! the first family and `Requester` children for the second.
//!
//! # Documented example inconsistency
//!
//! The per-priority-level examples on the official Put/Get pages spell the
//! download field `<ToTalDownloadBandwidth>`, while the request-element
//! tables (and every other OSS QoS document) spell it
//! `<TotalDownloadBandwidth>`. This module follows the element tables and the
//! shared QoS model; the examples' spelling appears to be a copy/paste typo.
//!
//! Official documents:
//! - <https://www.alibabacloud.com/help/en/oss/developer-reference/putresourcepoolpriorityqosconfiguration>
//! - <https://www.alibabacloud.com/help/en/oss/developer-reference/putresourcepoolrequesterpriorityqosconfiguration>

use serde::{Deserialize, Serialize};
use serde_with::skip_serializing_none;

use crate::ops::common::QoSConfiguration;
use crate::ser::OnlyKeyField;

/// Query parameters shared by the three resource-pool priority QoS
/// operations (`?priorityQos&resourcePool=...`).
#[derive(Debug, Clone, Serialize)]
pub struct PriorityQosParams {
    #[serde(rename = "priorityQos")]
    priority_qos: OnlyKeyField,
    #[serde(rename = "resourcePool")]
    pub resource_pool: String,
}

impl PriorityQosParams {
    pub fn new(resource_pool: impl Into<String>) -> Self {
        Self {
            priority_qos: OnlyKeyField,
            resource_pool: resource_pool.into(),
        }
    }

    pub(crate) fn validate(&self) -> crate::Result<()> {
        if self.resource_pool.is_empty() {
            return Err(crate::Error::InvalidArgument(
                "resource_pool must not be empty".into(),
            ));
        }
        Ok(())
    }
}

/// Query parameters shared by the three requester priority QoS operations
/// (`?requesterPriorityQos&resourcePool=...`).
#[derive(Debug, Clone, Serialize)]
pub struct RequesterPriorityQosParams {
    #[serde(rename = "requesterPriorityQos")]
    requester_priority_qos: OnlyKeyField,
    #[serde(rename = "resourcePool")]
    pub resource_pool: String,
}

impl RequesterPriorityQosParams {
    pub fn new(resource_pool: impl Into<String>) -> Self {
        Self {
            requester_priority_qos: OnlyKeyField,
            resource_pool: resource_pool.into(),
        }
    }

    pub(crate) fn validate(&self) -> crate::Result<()> {
        if self.resource_pool.is_empty() {
            return Err(crate::Error::InvalidArgument(
                "resource_pool must not be empty".into(),
            ));
        }
        Ok(())
    }
}

/// Root `<PriorityQosConfiguration>` document used by both Put operations and
/// returned by both Get operations.
///
/// `PriorityCount` must be between 3 and 10 and priority levels start at 1
/// (a larger number means a higher priority). When
/// `default_guaranteed_qos_configuration` is absent, every priority level
/// must carry its own `guaranteed_qos_configuration`.
#[skip_serializing_none]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename = "PriorityQosConfiguration", rename_all = "PascalCase")]
pub struct PriorityQosConfiguration {
    /// Number of priority levels. The service accepts 3 through 10.
    pub priority_count: i32,
    /// Priority applied to subjects that match no specific priority level.
    pub default_priority_level: i32,
    /// Default minimum bandwidth commitment inherited by priority levels that
    /// do not carry their own commitment.
    ///
    /// Priority QoS uses only the six bandwidth fields; the QPS fields of the
    /// shared [`QoSConfiguration`] type are not part of this API.
    #[serde(rename = "DefaultGuaranteedQosConfiguration")]
    pub default_guaranteed_qos_configuration: Option<QoSConfiguration>,
    /// Per-priority-level rules.
    #[serde(rename = "QosPriorityLevelConfiguration", default)]
    pub qos_priority_level_configurations: Vec<PriorityLevelConfiguration>,
}

impl crate::response::XmlRoot for PriorityQosConfiguration {
    const ROOT_TAG: &'static str = "PriorityQosConfiguration";
}

impl PriorityQosConfiguration {
    pub fn new(priority_count: i32, default_priority_level: i32) -> Self {
        Self {
            priority_count,
            default_priority_level,
            default_guaranteed_qos_configuration: None,
            qos_priority_level_configurations: Vec::new(),
        }
    }

    pub fn with_default_guaranteed_qos_configuration(mut self, configuration: QoSConfiguration) -> Self {
        self.default_guaranteed_qos_configuration = Some(configuration);
        self
    }

    pub fn with_priority_level(mut self, configuration: PriorityLevelConfiguration) -> Self {
        self.qos_priority_level_configurations.push(configuration);
        self
    }
}

/// One `<QosPriorityLevelConfiguration>` entry.
#[skip_serializing_none]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct PriorityLevelConfiguration {
    /// Priority level, from 1 through `PriorityCount`.
    pub priority_level: i32,
    /// Minimum bandwidth commitment for this level. It may be omitted when
    /// the document defines a default commitment.
    ///
    /// Priority QoS uses only the six bandwidth fields of the shared
    /// [`QoSConfiguration`] type.
    #[serde(rename = "GuaranteedQosConfiguration")]
    pub guaranteed_qos_configuration: Option<QoSConfiguration>,
    /// Subjects assigned to this priority level.
    pub subjects: Option<PriorityQosSubjects>,
}

impl PriorityLevelConfiguration {
    pub fn new(priority_level: i32) -> Self {
        Self {
            priority_level,
            guaranteed_qos_configuration: None,
            subjects: None,
        }
    }

    pub fn with_guaranteed_qos_configuration(mut self, configuration: QoSConfiguration) -> Self {
        self.guaranteed_qos_configuration = Some(configuration);
        self
    }

    pub fn with_subjects(mut self, subjects: PriorityQosSubjects) -> Self {
        self.subjects = Some(subjects);
        self
    }
}

/// `<Subjects>` container.
///
/// Resource-pool priority QoS uses `buckets` and `bucket_groups`; requester
/// priority QoS uses `requesters`. Each entry is serialized as a repeated
/// child element (`<Bucket>`, `<BucketGroup>` or `<Requester>`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct PriorityQosSubjects {
    /// Buckets assigned to the priority level.
    #[serde(rename = "Bucket", default, skip_serializing_if = "Vec::is_empty")]
    pub buckets: Vec<String>,
    /// Bucket groups assigned to the priority level.
    #[serde(rename = "BucketGroup", default, skip_serializing_if = "Vec::is_empty")]
    pub bucket_groups: Vec<String>,
    /// Requester UIDs assigned to the priority level.
    #[serde(rename = "Requester", default, skip_serializing_if = "Vec::is_empty")]
    pub requesters: Vec<String>,
}

impl PriorityQosSubjects {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with_bucket(mut self, bucket: impl Into<String>) -> Self {
        self.buckets.push(bucket.into());
        self
    }

    pub fn with_bucket_group(mut self, bucket_group: impl Into<String>) -> Self {
        self.bucket_groups.push(bucket_group.into());
        self
    }

    pub fn with_requester(mut self, requester: impl Into<String>) -> Self {
        self.requesters.push(requester.into());
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bandwidth(total_upload: i64, total_download: i64) -> QoSConfiguration {
        QoSConfiguration::bandwidth(total_upload, -1, -1, total_download, -1, -1)
    }

    #[test]
    fn pool_params_serialize() {
        let query = crate::ser::to_string(&PriorityQosParams::new("hz-rp-03")).unwrap();
        assert_eq!(query, "priorityQos&resourcePool=hz-rp-03");
    }

    #[test]
    fn requester_params_serialize() {
        let query = crate::ser::to_string(&RequesterPriorityQosParams::new("hz-rp-03")).unwrap();
        assert_eq!(query, "requesterPriorityQos&resourcePool=hz-rp-03");
    }

    #[test]
    fn pool_document_round_trip() {
        let configuration = PriorityQosConfiguration::new(4, 3)
            .with_default_guaranteed_qos_configuration(bandwidth(10, 40))
            .with_priority_level(
                PriorityLevelConfiguration::new(1).with_guaranteed_qos_configuration(bandwidth(20, 20)),
            )
            .with_priority_level(
                PriorityLevelConfiguration::new(2)
                    .with_guaranteed_qos_configuration(bandwidth(20, 20))
                    .with_subjects(
                        PriorityQosSubjects::new()
                            .with_bucket("bucket-02")
                            .with_bucket_group("bucketGroup-02"),
                    ),
            );

        let xml = quick_xml::se::to_string(&configuration).unwrap();
        assert!(xml.starts_with("<PriorityQosConfiguration>"));
        assert!(xml.contains("<PriorityCount>4</PriorityCount>"));
        assert!(xml.contains("<DefaultPriorityLevel>3</DefaultPriorityLevel>"));
        assert!(xml.contains("<DefaultGuaranteedQosConfiguration>"));
        assert!(xml.contains("<QosPriorityLevelConfiguration>"));
        assert!(xml.contains("<BucketGroup>bucketGroup-02</BucketGroup>"));
        assert!(xml.contains("<Bucket>bucket-02</Bucket>"));

        let parsed: PriorityQosConfiguration = quick_xml::de::from_str(&xml).unwrap();
        assert_eq!(parsed, configuration);
    }

    #[test]
    fn requester_document_uses_repeated_requester_elements() {
        let configuration = PriorityQosConfiguration::new(3, 1).with_priority_level(
            PriorityLevelConfiguration::new(1)
                .with_guaranteed_qos_configuration(bandwidth(20, 20))
                .with_subjects(
                    PriorityQosSubjects::new()
                        .with_requester("1111111111111111")
                        .with_requester("2222222222222222"),
                ),
        );

        let xml = quick_xml::se::to_string(&configuration).unwrap();
        assert!(xml.contains("<Requester>1111111111111111</Requester>"));
        assert!(xml.contains("<Requester>2222222222222222</Requester>"));
        assert!(!xml.contains("Bucket"));

        let parsed: PriorityQosConfiguration = quick_xml::de::from_str(&xml).unwrap();
        assert_eq!(
            parsed.qos_priority_level_configurations[0]
                .subjects
                .as_ref()
                .unwrap()
                .requesters
                .len(),
            2
        );
    }

    #[test]
    fn parses_response_without_default_commitment() {
        let xml = r#"<PriorityQosConfiguration>
  <PriorityCount>3</PriorityCount>
  <DefaultPriorityLevel>1</DefaultPriorityLevel>
  <QosPriorityLevelConfiguration>
    <PriorityLevel>1</PriorityLevel>
    <GuaranteedQosConfiguration>
      <TotalUploadBandwidth>20</TotalUploadBandwidth>
      <IntranetUploadBandwidth>10</IntranetUploadBandwidth>
      <ExtranetUploadBandwidth>10</ExtranetUploadBandwidth>
      <TotalDownloadBandwidth>20</TotalDownloadBandwidth>
      <IntranetDownloadBandwidth>10</IntranetDownloadBandwidth>
      <ExtranetDownloadBandwidth>10</ExtranetDownloadBandwidth>
    </GuaranteedQosConfiguration>
    <Subjects>
      <Requester>1111111111111111</Requester>
    </Subjects>
  </QosPriorityLevelConfiguration>
</PriorityQosConfiguration>"#;

        let parsed: PriorityQosConfiguration = quick_xml::de::from_str(xml).unwrap();
        assert!(parsed.default_guaranteed_qos_configuration.is_none());
        assert_eq!(parsed.priority_count, 3);
        assert_eq!(
            parsed.qos_priority_level_configurations[0]
                .subjects
                .as_ref()
                .unwrap()
                .requesters,
            ["1111111111111111"]
        );
    }
}
