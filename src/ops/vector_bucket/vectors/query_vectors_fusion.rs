//! QueryVectorsFusion: search a Fusion-mode vector index.
//!
//! Fusion queries combine nearest-neighbour clauses (`knn`), scalar/full-text
//! filters (`query`), and multi-way retriever fusion (`retriever`). Results
//! carry a relevance `score` instead of the `distance` returned by
//! [`QueryVectors`](super::query_vectors::QueryVectors).
//!
//! The wire operation is `POST /?queryVectorsFusion` with a JSON body, a
//! distinct sub-resource from `QueryVectors`.
//!
//! Fusion Mode is currently invite-only (cn-shenzhen and ap-southeast-5).
//!
//! Official documents:
//! - <https://help.aliyun.com/zh/oss/developer-reference/queryvectorsfusion>
//! - <https://help.aliyun.com/zh/oss/developer-reference/apis-for-operations-on-vector-buckets/>

use std::collections::{BTreeMap, HashMap};
use std::future::Future;

use http::Method;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use serde_with::skip_serializing_none;

use super::query_vectors::VectorFilter;
use crate::body::JSONBody;
use crate::error::{Error, Result};
use crate::response::JsonResponseProcessor;
use crate::ser::OnlyKeyField;
use crate::{Client, OperationScope, Ops, Prepared, Request};

/// One `knn` clause of a Fusion query.
#[skip_serializing_none]
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FusionKnnQuery {
    /// Name of a `vector` field in the index schema.
    pub field: String,
    /// Query vector. Its length must match the field dimension.
    pub query_vector: Vec<f32>,
    /// Number of nearest neighbours to return. Defaults to 10.
    pub top_k: Option<u32>,
    /// Scalar pre-filter applied before the vector search.
    pub filter: Option<Value>,
    /// Candidate-set size; must be at least `top_k`.
    pub num_candidates: Option<u32>,
    /// Weight of this clause in a fused result.
    pub boost: Option<f32>,
}

impl<'de> Deserialize<'de> for FusionKnnQuery {
    fn deserialize<D>(deserializer: D) -> std::result::Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Wire {
            field: String,
            #[serde(deserialize_with = "crate::response::deserialize_finite_f32_vec")]
            query_vector: Vec<f32>,
            top_k: Option<u32>,
            filter: Option<Value>,
            num_candidates: Option<u32>,
            #[serde(default, deserialize_with = "crate::response::deserialize_finite_f32_option")]
            boost: Option<f32>,
        }

        let wire = Wire::deserialize(crate::response::MapOnlyStructDeserializer(deserializer))?;
        Ok(Self {
            field: wire.field,
            query_vector: wire.query_vector,
            top_k: wire.top_k,
            filter: wire.filter,
            num_candidates: wire.num_candidates,
            boost: wire.boost,
        })
    }
}

impl FusionKnnQuery {
    pub fn new(field: impl Into<String>, query_vector: Vec<f32>) -> Self {
        Self {
            field: field.into(),
            query_vector,
            top_k: None,
            filter: None,
            num_candidates: None,
            boost: None,
        }
    }

    pub fn top_k(mut self, value: u32) -> Self {
        self.top_k = Some(value);
        self
    }

    pub fn filter(mut self, filter: VectorFilter) -> Self {
        self.filter = Some(filter.into_json());
        self
    }

    pub fn raw_filter(mut self, filter: Value) -> Self {
        self.filter = Some(filter);
        self
    }

    pub fn num_candidates(mut self, value: u32) -> Self {
        self.num_candidates = Some(value);
        self
    }

    pub fn boost(mut self, value: f32) -> Self {
        self.boost = Some(value);
        self
    }

    fn validate(&self) -> Result<()> {
        for (idx, value) in self.query_vector.iter().enumerate() {
            if !value.is_finite() {
                return Err(Error::InvalidArgument(format!(
                    "FusionKnnQuery '{}' query_vector[{idx}] must be finite",
                    self.field
                )));
            }
        }
        if let Some(boost) = self.boost {
            if !boost.is_finite() {
                return Err(Error::InvalidArgument(format!(
                    "FusionKnnQuery '{}' boost must be finite",
                    self.field
                )));
            }
        }
        Ok(())
    }
}

/// Wire shape of the top-level `knn` member.
///
/// The service accepts either a single object or an array of objects. Both
/// shapes are preserved during serialization.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(untagged)]
pub enum FusionKnnQueries {
    One(FusionKnnQuery),
    Many(Vec<FusionKnnQuery>),
}

impl<'de> Deserialize<'de> for FusionKnnQueries {
    fn deserialize<D>(deserializer: D) -> std::result::Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        struct FusionKnnQueriesVisitor;

        impl<'de> serde::de::Visitor<'de> for FusionKnnQueriesVisitor {
            type Value = FusionKnnQueries;

            fn expecting(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                formatter.write_str("a FusionKnnQuery object or an array of FusionKnnQuery objects")
            }

            fn visit_map<A>(self, map: A) -> std::result::Result<Self::Value, A::Error>
            where
                A: serde::de::MapAccess<'de>,
            {
                let query = FusionKnnQuery::deserialize(serde::de::value::MapAccessDeserializer::new(map))?;
                Ok(FusionKnnQueries::One(query))
            }

            fn visit_seq<A>(self, mut seq: A) -> std::result::Result<Self::Value, A::Error>
            where
                A: serde::de::SeqAccess<'de>,
            {
                let mut queries = Vec::with_capacity(seq.size_hint().unwrap_or(0));
                while let Some(query) = seq.next_element::<FusionKnnQuery>()? {
                    queries.push(query);
                }
                Ok(FusionKnnQueries::Many(queries))
            }
        }

        deserializer.deserialize_any(FusionKnnQueriesVisitor)
    }
}

impl From<FusionKnnQuery> for FusionKnnQueries {
    fn from(query: FusionKnnQuery) -> Self {
        Self::One(query)
    }
}

impl From<Vec<FusionKnnQuery>> for FusionKnnQueries {
    fn from(queries: Vec<FusionKnnQuery>) -> Self {
        Self::Many(queries)
    }
}

impl FusionKnnQueries {
    fn validate(&self) -> Result<()> {
        match self {
            Self::One(query) => query.validate(),
            Self::Many(queries) => {
                for query in queries {
                    query.validate()?;
                }
                Ok(())
            },
        }
    }
}

/// Simple retriever that selects documents by a scalar/full-text query.
#[skip_serializing_none]
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FusionSimpleRetriever {
    pub query: Value,
}

impl<'de> Deserialize<'de> for FusionSimpleRetriever {
    fn deserialize<D>(deserializer: D) -> std::result::Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Wire {
            query: Value,
        }
        let wire = Wire::deserialize(crate::response::MapOnlyStructDeserializer(deserializer))?;
        Ok(Self { query: wire.query })
    }
}

impl FusionSimpleRetriever {
    pub fn new(query: VectorFilter) -> Self {
        Self {
            query: query.into_json(),
        }
    }

    pub fn raw(query: Value) -> Self {
        Self { query }
    }
}

/// Normalization applied to a weighted retriever component.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum FusionNormalizer {
    #[serde(rename = "none")]
    None,
    #[serde(rename = "minMax")]
    MinMax,
    #[serde(rename = "l2")]
    L2,
}

crate::impl_string_enum_deserialize!(FusionNormalizer {
    "none" => None,
    "minMax" => MinMax,
    "l2" => L2,
});

/// One component of an RRF or weighted retriever.
#[skip_serializing_none]
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FusionRetrieverComponent {
    pub retriever: FusionRetriever,
    pub weight: Option<f32>,
    pub normalizer: Option<FusionNormalizer>,
}

impl<'de> Deserialize<'de> for FusionRetrieverComponent {
    fn deserialize<D>(deserializer: D) -> std::result::Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Wire {
            retriever: FusionRetriever,
            #[serde(default, deserialize_with = "crate::response::deserialize_finite_f32_option")]
            weight: Option<f32>,
            normalizer: Option<FusionNormalizer>,
        }
        let wire = Wire::deserialize(crate::response::MapOnlyStructDeserializer(deserializer))?;
        Ok(Self {
            retriever: wire.retriever,
            weight: wire.weight,
            normalizer: wire.normalizer,
        })
    }
}

impl FusionRetrieverComponent {
    pub fn new(retriever: FusionRetriever) -> Self {
        Self {
            retriever,
            weight: None,
            normalizer: None,
        }
    }

    pub fn weight(mut self, value: f32) -> Self {
        self.weight = Some(value);
        self
    }

    pub fn normalizer(mut self, value: FusionNormalizer) -> Self {
        self.normalizer = Some(value);
        self
    }

    fn validate(&self) -> Result<()> {
        if let Some(weight) = self.weight {
            if !weight.is_finite() {
                return Err(Error::InvalidArgument(
                    "FusionRetrieverComponent weight must be finite".into(),
                ));
            }
        }
        self.retriever.validate()
    }
}

/// Reciprocal Rank Fusion compound retriever.
#[skip_serializing_none]
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FusionRrfRetriever {
    /// Ranking smoothing constant, 1–65536. Defaults to 50.
    pub k: Option<u32>,
    /// Number of results taken from each component. Defaults to 100.
    pub window_size: Option<u32>,
    pub retrievers: Vec<FusionRetrieverComponent>,
}

impl<'de> Deserialize<'de> for FusionRrfRetriever {
    fn deserialize<D>(deserializer: D) -> std::result::Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Wire {
            k: Option<u32>,
            window_size: Option<u32>,
            retrievers: Vec<FusionRetrieverComponent>,
        }
        let wire = Wire::deserialize(crate::response::MapOnlyStructDeserializer(deserializer))?;
        Ok(Self {
            k: wire.k,
            window_size: wire.window_size,
            retrievers: wire.retrievers,
        })
    }
}

impl FusionRrfRetriever {
    pub fn new(retrievers: Vec<FusionRetrieverComponent>) -> Self {
        Self {
            k: None,
            window_size: None,
            retrievers,
        }
    }

    pub fn k(mut self, value: u32) -> Self {
        self.k = Some(value);
        self
    }

    pub fn window_size(mut self, value: u32) -> Self {
        self.window_size = Some(value);
        self
    }
}

/// Weighted-sum compound retriever.
#[skip_serializing_none]
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FusionWeightRetriever {
    /// Number of results taken from each component. Defaults to 100.
    pub window_size: Option<u32>,
    pub retrievers: Vec<FusionRetrieverComponent>,
}

impl<'de> Deserialize<'de> for FusionWeightRetriever {
    fn deserialize<D>(deserializer: D) -> std::result::Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Wire {
            window_size: Option<u32>,
            retrievers: Vec<FusionRetrieverComponent>,
        }
        let wire = Wire::deserialize(crate::response::MapOnlyStructDeserializer(deserializer))?;
        Ok(Self {
            window_size: wire.window_size,
            retrievers: wire.retrievers,
        })
    }
}

impl FusionWeightRetriever {
    pub fn new(retrievers: Vec<FusionRetrieverComponent>) -> Self {
        Self {
            window_size: None,
            retrievers,
        }
    }

    pub fn window_size(mut self, value: u32) -> Self {
        self.window_size = Some(value);
        self
    }
}

/// Retriever node. The enum is externally tagged with lowercase names, which
/// produces exactly the documented `{"knn": ...}`, `{"simple": ...}`,
/// `{"rrf": ...}`, and `{"weight": ...}` objects.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FusionRetriever {
    Knn(FusionKnnQuery),
    Simple(FusionSimpleRetriever),
    Rrf(FusionRrfRetriever),
    Weight(FusionWeightRetriever),
}

impl FusionRetriever {
    pub fn knn(query: FusionKnnQuery) -> Self {
        Self::Knn(query)
    }

    pub fn simple(query: FusionSimpleRetriever) -> Self {
        Self::Simple(query)
    }

    pub fn rrf(retriever: FusionRrfRetriever) -> Self {
        Self::Rrf(retriever)
    }

    pub fn weight(retriever: FusionWeightRetriever) -> Self {
        Self::Weight(retriever)
    }

    fn validate(&self) -> Result<()> {
        match self {
            Self::Knn(query) => query.validate(),
            Self::Simple(_) => Ok(()),
            Self::Rrf(rrf) => {
                for component in &rrf.retrievers {
                    component.validate()?;
                }
                Ok(())
            },
            Self::Weight(weight) => {
                for component in &weight.retrievers {
                    component.validate()?;
                }
                Ok(())
            },
        }
    }
}

/// Sort order of one Fusion result field.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum FusionSortOrder {
    Asc,
    Desc,
}

crate::impl_string_enum_deserialize!(FusionSortOrder {
    "asc" => Asc,
    "desc" => Desc,
});

/// One entry of the `sort` array.
///
/// The wire format maps the field name to its options, for example
/// `{"price": {"order": "asc"}}`. Use [`FusionSort::new`] to build one.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct FusionSort(pub BTreeMap<String, FusionSortOptions>);

/// Options attached to a sort field.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FusionSortOptions {
    pub order: FusionSortOrder,
}

impl<'de> Deserialize<'de> for FusionSortOptions {
    fn deserialize<D>(deserializer: D) -> std::result::Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Wire {
            order: FusionSortOrder,
        }
        let wire = Wire::deserialize(crate::response::MapOnlyStructDeserializer(deserializer))?;
        Ok(Self { order: wire.order })
    }
}

impl FusionSort {
    pub fn new(field: impl Into<String>, order: FusionSortOrder) -> Self {
        let mut fields = BTreeMap::new();
        fields.insert(field.into(), FusionSortOptions { order });
        Self(fields)
    }
}

/// Query parameters for [`QueryVectorsFusion`].
#[derive(Debug, Clone, Default, Serialize)]
pub struct QueryVectorsFusionParams {
    #[serde(rename = "queryVectorsFusion")]
    query_vectors_fusion: OnlyKeyField,
}

/// JSON body of [`QueryVectorsFusion`].
#[skip_serializing_none]
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct QueryVectorsFusionRequest {
    pub index_name: String,
    pub knn: Option<FusionKnnQueries>,
    pub query: Option<Value>,
    pub retriever: Option<FusionRetriever>,
    pub return_metadata: Option<bool>,
    pub return_metadata_fields: Option<Vec<String>>,
    pub partition_keys: Option<Vec<String>>,
    pub limit: Option<u32>,
    pub next_token: Option<String>,
    pub sort: Option<Vec<FusionSort>>,
}

impl<'de> Deserialize<'de> for QueryVectorsFusionRequest {
    fn deserialize<D>(deserializer: D) -> std::result::Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Wire {
            index_name: String,
            knn: Option<FusionKnnQueries>,
            query: Option<Value>,
            retriever: Option<FusionRetriever>,
            return_metadata: Option<bool>,
            return_metadata_fields: Option<Vec<String>>,
            partition_keys: Option<Vec<String>>,
            limit: Option<u32>,
            next_token: Option<String>,
            sort: Option<Vec<FusionSort>>,
        }

        let wire = Wire::deserialize(crate::response::MapOnlyStructDeserializer(deserializer))?;
        Ok(Self {
            index_name: wire.index_name,
            knn: wire.knn,
            query: wire.query,
            retriever: wire.retriever,
            return_metadata: wire.return_metadata,
            return_metadata_fields: wire.return_metadata_fields,
            partition_keys: wire.partition_keys,
            limit: wire.limit,
            next_token: wire.next_token,
            sort: wire.sort,
        })
    }
}

impl QueryVectorsFusionRequest {
    pub fn new(index_name: impl Into<String>) -> Self {
        Self {
            index_name: index_name.into(),
            knn: None,
            query: None,
            retriever: None,
            return_metadata: None,
            return_metadata_fields: None,
            partition_keys: None,
            limit: None,
            next_token: None,
            sort: None,
        }
    }

    pub fn knn(mut self, query: FusionKnnQuery) -> Self {
        self.knn = Some(FusionKnnQueries::One(query));
        self
    }

    pub fn knns(mut self, queries: Vec<FusionKnnQuery>) -> Self {
        self.knn = Some(FusionKnnQueries::Many(queries));
        self
    }

    pub fn query(mut self, query: VectorFilter) -> Self {
        self.query = Some(query.into_json());
        self
    }

    pub fn raw_query(mut self, query: Value) -> Self {
        self.query = Some(query);
        self
    }

    pub fn retriever(mut self, retriever: FusionRetriever) -> Self {
        self.retriever = Some(retriever);
        self
    }

    pub fn return_metadata(mut self, value: bool) -> Self {
        self.return_metadata = Some(value);
        self
    }

    pub fn return_metadata_fields(mut self, fields: Vec<String>) -> Self {
        self.return_metadata_fields = Some(fields);
        self
    }

    pub fn partition_keys(mut self, keys: Vec<String>) -> Self {
        self.partition_keys = Some(keys);
        self
    }

    pub fn limit(mut self, value: u32) -> Self {
        self.limit = Some(value);
        self
    }

    pub fn next_token(mut self, value: impl Into<String>) -> Self {
        self.next_token = Some(value.into());
        self
    }

    pub fn sort(mut self, sort: FusionSort) -> Self {
        self.sort.get_or_insert_with(Vec::new).push(sort);
        self
    }

    fn validate(&self) -> Result<()> {
        if let Some(knn) = &self.knn {
            knn.validate()?;
        }
        if let Some(retriever) = &self.retriever {
            retriever.validate()?;
        }
        Ok(())
    }
}

crate::map_only_json_struct! {
    /// One hit returned by [`QueryVectorsFusion`].
    #[skip_serializing_none]
    #[derive(Debug, Clone, Default, PartialEq, Serialize)]
    pub struct FusionVector {
        pub key: String,
        #[serde(default, deserialize_with = "crate::response::deserialize_finite_f32_option")]
        pub score: Option<f32>,
        #[serde(
            default,
            deserialize_with = "crate::response::deserialize_strict_json_map_option"
        )]
        pub metadata: Option<HashMap<String, Value>>,
    }
}

crate::map_only_json_struct! {
    /// Response body of [`QueryVectorsFusion`].
    #[derive(Debug, Clone, Default, PartialEq, Serialize)]
    #[serde(rename_all = "camelCase")]
    pub struct QueryVectorsFusionResult {
        #[serde(deserialize_with = "crate::response::deserialize_null_default")]
        pub vectors: Vec<FusionVector>,
        pub next_token: Option<String>,
    }
}

pub struct QueryVectorsFusion {
    pub request: QueryVectorsFusionRequest,
}

impl Ops for QueryVectorsFusion {
    const SCOPE: OperationScope = OperationScope::VectorBucket;

    type Response = JsonResponseProcessor<QueryVectorsFusionResult>;
    type Body = JSONBody<QueryVectorsFusionRequest>;
    type Query = QueryVectorsFusionParams;

    fn prepare(self) -> Result<Prepared<QueryVectorsFusionParams, QueryVectorsFusionRequest>> {
        self.request.validate()?;
        Ok(Prepared {
            method: Method::POST,
            query: Some(QueryVectorsFusionParams::default()),
            body: Some(self.request),
            ..Default::default()
        })
    }
}

pub trait QueryVectorsFusionOps {
    /// Search a Fusion-mode index. Results are ranked by relevance `score`
    /// (higher is better), not by `distance`.
    ///
    /// Official document: <https://help.aliyun.com/zh/oss/developer-reference/queryvectorsfusion>
    fn query_vectors_fusion(
        &self,
        request: QueryVectorsFusionRequest,
    ) -> impl Future<Output = Result<QueryVectorsFusionResult>>;
}

impl QueryVectorsFusionOps for Client {
    async fn query_vectors_fusion(
        &self,
        request: QueryVectorsFusionRequest,
    ) -> Result<QueryVectorsFusionResult> {
        self.request(QueryVectorsFusion { request }).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn params_serialize_subresource() {
        assert_eq!(
            crate::ser::to_string(&QueryVectorsFusionParams::default()).unwrap(),
            "queryVectorsFusion"
        );
    }

    #[test]
    fn serializes_single_knn_object() {
        let request = QueryVectorsFusionRequest::new("docindex")
            .knn(FusionKnnQuery::new("content_vector", vec![0.12, 0.53]).top_k(100))
            .limit(10);
        assert_eq!(
            serde_json::to_string(&request).unwrap(),
            r#"{"indexName":"docindex","knn":{"field":"content_vector","queryVector":[0.12,0.53],"topK":100},"limit":10}"#
        );
    }

    #[test]
    fn serializes_multiple_knn_array_and_filter() {
        let request = QueryVectorsFusionRequest::new("idx")
            .knns(vec![
                FusionKnnQuery::new("text_vector", vec![1.0]).top_k(10),
                FusionKnnQuery::new("image_vector", vec![2.0])
                    .raw_filter(serde_json::json!({"price": {"$gte": 100}})),
            ])
            .return_metadata(true)
            .return_metadata_fields(vec!["price".into(), "tag".into()]);
        let value = serde_json::to_value(&request).unwrap();
        assert_eq!(value["knn"].as_array().unwrap().len(), 2);
        assert_eq!(value["knn"][1]["filter"]["price"]["$gte"], 100);
        assert_eq!(value["returnMetadata"], true);
        assert_eq!(value["returnMetadataFields"][1], "tag");
    }

    #[test]
    fn serializes_retriever_tree_and_sort() {
        let request = QueryVectorsFusionRequest::new("idx")
            .retriever(FusionRetriever::rrf(
                FusionRrfRetriever::new(vec![
                    FusionRetrieverComponent::new(FusionRetriever::knn(
                        FusionKnnQuery::new("text_vector", vec![0.1]).top_k(100),
                    ))
                    .weight(2.0),
                    FusionRetrieverComponent::new(FusionRetriever::simple(FusionSimpleRetriever::raw(
                        serde_json::json!({"title": {"$textMatch": "wireless"}}),
                    )))
                    .weight(0.5),
                ])
                .k(50)
                .window_size(100),
            ))
            .sort(FusionSort::new("_score", FusionSortOrder::Desc))
            .limit(10);
        let value = serde_json::to_value(&request).unwrap();
        assert_eq!(value["retriever"]["rrf"]["k"], 50);
        assert_eq!(value["retriever"]["rrf"]["retrievers"][0]["weight"], 2.0);
        assert_eq!(
            value["retriever"]["rrf"]["retrievers"][0]["retriever"]["knn"]["field"],
            "text_vector"
        );
        assert_eq!(value["sort"][0]["_score"]["order"], "desc");
    }

    #[test]
    fn parses_score_response() {
        let json = r#"{
          "vectors": [
            {
              "key": "product-001",
              "score": 0.04755,
              "metadata": { "title": "wireless", "brand": "AliBrand" }
            }
          ],
          "nextToken": "CAESABgB"
        }"#;
        let parsed: QueryVectorsFusionResult = serde_json::from_str(json).unwrap();
        assert_eq!(parsed.vectors.len(), 1);
        assert_eq!(parsed.vectors[0].key, "product-001");
        assert_eq!(parsed.vectors[0].score, Some(0.04755));
        assert_eq!(
            parsed.vectors[0].metadata.as_ref().unwrap()["brand"],
            serde_json::json!("AliBrand")
        );
        assert_eq!(parsed.next_token.as_deref(), Some("CAESABgB"));
    }

    #[test]
    fn prepare_rejects_non_finite_floats_and_accepts_finite_values() {
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            let single_vec = QueryVectorsFusion {
                request: QueryVectorsFusionRequest::new("idx")
                    .knn(FusionKnnQuery::new("v", vec![0.5, bad])),
            };
            assert!(matches!(single_vec.prepare(), Err(Error::InvalidArgument(_))));

            let single_boost = QueryVectorsFusion {
                request: QueryVectorsFusionRequest::new("idx")
                    .knn(FusionKnnQuery::new("v", vec![0.5]).boost(bad)),
            };
            assert!(matches!(single_boost.prepare(), Err(Error::InvalidArgument(_))));

            let multi_knn = QueryVectorsFusion {
                request: QueryVectorsFusionRequest::new("idx").knns(vec![
                    FusionKnnQuery::new("v1", vec![0.1]),
                    FusionKnnQuery::new("v2", vec![bad]),
                ]),
            };
            assert!(matches!(multi_knn.prepare(), Err(Error::InvalidArgument(_))));

            let nested_weight = QueryVectorsFusion {
                request: QueryVectorsFusionRequest::new("idx").retriever(FusionRetriever::weight(
                    FusionWeightRetriever::new(vec![
                        FusionRetrieverComponent::new(FusionRetriever::knn(FusionKnnQuery::new(
                            "v",
                            vec![0.1],
                        )))
                        .weight(bad),
                    ]),
                )),
            };
            assert!(matches!(nested_weight.prepare(), Err(Error::InvalidArgument(_))));

            let nested_rrf_knn = QueryVectorsFusion {
                request: QueryVectorsFusionRequest::new("idx").retriever(FusionRetriever::rrf(
                    FusionRrfRetriever::new(vec![FusionRetrieverComponent::new(FusionRetriever::knn(
                        FusionKnnQuery::new("v", vec![0.1, bad]),
                    ))]),
                )),
            };
            assert!(matches!(nested_rrf_knn.prepare(), Err(Error::InvalidArgument(_))));
        }

        let valid = QueryVectorsFusion {
            request: QueryVectorsFusionRequest::new("idx")
                .knn(FusionKnnQuery::new("v", vec![0.5, -1.25]).boost(1.5))
                .retriever(FusionRetriever::rrf(FusionRrfRetriever::new(vec![
                    FusionRetrieverComponent::new(FusionRetriever::knn(FusionKnnQuery::new("v", vec![0.25])))
                        .weight(0.75),
                ]))),
        };
        assert!(valid.prepare().is_ok());
    }
}
