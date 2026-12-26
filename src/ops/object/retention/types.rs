//! Shared XML types for object-level retention (ObjectWorm).
//!
//! These types model the `<Retention>` body used by
//! [`GetObjectRetention`](super::GetObjectRetention) and
//! [`PutObjectRetention`](super::PutObjectRetention). Bucket-level ObjectWorm
//! configuration types live in
//! [`crate::ops::bucket::retention`], not in the object namespace.
//!
//! Official documents:
//! - <https://www.alibabacloud.com/help/en/oss/developer-reference/getobjectretention>
//! - <https://www.alibabacloud.com/help/en/oss/developer-reference/putobjectretention>

use serde::de::IntoDeserializer;
use serde::{Deserialize, Deserializer, Serialize};

/// Object-level retention mode (`GOVERNANCE` or `COMPLIANCE`).
///
/// `COMPLIANCE` cannot be shortened, bypassed, or removed before the retain
/// date. `GOVERNANCE` can be bypassed by a caller with the required permission
/// using the `x-oss-bypass-governance-retention` header on
/// `PutObjectRetention`.
///
/// The public OSS OpenAPI schema and Java SDK v2 both accept both values; the
/// `COMPLIANCE`-only wording in some help pages is incomplete.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize)]
pub enum ObjectRetentionMode {
    /// Governance mode. Privileged callers can bypass or shorten it.
    #[serde(rename = "GOVERNANCE")]
    Governance,
    /// Compliance mode. Cannot be bypassed or shortened.
    #[serde(rename = "COMPLIANCE")]
    Compliance,
}

crate::impl_string_enum_deserialize!(ObjectRetentionMode {
    "GOVERNANCE" => Governance,
    "COMPLIANCE" => Compliance,
});

impl ObjectRetentionMode {
    /// Wire representation used by OSS.
    pub fn as_str(&self) -> &'static str {
        match self {
            ObjectRetentionMode::Governance => "GOVERNANCE",
            ObjectRetentionMode::Compliance => "COMPLIANCE",
        }
    }
}

impl AsRef<str> for ObjectRetentionMode {
    fn as_ref(&self) -> &str {
        self.as_str()
    }
}

fn deserialize_optional_string<'de, D>(deserializer: D) -> Result<Option<String>, D::Error>
where
    D: Deserializer<'de>,
{
    // OSS represents "no retention" with an empty `<Mode>` /
    // `<RetainUntilDate>` element in addition to omitting the elements, so an
    // empty string must normalize to `None`.
    let value = Option::<String>::deserialize(deserializer)?;
    Ok(value.filter(|v| !v.trim().is_empty()))
}

fn deserialize_optional_mode<'de, D>(deserializer: D) -> Result<Option<ObjectRetentionMode>, D::Error>
where
    D: Deserializer<'de>,
{
    let value = Option::<String>::deserialize(deserializer)?;
    match value.as_deref() {
        None => Ok(None),
        Some(v) if v.trim().is_empty() => Ok(None),
        Some(v) => ObjectRetentionMode::deserialize(v.trim().into_deserializer()).map(Some),
    }
}

/// `<Retention>` request/response body for `PutObjectRetention` /
/// `GetObjectRetention`.
///
/// When no object-level retention is configured and the bucket has no default
/// retention rule, OSS returns an empty `<Retention/>` and both fields are
/// `None`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename = "Retention", rename_all = "PascalCase")]
pub struct Retention {
    /// Retention mode. Required by `PutObjectRetention`.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "deserialize_optional_mode"
    )]
    pub mode: Option<ObjectRetentionMode>,
    /// Retain-until date in ISO 8601 format, for example
    /// `2026-10-11T00:00:00.000Z`. Required by `PutObjectRetention`; must be
    /// later than the current time.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "deserialize_optional_string"
    )]
    pub retain_until_date: Option<String>,
}

impl Retention {
    /// Create a retention policy with both required fields set.
    pub fn new(mode: ObjectRetentionMode, retain_until_date: impl Into<String>) -> Self {
        Self {
            mode: Some(mode),
            retain_until_date: Some(retain_until_date.into()),
        }
    }

    /// Whether both fields required by `PutObjectRetention` are present.
    pub(crate) fn is_complete(&self) -> bool {
        self.mode.is_some()
            && self
                .retain_until_date
                .as_deref()
                .is_some_and(|date| !date.trim().is_empty())
    }
}

impl crate::response::XmlRoot for Retention {
    const ROOT_TAG: &'static str = "Retention";
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mode_wire_names() {
        assert_eq!(
            serde_json::to_string(&ObjectRetentionMode::Governance).unwrap(),
            "\"GOVERNANCE\""
        );
        assert_eq!(
            serde_json::to_string(&ObjectRetentionMode::Compliance).unwrap(),
            "\"COMPLIANCE\""
        );
        assert_eq!(ObjectRetentionMode::Governance.as_str(), "GOVERNANCE");
        assert_eq!(ObjectRetentionMode::Compliance.as_str(), "COMPLIANCE");
    }

    #[test]
    fn retention_serializes_expected_xml() {
        let retention = Retention::new(ObjectRetentionMode::Compliance, "2026-10-11T00:00:00.000Z");
        let xml = quick_xml::se::to_string(&retention).unwrap();
        assert_eq!(
            xml,
            "<Retention><Mode>COMPLIANCE</Mode>\
             <RetainUntilDate>2026-10-11T00:00:00.000Z</RetainUntilDate></Retention>"
        );
    }

    #[test]
    fn retention_round_trips() {
        let retention = Retention::new(ObjectRetentionMode::Governance, "2026-10-11T00:00:00.000Z");
        let xml = quick_xml::se::to_string(&retention).unwrap();
        let parsed: Retention = quick_xml::de::from_str(&xml).unwrap();
        assert_eq!(parsed, retention);
    }

    #[test]
    fn empty_retention_parses_to_none_fields() {
        let parsed: Retention = quick_xml::de::from_str("<Retention/>").unwrap();
        assert_eq!(parsed.mode, None);
        assert_eq!(parsed.retain_until_date, None);
    }

    #[test]
    fn empty_mode_and_date_elements_parse_to_none() {
        let parsed: Retention = quick_xml::de::from_str(
            "<Retention><Mode></Mode><RetainUntilDate></RetainUntilDate></Retention>",
        )
        .unwrap();
        assert_eq!(parsed.mode, None);
        assert_eq!(parsed.retain_until_date, None);
    }
}
