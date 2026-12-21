import { t, type MessagePath } from "@/lib/i18n";

/**
 * The single status vocabulary for API values. A page never prints a raw enum: it picks the map
 * for its domain and renders a `StatusBadge`. An unknown value falls back to the raw value with a
 * neutral tone, which is visible in review as a missing entry.
 */
export type StatusTone = "neutral" | "info" | "success" | "warning" | "danger" | "muted";
export type StatusEntry = { label: MessagePath; tone: StatusTone };
export type StatusMap = Record<string, StatusEntry>;

export const CONTENT_STATUS: StatusMap = {
  draft: { label: "studio.status.draft", tone: "neutral" },
  pending_review: { label: "studio.status.pending_review", tone: "info" },
  published: { label: "studio.status.published", tone: "success" },
  rejected: { label: "studio.status.rejected", tone: "danger" },
  unpublished: { label: "studio.status.unpublished", tone: "muted" },
};

export const ORDER_STATUS: StatusMap = {
  created: { label: "money.orderStatuses.created", tone: "neutral" },
  pending: { label: "money.orderStatuses.pending", tone: "info" },
  processing: { label: "money.orderStatuses.processing", tone: "info" },
  paid: { label: "money.orderStatuses.paid", tone: "success" },
  failed: { label: "money.orderStatuses.failed", tone: "danger" },
  expired: { label: "money.orderStatuses.expired", tone: "muted" },
  refunded: { label: "money.orderStatuses.refunded", tone: "muted" },
  chargeback: { label: "money.orderStatuses.chargeback", tone: "danger" },
};

export const SUBSCRIPTION_STATUS: StatusMap = {
  active: { label: "money.statusActive", tone: "success" },
  cancelled: { label: "money.statusCancelled", tone: "muted" },
  expired: { label: "money.statusExpired", tone: "muted" },
  past_due: { label: "money.statusPastDue", tone: "warning" },
};

export const PAYOUT_STATUS: StatusMap = {
  pending: { label: "money.payoutStatuses.pending", tone: "info" },
  approved: { label: "money.payoutStatuses.approved", tone: "info" },
  rejected: { label: "money.payoutStatuses.rejected", tone: "danger" },
  paid: { label: "money.payoutStatuses.paid", tone: "success" },
  failed: { label: "money.payoutStatuses.failed", tone: "danger" },
};

export const EARNING_STATUS: StatusMap = {
  pending: { label: "money.earningStatuses.pending", tone: "info" },
  available: { label: "money.earningStatuses.available", tone: "success" },
  paid_out: { label: "money.earningStatuses.paid_out", tone: "muted" },
};

export const COIN_TRANSACTION: StatusMap = {
  purchase: { label: "money.coinTx.purchase", tone: "success" },
  unlock: { label: "money.coinTx.unlock", tone: "neutral" },
  tip: { label: "money.coinTx.tip", tone: "neutral" },
  subscription: { label: "money.coinTx.subscription", tone: "neutral" },
  earning_release: { label: "money.coinTx.earning_release", tone: "success" },
  payout: { label: "money.coinTx.payout", tone: "neutral" },
  refund: { label: "money.coinTx.refund", tone: "info" },
  admin_adjustment: { label: "money.coinTx.admin_adjustment", tone: "warning" },
  ai_story_generation: { label: "money.coinTx.ai_story_generation", tone: "neutral" },
  ai_story_refund: { label: "money.coinTx.ai_story_refund", tone: "info" },
};

export const AI_STATUS: StatusMap = {
  unreviewed: { label: "moderation.aiUnreviewed", tone: "neutral" },
  auto_approved: { label: "moderation.aiAutoApproved", tone: "success" },
  auto_rejected: { label: "moderation.aiAutoRejected", tone: "danger" },
  needs_human: { label: "moderation.aiNeedsHuman", tone: "warning" },
  error: { label: "moderation.aiError", tone: "danger" },
  human_resolved: { label: "moderation.aiHumanResolved", tone: "info" },
};

export const REPORT_STATUS: StatusMap = {
  open: { label: "moderation.reportStatuses.open", tone: "warning" },
  reviewing: { label: "moderation.reportStatuses.reviewing", tone: "info" },
  resolved: { label: "moderation.reportStatuses.resolved", tone: "success" },
  dismissed: { label: "moderation.reportStatuses.dismissed", tone: "muted" },
  takedown: { label: "moderation.reportStatuses.takedown", tone: "danger" },
  fixed: { label: "moderation.reportStatuses.fixed", tone: "success" },
};

export const MODERATION_PRIORITY: StatusMap = {
  normal: { label: "moderation.priorityNormal", tone: "neutral" },
  high: { label: "moderation.priorityHigh", tone: "warning" },
};

/** `ReviewDto.decision` — `service::automation_rules::DECISIONS`. */
export const REVIEW_DECISION: StatusMap = {
  approve: { label: "moderation.decisions.approve", tone: "success" },
  reject: { label: "moderation.decisions.reject", tone: "danger" },
  needs_human: { label: "moderation.decisions.needs_human", tone: "warning" },
  error: { label: "moderation.decisions.error", tone: "neutral" },
};

/** `ReviewDto.source` — the model, the deterministic pass or a person. */
export const REVIEW_SOURCE: StatusMap = {
  ai: { label: "moderation.sources.ai", tone: "info" },
  rule: { label: "moderation.sources.rule", tone: "neutral" },
  human: { label: "moderation.sources.human", tone: "success" },
};

/** `ck_notes_kind` — a moderator's note or a machine's sanction proposal. */
export const NOTE_KIND: StatusMap = {
  note: { label: "moderation.noteKinds.note", tone: "neutral" },
  sanction_proposal: { label: "moderation.noteKinds.sanction_proposal", tone: "danger" },
};

/** `ReviewDto.checks[].result` — the three values the validator accepts. */
export const CHECK_RESULT: StatusMap = {
  pass: { label: "moderation.checkPass", tone: "success" },
  fail: { label: "moderation.checkFail", tone: "danger" },
  unknown: { label: "moderation.checkUnknown", tone: "warning" },
};

/** What a queue row or a case points at. */
export const TARGET_KIND: StatusMap = {
  story: { label: "moderation.targetKinds.story", tone: "neutral" },
  chapter: { label: "moderation.targetKinds.chapter", tone: "neutral" },
  report: { label: "moderation.targetKinds.report", tone: "neutral" },
};

/** The three report inboxes (`reports.kind`). */
export const REPORT_KIND: StatusMap = {
  content: { label: "moderation.reportKinds.content", tone: "info" },
  copyright: { label: "moderation.reportKinds.copyright", tone: "warning" },
  error: { label: "moderation.reportKinds.error", tone: "neutral" },
};

export function presentStatus(map: StatusMap, value: string): { label: string; tone: StatusTone } {
  const entry = map[value];
  return entry ? { label: t(entry.label), tone: entry.tone } : { label: value, tone: "neutral" };
}
