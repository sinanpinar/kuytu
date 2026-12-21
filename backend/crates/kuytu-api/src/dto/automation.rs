//! Wire shapes for the automation console: mode, outbox health and service accounts.
//!
//! These endpoints used to answer a `serde_json::Value`, which made the OpenAPI document
//! describe them as `{}`. A generated TypeScript client then had no type to offer, so the
//! frontend hand-wrote the interfaces for three endpoints it does not own. The structs below
//! are the same payloads with the field order the `json!` macro used to produce.

use serde::Serialize;
use serde_json::Value;
use utoipa::ToSchema;

/// Outbox health counters.
#[derive(Debug, Serialize, ToSchema)]
pub struct OutboxCountsDto {
    pub pending: i64,
    pub failed: i64,
    /// Rows a dispatcher holds right now (a claim with a lease, ADR-121). A number that stays above
    /// zero while `pending` is zero means a claim is stuck.
    pub processing: i64,
    /// Every dead row, ever. Cumulative and therefore never falling; read it with `dead_24h`.
    pub dead: i64,
    /// Dead rows whose final attempt was in the last 24 hours — the number the panel alarms on.
    pub dead_24h: i64,
    pub delivered_24h: i64,
    // `null` when nothing is queued: "never" is not a timestamp.
    pub oldest_pending_at: Option<String>,
}

/// One recent decision the automation channel made.
#[derive(Debug, Serialize, ToSchema)]
pub struct AutomatedDecisionDto {
    pub review_id: i64,
    pub target_type: String,
    pub target_id: i64,
    pub decision: String,
    pub confidence: Option<f64>,
    pub priority: String,
    pub created_at: String,
}

/// How often the automation channel agreed with human moderators.
#[derive(Debug, Serialize, ToSchema)]
pub struct AgreementStatsDto {
    pub compared: i64,
    pub agreed: i64,
    /// `null` until at least one decision has been compared.
    pub rate: Option<f64>,
}

/// `GET /admin/automation/status` — the automation console payload.
#[derive(Debug, Serialize, ToSchema)]
pub struct AutomationStatusDto {
    pub mode: String,
    pub mode_updated_at: Option<String>,
    pub n8n_enabled: bool,
    /// The `story.submitted` webhook the backend posts to, when one is configured.
    pub webhook_base_url: String,
    /// Every event type this build emits, for the outbox filter. Served here so the console does
    /// not keep a second copy of the wire vocabulary.
    pub event_types: Vec<String>,
    pub outbox: OutboxCountsDto,
    pub recent_automated_decisions: Vec<AutomatedDecisionDto>,
    pub agreement: AgreementStatsDto,
}

/// One outbox row: identifiers only, never the whole payload.
#[derive(Debug, Serialize, ToSchema)]
pub struct OutboxEventDto {
    pub id: String,
    #[serde(rename = "type")]
    pub event_type: String,
    pub status: String,
    pub attempts: i64,
    pub next_attempt_at: String,
    pub last_error: Option<String>,
    pub created_at: String,
    pub delivered_at: Option<String>,
    /// The ids the event carries (`story_id`, `report_id`, …), as sent to n8n.
    #[schema(value_type = Object)]
    pub target: serde_json::Map<String, Value>,
}

/// One key of a service account.
#[derive(Debug, Serialize, ToSchema)]
pub struct ServiceKeyDto {
    pub id: i64,
    pub prefix: String,
    pub label: Option<String>,
    pub created_at: String,
    pub last_used_at: Option<String>,
    pub last_used_ip: Option<String>,
    pub expires_at: Option<String>,
    pub revoked_at: Option<String>,
}

/// One service account with its keys.
#[derive(Debug, Serialize, ToSchema)]
pub struct ServiceAccountDto {
    pub id: i64,
    pub name: String,
    pub scopes: Vec<String>,
    pub is_active: bool,
    pub created_at: String,
    pub keys: Vec<ServiceKeyDto>,
}
