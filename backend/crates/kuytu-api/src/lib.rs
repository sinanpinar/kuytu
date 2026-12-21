//! Kuytu HTTP API (ADR-060).
//!
//! Exposed as a library as well as a binary so integration tests can build the router without
//! starting a process. The layering rule is the project's: `routes` translate HTTP, `service`
//! owns the rules, `repo` only queries, `model` is the row shape and `dto` is the wire shape.

pub mod app;
pub mod dto;
pub mod extract;
pub mod migrate;
pub mod model;
pub mod openapi;
pub mod rate_limit;
pub mod repo;
pub mod routes;
pub mod service;
pub mod worker;
