//! XML models for AI VibeFlow DataPipeline configuration.
//!
//! The same [`DataPipelineConfiguration`] type is used for the `Put` request
//! body and the `Get`/`List` response bodies. Fields that only appear in
//! responses (name, role, status, phase, create time) are skipped while
//! serializing, because Put carries the name and role in the query string.
//!
//! Official documents:
//! - <https://help.aliyun.com/zh/oss/developer-reference/putdatapipelineconfiguration>
//! - <https://help.aliyun.com/zh/oss/developer-reference/getdatapipelineconfiguration>
//! - <https://help.aliyun.com/zh/oss/developer-reference/listdatapipelineconfigurations>

use serde::{Deserialize, Serialize};
use serde_with::skip_serializing_none;

/// Root `<DataPipelineConfiguration>` element.
///
/// The embedding (`DataPipelineEmbeddingConfiguration`) and AI VibeStudio
/// (`DataPipelineDataProcessConfiguration`) modes are mutually exclusive on
/// the wire. They are represented as separate optional fields because the XML
/// schema uses sibling elements rather than a tagged union.
#[skip_serializing_none]
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename = "DataPipelineConfiguration", rename_all = "PascalCase")]
pub struct DataPipelineConfiguration {
    /// Response-only. The name is passed as the `dataPipelineName` query
    /// parameter on Put.
    #[serialize_always]
    #[serde(default, skip_serializing)]
    pub data_pipeline_name: Option<String>,
    /// Rule description, at most 200 characters.
    pub data_pipeline_description: Option<String>,
    /// Response-only. The role is passed as the `role` query parameter on Put.
    #[serialize_always]
    #[serde(default, skip_serializing)]
    pub data_pipeline_role: Option<String>,
    /// Response-only: `Ready`, `Running`, `Failed`, `Paused`, or `Succeeded`.
    #[serialize_always]
    #[serde(default, skip_serializing)]
    pub status: Option<String>,
    /// Response-only: `FullScanning`, `IncrementalScanning`, or `Deleting`.
    #[serialize_always]
    #[serde(default, skip_serializing)]
    pub phase: Option<String>,
    /// `standard` for AI VibeStudio mode; omitted for Bailian embedding mode.
    pub model_tier: Option<String>,
    /// Data sources. The service currently supports one entry; each entry is
    /// serialized as its own `<Sources>` wrapper.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sources: Vec<DataPipelineSource>,
    /// Bailian embedding mode configuration.
    pub data_pipeline_embedding_configuration: Option<DataPipelineEmbeddingConfiguration>,
    /// AI VibeStudio data-process mode configuration.
    pub data_pipeline_data_process_configuration: Option<DataPipelineDataProcessConfiguration>,
    /// Vector output configuration.
    pub destination: Option<DataPipelineDestination>,
    /// Error handling configuration.
    pub data_pipeline_error: Option<DataPipelineError>,
    /// Response-only RFC3339Nano creation time.
    #[serialize_always]
    #[serde(default, skip_serializing)]
    pub create_time: Option<String>,
}

/// `<Sources>` container. The service currently permits one source only.
#[skip_serializing_none]
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct DataPipelineSource {
    /// Source general-purpose bucket name.
    #[serde(default)]
    pub input_bucket: String,
    /// `Historical`, `Incremental`, or `All`.
    #[serde(default)]
    pub input_data_scope: String,
    /// Keep vectors when the source object is deleted. Default false.
    pub ignore_delete: Option<bool>,
    /// Object filtering rules.
    pub filter_configuration: Option<DataPipelineSourceFilterConfiguration>,
}

/// `<FilterConfiguration>` container.
#[skip_serializing_none]
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct DataPipelineSourceFilterConfiguration {
    /// Object key prefixes to process.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub prefix_set: Vec<String>,
    /// Media types: `text`/`image`/`video` for Bailian, or
    /// `document`/`image`/`video` for AI VibeStudio.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub object_media_types: Vec<String>,
}

/// `<DataPipelineEmbeddingConfiguration>` (Bailian mode).
#[skip_serializing_none]
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct DataPipelineEmbeddingConfiguration {
    /// Currently only `bailian`.
    #[serde(default)]
    pub embedding_provider: String,
    /// Bailian API key. Responses return a masked value.
    #[serde(default)]
    pub api_key: String,
    /// Bailian embedding model name.
    #[serde(default)]
    pub model: String,
    /// Video sampling frame rate in (0, 1]. Default 1.0.
    #[serde(rename = "FPS")]
    pub fps: Option<f64>,
}

/// `<DataPipelineDataProcessConfiguration>` (AI VibeStudio mode).
#[skip_serializing_none]
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct DataPipelineDataProcessConfiguration {
    /// `fast` or `balanced`.
    #[serde(default)]
    pub search_mode: String,
    /// Prompt and video snapshot settings.
    pub insights: Option<DataPipelineInsights>,
}

/// `<Insights>` container.
#[skip_serializing_none]
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct DataPipelineInsights {
    pub image: Option<DataPipelineInsightsImage>,
    pub video: Option<DataPipelineInsightsVideo>,
}

/// `<Image>` insight configuration.
#[skip_serializing_none]
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct DataPipelineInsightsImage {
    pub caption: Option<DataPipelineInsightsCaption>,
}

/// `<Video>` insight configuration.
#[skip_serializing_none]
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct DataPipelineInsightsVideo {
    pub caption: Option<DataPipelineInsightsCaption>,
    pub frame_embedding: Option<DataPipelineInsightsFrameEmbedding>,
}

/// `<Caption>` container.
#[skip_serializing_none]
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct DataPipelineInsightsCaption {
    /// Caption prompt, at most 5000 Unicode code points.
    pub prompt: Option<String>,
}

/// `<FrameEmbedding>` container.
#[skip_serializing_none]
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct DataPipelineInsightsFrameEmbedding {
    pub snapshot: Option<DataPipelineInsightsSnapshot>,
}

/// `<Snapshot>` container.
#[skip_serializing_none]
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct DataPipelineInsightsSnapshot {
    /// `interval` or `dhash`.
    pub mode: Option<String>,
    /// Seconds between frames for `interval` mode, in [0.001, 600].
    pub interval: Option<f64>,
    /// Frame count for `dhash` mode, in [1, 100].
    pub number: Option<u32>,
}

/// `<Destination>` container.
///
/// Bailian mode uses `vector_bucket_name`, `vector_index_names`, and
/// `vector_key_prefix`. AI VibeStudio mode uses the five media-type
/// containers instead. The service rejects mixing the two layouts.
#[skip_serializing_none]
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct DataPipelineDestination {
    #[serde(rename = "ImageEmbedding")]
    pub image_embedding: Option<DataPipelineVectorDestination>,
    #[serde(rename = "ImageTextEmbedding")]
    pub image_text_embedding: Option<DataPipelineVectorDestination>,
    #[serde(rename = "VideoFrameEmbedding")]
    pub video_frame_embedding: Option<DataPipelineVectorDestination>,
    #[serde(rename = "VideoTextEmbedding")]
    pub video_text_embedding: Option<DataPipelineVectorDestination>,
    #[serde(rename = "DocumentChunkEmbedding")]
    pub document_chunk_embedding: Option<DataPipelineVectorDestination>,
    /// Bailian mode: vector bucket that stores the embeddings.
    pub vector_bucket_name: Option<String>,
    /// Bailian mode: vector index names. Currently exactly one.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub vector_index_names: Vec<String>,
    /// Bailian mode: prefix prepended to the object key when building the
    /// vector key.
    pub vector_key_prefix: Option<String>,
    /// Source object tags copied into vector metadata.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub object_tag_to_metadata: Vec<String>,
    /// Source user metadata keys copied into vector metadata.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub usermeta_to_metadata: Vec<String>,
}

/// One media-type destination container inside `<Destination>`.
#[skip_serializing_none]
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct DataPipelineVectorDestination {
    /// Vector bucket name.
    #[serde(default)]
    pub bucket: String,
    /// Existing vector index name.
    #[serde(default)]
    pub index_name: String,
    /// Vector key prefix; up to 925 Unicode characters.
    pub prefix: Option<String>,
}

/// `<DataPipelineError>` container.
#[skip_serializing_none]
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct DataPipelineError {
    /// `ignore`, `ignoreAndRecord`, or `abort`.
    #[serde(default)]
    pub error_mode: String,
    /// Required for `ignoreAndRecord`; must differ from the source bucket.
    pub error_bucket: Option<String>,
    pub error_prefix: Option<String>,
}
