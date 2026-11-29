//! Lance table maintenance operations for OSS Tables.
//!
//! These are OSS REST resource APIs, not an implementation of the
//! independent Lance REST Namespace specification. All eight operations are
//! asynchronous maintenance tasks scoped to a Lance table, identified on the
//! wire as `namespace$table_name`. The Table Bucket is taken from the request
//! Host, so the Table Bucket ARN is used for routing and signing but is not
//! part of the URI.
//!
//! Official documents:
//! - <https://help.aliyun.com/zh/oss/developer-reference/lance-table-maintenance>
//! - <https://help.aliyun.com/zh/oss/developer-reference/submit-lance-table-compact-task>
//! - <https://help.aliyun.com/zh/oss/developer-reference/submit-lance-table-scalar-index-task>
//! - <https://help.aliyun.com/zh/oss/developer-reference/submit-lance-table-vector-index-task>
//! - <https://help.aliyun.com/zh/oss/developer-reference/submit-lance-table-optimize-indices-task>
//! - <https://help.aliyun.com/zh/oss/developer-reference/submit-lance-table-cleanup-task>
//! - <https://help.aliyun.com/zh/oss/developer-reference/get-lance-task-status>
//! - <https://help.aliyun.com/zh/oss/developer-reference/list-lance-tasks>
//! - <https://help.aliyun.com/zh/oss/developer-reference/delete-lance-task>

use std::future::Future;
use std::marker::PhantomData;

use http::Method;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_with::skip_serializing_none;

use crate::Client;
use crate::error::Result;
use crate::response::{EmptyResponseProcessor, ResponseProcessor};

/// Type of a Lance maintenance task.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum LanceTaskType {
    /// Data-file compaction (`lance_compact`).
    #[serde(rename = "lance_compact")]
    Compact,
    /// Scalar index creation (`lance_scalar_index`).
    #[serde(rename = "lance_scalar_index")]
    ScalarIndex,
    /// Vector index creation (`lance_vector_index`).
    #[serde(rename = "lance_vector_index")]
    VectorIndex,
    /// Index optimization (`lance_optimize_indices`).
    #[serde(rename = "lance_optimize_indices")]
    OptimizeIndices,
    /// Historical-version cleanup (`lance_cleanup`).
    #[serde(rename = "lance_cleanup")]
    Cleanup,
    /// Forward-compatibility escape hatch.
    #[serde(untagged)]
    Other(String),
}

/// State of a Lance maintenance task.
///
/// The service transparently passes through unknown future states; they are
/// preserved in [`LanceTaskStatus::Other`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LanceTaskStatus {
    /// Persisted and waiting to run.
    Submitted,
    /// Running.
    Running,
    /// Terminal: succeeded.
    Completed,
    /// Terminal: failed.
    Failed,
    /// Forward-compatibility escape hatch.
    #[serde(untagged)]
    Other(String),
}

/// Compaction mode accepted by `SubmitLanceTableCompactTask`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LanceCompactionMode {
    /// Re-encode data files.
    Reencode,
    /// Try binary copy, falling back to re-encoding.
    TryBinaryCopy,
    /// Require binary copy.
    ForceBinaryCopy,
    /// Forward-compatibility escape hatch.
    #[serde(untagged)]
    Other(String),
}

/// Scalar index type accepted by `SubmitLanceTableScalarIndexTask`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum LanceScalarIndexType {
    /// B-tree index (`BTREE`).
    #[serde(rename = "BTREE")]
    BTree,
    /// Full-text search index (`FTS`).
    #[serde(rename = "FTS")]
    Fts,
    /// Inverted index (`INVERTED`).
    #[serde(rename = "INVERTED")]
    Inverted,
    /// Forward-compatibility escape hatch.
    #[serde(untagged)]
    Other(String),
}

/// Vector index type accepted by `SubmitLanceTableVectorIndexTask`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum LanceVectorIndexType {
    /// IVF_FLAT.
    IvfFlat,
    /// IVF_PQ.
    IvfPq,
    /// IVF_SQ.
    IvfSq,
    /// IVF_HNSW_FLAT.
    IvfHnswFlat,
    /// IVF_HNSW_PQ.
    IvfHnswPq,
    /// IVF_HNSW_SQ.
    IvfHnswSq,
    /// IVF_RQ.
    IvfRq,
    /// Forward-compatibility escape hatch.
    #[serde(untagged)]
    Other(String),
}

/// Distance metric accepted by `SubmitLanceTableVectorIndexTask`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LanceVectorMetric {
    /// Euclidean distance.
    L2,
    /// Cosine distance.
    Cosine,
    /// Dot-product distance.
    Dot,
    /// Hamming distance.
    Hamming,
    /// Forward-compatibility escape hatch.
    #[serde(untagged)]
    Other(String),
}

/// Persisted parameters of a Lance maintenance task.
///
/// The service fills in defaults and may add task-specific fields. The common
/// documented fields are typed; any additional fields round-trip through
/// [`LanceTaskParams::extra`].
#[skip_serializing_none]
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct LanceTaskParams {
    /// Target rows per fragment after compaction.
    pub target_rows_per_fragment: Option<i64>,
    /// Whether to materialize deletion markers into data files.
    pub materialize_deletions: Option<bool>,
    /// Deleted-row ratio that triggers a rewrite when deletions are
    /// materialized.
    pub materialize_deletions_threshold: Option<f64>,
    /// Maximum rows per row group.
    pub max_rows_per_group: Option<i64>,
    /// Soft maximum size of a compacted file.
    pub max_bytes_per_file: Option<i64>,
    /// Compaction mode.
    pub compaction_mode: Option<LanceCompactionMode>,
    /// Column indexed by a scalar or vector index task.
    pub column: Option<String>,
    /// Index type of a scalar or vector index task.
    pub index_type: Option<String>,
    /// Vector distance metric.
    pub metric: Option<LanceVectorMetric>,
    /// Index name.
    pub name: Option<String>,
    /// Whether an existing index with the same name may be replaced.
    pub replace: Option<bool>,
    /// Optional fragment ids for scalar index creation.
    pub fragment_ids: Option<Vec<i64>>,
    /// Sampling rate for vector index creation.
    pub sample_rate: Option<i64>,
    /// Index names targeted by an optimize-indices task.
    pub indices: Option<Vec<String>>,
    /// Number of indices to merge.
    pub num_indices_to_merge: Option<i64>,
    /// Age threshold for cleanup, for example `7d` or `168h`.
    pub older_than: Option<String>,
    /// Number of most recent versions to retain during cleanup.
    pub retain_versions: Option<i64>,
    /// Whether to delete unverified files during cleanup.
    pub delete_unverified: Option<bool>,
    /// Whether to fail cleanup when tagged old versions exist.
    pub error_if_tagged_old_versions: Option<bool>,
    /// Additional task-specific parameters preserved from the service.
    #[serde(flatten)]
    pub extra: serde_json::Map<String, serde_json::Value>,
}

/// One Lance maintenance task.
#[skip_serializing_none]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LanceTaskInfo {
    /// Task id returned by a submit operation.
    pub task_id: String,
    /// Task type.
    pub task_type: LanceTaskType,
    /// Persisted parameters, including service-filled defaults.
    #[serde(default)]
    pub params: LanceTaskParams,
    /// Current state.
    pub status: LanceTaskStatus,
    /// Creation time in ISO 8601 format.
    #[serde(default)]
    pub created_at: String,
    /// Start time, or the empty string before the task starts.
    #[serde(default)]
    pub started_at: String,
    /// Time the task entered a terminal state, or the empty string while it
    /// is still active.
    #[serde(default)]
    pub completed_at: String,
    /// Task-specific result. Initially `{}`; its structure depends on the
    /// task type.
    #[serde(default)]
    pub result: serde_json::Value,
    /// Error object for a failed task, or `null` for other states.
    #[serde(default)]
    pub error: Option<serde_json::Value>,
}

/// Response body shared by all five `SubmitLanceTable*Task` operations.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LanceSubmitTaskResult {
    /// Newly created task id.
    pub task_id: String,
    /// Initial state, normally `submitted`.
    pub status: LanceTaskStatus,
    /// Server-side table id from the `x-oss-table-id` response header.
    #[serde(skip)]
    pub table_id: Option<String>,
}

/// Response body of `GetLanceTaskStatus`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GetLanceTaskStatusResult {
    /// The requested task.
    pub task_info: LanceTaskInfo,
    /// Server-side table id from the `x-oss-table-id` response header.
    #[serde(skip)]
    pub table_id: Option<String>,
}

/// Response body of `ListLanceTasks`.
#[skip_serializing_none]
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ListLanceTasksResult {
    /// Tasks in the current page.
    #[serde(default)]
    pub tasks: Vec<LanceTaskInfo>,
    /// Continuation marker for the next page; empty on the last page.
    #[serde(default)]
    pub next_marker: String,
    /// Whether more tasks are available.
    #[serde(default)]
    pub is_truncated: bool,
    /// Server-side table id from the `x-oss-table-id` response header.
    #[serde(skip)]
    pub table_id: Option<String>,
}

/// Result of `DeleteLanceTask` (HTTP 204, no body).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeleteLanceTaskResult {
    /// Server-side table id from the `x-oss-table-id` response header.
    #[serde(skip)]
    pub table_id: Option<String>,
}

/// Request body of `SubmitLanceTableCompactTask`.
#[skip_serializing_none]
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct LanceCompactTaskParams {
    /// Target rows per fragment after compaction. Defaults to 1048576 and
    /// must be greater than zero.
    pub target_rows_per_fragment: Option<i64>,
    /// Whether to materialize deletion markers into data files. Defaults to
    /// `true`.
    pub materialize_deletions: Option<bool>,
    /// Deleted-row ratio above which a fragment is rewritten when deletions
    /// are materialized. Defaults to `0.1`.
    pub materialize_deletions_threshold: Option<f64>,
    /// Maximum rows per row group. Defaults to 1024 and must be greater than
    /// zero.
    pub max_rows_per_group: Option<i64>,
    /// Soft maximum size of a compacted file in bytes. `0` leaves the system
    /// default (90 GiB).
    pub max_bytes_per_file: Option<i64>,
    /// Compaction mode. Omitted means the server default.
    pub compaction_mode: Option<LanceCompactionMode>,
}

impl LanceCompactTaskParams {
    /// Create an empty parameter set; the service fills in all defaults.
    pub fn new() -> Self {
        Self::default()
    }

    /// Set the target rows per fragment.
    pub fn target_rows_per_fragment(mut self, value: i64) -> Self {
        self.target_rows_per_fragment = Some(value);
        self
    }

    /// Set whether deletion markers are materialized.
    pub fn materialize_deletions(mut self, value: bool) -> Self {
        self.materialize_deletions = Some(value);
        self
    }

    /// Set the deleted-row ratio threshold.
    pub fn materialize_deletions_threshold(mut self, value: f64) -> Self {
        self.materialize_deletions_threshold = Some(value);
        self
    }

    /// Set the maximum rows per row group.
    pub fn max_rows_per_group(mut self, value: i64) -> Self {
        self.max_rows_per_group = Some(value);
        self
    }

    /// Set the soft maximum compacted file size in bytes.
    pub fn max_bytes_per_file(mut self, value: i64) -> Self {
        self.max_bytes_per_file = Some(value);
        self
    }

    /// Set the compaction mode.
    pub fn compaction_mode(mut self, value: LanceCompactionMode) -> Self {
        self.compaction_mode = Some(value);
        self
    }
}

/// Request body of `SubmitLanceTableScalarIndexTask`.
#[skip_serializing_none]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LanceScalarIndexTaskParams {
    /// Column to index. Must be non-empty.
    pub column: String,
    /// Index type.
    pub index_type: LanceScalarIndexType,
    /// Index name. Generated as `{column}_idx` when omitted or empty.
    pub name: Option<String>,
    /// Reserved; the service currently accepts `false` only.
    pub replace: Option<bool>,
    /// Optional fragment ids to index.
    pub fragment_ids: Option<Vec<i64>>,
}

impl LanceScalarIndexTaskParams {
    /// Create a scalar-index task for a column and index type.
    pub fn new(column: impl Into<String>, index_type: LanceScalarIndexType) -> Self {
        Self {
            column: column.into(),
            index_type,
            name: None,
            replace: None,
            fragment_ids: None,
        }
    }

    /// Set the index name.
    pub fn name(mut self, name: impl Into<String>) -> Self {
        self.name = Some(name.into());
        self
    }

    /// Set the `replace` flag.
    pub fn replace(mut self, replace: bool) -> Self {
        self.replace = Some(replace);
        self
    }

    /// Restrict indexing to specific fragment ids.
    pub fn fragment_ids(mut self, fragment_ids: Vec<i64>) -> Self {
        self.fragment_ids = Some(fragment_ids);
        self
    }
}

/// Request body of `SubmitLanceTableVectorIndexTask`.
#[skip_serializing_none]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LanceVectorIndexTaskParams {
    /// Vector column to index. Must be non-empty.
    pub column: String,
    /// Index type. Defaults to `IVF_PQ`.
    pub index_type: Option<LanceVectorIndexType>,
    /// Distance metric. Defaults to `l2`.
    pub metric: Option<LanceVectorMetric>,
    /// Index name. Generated as `{column}_idx` when omitted or empty.
    pub name: Option<String>,
    /// Whether to replace an existing index with the same name. Defaults to
    /// `true`.
    pub replace: Option<bool>,
    /// Sampling rate. Defaults to 256 and must be greater than zero.
    pub sample_rate: Option<i64>,
}

impl LanceVectorIndexTaskParams {
    /// Create a vector-index task for a column.
    pub fn new(column: impl Into<String>) -> Self {
        Self {
            column: column.into(),
            index_type: None,
            metric: None,
            name: None,
            replace: None,
            sample_rate: None,
        }
    }

    /// Set the index type.
    pub fn index_type(mut self, index_type: LanceVectorIndexType) -> Self {
        self.index_type = Some(index_type);
        self
    }

    /// Set the distance metric.
    pub fn metric(mut self, metric: LanceVectorMetric) -> Self {
        self.metric = Some(metric);
        self
    }

    /// Set the index name.
    pub fn name(mut self, name: impl Into<String>) -> Self {
        self.name = Some(name.into());
        self
    }

    /// Set the `replace` flag.
    pub fn replace(mut self, replace: bool) -> Self {
        self.replace = Some(replace);
        self
    }

    /// Set the sampling rate.
    pub fn sample_rate(mut self, sample_rate: i64) -> Self {
        self.sample_rate = Some(sample_rate);
        self
    }
}

/// Request body of `SubmitLanceTableOptimizeIndicesTask`.
#[skip_serializing_none]
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LanceOptimizeIndicesTaskParams {
    /// Index names to optimize. An empty or absent list optimizes all
    /// user-created scalar and vector indices.
    pub indices: Option<Vec<String>>,
    /// Number of indices to merge. Defaults to 1; `0` is allowed.
    pub num_indices_to_merge: Option<i64>,
}

impl LanceOptimizeIndicesTaskParams {
    /// Create an empty parameter set; all indices are optimized.
    pub fn new() -> Self {
        Self::default()
    }

    /// Restrict optimization to specific index names.
    pub fn indices(mut self, indices: Vec<String>) -> Self {
        self.indices = Some(indices);
        self
    }

    /// Set the number of indices to merge.
    pub fn num_indices_to_merge(mut self, value: i64) -> Self {
        self.num_indices_to_merge = Some(value);
        self
    }
}

/// Request body of `SubmitLanceTableCleanupTask`.
///
/// At least one of `older_than` (non-empty) and `retain_versions` (greater
/// than zero) must be supplied; the service rejects an empty request.
#[skip_serializing_none]
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LanceCleanupTaskParams {
    /// Age threshold, for example `7d`, `168h`, `30m` or `45s`.
    pub older_than: Option<String>,
    /// Number of most recent versions to retain.
    pub retain_versions: Option<i64>,
    /// Reserved; the service currently accepts `false` only.
    pub delete_unverified: Option<bool>,
    /// Reserved; the service currently accepts `false` only.
    pub error_if_tagged_old_versions: Option<bool>,
}

impl LanceCleanupTaskParams {
    /// Create an empty cleanup request.
    pub fn new() -> Self {
        Self::default()
    }

    /// Set the age threshold.
    pub fn older_than(mut self, older_than: impl Into<String>) -> Self {
        self.older_than = Some(older_than.into());
        self
    }

    /// Set the number of versions to retain.
    pub fn retain_versions(mut self, retain_versions: i64) -> Self {
        self.retain_versions = Some(retain_versions);
        self
    }

    /// Set the `delete_unverified` flag.
    pub fn delete_unverified(mut self, delete_unverified: bool) -> Self {
        self.delete_unverified = Some(delete_unverified);
        self
    }

    /// Set the `error_if_tagged_old_versions` flag.
    pub fn error_if_tagged_old_versions(mut self, value: bool) -> Self {
        self.error_if_tagged_old_versions = Some(value);
        self
    }
}

/// Query parameters of `ListLanceTasks`.
#[skip_serializing_none]
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ListLanceTasksParams {
    /// Task type to list. Exactly one type can be listed per request.
    pub task_type: LanceTaskType,
    /// Page size in the range 1-1000. The service default is 100.
    pub max_results: Option<u32>,
    /// Opaque continuation marker from a previous response.
    pub marker: Option<String>,
    /// Table-identifier delimiter. The service default is `$`.
    pub delimiter: Option<String>,
}

impl ListLanceTasksParams {
    /// List tasks of one type with service-default pagination.
    pub fn new(task_type: LanceTaskType) -> Self {
        Self {
            task_type,
            max_results: None,
            marker: None,
            delimiter: None,
        }
    }

    /// Set the page size (1-1000).
    pub fn max_results(mut self, max_results: u32) -> Self {
        self.max_results = Some(max_results);
        self
    }

    /// Continue from a previous `next_marker`.
    pub fn marker(mut self, marker: impl Into<String>) -> Self {
        self.marker = Some(marker.into());
        self
    }

    /// Set a custom table-identifier delimiter.
    pub fn delimiter(mut self, delimiter: impl Into<String>) -> Self {
        self.delimiter = Some(delimiter.into());
        self
    }
}

#[skip_serializing_none]
#[derive(Serialize)]
struct LanceDelimiterQuery<'a> {
    delimiter: Option<&'a str>,
}

trait TableIdAware {
    fn set_table_id(&mut self, table_id: Option<String>);
}

impl TableIdAware for LanceSubmitTaskResult {
    fn set_table_id(&mut self, table_id: Option<String>) {
        self.table_id = table_id;
    }
}

impl TableIdAware for GetLanceTaskStatusResult {
    fn set_table_id(&mut self, table_id: Option<String>) {
        self.table_id = table_id;
    }
}

impl TableIdAware for ListLanceTasksResult {
    fn set_table_id(&mut self, table_id: Option<String>) {
        self.table_id = table_id;
    }
}

struct LanceJsonResponse<T>(PhantomData<T>);

impl<T> ResponseProcessor for LanceJsonResponse<T>
where
    T: DeserializeOwned + TableIdAware,
{
    type Output = T;

    async fn from_response(resp: reqwest::Response) -> Result<Self::Output> {
        if !resp.status().is_success() {
            // Delegate to the shared OSS Tables error decoder (which knows the
            // Lance {error, code, detail, instance} shape).
            EmptyResponseProcessor::from_response(resp).await?;
            unreachable!("non-success responses are rejected by EmptyResponseProcessor");
        }
        let table_id = resp
            .headers()
            .get("x-oss-table-id")
            .and_then(|value| value.to_str().ok())
            .map(ToOwned::to_owned);
        let mut output = resp.json::<T>().await?;
        output.set_table_id(table_id);
        Ok(output)
    }
}

struct LanceEmptyResponse;

impl ResponseProcessor for LanceEmptyResponse {
    type Output = DeleteLanceTaskResult;

    async fn from_response(resp: reqwest::Response) -> Result<Self::Output> {
        if !resp.status().is_success() {
            EmptyResponseProcessor::from_response(resp).await?;
            unreachable!("non-success responses are rejected by EmptyResponseProcessor");
        }
        let table_id = resp
            .headers()
            .get("x-oss-table-id")
            .and_then(|value| value.to_str().ok())
            .map(ToOwned::to_owned);
        Ok(DeleteLanceTaskResult { table_id })
    }
}

/// Operations for Lance table maintenance.
///
/// Lance maintenance APIs use the `/lance/oss/v1` prefix and identify the
/// table as `namespace$table_name`. Every call is routed to the Table Bucket's
/// third-level domain; `table_bucket_arn` supplies that identity and the
/// signing scope. `delimiter` overrides the default `$` separator.
pub trait LanceTableMaintenanceOperations {
    /// Submit a compaction task
    /// (`POST /lance/oss/v1/table/{id}/compact`).
    ///
    /// An empty body and `{}` are both accepted; pass `None` for the service
    /// defaults.
    ///
    /// Official document: <https://help.aliyun.com/zh/oss/developer-reference/submit-lance-table-compact-task>
    fn submit_lance_table_compact_task(
        &self,
        table_bucket_arn: &str,
        table_id: &str,
        params: Option<LanceCompactTaskParams>,
        delimiter: Option<&str>,
    ) -> impl Future<Output = Result<LanceSubmitTaskResult>>;

    /// Submit a scalar index creation task
    /// (`POST /lance/oss/v1/table/{id}/create_scalar_index`).
    ///
    /// Official document: <https://help.aliyun.com/zh/oss/developer-reference/submit-lance-table-scalar-index-task>
    fn submit_lance_table_scalar_index_task(
        &self,
        table_bucket_arn: &str,
        table_id: &str,
        params: LanceScalarIndexTaskParams,
        delimiter: Option<&str>,
    ) -> impl Future<Output = Result<LanceSubmitTaskResult>>;

    /// Submit a vector index creation task
    /// (`POST /lance/oss/v1/table/{id}/create_vector_index`).
    ///
    /// Official document: <https://help.aliyun.com/zh/oss/developer-reference/submit-lance-table-vector-index-task>
    fn submit_lance_table_vector_index_task(
        &self,
        table_bucket_arn: &str,
        table_id: &str,
        params: LanceVectorIndexTaskParams,
        delimiter: Option<&str>,
    ) -> impl Future<Output = Result<LanceSubmitTaskResult>>;

    /// Submit an index optimization task
    /// (`POST /lance/oss/v1/table/{id}/optimize_indices`).
    ///
    /// An empty body and `{}` are both accepted; pass `None` to optimize all
    /// indices with service defaults.
    ///
    /// Official document: <https://help.aliyun.com/zh/oss/developer-reference/submit-lance-table-optimize-indices-task>
    fn submit_lance_table_optimize_indices_task(
        &self,
        table_bucket_arn: &str,
        table_id: &str,
        params: Option<LanceOptimizeIndicesTaskParams>,
        delimiter: Option<&str>,
    ) -> impl Future<Output = Result<LanceSubmitTaskResult>>;

    /// Submit a historical-version cleanup task
    /// (`POST /lance/oss/v1/table/{id}/cleanup`).
    ///
    /// The body must contain at least one cleanup condition.
    ///
    /// Official document: <https://help.aliyun.com/zh/oss/developer-reference/submit-lance-table-cleanup-task>
    fn submit_lance_table_cleanup_task(
        &self,
        table_bucket_arn: &str,
        table_id: &str,
        params: LanceCleanupTaskParams,
        delimiter: Option<&str>,
    ) -> impl Future<Output = Result<LanceSubmitTaskResult>>;

    /// Get one maintenance task
    /// (`GET /lance/oss/v1/table/{id}/tasks/{task_id}`).
    ///
    /// A failed task is still a successful HTTP response with
    /// `status = failed` and an `error` object in the body.
    ///
    /// Official document: <https://help.aliyun.com/zh/oss/developer-reference/get-lance-task-status>
    fn get_lance_task_status(
        &self,
        table_bucket_arn: &str,
        table_id: &str,
        task_id: &str,
        delimiter: Option<&str>,
    ) -> impl Future<Output = Result<GetLanceTaskStatusResult>>;

    /// List maintenance tasks of one type, newest first
    /// (`GET /lance/oss/v1/table/{id}/tasks`).
    ///
    /// Use [`ListLanceTasksResult::next_marker`] as
    /// [`ListLanceTasksParams::marker`] to fetch the next page.
    ///
    /// Official document: <https://help.aliyun.com/zh/oss/developer-reference/list-lance-tasks>
    fn list_lance_tasks(
        &self,
        table_bucket_arn: &str,
        table_id: &str,
        params: ListLanceTasksParams,
    ) -> impl Future<Output = Result<ListLanceTasksResult>>;

    /// Delete the record of a terminal task
    /// (`DELETE /lance/oss/v1/table/{id}/tasks/{task_id}`).
    ///
    /// Only `completed` and `failed` tasks can be deleted. This does not
    /// cancel a running task and does not roll back data changes already
    /// performed by the task.
    ///
    /// Official document: <https://help.aliyun.com/zh/oss/developer-reference/delete-lance-task>
    fn delete_lance_task(
        &self,
        table_bucket_arn: &str,
        table_id: &str,
        task_id: &str,
        delimiter: Option<&str>,
    ) -> impl Future<Output = Result<DeleteLanceTaskResult>>;
}

impl LanceTableMaintenanceOperations for Client {
    async fn submit_lance_table_compact_task(
        &self,
        table_bucket_arn: &str,
        table_id: &str,
        params: Option<LanceCompactTaskParams>,
        delimiter: Option<&str>,
    ) -> Result<LanceSubmitTaskResult> {
        let params = params.unwrap_or_default();
        let query = LanceDelimiterQuery { delimiter };
        super::send::<LanceJsonResponse<LanceSubmitTaskResult>, _, _>(
            self,
            Method::POST,
            Some(table_bucket_arn),
            &["lance", "oss", "v1", "table", table_id, "compact"],
            Some(&query),
            Some(&params),
        )
        .await
    }

    async fn submit_lance_table_scalar_index_task(
        &self,
        table_bucket_arn: &str,
        table_id: &str,
        params: LanceScalarIndexTaskParams,
        delimiter: Option<&str>,
    ) -> Result<LanceSubmitTaskResult> {
        let query = LanceDelimiterQuery { delimiter };
        super::send::<LanceJsonResponse<LanceSubmitTaskResult>, _, _>(
            self,
            Method::POST,
            Some(table_bucket_arn),
            &["lance", "oss", "v1", "table", table_id, "create_scalar_index"],
            Some(&query),
            Some(&params),
        )
        .await
    }

    async fn submit_lance_table_vector_index_task(
        &self,
        table_bucket_arn: &str,
        table_id: &str,
        params: LanceVectorIndexTaskParams,
        delimiter: Option<&str>,
    ) -> Result<LanceSubmitTaskResult> {
        let query = LanceDelimiterQuery { delimiter };
        super::send::<LanceJsonResponse<LanceSubmitTaskResult>, _, _>(
            self,
            Method::POST,
            Some(table_bucket_arn),
            &["lance", "oss", "v1", "table", table_id, "create_vector_index"],
            Some(&query),
            Some(&params),
        )
        .await
    }

    async fn submit_lance_table_optimize_indices_task(
        &self,
        table_bucket_arn: &str,
        table_id: &str,
        params: Option<LanceOptimizeIndicesTaskParams>,
        delimiter: Option<&str>,
    ) -> Result<LanceSubmitTaskResult> {
        let params = params.unwrap_or_default();
        let query = LanceDelimiterQuery { delimiter };
        super::send::<LanceJsonResponse<LanceSubmitTaskResult>, _, _>(
            self,
            Method::POST,
            Some(table_bucket_arn),
            &["lance", "oss", "v1", "table", table_id, "optimize_indices"],
            Some(&query),
            Some(&params),
        )
        .await
    }

    async fn submit_lance_table_cleanup_task(
        &self,
        table_bucket_arn: &str,
        table_id: &str,
        params: LanceCleanupTaskParams,
        delimiter: Option<&str>,
    ) -> Result<LanceSubmitTaskResult> {
        let query = LanceDelimiterQuery { delimiter };
        super::send::<LanceJsonResponse<LanceSubmitTaskResult>, _, _>(
            self,
            Method::POST,
            Some(table_bucket_arn),
            &["lance", "oss", "v1", "table", table_id, "cleanup"],
            Some(&query),
            Some(&params),
        )
        .await
    }

    async fn get_lance_task_status(
        &self,
        table_bucket_arn: &str,
        table_id: &str,
        task_id: &str,
        delimiter: Option<&str>,
    ) -> Result<GetLanceTaskStatusResult> {
        let query = LanceDelimiterQuery { delimiter };
        super::send::<LanceJsonResponse<GetLanceTaskStatusResult>, _, ()>(
            self,
            Method::GET,
            Some(table_bucket_arn),
            &["lance", "oss", "v1", "table", table_id, "tasks", task_id],
            Some(&query),
            None,
        )
        .await
    }

    async fn list_lance_tasks(
        &self,
        table_bucket_arn: &str,
        table_id: &str,
        params: ListLanceTasksParams,
    ) -> Result<ListLanceTasksResult> {
        super::send::<LanceJsonResponse<ListLanceTasksResult>, _, ()>(
            self,
            Method::GET,
            Some(table_bucket_arn),
            &["lance", "oss", "v1", "table", table_id, "tasks"],
            Some(&params),
            None,
        )
        .await
    }

    async fn delete_lance_task(
        &self,
        table_bucket_arn: &str,
        table_id: &str,
        task_id: &str,
        delimiter: Option<&str>,
    ) -> Result<DeleteLanceTaskResult> {
        let query = LanceDelimiterQuery { delimiter };
        super::send::<LanceEmptyResponse, _, ()>(
            self,
            Method::DELETE,
            Some(table_bucket_arn),
            &["lance", "oss", "v1", "table", table_id, "tasks", task_id],
            Some(&query),
            None,
        )
        .await
    }
}
