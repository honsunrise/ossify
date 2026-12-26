//! Request types shared by the Agentic Bucket APIs.
//!
//! Official category index:
//! <https://help.aliyun.com/zh/oss/developer-reference/apis-for-oss-agentic-bucket>

use serde::{Deserialize, Deserializer, Serialize};

use crate::ser::OnlyKeyField;

/// Treat an empty XML element (`<NextToken></NextToken>`) as an absent token.
///
/// The REST examples include empty pagination elements even when there is no
/// next page, so a bare `Option<String>` would otherwise yield `Some("")`.
pub(crate) fn empty_string_as_none<'de, D>(deserializer: D) -> std::result::Result<Option<String>, D::Error>
where
    D: Deserializer<'de>,
{
    Ok(Option::<String>::deserialize(deserializer)?.filter(|value| !value.is_empty()))
}

/// Build the complete Agentic Bucket name used on the wire.
///
/// The API Host must be the complete name
/// `{prefix}-{account_id}-{region}-ab-apsr`; the short prefix accepted by the
/// Go/Python SDK clients is an SDK-side convenience, not part of the protocol.
/// Configure the [`Client`](crate::Client) with this full name when calling
/// the operations in [`crate::ops::agentic_bucket`].
///
/// Official document:
/// <https://help.aliyun.com/zh/oss/developer-reference/createagenticbucket>
pub fn full_agentic_bucket_name(prefix: &str, account_id: &str, region: &str) -> String {
    format!("{prefix}-{account_id}-{region}-ab-apsr")
}

/// The valueless `?agenticBucket` sub-resource used by create, get, and delete.
#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AgenticBucketParams {
    agentic_bucket: OnlyKeyField,
}

/// Enabled/Disabled state accepted by [`PutAgenticBucketStatus`](crate::ops::agentic_bucket::PutAgenticBucketStatus).
#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize)]
pub enum AgenticBucketStatus {
    /// New Bucket Spaces can be created under the Agentic Bucket.
    Enabled,
    /// New Bucket Spaces cannot be created. Also a precondition for deletion.
    Disabled,
}

crate::impl_string_enum_deserialize!(AgenticBucketStatus {
    "Enabled" => Enabled,
    "Disabled" => Disabled,
});

impl AgenticBucketStatus {
    /// Wire form used by the `status` query parameter.
    pub fn as_str(&self) -> &'static str {
        match self {
            AgenticBucketStatus::Enabled => "Enabled",
            AgenticBucketStatus::Disabled => "Disabled",
        }
    }
}

impl AsRef<str> for AgenticBucketStatus {
    fn as_ref(&self) -> &str {
        self.as_str()
    }
}

/// Query for [`PutAgenticBucketStatus`](crate::ops::agentic_bucket::PutAgenticBucketStatus).
///
/// The status is carried in the query string (`?agenticBucket&status=...`),
/// with no request body. The Go and Python SDKs instead serialize an
/// `<AgenticBucketStatus><Status>...</Status></AgenticBucketStatus>` body while
/// leaving the `status` query value empty; the REST API reference is the
/// authority here.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PutAgenticBucketStatusParams {
    agentic_bucket: OnlyKeyField,
    status: AgenticBucketStatus,
}

impl PutAgenticBucketStatusParams {
    pub(crate) fn new(status: AgenticBucketStatus) -> Self {
        Self {
            agentic_bucket: OnlyKeyField,
            status,
        }
    }
}
