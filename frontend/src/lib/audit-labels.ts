import {
  AUDIT_ACTIONS,
  AUDIT_TARGET_TYPES,
  type AuditAction,
  type AuditTargetType,
} from "@/lib/audit-vocabulary";
import { t } from "@/lib/i18n";

/**
 * Copy for the audit-log vocabulary (ADR-117).
 *
 * The identifiers are generated from the API's writer calls, so they are exhaustive by
 * construction; the labels are human and live in `messages/en.ts`. A template literal over the
 * union is what gives the compile-time guarantee: every action must have a message, and adding one
 * to the generated module without writing its copy does not type-check.
 *
 * A value from the URL is **not** guaranteed to be in the list — an operator can hand-edit it — so
 * both helpers fall back to the raw identifier rather than letting `t()` throw. That is the same
 * contract `presentStatus` has for an unknown status.
 */
export function auditActionLabel(value: string): string {
  return AUDIT_ACTIONS.includes(value as AuditAction)
    ? t(`admin.auditActions.${value as AuditAction}`)
    : value;
}

/** The human name of a `target_type`; the raw identifier when nothing matches. */
export function auditTargetLabel(value: string): string {
  return AUDIT_TARGET_TYPES.includes(value as AuditTargetType)
    ? t(`admin.auditTargets.${value as AuditTargetType}`)
    : value;
}
