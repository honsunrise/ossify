//! PutVectorIndexFusion: create a Fusion-mode vector index.
//!
//! Fusion indexes are described by a schema instead of a single vector
//! configuration. The wire operation is `POST /?putVectorIndexFusion` with a
//! JSON body; it is a distinct sub-resource from `PutVectorIndex`.
//!
//! Fusion Mode is currently invite-only (cn-shenzhen and ap-southeast-5).
//!
//! Official documents:
//! - <https://help.aliyun.com/zh/oss/developer-reference/putvectorindexfusion>
//! - <https://help.aliyun.com/zh/oss/developer-reference/apis-for-operations-on-vector-buckets/>

use std::future::Future;

use http::Method;
use serde::{Deserialize, Serialize};

use crate::body::JSONBody;
use crate::error::Result;
pub use crate::ops::common::{
    FusionAnalyzer,
    FusionAnalyzerParameters,
    FusionDistanceMetric,
    FusionFieldSchema,
    FusionFieldType,
    FusionSchemaConfiguration,
    FusionTextSchema,
};
use crate::response::EmptyResponseProcessor;
use crate::ser::OnlyKeyField;
use crate::{Client, OperationScope, Ops, Prepared, Request};

/// Index mode. Fusion is currently the only value accepted by this
/// operation.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum FusionIndexMode {
    #[default]
    Fusion,
}

crate::impl_string_enum_deserialize!(FusionIndexMode {
    "fusion" => Fusion,
});

/// JSON body of [`PutVectorIndexFusion`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PutVectorIndexFusionRequest {
    pub index_name: String,
    pub mode: FusionIndexMode,
    pub schema_configuration: FusionSchemaConfiguration,
}

impl<'de> Deserialize<'de> for PutVectorIndexFusionRequest {
    fn deserialize<D>(deserializer: D) -> std::result::Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Wire {
            index_name: String,
            mode: FusionIndexMode,
            schema_configuration: FusionSchemaConfiguration,
        }
        let wire = Wire::deserialize(crate::response::MapOnlyStructDeserializer(deserializer))?;
        Ok(Self {
            index_name: wire.index_name,
            mode: wire.mode,
            schema_configuration: wire.schema_configuration,
        })
    }
}

impl PutVectorIndexFusionRequest {
    pub fn new(index_name: impl Into<String>, schema_configuration: FusionSchemaConfiguration) -> Self {
        Self {
            index_name: index_name.into(),
            mode: FusionIndexMode::Fusion,
            schema_configuration,
        }
    }
}

/// Query parameters for [`PutVectorIndexFusion`].
#[derive(Debug, Clone, Default, Serialize)]
pub struct PutVectorIndexFusionParams {
    #[serde(rename = "putVectorIndexFusion")]
    put_vector_index_fusion: OnlyKeyField,
}

pub struct PutVectorIndexFusion {
    pub request: PutVectorIndexFusionRequest,
}

impl Ops for PutVectorIndexFusion {
    const SCOPE: OperationScope = OperationScope::VectorBucket;

    type Response = EmptyResponseProcessor;
    type Body = JSONBody<PutVectorIndexFusionRequest>;
    type Query = PutVectorIndexFusionParams;

    fn prepare(self) -> Result<Prepared<PutVectorIndexFusionParams, PutVectorIndexFusionRequest>> {
        Ok(Prepared {
            method: Method::POST,
            query: Some(PutVectorIndexFusionParams::default()),
            body: Some(self.request),
            ..Default::default()
        })
    }
}

pub trait PutVectorIndexFusionOps {
    /// Create a Fusion-mode vector index described by a schema.
    ///
    /// Official document: <https://help.aliyun.com/zh/oss/developer-reference/putvectorindexfusion>
    fn put_vector_index_fusion(
        &self,
        request: PutVectorIndexFusionRequest,
    ) -> impl Future<Output = Result<()>>;
}

impl PutVectorIndexFusionOps for Client {
    async fn put_vector_index_fusion(&self, request: PutVectorIndexFusionRequest) -> Result<()> {
        self.request(PutVectorIndexFusion { request }).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn params_serialize_subresource() {
        assert_eq!(
            crate::ser::to_string(&PutVectorIndexFusionParams::default()).unwrap(),
            "putVectorIndexFusion"
        );
    }

    #[test]
    fn body_serializes_minimal_vector_schema() {
        let request = PutVectorIndexFusionRequest::new(
            "docindex",
            FusionSchemaConfiguration::new(vec![FusionFieldSchema::vector(
                "content_vector",
                1024,
                FusionDistanceMetric::Cosine,
            )]),
        );
        assert_eq!(
            serde_json::to_string(&request).unwrap(),
            r#"{"indexName":"docindex","mode":"fusion","schemaConfiguration":{"fields":[{"name":"content_vector","type":"vector","dataType":"float32","dimension":1024,"distanceMetric":"cosine"}]}}"#
        );
    }

    #[test]
    fn body_serializes_full_field_options() {
        let request = PutVectorIndexFusionRequest::new(
            "productindex",
            FusionSchemaConfiguration::new(vec![
                FusionFieldSchema::vector("text_vector", 768, FusionDistanceMetric::Ip),
                FusionFieldSchema::new("title", FusionFieldType::String)
                    .exact_match(true)
                    .text(
                        FusionTextSchema::enabled(FusionAnalyzer::Standard).analyzer_parameters(
                            FusionAnalyzerParameters::new()
                                .case_sensitive(true)
                                .delimit_word(false),
                        ),
                    ),
                FusionFieldSchema::new("tags", FusionFieldType::String).is_array(true),
                FusionFieldSchema::new("user_id", FusionFieldType::String).is_partition_key(true),
                FusionFieldSchema::new("location", FusionFieldType::GeoPoint),
            ]),
        );
        let value = serde_json::to_value(&request).unwrap();
        let fields = value["schemaConfiguration"]["fields"].as_array().unwrap();
        assert_eq!(fields[0]["distanceMetric"], "ip");
        assert_eq!(fields[1]["text"]["analyzer"], "standard");
        assert_eq!(fields[1]["text"]["analyzerParameters"]["caseSensitive"], true);
        assert_eq!(fields[1]["text"]["analyzerParameters"]["delimitWord"], false);
        assert_eq!(fields[2]["isArray"], true);
        assert_eq!(fields[3]["isPartitionKey"], true);
        assert_eq!(fields[4]["type"], "geoPoint");
        assert!(fields[1].get("dimension").is_none());
    }

    #[test]
    fn prepared_posts_json() {
        let request = PutVectorIndexFusionRequest::new(
            "index",
            FusionSchemaConfiguration::new(vec![FusionFieldSchema::vector(
                "v",
                2,
                FusionDistanceMetric::Euclidean,
            )]),
        );
        let prepared = PutVectorIndexFusion { request }.prepare().unwrap();
        assert_eq!(prepared.method, Method::POST);
    }
}
