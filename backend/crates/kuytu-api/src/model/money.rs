//! The money rows: wallet, append-only ledger, unlocks, tips, earnings, payouts, plans,
//! subscriptions, orders and seen webhook events.
//!
//! `orders.amount` and `paid_amount` are `DECIMAL`; they travel as `String` because the wire keeps
//! Pydantic's `Decimal` rendering and a float would round a monetary value.

use chrono::NaiveDateTime;
use sqlx::FromRow;

/// The mutable coin balance of one account.
#[derive(Debug, Clone, FromRow)]
pub struct WalletRow {
    pub id: i64,
    pub user_id: i64,
    pub balance: i64,
    pub version: i64,
}

/// One append-only ledger row.
#[derive(Debug, Clone, FromRow)]
pub struct TransactionRow {
    pub id: i64,
    pub user_id: i64,
    pub amount: i64,
    pub balance_after: i64,
    #[sqlx(rename = "type")]
    pub kind: String,
    pub reference_type: Option<String>,
    pub reference_id: Option<i64>,
    pub idempotency_key: String,
    pub created_at: NaiveDateTime,
}

impl TransactionRow {
    /// The column list every query in this module shares.
    pub const COLUMNS: &'static str = "id, user_id, amount, balance_after, type, reference_type, \
        reference_id, idempotency_key, created_at";
}

/// One paid-chapter access record.
#[derive(Debug, Clone, FromRow)]
pub struct UnlockRow {
    pub id: i64,
    pub user_id: i64,
    pub chapter_id: i64,
    pub price_at_time: i64,
    pub coin_transaction_id: i64,
}

/// One tip.
#[derive(Debug, Clone, FromRow)]
pub struct TipRow {
    pub id: i64,
    pub from_user_id: i64,
    pub to_user_id: i64,
    pub amount: i64,
    pub platform_fee: i64,
    pub net_amount: i64,
    pub coin_transaction_id: i64,
    pub message: Option<String>,
}

/// One author-earnings row (`pending` → `available` → `paid_out`).
#[derive(Debug, Clone, FromRow)]
pub struct EarningRow {
    pub id: i64,
    pub user_id: i64,
    pub amount: i64,
    pub source: String,
    pub source_id: i64,
    pub status: String,
    pub available_at: Option<NaiveDateTime>,
    pub paid_out_coins: i64,
    pub paid_out_at: Option<NaiveDateTime>,
    pub created_at: NaiveDateTime,
}

/// One payout request.
#[derive(Debug, Clone, FromRow)]
pub struct PayoutRow {
    pub id: i64,
    pub user_id: i64,
    pub amount: i64,
    pub status: String,
    pub payment_method: String,
    pub notes: Option<String>,
    pub processed_by_id: Option<i64>,
    pub processed_at: Option<NaiveDateTime>,
    pub created_at: NaiveDateTime,
    pub updated_at: NaiveDateTime,
}

impl PayoutRow {
    /// The column list, prefixed with `WHERE id = ?` for the single-row read.
    pub const SELECT: &'static str = "SELECT id, user_id, amount, status, payment_method, notes, \
         processed_by_id, processed_at, created_at, updated_at FROM payout_requests WHERE id = ?";
    /// The bare `SELECT` list the list queries extend with their own `WHERE`/`ORDER BY`.
    pub const SELECT_ALL: &'static str = "SELECT id, user_id, amount, status, payment_method, \
         notes, processed_by_id, processed_at, created_at, updated_at FROM payout_requests";
}

/// A subscription tier; `price` is the coin amount for one period.
#[derive(Debug, Clone, FromRow)]
pub struct PlanRow {
    pub id: i64,
    pub name: String,
    pub description: Option<String>,
    pub price: i64,
    pub duration_days: i64,
    /// JSON as text (a `JSON` column does not decode into `String`).
    pub benefits: Option<String>,
    pub is_active: bool,
    pub created_at: NaiveDateTime,
    pub updated_at: NaiveDateTime,
}

/// One running subscription period.
#[derive(Debug, Clone, FromRow)]
pub struct SubscriptionRow {
    pub id: i64,
    pub user_id: i64,
    pub plan_id: i64,
    pub status: String,
    pub current_period_start: NaiveDateTime,
    pub current_period_end: NaiveDateTime,
    pub cancel_at_period_end: bool,
    pub auto_renew: bool,
    pub created_at: NaiveDateTime,
    pub updated_at: NaiveDateTime,
}

/// A purchase intent and its payment state.
#[derive(Debug, Clone, FromRow)]
pub struct OrderRow {
    pub id: i64,
    pub user_id: i64,
    pub order_type: String,
    pub status: String,
    pub amount: String,
    pub currency: String,
    pub coins: Option<i64>,
    pub plan_id: Option<i64>,
    pub subscription_id: Option<i64>,
    pub provider: String,
    pub provider_order_id: Option<String>,
    pub provider_payment_id: Option<String>,
    pub checkout_url: Option<String>,
    pub idempotency_key: String,
    pub paid_at: Option<NaiveDateTime>,
    pub provider_status: Option<String>,
    pub payment_note: Option<String>,
    pub paid_amount: Option<String>,
    pub paid_currency: Option<String>,
    pub requires_review: bool,
    pub manual_refund_required: bool,
    pub created_at: NaiveDateTime,
    pub updated_at: NaiveDateTime,
}

impl OrderRow {
    /// The `SELECT` list every order query shares; decimals are cast to text.
    pub const COLUMNS: &'static str = "id, user_id, order_type, status, CAST(amount AS CHAR) AS amount, \
        currency, coins, plan_id, subscription_id, provider, provider_order_id, \
        provider_payment_id, checkout_url, idempotency_key, paid_at, provider_status, \
        payment_note, CAST(paid_amount AS CHAR) AS paid_amount, paid_currency, \
        requires_review, manual_refund_required, created_at, updated_at";
}
