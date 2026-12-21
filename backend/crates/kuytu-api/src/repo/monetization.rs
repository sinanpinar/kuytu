//! Subscription plans, user subscriptions, orders and the seen-webhook table.

use chrono::NaiveDateTime;
use sqlx::{MySql, MySqlPool, QueryBuilder, Transaction};

use crate::model::money::{OrderRow, PlanRow, SubscriptionRow};

const PLAN_COLUMNS: &str = "id, name, description, price, duration_days, \
    CAST(benefits AS CHAR) AS benefits, is_active, created_at, updated_at";
const SUBSCRIPTION_COLUMNS: &str = "id, user_id, plan_id, status, current_period_start, \
    current_period_end, cancel_at_period_end, auto_renew, created_at, updated_at";

// ── Plans ──────────────────────────────────────────────────────────────────

/// Every plan, active or not (the admin list).
pub async fn plans(pool: &MySqlPool, active_only: bool) -> sqlx::Result<Vec<PlanRow>> {
    let mut sql = format!("SELECT {PLAN_COLUMNS} FROM subscription_plans");
    if active_only {
        sql.push_str(" WHERE is_active = 1");
    }
    sql.push_str(" ORDER BY price, id");
    sqlx::query_as::<_, PlanRow>(sqlx::AssertSqlSafe(sql))
        .fetch_all(pool)
        .await
}

/// The plan filters, shared by the page query and its `COUNT(*)` (ADR-116).
#[derive(Debug, Default, Clone, Copy)]
pub struct PlanFilters {
    pub active_only: bool,
}

/// Append the shared `WHERE` clause for a plan query.
fn push_plan_filters(builder: &mut QueryBuilder<MySql>, filters: &PlanFilters) {
    if filters.active_only {
        builder.push(" WHERE is_active = 1");
    }
}

/// One page of plans, cheapest first.
///
/// The admin list pages by this; [`plans`] stays for the internal callers that need every row to
/// resolve the plan behind a subscription.
pub async fn plans_paged(
    pool: &MySqlPool,
    filters: &PlanFilters,
    skip: u64,
    limit: u64,
) -> sqlx::Result<Vec<PlanRow>> {
    let mut builder: QueryBuilder<MySql> =
        QueryBuilder::new(format!("SELECT {PLAN_COLUMNS} FROM subscription_plans"));
    push_plan_filters(&mut builder, filters);
    builder.push(" ORDER BY price, id LIMIT ");
    builder.push_bind(limit as i64);
    builder.push(" OFFSET ");
    builder.push_bind(skip as i64);
    builder.build_query_as::<PlanRow>().fetch_all(pool).await
}

/// How many plans the same filter matches — the admin list's "of N" (ADR-116).
pub async fn plans_total(pool: &MySqlPool, filters: &PlanFilters) -> sqlx::Result<i64> {
    let mut builder: QueryBuilder<MySql> =
        QueryBuilder::new("SELECT COUNT(*) FROM subscription_plans");
    push_plan_filters(&mut builder, filters);
    builder.build_query_scalar::<i64>().fetch_one(pool).await
}

/// One plan by id.
pub async fn plan(pool: &MySqlPool, id: i64) -> sqlx::Result<Option<PlanRow>> {
    let sql = format!("SELECT {PLAN_COLUMNS} FROM subscription_plans WHERE id = ?");
    sqlx::query_as::<_, PlanRow>(sqlx::AssertSqlSafe(sql))
        .bind(id)
        .fetch_optional(pool)
        .await
}

/// The id of a plan with this name (the uniqueness check).
pub async fn plan_id_by_name(pool: &MySqlPool, name: &str) -> sqlx::Result<Option<i64>> {
    sqlx::query_scalar("SELECT id FROM subscription_plans WHERE name = ?")
        .bind(name)
        .fetch_optional(pool)
        .await
}

/// Insert a plan.
#[allow(clippy::too_many_arguments)]
pub async fn create_plan(
    pool: &MySqlPool,
    name: &str,
    description: Option<&str>,
    price: i64,
    duration_days: i64,
    benefits: Option<&str>,
    is_active: bool,
) -> sqlx::Result<PlanRow> {
    let now = chrono::Utc::now().naive_utc();
    let result = sqlx::query(
        "INSERT INTO subscription_plans (name, description, price, duration_days, benefits, \
         is_active, created_at, updated_at) VALUES (?, ?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(name)
    .bind(description)
    .bind(price)
    .bind(duration_days)
    .bind(benefits)
    .bind(is_active)
    .bind(now)
    .bind(now)
    .execute(pool)
    .await?;
    plan(pool, result.last_insert_id() as i64)
        .await?
        .ok_or(sqlx::Error::RowNotFound)
}

/// The columns a plan edit may touch (`None` leaves one alone).
#[derive(Debug, Default)]
pub struct PlanChanges {
    pub name: Option<String>,
    pub description: Option<Option<String>>,
    pub price: Option<i64>,
    pub duration_days: Option<i64>,
    pub benefits: Option<Option<String>>,
    pub is_active: Option<bool>,
}

/// Apply a plan change set.
pub async fn update_plan(
    pool: &MySqlPool,
    id: i64,
    changes: &PlanChanges,
) -> sqlx::Result<Option<PlanRow>> {
    let mut builder: sqlx::QueryBuilder<sqlx::MySql> =
        sqlx::QueryBuilder::new("UPDATE subscription_plans SET ");
    let mut separated = builder.separated(", ");
    macro_rules! set {
        ($field:expr, $column:literal) => {
            if let Some(value) = $field.as_ref() {
                separated.push(concat!($column, " = "));
                separated.push_bind_unseparated(value.clone());
            }
        };
    }
    set!(changes.name, "name");
    set!(changes.description, "description");
    set!(changes.price, "price");
    set!(changes.duration_days, "duration_days");
    set!(changes.benefits, "benefits");
    set!(changes.is_active, "is_active");
    separated.push_unseparated(", updated_at = ");
    separated.push_bind_unseparated(chrono::Utc::now().naive_utc());
    builder.push(" WHERE id = ");
    builder.push_bind(id);
    builder.build().execute(pool).await?;
    plan(pool, id).await
}

// ── User subscriptions ─────────────────────────────────────────────────────

/// The subscription that currently decides an account's benefits, if any.
pub async fn active_subscription(
    pool: &MySqlPool,
    user_id: i64,
) -> sqlx::Result<Option<SubscriptionRow>> {
    let sql = format!(
        "SELECT {SUBSCRIPTION_COLUMNS} FROM user_subscriptions \
         WHERE user_id = ? AND status = 'active' AND current_period_end > ? \
         ORDER BY current_period_end DESC, id DESC LIMIT 1"
    );
    sqlx::query_as::<_, SubscriptionRow>(sqlx::AssertSqlSafe(sql))
        .bind(user_id)
        .bind(chrono::Utc::now().naive_utc())
        .fetch_optional(pool)
        .await
}

/// One subscription by id.
pub async fn subscription(pool: &MySqlPool, id: i64) -> sqlx::Result<Option<SubscriptionRow>> {
    let sql = format!("SELECT {SUBSCRIPTION_COLUMNS} FROM user_subscriptions WHERE id = ?");
    sqlx::query_as::<_, SubscriptionRow>(sqlx::AssertSqlSafe(sql))
        .bind(id)
        .fetch_optional(pool)
        .await
}

/// The most recent subscription of an account, whatever its state (the renewal path).
pub async fn latest_subscription(
    pool: &MySqlPool,
    user_id: i64,
) -> sqlx::Result<Option<SubscriptionRow>> {
    let sql = format!(
        "SELECT {SUBSCRIPTION_COLUMNS} FROM user_subscriptions WHERE user_id = ? \
         ORDER BY current_period_end DESC, id DESC LIMIT 1"
    );
    sqlx::query_as::<_, SubscriptionRow>(sqlx::AssertSqlSafe(sql))
        .bind(user_id)
        .fetch_optional(pool)
        .await
}

// ── User subscriptions, inside the purchase transaction (ADR-102) ──────────
//
// A subscription purchase charges a wallet and starts a period, and the two must commit together
// (B-94). These are the same reads and writes as above, scoped to the caller's transaction.
//
// There is deliberately **no pool-level insert or extend**: a period is only ever written inside the
// purchase transaction. Those two functions existed and were removed with ADR-102, because that is
// exactly the shape that let a charge and its period land in different commits.
//
// **The reads that decide whether to write are `FOR UPDATE`.** MySQL fixes a transaction's snapshot
// with its first plain `SELECT`, so a plain read repeated after the wallet lock would not see a
// period a parallel request committed in between — the trap that made three of four parallel unlocks
// fail with a duplicate key in B-90. `subscription_in_tx` is the one deliberate exception: it reads
// back a row this transaction just wrote, so it decides nothing and takes no lock.

/// The running period of an account, locked.
pub async fn active_subscription_in_tx(
    tx: &mut Transaction<'_, MySql>,
    user_id: i64,
    now: NaiveDateTime,
) -> sqlx::Result<Option<SubscriptionRow>> {
    let sql = format!(
        "SELECT {SUBSCRIPTION_COLUMNS} FROM user_subscriptions \
         WHERE user_id = ? AND status = 'active' AND current_period_end > ? \
         ORDER BY current_period_end DESC, id DESC LIMIT 1 FOR UPDATE"
    );
    sqlx::query_as::<_, SubscriptionRow>(sqlx::AssertSqlSafe(sql))
        .bind(user_id)
        .bind(now)
        .fetch_optional(&mut **tx)
        .await
}

/// The most recent period of an account, whatever its state, locked.
pub async fn latest_subscription_in_tx(
    tx: &mut Transaction<'_, MySql>,
    user_id: i64,
) -> sqlx::Result<Option<SubscriptionRow>> {
    let sql = format!(
        "SELECT {SUBSCRIPTION_COLUMNS} FROM user_subscriptions WHERE user_id = ? \
         ORDER BY current_period_end DESC, id DESC LIMIT 1 FOR UPDATE"
    );
    sqlx::query_as::<_, SubscriptionRow>(sqlx::AssertSqlSafe(sql))
        .bind(user_id)
        .fetch_optional(&mut **tx)
        .await
}

/// One period by id, read back inside the transaction (no lock: it decides nothing).
pub async fn subscription_in_tx(
    tx: &mut Transaction<'_, MySql>,
    id: i64,
) -> sqlx::Result<Option<SubscriptionRow>> {
    let sql = format!("SELECT {SUBSCRIPTION_COLUMNS} FROM user_subscriptions WHERE id = ?");
    sqlx::query_as::<_, SubscriptionRow>(sqlx::AssertSqlSafe(sql))
        .bind(id)
        .fetch_optional(&mut **tx)
        .await
}

/// Insert a running period inside the caller's transaction.
pub async fn create_subscription_in_tx(
    tx: &mut Transaction<'_, MySql>,
    user_id: i64,
    plan_id: i64,
    start: NaiveDateTime,
    end: NaiveDateTime,
    auto_renew: bool,
) -> sqlx::Result<SubscriptionRow> {
    let now = chrono::Utc::now().naive_utc();
    let result = sqlx::query(
        "INSERT INTO user_subscriptions (user_id, plan_id, status, current_period_start, \
         current_period_end, cancel_at_period_end, auto_renew, created_at, updated_at) \
         VALUES (?, ?, 'active', ?, ?, 0, ?, ?, ?)",
    )
    .bind(user_id)
    .bind(plan_id)
    .bind(start)
    .bind(end)
    .bind(auto_renew)
    .bind(now)
    .bind(now)
    .execute(&mut **tx)
    .await?;
    subscription_in_tx(tx, result.last_insert_id() as i64)
        .await?
        .ok_or(sqlx::Error::RowNotFound)
}

/// Extend a period inside the caller's transaction.
pub async fn extend_subscription_in_tx(
    tx: &mut Transaction<'_, MySql>,
    id: i64,
    end: NaiveDateTime,
    auto_renew: Option<bool>,
) -> sqlx::Result<Option<SubscriptionRow>> {
    sqlx::query(
        "UPDATE user_subscriptions SET current_period_end = ?, status = 'active', \
         auto_renew = COALESCE(?, auto_renew), updated_at = ? WHERE id = ?",
    )
    .bind(end)
    .bind(auto_renew)
    .bind(chrono::Utc::now().naive_utc())
    .bind(id)
    .execute(&mut **tx)
    .await?;
    subscription_in_tx(tx, id).await
}

/// Flag a subscription to end when its period does (the only cancellation the schema allows:
/// the paid period is never clawed back).
pub async fn cancel_subscription(
    pool: &MySqlPool,
    id: i64,
) -> sqlx::Result<Option<SubscriptionRow>> {
    sqlx::query(
        "UPDATE user_subscriptions SET cancel_at_period_end = 1, auto_renew = 0, \
         updated_at = ? WHERE id = ?",
    )
    .bind(chrono::Utc::now().naive_utc())
    .bind(id)
    .execute(pool)
    .await?;
    subscription(pool, id).await
}

// ── Orders ─────────────────────────────────────────────────────────────────

/// One order by id.
pub async fn order(pool: &MySqlPool, id: i64) -> sqlx::Result<Option<OrderRow>> {
    let sql = format!("SELECT {} FROM orders WHERE id = ?", OrderRow::COLUMNS);
    sqlx::query_as::<_, OrderRow>(sqlx::AssertSqlSafe(sql))
        .bind(id)
        .fetch_optional(pool)
        .await
}

/// The order a retried `POST /orders` already created.
pub async fn order_by_idempotency_key(
    pool: &MySqlPool,
    key: &str,
) -> sqlx::Result<Option<OrderRow>> {
    let sql = format!(
        "SELECT {} FROM orders WHERE idempotency_key = ?",
        OrderRow::COLUMNS
    );
    sqlx::query_as::<_, OrderRow>(sqlx::AssertSqlSafe(sql))
        .bind(key)
        .fetch_optional(pool)
        .await
}

/// Insert a pending order and return it.
#[allow(clippy::too_many_arguments)]
pub async fn create_order(
    pool: &MySqlPool,
    user_id: i64,
    order_type: &str,
    amount: &str,
    currency: &str,
    coins: Option<i64>,
    plan_id: Option<i64>,
    provider: &str,
    idempotency_key: &str,
) -> sqlx::Result<OrderRow> {
    let now = chrono::Utc::now().naive_utc();
    let result = sqlx::query(
        "INSERT INTO orders (user_id, order_type, status, amount, currency, coins, plan_id, \
         provider, idempotency_key, created_at, updated_at) \
         VALUES (?, ?, 'created', ?, ?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(user_id)
    .bind(order_type)
    .bind(amount)
    .bind(currency)
    .bind(coins)
    .bind(plan_id)
    .bind(provider)
    .bind(idempotency_key)
    .bind(now)
    .bind(now)
    .execute(pool)
    .await?;
    order(pool, result.last_insert_id() as i64)
        .await?
        .ok_or(sqlx::Error::RowNotFound)
}

/// Store the checkout URL a provider answered with.
pub async fn set_checkout(
    pool: &MySqlPool,
    id: i64,
    checkout_url: &str,
    provider_order_id: Option<&str>,
) -> sqlx::Result<Option<OrderRow>> {
    sqlx::query(
        "UPDATE orders SET status = 'pending', checkout_url = ?, \
         provider_order_id = COALESCE(?, provider_order_id), updated_at = ? WHERE id = ?",
    )
    .bind(checkout_url)
    .bind(provider_order_id)
    .bind(chrono::Utc::now().naive_utc())
    .bind(id)
    .execute(pool)
    .await?;
    order(pool, id).await
}

/// Mark an order paid (the webhook path and the manual approval share this).
///
/// `late_payment` is the **first** assignment on purpose: MySQL evaluates a `SET` list left to
/// right, so by the time the later `status = 'paid'` is applied this expression has already read the
/// previous value. Writing it here rather than in each caller means the manual, mock and crypto
/// paths cannot disagree about what "late" means (ADR-111).
pub async fn mark_paid(
    pool: &MySqlPool,
    id: i64,
    provider_payment_id: Option<&str>,
    provider_status: Option<&str>,
    note: Option<&str>,
) -> sqlx::Result<Option<OrderRow>> {
    let now = chrono::Utc::now().naive_utc();
    sqlx::query(
        "UPDATE orders SET late_payment = IF(status = 'expired', 1, late_payment), \
         status = 'paid', paid_at = COALESCE(paid_at, ?), \
         provider_payment_id = COALESCE(?, provider_payment_id), \
         provider_status = COALESCE(?, provider_status), payment_note = COALESCE(?, payment_note), \
         requires_review = 0, updated_at = ? WHERE id = ?",
    )
    .bind(now)
    .bind(provider_payment_id)
    .bind(provider_status)
    .bind(note)
    .bind(now)
    .bind(id)
    .execute(pool)
    .await?;
    order(pool, id).await
}

/// Mark an order refunded.
pub async fn mark_refunded(
    pool: &MySqlPool,
    id: i64,
    note: Option<&str>,
) -> sqlx::Result<Option<OrderRow>> {
    sqlx::query(
        "UPDATE orders SET status = 'refunded', payment_note = COALESCE(?, payment_note), \
         manual_refund_required = 1, updated_at = ? WHERE id = ?",
    )
    .bind(note)
    .bind(chrono::Utc::now().naive_utc())
    .bind(id)
    .execute(pool)
    .await?;
    order(pool, id).await
}

/// The caller's orders, newest first.
pub async fn orders_for_user(
    pool: &MySqlPool,
    user_id: i64,
    skip: u64,
    limit: u64,
) -> sqlx::Result<Vec<OrderRow>> {
    let sql = format!(
        "SELECT {} FROM orders WHERE user_id = ? ORDER BY created_at DESC, id DESC \
         LIMIT ? OFFSET ?",
        OrderRow::COLUMNS
    );
    sqlx::query_as::<_, OrderRow>(sqlx::AssertSqlSafe(sql))
        .bind(user_id)
        .bind(limit)
        .bind(skip)
        .fetch_all(pool)
        .await
}

/// The orderings `/admin/orders` accepts.
///
/// Every ordering that can tie ends on `id` in the **same** direction as its column: `created_at`
/// is second-precision, so three orders written in one second are three equal keys and
/// `LIMIT/OFFSET` would then repeat or skip a row (ADR-134, seen on the admin order list in
/// ADR-140). `id` is already a total order and is the one column that needs no tiebreaker.
pub fn order_order(column: &str, descending: bool) -> Option<&'static str> {
    let direction = if descending { "DESC" } else { "ASC" };
    Some(match (column, direction) {
        ("id", "DESC") => "ORDER BY id DESC",
        ("id", "ASC") => "ORDER BY id ASC",
        ("user_id", "DESC") => "ORDER BY user_id DESC, id DESC",
        ("user_id", "ASC") => "ORDER BY user_id ASC, id ASC",
        ("amount", "DESC") => "ORDER BY amount DESC, id DESC",
        ("amount", "ASC") => "ORDER BY amount ASC, id ASC",
        ("status", "DESC") => "ORDER BY status DESC, id DESC",
        ("status", "ASC") => "ORDER BY status ASC, id ASC",
        ("order_type", "DESC") => "ORDER BY order_type DESC, id DESC",
        ("order_type", "ASC") => "ORDER BY order_type ASC, id ASC",
        ("provider", "DESC") => "ORDER BY provider DESC, id DESC",
        ("provider", "ASC") => "ORDER BY provider ASC, id ASC",
        ("created_at", "DESC") => "ORDER BY created_at DESC, id DESC",
        ("created_at", "ASC") => "ORDER BY created_at ASC, id ASC",
        ("updated_at", "DESC") => "ORDER BY updated_at DESC, id DESC",
        ("updated_at", "ASC") => "ORDER BY updated_at ASC, id ASC",
        _ => return None,
    })
}

/// The admin order filters, shared by the page query and its `COUNT(*)` (ADR-115).
///
/// `payment_flag` arrives as a **predicate** from [`crate::service::order::payment_flag_predicate`],
/// never as user text: the flag is a derived state (the provider's own vocabulary lives on
/// `provider_status`), and a caller-supplied SQL fragment is the one thing this function must not
/// accept. The type is `&'static str` for that reason, exactly like the sort clause.
#[derive(Debug, Default, Clone)]
pub struct OrderFilters<'a> {
    pub user_id: Option<i64>,
    pub status: Option<&'a str>,
    pub order_type: Option<&'a str>,
    pub payment_flag: Option<&'static str>,
}

/// Append the shared `WHERE` clauses for an order query.
///
/// One builder for the page and the count is what makes "the header disagrees with the rows"
/// impossible — the failure this ADR exists to prevent in the other direction.
fn push_order_filters(builder: &mut QueryBuilder<MySql>, filters: &OrderFilters<'_>) {
    if let Some(user_id) = filters.user_id {
        builder.push(" AND user_id = ");
        builder.push_bind(user_id);
    }
    if let Some(status) = filters.status {
        builder.push(" AND status = ");
        builder.push_bind(status.to_owned());
    }
    if let Some(order_type) = filters.order_type {
        builder.push(" AND order_type = ");
        builder.push_bind(order_type.to_owned());
    }
    if let Some(predicate) = filters.payment_flag {
        builder.push(" AND ");
        builder.push(predicate);
    }
}

/// One page of the admin order list.
pub async fn orders(
    pool: &MySqlPool,
    filters: &OrderFilters<'_>,
    skip: u64,
    limit: u64,
    order: &'static str,
) -> sqlx::Result<Vec<OrderRow>> {
    let mut builder: QueryBuilder<MySql> = QueryBuilder::new(format!(
        "SELECT {} FROM orders WHERE 1 = 1",
        OrderRow::COLUMNS
    ));
    push_order_filters(&mut builder, filters);
    builder.push(" ");
    builder.push(order);
    builder.push(" LIMIT ");
    builder.push_bind(limit as i64);
    builder.push(" OFFSET ");
    builder.push_bind(skip as i64);
    builder.build_query_as::<OrderRow>().fetch_all(pool).await
}

/// How many orders the same filters match — the number the admin page shows as "of N".
pub async fn orders_total(pool: &MySqlPool, filters: &OrderFilters<'_>) -> sqlx::Result<i64> {
    let mut builder: QueryBuilder<MySql> =
        QueryBuilder::new("SELECT COUNT(*) FROM orders WHERE 1 = 1");
    push_order_filters(&mut builder, filters);
    builder.build_query_scalar::<i64>().fetch_one(pool).await
}

// ── Seen webhooks ──────────────────────────────────────────────────────────

/// Reserve a provider event id.
///
/// `INSERT IGNORE` against the unique `(provider, event_id)` pair is the whole idempotency
/// mechanism: `false` means somebody already reserved it, so the caller answers `duplicate` instead
/// of crediting twice.
pub async fn claim_event(
    pool: &MySqlPool,
    provider: &str,
    event_id: &str,
    event_type: Option<&str>,
    payload: &str,
) -> sqlx::Result<bool> {
    let now = chrono::Utc::now().naive_utc();
    let result = sqlx::query(
        "INSERT IGNORE INTO webhook_events (provider, event_id, event_type, status, payload, \
         created_at, updated_at) VALUES (?, ?, ?, 'processing', ?, ?, ?)",
    )
    .bind(provider)
    .bind(event_id)
    .bind(event_type)
    .bind(payload)
    .bind(now)
    .bind(now)
    .execute(pool)
    .await?;
    Ok(result.rows_affected() > 0)
}

/// Finish a claimed event.
pub async fn finish_event(
    pool: &MySqlPool,
    provider: &str,
    event_id: &str,
    status: &str,
    error_message: Option<&str>,
) -> sqlx::Result<()> {
    sqlx::query(
        "UPDATE webhook_events SET status = ?, error_message = ?, processed_at = ?, \
         updated_at = ? WHERE provider = ? AND event_id = ?",
    )
    .bind(status)
    .bind(error_message)
    .bind(chrono::Utc::now().naive_utc())
    .bind(chrono::Utc::now().naive_utc())
    .bind(provider)
    .bind(event_id)
    .execute(pool)
    .await
    .map(|_| ())
}

/// The filters the admin subscription list shares with its `COUNT(*)` (ADR-115).
#[derive(Debug, Default, Clone)]
pub struct SubscriptionFilters<'a> {
    pub status: Option<&'a str>,
}

/// Append the shared `WHERE` clauses for a subscription query.
fn push_subscription_filters(builder: &mut QueryBuilder<MySql>, filters: &SubscriptionFilters<'_>) {
    if let Some(status) = filters.status {
        builder.push(" WHERE status = ");
        builder.push_bind(status.to_owned());
    }
}

/// The admin subscription list, newest period first.
pub async fn subscriptions(
    pool: &MySqlPool,
    filters: &SubscriptionFilters<'_>,
    skip: u64,
    limit: u64,
) -> sqlx::Result<Vec<SubscriptionRow>> {
    let mut builder: QueryBuilder<MySql> = QueryBuilder::new(format!(
        "SELECT {SUBSCRIPTION_COLUMNS} FROM user_subscriptions"
    ));
    push_subscription_filters(&mut builder, filters);
    builder.push(" ORDER BY current_period_end DESC, id DESC LIMIT ");
    builder.push_bind(limit as i64);
    builder.push(" OFFSET ");
    builder.push_bind(skip as i64);
    builder
        .build_query_as::<SubscriptionRow>()
        .fetch_all(pool)
        .await
}

/// How many subscriptions the same filters match — the admin page's "of N" (ADR-115).
pub async fn subscriptions_total(
    pool: &MySqlPool,
    filters: &SubscriptionFilters<'_>,
) -> sqlx::Result<i64> {
    let mut builder: QueryBuilder<MySql> =
        QueryBuilder::new("SELECT COUNT(*) FROM user_subscriptions");
    push_subscription_filters(&mut builder, filters);
    builder.build_query_scalar::<i64>().fetch_one(pool).await
}

/// Mark an order failed (the manual rejection path).
pub async fn mark_failed(
    pool: &MySqlPool,
    id: i64,
    manual_refund_required: bool,
    note: Option<&str>,
) -> sqlx::Result<Option<OrderRow>> {
    sqlx::query(
        "UPDATE orders SET status = 'failed', requires_review = 1, \
         manual_refund_required = ?, payment_note = COALESCE(?, payment_note), updated_at = ? \
         WHERE id = ?",
    )
    .bind(manual_refund_required)
    .bind(note)
    .bind(chrono::Utc::now().naive_utc())
    .bind(id)
    .execute(pool)
    .await?;
    order(pool, id).await
}

/// Subscriptions expiring between `now` and `until`, oldest deadline first (the reminder sweep).
pub async fn expiring_subscriptions(
    pool: &MySqlPool,
    now: chrono::NaiveDateTime,
    until: chrono::NaiveDateTime,
) -> sqlx::Result<Vec<(i64, i64, chrono::NaiveDateTime)>> {
    sqlx::query_as(
        "SELECT id, user_id, current_period_end FROM user_subscriptions \
         WHERE status = 'active' AND cancel_at_period_end = 0 \
         AND current_period_end >= ? AND current_period_end <= ? \
         ORDER BY current_period_end ASC, id ASC",
    )
    .bind(now)
    .bind(until)
    .fetch_all(pool)
    .await
}

/// Whether this account already received a notification of `kind` naming that subscription.
pub async fn subscription_reminder_sent(
    pool: &MySqlPool,
    user_id: i64,
    subscription_id: i64,
) -> sqlx::Result<bool> {
    let found: Option<i64> = sqlx::query_scalar(
        "SELECT id FROM notifications WHERE user_id = ? AND type = 'subscription_expiring' \
         AND JSON_EXTRACT(payload, '$.subscription_id') = ? LIMIT 1",
    )
    .bind(user_id)
    .bind(subscription_id)
    .fetch_optional(pool)
    .await?;
    Ok(found.is_some())
}

/// One order by the provider's own id (the invoice id stored at checkout).
pub async fn order_by_provider_order_id(
    pool: &MySqlPool,
    provider: &str,
    provider_order_id: &str,
) -> sqlx::Result<Option<OrderRow>> {
    let sql = format!(
        "SELECT {} FROM orders WHERE provider = ? AND provider_order_id = ? \
         ORDER BY id DESC LIMIT 1",
        OrderRow::COLUMNS
    );
    sqlx::query_as::<_, OrderRow>(sqlx::AssertSqlSafe(sql))
        .bind(provider)
        .bind(provider_order_id)
        .fetch_optional(pool)
        .await
}

/// Record the provider's own state without changing our lifecycle (`waiting`, `confirming`, …).
pub async fn set_provider_status(
    pool: &MySqlPool,
    id: i64,
    provider_status: &str,
) -> sqlx::Result<()> {
    sqlx::query("UPDATE orders SET provider_status = ?, updated_at = ? WHERE id = ?")
        .bind(provider_status)
        .bind(chrono::Utc::now().naive_utc())
        .bind(id)
        .execute(pool)
        .await
        .map(|_| ())
}

/// Mark an order expired (the invoice's window closed without a payment).
pub async fn mark_expired(
    pool: &MySqlPool,
    id: i64,
    provider_status: Option<&str>,
) -> sqlx::Result<Option<OrderRow>> {
    sqlx::query(
        "UPDATE orders SET status = 'expired', \
         provider_status = COALESCE(?, provider_status), updated_at = ? WHERE id = ?",
    )
    .bind(provider_status)
    .bind(chrono::Utc::now().naive_utc())
    .bind(id)
    .execute(pool)
    .await?;
    order(pool, id).await
}

/// Finalise overdue subscription periods in bulk: `(cancelled, expired)` row counts.
///
/// `cancel_at_period_end` rows become `cancelled` — the reader asked for it — and every other
/// overdue `active`/`past_due` row becomes `expired`. Two statements keep the hourly job cheap
/// however many subscribers there are.
pub async fn expire_lapsed_subscriptions(
    pool: &MySqlPool,
    now: chrono::NaiveDateTime,
) -> sqlx::Result<(i64, i64)> {
    let cancelled = sqlx::query(
        "UPDATE user_subscriptions SET status = 'cancelled', updated_at = ? \
         WHERE status IN ('active', 'past_due') AND current_period_end <= ? \
         AND cancel_at_period_end = 1",
    )
    .bind(now)
    .bind(now)
    .execute(pool)
    .await?
    .rows_affected();
    let expired = sqlx::query(
        "UPDATE user_subscriptions SET status = 'expired', updated_at = ? \
         WHERE status IN ('active', 'past_due') AND current_period_end <= ? \
         AND cancel_at_period_end = 0",
    )
    .bind(now)
    .bind(now)
    .execute(pool)
    .await?
    .rows_affected();
    Ok((cancelled as i64, expired as i64))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The admin order list pages by `LIMIT/OFFSET`, and a second-precision timestamp or an amount
    /// is not a total order: three orders written in one second forced `skip=0` and `skip=1` to
    /// return the same row (ADR-140). Every accepted ordering ends on `id` in the same direction.
    #[test]
    fn every_ordering_breaks_ties_by_id() {
        let columns = [
            "id",
            "user_id",
            "amount",
            "status",
            "order_type",
            "provider",
            "created_at",
            "updated_at",
        ];
        for column in columns {
            let descending = order_order(column, true).expect(column);
            let ascending = order_order(column, false).expect(column);
            if column == "id" {
                assert_eq!(descending, "ORDER BY id DESC");
                assert_eq!(ascending, "ORDER BY id ASC");
                continue;
            }
            assert!(
                descending.ends_with(", id DESC"),
                "{column} DESC cannot order tied rows: {descending}"
            );
            assert!(
                ascending.ends_with(", id ASC"),
                "{column} ASC cannot order tied rows: {ascending}"
            );
        }
        assert!(order_order("drop table", true).is_none());
    }
}
