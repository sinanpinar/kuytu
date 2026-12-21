//! `/api/v1/wallet`, `/wallet/purchase`, the chapter unlock, tips, author earnings and payouts.
//!
//! Every handler that moves coins uses [`VerifiedUser`]: the email gate is part of the write policy,
//! and the caller's id never comes from the body.

use axum::Json;
use axum::extract::{Query, State};
use kuytu_core::error::ApiError;

use crate::dto::common::ErrorEnvelope;
use crate::dto::money::{
    ChapterUnlockDto, CoinPurchaseDto, CoinPurchaseRequest, CoinTransactionDto, EarningsReleaseDto,
    EarningsSummaryDto, PayoutRequestCreate, PayoutRequestDto, PayoutStatusUpdate, TipConfigDto,
    TipDto, TipRequest, WalletAdjustRequest, WalletDto,
};
use crate::extract::admin::Admin;
use crate::extract::settings::Settings;
use crate::extract::verified::VerifiedUser;
use crate::routes::chapters::ChapterPath;
use crate::routes::{App, Body, IdParam};
use crate::service::earnings as earnings_service;
use crate::service::pagination::{Pagination, RawPagination};
use crate::service::wallet as wallet_service;

/// `GET /api/v1/wallet` — the balance and a page of its ledger.
#[utoipa::path(
    get,
    path = "/api/v1/wallet",
    tag = "coins",
    security(("bearer" = [])),
    params(
        ("skip" = Option<u64>, Query, description = "Number of records to skip"),
        ("limit" = Option<u64>, Query, description = "Page size (default 50)"),
    ),
    responses(
        (status = 200, description = "The wallet", body = WalletDto),
        (status = 401, description = "Missing or invalid token", body = ErrorEnvelope),
        (status = 422, description = "A bound was invalid", body = ErrorEnvelope),
    )
)]
pub async fn get_wallet(
    State(state): App,
    VerifiedUser(user_id): VerifiedUser,
    Query(raw): Query<RawPagination>,
    Settings(settings): Settings,
) -> Result<Json<WalletDto>, ApiError> {
    let page = Pagination::from_query(&raw, &settings, Some(50))?;
    Ok(Json(
        wallet_service::wallet(&state.db, user_id, page.skip, page.limit).await?,
    ))
}

/// `POST /api/v1/wallet/purchase` — development-only direct credit.
#[utoipa::path(
    post,
    path = "/api/v1/wallet/purchase",
    tag = "coins",
    security(("bearer" = [])),
    request_body = CoinPurchaseRequest,
    responses(
        (status = 201, description = "The credit (or the replay of it)", body = CoinPurchaseDto),
        (status = 401, description = "Missing or invalid token", body = ErrorEnvelope),
        (status = 403, description = "Direct purchases are disabled", body = ErrorEnvelope),
        (status = 422, description = "A field failed validation", body = ErrorEnvelope),
    )
)]
pub async fn purchase_coins(
    State(state): App,
    Settings(settings): Settings,
    VerifiedUser(user_id): VerifiedUser,
    Body(body): Body<CoinPurchaseRequest>,
) -> Result<(http::StatusCode, Json<CoinPurchaseDto>), ApiError> {
    let purchase =
        wallet_service::purchase(&state.db, &settings, &state.config, user_id, &body).await?;
    Ok((http::StatusCode::CREATED, Json(purchase)))
}

/// `POST /api/v1/stories/{story_id}/chapters/{chapter_id}/unlock` — buy a paid chapter.
#[utoipa::path(
    post,
    path = "/api/v1/stories/{story_id}/chapters/{chapter_id}/unlock",
    tag = "coins",
    security(("bearer" = [])),
    params(
        ("chapter_id" = i64, Path, description = "Chapter id"),
        ("story_id" = i64, Path, description = "Story id"),
    ),
    responses(
        (status = 200, description = "The unlock (or the fact it was already bought)", body = ChapterUnlockDto),
        (status = 401, description = "Missing or invalid token", body = ErrorEnvelope),
        (status = 402, description = "Not enough coins", body = ErrorEnvelope),
        (status = 404, description = "No such chapter", body = ErrorEnvelope),
        (status = 422, description = "The chapter is not published", body = ErrorEnvelope),
    )
)]
pub async fn unlock_chapter(
    State(state): App,
    Settings(settings): Settings,
    parts: ChapterPath,
    VerifiedUser(user_id): VerifiedUser,
) -> Result<Json<ChapterUnlockDto>, ApiError> {
    Ok(Json(
        wallet_service::unlock_chapter(
            &state.db,
            &settings,
            parts.story_id,
            parts.chapter_id,
            user_id,
        )
        .await?,
    ))
}

/// `GET /api/v1/tips/config` — public tip bounds.
#[utoipa::path(
    get,
    path = "/api/v1/tips/config",
    tag = "coins",
    responses(
        (status = 200, description = "The bounds the form uses", body = TipConfigDto),
    )
)]
pub async fn tip_config(Settings(settings): Settings) -> Result<Json<TipConfigDto>, ApiError> {
    Ok(Json(wallet_service::tip_config(&settings).await?))
}

/// `POST /api/v1/authors/{author_id}/tip` — send coins to an author.
#[utoipa::path(
    post,
    path = "/api/v1/authors/{author_id}/tip",
    tag = "coins",
    security(("bearer" = [])),
    request_body = TipRequest,
    params(
        ("author_id" = i64, Path, description = "Author id"),
    ),
    responses(
        (status = 201, description = "The tip", body = TipDto),
        (status = 401, description = "Missing or invalid token", body = ErrorEnvelope),
        (status = 402, description = "Not enough coins", body = ErrorEnvelope),
        (status = 404, description = "No such author", body = ErrorEnvelope),
        (status = 422, description = "The amount failed validation", body = ErrorEnvelope),
    )
)]
pub async fn tip_author(
    State(state): App,
    Settings(settings): Settings,
    IdParam(author_id): IdParam,
    VerifiedUser(user_id): VerifiedUser,
    Body(body): Body<TipRequest>,
) -> Result<(http::StatusCode, Json<TipDto>), ApiError> {
    let tip = wallet_service::tip_author(&state.db, &settings, author_id, user_id, &body).await?;
    Ok((http::StatusCode::CREATED, Json(tip)))
}

/// `GET /api/v1/authors/me/earnings` — the author's totals and ledger.
#[utoipa::path(
    get,
    path = "/api/v1/authors/me/earnings",
    tag = "coins",
    security(("bearer" = [])),
    params(
        ("skip" = Option<u64>, Query, description = "Number of records to skip"),
        ("limit" = Option<u64>, Query, description = "Page size (default 50)"),
    ),
    responses(
        (status = 200, description = "The earnings summary", body = EarningsSummaryDto),
        (status = 401, description = "Missing or invalid token", body = ErrorEnvelope),
        (status = 422, description = "An id or a bound was invalid", body = ErrorEnvelope),
    )
)]
pub async fn my_earnings(
    State(state): App,
    VerifiedUser(user_id): VerifiedUser,
    Query(raw): Query<RawPagination>,
    Settings(settings): Settings,
) -> Result<Json<EarningsSummaryDto>, ApiError> {
    let page = Pagination::from_query(&raw, &settings, Some(50))?;
    Ok(Json(
        earnings_service::summary(&state.db, &settings, user_id, page.skip, page.limit).await?,
    ))
}

/// `GET /api/v1/authors/me/payout-requests` — the author's own requests.
#[utoipa::path(
    get,
    path = "/api/v1/authors/me/payout-requests",
    tag = "coins",
    security(("bearer" = [])),
    params(
        ("skip" = Option<u64>, Query, description = "Number of records to skip"),
        ("limit" = Option<u64>, Query, description = "Page size (default 50)"),
    ),
    responses(
        (status = 200, description = "The payout requests", body = Vec<PayoutRequestDto>),
        (status = 401, description = "Missing or invalid token", body = ErrorEnvelope),
        (status = 422, description = "An id or a bound was invalid", body = ErrorEnvelope),
    )
)]
pub async fn my_payout_requests(
    State(state): App,
    VerifiedUser(user_id): VerifiedUser,
    Query(raw): Query<RawPagination>,
    Settings(settings): Settings,
) -> Result<Json<Vec<PayoutRequestDto>>, ApiError> {
    let page = Pagination::from_query(&raw, &settings, Some(50))?;
    Ok(Json(
        earnings_service::own_payouts(&state.db, user_id, page.skip, page.limit).await?,
    ))
}

/// `POST /api/v1/authors/me/payout-request` — ask for a payout.
#[utoipa::path(
    post,
    path = "/api/v1/authors/me/payout-request",
    tag = "coins",
    security(("bearer" = [])),
    request_body = PayoutRequestCreate,
    responses(
        (status = 201, description = "The request", body = PayoutRequestDto),
        (status = 401, description = "Missing or invalid token", body = ErrorEnvelope),
        (status = 409, description = "A request is already waiting", body = ErrorEnvelope),
        (status = 422, description = "The amount failed validation", body = ErrorEnvelope),
    )
)]
pub async fn create_payout_request(
    State(state): App,
    Settings(settings): Settings,
    VerifiedUser(user_id): VerifiedUser,
    Body(body): Body<PayoutRequestCreate>,
) -> Result<(http::StatusCode, Json<PayoutRequestDto>), ApiError> {
    let request = earnings_service::create_payout(&state.db, &settings, user_id, &body).await?;
    Ok((http::StatusCode::CREATED, Json(request)))
}

/// `GET /api/v1/admin/payout-requests` (admin only).
#[utoipa::path(
    get,
    path = "/api/v1/admin/payout-requests",
    tag = "admin",
    security(("bearer" = [])),
    params(
        ("skip" = Option<u64>, Query, description = "Number of records to skip"),
        ("limit" = Option<u64>, Query, description = "Page size (default 50)"),
        ("status" = Option<String>, Query, description = "Filter by status"),
        ("sort" = Option<String>, Query, description = "Whitelisted column (default id)"),
        ("order" = Option<String>, Query, description = "asc or desc (default)"),
    ),
    responses(
        (status = 200, description = "Every payout request", body = Vec<PayoutRequestDto>),
        (status = 401, description = "Missing or invalid token", body = ErrorEnvelope),
        (status = 403, description = "Not an admin", body = ErrorEnvelope),
        (status = 422, description = "An ordering value was invalid", body = ErrorEnvelope),
    )
)]
pub async fn list_payout_requests(
    State(state): App,
    _admin: Admin,
    Query(pairs): Query<Vec<(String, String)>>,
    Settings(settings): Settings,
) -> Result<axum::response::Response, ApiError> {
    let mut raw = RawPagination::default();
    let mut status = None;
    let mut sort = "id".to_owned();
    let mut descending = true;
    for (key, value) in pairs {
        match key.as_str() {
            "skip" => raw.skip = Some(value),
            "limit" => raw.limit = Some(value),
            "status" => status = Some(value),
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
    let clause = crate::repo::wallet::payout_order(&sort, descending).ok_or_else(|| {
        ApiError::validation(format!("Unknown sort column: {sort}")).with_field("sort")
    })?;
    let (items, total) =
        earnings_service::payouts(&state.db, status.as_deref(), page.skip, page.limit, clause)
            .await?;
    Ok(crate::routes::with_total_count(items, total))
}

/// `PATCH /api/v1/admin/payout-requests/{payout_id}` (admin only).
#[utoipa::path(
    patch,
    path = "/api/v1/admin/payout-requests/{payout_id}",
    tag = "admin",
    security(("bearer" = [])),
    request_body = PayoutStatusUpdate,
    params(
        ("payout_id" = i64, Path, description = "Payout id"),
    ),
    responses(
        (status = 200, description = "The decided request", body = PayoutRequestDto),
        (status = 403, description = "Not an admin", body = ErrorEnvelope),
        (status = 404, description = "No such request", body = ErrorEnvelope),
        (status = 409, description = "Already decided", body = ErrorEnvelope),
        (status = 422, description = "The status is not allowed", body = ErrorEnvelope),
    )
)]
pub async fn update_payout_request(
    State(state): App,
    IdParam(payout_id): IdParam,
    Admin(actor_id): Admin,
    Body(body): Body<PayoutStatusUpdate>,
) -> Result<Json<PayoutRequestDto>, ApiError> {
    Ok(Json(
        earnings_service::update_payout(&state.db, actor_id, payout_id, &body).await?,
    ))
}

/// `POST /api/v1/admin/earnings/release` (admin only).
#[utoipa::path(
    post,
    path = "/api/v1/admin/earnings/release",
    tag = "admin",
    security(("bearer" = [])),
    responses(
        (status = 200, description = "How many earnings matured", body = EarningsReleaseDto),
        (status = 403, description = "Not an admin", body = ErrorEnvelope),
    )
)]
pub async fn release_earnings(
    State(state): App,
    Admin(actor_id): Admin,
) -> Result<Json<EarningsReleaseDto>, ApiError> {
    Ok(Json(
        wallet_service::release_earnings(&state.db, actor_id).await?,
    ))
}

/// `POST /api/v1/admin/wallets/{user_id}/adjust` (admin only, reason mandatory).
#[utoipa::path(
    post,
    path = "/api/v1/admin/wallets/{user_id}/adjust",
    tag = "admin",
    security(("bearer" = [])),
    request_body = WalletAdjustRequest,
    params(
        ("user_id" = i64, Path, description = "User id"),
    ),
    responses(
        (status = 200, description = "The ledger row the adjustment created", body = CoinTransactionDto),
        (status = 402, description = "The debit exceeds the balance", body = ErrorEnvelope),
        (status = 403, description = "Not an admin", body = ErrorEnvelope),
        (status = 404, description = "No such account", body = ErrorEnvelope),
        (status = 422, description = "A zero amount or no reason", body = ErrorEnvelope),
    )
)]
pub async fn adjust_wallet(
    State(state): App,
    IdParam(user_id): IdParam,
    Admin(actor_id): Admin,
    Body(body): Body<WalletAdjustRequest>,
) -> Result<Json<CoinTransactionDto>, ApiError> {
    Ok(Json(
        wallet_service::admin_adjust(&state.db, actor_id, user_id, body.amount, &body.reason)
            .await?,
    ))
}
