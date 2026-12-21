//! The review engine: one stored decision, its hard rules, and the case bundle a reviewer reads.
//!
//! Three things make this module the heart of the automation layer:
//!
//! * **the caller never decides alone** — `automation_rules` turns a requested decision into the
//!   effective one (forced human flags, report coercion, mode gating, confidence and evidence);
//! * **a human decision wins** — a resolve records `ai_human_agreed`, so the console can show how
//!   often automation and people agreed;
//! * **replay is free** — the review is keyed by `{target}:{revision}:{source}`, so a retried n8n
//!   callback answers the row it already wrote instead of writing a second one.
//!
//! Ported from `app/services/review.py`; the contract lives in `memory-bank/reference/automation.md`.

use kuytu_core::error::ApiError;
use serde_json::json;
use sqlx::MySqlPool;

use crate::dto::chapter::ChapterDto;
use crate::dto::review::{
    AuthorDeclaration, AuthorHistory, BannedTermHit, CaseStateDto, ChapterContextDto,
    ChapterContextItem, ChapterStoryInfo, ReviewCreateRequest, ReviewDto, SanctionCounts,
    StoryContextDto,
};
use crate::dto::story::StoryDto;
use crate::extract::actor::Actor;
use crate::repo::banned_term as banned_term_repo;
use crate::repo::case::{self as case_repo, CaseState};
use crate::repo::moderation as moderation_repo;
use crate::repo::{chapter as chapter_repo, story as story_repo};
use crate::service::automation_rules as rules;
use crate::service::moderation as moderation_service;
use crate::service::settings::SettingsService;
use crate::service::story as story_service;
use crate::service::validation;

/// A review source: the n8n model, the deterministic rule pass, or a person.
pub const SOURCE_AI: &str = "ai";
/// See [`SOURCE_AI`].
pub const SOURCE_RULE: &str = "rule";
/// See [`SOURCE_AI`].
pub const SOURCE_HUMAN: &str = "human";

const SEVERITIES: [&str; 4] = ["info", "low", "medium", "high"];
const CHECK_RESULTS: [&str; 3] = ["pass", "fail", "unknown"];

/// The automation mode, read straight from its own row (a mode change applies immediately).
pub async fn mode(pool: &MySqlPool) -> Result<String, ApiError> {
    Ok(crate::repo::automation::mode_row(pool)
        .await
        .map_err(ApiError::internal)?
        .map(|(value, _)| value)
        .unwrap_or_else(|| rules::MODE_SHADOW.to_owned()))
}

/// The target a review names, reduced to what the rules need.
struct Target {
    /// `story`, `chapter` or `report`.
    target_type: String,
    id: i64,
    revision: Option<i64>,
    ai_status: String,
    /// The report's own kind, when the target is a report.
    report_kind: Option<String>,
    policy_clause: Option<String>,
}

/// Load and check the target; a stale revision is a 409, not a silent write.
async fn resolve_target(pool: &MySqlPool, body: &ReviewCreateRequest) -> Result<Target, ApiError> {
    match body.target_type.as_str() {
        "story" => {
            let story = story_repo::get_by_id(pool, body.target_id)
                .await
                .map_err(ApiError::internal)?
                .filter(|row| row.deleted_at.is_none())
                .ok_or_else(|| ApiError::not_found("Story"))?;
            let revision = body.submission_revision.ok_or_else(|| {
                ApiError::validation("submission_revision is required for a story review")
                    .with_field("submission_revision")
            })?;
            if revision != story.submission_revision {
                return Err(ApiError::conflict(
                    "This review was written for an older submission revision",
                )
                .with_code("REVIEW_REVISION_STALE"));
            }
            Ok(Target {
                target_type: "story".to_owned(),
                id: story.id,
                revision: Some(story.submission_revision),
                ai_status: story.ai_status,
                report_kind: None,
                policy_clause: None,
            })
        }
        "chapter" => {
            let chapter = chapter_repo::get_by_id(pool, body.target_id)
                .await
                .map_err(ApiError::internal)?
                .filter(|row| row.deleted_at.is_none())
                .ok_or_else(|| ApiError::not_found("Chapter"))?;
            let story = story_repo::get_by_id(pool, chapter.story_id)
                .await
                .map_err(ApiError::internal)?
                .filter(|row| row.deleted_at.is_none())
                .ok_or_else(|| ApiError::not_found("Story"))?;
            if story.status != "published" {
                return Err(ApiError::conflict(
                    "A chapter is reviewed on its own only once its story is published",
                ));
            }
            let revision = body.submission_revision.ok_or_else(|| {
                ApiError::validation("submission_revision is required for a chapter review")
                    .with_field("submission_revision")
            })?;
            if revision != chapter.submission_revision {
                return Err(ApiError::conflict(
                    "This review was written for an older chapter revision",
                )
                .with_code("REVIEW_REVISION_STALE"));
            }
            Ok(Target {
                target_type: "chapter".to_owned(),
                id: chapter.id,
                revision: Some(chapter.submission_revision),
                ai_status: chapter.ai_status,
                report_kind: None,
                policy_clause: None,
            })
        }
        "report" => {
            let kind = body.report_kind.as_deref().unwrap_or("");
            if !["content", "copyright", "error"].contains(&kind) {
                return Err(
                    ApiError::validation("report_kind is required for a report review")
                        .with_field("report_kind"),
                );
            }
            let report = moderation_repo::report(pool, kind, body.target_id)
                .await
                .map_err(ApiError::internal)?
                .ok_or_else(|| {
                    ApiError::not_found(match kind {
                        "copyright" => "Copyright report",
                        "error" => "Error report",
                        _ => "Content report",
                    })
                })?;
            Ok(Target {
                target_type: "report".to_owned(),
                id: report.id,
                revision: None,
                ai_status: report.ai_status,
                report_kind: Some(kind.to_owned()),
                policy_clause: report.policy_clause,
            })
        }
        _ => Err(ApiError::validation("Invalid review target type").with_field("target_type")),
    }
}

/// Refuse a source the caller may not write.
fn ensure_source(actor: &Actor, source: &str) -> Result<(), ApiError> {
    if ![SOURCE_AI, SOURCE_RULE, SOURCE_HUMAN].contains(&source) {
        return Err(
            ApiError::validation("String should match pattern '^(ai|rule|human)$'")
                .with_field("source"),
        );
    }
    if actor.automated() && source == SOURCE_HUMAN {
        return Err(ApiError::forbidden(
            "A service key cannot write a human review",
        ));
    }
    if !actor.automated() && (source == SOURCE_AI || source == SOURCE_RULE) {
        return Err(ApiError::forbidden(
            "Only a service key can write an AI or rule review",
        ));
    }
    Ok(())
}

/// Normalise `reasons`, refusing an unknown severity or an over-long code.
fn validate_reasons(reasons: &[serde_json::Value]) -> Result<Vec<serde_json::Value>, ApiError> {
    let mut cleaned = Vec::with_capacity(reasons.len());
    for reason in reasons {
        let code = reason
            .get("code")
            .and_then(serde_json::Value::as_str)
            .unwrap_or("")
            .trim()
            .to_owned();
        if code.is_empty() || code.len() > 64 {
            return Err(ApiError::validation(
                "Every reason needs a code of at most 64 characters",
            ));
        }
        let severity = reason
            .get("severity")
            .and_then(serde_json::Value::as_str)
            .unwrap_or("info")
            .trim()
            .to_lowercase();
        if !SEVERITIES.contains(&severity.as_str()) {
            return Err(ApiError::validation(format!(
                "reason.severity must be one of {}",
                SEVERITIES.join(", ")
            )));
        }
        let excerpt = reason
            .get("evidence_excerpt")
            .and_then(serde_json::Value::as_str)
            .unwrap_or("");
        if excerpt.chars().count() > 300 {
            return Err(ApiError::validation(
                "evidence_excerpt must be at most 300 characters",
            ));
        }
        cleaned.push(json!({
            "code": code,
            "severity": severity,
            "evidence_excerpt": excerpt,
        }));
    }
    Ok(cleaned)
}

/// Normalise `checks`, refusing an unknown result.
fn validate_checks(checks: &[serde_json::Value]) -> Result<Vec<serde_json::Value>, ApiError> {
    let mut cleaned = Vec::with_capacity(checks.len());
    for check in checks {
        let name = check
            .get("name")
            .and_then(serde_json::Value::as_str)
            .unwrap_or("")
            .trim()
            .to_owned();
        if name.is_empty() || name.len() > 64 {
            return Err(ApiError::validation(
                "Every check needs a name of at most 64 characters",
            ));
        }
        let result = check
            .get("result")
            .and_then(serde_json::Value::as_str)
            .unwrap_or("")
            .trim()
            .to_lowercase();
        if !CHECK_RESULTS.contains(&result.as_str()) {
            return Err(ApiError::validation(format!(
                "check.result must be one of {}",
                CHECK_RESULTS.join(", ")
            )));
        }
        let detail: String = check
            .get("detail")
            .and_then(serde_json::Value::as_str)
            .unwrap_or("")
            .chars()
            .take(500)
            .collect();
        cleaned.push(json!({ "name": name, "result": result, "detail": detail }));
    }
    Ok(cleaned)
}

/// Write the case row after a review, keeping the columns the review did not decide.
async fn write_case_state(
    pool: &MySqlPool,
    target: &Target,
    ai_status: Option<&str>,
    priority: &str,
    applied: bool,
) -> Result<(), ApiError> {
    if !["story", "chapter", "report"].contains(&target.target_type.as_str()) {
        return Err(ApiError::validation("Unsupported case target"));
    }
    let mut state = case_repo::load(pool, &target.target_type, target.id)
        .await
        .map_err(ApiError::internal)?
        .unwrap_or_else(CaseState::fresh);
    state.priority = priority.to_owned();
    if let Some(ai_status) = ai_status {
        state.ai_status = ai_status.to_owned();
    }
    if applied {
        state.resolved_at = Some(chrono::Utc::now().naive_utc());
        state.resolved_by_id = None;
        state.ai_human_agreed = None;
    } else if matches!(
        ai_status,
        Some(rules::AI_STATUS_NEEDS_HUMAN | rules::AI_STATUS_ERROR)
    ) {
        state.resolved_at = None;
    }
    case_repo::set_state(pool, &target.target_type, target.id, &state)
        .await
        .map_err(ApiError::internal)
}

/// Record one review and, when the rules allow it, apply its decision.
pub async fn create_review(
    pool: &MySqlPool,
    settings: &SettingsService,
    actor: &Actor,
    body: &ReviewCreateRequest,
) -> Result<(ReviewDto, bool), ApiError> {
    ensure_source(actor, &body.source)?;
    let target = resolve_target(pool, body).await?;

    // An exact replay stays idempotent even after a human resolved the case; only a *new*
    // automated review is refused.
    let dedupe_key = format!(
        "{}:{}:{}:{}",
        target.target_type,
        target.id,
        target.revision.unwrap_or(0),
        body.source
    );
    if let Some(existing) = moderation_repo::review_by_dedupe(pool, &dedupe_key)
        .await
        .map_err(ApiError::internal)?
    {
        let dto = ReviewDto::from_row(&existing, None, &[], false, None, true);
        return Ok((dto, false));
    }

    let lock = rules::human_resolution_lock(&target.ai_status, actor.automated());
    if !lock.allowed {
        return Err(ApiError::conflict(lock.message).with_code(lock.code));
    }

    let current_mode = mode(pool).await?;
    if actor.automated() {
        let allowed = rules::mode_allows_review(&current_mode);
        if !allowed.allowed {
            return Err(ApiError::conflict(allowed.message).with_code(allowed.code));
        }
    }

    if !rules::DECISIONS.contains(&body.decision.as_str()) {
        return Err(ApiError::validation("Invalid review decision").with_field("decision"));
    }
    if body.decision == rules::DECISION_NEEDS_HUMAN
        && body
            .uncertainty_reason
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .is_none()
    {
        return Err(ApiError::validation(
            "uncertainty_reason is required when decision is needs_human",
        )
        .with_field("uncertainty_reason"));
    }
    if body.decision == rules::DECISION_ERROR
        && body
            .error_detail
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .is_none()
    {
        return Err(
            ApiError::validation("error_detail is required when decision is error")
                .with_field("error_detail"),
        );
    }

    let reasons = validate_reasons(&body.reasons)?;
    let checks = validate_checks(&body.checks)?;
    let codes: Vec<String> = reasons
        .iter()
        .filter_map(|reason| reason.get("code").and_then(serde_json::Value::as_str))
        .map(str::to_owned)
        .collect();
    let forced_flags = rules::forced_human_flags(
        settings,
        &codes,
        target
            .policy_clause
            .as_deref()
            .filter(|_| target.report_kind.as_deref() == Some("content")),
        target.report_kind.as_deref(),
    );
    let priority = rules::normalize_priority(Some(&body.priority), &forced_flags);

    // The caller's decision is a request; the effective one is what actually happens.
    let mut effective = body.decision.clone();
    if !forced_flags.is_empty() && effective != rules::DECISION_REJECT {
        effective = rules::DECISION_NEEDS_HUMAN.to_owned();
    } else if target.report_kind.is_some()
        && (effective == rules::DECISION_APPROVE || effective == rules::DECISION_REJECT)
    {
        effective = rules::decision_for_report(target.report_kind.as_deref(), &effective);
    }

    let mut applied = false;
    if actor.automated()
        && (effective == rules::DECISION_APPROVE || effective == rules::DECISION_REJECT)
    {
        let decision_allowed = rules::mode_allows_decision(&current_mode);
        if !decision_allowed.allowed {
            return Err(
                ApiError::conflict(decision_allowed.message).with_code(decision_allowed.code)
            );
        }
        let verdict = if effective == rules::DECISION_APPROVE {
            rules::evaluate_approve(
                settings,
                &target.target_type,
                body.confidence,
                &checks,
                &priority,
                &forced_flags,
            )
        } else {
            rules::evaluate_reject(settings, body.confidence, &reasons, body.summary.as_deref())
        };
        if !verdict.allowed {
            return Err(ApiError::conflict(verdict.message).with_code(verdict.code));
        }
        applied = true;
    }

    let ai_status = rules::ai_status_for_decision(&effective, applied);
    let summary = match body.summary.as_deref() {
        Some(value) => Some(
            validation::sanitize_multiline(value)
                .map_err(|message| ApiError::validation(message).with_field("summary"))?,
        ),
        None => None,
    };

    let (user_id, service_account_id) = actor.audit_actor();
    let stored = moderation_repo::create_review(
        pool,
        &moderation_repo::NewReview {
            target_type: &target.target_type,
            target_id: target.id,
            report_kind: target.report_kind.as_deref(),
            submission_revision: target.revision,
            source: &body.source,
            decision: &body.decision,
            automated: actor.automated(),
            priority: &priority,
            confidence: body.confidence,
            summary: summary.as_deref(),
            reasons: &reasons,
            checks: &checks,
            uncertainty_reason: body.uncertainty_reason.as_deref(),
            error_detail: body.error_detail.as_deref(),
            workflow_execution_id: body.workflow_execution_id.as_deref(),
            actor_user_id: user_id,
            service_account_id,
        },
    )
    .await
    .map_err(ApiError::internal)?;

    // A concurrent identical insert loses the unique race; answer the existing row.
    let Some(stored) = stored else {
        let existing = moderation_repo::review_by_dedupe(pool, &dedupe_key)
            .await
            .map_err(ApiError::internal)?
            .ok_or_else(|| ApiError::internal("review replay without a row"))?;
        let dto = ReviewDto::from_row(&existing, None, &[], false, None, true);
        return Ok((dto, false));
    };

    if applied {
        apply_decision(pool, &target, &effective, summary.as_deref(), &reasons).await?;
    }
    write_case_state(pool, &target, ai_status, &priority, applied).await?;

    crate::repo::audit::create_actor(
        pool,
        user_id,
        service_account_id,
        "moderation_review_create",
        &target.target_type,
        target.id,
        &json!({
            "review_id": stored.id,
            "decision": body.decision,
            "effective_decision": effective,
            "applied": applied,
            "priority": priority,
            "forced_flags": forced_flags,
            "submission_revision": target.revision,
            "automated": actor.automated(),
        }),
    )
    .await
    .map_err(ApiError::internal)?;

    Ok((
        ReviewDto::from_row(
            &stored,
            Some(&effective),
            &forced_flags,
            applied,
            ai_status,
            false,
        ),
        true,
    ))
}

/// Apply an automated approve/reject through the one decision implementation.
async fn apply_decision(
    pool: &MySqlPool,
    target: &Target,
    decision: &str,
    summary: Option<&str>,
    reasons: &[serde_json::Value],
) -> Result<(), ApiError> {
    let reason = summary
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_owned)
        .or_else(|| {
            reasons.iter().find_map(|reason| {
                reason
                    .get("evidence_excerpt")
                    .and_then(serde_json::Value::as_str)
                    .map(str::trim)
                    .filter(|value| !value.is_empty())
                    .map(str::to_owned)
            })
        })
        .unwrap_or_else(|| "Rejected by automated review".to_owned());

    match (target.target_type.as_str(), decision) {
        ("story", rules::DECISION_APPROVE) => {
            moderation_service::approve_story(pool, target.id, None).await?;
        }
        ("story", _) => {
            moderation_service::reject_story(pool, target.id, None, &reason).await?;
        }
        ("chapter", rules::DECISION_APPROVE) => {
            moderation_service::approve_chapter(pool, target.id, None).await?;
        }
        ("chapter", _) => {
            moderation_service::reject_chapter(pool, target.id, None, &reason).await?;
        }
        _ => {}
    }
    Ok(())
}

// ── Human decisions ────────────────────────────────────────────────────────

/// Refuse a decision taken against a revision the caller has not seen.
fn check_revision(expected: Option<i64>, current: i64, label: &str) -> Result<(), ApiError> {
    if expected.is_some_and(|value| value != current) {
        return Err(ApiError::conflict(format!(
            "{label} has moved to revision {current}; refresh before deciding"
        ))
        .with_code("REVISION_STALE"));
    }
    Ok(())
}

/// Whether the latest automated review agrees with this human decision (`None` without one).
async fn agreement_with_ai(
    pool: &MySqlPool,
    target_type: &str,
    target_id: i64,
    human_decision: &str,
) -> Result<Option<bool>, ApiError> {
    let latest = moderation_repo::latest_review(pool, target_type, target_id)
        .await
        .map_err(ApiError::internal)?;
    Ok(latest
        .filter(|review| review.automated)
        .map(|review| review.decision == human_decision))
}

/// A human approve/reject/unpublish of a story, with the agreement recorded.
pub async fn decide_story(
    pool: &MySqlPool,
    actor: &Actor,
    story_id: i64,
    decision: &str,
    reason: Option<&str>,
    body: Option<&crate::dto::review::DecisionRequest>,
) -> Result<StoryDto, ApiError> {
    let who = decider(actor, decision)?;
    let story = story_repo::get_by_id(pool, story_id)
        .await
        .map_err(ApiError::internal)?
        .filter(|row| row.deleted_at.is_none())
        .ok_or_else(|| ApiError::not_found("Story"))?;
    check_revision(
        body.and_then(|value| value.expected_revision),
        story.submission_revision,
        "The story",
    )?;

    match decision {
        rules::DECISION_APPROVE => {
            moderation_service::approve_story(pool, story_id, who.user_id).await?;
        }
        rules::DECISION_REJECT => {
            let reason = reason.unwrap_or("").trim();
            if reason.is_empty() {
                return Err(
                    ApiError::validation("A rejection reason is required").with_field("reason")
                );
            }
            moderation_service::reject_story(pool, story_id, who.user_id, reason).await?;
        }
        "unpublish" => {
            let reason = reason.unwrap_or("").trim();
            if reason.is_empty() {
                return Err(
                    ApiError::validation("An unpublish reason is required").with_field("reason")
                );
            }
            moderation_service::unpublish_story(pool, story_id, who.user_id, reason).await?;
        }
        _ => return Err(ApiError::validation("Unsupported decision")),
    }

    let agreed = agreement_with_ai(pool, "story", story_id, decision).await?;
    let mut state = case_repo::load(pool, "story", story_id)
        .await
        .map_err(ApiError::internal)?
        .unwrap_or_else(CaseState::fresh);
    state.ai_status = who.ai_status.to_owned();
    state.resolved_by_id = who.user_id;
    state.resolved_at = Some(chrono::Utc::now().naive_utc());
    state.ai_human_agreed = agreed;
    case_repo::set_state(pool, "story", story_id, &state)
        .await
        .map_err(ApiError::internal)?;
    crate::repo::audit::create_actor(
        pool,
        who.user_id,
        who.service_account_id,
        who.audit_action,
        "story",
        story_id,
        &json!({
            "decision": decision,
            "reason": reason,
            "ai_human_agreed": agreed,
            "automated": who.service_account_id.is_some(),
        }),
    )
    .await
    .map_err(ApiError::internal)?;
    let updated = story_repo::get_by_id(pool, story_id)
        .await
        .map_err(ApiError::internal)?
        .ok_or_else(|| ApiError::not_found("Story"))?;
    story_service::detail(pool, &updated).await
}

/// Who decided a case, and which status name says so.
///
/// A human is recorded as themselves and the case reads `human_resolved`. A machine — an automation
/// holding `moderation:decide` — is recorded against its service account, the case reads
/// `auto_approved`/`auto_rejected`, and `resolved_by_id` stays empty because no person resolved it.
/// This is what `reference/automation.md` promises and what the audit design asks for
/// ("a machine action lands in `audit_log` with `service_account_id` set").
struct Decider {
    user_id: Option<i64>,
    service_account_id: Option<i64>,
    ai_status: &'static str,
    /// The action name the audit row carries; a machine decision is not a human one.
    audit_action: &'static str,
}

/// Resolve the caller into a decider, refusing an actor that is neither.
fn decider(actor: &Actor, decision: &str) -> Result<Decider, ApiError> {
    let (user_id, service_account_id) = actor.audit_actor();
    if actor.automated() {
        let approved = decision == rules::DECISION_APPROVE;
        return Ok(Decider {
            user_id: None,
            service_account_id,
            ai_status: if approved {
                rules::AI_STATUS_AUTO_APPROVED
            } else {
                rules::AI_STATUS_AUTO_REJECTED
            },
            audit_action: "moderation_automated_decision",
        });
    }
    let user_id = user_id
        .ok_or_else(|| ApiError::forbidden("This action is reserved for human moderators"))?;
    Ok(Decider {
        user_id: Some(user_id),
        service_account_id: None,
        ai_status: rules::AI_STATUS_HUMAN_RESOLVED,
        audit_action: "moderation_human_decision",
    })
}

/// The chapter counterpart of [`decide_story`].
pub async fn decide_chapter(
    pool: &MySqlPool,
    actor: &Actor,
    chapter_id: i64,
    decision: &str,
    reason: Option<&str>,
    body: Option<&crate::dto::review::DecisionRequest>,
) -> Result<ChapterDto, ApiError> {
    let who = decider(actor, decision)?;
    let chapter = chapter_repo::get_by_id(pool, chapter_id)
        .await
        .map_err(ApiError::internal)?
        .filter(|row| row.deleted_at.is_none())
        .ok_or_else(|| ApiError::not_found("Chapter"))?;
    check_revision(
        body.and_then(|value| value.expected_revision),
        chapter.submission_revision,
        "The chapter",
    )?;

    match decision {
        rules::DECISION_APPROVE => {
            moderation_service::approve_chapter(pool, chapter_id, who.user_id).await?;
        }
        rules::DECISION_REJECT => {
            let reason = reason.unwrap_or("").trim();
            if reason.is_empty() {
                return Err(
                    ApiError::validation("A rejection reason is required").with_field("reason")
                );
            }
            moderation_service::reject_chapter(pool, chapter_id, who.user_id, reason).await?;
        }
        "unpublish" => {
            let reason = reason.unwrap_or("").trim();
            if reason.is_empty() {
                return Err(
                    ApiError::validation("An unpublish reason is required").with_field("reason")
                );
            }
            moderation_service::unpublish_chapter(pool, chapter_id, who.user_id, reason).await?;
        }
        _ => return Err(ApiError::validation("Unsupported decision")),
    }

    let agreed = agreement_with_ai(pool, "chapter", chapter_id, decision).await?;
    let mut state = case_repo::load(pool, "chapter", chapter_id)
        .await
        .map_err(ApiError::internal)?
        .unwrap_or_else(CaseState::fresh);
    state.ai_status = who.ai_status.to_owned();
    state.resolved_by_id = who.user_id;
    state.resolved_at = Some(chrono::Utc::now().naive_utc());
    state.ai_human_agreed = agreed;
    case_repo::set_state(pool, "chapter", chapter_id, &state)
        .await
        .map_err(ApiError::internal)?;
    crate::repo::audit::create_actor(
        pool,
        who.user_id,
        who.service_account_id,
        who.audit_action,
        "chapter",
        chapter_id,
        &json!({
            "decision": decision,
            "reason": reason,
            "ai_human_agreed": agreed,
            "automated": who.service_account_id.is_some(),
        }),
    )
    .await
    .map_err(ApiError::internal)?;
    let updated = chapter_repo::get_by_id(pool, chapter_id)
        .await
        .map_err(ApiError::internal)?
        .ok_or_else(|| ApiError::not_found("Chapter"))?;
    Ok(ChapterDto::from_row(&updated))
}

// ── Claim / release / reopen ───────────────────────────────────────────────

/// Claim a case: the reviewer takes it out of the shared pool.
///
/// Claiming your own case again is a no-op, so a double click cannot fail.
pub async fn claim(
    pool: &MySqlPool,
    actor: &Actor,
    target_type: &str,
    target_id: i64,
) -> Result<CaseStateDto, ApiError> {
    let user_id = actor.human_user_id()?;
    ensure_case_target(target_type)?;
    ensure_case_target_exists(pool, target_type, target_id).await?;
    let mut state = case_repo::load(pool, target_type, target_id)
        .await
        .map_err(ApiError::internal)?
        .unwrap_or_else(CaseState::fresh);
    if state.assigned_to_id == Some(user_id) {
        return Ok(state.into());
    }
    if let Some(assignee) = state.assigned_to_id {
        return Err(ApiError::conflict(format!(
            "This case is already assigned to user {assignee}"
        ))
        .with_code("CASE_ALREADY_CLAIMED"));
    }
    state.assigned_to_id = Some(user_id);
    case_repo::set_state(pool, target_type, target_id, &state)
        .await
        .map_err(ApiError::internal)?;
    crate::repo::audit::create(
        pool,
        user_id,
        "moderation_claim",
        target_type,
        target_id,
        &json!({ "assigned_to_id": user_id }),
    )
    .await
    .map_err(ApiError::internal)?;
    Ok(state.into())
}

/// Release a case you hold; an unassigned case is already released.
pub async fn release(
    pool: &MySqlPool,
    actor: &Actor,
    target_type: &str,
    target_id: i64,
) -> Result<CaseStateDto, ApiError> {
    let user_id = actor.human_user_id()?;
    ensure_case_target(target_type)?;
    ensure_case_target_exists(pool, target_type, target_id).await?;
    let mut state = case_repo::load(pool, target_type, target_id)
        .await
        .map_err(ApiError::internal)?
        .unwrap_or_else(CaseState::fresh);
    let Some(assignee) = state.assigned_to_id else {
        return Ok(state.into());
    };
    if assignee != user_id {
        return Err(ApiError::forbidden(
            "Only the moderator who claimed this case can release it",
        ));
    }
    state.assigned_to_id = None;
    case_repo::set_state(pool, target_type, target_id, &state)
        .await
        .map_err(ApiError::internal)?;
    crate::repo::audit::create(
        pool,
        user_id,
        "moderation_release",
        target_type,
        target_id,
        &json!({ "released_by": user_id }),
    )
    .await
    .map_err(ApiError::internal)?;
    Ok(state.into())
}

/// Only a story or a chapter can be claimed; a report is triaged through its own inbox.
fn ensure_case_target(target_type: &str) -> Result<(), ApiError> {
    if target_type != "story" && target_type != "chapter" {
        return Err(ApiError::validation(
            "Only stories and chapters can be claimed",
        ));
    }
    Ok(())
}

/// Refuse a claim or release on a target that does not exist.
///
/// The case state is keyed by `(target_type, target_id)` alone and has no foreign key: without
/// this check `claim` on an unknown id inserted a `moderation_cases` row for a story or chapter
/// that is not there, which nothing can ever resolve. A soft-deleted target is refused the same
/// way a deleted story reads as a 404 everywhere else.
async fn ensure_case_target_exists(
    pool: &MySqlPool,
    target_type: &str,
    target_id: i64,
) -> Result<(), ApiError> {
    let exists = match target_type {
        "story" => story_repo::get_by_id(pool, target_id)
            .await
            .map_err(ApiError::internal)?
            .is_some_and(|row| row.deleted_at.is_none()),
        "chapter" => chapter_repo::get_by_id(pool, target_id)
            .await
            .map_err(ApiError::internal)?
            .is_some_and(|row| row.deleted_at.is_none()),
        _ => false,
    };
    if exists {
        return Ok(());
    }
    Err(ApiError::not_found(if target_type == "chapter" {
        "Chapter"
    } else {
        "Story"
    }))
}

/// Reopen an automated decision: the story goes back to the human queue.
///
/// The status becomes `pending_review` — which hides a previously published story from readers while
/// keeping the approve path (which expects `pending_review`) usable.
pub async fn reopen_story(
    pool: &MySqlPool,
    actor: &Actor,
    story_id: i64,
    reason: &str,
) -> Result<StoryDto, ApiError> {
    let user_id = actor.human_user_id()?;
    let reason = required_reason(reason)?;
    let story = story_repo::get_by_id(pool, story_id)
        .await
        .map_err(ApiError::internal)?
        .filter(|row| row.deleted_at.is_none())
        .ok_or_else(|| ApiError::not_found("Story"))?;
    if story.ai_status != rules::AI_STATUS_AUTO_APPROVED
        && story.ai_status != rules::AI_STATUS_AUTO_REJECTED
    {
        return Err(
            ApiError::conflict("Only an automated decision can be reopened")
                .with_code("REOPEN_NOT_ALLOWED"),
        );
    }

    story_repo::update(
        pool,
        story_id,
        &story_repo::StoryChanges {
            status: Some("pending_review".to_owned()),
            submitted_at: Some(Some(chrono::Utc::now().naive_utc())),
            ..Default::default()
        },
    )
    .await
    .map_err(ApiError::internal)?;
    let mut state = case_repo::load(pool, "story", story_id)
        .await
        .map_err(ApiError::internal)?
        .unwrap_or_else(CaseState::fresh);
    state.ai_status = rules::AI_STATUS_NEEDS_HUMAN.to_owned();
    state.resolved_by_id = Some(user_id);
    state.resolved_at = Some(chrono::Utc::now().naive_utc());
    state.ai_human_agreed = Some(false);
    case_repo::set_state(pool, "story", story_id, &state)
        .await
        .map_err(ApiError::internal)?;
    crate::repo::audit::create(
        pool,
        user_id,
        "moderation_reopen",
        "story",
        story_id,
        &json!({ "reason": reason, "from": story.ai_status }),
    )
    .await
    .map_err(ApiError::internal)?;
    let updated = story_repo::get_by_id(pool, story_id)
        .await
        .map_err(ApiError::internal)?
        .ok_or_else(|| ApiError::not_found("Story"))?;
    story_service::detail(pool, &updated).await
}

/// The chapter counterpart of [`reopen_story`]; the story counter is refreshed too.
pub async fn reopen_chapter(
    pool: &MySqlPool,
    actor: &Actor,
    chapter_id: i64,
    reason: &str,
) -> Result<ChapterDto, ApiError> {
    let user_id = actor.human_user_id()?;
    let reason = required_reason(reason)?;
    let chapter = chapter_repo::get_by_id(pool, chapter_id)
        .await
        .map_err(ApiError::internal)?
        .filter(|row| row.deleted_at.is_none())
        .ok_or_else(|| ApiError::not_found("Chapter"))?;
    if chapter.ai_status != rules::AI_STATUS_AUTO_APPROVED
        && chapter.ai_status != rules::AI_STATUS_AUTO_REJECTED
    {
        return Err(
            ApiError::conflict("Only an automated decision can be reopened")
                .with_code("REOPEN_NOT_ALLOWED"),
        );
    }

    chapter_repo::update(
        pool,
        chapter_id,
        &chapter_repo::ChapterChanges {
            status: Some("pending_review".to_owned()),
            submitted_at: Some(Some(chrono::Utc::now().naive_utc())),
            ..Default::default()
        },
    )
    .await
    .map_err(ApiError::internal)?;
    let mut state = case_repo::load(pool, "chapter", chapter_id)
        .await
        .map_err(ApiError::internal)?
        .unwrap_or_else(CaseState::fresh);
    state.ai_status = rules::AI_STATUS_NEEDS_HUMAN.to_owned();
    state.resolved_by_id = Some(user_id);
    state.resolved_at = Some(chrono::Utc::now().naive_utc());
    state.ai_human_agreed = Some(false);
    case_repo::set_state(pool, "chapter", chapter_id, &state)
        .await
        .map_err(ApiError::internal)?;
    crate::service::word_count::refresh(pool, chapter.story_id).await?;
    crate::repo::audit::create(
        pool,
        user_id,
        "moderation_reopen",
        "chapter",
        chapter_id,
        &json!({ "reason": reason, "from": chapter.ai_status }),
    )
    .await
    .map_err(ApiError::internal)?;
    let updated = chapter_repo::get_by_id(pool, chapter_id)
        .await
        .map_err(ApiError::internal)?
        .ok_or_else(|| ApiError::not_found("Chapter"))?;
    Ok(ChapterDto::from_row(&updated))
}

/// A reopen reason is mandatory and sanitised.
fn required_reason(raw: &str) -> Result<String, ApiError> {
    let cleaned = validation::sanitize_multiline(raw)
        .map_err(|message| ApiError::validation(message).with_field("reason"))?;
    if cleaned.is_empty() {
        return Err(
            ApiError::validation("String should have at least 1 character").with_field("reason"),
        );
    }
    Ok(cleaned)
}

// ── Notes ──────────────────────────────────────────────────────────────────

/// Add a note (or a sanction proposal) to a case.
pub async fn add_note(
    pool: &MySqlPool,
    actor: &Actor,
    body: &crate::dto::review::NoteCreateRequest,
) -> Result<crate::dto::review::NoteDto, ApiError> {
    if !["story", "chapter", "report"].contains(&body.target_type.as_str()) {
        return Err(
            ApiError::validation("String should match pattern '^(story|chapter|report)$'")
                .with_field("target_type"),
        );
    }
    if !["note", "sanction_proposal"].contains(&body.kind.as_str()) {
        return Err(ApiError::validation(
            "String should match pattern '^(note|sanction_proposal)$'",
        )
        .with_field("kind"));
    }
    let text = validation::sanitize_multiline(&body.body)
        .map_err(|message| ApiError::validation(message).with_field("body"))?;
    if text.is_empty() {
        return Err(
            ApiError::validation("String should have at least 1 character").with_field("body"),
        );
    }
    if text.chars().count() > 2000 {
        return Err(
            ApiError::validation("String should have at most 2000 characters").with_field("body"),
        );
    }
    let (user_id, service_account_id) = actor.audit_actor();
    let row = moderation_repo::create_note_with_account(
        pool,
        &body.target_type,
        body.target_id,
        body.report_kind.as_deref(),
        &body.kind,
        &text,
        user_id,
        service_account_id,
    )
    .await
    .map_err(ApiError::internal)?;
    Ok(crate::dto::review::NoteDto::from_row(&row))
}

/// The notes of one case, oldest first.
pub async fn list_notes(
    pool: &MySqlPool,
    target_type: &str,
    target_id: i64,
    kind: Option<&str>,
    limit: u64,
) -> Result<Vec<crate::dto::review::NoteDto>, ApiError> {
    let rows = moderation_repo::notes_for(pool, target_type, target_id, kind, 0, limit)
        .await
        .map_err(ApiError::internal)?;
    Ok(rows
        .iter()
        .map(crate::dto::review::NoteDto::from_row)
        .collect())
}

// ── The case bundle ────────────────────────────────────────────────────────

/// A story's whole review bundle: chapters, author history, declaration, banned-term hits,
/// the review timeline and the notes.
pub async fn story_context(
    pool: &MySqlPool,
    settings: &SettingsService,
    story_id: i64,
) -> Result<StoryContextDto, ApiError> {
    let story = story_repo::get_by_id(pool, story_id)
        .await
        .map_err(ApiError::internal)?
        .filter(|row| row.deleted_at.is_none())
        .ok_or_else(|| ApiError::not_found("Story"))?;
    // A review sees every chapter of the story, drafts included.
    let filters = chapter_repo::ChapterFilters {
        story_id,
        visible_only: false,
    };
    let chapters = chapter_repo::list_by_story(pool, &filters, 0, 500)
        .await
        .map_err(ApiError::internal)?;
    let author = crate::repo::user::get_by_id(pool, story.author_id)
        .await
        .map_err(ApiError::internal)?;
    let story_payload = story_service::detail(pool, &story).await?;

    Ok(StoryContextDto {
        story: serde_json::to_value(&story_payload).map_err(ApiError::internal)?,
        submission_revision: story.submission_revision,
        automation_mode: mode(pool).await?,
        case: case_of(pool, "story", story_id).await?,
        chapters: chapters.iter().map(ChapterContextItem::from_row).collect(),
        author_history: author_history(pool, author.as_ref()).await?,
        author_declaration: declaration(story.author_declaration_at),
        banned_term_hits: banned_term_hits(pool, settings, &story, &chapters).await?,
        reviews: timeline(pool, "story", story_id).await?,
        notes: list_notes(pool, "story", story_id, None, 100).await?,
    })
}

/// The chapter counterpart of [`story_context`].
pub async fn chapter_context(
    pool: &MySqlPool,
    settings: &SettingsService,
    chapter_id: i64,
) -> Result<ChapterContextDto, ApiError> {
    let chapter = chapter_repo::get_by_id(pool, chapter_id)
        .await
        .map_err(ApiError::internal)?
        .filter(|row| row.deleted_at.is_none())
        .ok_or_else(|| ApiError::not_found("Chapter"))?;
    let story = story_repo::get_by_id(pool, chapter.story_id)
        .await
        .map_err(ApiError::internal)?
        .filter(|row| row.deleted_at.is_none())
        .ok_or_else(|| ApiError::not_found("Story"))?;
    let author = crate::repo::user::get_by_id(pool, story.author_id)
        .await
        .map_err(ApiError::internal)?;
    let categories = story_repo::categories_for_stories(pool, &[story.id])
        .await
        .map_err(ApiError::internal)?;
    let category_ids = categories
        .get(&story.id)
        .map(|rows| rows.iter().map(|row| row.id).collect())
        .unwrap_or_default();
    let chapters = vec![chapter.clone()];

    Ok(ChapterContextDto {
        chapter: ChapterContextItem::from_row(&chapter),
        story: ChapterStoryInfo {
            id: story.id,
            title: story.title.clone(),
            status: story.status.clone(),
            author_id: story.author_id,
            category_ids,
        },
        automation_mode: mode(pool).await?,
        case: case_of(pool, "chapter", chapter_id).await?,
        author_history: author_history(pool, author.as_ref()).await?,
        author_declaration: declaration(chapter.author_declaration_at),
        banned_term_hits: banned_term_hits(pool, settings, &story, &chapters).await?,
        reviews: timeline(pool, "chapter", chapter_id).await?,
        notes: list_notes(pool, "chapter", chapter_id, None, 100).await?,
    })
}

/// The case state of one target, defaulting to `unreviewed`.
async fn case_of(
    pool: &MySqlPool,
    target_type: &str,
    target_id: i64,
) -> Result<CaseStateDto, ApiError> {
    Ok(case_repo::load(pool, target_type, target_id)
        .await
        .map_err(ApiError::internal)?
        .unwrap_or_else(CaseState::fresh)
        .into())
}

/// The review timeline of a case, newest first.
async fn timeline(
    pool: &MySqlPool,
    target_type: &str,
    target_id: i64,
) -> Result<Vec<ReviewDto>, ApiError> {
    let rows = moderation_repo::review_timeline(pool, target_type, target_id, 50)
        .await
        .map_err(ApiError::internal)?;
    Ok(rows.iter().map(ReviewDto::timeline).collect())
}

/// Story counts, report counts and the sanction state of one author — counts only, never PII.
async fn author_history(
    pool: &MySqlPool,
    author: Option<&crate::model::user::UserRow>,
) -> Result<AuthorHistory, ApiError> {
    let Some(author) = author else {
        return Ok(AuthorHistory::default());
    };
    let counts = story_repo::author_story_counts(pool, author.id)
        .await
        .map_err(ApiError::internal)?;
    let content_reports = moderation_repo::reports_against_user(pool, author.id)
        .await
        .map_err(ApiError::internal)?;
    let now = chrono::Utc::now().naive_utc();
    Ok(AuthorHistory {
        stories_total: counts.0,
        stories_published: counts.1,
        stories_rejected: counts.2,
        content_reports,
        sanctions: SanctionCounts {
            bans: i64::from(author.banned_at.is_some()),
            suspensions: i64::from(author.suspended_until.is_some_and(|until| until > now)),
            shadow_banned: author.is_shadow_banned,
        },
        account_age_days: (now - author.created_at).num_days().max(0),
    })
}

/// The author's declaration timestamp.
fn declaration(declared_at: Option<chrono::NaiveDateTime>) -> AuthorDeclaration {
    AuthorDeclaration {
        declared_at: declared_at.map(|value| value.to_string()),
    }
}

/// Up to fifty banned-term hits over the title, the description and every chapter body.
async fn banned_term_hits(
    pool: &MySqlPool,
    settings: &SettingsService,
    story: &crate::model::story::StoryRow,
    chapters: &[crate::model::chapter::ChapterRow],
) -> Result<Vec<BannedTermHit>, ApiError> {
    let terms = banned_term_repo::all_terms(pool)
        .await
        .map_err(ApiError::internal)?;
    if terms.is_empty() {
        return Ok(Vec::new());
    }
    let mut fields: Vec<(&str, String, Option<i64>)> = vec![
        ("story.title", story.title.clone(), None),
        (
            "story.description",
            story.description.clone().unwrap_or_default(),
            None,
        ),
    ];
    fields.extend(
        chapters
            .iter()
            .map(|chapter| ("chapter.content", chapter.content.clone(), Some(chapter.id))),
    );

    let mut hits = Vec::new();
    for (field, text, chapter_id) in fields {
        if text.is_empty() {
            continue;
        }
        for (term, is_regex) in &terms {
            let Some((start, end)) = find_term(&text, term, *is_regex) else {
                continue;
            };
            hits.push(BannedTermHit {
                term: term.clone(),
                is_regex: *is_regex,
                field: field.to_owned(),
                chapter_id,
                excerpt: excerpt(&text, start, end),
                forced_human: !rules::forced_human_flags(
                    settings,
                    std::slice::from_ref(term),
                    None,
                    None,
                )
                .is_empty(),
            });
            if hits.len() >= 50 {
                return Ok(hits);
            }
        }
    }
    Ok(hits)
}

/// Locate one banned term: a literal substring, or a case-insensitive regex. An invalid stored
/// regex is skipped rather than failing the whole page.
fn find_term(text: &str, term: &str, is_regex: bool) -> Option<(usize, usize)> {
    if is_regex {
        let pattern = regex::RegexBuilder::new(term)
            .case_insensitive(true)
            .build()
            .ok()?;
        return pattern.find(text).map(|found| (found.start(), found.end()));
    }
    let lowered = text.to_lowercase();
    let offset = lowered.find(&term.to_lowercase())?;
    Some((offset, offset + term.len()))
}

/// ±40 characters around a hit, trimmed to 300 characters.
fn excerpt(text: &str, start: usize, end: usize) -> String {
    let left = start.saturating_sub(40);
    let right = (end + 40).min(text.len());
    // Byte boundaries are safe here: the offsets come from `find` on the same string.
    let slice = text.get(left..right).unwrap_or("");
    slice.trim().chars().take(300).collect()
}

// ── Report detail and triage ───────────────────────────────────────────────

/// `GET /reports/{kind}/{id}` — the report plus its case, reviews and notes.
///
/// A service key reading a **copyright** report sees it redacted: the reporter's name, address and
/// signature are personal data that an automation has no use for, and the DMCA fields are the one
/// place the API holds a third party's identity.
pub async fn report_detail(
    pool: &MySqlPool,
    actor: &Actor,
    kind: &str,
    report_id: i64,
) -> Result<crate::dto::review::ReportCaseDto, ApiError> {
    let row = moderation_repo::report(pool, kind, report_id)
        .await
        .map_err(ApiError::internal)?
        .ok_or_else(|| ApiError::not_found(report_label(kind)))?;
    let redacted = actor.automated() && kind == "copyright";
    let mut payload = serde_json::to_value(crate::dto::moderation::ReportDto::from_row(&row))
        .map_err(ApiError::internal)?;
    if redacted {
        for field in ["full_name", "contact_email", "signature"] {
            if let Some(object) = payload.as_object_mut() {
                object.insert(field.to_owned(), serde_json::Value::Null);
            }
        }
    }
    let latest = moderation_repo::latest_review(pool, "report", report_id)
        .await
        .map_err(ApiError::internal)?;
    Ok(crate::dto::review::ReportCaseDto {
        report: payload,
        kind: kind.to_owned(),
        redacted,
        case: case_of(pool, "report", report_id).await?,
        review: latest.as_ref().map(ReviewDto::timeline),
        reviews: timeline(pool, "report", report_id).await?,
        notes: list_notes(pool, "report", report_id, None, 100).await?,
    })
}

/// The sentence a missing report answers with.
fn report_label(kind: &str) -> &'static str {
    match kind {
        "copyright" => "Copyright report",
        "error" => "Error report",
        _ => "Content report",
    }
}

/// `PATCH /reports/{kind}/{id}` — a human triage or an automation's recommendation.
///
/// An automation may move `ai_status`/`priority`; it may not close a report, mark one
/// human-resolved or assign one — those are human decisions.
pub async fn update_report(
    pool: &MySqlPool,
    actor: &Actor,
    kind: &str,
    report_id: i64,
    body: &crate::dto::moderation::ReportUpdate,
) -> Result<crate::dto::moderation::ReportDto, ApiError> {
    let row = moderation_repo::report(pool, kind, report_id)
        .await
        .map_err(ApiError::internal)?
        .ok_or_else(|| ApiError::not_found(report_label(kind)))?;
    let statuses: &[&str] = match kind {
        "copyright" => &["open", "reviewing", "takedown", "dismissed"],
        "error" => &["open", "fixed", "dismissed"],
        _ => &["open", "reviewing", "resolved", "dismissed"],
    };
    let status = body.status.as_deref();
    if let Some(status) = status {
        if !statuses.contains(&status) {
            return Err(ApiError::validation(format!(
                "Invalid report status. Allowed values: {}",
                statuses.join(", ")
            ))
            .with_field("status"));
        }
    }
    let terminal = matches!(
        (kind, status),
        ("error", Some("fixed" | "dismissed"))
            | ("copyright", Some("takedown" | "dismissed"))
            | (_, Some("resolved" | "dismissed"))
    );
    if terminal
        && kind != "error"
        && body
            .resolution_note
            .as_deref()
            .unwrap_or("")
            .trim()
            .is_empty()
    {
        return Err(
            ApiError::validation("A resolution note is required to close a report")
                .with_field("resolution_note"),
        );
    }

    if actor.automated() {
        if body.ai_status.as_deref() == Some(rules::AI_STATUS_HUMAN_RESOLVED) {
            return Err(ApiError::forbidden(
                "A service key cannot mark a report human-resolved",
            ));
        }
        if terminal {
            return Err(ApiError::conflict(
                "Automated triage cannot close a report; a human must decide",
            )
            .with_code(rules::CODE_AUTOMATION_RULES_REFUSED));
        }
        if body.assigned_to_id.is_some() {
            return Err(ApiError::forbidden("A service key cannot assign a report"));
        }
    } else if let Some(assignee) = body.assigned_to_id
        && Some(assignee) != actor.user_id
    {
        return Err(ApiError::forbidden(
            "A moderator may only assign a report to themselves",
        ));
    }

    let note = body
        .resolution_note
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_owned);
    moderation_repo::update_report(pool, report_id, status, note.as_deref())
        .await
        .map_err(ApiError::internal)?;

    let mut state = case_repo::load(pool, "report", report_id)
        .await
        .map_err(ApiError::internal)?
        .unwrap_or_else(CaseState::fresh);
    if let Some(ai_status) = body.ai_status.as_deref() {
        state.ai_status = ai_status.to_owned();
    }
    if let Some(priority) = body.priority.as_deref() {
        state.priority = priority.to_owned();
    }
    if body.assigned_to_id.is_some() {
        state.assigned_to_id = body.assigned_to_id;
    }
    if terminal {
        state.resolved_at = Some(chrono::Utc::now().naive_utc());
        if actor.automated() {
            // Automation may not close a report at all (refused above), so this is unreachable;
            // it stays explicit so the branch reads like the contract.
            state.resolved_by_id = None;
        } else {
            state.ai_status = rules::AI_STATUS_HUMAN_RESOLVED.to_owned();
            state.resolved_by_id = actor.user_id;
            let agreed =
                agreement_with_ai(pool, "report", report_id, rules::DECISION_APPROVE).await?;
            state.ai_human_agreed = agreed;
        }
    }
    case_repo::set_state(pool, "report", report_id, &state)
        .await
        .map_err(ApiError::internal)?;

    if status == Some("takedown") {
        // A takedown decision removes the content from the catalog in the same request.
        match row.target_type.as_str() {
            "chapter" => {
                let chapter = chapter_repo::get_by_id(pool, row.target_id)
                    .await
                    .map_err(ApiError::internal)?;
                if let Some(chapter) = chapter.filter(|value| value.status == "published") {
                    moderation_service::unpublish_chapter(
                        pool,
                        chapter.id,
                        actor.user_id,
                        note.as_deref().unwrap_or("Copyright takedown"),
                    )
                    .await?;
                }
            }
            _ => {
                let story = story_repo::get_by_id(pool, row.target_id)
                    .await
                    .map_err(ApiError::internal)?;
                if let Some(story) = story.filter(|value| value.status == "published") {
                    moderation_service::unpublish_story(
                        pool,
                        story.id,
                        actor.user_id,
                        note.as_deref().unwrap_or("Copyright takedown"),
                    )
                    .await?;
                }
            }
        }
    }

    let (user_id, service_account_id) = actor.audit_actor();
    crate::repo::audit::create_actor(
        pool,
        user_id,
        service_account_id,
        "report_update",
        &format!("report_{kind}"),
        report_id,
        &json!({
            "from": row.status,
            "to": status,
            "automated": actor.automated(),
        }),
    )
    .await
    .map_err(ApiError::internal)?;

    let updated = moderation_repo::report(pool, kind, report_id)
        .await
        .map_err(ApiError::internal)?
        .ok_or_else(|| ApiError::not_found(report_label(kind)))?;
    let mut dto = crate::dto::moderation::ReportDto::from_row(&updated);
    dto.latest_review = moderation_repo::latest_review(pool, "report", report_id)
        .await
        .map_err(ApiError::internal)?
        .as_ref()
        .map(crate::dto::moderation::LatestReviewDto::from_row);
    Ok(dto)
}

#[cfg(test)]
mod decider_tests {
    use super::*;

    fn human() -> Actor {
        Actor {
            user_id: Some(7),
            service_account_id: None,
            service_key_id: None,
            role: "moderator".to_owned(),
            scopes: Vec::new(),
        }
    }

    fn machine(scopes: &[&str]) -> Actor {
        Actor {
            user_id: None,
            service_account_id: Some(3),
            service_key_id: Some(9),
            role: "service".to_owned(),
            scopes: scopes.iter().map(|scope| (*scope).to_owned()).collect(),
        }
    }

    #[test]
    fn a_human_decides_as_themselves() {
        let who = decider(&human(), rules::DECISION_APPROVE).expect("a human may decide");
        assert_eq!(who.user_id, Some(7));
        assert_eq!(who.service_account_id, None);
        assert_eq!(who.ai_status, rules::AI_STATUS_HUMAN_RESOLVED);
        assert_eq!(who.audit_action, "moderation_human_decision");
    }

    #[test]
    fn a_machine_decides_as_its_account() {
        // The documented contract (`reference/automation.md`): a `moderation:decide` key approves,
        // and the case says a machine did it rather than naming a person who did not.
        let approved = decider(&machine(&["moderation:decide"]), rules::DECISION_APPROVE)
            .expect("a scoped key may decide");
        assert_eq!(approved.user_id, None);
        assert_eq!(approved.service_account_id, Some(3));
        assert_eq!(approved.ai_status, rules::AI_STATUS_AUTO_APPROVED);
        assert_eq!(approved.audit_action, "moderation_automated_decision");

        let rejected = decider(&machine(&["moderation:decide"]), rules::DECISION_REJECT)
            .expect("a scoped key may decide");
        assert_eq!(rejected.ai_status, rules::AI_STATUS_AUTO_REJECTED);
    }

    #[test]
    fn an_actor_that_is_neither_is_refused() {
        let anonymous = Actor {
            user_id: None,
            service_account_id: None,
            service_key_id: None,
            role: "service".to_owned(),
            scopes: Vec::new(),
        };
        assert!(decider(&anonymous, rules::DECISION_APPROVE).is_err());
    }
}

#[cfg(test)]
mod helper_tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn reasons_are_normalised_and_validated() {
        let cleaned = validate_reasons(&[json!({
            "code": " csam ",
            "severity": "HIGH",
            "evidence_excerpt": "an excerpt"
        })])
        .expect("a valid reason");
        assert_eq!(cleaned[0]["code"], "csam");
        assert_eq!(cleaned[0]["severity"], "high");
        assert_eq!(cleaned[0]["evidence_excerpt"], "an excerpt");

        // `severity` defaults to `info`, the excerpt may be absent.
        let defaulted = validate_reasons(&[json!({ "code": "other" })]).expect("defaults");
        assert_eq!(defaulted[0]["severity"], "info");
        assert_eq!(defaulted[0]["evidence_excerpt"], "");

        let no_code = validate_reasons(&[json!({ "severity": "info" })]).unwrap_err();
        assert_eq!(no_code.status, http::StatusCode::UNPROCESSABLE_ENTITY);
        assert!(no_code.message.contains("code"), "{}", no_code.message);

        let long_code = validate_reasons(&[json!({ "code": "x".repeat(65) })]).unwrap_err();
        assert!(
            long_code.message.contains("at most 64"),
            "{}",
            long_code.message
        );

        let bad_severity =
            validate_reasons(&[json!({ "code": "csam", "severity": "extreme" })]).unwrap_err();
        assert!(
            bad_severity.message.contains("reason.severity"),
            "{}",
            bad_severity.message
        );

        let long_excerpt = validate_reasons(&[json!({
            "code": "csam",
            "evidence_excerpt": "x".repeat(301)
        })])
        .unwrap_err();
        assert!(
            long_excerpt.message.contains("300"),
            "{}",
            long_excerpt.message
        );
    }

    #[test]
    fn checks_are_normalised_and_validated() {
        let cleaned = validate_checks(&[json!({
            "name": " csam ",
            "result": "PASS",
            "detail": "x".repeat(600)
        })])
        .expect("a valid check");
        assert_eq!(cleaned[0]["name"], "csam");
        assert_eq!(cleaned[0]["result"], "pass");
        assert_eq!(cleaned[0]["detail"].as_str().unwrap().len(), 500);

        let no_name = validate_checks(&[json!({ "result": "pass" })]).unwrap_err();
        assert!(no_name.message.contains("name"), "{}", no_name.message);

        let bad_result =
            validate_checks(&[json!({ "name": "csam", "result": "maybe" })]).unwrap_err();
        assert!(
            bad_result.message.contains("check.result"),
            "{}",
            bad_result.message
        );
    }

    #[test]
    fn a_stale_revision_is_refused_and_a_missing_one_is_allowed() {
        assert!(check_revision(None, 4, "The story").is_ok());
        assert!(check_revision(Some(4), 4, "The story").is_ok());

        let stale = check_revision(Some(3), 4, "The story").unwrap_err();
        assert_eq!(stale.status, http::StatusCode::CONFLICT);
        assert_eq!(stale.code, "REVISION_STALE");
        assert!(stale.message.contains("revision 4"), "{}", stale.message);
    }

    #[test]
    fn only_stories_and_chapters_can_be_claimed() {
        assert!(ensure_case_target("story").is_ok());
        assert!(ensure_case_target("chapter").is_ok());
        let refused = ensure_case_target("report").unwrap_err();
        assert_eq!(refused.status, http::StatusCode::UNPROCESSABLE_ENTITY);
        assert!(refused.message.contains("stories"), "{}", refused.message);
    }

    #[test]
    fn a_reopen_reason_is_mandatory_and_sanitised() {
        assert_eq!(
            required_reason("  reader complaint  ").unwrap(),
            "reader complaint"
        );
        let blank = required_reason("   ").unwrap_err();
        assert_eq!(blank.field.as_deref(), Some("reason"));
        let markup = required_reason("<script>alert(1)</script>tone down").unwrap();
        assert!(!markup.contains("<script"), "{}", markup);
    }

    #[test]
    fn a_plain_term_is_found_case_insensitively() {
        assert_eq!(find_term("A Dragon Story", "dragon", false), Some((2, 8)));
        assert_eq!(find_term("A Dragon Story", "nope", false), None);
    }

    #[test]
    fn a_regex_term_is_found_and_a_bad_pattern_is_none() {
        let text = "the Dragon scene";
        let found = find_term(text, "drag[a-z]+", true).expect("a match");
        assert_eq!(&text[found.0..found.1], "Dragon");
        assert_eq!(find_term("abc", "(", true), None);
    }

    #[test]
    fn an_excerpt_keeps_the_match_and_stays_short() {
        let text = format!("{}needle{}", "a".repeat(100), "b".repeat(100));
        let found = find_term(&text, "needle", false).expect("a match");
        let shortened = excerpt(&text, found.0, found.1);
        assert!(shortened.contains("needle"));
        assert!(shortened.chars().count() <= 300);
        assert!(shortened.chars().count() < text.chars().count());
        assert_eq!(excerpt("short", 0, 5), "short");
    }

    #[test]
    fn a_missing_report_names_its_kind() {
        assert_eq!(report_label("copyright"), "Copyright report");
        assert_eq!(report_label("error"), "Error report");
        assert_eq!(report_label("content"), "Content report");
    }
}
