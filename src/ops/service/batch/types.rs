//! Typed models for the public OSS batch-operation job APIs.
//!
//! These APIs are account-level (regional host, no bucket in the address):
//!
//! - `POST /?batchJob` — [`CreateJob`](super::CreateJob)
//! - `GET /?batchJob&batchJobId=...` — [`DescribeJob`](super::DescribeJob)
//! - `GET /?batchJob&...` — [`ListJobs`](super::ListJobs)
//! - `POST /?batchJobPriority&...` — [`UpdateJobPriority`](super::UpdateJobPriority)
//! - `POST /?batchJobStatus&...` — [`UpdateJobStatus`](super::UpdateJobStatus)
//!
//! Official documents:
//! - <https://help.aliyun.com/zh/oss/developer-reference/createjob>
//! - <https://help.aliyun.com/zh/oss/developer-reference/describejob>
//! - <https://help.aliyun.com/zh/oss/developer-reference/listjobs>
//! - <https://help.aliyun.com/zh/oss/developer-reference/updatejobpriority>
//! - <https://help.aliyun.com/zh/oss/developer-reference/updatejobstatus>
//!
//! Request-body shapes follow the API reference and the batch-operations user
//! guide. The list response is decoded tolerantly because the API reference
//! uses `<JobListDescriptor>` entries while the user guide's live examples use
//! `<Job>` entries; both are accepted.

use serde::{Deserialize, Deserializer, Serialize};
use serde_with::skip_serializing_none;

use crate::ops::common::{Tag, TagSet};
use crate::ser::OnlyKeyField;

/// Query parameters for [`CreateJob`](super::CreateJob) (`?batchJob`).
#[derive(Debug, Clone, Default, Serialize)]
pub struct CreateJobParams {
    #[serde(rename = "batchJob")]
    batch_job: OnlyKeyField,
}

impl CreateJobParams {
    pub fn new() -> Self {
        Self::default()
    }
}

/// Query parameters for [`DescribeJob`](super::DescribeJob).
#[derive(Debug, Clone, Serialize)]
pub struct DescribeJobParams {
    #[serde(rename = "batchJob")]
    batch_job: OnlyKeyField,
    #[serde(rename = "batchJobId")]
    pub batch_job_id: String,
}

impl DescribeJobParams {
    pub fn new(batch_job_id: impl Into<String>) -> Self {
        Self {
            batch_job: OnlyKeyField,
            batch_job_id: batch_job_id.into(),
        }
    }

    pub(crate) fn validate(&self) -> std::result::Result<(), String> {
        if self.batch_job_id.is_empty() {
            return Err("DescribeJob batchJobId must not be empty".to_string());
        }
        Ok(())
    }
}

/// Query parameters for [`ListJobs`](super::ListJobs).
///
/// Field order is lexicographic so the canonical query string stays sorted.
#[derive(Debug, Clone, Default, Serialize)]
pub struct ListJobsParams {
    #[serde(rename = "batchJob")]
    batch_job: OnlyKeyField,
    /// Job-status filter. Multiple values are supplied as one string, as in
    /// the service model.
    #[serde(rename = "batchJobStatuses", skip_serializing_if = "Option::is_none")]
    pub batch_job_statuses: Option<String>,
    #[serde(rename = "continuation-token", skip_serializing_if = "Option::is_none")]
    pub continuation_token: Option<String>,
    #[serde(rename = "max-keys", skip_serializing_if = "Option::is_none")]
    pub max_keys: Option<u32>,
}

impl ListJobsParams {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn batch_job_statuses(mut self, statuses: impl Into<String>) -> Self {
        self.batch_job_statuses = Some(statuses.into());
        self
    }

    pub fn continuation_token(mut self, token: impl Into<String>) -> Self {
        self.continuation_token = Some(token.into());
        self
    }

    pub fn max_keys(mut self, max_keys: u32) -> Self {
        self.max_keys = Some(max_keys);
        self
    }

    pub(crate) fn validate(&self) -> std::result::Result<(), String> {
        if self.batch_job_statuses.as_deref() == Some("") {
            return Err(
                "ListJobs batchJobStatuses must not be empty; omit it to list all statuses".to_string(),
            );
        }
        if let Some(max_keys) = self.max_keys {
            if !(1..=1000).contains(&max_keys) {
                return Err("ListJobs max-keys must be between 1 and 1000".to_string());
            }
        }
        if let Some(token) = &self.continuation_token {
            let length = token.chars().count();
            if !(1..=1024).contains(&length) {
                return Err(
                    "ListJobs continuation-token must contain between 1 and 1024 characters".to_string()
                );
            }
        }
        Ok(())
    }
}

/// Query parameters for [`UpdateJobPriority`](super::UpdateJobPriority).
///
/// Field order is lexicographic (`batchJobId`, `batchJobPriority`,
/// `targetPriority`) for canonical signing.
#[derive(Debug, Clone, Serialize)]
pub struct UpdateJobPriorityParams {
    #[serde(rename = "batchJobId")]
    pub batch_job_id: String,
    #[serde(rename = "batchJobPriority")]
    batch_job_priority: OnlyKeyField,
    #[serde(rename = "targetPriority")]
    pub target_priority: u32,
}

impl UpdateJobPriorityParams {
    pub fn new(batch_job_id: impl Into<String>, target_priority: u32) -> Self {
        Self {
            batch_job_id: batch_job_id.into(),
            batch_job_priority: OnlyKeyField,
            target_priority,
        }
    }

    pub(crate) fn validate(&self) -> std::result::Result<(), String> {
        if self.batch_job_id.is_empty() {
            return Err("UpdateJobPriority batchJobId must not be empty".to_string());
        }
        if self.target_priority > i32::MAX as u32 {
            return Err("UpdateJobPriority targetPriority must not exceed 2147483647".to_string());
        }
        Ok(())
    }
}

/// Status that `UpdateJobStatus` may request.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize)]
pub enum RequestedJobStatus {
    Cancelled,
    Ready,
}

crate::impl_string_enum_deserialize!(RequestedJobStatus {
    "Cancelled" => Cancelled,
    "Ready" => Ready,
});

impl RequestedJobStatus {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Cancelled => "Cancelled",
            Self::Ready => "Ready",
        }
    }
}

impl AsRef<str> for RequestedJobStatus {
    fn as_ref(&self) -> &str {
        self.as_str()
    }
}

/// Query parameters for [`UpdateJobStatus`](super::UpdateJobStatus).
///
/// Field order is lexicographic so the canonical query string stays sorted.
#[derive(Debug, Clone, Serialize)]
pub struct UpdateJobStatusParams {
    #[serde(rename = "batchJobId")]
    pub batch_job_id: String,
    #[serde(rename = "batchJobStatus")]
    batch_job_status: OnlyKeyField,
    #[serde(rename = "requestedJobStatus")]
    pub requested_job_status: RequestedJobStatus,
    #[serde(rename = "statusUpdateReason", skip_serializing_if = "Option::is_none")]
    pub status_update_reason: Option<String>,
}

impl UpdateJobStatusParams {
    pub fn new(batch_job_id: impl Into<String>, requested_job_status: RequestedJobStatus) -> Self {
        Self {
            batch_job_id: batch_job_id.into(),
            batch_job_status: OnlyKeyField,
            requested_job_status,
            status_update_reason: None,
        }
    }

    pub fn status_update_reason(mut self, reason: impl Into<String>) -> Self {
        self.status_update_reason = Some(reason.into());
        self
    }

    pub(crate) fn validate(&self) -> std::result::Result<(), String> {
        if self.batch_job_id.is_empty() {
            return Err("UpdateJobStatus batchJobId must not be empty".to_string());
        }
        if let Some(reason) = &self.status_update_reason {
            let length = reason.chars().count();
            if !(1..=256).contains(&length) {
                return Err("UpdateJobStatus statusUpdateReason must contain between 1 and 256 characters"
                    .to_string());
            }
        }
        Ok(())
    }
}

/// `<PutObjectTagging>` batch operation.
#[skip_serializing_none]
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename = "PutObjectTagging", rename_all = "PascalCase")]
pub struct PutObjectTagging {
    pub tag_set: TagSet,
}

impl PutObjectTagging {
    pub fn new(tags: Vec<Tag>) -> Self {
        Self {
            tag_set: TagSet { tags },
        }
    }
}

/// `<AddObjectTagging>` batch operation.
///
/// Unlike [`PutObjectTagging`], this preserves existing tags and adds the
/// supplied ones.
#[skip_serializing_none]
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename = "AddObjectTagging", rename_all = "PascalCase")]
pub struct AddObjectTagging {
    pub tag_set: TagSet,
}

impl AddObjectTagging {
    pub fn new(tags: Vec<Tag>) -> Self {
        Self {
            tag_set: TagSet { tags },
        }
    }
}

/// `<DeleteObjectTagging/>` batch operation. The element is empty.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename = "DeleteObjectTagging")]
pub struct DeleteObjectTagging {}

/// `<PutObjectAcl>` batch operation.
#[skip_serializing_none]
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename = "PutObjectAcl", rename_all = "PascalCase")]
pub struct PutObjectAcl {
    /// `default`, `private`, `public-read`, or `public-read-write`.
    pub object_acl: String,
}

/// `<RestoreObject>` batch operation.
#[skip_serializing_none]
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename = "RestoreObject", rename_all = "PascalCase")]
pub struct RestoreObject {
    /// Unfreeze days. Archive objects allow 1–7; cold/deep-cold archive
    /// objects allow 1–365.
    pub days: Option<u32>,
    /// `Standard` or `Bulk`.
    pub tier: Option<String>,
}

/// `<Operation>` container. Exactly one child operation is valid.
#[skip_serializing_none]
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename = "Operation", rename_all = "PascalCase")]
pub struct BatchOperation {
    pub put_object_tagging: Option<PutObjectTagging>,
    pub add_object_tagging: Option<AddObjectTagging>,
    pub delete_object_tagging: Option<DeleteObjectTagging>,
    pub put_object_acl: Option<PutObjectAcl>,
    pub restore_object: Option<RestoreObject>,
}

impl BatchOperation {
    pub(crate) fn validate(&self) -> std::result::Result<(), String> {
        let selected = [
            self.put_object_tagging.is_some(),
            self.add_object_tagging.is_some(),
            self.delete_object_tagging.is_some(),
            self.put_object_acl.is_some(),
            self.restore_object.is_some(),
        ]
        .into_iter()
        .filter(|selected| *selected)
        .count();
        if selected != 1 {
            return Err("CreateJob Operation must contain exactly one operation type".to_string());
        }
        if let Some(tagging) = &self.put_object_tagging {
            if tagging.tag_set.tags.is_empty() {
                return Err("PutObjectTagging requires at least one Tag".to_string());
            }
        }
        if let Some(tagging) = &self.add_object_tagging {
            if tagging.tag_set.tags.is_empty() {
                return Err("AddObjectTagging requires at least one Tag".to_string());
            }
        }
        if let Some(acl) = &self.put_object_acl {
            if acl.object_acl.is_empty() {
                return Err("PutObjectAcl ObjectAcl must not be empty".to_string());
            }
        }
        if let Some(restore) = &self.restore_object {
            if restore.days == Some(0) {
                return Err("RestoreObject Days must be greater than 0".to_string());
            }
        }
        Ok(())
    }
}

/// `<Report>` output configuration.
#[skip_serializing_none]
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename = "Report", rename_all = "PascalCase")]
pub struct BatchJobReport {
    /// Bucket that receives the report. It must be in the same region as the
    /// job.
    pub bucket: String,
    pub enabled: bool,
    pub prefix: Option<String>,
    /// `AllTasks` (default) or `FailedTasksOnly`.
    pub report_scope: Option<String>,
    /// Report format, when returned by the service.
    pub format: Option<String>,
}

/// `<Location>` of an input manifest.
#[skip_serializing_none]
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename = "Location", rename_all = "PascalCase")]
pub struct BatchJobManifestLocation {
    #[serde(rename = "ETag", default, skip_serializing_if = "Option::is_none")]
    pub etag: Option<String>,
    pub bucket: String,
    pub object: String,
    pub version_id: Option<String>,
}

/// `<Spec>` describing an input manifest.
#[skip_serializing_none]
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename = "Spec", rename_all = "PascalCase")]
pub struct BatchJobManifestSpec {
    /// CSV columns, for example `Bucket,Key` or `Bucket,Key,VersionId`.
    pub fields: Option<String>,
    /// `OSS_BatchOperations_CSV_20250611` or
    /// `OSS_InventoryReport_CSV_20250611`.
    pub format: String,
}

/// `<Manifest>` pointing at a CSV or inventory report.
#[skip_serializing_none]
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename = "Manifest", rename_all = "PascalCase")]
pub struct BatchJobManifest {
    pub location: BatchJobManifestLocation,
    pub spec: BatchJobManifestSpec,
}

/// `<KeyPrefixManifestGenerator>` selecting objects by prefix.
#[skip_serializing_none]
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename = "KeyPrefixManifestGenerator", rename_all = "PascalCase")]
pub struct KeyPrefixManifestGenerator {
    pub source_bucket: String,
    pub prefix: Option<String>,
}

/// Root `<CreateJobRequest>` request body.
#[skip_serializing_none]
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename = "CreateJobRequest", rename_all = "PascalCase")]
pub struct CreateJobRequest {
    /// When `true`, the job starts in `Suspended` and must be confirmed with
    /// `UpdateJobStatus`.
    pub confirmation_required: Option<bool>,
    pub operation: BatchOperation,
    pub report: BatchJobReport,
    /// Idempotency token, 1–64 characters.
    pub client_request_token: String,
    /// Exactly one of `manifest` and `key_prefix_manifest_generator` is
    /// required.
    pub manifest: Option<BatchJobManifest>,
    pub key_prefix_manifest_generator: Option<KeyPrefixManifestGenerator>,
    pub description: Option<String>,
    pub priority: u32,
    pub role_arn: String,
}

impl CreateJobRequest {
    pub(crate) fn validate(&self) -> std::result::Result<(), String> {
        let token_length = self.client_request_token.chars().count();
        if !(1..=64).contains(&token_length) {
            return Err("CreateJob ClientRequestToken must contain between 1 and 64 characters".to_string());
        }
        self.operation.validate()?;
        if self.report.bucket.is_empty() {
            return Err("CreateJob Report Bucket must not be empty".to_string());
        }
        if self.priority > i32::MAX as u32 {
            return Err("CreateJob Priority must not exceed 2147483647".to_string());
        }
        if self.role_arn.is_empty() {
            return Err("CreateJob RoleArn must not be empty".to_string());
        }
        match (&self.manifest, &self.key_prefix_manifest_generator) {
            (Some(manifest), None) => {
                if manifest.location.bucket.is_empty() || manifest.location.object.is_empty() {
                    return Err("CreateJob Manifest Location requires Bucket and Object".to_string());
                }
                if manifest.spec.format.is_empty() {
                    return Err("CreateJob Manifest Spec requires Format".to_string());
                }
            },
            (None, Some(generator)) => {
                if generator.source_bucket.is_empty() {
                    return Err("CreateJob KeyPrefixManifestGenerator requires SourceBucket".to_string());
                }
            },
            (None, None) => {
                return Err("CreateJob requires one of Manifest or KeyPrefixManifestGenerator".to_string());
            },
            (Some(_), Some(_)) => {
                return Err(
                    "CreateJob accepts only one of Manifest or KeyPrefixManifestGenerator".to_string()
                );
            },
        }
        Ok(())
    }
}

/// Root `<CreateJobResult>` response.
#[skip_serializing_none]
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename = "CreateJobResult", rename_all = "PascalCase")]
pub struct CreateJobResult {
    pub job_id: String,
}

impl crate::response::XmlRoot for CreateJobResult {
    const ROOT_TAG: &'static str = "CreateJobResult";
}

/// `<JobFailure>` entry of `<FailureReasons>`.
#[skip_serializing_none]
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename = "JobFailure", rename_all = "PascalCase")]
pub struct BatchJobFailure {
    pub failure_code: Option<String>,
    pub failure_reason: Option<String>,
}

/// `<FailureReasons>` container in a `DescribeJob` response.
///
/// The API reference wraps details in `<JobFailure>` elements, while the
/// generated gateway models expose `FailureCode`/`FailureReason` directly.
/// Both layouts are accepted.
#[skip_serializing_none]
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename = "FailureReasons", rename_all = "PascalCase")]
pub struct BatchJobFailureReasons {
    #[serde(rename = "JobFailure", default, skip_serializing_if = "Vec::is_empty")]
    pub job_failures: Vec<BatchJobFailure>,
}

#[derive(Deserialize)]
#[serde(rename = "FailureReasons", rename_all = "PascalCase")]
struct BatchJobFailureReasonsWire {
    #[serde(rename = "JobFailure", default)]
    job_failures: Vec<BatchJobFailure>,
    #[serde(rename = "FailureCode", default)]
    failure_code: Option<String>,
    #[serde(rename = "FailureReason", default)]
    failure_reason: Option<String>,
}

impl<'de> Deserialize<'de> for BatchJobFailureReasons {
    fn deserialize<D>(deserializer: D) -> std::result::Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        let wire = BatchJobFailureReasonsWire::deserialize(deserializer)?;
        let mut job_failures = wire.job_failures;
        if wire.failure_code.is_some() || wire.failure_reason.is_some() {
            job_failures.push(BatchJobFailure {
                failure_code: wire.failure_code,
                failure_reason: wire.failure_reason,
            });
        }
        Ok(Self { job_failures })
    }
}

/// `<Timers>` of a progress summary.
#[skip_serializing_none]
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename = "Timers", rename_all = "PascalCase")]
pub struct BatchJobTimers {
    /// Seconds spent in `Active`; `-1` means the job has not started.
    pub elapsed_time_in_active_seconds: Option<i64>,
}

/// `<ProgressSummary>` of a job.
#[skip_serializing_none]
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename = "ProgressSummary", rename_all = "PascalCase")]
pub struct BatchJobProgressSummary {
    pub number_of_tasks_failed: Option<i64>,
    pub number_of_tasks_succeeded: Option<i64>,
    pub timers: Option<BatchJobTimers>,
    pub total_number_of_tasks: Option<i64>,
}

/// `<Job>` details returned by `DescribeJob`.
#[skip_serializing_none]
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename = "Job", rename_all = "PascalCase")]
pub struct BatchJob {
    pub confirmation_required: Option<bool>,
    /// Unix timestamp in seconds.
    pub creation_time: Option<i64>,
    pub failure_reasons: Option<BatchJobFailureReasons>,
    pub job_id: Option<String>,
    pub key_prefix_manifest_generator: Option<KeyPrefixManifestGenerator>,
    pub manifest: Option<BatchJobManifest>,
    pub operation: Option<BatchOperation>,
    pub priority: Option<u32>,
    pub progress_summary: Option<BatchJobProgressSummary>,
    pub report: Option<BatchJobReport>,
    pub role_arn: Option<String>,
    pub status: Option<String>,
    pub status_update_reason: Option<String>,
    /// Unix timestamp in seconds; `-1` before termination.
    pub termination_date: Option<i64>,
}

/// Root `<DescribeJobResult>` response.
#[skip_serializing_none]
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename = "DescribeJobResult", rename_all = "PascalCase")]
pub struct DescribeJobResult {
    pub job: BatchJob,
}

impl crate::response::XmlRoot for DescribeJobResult {
    const ROOT_TAG: &'static str = "DescribeJobResult";
}

/// One job summary in a `ListJobs` response.
#[skip_serializing_none]
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct BatchJobSummary {
    /// Unix timestamp in seconds.
    pub creation_time: Option<i64>,
    pub description: Option<String>,
    pub job_id: Option<String>,
    /// Operation name, for example `PutObjectTagging`.
    pub operation: Option<String>,
    pub priority: Option<u32>,
    pub progress_summary: Option<BatchJobProgressSummary>,
    pub status: Option<String>,
    pub termination_date: Option<i64>,
}

#[derive(Default)]
struct ListJobsJobsWire {
    jobs: Vec<BatchJobSummary>,
}

impl<'de> Deserialize<'de> for ListJobsJobsWire {
    fn deserialize<D>(deserializer: D) -> std::result::Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        struct JobsVisitor;

        impl<'de> serde::de::Visitor<'de> for JobsVisitor {
            type Value = ListJobsJobsWire;

            fn expecting(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                formatter.write_str("a <Jobs> element containing <Job> or <JobListDescriptor> entries")
            }

            fn visit_map<A>(self, mut map: A) -> std::result::Result<Self::Value, A::Error>
            where
                A: serde::de::MapAccess<'de>,
            {
                let mut jobs = Vec::new();
                while let Some(key) = map.next_key::<String>()? {
                    match key.as_str() {
                        "Job" | "JobListDescriptor" => {
                            jobs.push(map.next_value::<BatchJobSummary>()?);
                        },
                        _ => {
                            let _ = map.next_value::<serde::de::IgnoredAny>()?;
                        },
                    }
                }
                Ok(ListJobsJobsWire { jobs })
            }
        }

        deserializer.deserialize_map(JobsVisitor)
    }
}

#[derive(Deserialize, Default)]
#[serde(rename = "ListJobsResult", rename_all = "PascalCase")]
struct ListJobsResultWire {
    #[serde(default)]
    next_token: Option<String>,
    #[serde(default)]
    jobs: Option<ListJobsJobsWire>,
}

/// Root `<ListJobsResult>` response.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ListJobsResult {
    /// Token for the next page. Absent when this is the last page.
    pub next_token: Option<String>,
    /// Job summaries, decoded from either `<Job>` or `<JobListDescriptor>`
    /// entries in wire order.
    pub jobs: Vec<BatchJobSummary>,
}

impl crate::response::XmlRoot for ListJobsResult {
    const ROOT_TAG: &'static str = "ListJobsResult";
}

impl<'de> Deserialize<'de> for ListJobsResult {
    fn deserialize<D>(deserializer: D) -> std::result::Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        let wire = ListJobsResultWire::deserialize(deserializer)?;
        Ok(Self {
            next_token: wire.next_token.filter(|token| !token.is_empty()),
            jobs: wire.jobs.unwrap_or_default().jobs,
        })
    }
}

/// Root `<UpdateJobPriorityResult>` response.
#[skip_serializing_none]
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename = "UpdateJobPriorityResult", rename_all = "PascalCase")]
pub struct UpdateJobPriorityResult {
    pub job_id: String,
    pub priority: u32,
}

impl crate::response::XmlRoot for UpdateJobPriorityResult {
    const ROOT_TAG: &'static str = "UpdateJobPriorityResult";
}

/// Root `<UpdateJobStatusResult>` response.
#[skip_serializing_none]
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename = "UpdateJobStatusResult", rename_all = "PascalCase")]
pub struct UpdateJobStatusResult {
    pub job_id: String,
    pub status: String,
    pub status_update_reason: Option<String>,
}

impl crate::response::XmlRoot for UpdateJobStatusResult {
    const ROOT_TAG: &'static str = "UpdateJobStatusResult";
}

#[cfg(test)]
mod tests {
    use super::*;

    fn operation() -> BatchOperation {
        BatchOperation {
            add_object_tagging: Some(AddObjectTagging::new(vec![Tag::new("Department", "Engineering")])),
            ..Default::default()
        }
    }

    fn request() -> CreateJobRequest {
        CreateJobRequest {
            confirmation_required: Some(true),
            operation: operation(),
            report: BatchJobReport {
                bucket: "report-bucket".to_string(),
                enabled: true,
                prefix: Some("reports/".to_string()),
                report_scope: Some("AllTasks".to_string()),
                format: None,
            },
            client_request_token: "token-1".to_string(),
            manifest: Some(BatchJobManifest {
                location: BatchJobManifestLocation {
                    etag: Some("d41d8cd98f00b204e9800998ecf8427e".to_string()),
                    bucket: "manifest-bucket".to_string(),
                    object: "manifest.csv".to_string(),
                    version_id: None,
                },
                spec: BatchJobManifestSpec {
                    fields: Some("Bucket,Key".to_string()),
                    format: "OSS_BatchOperations_CSV_20250611".to_string(),
                },
            }),
            key_prefix_manifest_generator: None,
            description: Some("batch".to_string()),
            priority: 10,
            role_arn: "arn:acs:ram::1234567890123456:role/BatchRole".to_string(),
        }
    }

    #[test]
    fn create_request_serializes_documented_xml() {
        let xml = quick_xml::se::to_string(&request()).unwrap();
        assert_eq!(
            xml,
            "<CreateJobRequest>\
             <ConfirmationRequired>true</ConfirmationRequired>\
             <Operation><AddObjectTagging><TagSet><Tag><Key>Department</Key><Value>Engineering</Value></Tag></TagSet></AddObjectTagging></Operation>\
             <Report><Bucket>report-bucket</Bucket><Enabled>true</Enabled><Prefix>reports/</Prefix><ReportScope>AllTasks</ReportScope></Report>\
             <ClientRequestToken>token-1</ClientRequestToken>\
             <Manifest><Location><ETag>d41d8cd98f00b204e9800998ecf8427e</ETag><Bucket>manifest-bucket</Bucket><Object>manifest.csv</Object></Location><Spec><Fields>Bucket,Key</Fields><Format>OSS_BatchOperations_CSV_20250611</Format></Spec></Manifest>\
             <Description>batch</Description><Priority>10</Priority>\
             <RoleArn>arn:acs:ram::1234567890123456:role/BatchRole</RoleArn></CreateJobRequest>"
        );
    }

    #[test]
    fn create_request_requires_one_manifest_source() {
        let mut request = request();
        request.manifest = None;
        assert!(request.validate().is_err());

        request.key_prefix_manifest_generator = Some(KeyPrefixManifestGenerator {
            source_bucket: "bucket".to_string(),
            prefix: None,
        });
        assert!(request.validate().is_ok());

        request.manifest = Some(BatchJobManifest {
            location: BatchJobManifestLocation {
                etag: None,
                bucket: "bucket".to_string(),
                object: "manifest.csv".to_string(),
                version_id: None,
            },
            spec: BatchJobManifestSpec {
                fields: None,
                format: "OSS_BatchOperations_CSV_20250611".to_string(),
            },
        });
        assert!(request.validate().is_err());
    }

    #[test]
    fn operation_requires_exactly_one_type() {
        assert!(BatchOperation::default().validate().is_err());
        let mut operation = operation();
        operation.put_object_tagging = Some(PutObjectTagging::new(vec![Tag::new("a", "b")]));
        assert!(operation.validate().is_err());
    }

    #[test]
    fn delete_tagging_is_an_empty_element() {
        let operation = BatchOperation {
            delete_object_tagging: Some(DeleteObjectTagging {}),
            ..Default::default()
        };
        let xml = quick_xml::se::to_string(&operation).unwrap();
        assert!(xml.starts_with("<Operation><DeleteObjectTagging"));
        let parsed: BatchOperation = quick_xml::de::from_str(&xml).unwrap();
        assert!(parsed.delete_object_tagging.is_some());
        assert!(operation.validate().is_ok());
    }

    #[test]
    fn parses_describe_job_with_job_failure() {
        let xml = r#"<DescribeJobResult>
  <Job>
    <ConfirmationRequired>false</ConfirmationRequired>
    <CreationTime>1749983400</CreationTime>
    <FailureReasons><JobFailure /></FailureReasons>
    <JobId>job-id</JobId>
    <Operation><RestoreObject><Days>7</Days><Tier>Standard</Tier></RestoreObject></Operation>
    <Report><Bucket>report-bucket</Bucket><Enabled>true</Enabled></Report>
    <Priority>10</Priority>
    <ProgressSummary>
      <NumberOfTasksFailed>0</NumberOfTasksFailed>
      <NumberOfTasksSucceeded>10</NumberOfTasksSucceeded>
      <Timers><ElapsedTimeInActiveSeconds>-1</ElapsedTimeInActiveSeconds></Timers>
      <TotalNumberOfTasks>10</TotalNumberOfTasks>
    </ProgressSummary>
    <Status>Complete</Status>
    <TerminationDate>1749987000</TerminationDate>
  </Job>
</DescribeJobResult>"#;
        let parsed: DescribeJobResult = quick_xml::de::from_str(xml).unwrap();
        assert_eq!(parsed.job.job_id.as_deref(), Some("job-id"));
        assert_eq!(parsed.job.failure_reasons.as_ref().unwrap().job_failures.len(), 1);
        assert_eq!(
            parsed
                .job
                .progress_summary
                .as_ref()
                .unwrap()
                .timers
                .as_ref()
                .unwrap()
                .elapsed_time_in_active_seconds,
            Some(-1)
        );
    }

    #[test]
    fn parses_direct_gateway_failure_fields() {
        let xml = r#"<FailureReasons>
  <FailureCode>InternalError</FailureCode>
  <FailureReason>boom</FailureReason>
</FailureReasons>"#;
        let parsed: BatchJobFailureReasons = quick_xml::de::from_str(xml).unwrap();
        assert_eq!(parsed.job_failures.len(), 1);
        assert_eq!(parsed.job_failures[0].failure_code.as_deref(), Some("InternalError"));
    }

    #[test]
    fn parses_both_list_jobs_entry_shapes() {
        let reference = r#"<ListJobsResult>
  <NextToken>next</NextToken>
  <Jobs>
    <JobListDescriptor><JobId>one</JobId><Status>Complete</Status></JobListDescriptor>
    <JobListDescriptor><JobId>two</JobId><Status>Active</Status></JobListDescriptor>
  </Jobs>
</ListJobsResult>"#;
        let parsed: ListJobsResult = quick_xml::de::from_str(reference).unwrap();
        assert_eq!(parsed.next_token.as_deref(), Some("next"));
        assert_eq!(parsed.jobs.len(), 2);

        let guide = r#"<ListJobsResult>
  <Jobs>
    <Job><JobId>one</JobId><Status>Complete</Status><CreationTime>1761666548</CreationTime></Job>
  </Jobs>
</ListJobsResult>"#;
        let parsed: ListJobsResult = quick_xml::de::from_str(guide).unwrap();
        assert_eq!(parsed.jobs.len(), 1);
        assert_eq!(parsed.jobs[0].creation_time, Some(1761666548));

        let mixed = r#"<ListJobsResult>
  <Jobs>
    <JobListDescriptor><JobId>newer</JobId><CreationTime>200</CreationTime></JobListDescriptor>
    <Job><JobId>older</JobId><CreationTime>100</CreationTime></Job>
    <JobListDescriptor><JobId>oldest</JobId><CreationTime>50</CreationTime></JobListDescriptor>
  </Jobs>
</ListJobsResult>"#;
        let parsed: ListJobsResult = quick_xml::de::from_str(mixed).unwrap();
        let ids: Vec<Option<&str>> = parsed.jobs.iter().map(|j| j.job_id.as_deref()).collect();
        assert_eq!(ids, vec![Some("newer"), Some("older"), Some("oldest")]);
    }

    #[test]
    fn parses_empty_list_jobs() {
        let xml = "<ListJobsResult><Jobs/></ListJobsResult>";
        let parsed: ListJobsResult = quick_xml::de::from_str(xml).unwrap();
        assert!(parsed.jobs.is_empty());
    }

    #[test]
    fn query_parameters_serialize_in_sorted_order() {
        assert_eq!(
            crate::ser::to_string(&DescribeJobParams::new("id")).unwrap(),
            "batchJob&batchJobId=id"
        );
        assert_eq!(
            crate::ser::to_string(
                &ListJobsParams::new()
                    .batch_job_statuses("Complete")
                    .continuation_token("next")
                    .max_keys(10)
            )
            .unwrap(),
            "batchJob&batchJobStatuses=Complete&continuation-token=next&max-keys=10"
        );
        assert_eq!(
            crate::ser::to_string(&UpdateJobPriorityParams::new("id", 20)).unwrap(),
            "batchJobId=id&batchJobPriority&targetPriority=20"
        );
        assert_eq!(
            crate::ser::to_string(
                &UpdateJobStatusParams::new("id", RequestedJobStatus::Cancelled)
                    .status_update_reason("reason")
            )
            .unwrap(),
            "batchJobId=id&batchJobStatus&requestedJobStatus=Cancelled&statusUpdateReason=reason"
        );
    }
}
