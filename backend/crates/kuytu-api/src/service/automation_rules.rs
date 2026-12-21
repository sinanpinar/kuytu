//! The hard rules for automated moderation decisions — pure functions, no database.
//!
//! The n8n workflow may *ask* for anything; these functions decide what actually happens. Keeping
//! them pure makes every rule unit-testable and guarantees that an automation can never widen its
//! own powers (`memory-bank/reference/automation.md` §13).
//!
//! Ported verbatim from `app/services/automation_rules.py`; each refusal code maps to a 409.

use serde_json::Value;

use crate::service::settings::SettingsService;

/// Automation switched off.
pub const CODE_AUTOMATION_DISABLED: &str = "AUTOMATION_DISABLED";
/// Shadow mode: recommendations only.
pub const CODE_AUTOMATION_MODE_SHADOW: &str = "AUTOMATION_MODE_SHADOW";
/// Assist mode: recommendations only.
pub const CODE_AUTOMATION_MODE_ASSIST: &str = "AUTOMATION_MODE_ASSIST";
/// A rule refused the decision.
pub const CODE_AUTOMATION_RULES_REFUSED: &str = "AUTOMATION_RULES_REFUSED";
/// A human already decided the case.
pub const CODE_HUMAN_RESOLVED: &str = "HUMAN_RESOLVED";

/// The four modes, in increasing authority.
pub const MODE_OFF: &str = "off";
/// See [`MODE_OFF`].
pub const MODE_SHADOW: &str = "shadow";
/// See [`MODE_OFF`].
pub const MODE_ASSIST: &str = "assist";
/// See [`MODE_OFF`].
pub const MODE_AUTO: &str = "auto";
/// Every legal value of `AUTOMATION_MODE`.
pub const MODES: [&str; 4] = [MODE_OFF, MODE_SHADOW, MODE_ASSIST, MODE_AUTO];

/// The decisions a review may carry.
pub const DECISION_APPROVE: &str = "approve";
/// See [`DECISION_APPROVE`].
pub const DECISION_REJECT: &str = "reject";
/// See [`DECISION_APPROVE`].
pub const DECISION_NEEDS_HUMAN: &str = "needs_human";
/// See [`DECISION_APPROVE`].
pub const DECISION_ERROR: &str = "error";
/// Every legal decision.
pub const DECISIONS: [&str; 4] = [
    DECISION_APPROVE,
    DECISION_REJECT,
    DECISION_NEEDS_HUMAN,
    DECISION_ERROR,
];

/// The `ai_status` a review leaves on its case.
pub const AI_STATUS_AUTO_APPROVED: &str = "auto_approved";
/// See [`AI_STATUS_AUTO_APPROVED`].
pub const AI_STATUS_AUTO_REJECTED: &str = "auto_rejected";
/// See [`AI_STATUS_AUTO_APPROVED`].
pub const AI_STATUS_NEEDS_HUMAN: &str = "needs_human";
/// See [`AI_STATUS_AUTO_APPROVED`].
pub const AI_STATUS_ERROR: &str = "error";
/// See [`AI_STATUS_AUTO_APPROVED`].
pub const AI_STATUS_HUMAN_RESOLVED: &str = "human_resolved";

/// Case priority.
pub const PRIORITY_NORMAL: &str = "normal";
/// See [`PRIORITY_NORMAL`].
pub const PRIORITY_HIGH: &str = "high";

/// The outcome of a rule check: allowed, or a refusal code and a human sentence.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Verdict {
    pub allowed: bool,
    pub code: &'static str,
    pub message: String,
}

impl Verdict {
    /// The case where the rule let the action through.
    pub fn allow() -> Self {
        Self {
            allowed: true,
            code: "",
            message: String::new(),
        }
    }

    /// A refusal with its 409 code and sentence.
    pub fn refuse(code: &'static str, message: impl Into<String>) -> Self {
        Self {
            allowed: false,
            code,
            message: message.into(),
        }
    }
}

/// Split a configured CSV setting into trimmed, non-empty, lower-cased entries.
pub fn csv_values(settings: &SettingsService, key: &str) -> Vec<String> {
    settings
        .get_str(key)
        .split(',')
        .map(|item| item.trim().to_lowercase())
        .filter(|item| !item.is_empty())
        .collect()
}

/// Flags that always escalate to a human, whatever the caller decided.
///
/// A policy clause matches a configured code when it equals it, starts with it, or contains it —
/// `csam_suspected` therefore matches `csam`. Copyright reports are always flagged.
pub fn forced_human_flags(
    settings: &SettingsService,
    codes: &[String],
    policy_clause: Option<&str>,
    report_kind: Option<&str>,
) -> Vec<String> {
    let configured = csv_values(settings, "AUTOMATION_FORCED_HUMAN_CODES");
    let mut flags: Vec<String> = Vec::new();

    let add = |value: Option<&str>, flags: &mut Vec<String>| {
        let Some(candidate) = value.map(str::trim).filter(|value| !value.is_empty()) else {
            return;
        };
        let candidate = candidate.to_lowercase();
        for code in &configured {
            if candidate == *code || candidate.starts_with(code) || candidate.contains(code) {
                if !flags.contains(code) {
                    flags.push(code.clone());
                }
                return;
            }
        }
    };

    for code in codes {
        add(Some(code.as_str()), &mut flags);
    }
    add(policy_clause, &mut flags);
    if report_kind == Some("copyright") && !flags.iter().any(|flag| flag == "copyright") {
        flags.push("copyright".to_owned());
    }
    flags
}

/// May an automation record a review at all?
pub fn mode_allows_review(mode: &str) -> Verdict {
    if mode == MODE_OFF {
        return Verdict::refuse(CODE_AUTOMATION_DISABLED, "Automation is switched off");
    }
    Verdict::allow()
}

/// May an automation apply an approve/reject?
pub fn mode_allows_decision(mode: &str) -> Verdict {
    match mode {
        MODE_AUTO => Verdict::allow(),
        MODE_OFF => Verdict::refuse(CODE_AUTOMATION_DISABLED, "Automation is switched off"),
        MODE_SHADOW => Verdict::refuse(
            CODE_AUTOMATION_MODE_SHADOW,
            "Automation is in shadow mode: decisions are recommendations only",
        ),
        MODE_ASSIST => Verdict::refuse(
            CODE_AUTOMATION_MODE_ASSIST,
            "Automation is in assist mode: decisions are recommendations only",
        ),
        _ => Verdict::refuse(CODE_AUTOMATION_DISABLED, "Automation may not decide"),
    }
}

/// A service account may never change a case a human already resolved.
pub fn human_resolution_lock(ai_status: &str, automated: bool) -> Verdict {
    if automated && ai_status == AI_STATUS_HUMAN_RESOLVED {
        return Verdict::refuse(
            CODE_HUMAN_RESOLVED,
            "A human moderator already decided this case",
        );
    }
    Verdict::allow()
}

/// A report is triaged, not published: an approve/reject on it becomes `needs_human`.
pub fn decision_for_report(report_kind: Option<&str>, decision: &str) -> String {
    if report_kind == Some("copyright") {
        return DECISION_NEEDS_HUMAN.to_owned();
    }
    if report_kind.is_some() && (decision == DECISION_APPROVE || decision == DECISION_REJECT) {
        return DECISION_NEEDS_HUMAN.to_owned();
    }
    decision.to_owned()
}

/// True when every check passed; `false` for an empty list (a missing check is not a pass).
fn checks_all_pass(checks: &[Value]) -> bool {
    !checks.is_empty()
        && checks.iter().all(|check| {
            check
                .get("result")
                .and_then(Value::as_str)
                .map(|result| result.trim().eq_ignore_ascii_case("pass"))
                .unwrap_or(false)
        })
}

/// Automated approval requires every rule in §13.2.
pub fn evaluate_approve(
    settings: &SettingsService,
    target_type: &str,
    confidence: Option<f64>,
    checks: &[Value],
    priority: &str,
    forced_flags: &[String],
) -> Verdict {
    if target_type != "story" {
        return Verdict::refuse(
            CODE_AUTOMATION_RULES_REFUSED,
            "Only stories can be auto-approved",
        );
    }
    if !forced_flags.is_empty() {
        return Verdict::refuse(
            CODE_AUTOMATION_RULES_REFUSED,
            format!("Forced human review: {}", forced_flags.join(", ")),
        );
    }
    if priority == PRIORITY_HIGH {
        return Verdict::refuse(
            CODE_AUTOMATION_RULES_REFUSED,
            "High-priority cases need a human",
        );
    }
    let threshold = settings
        .get_str("AUTOMATION_AUTO_APPROVE_MIN_CONFIDENCE")
        .trim()
        .parse::<f64>()
        .unwrap_or(0.9);
    if confidence.is_none_or(|value| value < threshold) {
        return Verdict::refuse(
            CODE_AUTOMATION_RULES_REFUSED,
            "Confidence below the threshold",
        );
    }
    if !checks_all_pass(checks) {
        return Verdict::refuse(
            CODE_AUTOMATION_RULES_REFUSED,
            "Every check must pass; none may be unknown or failing",
        );
    }
    Verdict::allow()
}

/// Automated rejection requires evidence and a reason, plus the confidence threshold *or* a rule
/// hit.
pub fn evaluate_reject(
    settings: &SettingsService,
    confidence: Option<f64>,
    reasons: &[Value],
    summary: Option<&str>,
) -> Verdict {
    let has_evidence = reasons.iter().any(|reason| {
        reason
            .get("evidence_excerpt")
            .and_then(Value::as_str)
            .map(|excerpt| !excerpt.trim().is_empty())
            .unwrap_or(false)
    });
    if !has_evidence {
        return Verdict::refuse(
            CODE_AUTOMATION_RULES_REFUSED,
            "A rejection needs at least one evidence excerpt",
        );
    }
    if summary
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .is_none()
    {
        return Verdict::refuse(CODE_AUTOMATION_RULES_REFUSED, "A rejection needs a reason");
    }
    let hit_codes = csv_values(settings, "AUTOMATION_REJECT_HIT_CODES");
    let has_rule_hit = reasons.iter().any(|reason| {
        reason
            .get("code")
            .and_then(Value::as_str)
            .map(|code| hit_codes.contains(&code.trim().to_lowercase()))
            .unwrap_or(false)
    });
    let threshold = settings
        .get_str("AUTOMATION_AUTO_REJECT_MIN_CONFIDENCE")
        .trim()
        .parse::<f64>()
        .unwrap_or(0.9);
    if !has_rule_hit && confidence.is_none_or(|value| value < threshold) {
        return Verdict::refuse(
            CODE_AUTOMATION_RULES_REFUSED,
            "A rejection without a rule hit needs high confidence",
        );
    }
    Verdict::allow()
}

/// The `ai_status` a review leaves on the case; `None` means "leave it unchanged".
pub fn ai_status_for_decision(decision: &str, applied: bool) -> Option<&'static str> {
    match decision {
        DECISION_NEEDS_HUMAN => Some(AI_STATUS_NEEDS_HUMAN),
        DECISION_ERROR => Some(AI_STATUS_ERROR),
        _ if !applied => None,
        DECISION_APPROVE => Some(AI_STATUS_AUTO_APPROVED),
        _ => Some(AI_STATUS_AUTO_REJECTED),
    }
}

/// Forced cases are always high priority; an unknown value falls back to normal.
pub fn normalize_priority(priority: Option<&str>, forced_flags: &[String]) -> String {
    if !forced_flags.is_empty() {
        return PRIORITY_HIGH.to_owned();
    }
    match priority {
        Some(PRIORITY_HIGH) => PRIORITY_HIGH.to_owned(),
        _ => PRIORITY_NORMAL.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn settings(pairs: &[(&str, &str)]) -> SettingsService {
        SettingsService::from_map(
            pairs
                .iter()
                .map(|(key, value)| ((*key).to_owned(), (*value).to_owned()))
                .collect::<HashMap<_, _>>(),
        )
    }

    #[test]
    fn a_forced_code_escalates_and_raises_the_priority() {
        let service = settings(&[("AUTOMATION_FORCED_HUMAN_CODES", "csam,self_harm")]);
        let flags = forced_human_flags(&service, &["csam_suspected".to_owned()], None, None);
        assert_eq!(flags, vec!["csam".to_owned()]);
        assert_eq!(normalize_priority(None, &flags), PRIORITY_HIGH);
    }

    #[test]
    fn a_copyright_report_is_always_forced() {
        let service = settings(&[("AUTOMATION_FORCED_HUMAN_CODES", "csam")]);
        let flags = forced_human_flags(&service, &[], None, Some("copyright"));
        assert_eq!(flags, vec!["copyright".to_owned()]);
    }

    #[test]
    fn shadow_and_assist_may_read_but_not_decide() {
        assert!(mode_allows_review(MODE_SHADOW).allowed);
        assert!(!mode_allows_review(MODE_OFF).allowed);
        assert_eq!(
            mode_allows_decision(MODE_SHADOW).code,
            CODE_AUTOMATION_MODE_SHADOW
        );
        assert_eq!(
            mode_allows_decision(MODE_ASSIST).code,
            CODE_AUTOMATION_MODE_ASSIST
        );
        assert!(mode_allows_decision(MODE_AUTO).allowed);
    }

    #[test]
    fn approval_needs_a_story_and_every_check_passing() {
        let service = settings(&[("AUTOMATION_AUTO_APPROVE_MIN_CONFIDENCE", "0.9")]);
        let pass = vec![serde_json::json!({"name": "age", "result": "pass"})];
        assert!(evaluate_approve(&service, "story", Some(0.95), &pass, "normal", &[]).allowed);
        // A chapter may never be auto-approved on its own.
        assert!(!evaluate_approve(&service, "chapter", Some(0.99), &pass, "normal", &[]).allowed);
        // An unknown check is not a pass.
        let unknown = vec![serde_json::json!({"name": "age", "result": "unknown"})];
        assert!(!evaluate_approve(&service, "story", Some(0.99), &unknown, "normal", &[]).allowed);
        // Low confidence is refused.
        assert!(!evaluate_approve(&service, "story", Some(0.5), &pass, "normal", &[]).allowed);
    }

    #[test]
    fn a_rejection_needs_evidence_and_a_reason() {
        let service = settings(&[("AUTOMATION_AUTO_REJECT_MIN_CONFIDENCE", "0.9")]);
        let with_evidence = vec![serde_json::json!({
            "code": "banned_term",
            "severity": "high",
            "evidence_excerpt": "a phrase"
        })];
        assert!(evaluate_reject(&service, Some(0.95), &with_evidence, Some("bad")).allowed);
        assert!(!evaluate_reject(&service, Some(0.95), &with_evidence, Some("  ")).allowed);
        let without_evidence = vec![serde_json::json!({
            "code": "banned_term",
            "severity": "high",
            "evidence_excerpt": ""
        })];
        assert!(!evaluate_reject(&service, Some(0.99), &without_evidence, Some("bad")).allowed);
    }

    #[test]
    fn the_ai_status_only_moves_when_a_decision_was_applied() {
        assert_eq!(ai_status_for_decision(DECISION_APPROVE, false), None);
        assert_eq!(
            ai_status_for_decision(DECISION_APPROVE, true),
            Some(AI_STATUS_AUTO_APPROVED)
        );
        assert_eq!(
            ai_status_for_decision(DECISION_NEEDS_HUMAN, false),
            Some(AI_STATUS_NEEDS_HUMAN)
        );
    }

    #[test]
    fn a_report_decision_can_only_be_needs_human() {
        assert_eq!(
            decision_for_report(Some("content"), "approve"),
            DECISION_NEEDS_HUMAN
        );
        assert_eq!(
            decision_for_report(Some("copyright"), "reject"),
            DECISION_NEEDS_HUMAN
        );
        assert_eq!(decision_for_report(None, "approve"), "approve");
    }
}
