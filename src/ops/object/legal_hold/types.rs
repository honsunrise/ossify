//! Shared XML types for object legal hold.
//!
//! Legal hold is an ObjectWorm feature that prevents an object version from
//! being deleted regardless of its retention date. OSS exposes it through the
//! `?legalHold` sub-resource. There is no dedicated page in the public help
//! center; the wire format below follows the published OSS OpenAPI definition
//! and Java SDK v2:
//! - <https://api.alibabacloud.com/document/Oss/2019-05-17/GetObjectLegalHold>
//! - <https://api.alibabacloud.com/document/Oss/2019-05-17/PutObjectLegalHold>

use serde::{Deserialize, Serialize};

/// Legal hold status (`ON` or `OFF`).
#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize)]
pub enum ObjectLegalHoldStatus {
    /// The object version is under legal hold and cannot be deleted.
    #[serde(rename = "ON")]
    On,
    /// The object version is not under legal hold.
    #[serde(rename = "OFF")]
    Off,
}

crate::impl_string_enum_deserialize!(ObjectLegalHoldStatus {
    "ON" => On,
    "OFF" => Off,
});

impl ObjectLegalHoldStatus {
    /// Wire representation used by OSS.
    pub fn as_str(&self) -> &'static str {
        match self {
            ObjectLegalHoldStatus::On => "ON",
            ObjectLegalHoldStatus::Off => "OFF",
        }
    }
}

impl AsRef<str> for ObjectLegalHoldStatus {
    fn as_ref(&self) -> &str {
        self.as_str()
    }
}

/// `<LegalHold>` request/response body for `PutObjectLegalHold` /
/// `GetObjectLegalHold`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename = "LegalHold", rename_all = "PascalCase")]
pub struct LegalHold {
    /// Legal hold status.
    pub status: ObjectLegalHoldStatus,
}

impl crate::response::XmlRoot for LegalHold {
    const ROOT_TAG: &'static str = "LegalHold";
}

impl LegalHold {
    /// Create a legal hold body with the given status.
    pub fn new(status: ObjectLegalHoldStatus) -> Self {
        Self { status }
    }

    /// Enable legal hold.
    pub fn on() -> Self {
        Self::new(ObjectLegalHoldStatus::On)
    }

    /// Disable legal hold.
    pub fn off() -> Self {
        Self::new(ObjectLegalHoldStatus::Off)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn status_wire_names() {
        assert_eq!(serde_json::to_string(&ObjectLegalHoldStatus::On).unwrap(), "\"ON\"");
        assert_eq!(serde_json::to_string(&ObjectLegalHoldStatus::Off).unwrap(), "\"OFF\"");
    }

    #[test]
    fn legal_hold_serializes_expected_xml() {
        assert_eq!(
            quick_xml::se::to_string(&LegalHold::on()).unwrap(),
            "<LegalHold><Status>ON</Status></LegalHold>"
        );
        assert_eq!(
            quick_xml::se::to_string(&LegalHold::off()).unwrap(),
            "<LegalHold><Status>OFF</Status></LegalHold>"
        );
    }

    #[test]
    fn legal_hold_round_trips() {
        for hold in [LegalHold::on(), LegalHold::off()] {
            let xml = quick_xml::se::to_string(&hold).unwrap();
            let parsed: LegalHold = quick_xml::de::from_str(&xml).unwrap();
            assert_eq!(parsed, hold);
        }
    }

    #[test]
    fn parse_legal_hold_response() {
        let xml = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
                   <LegalHold>\n  <Status>ON</Status>\n</LegalHold>";
        let parsed: LegalHold = quick_xml::de::from_str(xml).unwrap();
        assert_eq!(parsed.status, ObjectLegalHoldStatus::On);
    }
}
