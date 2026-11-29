//! `SelectObject` / `CreateSelectObjectMeta` operations.
//!
//! Select queries return framed or raw data as indicated by OSS; metadata creation
//! returns a framed response. The wire decoder lives in [`frame`].
//!
//! Official category:
//! <https://www.alibabacloud.com/help/en/oss/developer-reference/selectobject>

pub mod create_select_object_meta;
pub mod frame;
pub mod select_object;

pub use create_select_object_meta::{
    CreateSelectCsvObjectMeta,
    CreateSelectJsonObjectMeta,
    CreateSelectObjectMetaOps,
    CreateSelectObjectMetaParams,
    CsvMetaInputSerialization,
    CsvMetaRequest,
    JsonMetaInputSerialization,
    JsonMetaRequest,
};
pub use frame::{SelectFrame, SelectFrameStream};
pub use select_object::{
    CsvInputSerialization,
    CsvOutputSerialization,
    FileHeaderInfo,
    JsonInputSerialization,
    JsonOutputSerialization,
    JsonType,
    SelectCompressionType,
    SelectInputSerialization,
    SelectObject,
    SelectObjectOps,
    SelectObjectParams,
    SelectOptions,
    SelectOutputSerialization,
    SelectRequest,
    b64_delimiter,
};

pub trait SelectObjectOperations: SelectObjectOps + CreateSelectObjectMetaOps {}
impl<T> SelectObjectOperations for T where T: SelectObjectOps + CreateSelectObjectMetaOps {}
