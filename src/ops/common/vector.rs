//! Shared JSON types for Vector Bucket APIs.
//!
//! Vector Bucket operations live on a dedicated `oss-vectors.aliyuncs.com`
//! endpoint and exchange `application/json` payloads using camelCase field
//! names (except the bucket-info responses, which preserve PascalCase names
//! from the legacy OSS XML schema for compatibility).
//!
//! Official category index:
//! <https://www.alibabacloud.com/help/en/oss/developer-reference/apis-for-operations-on-vector-buckets/>

use std::collections::HashMap;

use serde::{Deserialize, Serialize};
use serde_with::skip_serializing_none;

/// Vector element data-type. Only `float32` is currently supported.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum VectorDataType {
    #[default]
    Float32,
}

crate::impl_string_enum_deserialize!(VectorDataType {
    "float32" => Float32,
});

/// Distance metric used by a vector index.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum VectorDistanceMetric {
    /// Euclidean (L2) distance. Default when not specified.
    Euclidean,
    /// Cosine distance.
    Cosine,
}

crate::impl_string_enum_deserialize!(VectorDistanceMetric {
    "euclidean" => Euclidean,
    "cosine" => Cosine,
});

impl Default for VectorDistanceMetric {
    fn default() -> Self {
        Self::Euclidean
    }
}

/// Lifecycle status of a vector index.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum VectorIndexStatus {
    Creating,
    Enable,
    Deleting,
    /// Forward-compatibility escape hatch for any status value the server may
    /// introduce in the future.
    #[serde(untagged)]
    Other(String),
}

crate::impl_string_enum_deserialize!(VectorIndexStatus {
    "creating" => Creating,
    "enable" => Enable,
    "deleting" => Deleting,
} other => Other);

/// Index mode returned by `GetVectorIndex` and `ListVectorIndexes`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum VectorIndexMode {
    Standard,
    Fusion,
    /// Forward-compatibility escape hatch for any mode the server may
    /// introduce in the future.
    #[serde(untagged)]
    Other(String),
}

crate::impl_string_enum_deserialize!(VectorIndexMode {
    "standard" => Standard,
    "fusion" => Fusion,
} other => Other);

/// Valid `fields[].type` values of a Fusion schema.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum FusionFieldType {
    Vector,
    Double,
    Long,
    Bool,
    String,
    Ip,
    #[serde(rename = "geoPoint")]
    GeoPoint,
}

crate::impl_string_enum_deserialize!(FusionFieldType {
    "vector" => Vector,
    "double" => Double,
    "long" => Long,
    "bool" => Bool,
    "string" => String,
    "ip" => Ip,
    "geoPoint" => GeoPoint,
});

/// Distance metric of a Fusion index vector field.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum FusionDistanceMetric {
    Euclidean,
    Cosine,
    Ip,
}

crate::impl_string_enum_deserialize!(FusionDistanceMetric {
    "euclidean" => Euclidean,
    "cosine" => Cosine,
    "ip" => Ip,
});

/// Text analyzer used by a tokenized `string` field.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum FusionAnalyzer {
    Standard,
    Split,
}

crate::impl_string_enum_deserialize!(FusionAnalyzer {
    "standard" => Standard,
    "split" => Split,
});

/// Parameters accepted by the `standard` and `split` analyzers.
#[skip_serializing_none]
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FusionAnalyzerParameters {
    /// Case sensitivity. Shared by both analyzers.
    pub case_sensitive: Option<bool>,
    /// Whether to split a digit/letter boundary. `standard` only.
    pub delimit_word: Option<bool>,
    /// Delimiter used by the `split` analyzer.
    pub delimiter: Option<String>,
}

impl<'de> Deserialize<'de> for FusionAnalyzerParameters {
    fn deserialize<D>(deserializer: D) -> std::result::Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Wire {
            case_sensitive: Option<bool>,
            delimit_word: Option<bool>,
            delimiter: Option<String>,
        }
        let wire = Wire::deserialize(crate::response::MapOnlyStructDeserializer(deserializer))?;
        Ok(Self {
            case_sensitive: wire.case_sensitive,
            delimit_word: wire.delimit_word,
            delimiter: wire.delimiter,
        })
    }
}

impl FusionAnalyzerParameters {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn case_sensitive(mut self, value: bool) -> Self {
        self.case_sensitive = Some(value);
        self
    }

    pub fn delimit_word(mut self, value: bool) -> Self {
        self.delimit_word = Some(value);
        self
    }

    pub fn delimiter(mut self, value: impl Into<String>) -> Self {
        self.delimiter = Some(value.into());
        self
    }
}

/// Text-search configuration of a `string` field.
#[skip_serializing_none]
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FusionTextSchema {
    pub enabled: Option<bool>,
    pub analyzer: Option<FusionAnalyzer>,
    pub analyzer_parameters: Option<FusionAnalyzerParameters>,
}

impl<'de> Deserialize<'de> for FusionTextSchema {
    fn deserialize<D>(deserializer: D) -> std::result::Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Wire {
            enabled: Option<bool>,
            analyzer: Option<FusionAnalyzer>,
            analyzer_parameters: Option<FusionAnalyzerParameters>,
        }
        let wire = Wire::deserialize(crate::response::MapOnlyStructDeserializer(deserializer))?;
        Ok(Self {
            enabled: wire.enabled,
            analyzer: wire.analyzer,
            analyzer_parameters: wire.analyzer_parameters,
        })
    }
}

impl FusionTextSchema {
    /// Create a tokenized text configuration for the given analyzer.
    pub fn enabled(analyzer: FusionAnalyzer) -> Self {
        Self {
            enabled: Some(true),
            analyzer: Some(analyzer),
            analyzer_parameters: None,
        }
    }

    pub fn analyzer_parameters(mut self, parameters: FusionAnalyzerParameters) -> Self {
        self.analyzer_parameters = Some(parameters);
        self
    }
}

/// One field of a Fusion index schema.
#[skip_serializing_none]
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FusionFieldSchema {
    pub name: String,
    #[serde(rename = "type")]
    pub field_type: FusionFieldType,
    /// Required when `field_type` is [`FusionFieldType::Vector`].
    pub data_type: Option<VectorDataType>,
    /// Required when `field_type` is [`FusionFieldType::Vector`].
    pub dimension: Option<u32>,
    /// Required when `field_type` is [`FusionFieldType::Vector`].
    pub distance_metric: Option<FusionDistanceMetric>,
    pub is_array: Option<bool>,
    pub is_partition_key: Option<bool>,
    pub exact_match: Option<bool>,
    pub text: Option<FusionTextSchema>,
}

impl<'de> Deserialize<'de> for FusionFieldSchema {
    fn deserialize<D>(deserializer: D) -> std::result::Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Wire {
            name: String,
            #[serde(rename = "type")]
            field_type: FusionFieldType,
            data_type: Option<VectorDataType>,
            dimension: Option<u32>,
            distance_metric: Option<FusionDistanceMetric>,
            is_array: Option<bool>,
            is_partition_key: Option<bool>,
            exact_match: Option<bool>,
            text: Option<FusionTextSchema>,
        }
        let wire = Wire::deserialize(crate::response::MapOnlyStructDeserializer(deserializer))?;
        Ok(Self {
            name: wire.name,
            field_type: wire.field_type,
            data_type: wire.data_type,
            dimension: wire.dimension,
            distance_metric: wire.distance_metric,
            is_array: wire.is_array,
            is_partition_key: wire.is_partition_key,
            exact_match: wire.exact_match,
            text: wire.text,
        })
    }
}

impl FusionFieldSchema {
    pub fn new(name: impl Into<String>, field_type: FusionFieldType) -> Self {
        Self {
            name: name.into(),
            field_type,
            data_type: None,
            dimension: None,
            distance_metric: None,
            is_array: None,
            is_partition_key: None,
            exact_match: None,
            text: None,
        }
    }

    /// Create a `vector` field with the required vector parameters.
    pub fn vector(name: impl Into<String>, dimension: u32, distance_metric: FusionDistanceMetric) -> Self {
        Self {
            name: name.into(),
            field_type: FusionFieldType::Vector,
            data_type: Some(VectorDataType::Float32),
            dimension: Some(dimension),
            distance_metric: Some(distance_metric),
            is_array: None,
            is_partition_key: None,
            exact_match: None,
            text: None,
        }
    }

    pub fn is_array(mut self, value: bool) -> Self {
        self.is_array = Some(value);
        self
    }

    pub fn is_partition_key(mut self, value: bool) -> Self {
        self.is_partition_key = Some(value);
        self
    }

    pub fn exact_match(mut self, value: bool) -> Self {
        self.exact_match = Some(value);
        self
    }

    pub fn text(mut self, text: FusionTextSchema) -> Self {
        self.text = Some(text);
        self
    }
}

/// `schemaConfiguration` of a Fusion index.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct FusionSchemaConfiguration {
    pub fields: Vec<FusionFieldSchema>,
}

impl<'de> Deserialize<'de> for FusionSchemaConfiguration {
    fn deserialize<D>(deserializer: D) -> std::result::Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        #[derive(Deserialize)]
        struct Wire {
            fields: Vec<FusionFieldSchema>,
        }
        let wire = Wire::deserialize(crate::response::MapOnlyStructDeserializer(deserializer))?;
        Ok(Self { fields: wire.fields })
    }
}

impl FusionSchemaConfiguration {
    pub fn new(fields: Vec<FusionFieldSchema>) -> Self {
        Self { fields }
    }
}

crate::map_only_json_struct! {
    /// Metadata block passed in `PutVectorIndex` and echoed back in
    /// `GetVectorIndex` / `ListVectorIndexes`.
    #[skip_serializing_none]
    #[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
    pub struct VectorIndexMetadata {
        /// Metadata keys that must not be used in query filters. At most 10 keys;
        /// each 1–63 bytes, alphanumerics + underscore, must start with a letter
        /// or underscore.
        #[serde(rename = "nonFilterableMetadataKeys")]
        pub non_filterable_metadata_keys: Option<Vec<String>>,
    }
}

crate::map_only_json_struct! {
    /// One vector index, as returned by `GetVectorIndex` (nested under `index`)
    /// and `ListVectorIndexes` (each element of `indexes`).
    #[skip_serializing_none]
    #[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
    pub struct VectorIndexInfo {
        /// Index name. `GetVectorIndex` may omit this field; `ListVectorIndexes`
        /// always sets it.
        #[serde(rename = "indexName")]
        pub index_name: Option<String>,
        /// ARN of the vector bucket that contains the index.
        #[serde(rename = "bucketArn")]
        pub bucket_arn: Option<String>,
        /// Deprecated bucket name returned by older responses.
        #[serde(rename = "vectorBucketName")]
        pub vector_bucket_name: Option<String>,
        #[serde(rename = "createTime")]
        pub create_time: Option<String>,
        /// `standard` or `fusion`.
        pub mode: Option<VectorIndexMode>,
        #[serde(rename = "dataType")]
        pub data_type: Option<VectorDataType>,
        pub dimension: Option<u32>,
        #[serde(rename = "distanceMetric")]
        pub distance_metric: Option<VectorDistanceMetric>,
        pub metadata: Option<VectorIndexMetadata>,
        /// Full schema of a Fusion index. Returned by `GetVectorIndex`, not by
        /// `ListVectorIndexes`.
        #[serde(rename = "schemaConfiguration")]
        pub schema_configuration: Option<FusionSchemaConfiguration>,
        pub status: Option<VectorIndexStatus>,
    }
}

crate::map_only_json_struct! {
    /// Raw vector payload. Only `float32` is supported currently, but the JSON
    /// schema keeps the data-type as a wrapper object so future types can be
    /// added without a breaking change.
    #[derive(Debug, Clone, PartialEq, Serialize)]
    pub struct VectorData {
        #[serde(deserialize_with = "crate::response::deserialize_finite_f32_vec")]
        pub float32: Vec<f32>,
    }
}

impl VectorData {
    pub fn new(values: Vec<f32>) -> Self {
        Self { float32: values }
    }
}

crate::map_only_json_struct! {
    /// A single vector, used in write and query requests/responses.
    #[skip_serializing_none]
    #[derive(Debug, Clone, Default, PartialEq, Serialize)]
    pub struct Vector {
        /// Primary key (1–1024 UTF-8 bytes). Required on writes; always present
        /// on reads.
        pub key: String,
        /// Vector contents. Always present on writes, and on reads when
        /// `returnData` is true.
        pub data: Option<VectorData>,
        /// Arbitrary per-vector metadata. Total size ≤ 40 KB; filterable portion
        /// ≤ 2 KB with at most 10 keys.
        #[serde(
            default,
            deserialize_with = "crate::response::deserialize_strict_json_map_option"
        )]
        pub metadata: Option<HashMap<String, serde_json::Value>>,
        /// Set only in `QueryVectors` responses when `returnDistance` is true.
        /// Lower values indicate higher similarity.
        #[serde(default, deserialize_with = "crate::response::deserialize_finite_f32_option")]
        pub distance: Option<f32>,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn index_info_round_trip() {
        let json = r#"{
          "indexName": "idx1",
          "bucketArn": "acs:ossvector:cn-hangzhou:174****:vbucket",
          "createTime": "2025-04-17T10:56:21.000Z",
          "mode": "standard",
          "dataType": "float32",
          "dimension": 1024,
          "distanceMetric": "cosine",
          "metadata": { "nonFilterableMetadataKeys": ["category"] },
          "status": "enable"
        }"#;
        let parsed: VectorIndexInfo = serde_json::from_str(json).unwrap();
        assert_eq!(parsed.index_name.as_deref(), Some("idx1"));
        assert_eq!(parsed.mode, Some(VectorIndexMode::Standard));
        assert_eq!(parsed.bucket_arn.as_deref(), Some("acs:ossvector:cn-hangzhou:174****:vbucket"));
        assert_eq!(parsed.dimension, Some(1024));
        assert_eq!(parsed.distance_metric, Some(VectorDistanceMetric::Cosine));
        assert_eq!(parsed.status, Some(VectorIndexStatus::Enable));
    }

    #[test]
    fn fusion_index_info_decodes_schema() {
        let json = r#"{
          "index": {
            "bucketArn": "acs:ossvector:cn-hangzhou:174****:vbucket",
            "createTime": "2025-04-17T10:56:21.000Z",
            "indexName": "vectorindex1",
            "mode": "fusion",
            "schemaConfiguration": {
              "fields": [
                {
                  "name": "vector_1",
                  "type": "vector",
                  "dataType": "float32",
                  "dimension": 1024,
                  "distanceMetric": "euclidean"
                },
                {
                  "name": "title",
                  "type": "string",
                  "exactMatch": false,
                  "text": {
                    "enabled": true,
                    "analyzer": "split",
                    "analyzerParameters": { "caseSensitive": true, "delimiter": "_" }
                  }
                }
              ]
            },
            "status": "enable"
          }
        }"#;
        let root: serde_json::Value = serde_json::from_str(json).unwrap();
        let parsed: VectorIndexInfo = serde_json::from_value(root["index"].clone()).unwrap();
        assert_eq!(parsed.mode, Some(VectorIndexMode::Fusion));
        assert_eq!(parsed.dimension, None);
        let schema = parsed.schema_configuration.unwrap();
        assert_eq!(schema.fields.len(), 2);
        assert_eq!(schema.fields[0].field_type, FusionFieldType::Vector);
        assert_eq!(schema.fields[0].dimension, Some(1024));
        assert_eq!(schema.fields[1].field_type, FusionFieldType::String);
        assert_eq!(schema.fields[1].exact_match, Some(false));
        let text = schema.fields[1].text.as_ref().unwrap();
        assert_eq!(text.analyzer, Some(FusionAnalyzer::Split));
        assert_eq!(text.analyzer_parameters.as_ref().unwrap().delimiter.as_deref(), Some("_"));
    }

    #[test]
    fn unknown_mode_is_preserved() {
        let mode: VectorIndexMode = serde_json::from_str("\"future\"").unwrap();
        match mode {
            VectorIndexMode::Other(value) => assert_eq!(value, "future"),
            _ => panic!("expected Other variant"),
        }
    }

    #[test]
    fn vector_round_trip_with_metadata() {
        let mut metadata = HashMap::new();
        metadata.insert("title".to_string(), serde_json::json!("hello"));
        metadata.insert("tags".to_string(), serde_json::json!(["ai", "vector"]));
        let v = Vector {
            key: "k1".to_string(),
            data: Some(VectorData::new(vec![0.1, 0.2, 0.3])),
            metadata: Some(metadata),
            distance: None,
        };
        let s = serde_json::to_string(&v).unwrap();
        let back: Vector = serde_json::from_str(&s).unwrap();
        assert_eq!(back.key, "k1");
        assert_eq!(back.data.as_ref().unwrap().float32.len(), 3);
        assert_eq!(back.metadata.unwrap().len(), 2);
    }

    #[test]
    fn unknown_status_is_preserved() {
        let v: VectorIndexStatus = serde_json::from_str("\"frozen\"").unwrap();
        match v {
            VectorIndexStatus::Other(s) => assert_eq!(s, "frozen"),
            _ => panic!("expected Other variant"),
        }
    }
}
