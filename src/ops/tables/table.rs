//! Table operations for OSS Tables.
//!
//! Every request is scoped to a Table Bucket ARN, which is signed as the
//! bucket and encoded as a single path segment. Table names use lowercase
//! letters, digits and underscores and are unique inside a namespace.
//!
//! Official documents:
//! - <https://help.aliyun.com/zh/oss/developer-reference/createtable>
//! - <https://help.aliyun.com/zh/oss/developer-reference/gettable>
//! - <https://help.aliyun.com/zh/oss/developer-reference/listtables>
//! - <https://help.aliyun.com/zh/oss/developer-reference/deletetable>
//! - <https://help.aliyun.com/zh/oss/developer-reference/renametable>
//! - <https://help.aliyun.com/zh/oss/developer-reference/gettableencryption>
//! - <https://help.aliyun.com/zh/oss/developer-reference/puttablepolicy>
//! - <https://help.aliyun.com/zh/oss/developer-reference/gettablepolicy>
//! - <https://help.aliyun.com/zh/oss/developer-reference/deletetablepolicy>
//! - <https://help.aliyun.com/zh/oss/developer-reference/puttablelogging>
//! - <https://help.aliyun.com/zh/oss/developer-reference/gettablelogging>
//! - <https://help.aliyun.com/zh/oss/developer-reference/deletetablelogging>

use std::collections::BTreeMap;
use std::future::Future;

use http::Method;
use serde::{Deserialize, Serialize};
use serde_with::skip_serializing_none;

use super::EncryptionConfiguration;
use crate::Client;
use crate::error::{Error, Result};
use crate::response::{EmptyResponseProcessor, JsonResponseProcessor};

/// Table format accepted by `CreateTable`.
///
/// OSS Tables currently creates Iceberg tables only; unknown future values
/// are preserved through [`TableFormat::Other`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub enum TableFormat {
    /// Apache Iceberg table (`ICEBERG` on the wire).
    #[serde(rename = "ICEBERG")]
    Iceberg,
    /// Forward-compatibility escape hatch.
    #[serde(untagged)]
    Other(String),
}

crate::impl_string_enum_deserialize!(TableFormat {
    "ICEBERG" => Iceberg,
} other => Other);

impl Default for TableFormat {
    fn default() -> Self {
        Self::Iceberg
    }
}

/// Type of a column in an Iceberg schema.
///
/// Iceberg primitive type names are open-ended (`decimal(10,2)`,
/// `fixed(16)`, and the V3 type set are all expressed as strings), so
/// [`IcebergFieldType::Primitive`] keeps the wire string. Struct, list and
/// map types are modelled explicitly and may nest recursively through
/// [`IcebergFieldType::Nested`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(untagged)]
pub enum IcebergFieldType {
    /// A primitive type name, for example `long` or `decimal(10,2)`.
    Primitive(String),
    /// A structured, list or map type.
    Nested(IcebergNestedType),
    /// Forward-compatibility escape hatch for a future nested type.
    Other(serde_json::Value),
}

struct StrictJsonValue(serde_json::Value);

impl<'de> Deserialize<'de> for StrictJsonValue {
    fn deserialize<D>(deserializer: D) -> std::result::Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        struct StrictJsonValueVisitor;

        impl<'de> serde::de::Visitor<'de> for StrictJsonValueVisitor {
            type Value = StrictJsonValue;

            fn expecting(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                formatter.write_str("a JSON value without duplicate object keys")
            }

            fn visit_bool<E: serde::de::Error>(self, v: bool) -> std::result::Result<Self::Value, E> {
                Ok(StrictJsonValue(serde_json::Value::Bool(v)))
            }

            fn visit_i64<E: serde::de::Error>(self, v: i64) -> std::result::Result<Self::Value, E> {
                Ok(StrictJsonValue(serde_json::Value::Number(v.into())))
            }

            fn visit_u64<E: serde::de::Error>(self, v: u64) -> std::result::Result<Self::Value, E> {
                Ok(StrictJsonValue(serde_json::Value::Number(v.into())))
            }

            fn visit_i128<E: serde::de::Error>(self, v: i128) -> std::result::Result<Self::Value, E> {
                serde_json::Number::from_i128(v)
                    .map(|n| StrictJsonValue(serde_json::Value::Number(n)))
                    .ok_or_else(|| E::custom(format!("i128 JSON number out of range: {v}")))
            }

            fn visit_u128<E: serde::de::Error>(self, v: u128) -> std::result::Result<Self::Value, E> {
                serde_json::Number::from_u128(v)
                    .map(|n| StrictJsonValue(serde_json::Value::Number(n)))
                    .ok_or_else(|| E::custom(format!("u128 JSON number out of range: {v}")))
            }

            fn visit_f64<E: serde::de::Error>(self, v: f64) -> std::result::Result<Self::Value, E> {
                serde_json::Number::from_f64(v)
                    .map(|n| StrictJsonValue(serde_json::Value::Number(n)))
                    .ok_or_else(|| E::custom(format!("non-finite JSON number: {v}")))
            }

            fn visit_str<E: serde::de::Error>(self, v: &str) -> std::result::Result<Self::Value, E> {
                Ok(StrictJsonValue(serde_json::Value::String(v.to_owned())))
            }

            fn visit_string<E: serde::de::Error>(self, v: String) -> std::result::Result<Self::Value, E> {
                Ok(StrictJsonValue(serde_json::Value::String(v)))
            }

            fn visit_none<E: serde::de::Error>(self) -> std::result::Result<Self::Value, E> {
                Ok(StrictJsonValue(serde_json::Value::Null))
            }

            fn visit_unit<E: serde::de::Error>(self) -> std::result::Result<Self::Value, E> {
                Ok(StrictJsonValue(serde_json::Value::Null))
            }

            fn visit_some<D: serde::Deserializer<'de>>(
                self,
                deserializer: D,
            ) -> std::result::Result<Self::Value, D::Error> {
                StrictJsonValue::deserialize(deserializer)
            }

            fn visit_seq<A: serde::de::SeqAccess<'de>>(
                self,
                mut seq: A,
            ) -> std::result::Result<Self::Value, A::Error> {
                let mut vec = Vec::with_capacity(seq.size_hint().unwrap_or(0));
                while let Some(StrictJsonValue(elem)) = seq.next_element()? {
                    vec.push(elem);
                }
                Ok(StrictJsonValue(serde_json::Value::Array(vec)))
            }

            fn visit_map<A: serde::de::MapAccess<'de>>(
                self,
                mut map: A,
            ) -> std::result::Result<Self::Value, A::Error> {
                let Some(first_key) = map.next_key::<crate::response::ProvenanceKey>()? else {
                    return Ok(StrictJsonValue(serde_json::Value::Object(serde_json::Map::new())));
                };
                if crate::response::is_serde_json_number_map_access::<A>() {
                    let raw = map.next_value::<String>()?;
                    if map.next_key::<serde::de::IgnoredAny>()?.is_some() {
                        return Err(serde::de::Error::custom(
                            "malformed arbitrary-precision JSON number",
                        ));
                    }
                    let number = raw.parse::<serde_json::Number>().map_err(|_| {
                        serde::de::Error::custom("malformed arbitrary-precision JSON number")
                    })?;
                    return Ok(StrictJsonValue(serde_json::Value::Number(number)));
                }
                if crate::response::is_serde_content_map_access::<A>()
                    && crate::response::serde_json_arbitrary_precision_enabled()
                {
                    if first_key.is_ossify_stamped_number {
                        let raw = map.next_value::<String>()?;
                        if map.next_key::<serde::de::IgnoredAny>()?.is_some() {
                            return Err(serde::de::Error::custom(
                                "malformed arbitrary-precision JSON number",
                            ));
                        }
                        let number = raw.parse::<serde_json::Number>().map_err(|_| {
                            serde::de::Error::custom("malformed arbitrary-precision JSON number")
                        })?;
                        return Ok(StrictJsonValue(serde_json::Value::Number(number)));
                    }
                    if !first_key.is_ossify_stamped_literal
                        && first_key.key == "$serde_json::private::Number"
                    {
                        let StrictJsonValue(first_val) = map.next_value()?;
                        if let serde_json::Value::String(ref raw) = first_val
                            && crate::response::is_arbitrary_precision_number_token(raw)
                        {
                            if let Some((second_key, StrictJsonValue(second_val))) =
                                map.next_entry::<String, StrictJsonValue>()?
                            {
                                if second_key == first_key.key {
                                    return Err(serde::de::Error::custom(format!(
                                        "duplicate field `{second_key}`"
                                    )));
                                }
                                let mut entries = serde_json::Map::new();
                                entries.insert(first_key.key, first_val);
                                entries.insert(second_key, second_val);
                                while let Some((key, StrictJsonValue(val))) =
                                    map.next_entry::<String, StrictJsonValue>()?
                                {
                                    if entries.insert(key.clone(), val).is_some() {
                                        return Err(serde::de::Error::custom(format!(
                                            "duplicate field `{key}`"
                                        )));
                                    }
                                }
                                return Ok(StrictJsonValue(serde_json::Value::Object(entries)));
                            }
                            return Err(serde::de::Error::custom(
                                "ambiguous buffered serde_json/arbitrary_precision number inside untagged deserialization; decode directly or through JsonResponseProcessor",
                            ));
                        }
                        let mut entries = serde_json::Map::new();
                        entries.insert(first_key.key, first_val);
                        while let Some((key, StrictJsonValue(val))) =
                            map.next_entry::<String, StrictJsonValue>()?
                        {
                            if entries.insert(key.clone(), val).is_some() {
                                return Err(serde::de::Error::custom(format!(
                                    "duplicate field `{key}`"
                                )));
                            }
                        }
                        return Ok(StrictJsonValue(serde_json::Value::Object(entries)));
                    }
                }
                let mut entries = serde_json::Map::new();
                let StrictJsonValue(first_val) = map.next_value()?;
                entries.insert(first_key.key, first_val);
                while let Some((key, StrictJsonValue(val))) = map.next_entry::<String, StrictJsonValue>()? {
                    if entries.insert(key.clone(), val).is_some() {
                        return Err(serde::de::Error::custom(format!("duplicate field `{key}`")));
                    }
                }
                Ok(StrictJsonValue(serde_json::Value::Object(entries)))
            }
        }

        deserializer.deserialize_any(StrictJsonValueVisitor)
    }
}

fn decode_iceberg_schema_field_value<E: serde::de::Error>(
    value: serde_json::Value,
) -> std::result::Result<IcebergSchemaField, E> {
    let serde_json::Value::Object(mut entries) = value else {
        return Err(E::invalid_type(
            serde::de::Unexpected::Other("non-object Iceberg schema field"),
            &"an Iceberg schema field JSON object",
        ));
    };
    let id_val = entries.remove("id").ok_or_else(|| E::missing_field("id"))?;
    let name_val = entries.remove("name").ok_or_else(|| E::missing_field("name"))?;
    let type_val = entries.remove("type").ok_or_else(|| E::missing_field("type"))?;
    let id = i32::deserialize(id_val).map_err(E::custom)?;
    let name = String::deserialize(name_val).map_err(E::custom)?;
    let field_type = decode_iceberg_field_type_value(type_val)?;
    let required = match entries.remove("required") {
        Some(val) => bool::deserialize(val).map_err(E::custom)?,
        None => false,
    };
    Ok(IcebergSchemaField {
        id,
        name,
        field_type,
        required,
    })
}

fn decode_iceberg_field_type_value<E: serde::de::Error>(
    value: serde_json::Value,
) -> std::result::Result<IcebergFieldType, E> {
    match value {
        serde_json::Value::String(s) => Ok(IcebergFieldType::Primitive(s)),
        serde_json::Value::Object(entries) => match entries.get("type") {
            Some(serde_json::Value::String(kind)) if matches!(kind.as_str(), "struct" | "list" | "map") => {
                decode_iceberg_nested_type_object(entries).map(IcebergFieldType::Nested)
            },
            Some(serde_json::Value::String(kind)) if !kind.is_empty() => {
                Ok(IcebergFieldType::Other(serde_json::Value::Object(entries)))
            },
            _ => Err(E::custom(
                "Iceberg nested field type object must have a non-empty string `type` field",
            )),
        },
        _ => Err(E::custom(
            "expected Iceberg primitive type string or nested type object",
        )),
    }
}

fn decode_iceberg_nested_type_object<E: serde::de::Error>(
    mut entries: serde_json::Map<String, serde_json::Value>,
) -> std::result::Result<IcebergNestedType, E> {
    let Some(kind_value) = entries.remove("type") else {
        return Err(E::missing_field("type"));
    };
    let serde_json::Value::String(kind) = kind_value else {
        return Err(E::invalid_type(
            serde::de::Unexpected::Other("non-string type tag"),
            &"\"struct\", \"list\", or \"map\"",
        ));
    };

    match kind.as_str() {
        "struct" => {
            let fields_val = entries.remove("fields").ok_or_else(|| E::missing_field("fields"))?;
            let serde_json::Value::Array(field_vals) = fields_val else {
                return Err(E::invalid_type(
                    serde::de::Unexpected::Other("non-array struct fields"),
                    &"an array of Iceberg schema fields",
                ));
            };
            let fields = field_vals
                .into_iter()
                .map(decode_iceberg_schema_field_value)
                .collect::<std::result::Result<Vec<_>, _>>()?;
            Ok(IcebergNestedType::Struct { fields })
        },
        "list" => {
            let element_id_val = entries
                .remove("element-id")
                .ok_or_else(|| E::missing_field("element-id"))?;
            let element_val = entries
                .remove("element")
                .ok_or_else(|| E::missing_field("element"))?;
            let element_id = i32::deserialize(element_id_val).map_err(E::custom)?;
            let element = Box::new(decode_iceberg_field_type_value(element_val)?);
            let element_required = match entries.remove("element-required") {
                Some(val) => bool::deserialize(val).map_err(E::custom)?,
                None => false,
            };
            Ok(IcebergNestedType::List {
                element_id,
                element,
                element_required,
            })
        },
        "map" => {
            let key_id_val = entries.remove("key-id").ok_or_else(|| E::missing_field("key-id"))?;
            let key_val = entries.remove("key").ok_or_else(|| E::missing_field("key"))?;
            let value_id_val = entries
                .remove("value-id")
                .ok_or_else(|| E::missing_field("value-id"))?;
            let value_val = entries.remove("value").ok_or_else(|| E::missing_field("value"))?;
            let key_id = i32::deserialize(key_id_val).map_err(E::custom)?;
            let key = Box::new(decode_iceberg_field_type_value(key_val)?);
            let value_id = i32::deserialize(value_id_val).map_err(E::custom)?;
            let value = Box::new(decode_iceberg_field_type_value(value_val)?);
            let value_required = match entries.remove("value-required") {
                Some(val) => bool::deserialize(val).map_err(E::custom)?,
                None => false,
            };
            Ok(IcebergNestedType::Map {
                key_id,
                key,
                value_id,
                value,
                value_required,
            })
        },
        other => Err(E::unknown_variant(other, &["struct", "list", "map"])),
    }
}

impl<'de> Deserialize<'de> for IcebergFieldType {
    fn deserialize<D>(deserializer: D) -> std::result::Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        let StrictJsonValue(value) = StrictJsonValue::deserialize(deserializer)?;
        decode_iceberg_field_type_value(value)
    }
}

impl IcebergFieldType {
    /// Create a primitive type from its wire name.
    pub fn primitive(field_type: impl Into<String>) -> Self {
        Self::Primitive(field_type.into())
    }

    /// Create a `struct` type with the given fields.
    pub fn structure(fields: Vec<IcebergSchemaField>) -> Self {
        Self::Nested(IcebergNestedType::Struct { fields })
    }

    /// Create a `list` type.
    pub fn list(element_id: i32, element: IcebergFieldType, element_required: bool) -> Self {
        Self::Nested(IcebergNestedType::List {
            element_id,
            element: Box::new(element),
            element_required,
        })
    }

    /// Create a `map` type. Map keys are never nullable in Iceberg.
    pub fn map(
        key_id: i32,
        key: IcebergFieldType,
        value_id: i32,
        value: IcebergFieldType,
        value_required: bool,
    ) -> Self {
        Self::Nested(IcebergNestedType::Map {
            key_id,
            key: Box::new(key),
            value_id,
            value: Box::new(value),
            value_required,
        })
    }
}

/// A `struct`, `list` or `map` Iceberg type.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum IcebergNestedType {
    /// A struct with named child fields.
    Struct {
        /// Child fields.
        fields: Vec<IcebergSchemaField>,
    },
    /// A list of one element type.
    List {
        /// Field id of the element.
        #[serde(rename = "element-id")]
        element_id: i32,
        /// Element type.
        element: Box<IcebergFieldType>,
        /// Whether elements may be `null`.
        #[serde(rename = "element-required", default)]
        element_required: bool,
    },
    /// A map from keys to values.
    Map {
        /// Field id of the key.
        #[serde(rename = "key-id")]
        key_id: i32,
        /// Key type.
        key: Box<IcebergFieldType>,
        /// Field id of the value.
        #[serde(rename = "value-id")]
        value_id: i32,
        /// Value type.
        value: Box<IcebergFieldType>,
        /// Whether values may be `null`.
        #[serde(rename = "value-required", default)]
        value_required: bool,
    },
}

impl<'de> Deserialize<'de> for IcebergNestedType {
    fn deserialize<D>(deserializer: D) -> std::result::Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        struct IcebergNestedTypeVisitor;

        impl<'de> serde::de::Visitor<'de> for IcebergNestedTypeVisitor {
            type Value = IcebergNestedType;

            fn expecting(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                formatter.write_str("an Iceberg nested type JSON object")
            }

            fn visit_map<A>(self, mut map: A) -> std::result::Result<Self::Value, A::Error>
            where
                A: serde::de::MapAccess<'de>,
            {
                let mut entries = serde_json::Map::new();
                while let Some((key, StrictJsonValue(val))) = map.next_entry::<String, StrictJsonValue>()? {
                    if entries.insert(key.clone(), val).is_some() {
                        return Err(serde::de::Error::custom(format!("duplicate field `{key}`")));
                    }
                }
                decode_iceberg_nested_type_object(entries)
            }
        }

        deserializer.deserialize_map(IcebergNestedTypeVisitor)
    }
}

/// One field of an Iceberg schema (`schema.fields[]`).
#[skip_serializing_none]
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct IcebergSchemaField {
    /// Iceberg field id.
    pub id: i32,
    /// Column name.
    pub name: String,
    /// Column type.
    #[serde(rename = "type")]
    pub field_type: IcebergFieldType,
    /// Whether the column is required. Defaults to `false` on the wire.
    #[serde(default)]
    pub required: bool,
}

impl<'de> Deserialize<'de> for IcebergSchemaField {
    fn deserialize<D>(deserializer: D) -> std::result::Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        struct IcebergSchemaFieldVisitor;

        impl<'de> serde::de::Visitor<'de> for IcebergSchemaFieldVisitor {
            type Value = IcebergSchemaField;

            fn expecting(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                formatter.write_str("an Iceberg schema field JSON object")
            }

            fn visit_map<A>(self, mut map: A) -> std::result::Result<Self::Value, A::Error>
            where
                A: serde::de::MapAccess<'de>,
            {
                let mut seen_keys = std::collections::HashSet::new();
                let mut id: Option<i32> = None;
                let mut name: Option<String> = None;
                let mut field_type: Option<IcebergFieldType> = None;
                let mut required: Option<bool> = None;

                while let Some(key) = map.next_key::<String>()? {
                    if !seen_keys.insert(key.clone()) {
                        return Err(serde::de::Error::custom(format!("duplicate field `{key}`")));
                    }
                    match key.as_str() {
                        "id" => {
                            let StrictJsonValue(val) = map.next_value()?;
                            id = Some(i32::deserialize(val).map_err(serde::de::Error::custom)?);
                        },
                        "name" => name = Some(map.next_value::<String>()?),
                        "type" => field_type = Some(map.next_value::<IcebergFieldType>()?),
                        "required" => required = Some(map.next_value::<bool>()?),
                        _ => {
                            let _ = map.next_value::<StrictJsonValue>()?;
                        },
                    }
                }

                Ok(IcebergSchemaField {
                    id: id.ok_or_else(|| serde::de::Error::missing_field("id"))?,
                    name: name.ok_or_else(|| serde::de::Error::missing_field("name"))?,
                    field_type: field_type.ok_or_else(|| serde::de::Error::missing_field("type"))?,
                    required: required.unwrap_or(false),
                })
            }
        }

        deserializer.deserialize_map(IcebergSchemaFieldVisitor)
    }
}

impl IcebergSchemaField {
    /// Create a schema field.
    pub fn new(id: i32, name: impl Into<String>, field_type: IcebergFieldType) -> Self {
        Self {
            id,
            name: name.into(),
            field_type,
            required: false,
        }
    }

    /// Mark the field as required.
    pub fn required(mut self, required: bool) -> Self {
        self.required = required;
        self
    }
}

/// Iceberg V1 schema object (`metadata.iceberg.schema`).
#[skip_serializing_none]
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct IcebergSchema {
    /// Schema fields.
    pub fields: Vec<IcebergSchemaField>,
}

impl<'de> Deserialize<'de> for IcebergSchema {
    fn deserialize<D>(deserializer: D) -> std::result::Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        #[derive(Deserialize)]
        struct Wire {
            #[serde(default)]
            fields: Vec<IcebergSchemaField>,
        }
        let wire = Wire::deserialize(crate::response::MapOnlyStructDeserializer(deserializer))?;
        Ok(Self { fields: wire.fields })
    }
}

/// Iceberg V2 schema object (`metadata.iceberg.schemaV2`).
///
/// This form also carries `schema-id` and `identifier-field-ids` and supports
/// nested struct/list/map column types.
#[skip_serializing_none]
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub struct IcebergSchemaV2 {
    /// Always `struct`.
    #[serde(rename = "type")]
    pub schema_type: String,
    /// Schema id.
    pub schema_id: Option<i32>,
    /// Field ids that form the identifier.
    pub identifier_field_ids: Option<Vec<i32>>,
    /// Top-level fields.
    pub fields: Vec<IcebergSchemaField>,
}

impl<'de> Deserialize<'de> for IcebergSchemaV2 {
    fn deserialize<D>(deserializer: D) -> std::result::Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        #[derive(Deserialize)]
        #[serde(rename_all = "kebab-case")]
        struct Wire {
            #[serde(rename = "type", default = "struct_type")]
            schema_type: String,
            schema_id: Option<i32>,
            identifier_field_ids: Option<Vec<i32>>,
            #[serde(default)]
            fields: Vec<IcebergSchemaField>,
        }
        let wire = Wire::deserialize(crate::response::MapOnlyStructDeserializer(deserializer))?;
        if wire.schema_type != "struct" {
            return Err(serde::de::Error::custom(format!(
                "IcebergSchemaV2 type must be \"struct\", got {:?}",
                wire.schema_type
            )));
        }
        Ok(Self {
            schema_type: wire.schema_type,
            schema_id: wire.schema_id,
            identifier_field_ids: wire.identifier_field_ids,
            fields: wire.fields,
        })
    }
}

impl IcebergSchemaV2 {
    /// Create a V2 schema of type `struct`.
    pub fn new(fields: Vec<IcebergSchemaField>) -> Self {
        Self {
            schema_type: struct_type(),
            schema_id: None,
            identifier_field_ids: None,
            fields,
        }
    }
}

fn struct_type() -> String {
    "struct".to_string()
}

/// One field of an Iceberg partition spec.
#[skip_serializing_none]
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct IcebergPartitionField {
    /// Source column id.
    pub source_id: i32,
    /// Partition field id.
    pub field_id: Option<i32>,
    /// Transform name, for example `identity`, `day` or `bucket[256]`.
    pub transform: String,
    /// Partition field name.
    pub name: String,
}

impl<'de> Deserialize<'de> for IcebergPartitionField {
    fn deserialize<D>(deserializer: D) -> std::result::Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Wire {
            source_id: i32,
            field_id: Option<i32>,
            transform: String,
            name: String,
        }
        let wire = Wire::deserialize(crate::response::MapOnlyStructDeserializer(deserializer))?;
        Ok(Self {
            source_id: wire.source_id,
            field_id: wire.field_id,
            transform: wire.transform,
            name: wire.name,
        })
    }
}

/// Iceberg partition spec (`metadata.iceberg.partitionSpec`).
#[skip_serializing_none]
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct IcebergPartitionSpec {
    /// Spec id.
    pub spec_id: Option<i32>,
    /// Partition fields.
    pub fields: Vec<IcebergPartitionField>,
}

impl<'de> Deserialize<'de> for IcebergPartitionSpec {
    fn deserialize<D>(deserializer: D) -> std::result::Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Wire {
            spec_id: Option<i32>,
            #[serde(default)]
            fields: Vec<IcebergPartitionField>,
        }
        let wire = Wire::deserialize(crate::response::MapOnlyStructDeserializer(deserializer))?;
        Ok(Self {
            spec_id: wire.spec_id,
            fields: wire.fields,
        })
    }
}

/// Iceberg sort direction (`asc` or `desc`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum IcebergSortDirection {
    /// Ascending.
    Asc,
    /// Descending.
    Desc,
    /// Forward-compatibility escape hatch.
    #[serde(untagged)]
    Other(String),
}

crate::impl_string_enum_deserialize!(IcebergSortDirection {
    "asc" => Asc,
    "desc" => Desc,
} other => Other);

/// Iceberg null ordering (`nulls-first` or `nulls-last`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum IcebergNullOrder {
    /// Null values precede non-null values.
    NullsFirst,
    /// Null values follow non-null values.
    NullsLast,
    /// Forward-compatibility escape hatch.
    #[serde(untagged)]
    Other(String),
}

crate::impl_string_enum_deserialize!(IcebergNullOrder {
    "nulls-first" => NullsFirst,
    "nulls-last" => NullsLast,
} other => Other);

/// One field of an Iceberg write order.
#[skip_serializing_none]
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct IcebergSortField {
    /// Source column id.
    pub source_id: i32,
    /// Transform name.
    pub transform: String,
    /// Sort direction.
    pub direction: IcebergSortDirection,
    /// Null ordering.
    pub null_order: IcebergNullOrder,
}

impl<'de> Deserialize<'de> for IcebergSortField {
    fn deserialize<D>(deserializer: D) -> std::result::Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Wire {
            source_id: i32,
            transform: String,
            direction: IcebergSortDirection,
            null_order: IcebergNullOrder,
        }
        let wire = Wire::deserialize(crate::response::MapOnlyStructDeserializer(deserializer))?;
        Ok(Self {
            source_id: wire.source_id,
            transform: wire.transform,
            direction: wire.direction,
            null_order: wire.null_order,
        })
    }
}

/// Iceberg write order (`metadata.iceberg.writeOrder`).
#[skip_serializing_none]
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct IcebergWriteOrder {
    /// Order id.
    pub order_id: Option<i32>,
    /// Sort fields.
    pub fields: Vec<IcebergSortField>,
}

impl<'de> Deserialize<'de> for IcebergWriteOrder {
    fn deserialize<D>(deserializer: D) -> std::result::Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Wire {
            order_id: Option<i32>,
            #[serde(default)]
            fields: Vec<IcebergSortField>,
        }
        let wire = Wire::deserialize(crate::response::MapOnlyStructDeserializer(deserializer))?;
        Ok(Self {
            order_id: wire.order_id,
            fields: wire.fields,
        })
    }
}

/// Iceberg table metadata supplied to `CreateTable`.
#[skip_serializing_none]
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct IcebergMetadata {
    /// V1 schema definition.
    pub schema: Option<IcebergSchema>,
    /// V2 schema definition with nested type support.
    pub schema_v2: Option<IcebergSchemaV2>,
    /// Partition spec.
    pub partition_spec: Option<IcebergPartitionSpec>,
    /// Write order.
    pub write_order: Option<IcebergWriteOrder>,
    /// Table properties, for example `format-version`.
    pub properties: Option<BTreeMap<String, String>>,
}

impl<'de> Deserialize<'de> for IcebergMetadata {
    fn deserialize<D>(deserializer: D) -> std::result::Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Wire {
            schema: Option<IcebergSchema>,
            schema_v2: Option<IcebergSchemaV2>,
            partition_spec: Option<IcebergPartitionSpec>,
            write_order: Option<IcebergWriteOrder>,
            #[serde(
                default,
                deserialize_with = "crate::response::deserialize_strict_json_map_option"
            )]
            properties: Option<BTreeMap<String, String>>,
        }
        let wire = Wire::deserialize(crate::response::MapOnlyStructDeserializer(deserializer))?;
        Ok(Self {
            schema: wire.schema,
            schema_v2: wire.schema_v2,
            partition_spec: wire.partition_spec,
            write_order: wire.write_order,
            properties: wire.properties,
        })
    }
}

/// Table metadata supplied to `CreateTable`.
#[skip_serializing_none]
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct TableMetadata {
    /// Iceberg metadata. OSS Tables currently creates Iceberg tables only.
    pub iceberg: Option<IcebergMetadata>,
}

impl<'de> Deserialize<'de> for TableMetadata {
    fn deserialize<D>(deserializer: D) -> std::result::Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        #[derive(Deserialize)]
        struct Wire {
            iceberg: Option<IcebergMetadata>,
        }
        let wire = Wire::deserialize(crate::response::MapOnlyStructDeserializer(deserializer))?;
        Ok(Self { iceberg: wire.iceberg })
    }
}

/// Request body of `CreateTable`
/// (`PUT /tables/{tableBucketARN}/{namespace}`).
#[skip_serializing_none]
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateTableParams {
    /// Table name. 1-255 characters of lowercase letters, digits and
    /// underscores; must not start or end with `_` or use the `oss`, `acs`,
    /// `aliyun`, `alibaba` or `aws` prefixes.
    pub name: String,
    /// Table format. Defaults to `ICEBERG`.
    pub format: TableFormat,
    /// Optional encryption configuration. `AES256` is currently the only
    /// supported algorithm.
    pub encryption_configuration: Option<EncryptionConfiguration>,
    /// Optional Iceberg schema, partition spec, write order and properties.
    pub metadata: Option<TableMetadata>,
}

impl<'de> Deserialize<'de> for CreateTableParams {
    fn deserialize<D>(deserializer: D) -> std::result::Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Wire {
            name: String,
            format: TableFormat,
            encryption_configuration: Option<EncryptionConfiguration>,
            metadata: Option<TableMetadata>,
        }
        let wire = Wire::deserialize(crate::response::MapOnlyStructDeserializer(deserializer))?;
        Ok(Self {
            name: wire.name,
            format: wire.format,
            encryption_configuration: wire.encryption_configuration,
            metadata: wire.metadata,
        })
    }
}

impl CreateTableParams {
    /// Create an Iceberg table with the given name and no metadata.
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            format: TableFormat::Iceberg,
            encryption_configuration: None,
            metadata: None,
        }
    }

    /// Attach table metadata.
    pub fn metadata(mut self, metadata: TableMetadata) -> Self {
        self.metadata = Some(metadata);
        self
    }

    /// Attach an encryption configuration.
    pub fn encryption_configuration(mut self, encryption_configuration: EncryptionConfiguration) -> Self {
        self.encryption_configuration = Some(encryption_configuration);
        self
    }
}

crate::map_only_json_struct! {
    /// Response body of `CreateTable`.
    #[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
    #[serde(rename_all = "camelCase")]
    pub struct CreateTableResult {
        /// ARN of the created table.
        #[serde(rename = "tableARN")]
        pub table_arn: String,
        /// Version token used for optimistic concurrency control.
        pub version_token: String,
    }
}

/// Table selector for `GetTable`.
///
/// The service exposes the same information by name or by table ARN. A table
/// ARN embeds its Table Bucket ARN, so the request is routed and signed with
/// that bucket.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GetTableParams {
    /// Look up a table inside a namespace.
    ByName {
        /// ARN of the containing Table Bucket.
        table_bucket_arn: String,
        /// Namespace name.
        namespace: String,
        /// Table name.
        name: String,
    },
    /// Look up a table by its full table ARN.
    ByArn {
        /// ARN of the table.
        table_arn: String,
    },
}

impl GetTableParams {
    /// Select a table by Table Bucket ARN, namespace and name.
    pub fn by_name(
        table_bucket_arn: impl Into<String>,
        namespace: impl Into<String>,
        name: impl Into<String>,
    ) -> Self {
        Self::ByName {
            table_bucket_arn: table_bucket_arn.into(),
            namespace: namespace.into(),
            name: name.into(),
        }
    }

    /// Select a table by its full table ARN.
    pub fn by_arn(table_arn: impl Into<String>) -> Self {
        Self::ByArn {
            table_arn: table_arn.into(),
        }
    }

    fn bucket_arn(&self) -> Result<&str> {
        match self {
            Self::ByName { table_bucket_arn, .. } => Ok(table_bucket_arn),
            Self::ByArn { table_arn } => table_bucket_arn_from_table_arn(table_arn),
        }
    }
}

fn table_bucket_arn_from_table_arn(table_arn: &str) -> Result<&str> {
    let invalid = || {
        Error::InvalidArgument(
            "expected a table ARN of the form \
             acs:osstables:{region}:{uid}:bucket/{bucketName}/table/{tableId}"
                .into(),
        )
    };
    let (bucket_arn, table_id) = match table_arn.rsplit_once("/table/") {
        Some(parts) => parts,
        None => return Err(invalid()),
    };
    if table_id.is_empty() || !bucket_arn.starts_with("acs:osstables:") || !bucket_arn.contains(":bucket/") {
        return Err(invalid());
    }
    Ok(bucket_arn)
}

#[skip_serializing_none]
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct GetTableQuery<'a> {
    #[serde(rename = "tableBucketARN")]
    table_bucket_arn: Option<&'a str>,
    namespace: Option<&'a str>,
    name: Option<&'a str>,
    #[serde(rename = "tableArn")]
    table_arn: Option<&'a str>,
}

crate::map_only_json_struct! {
    /// Response body of `GetTable`.
    #[skip_serializing_none]
    #[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
    #[serde(rename_all = "camelCase")]
    pub struct GetTableResult {
        /// Table name.
        pub name: String,
        /// Namespace path. OSS Tables currently returns one element.
        #[serde(default)]
        pub namespace: Vec<String>,
        /// Table ARN.
        #[serde(rename = "tableARN")]
        pub table_arn: String,
        /// Table format.
        pub format: TableFormat,
        /// Version token used for optimistic concurrency control.
        pub version_token: String,
        /// Current Iceberg metadata JSON location.
        pub metadata_location: Option<String>,
        /// Table warehouse location.
        pub warehouse_location: Option<String>,
        /// Table type, for example `customer`.
        #[serde(rename = "type")]
        pub table_type: String,
        /// Creation time in ISO 8601 format.
        pub created_at: Option<String>,
        /// Creator account id.
        pub created_by: Option<String>,
        /// Last modification time in ISO 8601 format.
        pub modified_at: Option<String>,
        /// Account id of the last modifier.
        pub modified_by: Option<String>,
        /// Owner account id.
        pub owner_account_id: Option<String>,
        /// Table Bucket id.
        pub table_bucket_id: Option<String>,
        /// Namespace id.
        pub namespace_id: Option<String>,
    }
}

/// Query parameters of `ListTables`
/// (`GET /tables/{tableBucketARN}`).
#[skip_serializing_none]
#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ListTablesParams {
    /// Continuation token returned by a previous `ListTables` call.
    pub continuation_token: Option<String>,
    /// Maximum number of tables to return, between 1 and 1000. The service
    /// default is 1000.
    pub max_tables: Option<u32>,
    /// Restrict the listing to one namespace.
    pub namespace: Option<String>,
    /// Return only table names that start with this prefix.
    pub prefix: Option<String>,
}

impl ListTablesParams {
    /// Create empty query parameters.
    pub fn new() -> Self {
        Self::default()
    }

    /// Continue a previous listing.
    pub fn continuation_token(mut self, continuation_token: impl Into<String>) -> Self {
        self.continuation_token = Some(continuation_token.into());
        self
    }

    /// Limit the number of returned tables (1-1000).
    pub fn max_tables(mut self, max_tables: u32) -> Self {
        self.max_tables = Some(max_tables);
        self
    }

    /// Restrict the listing to one namespace.
    pub fn namespace(mut self, namespace: impl Into<String>) -> Self {
        self.namespace = Some(namespace.into());
        self
    }

    /// Filter tables by name prefix.
    pub fn prefix(mut self, prefix: impl Into<String>) -> Self {
        self.prefix = Some(prefix.into());
        self
    }
}

crate::map_only_json_struct! {
    /// Summary element returned by `ListTables`.
    #[skip_serializing_none]
    #[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
    #[serde(rename_all = "camelCase")]
    pub struct TableSummary {
        /// Table name.
        pub name: String,
        /// Namespace path.
        #[serde(default)]
        pub namespace: Vec<String>,
        /// Table ARN.
        #[serde(rename = "tableARN")]
        pub table_arn: String,
        /// Table type, for example `customer`.
        #[serde(rename = "type")]
        pub table_type: String,
        /// Creation time in ISO 8601 format.
        pub created_at: Option<String>,
        /// Last modification time in ISO 8601 format.
        pub modified_at: Option<String>,
    }
}

crate::map_only_json_struct! {
    /// Response body of `ListTables`.
    #[skip_serializing_none]
    #[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
    #[serde(rename_all = "camelCase")]
    pub struct ListTablesResult {
        /// Tables in the current page.
        #[serde(deserialize_with = "crate::response::deserialize_null_default")]
        pub tables: Vec<TableSummary>,
        /// Token for the next page; absent when the listing is complete.
        pub continuation_token: Option<String>,
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct VersionTokenQuery<'a> {
    #[serde(skip_serializing_if = "Option::is_none")]
    version_token: Option<&'a str>,
}

crate::map_only_json_struct! {
    /// Request body of `RenameTable`.
    #[skip_serializing_none]
    #[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
    #[serde(rename_all = "camelCase")]
    pub struct RenameTableParams {
        /// New namespace. At least one of `new_name` and `new_namespace_name`
        /// must be supplied.
        pub new_namespace_name: Option<String>,
        /// New table name. At least one of `new_name` and `new_namespace_name`
        /// must be supplied.
        pub new_name: Option<String>,
        /// Version token for optimistic concurrency control.
        pub version_token: Option<String>,
    }
}

impl RenameTableParams {
    /// Create an empty rename request.
    pub fn new() -> Self {
        Self::default()
    }

    /// Move the table to another namespace.
    pub fn new_namespace_name(mut self, new_namespace_name: impl Into<String>) -> Self {
        self.new_namespace_name = Some(new_namespace_name.into());
        self
    }

    /// Rename the table.
    pub fn new_name(mut self, new_name: impl Into<String>) -> Self {
        self.new_name = Some(new_name.into());
        self
    }

    /// Require the table to still be at this version.
    pub fn version_token(mut self, version_token: impl Into<String>) -> Self {
        self.version_token = Some(version_token.into());
        self
    }
}

crate::map_only_json_struct! {
    /// Response body of `GetTableEncryption`.
    #[derive(Debug, Clone, PartialEq, Eq, Serialize)]
    #[serde(rename_all = "camelCase")]
    pub struct GetTableEncryptionResult {
        /// Encryption inherited from the Table Bucket.
        pub encryption_configuration: EncryptionConfiguration,
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ResourcePolicyBody<'a> {
    resource_policy: &'a str,
}

crate::map_only_json_struct! {
    /// Response body of `GetTablePolicy`.
    #[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
    #[serde(rename_all = "camelCase")]
    pub struct GetTablePolicyResult {
        /// IAM-policy JSON document.
        pub resource_policy: String,
    }
}

/// Table-level logging override returned by `GetTableLogging`.
///
/// `disabled` explicitly disables access logging for the table.
/// `notConfigured` means the table follows the Table Bucket logging
/// configuration; it does not mean that logging is enabled.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum TableLoggingStatus {
    /// Access logging is explicitly disabled for this table.
    Disabled,
    /// No table-level override exists; the Table Bucket setting applies.
    NotConfigured,
    /// Forward-compatibility escape hatch.
    #[serde(untagged)]
    Other(String),
}

crate::impl_string_enum_deserialize!(TableLoggingStatus {
    "disabled" => Disabled,
    "notConfigured" => NotConfigured,
} other => Other);

/// Request body of `PutTableLogging`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PutTableLoggingParams {
    /// The service currently accepts `disabled` only.
    pub status: TableLoggingStatus,
}

impl PutTableLoggingParams {
    /// Explicitly disable access logging for the table.
    pub fn disabled() -> Self {
        Self {
            status: TableLoggingStatus::Disabled,
        }
    }
}

crate::map_only_json_struct! {
    /// Response body of `GetTableLogging`.
    #[derive(Debug, Clone, PartialEq, Eq, Serialize)]
    pub struct GetTableLoggingResult {
        /// Table-level logging override.
        pub status: TableLoggingStatus,
    }
}

/// Operations on OSS Tables tables.
///
/// All methods are implemented on [`Client`] and send requests to the
/// `osstables` endpoint of the client's region. `table_bucket_arn` is both the
/// signing bucket and a single URL-encoded path segment.
pub trait TableOperations {
    /// Create an Iceberg table
    /// (`PUT /tables/{tableBucketARN}/{namespace}`).
    ///
    /// Supplying `metadata` additionally requires `oss:PutTableData`;
    /// supplying `encryption_configuration` additionally requires
    /// `oss:PutTableEncryption`.
    ///
    /// Official document: <https://help.aliyun.com/zh/oss/developer-reference/createtable>
    fn create_table(
        &self,
        table_bucket_arn: &str,
        namespace: &str,
        params: CreateTableParams,
    ) -> impl Future<Output = Result<CreateTableResult>>;

    /// Get table details (`GET /get-table`).
    ///
    /// `by_name` sends `tableBucketARN`, `namespace` and `name`; `by_arn`
    /// sends only `tableArn` and derives the Table Bucket for routing and
    /// signing.
    ///
    /// Official document: <https://help.aliyun.com/zh/oss/developer-reference/gettable>
    fn get_table(&self, params: GetTableParams) -> impl Future<Output = Result<GetTableResult>>;

    /// List tables in a Table Bucket
    /// (`GET /tables/{tableBucketARN}?continuationToken=&maxTables=&namespace=&prefix=`).
    ///
    /// Pass `None` for the service defaults (up to 1000 tables per page).
    /// When the response contains a
    /// [`continuation_token`](ListTablesResult::continuation_token), pass it
    /// to [`ListTablesParams::continuation_token`] to fetch the next page.
    ///
    /// Official document: <https://help.aliyun.com/zh/oss/developer-reference/listtables>
    fn list_tables(
        &self,
        table_bucket_arn: &str,
        params: Option<ListTablesParams>,
    ) -> impl Future<Output = Result<ListTablesResult>>;

    /// Delete a table
    /// (`DELETE /tables/{tableBucketARN}/{namespace}/{name}?versionToken=`).
    ///
    /// Deleting removes both data and metadata and is irreversible. When
    /// `version_token` is supplied the service returns `409 Conflict` if the
    /// table has moved to another version.
    ///
    /// Official document: <https://help.aliyun.com/zh/oss/developer-reference/deletetable>
    fn delete_table(
        &self,
        table_bucket_arn: &str,
        namespace: &str,
        name: &str,
        version_token: Option<&str>,
    ) -> impl Future<Output = Result<()>>;

    /// Rename a table or move it to another namespace
    /// (`PUT /tables/{tableBucketARN}/{namespace}/{name}/rename`).
    ///
    /// At least one of [`RenameTableParams::new_name`] and
    /// [`RenameTableParams::new_namespace_name`] must be supplied.
    ///
    /// Official document: <https://help.aliyun.com/zh/oss/developer-reference/renametable>
    fn rename_table(
        &self,
        table_bucket_arn: &str,
        namespace: &str,
        name: &str,
        params: RenameTableParams,
    ) -> impl Future<Output = Result<()>>;

    /// Get the table encryption configuration
    /// (`GET /tables/{tableBucketARN}/{namespace}/{name}/encryption`).
    ///
    /// Supported for both Iceberg and Lance tables. `AES256` is currently the
    /// only algorithm; `kmsKeyArn` is an empty string for AES256 and set for
    /// KMS-managed keys.
    ///
    /// Official document: <https://help.aliyun.com/zh/oss/developer-reference/gettableencryption>
    fn get_table_encryption(
        &self,
        table_bucket_arn: &str,
        namespace: &str,
        name: &str,
    ) -> impl Future<Output = Result<GetTableEncryptionResult>>;

    /// Replace the table resource policy
    /// (`PUT /tables/{tableBucketARN}/{namespace}/{name}/policy`).
    ///
    /// `resource_policy` is a raw IAM-policy JSON string. Supported for both
    /// Iceberg and Lance tables.
    ///
    /// Official document: <https://help.aliyun.com/zh/oss/developer-reference/puttablepolicy>
    fn put_table_policy(
        &self,
        table_bucket_arn: &str,
        namespace: &str,
        name: &str,
        resource_policy: impl Into<String>,
    ) -> impl Future<Output = Result<()>>;

    /// Get the table resource policy
    /// (`GET /tables/{tableBucketARN}/{namespace}/{name}/policy`).
    ///
    /// Returns a `404` API error when no policy is configured.
    ///
    /// Official document: <https://help.aliyun.com/zh/oss/developer-reference/gettablepolicy>
    fn get_table_policy(
        &self,
        table_bucket_arn: &str,
        namespace: &str,
        name: &str,
    ) -> impl Future<Output = Result<GetTablePolicyResult>>;

    /// Delete the table resource policy
    /// (`DELETE /tables/{tableBucketARN}/{namespace}/{name}/policy`).
    ///
    /// Returns a `404` API error when no policy is configured.
    ///
    /// Official document: <https://help.aliyun.com/zh/oss/developer-reference/deletetablepolicy>
    fn delete_table_policy(
        &self,
        table_bucket_arn: &str,
        namespace: &str,
        name: &str,
    ) -> impl Future<Output = Result<()>>;

    /// Explicitly disable access logging for a table
    /// (`PUT /tables/{tableBucketARN}/{namespace}/{name}/logging`).
    ///
    /// The service currently accepts `disabled` only; log delivery
    /// destination and prefix come from the Table Bucket configuration.
    ///
    /// Official document: <https://help.aliyun.com/zh/oss/developer-reference/puttablelogging>
    fn put_table_logging(
        &self,
        table_bucket_arn: &str,
        namespace: &str,
        name: &str,
        params: PutTableLoggingParams,
    ) -> impl Future<Output = Result<()>>;

    /// Get the table-level logging override
    /// (`GET /tables/{tableBucketARN}/{namespace}/{name}/logging`).
    ///
    /// Official document: <https://help.aliyun.com/zh/oss/developer-reference/gettablelogging>
    fn get_table_logging(
        &self,
        table_bucket_arn: &str,
        namespace: &str,
        name: &str,
    ) -> impl Future<Output = Result<GetTableLoggingResult>>;

    /// Remove the table-level logging override, restoring the Table Bucket
    /// logging configuration
    /// (`DELETE /tables/{tableBucketARN}/{namespace}/{name}/logging`).
    ///
    /// Succeeds even when no table-level override exists.
    ///
    /// Official document: <https://help.aliyun.com/zh/oss/developer-reference/deletetablelogging>
    fn delete_table_logging(
        &self,
        table_bucket_arn: &str,
        namespace: &str,
        name: &str,
    ) -> impl Future<Output = Result<()>>;
}

impl TableOperations for Client {
    async fn create_table(
        &self,
        table_bucket_arn: &str,
        namespace: &str,
        params: CreateTableParams,
    ) -> Result<CreateTableResult> {
        if let Some(schema_v2) = params
            .metadata
            .as_ref()
            .and_then(|meta| meta.iceberg.as_ref())
            .and_then(|iceberg| iceberg.schema_v2.as_ref())
        {
            if schema_v2.schema_type != "struct" {
                return Err(Error::InvalidArgument(format!(
                    "IcebergSchemaV2 type must be \"struct\", got {:?}",
                    schema_v2.schema_type
                )));
            }
        }
        super::send::<JsonResponseProcessor<CreateTableResult>, (), _>(
            self,
            Method::PUT,
            Some(table_bucket_arn),
            &["tables", table_bucket_arn, namespace],
            None,
            Some(&params),
        )
        .await
    }

    async fn get_table(&self, params: GetTableParams) -> Result<GetTableResult> {
        let table_bucket_arn = params.bucket_arn()?;
        let query = match &params {
            GetTableParams::ByName {
                table_bucket_arn,
                namespace,
                name,
            } => {
                if namespace.is_empty() || name.is_empty() {
                    return Err(Error::InvalidArgument(
                        "namespace and table name must not be empty".into(),
                    ));
                }
                GetTableQuery {
                    table_bucket_arn: Some(table_bucket_arn.as_str()),
                    namespace: Some(namespace.as_str()),
                    name: Some(name.as_str()),
                    table_arn: None,
                }
            },
            GetTableParams::ByArn { table_arn } => GetTableQuery {
                table_bucket_arn: None,
                namespace: None,
                name: None,
                table_arn: Some(table_arn.as_str()),
            },
        };
        super::send::<JsonResponseProcessor<GetTableResult>, _, ()>(
            self,
            Method::GET,
            Some(table_bucket_arn),
            &["get-table"],
            Some(&query),
            None,
        )
        .await
    }

    async fn list_tables(
        &self,
        table_bucket_arn: &str,
        params: Option<ListTablesParams>,
    ) -> Result<ListTablesResult> {
        let params = params.unwrap_or_default();
        if params.namespace.as_deref() == Some("") {
            return Err(Error::InvalidArgument(
                "namespace must not be empty; omit it to list tables across all namespaces".into(),
            ));
        }
        super::send::<JsonResponseProcessor<ListTablesResult>, _, ()>(
            self,
            Method::GET,
            Some(table_bucket_arn),
            &["tables", table_bucket_arn],
            Some(&params),
            None,
        )
        .await
    }

    async fn delete_table(
        &self,
        table_bucket_arn: &str,
        namespace: &str,
        name: &str,
        version_token: Option<&str>,
    ) -> Result<()> {
        if version_token == Some("") {
            return Err(Error::InvalidArgument(
                "version_token must not be empty; pass None for an unconditional delete".into(),
            ));
        }
        let query = VersionTokenQuery { version_token };
        super::send::<EmptyResponseProcessor, _, ()>(
            self,
            Method::DELETE,
            Some(table_bucket_arn),
            &["tables", table_bucket_arn, namespace, name],
            Some(&query),
            None,
        )
        .await
    }

    async fn rename_table(
        &self,
        table_bucket_arn: &str,
        namespace: &str,
        name: &str,
        params: RenameTableParams,
    ) -> Result<()> {
        super::send::<EmptyResponseProcessor, (), _>(
            self,
            Method::PUT,
            Some(table_bucket_arn),
            &["tables", table_bucket_arn, namespace, name, "rename"],
            None,
            Some(&params),
        )
        .await
    }

    async fn get_table_encryption(
        &self,
        table_bucket_arn: &str,
        namespace: &str,
        name: &str,
    ) -> Result<GetTableEncryptionResult> {
        super::send::<JsonResponseProcessor<GetTableEncryptionResult>, (), ()>(
            self,
            Method::GET,
            Some(table_bucket_arn),
            &["tables", table_bucket_arn, namespace, name, "encryption"],
            None,
            None,
        )
        .await
    }

    async fn put_table_policy(
        &self,
        table_bucket_arn: &str,
        namespace: &str,
        name: &str,
        resource_policy: impl Into<String>,
    ) -> Result<()> {
        let resource_policy: String = resource_policy.into();
        let body = ResourcePolicyBody {
            resource_policy: &resource_policy,
        };
        super::send::<EmptyResponseProcessor, (), _>(
            self,
            Method::PUT,
            Some(table_bucket_arn),
            &["tables", table_bucket_arn, namespace, name, "policy"],
            None,
            Some(&body),
        )
        .await
    }

    async fn get_table_policy(
        &self,
        table_bucket_arn: &str,
        namespace: &str,
        name: &str,
    ) -> Result<GetTablePolicyResult> {
        super::send::<JsonResponseProcessor<GetTablePolicyResult>, (), ()>(
            self,
            Method::GET,
            Some(table_bucket_arn),
            &["tables", table_bucket_arn, namespace, name, "policy"],
            None,
            None,
        )
        .await
    }

    async fn delete_table_policy(&self, table_bucket_arn: &str, namespace: &str, name: &str) -> Result<()> {
        super::send::<EmptyResponseProcessor, (), ()>(
            self,
            Method::DELETE,
            Some(table_bucket_arn),
            &["tables", table_bucket_arn, namespace, name, "policy"],
            None,
            None,
        )
        .await
    }

    async fn put_table_logging(
        &self,
        table_bucket_arn: &str,
        namespace: &str,
        name: &str,
        params: PutTableLoggingParams,
    ) -> Result<()> {
        super::send::<EmptyResponseProcessor, (), _>(
            self,
            Method::PUT,
            Some(table_bucket_arn),
            &["tables", table_bucket_arn, namespace, name, "logging"],
            None,
            Some(&params),
        )
        .await
    }

    async fn get_table_logging(
        &self,
        table_bucket_arn: &str,
        namespace: &str,
        name: &str,
    ) -> Result<GetTableLoggingResult> {
        super::send::<JsonResponseProcessor<GetTableLoggingResult>, (), ()>(
            self,
            Method::GET,
            Some(table_bucket_arn),
            &["tables", table_bucket_arn, namespace, name, "logging"],
            None,
            None,
        )
        .await
    }

    async fn delete_table_logging(&self, table_bucket_arn: &str, namespace: &str, name: &str) -> Result<()> {
        super::send::<EmptyResponseProcessor, (), ()>(
            self,
            Method::DELETE,
            Some(table_bucket_arn),
            &["tables", table_bucket_arn, namespace, name, "logging"],
            None,
            None,
        )
        .await
    }
}
