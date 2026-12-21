//! Money wire shapes: wallet + ledger, purchases, unlocks, tips, earnings, payouts, plans,
//! subscriptions, orders and webhooks.
//!
//! `OrderDto.amount` is a `String` on purpose: the Python schema is a `Decimal` and Pydantic renders
//! it as a JSON string (`"5.00"`), which is also the only lossless representation of money.

use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use crate::dto::common::{iso, iso_opt};
use crate::model::money::{
    EarningRow, OrderRow, PayoutRow, PlanRow, SubscriptionRow, TipRow, TransactionRow,
};

/// One ledger row.
#[derive(Debug, Serialize, ToSchema)]
pub struct CoinTransactionDto {
    pub id: i64,
    pub user_id: i64,
    pub amount: i64,
    pub balance_after: i64,
    #[serde(rename = "type")]
    pub kind: String,
    pub reference_type: Option<String>,
    pub reference_id: Option<i64>,
    pub idempotency_key: String,
    pub created_at: String,
}

impl CoinTransactionDto {
    pub fn from_row(row: &TransactionRow) -> Self {
        Self {
            id: row.id,
            user_id: row.user_id,
            amount: row.amount,
            balance_after: row.balance_after,
            kind: row.kind.clone(),
            reference_type: row.reference_type.clone(),
            reference_id: row.reference_id,
            idempotency_key: row.idempotency_key.clone(),
            created_at: iso(row.created_at),
        }
    }
}

/// The wallet and a page of its ledger.
#[derive(Debug, Serialize, ToSchema)]
pub struct WalletDto {
    pub user_id: i64,
    pub balance: i64,
    pub transactions: Vec<CoinTransactionDto>,
    pub total: i64,
    pub skip: u64,
    pub limit: u64,
}

/// `POST /wallet/purchase`.
#[derive(Debug, Deserialize, ToSchema)]
pub struct CoinPurchaseRequest {
    pub coins: i64,
    pub idempotency_key: String,
}

/// The answer of a purchase (a replay answers the same row with `replayed: true`).
#[derive(Debug, Serialize, ToSchema)]
pub struct CoinPurchaseDto {
    pub coins_added: i64,
    pub balance: i64,
    pub replayed: bool,
    pub transaction: CoinTransactionDto,
}

/// The answer of an unlock.
#[derive(Debug, Serialize, ToSchema)]
pub struct ChapterUnlockDto {
    pub chapter_id: i64,
    pub unlocked: bool,
    pub already_unlocked: bool,
    pub price_paid: i64,
    pub balance: i64,
    pub transaction: Option<CoinTransactionDto>,
}

/// `POST /authors/{id}/tip`.
#[derive(Debug, Default, Deserialize, ToSchema)]
pub struct TipRequest {
    pub amount: i64,
    #[serde(default)]
    pub message: Option<String>,
    #[serde(default)]
    pub idempotency_key: Option<String>,
}

/// One tip.
#[derive(Debug, Serialize, ToSchema)]
pub struct TipDto {
    pub id: i64,
    pub from_user_id: i64,
    pub to_user_id: i64,
    pub amount: i64,
    pub platform_fee: i64,
    pub net_amount: i64,
    pub message: Option<String>,
    pub balance: i64,
}

impl TipDto {
    pub fn from_row(row: &TipRow, balance: i64) -> Self {
        Self {
            id: row.id,
            from_user_id: row.from_user_id,
            to_user_id: row.to_user_id,
            amount: row.amount,
            platform_fee: row.platform_fee,
            net_amount: row.net_amount,
            message: row.message.clone(),
            balance,
        }
    }
}

/// The public tip bounds.
#[derive(Debug, Serialize, ToSchema)]
pub struct TipConfigDto {
    pub minimum: i64,
    pub maximum: i64,
    pub platform_fee_percent: i64,
}

/// One earnings row.
#[derive(Debug, Serialize, ToSchema)]
pub struct AuthorEarningDto {
    pub id: i64,
    pub user_id: i64,
    pub amount: i64,
    pub source: String,
    pub source_id: i64,
    pub status: String,
    pub available_at: Option<String>,
    pub paid_out_coins: i64,
    pub paid_out_at: Option<String>,
    pub created_at: String,
}

impl AuthorEarningDto {
    pub fn from_row(row: &EarningRow) -> Self {
        Self {
            id: row.id,
            user_id: row.user_id,
            amount: row.amount,
            source: row.source.clone(),
            source_id: row.source_id,
            status: row.status.clone(),
            available_at: iso_opt(row.available_at),
            paid_out_coins: row.paid_out_coins,
            paid_out_at: iso_opt(row.paid_out_at),
            created_at: iso(row.created_at),
        }
    }
}

/// The author's earnings summary.
#[derive(Debug, Serialize, ToSchema)]
pub struct EarningsSummaryDto {
    pub user_id: i64,
    pub pending: i64,
    pub available: i64,
    pub paid_out: i64,
    pub wallet_balance: i64,
    pub minimum_payout_coins: i64,
    pub earnings: Vec<AuthorEarningDto>,
    pub total: i64,
}

/// One payout request.
#[derive(Debug, Serialize, ToSchema)]
pub struct PayoutRequestDto {
    pub id: i64,
    pub user_id: i64,
    pub amount: i64,
    pub status: String,
    pub payment_method: String,
    pub notes: Option<String>,
    pub processed_by_id: Option<i64>,
    pub processed_at: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

impl PayoutRequestDto {
    pub fn from_row(row: &PayoutRow) -> Self {
        Self {
            id: row.id,
            user_id: row.user_id,
            amount: row.amount,
            status: row.status.clone(),
            payment_method: row.payment_method.clone(),
            notes: row.notes.clone(),
            processed_by_id: row.processed_by_id,
            processed_at: iso_opt(row.processed_at),
            created_at: iso(row.created_at),
            updated_at: iso(row.updated_at),
        }
    }
}

/// `POST /authors/me/payout-request`.
#[derive(Debug, Deserialize, ToSchema)]
pub struct PayoutRequestCreate {
    pub amount: i64,
    pub payment_method: String,
    #[serde(default)]
    pub notes: Option<String>,
}

/// `PATCH /admin/payout-requests/{id}`.
#[derive(Debug, Default, Deserialize, ToSchema)]
pub struct PayoutStatusUpdate {
    pub status: String,
    #[serde(default)]
    pub notes: Option<String>,
}

/// `POST /admin/wallets/{id}/adjust`. A zero amount is refused: an adjustment that changes nothing
/// only pollutes the audit trail.
#[derive(Debug, Deserialize, ToSchema)]
pub struct WalletAdjustRequest {
    pub amount: i64,
    pub reason: String,
}

/// What one earnings release did.
#[derive(Debug, Serialize, ToSchema)]
pub struct EarningsReleaseDto {
    pub released: i64,
    pub credited_coins: i64,
}

// ── Plans and subscriptions ────────────────────────────────────────────────

/// One subscription tier. `price` is the coin amount for one period.
#[derive(Debug, Serialize, ToSchema)]
pub struct SubscriptionPlanDto {
    pub id: i64,
    pub name: String,
    pub description: Option<String>,
    pub price: i64,
    pub duration_days: i64,
    #[schema(value_type = Object)]
    pub benefits: Option<serde_json::Value>,
    pub is_active: bool,
    pub created_at: String,
    pub updated_at: String,
}

impl SubscriptionPlanDto {
    pub fn from_row(row: &PlanRow) -> Self {
        Self {
            id: row.id,
            name: row.name.clone(),
            description: row.description.clone(),
            price: row.price,
            duration_days: row.duration_days,
            benefits: row
                .benefits
                .as_deref()
                .and_then(|raw| serde_json::from_str(raw).ok()),
            is_active: row.is_active,
            created_at: iso(row.created_at),
            updated_at: iso(row.updated_at),
        }
    }
}

/// `POST /admin/subscription-plans`.
#[derive(Debug, Deserialize, ToSchema)]
pub struct SubscriptionPlanCreate {
    pub name: String,
    #[serde(default)]
    pub description: Option<String>,
    pub price: i64,
    #[serde(default = "default_duration")]
    pub duration_days: i64,
    #[serde(default)]
    #[schema(value_type = Object)]
    pub benefits: Option<serde_json::Value>,
    #[serde(default = "default_true")]
    pub is_active: bool,
}

fn default_duration() -> i64 {
    30
}

fn default_true() -> bool {
    true
}

/// `PATCH /admin/subscription-plans/{id}`.
#[derive(Debug, Default, Deserialize, ToSchema)]
pub struct SubscriptionPlanUpdate {
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub price: Option<i64>,
    #[serde(default)]
    pub duration_days: Option<i64>,
    #[serde(default)]
    #[schema(value_type = Object)]
    pub benefits: Option<serde_json::Value>,
    #[serde(default)]
    pub is_active: Option<bool>,
}

/// One running period, with the plan it belongs to.
#[derive(Debug, Serialize, ToSchema)]
pub struct UserSubscriptionDto {
    pub id: i64,
    pub user_id: i64,
    pub plan_id: i64,
    pub status: String,
    pub current_period_start: String,
    pub current_period_end: String,
    pub cancel_at_period_end: bool,
    pub auto_renew: bool,
    pub plan: Option<SubscriptionPlanDto>,
    pub created_at: String,
    pub updated_at: String,
}

impl UserSubscriptionDto {
    pub fn from_row(row: &SubscriptionRow, plan: Option<&PlanRow>) -> Self {
        Self {
            id: row.id,
            user_id: row.user_id,
            plan_id: row.plan_id,
            status: row.status.clone(),
            current_period_start: iso(row.current_period_start),
            current_period_end: iso(row.current_period_end),
            cancel_at_period_end: row.cancel_at_period_end,
            auto_renew: row.auto_renew,
            plan: plan.map(SubscriptionPlanDto::from_row),
            created_at: iso(row.created_at),
            updated_at: iso(row.updated_at),
        }
    }
}

/// `POST /subscriptions`.
#[derive(Debug, Deserialize, ToSchema)]
pub struct SubscribeRequest {
    pub plan_id: i64,
    pub idempotency_key: String,
}

/// `POST /subscriptions/me/renew`.
#[derive(Debug, Deserialize, ToSchema)]
pub struct RenewRequest {
    pub idempotency_key: String,
}

/// The answer of a coin-paid subscription purchase.
#[derive(Debug, Serialize, ToSchema)]
pub struct SubscriptionPurchaseDto {
    pub subscription: UserSubscriptionDto,
    pub coins_spent: i64,
    pub balance: i64,
    pub replayed: bool,
}

// ── Orders, providers and webhooks ─────────────────────────────────────────

/// One enabled provider the client may choose (no configuration values).
#[derive(Debug, Serialize, ToSchema)]
pub struct PaymentProviderDto {
    pub name: String,
    pub display_name: String,
    pub is_crypto: bool,
    pub supports_refunds: bool,
    /// False while a checkout failed recently; advisory only, a retry is always allowed.
    pub available: bool,
}

/// `POST /orders`.
#[derive(Debug, Default, Deserialize, ToSchema)]
pub struct OrderCreate {
    pub order_type: String,
    #[serde(default)]
    pub coins: Option<i64>,
    #[serde(default)]
    pub plan_id: Option<i64>,
    pub idempotency_key: String,
    #[serde(default)]
    pub currency: Option<String>,
    #[serde(default)]
    pub provider: Option<String>,
}

/// `POST …/admin/orders/{id}/approve` and `/reject` — the operator's reason, if they gave one.
///
/// Both endpoints used to accept no body at all, so a client that sent `{"note": …}` got a `200`
/// and the note disappeared (F-102). The note is user content: it is sanitized, bounded to the
/// `orders.payment_note` column, and it lands in the audit entry as well as on the order.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct OrderDecisionRequest {
    #[serde(default)]
    pub note: Option<String>,
}

/// One order.
#[derive(Debug, Serialize, ToSchema)]
pub struct OrderDto {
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
    pub paid_at: Option<String>,
    pub provider_status: Option<String>,
    pub payment_note: Option<String>,
    pub paid_amount: Option<String>,
    pub paid_currency: Option<String>,
    pub requires_review: bool,
    pub manual_refund_required: bool,
    pub created_at: String,
    pub updated_at: String,
}

impl OrderDto {
    pub fn from_row(row: &OrderRow) -> Self {
        Self {
            id: row.id,
            user_id: row.user_id,
            order_type: row.order_type.clone(),
            status: row.status.clone(),
            amount: row.amount.clone(),
            currency: row.currency.clone(),
            coins: row.coins,
            plan_id: row.plan_id,
            subscription_id: row.subscription_id,
            provider: row.provider.clone(),
            provider_order_id: row.provider_order_id.clone(),
            provider_payment_id: row.provider_payment_id.clone(),
            checkout_url: row.checkout_url.clone(),
            idempotency_key: row.idempotency_key.clone(),
            paid_at: iso_opt(row.paid_at),
            provider_status: row.provider_status.clone(),
            payment_note: row.payment_note.clone(),
            paid_amount: row.paid_amount.clone(),
            paid_currency: row.paid_currency.clone(),
            requires_review: row.requires_review,
            manual_refund_required: row.manual_refund_required,
            created_at: iso(row.created_at),
            updated_at: iso(row.updated_at),
        }
    }
}

/// The answer of `POST /orders`: the order plus where to send the payer.
#[derive(Debug, Serialize, ToSchema)]
pub struct OrderCheckoutDto {
    pub order: OrderDto,
    pub checkout_url: String,
}

/// What a provider callback answered.
#[derive(Debug, Serialize, ToSchema)]
pub struct WebhookDto {
    pub received: bool,
    pub provider: String,
    pub event_id: String,
    pub event_type: Option<String>,
    pub status: String,
    pub duplicate: bool,
    pub order_id: Option<i64>,
}
