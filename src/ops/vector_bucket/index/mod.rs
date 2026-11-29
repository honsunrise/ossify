//! Vector index operations: Put / Get / List / Delete, plus the Fusion-mode
//! schema variant.
//!
//! All APIs are `POST /?<sub-resource>` with a JSON request body carrying
//! the operation parameters, and a JSON response body where applicable.
//! Standard indexes use `putVectorIndex`; Fusion indexes use the separate
//! `putVectorIndexFusion` sub-resource.

mod delete_vector_index;
mod get_vector_index;
mod list_vector_indexes;
mod put_vector_index;
mod put_vector_index_fusion;

pub use delete_vector_index::*;
pub use get_vector_index::*;
pub use list_vector_indexes::*;
pub use put_vector_index::*;
pub use put_vector_index_fusion::*;
