//! `/api/v1/orders`, `/payment-providers`, `/webhooks/{provider}`, `/subscription-plans` and
//! `/subscriptions…`.
//!
//! The webhook is the one endpoint that is *not* behind a bearer token: its proof is the HMAC in
//! `X-Webhook-Signature`, checked against the raw body before anything is parsed.

use axum::Json;
use axum::body::Bytes;
use axum::extract::{Query, State};
use axum::http::HeaderMap;
use kuytu_core::error::ApiError;

use crate::dto::common::ErrorEnvelope;
use crate::dto::money::{
    OrderCheckoutDto, OrderCreate, OrderDecisionRequest, OrderDto, PaymentProviderDto,
    RenewRequest, SubscribeRequest, SubscriptionPlanCreate, SubscriptionPlanDto,
    SubscriptionPlanUpdate, SubscriptionPurchaseDto, UserSubscriptionDto, WebhookDto,
};
use crate::extract::admin::Admin;
use crate::extract::settings::Settings;
use crate::extract::verified::VerifiedUser;
use crate::routes::{App, Body, IdParam};
use crate::service::order as order_service;
use crate::service::pagination::{Pagination, RawPagination};
use crate::service::subscription as subscription_service;

/// `GET /api/v1/payment-providers` — the enabled providers (public).
#[utoipa::path(
    get,
    path = "/api/v1/payment-providers",
    tag = "monetization",
    responses(
        (status = 200, description = "The providers the checkout can use", body = Vec<PaymentProviderDto>),
    )
)]
pub async fn list_payment_providers(
    State(state): App,
) -> Result<Json<Vec<PaymentProviderDto>>, ApiError> {
    Ok(Json(
        order_service::available_providers(&state.db, &state.config).await,
    ))
}

/// `POST /api/v1/orders` — create a coin-purchase checkout.
#[utoipa::path(
    post,
    path = "/api/v1/orders",
    tag = "monetization",
    security(("bearer" = [])),
    request_body = OrderCreate,
    responses(
        (status = 201, description = "The order and where to send the payer", body = OrderCheckoutDto),
        (status = 401, description = "Missing or invalid token", body = ErrorEnvelope),
        (status = 422, description = "A field failed validation", body = ErrorEnvelope),
    )
)]
pub async fn create_order(
    State(state): App,
    Settings(settings): Settings,
    VerifiedUser(user_id): VerifiedUser,
    Body(body): Body<OrderCreate>,
) -> Result<(http::StatusCode, Json<OrderCheckoutDto>), ApiError> {
    let created =
        order_service::create_order(&state.db, &settings, &state.config, user_id, &body).await?;
    Ok((http::StatusCode::CREATED, Json(created)))
}

/// `GET /api/v1/orders` — the caller's order history.
#[utoipa::path(
    get,
    path = "/api/v1/orders",
    tag = "monetization",
    security(("bearer" = [])),
    params(
        ("skip" = Option<u64>, Query, description = "Number of records to skip"),
        ("limit" = Option<u64>, Query, description = "Page size (default 50)"),
    ),
    responses(
        (status = 200, description = "The orders", body = Vec<OrderDto>),
        (status = 401, description = "Missing or invalid token", body = ErrorEnvelope),
        (status = 422, description = "An id or a bound was invalid", body = ErrorEnvelope),
    )
)]
pub async fn list_my_orders(
    State(state): App,
    VerifiedUser(user_id): VerifiedUser,
    Query(raw): Query<RawPagination>,
    Settings(settings): Settings,
) -> Result<Json<Vec<OrderDto>>, ApiError> {
    let page = Pagination::from_query(&raw, &settings, Some(50))?;
    Ok(Json(
        order_service::my_orders(&state.db, user_id, page.skip, page.limit).await?,
    ))
}

/// `GET /api/v1/orders/{order_id}` — one of the caller's orders.
#[utoipa::path(
    get,
    path = "/api/v1/orders/{order_id}",
    tag = "monetization",
    security(("bearer" = [])),
    params(("order_id" = i64, Path, description = "Order id")),
    responses(
        (status = 200, description = "The order", body = OrderDto),
        (status = 401, description = "Missing or invalid token", body = ErrorEnvelope),
        (status = 404, description = "No such order for this account", body = ErrorEnvelope),
        (status = 422, description = "The id is not an integer", body = ErrorEnvelope),
    )
)]
pub async fn get_order(
    State(state): App,
    IdParam(order_id): IdParam,
    VerifiedUser(user_id): VerifiedUser,
) -> Result<Json<OrderDto>, ApiError> {
    Ok(Json(
        order_service::get_order(&state.db, user_id, order_id).await?,
    ))
}

/// `POST /api/v1/webhooks/{provider}` — a provider callback.
///
/// The body is taken as raw bytes on purpose: the signature covers the exact bytes the provider
/// sent, so re-serialising the parsed JSON would invalidate it.
#[utoipa::path(
    post,
    path = "/api/v1/webhooks/{provider}",
    tag = "monetization",
    params(("provider" = String, Path, description = "Provider name")),
    request_body = serde_json::Value,
    responses(
        (status = 200, description = "The event was seen", body = WebhookDto),
        (status = 401, description = "The signature does not match", body = ErrorEnvelope),
        (status = 404, description = "No such provider", body = ErrorEnvelope),
        (status = 422, description = "The body is not a valid event", body = ErrorEnvelope),
    )
)]
pub async fn provider_webhook(
    State(state): App,
    axum::extract::Path(provider): axum::extract::Path<String>,
    headers: HeaderMap,
    body: Bytes,
) -> Result<Json<WebhookDto>, ApiError> {
    // The mock and the crypto provider sign different headers with different algorithms; the
    // provider name decides which one the request is held to.
    let signature = headers
        .get(if provider == order_service::NOWPAYMENTS {
            "x-nowpayments-sig"
        } else {
            "x-webhook-signature"
        })
        .and_then(|value| value.to_str().ok());
    Ok(Json(
        order_service::handle_webhook(&state.db, &state.config, &provider, signature, &body)
            .await?,
    ))
}

/// `GET /api/v1/admin/orders` (admin only).
#[utoipa::path(
    get,
    path = "/api/v1/admin/orders",
    tag = "admin",
    security(("bearer" = [])),
    params(
        (
            "order_type" = Option<String>,
            Query,
            description = "Filter by order type: coin_purchase or subscription"
        ),
        (
            "payment_flag" = Option<String>,
            Query,
            description = "Filter by a payment state: underpaid, overpaid, late, review or manual_refund"
        ),
        ("skip" = Option<u64>, Query, description = "Number of records to skip"),
        ("limit" = Option<u64>, Query, description = "Page size (default 50)"),
        ("user_id" = Option<i64>, Query, description = "Filter by account"),
        ("status" = Option<String>, Query, description = "Filter by status"),
        ("sort" = Option<String>, Query, description = "Whitelisted column (default created_at)"),
        ("order" = Option<String>, Query, description = "asc or desc (default)"),
    ),
    responses(
        (status = 200, description = "Every order", body = Vec<OrderDto>),
        (status = 401, description = "Missing or invalid token", body = ErrorEnvelope),
        (status = 403, description = "Not an admin", body = ErrorEnvelope),
        (status = 422, description = "An ordering value was invalid", body = ErrorEnvelope),
    )
)]
pub async fn list_orders(
    State(state): App,
    _admin: Admin,
    Query(pairs): Query<Vec<(String, String)>>,
    Settings(settings): Settings,
) -> Result<axum::response::Response, ApiError> {
    let mut raw = RawPagination::default();
    let mut user_id = None;
    let mut status = None;
    let mut order_type = None;
    let mut payment_flag = None;
    let mut sort = "created_at".to_owned();
    let mut descending = true;
    for (key, value) in pairs {
        match key.as_str() {
            "skip" => raw.skip = Some(value),
            "limit" => raw.limit = Some(value),
            "status" => status = Some(value),
            "order_type" => order_type = Some(value),
            "payment_flag" => payment_flag = Some(value),
            "user_id" => {
                user_id = Some(value.trim().parse::<i64>().map_err(|_| {
                    ApiError::validation(
                        "Input should be a valid integer, unable to parse string as an integer",
                    )
                    .with_field("user_id")
                })?)
            }
            "sort" => sort = value,
            "order" => {
                descending = match value.as_str() {
                    "asc" => false,
                    "desc" => true,
                    _ => {
                        return Err(ApiError::validation("Input should be 'asc' or 'desc'")
                            .with_field("order"));
                    }
                }
            }
            _ => {}
        }
    }
    let page = Pagination::from_query(&raw, &settings, Some(50))?;
    let clause = crate::repo::monetization::order_order(&sort, descending).ok_or_else(|| {
        ApiError::validation(format!("Unknown sort column: {sort}")).with_field("sort")
    })?;
    let (items, total) = order_service::all_orders(
        &state.db,
        user_id,
        status.as_deref(),
        order_type.as_deref(),
        payment_flag.as_deref(),
        page.skip,
        page.limit,
        clause,
    )
    .await?;
    Ok(crate::routes::with_total_count(items, total))
}

/// `POST /api/v1/admin/orders/{order_id}/approve` (admin only).
///
/// An optional `{"note": …}` records **why** an operator overrode the provider. It is stored on the
/// order and in the audit entry (F-102); a bodyless call behaves exactly as before.
#[utoipa::path(
    post,
    path = "/api/v1/admin/orders/{order_id}/approve",
    tag = "admin",
    security(("bearer" = [])),
    request_body = Option<OrderDecisionRequest>,
    params(("order_id" = i64, Path, description = "Order id")),
    responses(
        (status = 200, description = "The now-delivered order", body = OrderDto),
        (status = 403, description = "Not an admin", body = ErrorEnvelope),
        (status = 404, description = "No such order", body = ErrorEnvelope),
        (status = 409, description = "The order cannot be approved", body = ErrorEnvelope),
        (status = 422, description = "An id, a bound or the note was invalid", body = ErrorEnvelope),
    )
)]
pub async fn approve_order(
    State(state): App,
    IdParam(order_id): IdParam,
    Admin(actor_id): Admin,
    body: Option<Json<OrderDecisionRequest>>,
) -> Result<Json<OrderDto>, ApiError> {
    let note = body.and_then(|Json(request)| request.note);
    Ok(Json(
        order_service::approve_order(&state.db, actor_id, order_id, note.as_deref()).await?,
    ))
}

/// `POST /api/v1/admin/orders/{order_id}/reject` (admin only).
///
/// The note works exactly as on `/approve`.
#[utoipa::path(
    post,
    path = "/api/v1/admin/orders/{order_id}/reject",
    tag = "admin",
    security(("bearer" = [])),
    request_body = Option<OrderDecisionRequest>,
    params(("order_id" = i64, Path, description = "Order id")),
    responses(
        (status = 200, description = "The rejected order", body = OrderDto),
        (status = 403, description = "Not an admin", body = ErrorEnvelope),
        (status = 404, description = "No such order", body = ErrorEnvelope),
        (status = 409, description = "The order cannot be rejected", body = ErrorEnvelope),
        (status = 422, description = "An id, a bound or the note was invalid", body = ErrorEnvelope),
    )
)]
pub async fn reject_order(
    State(state): App,
    IdParam(order_id): IdParam,
    Admin(actor_id): Admin,
    body: Option<Json<OrderDecisionRequest>>,
) -> Result<Json<OrderDto>, ApiError> {
    let note = body.and_then(|Json(request)| request.note);
    Ok(Json(
        order_service::reject_order(&state.db, actor_id, order_id, note.as_deref()).await?,
    ))
}

/// `POST /api/v1/admin/orders/{order_id}/refund` (admin only).
#[utoipa::path(
    post,
    path = "/api/v1/admin/orders/{order_id}/refund",
    tag = "admin",
    security(("bearer" = [])),
    params(("order_id" = i64, Path, description = "Order id")),
    responses(
        (status = 200, description = "The refunded order", body = OrderDto),
        (status = 403, description = "Not an admin", body = ErrorEnvelope),
        (status = 404, description = "No such order", body = ErrorEnvelope),
        (status = 409, description = "Only paid orders can be refunded", body = ErrorEnvelope),
        (status = 422, description = "An id or a bound was invalid", body = ErrorEnvelope),
    )
)]
pub async fn refund_order(
    State(state): App,
    IdParam(order_id): IdParam,
    Admin(actor_id): Admin,
) -> Result<Json<OrderDto>, ApiError> {
    Ok(Json(
        order_service::refund_order(&state.db, actor_id, order_id).await?,
    ))
}

/// `GET /api/v1/subscription-plans` — the active plans (public).
#[utoipa::path(
    get,
    path = "/api/v1/subscription-plans",
    tag = "monetization",
    params(
        ("skip" = Option<i64>, Query, description = "Skip"),
        ("limit" = Option<i64>, Query, description = "Limit"),
    ),
    responses(
        (status = 200, description = "The plans on sale", body = Vec<SubscriptionPlanDto>),
        (status = 422, description = "An id or a bound was invalid", body = ErrorEnvelope),
    )
)]
pub async fn list_plans(State(state): App) -> Result<Json<Vec<SubscriptionPlanDto>>, ApiError> {
    Ok(Json(subscription_service::active_plans(&state.db).await?))
}

/// `GET /api/v1/admin/subscription-plans` (admin only).
#[utoipa::path(
    get,
    path = "/api/v1/admin/subscription-plans",
    tag = "admin",
    security(("bearer" = [])),
    params(
        ("skip" = Option<i64>, Query, description = "Skip"),
        ("limit" = Option<i64>, Query, description = "Limit"),
    ),
    responses(
        (status = 200, description = "Every plan, inactive included", body = Vec<SubscriptionPlanDto>),
        (status = 403, description = "Not an admin", body = ErrorEnvelope),
        (status = 422, description = "An id or a bound was invalid", body = ErrorEnvelope),
    )
)]
pub async fn list_all_plans(
    State(state): App,
    _admin: Admin,
    Query(raw): Query<RawPagination>,
    Settings(settings): Settings,
) -> Result<axum::response::Response, ApiError> {
    // `skip`/`limit` were declared in this handler's contract and read by nothing: a caller could
    // not page the directory at all. They are parsed and honoured since ADR-116.
    let page = Pagination::from_query(&raw, &settings, Some(50))?;
    let (items, total) = subscription_service::all_plans(&state.db, page.skip, page.limit).await?;
    Ok(crate::routes::with_total_count(items, total))
}

/// `POST /api/v1/admin/subscription-plans` (admin only).
#[utoipa::path(
    post,
    path = "/api/v1/admin/subscription-plans",
    tag = "admin",
    security(("bearer" = [])),
    request_body = SubscriptionPlanCreate,
    responses(
        (status = 201, description = "The new plan", body = SubscriptionPlanDto),
        (status = 403, description = "Not an admin", body = ErrorEnvelope),
        (status = 409, description = "The name is taken", body = ErrorEnvelope),
        (status = 422, description = "A field failed validation", body = ErrorEnvelope),
    )
)]
pub async fn create_plan(
    State(state): App,
    Admin(actor_id): Admin,
    Body(body): Body<SubscriptionPlanCreate>,
) -> Result<(http::StatusCode, Json<SubscriptionPlanDto>), ApiError> {
    let plan = subscription_service::create_plan(&state.db, actor_id, &body).await?;
    Ok((http::StatusCode::CREATED, Json(plan)))
}

/// `PATCH /api/v1/admin/subscription-plans/{plan_id}` (admin only).
#[utoipa::path(
    patch,
    path = "/api/v1/admin/subscription-plans/{plan_id}",
    tag = "admin",
    security(("bearer" = [])),
    params(("plan_id" = i64, Path, description = "Plan id")),
    request_body = SubscriptionPlanUpdate,
    responses(
        (status = 200, description = "The updated plan", body = SubscriptionPlanDto),
        (status = 403, description = "Not an admin", body = ErrorEnvelope),
        (status = 404, description = "No such plan", body = ErrorEnvelope),
        (status = 409, description = "The name is taken", body = ErrorEnvelope),
        (status = 422, description = "A field failed validation", body = ErrorEnvelope),
    )
)]
pub async fn update_plan(
    State(state): App,
    IdParam(plan_id): IdParam,
    Admin(actor_id): Admin,
    Body(body): Body<SubscriptionPlanUpdate>,
) -> Result<Json<SubscriptionPlanDto>, ApiError> {
    Ok(Json(
        subscription_service::update_plan(&state.db, actor_id, plan_id, &body).await?,
    ))
}

/// `GET /api/v1/subscriptions/me` — the caller's running period, or `null`.
#[utoipa::path(
    get,
    path = "/api/v1/subscriptions/me",
    tag = "monetization",
    security(("bearer" = [])),
    responses(
        (status = 200, description = "The running subscription, or null", body = Option<UserSubscriptionDto>),
        (status = 401, description = "Missing or invalid token", body = ErrorEnvelope),
    )
)]
pub async fn my_subscription(
    State(state): App,
    VerifiedUser(user_id): VerifiedUser,
) -> Result<Json<Option<UserSubscriptionDto>>, ApiError> {
    Ok(Json(
        subscription_service::current(&state.db, user_id).await?,
    ))
}

/// `POST /api/v1/subscriptions` — buy or extend a period with coins.
#[utoipa::path(
    post,
    path = "/api/v1/subscriptions",
    tag = "monetization",
    security(("bearer" = [])),
    request_body = SubscribeRequest,
    responses(
        (status = 201, description = "The period and the wallet after it", body = SubscriptionPurchaseDto),
        (status = 401, description = "Missing or invalid token", body = ErrorEnvelope),
        (status = 402, description = "Not enough coins", body = ErrorEnvelope),
        (status = 404, description = "No such plan", body = ErrorEnvelope),
        (status = 422, description = "A field failed validation", body = ErrorEnvelope),
    )
)]
pub async fn subscribe(
    State(state): App,
    VerifiedUser(user_id): VerifiedUser,
    Body(body): Body<SubscribeRequest>,
) -> Result<(http::StatusCode, Json<SubscriptionPurchaseDto>), ApiError> {
    let purchase =
        subscription_service::purchase(&state.db, user_id, body.plan_id, &body.idempotency_key)
            .await?;
    Ok((http::StatusCode::CREATED, Json(purchase)))
}

/// `POST /api/v1/subscriptions/me/renew` — pay for another period.
#[utoipa::path(
    post,
    path = "/api/v1/subscriptions/me/renew",
    tag = "monetization",
    security(("bearer" = [])),
    request_body = RenewRequest,
    responses(
        (status = 201, description = "The extended period", body = SubscriptionPurchaseDto),
        (status = 401, description = "Missing or invalid token", body = ErrorEnvelope),
        (status = 402, description = "Not enough coins", body = ErrorEnvelope),
        (status = 404, description = "No subscription to renew", body = ErrorEnvelope),
        (status = 409, description = "The subscription has ended", body = ErrorEnvelope),
        (status = 422, description = "An id or a bound was invalid", body = ErrorEnvelope),
    )
)]
pub async fn renew_subscription(
    State(state): App,
    VerifiedUser(user_id): VerifiedUser,
    Body(body): Body<RenewRequest>,
) -> Result<(http::StatusCode, Json<SubscriptionPurchaseDto>), ApiError> {
    let renewed = subscription_service::renew(&state.db, user_id, &body.idempotency_key).await?;
    Ok((http::StatusCode::CREATED, Json(renewed)))
}

/// `PATCH /api/v1/subscriptions/{subscription_id}/cancel` — end with the paid period.
#[utoipa::path(
    patch,
    path = "/api/v1/subscriptions/{subscription_id}/cancel",
    tag = "monetization",
    security(("bearer" = [])),
    params(("subscription_id" = i64, Path, description = "Subscription id")),
    responses(
        (status = 200, description = "The flagged period", body = UserSubscriptionDto),
        (status = 401, description = "Missing or invalid token", body = ErrorEnvelope),
        (status = 404, description = "No such subscription for this account", body = ErrorEnvelope),
        (status = 422, description = "An id or a bound was invalid", body = ErrorEnvelope),
    )
)]
pub async fn cancel_subscription(
    State(state): App,
    IdParam(subscription_id): IdParam,
    VerifiedUser(user_id): VerifiedUser,
) -> Result<Json<UserSubscriptionDto>, ApiError> {
    Ok(Json(
        subscription_service::cancel(&state.db, user_id, subscription_id).await?,
    ))
}

/// `GET /api/v1/admin/subscriptions` (admin only).
#[utoipa::path(
    get,
    path = "/api/v1/admin/subscriptions",
    tag = "admin",
    security(("bearer" = [])),
    params(
        ("skip" = Option<u64>, Query, description = "Number of records to skip"),
        ("limit" = Option<u64>, Query, description = "Page size (default 50)"),
        ("status" = Option<String>, Query, description = "Filter by status"),
    ),
    responses(
        (status = 200, description = "Every subscription", body = Vec<UserSubscriptionDto>),
        (status = 403, description = "Not an admin", body = ErrorEnvelope),
        (status = 422, description = "An id or a bound was invalid", body = ErrorEnvelope),
    )
)]
pub async fn list_subscriptions(
    State(state): App,
    _admin: Admin,
    Query(pairs): Query<Vec<(String, String)>>,
    Settings(settings): Settings,
) -> Result<axum::response::Response, ApiError> {
    let mut raw = RawPagination::default();
    let mut status = None;
    for (key, value) in pairs {
        match key.as_str() {
            "skip" => raw.skip = Some(value),
            "limit" => raw.limit = Some(value),
            "status" => status = Some(value),
            _ => {}
        }
    }
    let page = Pagination::from_query(&raw, &settings, Some(50))?;
    let (items, total) = subscription_service::all_subscriptions(
        &state.db,
        status.as_deref(),
        page.skip,
        page.limit,
    )
    .await?;
    Ok(crate::routes::with_total_count(items, total))
}

/// The reminder sweep query.
#[derive(Debug, Default, serde::Deserialize)]
pub struct ReminderQuery {
    pub days: Option<String>,
}

/// `POST /api/v1/admin/subscriptions/reminders` — run the expiry sweep now (admin only).
#[utoipa::path(
    post,
    path = "/api/v1/admin/subscriptions/reminders",
    tag = "monetization",
    security(("bearer" = [])),
    params(
        ("days" = Option<i64>, Query, description = "Days"),
    ),
    responses(
        (status = 200, description = "How many were checked and notified", body = serde_json::Value),
        (status = 403, description = "Not an admin", body = ErrorEnvelope),
        (status = 422, description = "An out-of-range lead time", body = ErrorEnvelope),
    )
)]
pub async fn send_subscription_reminders(
    State(state): App,
    Settings(settings): Settings,
    Query(query): Query<ReminderQuery>,
    Admin(_actor): Admin,
) -> Result<Json<serde_json::Value>, ApiError> {
    let days = match query.days.as_deref() {
        None => None,
        Some(raw) => {
            let value = raw.trim().parse::<i64>().map_err(|_| {
                ApiError::validation(
                    "Input should be a valid integer, unable to parse string as an integer",
                )
                .with_field("days")
            })?;
            if !(1..=90).contains(&value) {
                return Err(ApiError::validation(
                    "Input should be greater than or equal to 1 and less than or equal to 90",
                )
                .with_field("days"));
            }
            Some(value)
        }
    };
    let (notified, checked) =
        crate::service::subscription::send_reminders_with(&state.db, &settings, days).await?;
    Ok(Json(
        serde_json::json!({ "notified": notified, "checked": checked }),
    ))
}
