import {
  BadgeCheckIcon,
  BellIcon,
  CircleDollarSignIcon,
  CreditCardIcon,
  FileTextIcon,
  KeyRoundIcon,
  MessageSquareIcon,
  ShieldAlertIcon,
  SparklesIcon,
  UndoIcon,
  UserCogIcon,
  WalletIcon,
  type LucideIcon,
} from "lucide-react";

import type { components } from "@/lib/api/types";
import { parseApiDate } from "@/lib/format";
import { t, type MessagePath } from "@/lib/i18n";

export type Notification = components["schemas"]["NotificationDto"];

type Presentation = { icon: LucideIcon; label: MessagePath };

/**
 * Every notification type the backend writes (`grep -rn '_notify(' app/services`). A missing
 * entry falls back to the neutral bell, so a new type never renders an empty row.
 */
const PRESENTATION: Record<string, Presentation> = {
  story_status: { icon: FileTextIcon, label: "notifications.types.storyStatus" },
  chapter_status: { icon: FileTextIcon, label: "notifications.types.chapterStatus" },
  story_approved: { icon: BadgeCheckIcon, label: "notifications.types.storyApproved" },
  story_rejected: { icon: ShieldAlertIcon, label: "notifications.types.storyRejected" },
  story_unpublished: { icon: ShieldAlertIcon, label: "notifications.types.storyUnpublished" },
  chapter_approved: { icon: BadgeCheckIcon, label: "notifications.types.chapterApproved" },
  chapter_rejected: { icon: ShieldAlertIcon, label: "notifications.types.chapterRejected" },
  chapter_unpublished: { icon: ShieldAlertIcon, label: "notifications.types.chapterUnpublished" },
  chapter_unlocked: { icon: KeyRoundIcon, label: "notifications.types.chapterUnlocked" },
  tip_received: { icon: CircleDollarSignIcon, label: "notifications.types.tipReceived" },
  earnings_released: { icon: CircleDollarSignIcon, label: "notifications.types.earningsReleased" },
  coins_purchased: { icon: WalletIcon, label: "notifications.types.coinsPurchased" },
  payment_failed: { icon: CreditCardIcon, label: "notifications.types.paymentFailed" },
  payment_rejected: { icon: CreditCardIcon, label: "notifications.types.paymentRejected" },
  payment_needs_review: { icon: CreditCardIcon, label: "notifications.types.paymentReview" },
  order_refunded: { icon: UndoIcon, label: "notifications.types.orderRefunded" },
  subscription_activated: {
    icon: SparklesIcon,
    label: "notifications.types.subscriptionActivated",
  },
  subscription_cancelled: {
    icon: SparklesIcon,
    label: "notifications.types.subscriptionCancelled",
  },
  subscription_expiring: {
    icon: SparklesIcon,
    label: "notifications.types.subscriptionExpiring",
  },
  role_changed: { icon: UserCogIcon, label: "notifications.types.roleChanged" },
  error_report: { icon: MessageSquareIcon, label: "notifications.types.errorReport" },
};

/** Payout notifications are written as `payout_{status}` (`earnings.py`). */
const PAYOUT_PREFIX = "payout_";

export function notificationPresentation(type: string): Presentation {
  if (type.startsWith(PAYOUT_PREFIX)) {
    return { icon: CircleDollarSignIcon, label: "notifications.types.payout" };
  }
  return PRESENTATION[type] ?? { icon: BellIcon, label: "notifications.types.other" };
}
/**
 * Where a notification should take the reader. Author types open their own studio workspace,
 * money types the order history, subscription types the plan page. Anything unmapped falls back
 * to the notifications page itself rather than a dead link.
 */
export function notificationHref(item: Notification): string {
  if (item.story_id) {
    return item.chapter_id
      ? `/studio/story/${item.story_id}/chapter/${item.chapter_id}`
      : `/studio/story/${item.story_id}`;
  }
  if (item.type.startsWith(PAYOUT_PREFIX) || item.type === "earnings_released") {
    return "/studio/earnings";
  }
  if (item.type.startsWith("subscription_")) return "/subscription";
  if (
    item.type === "coins_purchased" ||
    item.type === "order_refunded" ||
    item.type.startsWith("payment_")
  ) {
    return "/wallet/orders";
  }
  if (item.type === "role_changed") return "/account";
  return "/account/notifications";
}

/** A second line with the concrete detail the payload carries; `null` when there is none. */
export function notificationDetail(item: Notification): string | null {
  const payload = item.payload ?? {};
  const parts: string[] = [];

  const reason = text(payload.reason);
  const title = text(payload.title);
  const note = text(payload.note);

  // One human sentence is better than four fragments: the reason wins, then the provider note,
  // then the story/chapter title.
  if (reason) parts.push(`${t("notifications.detail.reason")}: ${reason}`);
  else if (note) parts.push(note);
  else if (title) parts.push(title);

  const coins = number(payload.coins) ?? number(payload.amount);
  if (coins !== null) parts.push(`${coins} ${t("notifications.detail.coins")}`);

  const from = text(payload.from);
  const to = text(payload.to);
  if (from && to) parts.push(`${from} → ${to}`);

  const daysLeft = number(payload.days_left);
  if (daysLeft !== null) parts.push(`${daysLeft} ${t("notifications.detail.daysLeft")}`);

  return parts.length > 0 ? parts.join(" · ") : null;
}

function text(value: unknown): string | null {
  return typeof value === "string" && value.trim().length > 0 ? value.trim() : null;
}

function number(value: unknown): number | null {
  if (typeof value === "number" && Number.isFinite(value)) return value;
  if (typeof value === "string" && value.trim() !== "") {
    const parsed = Number(value);
    if (Number.isFinite(parsed)) return parsed;
  }
  return null;
}

export type NotificationGroup = {
  key: "today" | "yesterday" | "earlier";
  label: MessagePath;
  items: Notification[];
};

const DAY_MS = 24 * 60 * 60 * 1000;

function startOfDay(value: Date): number {
  return Date.UTC(value.getUTCFullYear(), value.getUTCMonth(), value.getUTCDate());
}

/**
 * Today / Yesterday / Earlier buckets. Pure and UTC-based: a local-time bucket would produce a
 * different first client render than the server HTML and break hydration.
 */
export function groupByDay(items: Notification[], now: Date = new Date()): NotificationGroup[] {
  const today = startOfDay(now);
  const yesterday = today - DAY_MS;
  const buckets: Record<NotificationGroup["key"], Notification[]> = {
    today: [],
    yesterday: [],
    earlier: [],
  };

  for (const item of items) {
    const created = parseApiDate(item.created_at);
    const day = Number.isNaN(created.getTime()) ? 0 : startOfDay(created);
    if (day >= today) buckets.today.push(item);
    else if (day >= yesterday) buckets.yesterday.push(item);
    else buckets.earlier.push(item);
  }

  const order: ReadonlyArray<{ key: NotificationGroup["key"]; label: MessagePath }> = [
    { key: "today", label: "notifications.groups.today" },
    { key: "yesterday", label: "notifications.groups.yesterday" },
    { key: "earlier", label: "notifications.groups.earlier" },
  ];

  return order
    .filter((entry) => buckets[entry.key].length > 0)
    .map((entry) => ({ ...entry, items: buckets[entry.key] }));
}
