//! The HTTP middleware stack, in the order the Python application applied it.
//!
//! Execution order (outermost first): security headers → request id → trusted host → CORS →
//! router. Each piece is a separate module so the order can be read in one place in
//! `kuytu-api::app` instead of being implied by `add_middleware` call ordering.

mod error_bodies;
mod request_id;
mod security_headers;
mod trusted_host;

pub use error_bodies::normalize_error_bodies;
pub use request_id::{REQUEST_ID_HEADER, RequestId, add_request_id};
pub use security_headers::security_headers;
pub use trusted_host::trusted_host;
