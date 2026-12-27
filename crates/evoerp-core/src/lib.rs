//! EvoERP core: business semantics, domain model, JSON store, operations and action plans.
//!
//! This crate is the "ERP 业务语义层" of EvoERP. It is deliberately small and
//! dependency-light (`serde`, `serde_json`, `thiserror`, `chrono`) so that the
//! AI layer above it can be replaced without touching the business rules.

pub mod error;
pub mod model;
pub mod ops;
pub mod plan;
pub mod semantics;
pub mod store;

pub use error::{EvoError, Result};
pub use store::Store;
