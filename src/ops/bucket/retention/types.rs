//! Bucket-level ObjectWorm configuration types.
//!
//! These types model the `<ObjectWormConfiguration>` body used by
//! [`GetBucketObjectWormConfiguration`](super::GetBucketObjectWormConfiguration)
//! and
//! [`PutBucketObjectWormConfiguration`](super::PutBucketObjectWormConfiguration).
//!
//! Official documents:
//! - <https://www.alibabacloud.com/help/en/oss/developer-reference/getbucketobjectwormconfiguration>
//! - <https://www.alibabacloud.com/help/en/oss/developer-reference/putbucketobjectwormconfiguration>

use serde::{Deserialize, Serialize};

pub use crate::ops::object::retention::ObjectRetentionMode;

/// Value of the `<ObjectWormEnabled>` element. OSS only accepts `Enabled`; the
/// feature cannot be disabled after it is turned on.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub enum ObjectWormEnabled {
    /// Object-level WORM is enabled on the bucket.
    #[default]
    #[serde(rename = "Enabled")]
    Enabled,
}

crate::impl_string_enum_deserialize!(ObjectWormEnabled {
    "Enabled" => Enabled,
});

impl ObjectWormEnabled {
    /// Wire representation used by OSS.
    pub fn as_str(&self) -> &'static str {
        "Enabled"
    }
}

impl AsRef<str> for ObjectWormEnabled {
    fn as_ref(&self) -> &str {
        self.as_str()
    }
}

/// `<DefaultRetention>` child of `<Rule>` in an
/// `<ObjectWormConfiguration>`.
///
/// Exactly one of [`days`](Self::days) and [`years`](Self::years) must be set.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename = "DefaultRetention", rename_all = "PascalCase")]
pub struct DefaultRetention {
    /// Default retention mode.
    pub mode: ObjectRetentionMode,
    /// Default retention in days (1-36500). Mutually exclusive with
    /// [`years`](Self::years).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub days: Option<u32>,
    /// Default retention in years (1-100). Mutually exclusive with
    /// [`days`](Self::days).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub years: Option<u32>,
}

impl DefaultRetention {
    /// Default retention expressed in days.
    pub fn days(mode: ObjectRetentionMode, days: u32) -> Self {
        Self {
            mode,
            days: Some(days),
            years: None,
        }
    }

    /// Default retention expressed in years.
    pub fn years(mode: ObjectRetentionMode, years: u32) -> Self {
        Self {
            mode,
            days: None,
            years: Some(years),
        }
    }

    pub(crate) fn validate(&self) -> Result<(), &'static str> {
        match (self.days, self.years) {
            (None, None) => Err("DefaultRetention requires either Days or Years"),
            (Some(_), Some(_)) => Err("DefaultRetention accepts only one of Days or Years"),
            (Some(0), _) | (_, Some(0)) => Err("DefaultRetention Days/Years must be greater than 0"),
            (Some(days), _) if days > 36_500 => Err("DefaultRetention Days must not exceed 36500"),
            (_, Some(years)) if years > 100 => Err("DefaultRetention Years must not exceed 100"),
            _ => Ok(()),
        }
    }
}

/// `<Rule>` child of `<ObjectWormConfiguration>`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename = "Rule", rename_all = "PascalCase")]
pub struct ObjectWormRule {
    /// Default retention applied to newly uploaded objects.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub default_retention: Option<DefaultRetention>,
}

impl ObjectWormRule {
    /// Create a rule with a default retention policy.
    pub fn new(default_retention: DefaultRetention) -> Self {
        Self {
            default_retention: Some(default_retention),
        }
    }
}

/// `<ObjectWormConfiguration>` request/response body for
/// `PutBucketObjectWormConfiguration` /
/// `GetBucketObjectWormConfiguration`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename = "ObjectWormConfiguration", rename_all = "PascalCase")]
pub struct ObjectWormConfiguration {
    /// Whether object-level WORM is enabled.
    pub object_worm_enabled: ObjectWormEnabled,
    /// Optional default retention rule. If omitted, default retention is not
    /// configured and objects must be protected individually with
    /// `PutObjectRetention`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rule: Option<ObjectWormRule>,
}

impl crate::response::XmlRoot for ObjectWormConfiguration {
    const ROOT_TAG: &'static str = "ObjectWormConfiguration";
}

impl ObjectWormConfiguration {
    /// Configuration that only enables ObjectWorm, without a default rule.
    pub fn enabled() -> Self {
        Self {
            object_worm_enabled: ObjectWormEnabled::Enabled,
            rule: None,
        }
    }

    /// Configuration that enables ObjectWorm and sets a default retention.
    pub fn with_default_retention(default_retention: DefaultRetention) -> Self {
        Self {
            object_worm_enabled: ObjectWormEnabled::Enabled,
            rule: Some(ObjectWormRule::new(default_retention)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn object_worm_enabled_wire_name() {
        assert_eq!(serde_json::to_string(&ObjectWormEnabled::Enabled).unwrap(), "\"Enabled\"");
    }

    #[test]
    fn object_worm_configuration_days_round_trips() {
        let config = ObjectWormConfiguration::with_default_retention(DefaultRetention::days(
            ObjectRetentionMode::Compliance,
            1,
        ));
        let xml = quick_xml::se::to_string(&config).unwrap();
        assert_eq!(
            xml,
            "<ObjectWormConfiguration>\
             <ObjectWormEnabled>Enabled</ObjectWormEnabled>\
             <Rule><DefaultRetention><Mode>COMPLIANCE</Mode><Days>1</Days></DefaultRetention></Rule>\
             </ObjectWormConfiguration>"
        );
        let parsed: ObjectWormConfiguration = quick_xml::de::from_str(&xml).unwrap();
        assert_eq!(parsed, config);
    }

    #[test]
    fn object_worm_configuration_years_round_trips() {
        let config = ObjectWormConfiguration::with_default_retention(DefaultRetention::years(
            ObjectRetentionMode::Governance,
            2,
        ));
        let xml = quick_xml::se::to_string(&config).unwrap();
        assert!(xml.contains("<Years>2</Years>"));
        assert!(!xml.contains("<Days>"));
        let parsed: ObjectWormConfiguration = quick_xml::de::from_str(&xml).unwrap();
        assert_eq!(parsed, config);
    }

    #[test]
    fn object_worm_configuration_without_rule_round_trips() {
        let config = ObjectWormConfiguration::enabled();
        let xml = quick_xml::se::to_string(&config).unwrap();
        assert_eq!(
            xml,
            "<ObjectWormConfiguration><ObjectWormEnabled>Enabled</ObjectWormEnabled></ObjectWormConfiguration>"
        );
        let parsed: ObjectWormConfiguration = quick_xml::de::from_str(&xml).unwrap();
        assert_eq!(parsed, config);
    }

    #[test]
    fn parse_bucket_configuration_days() {
        let xml = r#"<ObjectWormConfiguration>
  <ObjectWormEnabled>Enabled</ObjectWormEnabled>
  <Rule>
    <DefaultRetention>
      <Mode>COMPLIANCE</Mode>
      <Days>1</Days>
    </DefaultRetention>
  </Rule>
</ObjectWormConfiguration>"#;
        let parsed: ObjectWormConfiguration = quick_xml::de::from_str(xml).unwrap();
        let retention = parsed.rule.unwrap().default_retention.unwrap();
        assert_eq!(retention.mode, ObjectRetentionMode::Compliance);
        assert_eq!(retention.days, Some(1));
        assert_eq!(retention.years, None);
    }

    #[test]
    fn parse_bucket_configuration_with_both_days_and_years() {
        // The OpenAPI response demo contains both Days and Years even though
        // the help page says they are mutually exclusive. Parsing must stay
        // tolerant; the exclusivity rule is only enforced on Put.
        let xml = r#"<ObjectWormConfiguration>
  <ObjectWormEnabled>Enabled</ObjectWormEnabled>
  <Rule>
    <DefaultRetention>
      <Mode>COMPLIANCE</Mode>
      <Days>1</Days>
      <Years>1</Years>
    </DefaultRetention>
  </Rule>
</ObjectWormConfiguration>"#;
        let parsed: ObjectWormConfiguration = quick_xml::de::from_str(xml).unwrap();
        let retention = parsed.rule.unwrap().default_retention.unwrap();
        assert_eq!(retention.days, Some(1));
        assert_eq!(retention.years, Some(1));
    }

    #[test]
    fn validate_default_retention() {
        assert!(
            DefaultRetention::days(ObjectRetentionMode::Compliance, 1)
                .validate()
                .is_ok()
        );
        assert!(
            DefaultRetention::years(ObjectRetentionMode::Governance, 1)
                .validate()
                .is_ok()
        );
        assert!(
            DefaultRetention {
                mode: ObjectRetentionMode::Compliance,
                days: None,
                years: None,
            }
            .validate()
            .is_err()
        );
        assert!(
            DefaultRetention {
                mode: ObjectRetentionMode::Compliance,
                days: Some(1),
                years: Some(1),
            }
            .validate()
            .is_err()
        );
        assert!(
            DefaultRetention::days(ObjectRetentionMode::Compliance, 0)
                .validate()
                .is_err()
        );
    }
}
