//! Vector data-plane operations: Put / Get / List / Delete / Query, plus the
//! Fusion-mode query variant.
//!
//! All APIs share the same transport pattern: `POST /?<sub-resource>` with a
//! JSON request body. Standard operations use `putVectors`, `getVectors`,
//! `listVectors`, `deleteVectors`, and `queryVectors`; Fusion queries use the
//! separate `queryVectorsFusion` sub-resource.

mod delete_vectors;
mod get_vectors;
mod list_vectors;
mod put_vectors;
mod query_vectors;
mod query_vectors_fusion;

pub use delete_vectors::*;
pub use get_vectors::*;
pub use list_vectors::*;
pub use put_vectors::*;
pub use query_vectors::*;
pub use query_vectors_fusion::*;
