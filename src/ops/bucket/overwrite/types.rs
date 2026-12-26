//! Typed models for the bucket overwrite-protection configuration.
//!
//! Official documents:
//! - <https://help.aliyun.com/zh/oss/developer-reference/putbucketoverwriteconfig>
//! - <https://help.aliyun.com/zh/oss/developer-reference/getbucketoverwriteconfig>
//! - <https://help.aliyun.com/zh/oss/developer-reference/deletebucketoverwriteconfig>

use http::HeaderMap;
use http::header::{CONTENT_TYPE, HeaderValue};
use serde::{Deserialize, Serialize};
use serde_with::skip_serializing_none;

use crate::body::content_md5;
use crate::error::Result;
use crate::ser::OnlyKeyField;

/// The official Go and Python SDKs attach the checksum of an empty body to
/// the bodyless Get/Delete operations too.
pub(crate) fn bodyless_headers() -> Result<HeaderMap> {
    let mut headers = HeaderMap::new();
    headers.insert("content-md5", content_md5(b""));
    headers.insert(CONTENT_TYPE, HeaderValue::from_static("application/xml"));
    Ok(headers)
}

/// Query parameters for the `?overwriteConfig` sub-resource, shared by
/// Put/Get/DeleteBucketOverwriteConfig.
#[derive(Debug, Clone, Default, Serialize)]
pub struct OverwriteConfigParams {
    #[serde(rename = "overwriteConfig")]
    overwrite_config: OnlyKeyField,
}

impl OverwriteConfigParams {
    pub fn new() -> Self {
        Self::default()
    }
}

/// `<Principals>` container holding repeated `<Principal>` elements.
#[skip_serializing_none]
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename = "Principals", rename_all = "PascalCase")]
pub struct OverwritePrincipals {
    #[serde(rename = "Principal", default, skip_serializing_if = "Vec::is_empty")]
    pub principals: Vec<String>,
}

impl OverwritePrincipals {
    pub fn new<I, S>(principals: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        Self {
            principals: principals.into_iter().map(Into::into).collect(),
        }
    }
}

/// One `<Rule>` of an overwrite-protection configuration.
#[skip_serializing_none]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct OverwriteRule {
    /// Unique rule identifier. OSS generates a UUID when omitted.
    #[serde(rename = "ID", default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    /// Only `forbid` is currently supported.
    pub action: String,
    /// Object-name prefix filter, at most 1023 characters.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prefix: Option<String>,
    /// Object-name suffix filter, at most 1023 characters.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub suffix: Option<String>,
    /// Principals to which the rule applies. An empty or absent container
    /// applies the rule to all principals.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub principals: Option<OverwritePrincipals>,
}

impl OverwriteRule {
    /// Create a rule with the only currently supported action, `forbid`.
    pub fn forbid() -> Self {
        Self {
            id: None,
            action: "forbid".to_string(),
            prefix: None,
            suffix: None,
            principals: None,
        }
    }

    pub fn id(mut self, id: impl Into<String>) -> Self {
        self.id = Some(id.into());
        self
    }

    pub fn prefix(mut self, prefix: impl Into<String>) -> Self {
        self.prefix = Some(prefix.into());
        self
    }

    pub fn suffix(mut self, suffix: impl Into<String>) -> Self {
        self.suffix = Some(suffix.into());
        self
    }

    pub fn principals(mut self, principals: OverwritePrincipals) -> Self {
        self.principals = Some(principals);
        self
    }
}

/// Root `<OverwriteConfiguration>` request/response body.
#[skip_serializing_none]
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename = "OverwriteConfiguration", rename_all = "PascalCase")]
pub struct OverwriteConfiguration {
    #[serde(rename = "Rule", default, skip_serializing_if = "Vec::is_empty")]
    pub rules: Vec<OverwriteRule>,
}

impl crate::response::XmlRoot for OverwriteConfiguration {
    const ROOT_TAG: &'static str = "OverwriteConfiguration";
}

impl OverwriteConfiguration {
    pub fn new(rules: Vec<OverwriteRule>) -> Self {
        Self { rules }
    }

    pub(crate) fn validate(&self) -> std::result::Result<(), String> {
        if self.rules.is_empty() {
            return Err("OverwriteConfiguration requires at least one Rule".to_string());
        }
        if self.rules.len() > 100 {
            return Err("OverwriteConfiguration supports at most 100 rules".to_string());
        }

        let mut ids = std::collections::HashSet::with_capacity(self.rules.len());
        for rule in &self.rules {
            if rule.action != "forbid" {
                return Err("OverwriteRule Action must be forbid".to_string());
            }
            if let Some(id) = &rule.id {
                if id.is_empty() {
                    return Err("OverwriteRule ID must not be empty".to_string());
                }
                if !ids.insert(id.as_str()) {
                    return Err(format!("duplicate OverwriteRule ID {id}"));
                }
            }
            for (name, value) in [("Prefix", &rule.prefix), ("Suffix", &rule.suffix)] {
                if let Some(value) = value {
                    if value.chars().count() > 1023 {
                        return Err(format!("OverwriteRule {name} exceeds the 1023-character limit"));
                    }
                }
            }
            if let Some(principals) = &rule.principals {
                if principals.principals.iter().any(String::is_empty) {
                    return Err("OverwriteRule Principal must not be empty".to_string());
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn serializes_repeated_rule_elements() {
        let configuration = OverwriteConfiguration::new(vec![
            OverwriteRule::forbid()
                .id("rule-001")
                .prefix("a/")
                .suffix(".txt")
                .principals(OverwritePrincipals::new(["1234567890123456"])),
            OverwriteRule::forbid().id("rule-002").prefix("images/"),
        ]);
        let xml = quick_xml::se::to_string(&configuration).unwrap();
        assert_eq!(
            xml,
            "<OverwriteConfiguration>\
             <Rule><ID>rule-001</ID><Action>forbid</Action><Prefix>a/</Prefix><Suffix>.txt</Suffix>\
             <Principals><Principal>1234567890123456</Principal></Principals></Rule>\
             <Rule><ID>rule-002</ID><Action>forbid</Action><Prefix>images/</Prefix></Rule>\
             </OverwriteConfiguration>"
        );
    }

    #[test]
    fn parses_empty_prefix_suffix_and_principals() {
        let xml = r#"<OverwriteConfiguration>
  <Rule>
    <ID>rule-001</ID>
    <Action>forbid</Action>
    <Prefix>a/</Prefix>
    <Suffix>.txt</Suffix>
    <Principals><Principal>1234567890123456</Principal></Principals>
  </Rule>
  <Rule>
    <ID>rule-002</ID>
    <Action>forbid</Action>
    <Prefix/>
    <Suffix/>
    <Principals/>
  </Rule>
</OverwriteConfiguration>"#;
        let parsed: OverwriteConfiguration = quick_xml::de::from_str(xml).unwrap();
        assert_eq!(parsed.rules.len(), 2);
        assert!(matches!(parsed.rules[1].prefix.as_deref(), None | Some("")));
        assert!(matches!(parsed.rules[1].suffix.as_deref(), None | Some("")));
        assert!(
            parsed.rules[1]
                .principals
                .as_ref()
                .is_none_or(|principals| principals.principals.is_empty())
        );
    }

    #[test]
    fn rejects_invalid_rules() {
        assert!(OverwriteConfiguration::default().validate().is_err());
        assert!(
            OverwriteConfiguration::new(vec![OverwriteRule {
                action: "allow".to_string(),
                ..OverwriteRule::forbid()
            }])
            .validate()
            .is_err()
        );
        assert!(
            OverwriteConfiguration::new(vec![
                OverwriteRule::forbid().id("same"),
                OverwriteRule::forbid().id("same"),
            ])
            .validate()
            .is_err()
        );
    }

    #[test]
    fn params_serialize_subresource() {
        assert_eq!(
            crate::ser::to_string(&OverwriteConfigParams::default()).unwrap(),
            "overwriteConfig"
        );
    }
}
