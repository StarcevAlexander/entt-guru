#![deny(missing_docs)]

//! EnTT-style entity-component registry: recycled entity ids, typed
//! sparse-set component pools, multi-component views, exclusions and an
//! entity hierarchy. Zero dependencies.

pub mod registry;

pub use registry::{EntityId, Registry};
