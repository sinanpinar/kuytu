//! Router assembly.
//!
//! The middleware order mirrors `backend/app/main.py` exactly, outermost first:
//!
//! ```text
//! security headers → request id → trusted host → CORS → router
//! ```
//!
//! Getting this wrong is observable: a `400 Invalid host header` must still carry an
//! `X-Request-ID`, and the hardening headers must be present on error responses too. In axum
//! the **last** `.layer()` call is the outermost one, so the calls below read bottom-up.

use std::time::Duration;

use axum::Json;
use axum::Router;
use axum::middleware as axum_middleware;
use axum::response::Response;
use axum::routing::get;
use http::HeaderValue;
use http::Method;
use kuytu_core::AppState;
use kuytu_core::config::Config;
use kuytu_core::error::not_found_response;
use kuytu_core::middleware::{
    add_request_id, normalize_error_bodies, security_headers, trusted_host,
};
use tower_http::cors::{AllowHeaders, AllowOrigin, CorsLayer};

use crate::openapi;
use crate::rate_limit;
use crate::routes;

/// The methods Starlette advertises when `allow_methods=["*"]` is configured. The list is
/// static (it does *not* mirror the request), so the preflight response matches the Python
/// application.
const CORS_METHODS: [Method; 7] = [
    Method::DELETE,
    Method::GET,
    Method::HEAD,
    Method::OPTIONS,
    Method::PATCH,
    Method::POST,
    Method::PUT,
];

/// `max_age` Starlette's `CORSMiddleware` uses by default.
const CORS_MAX_AGE: Duration = Duration::from_secs(600);

/// Build the `/api/v1` surface for the W1 slice.
///
/// Only the paths listed here exist; everything else answers the documented `404` envelope, and
/// `scripts/openapi_parity.py` reports the rest as `pending` rather than as drift.
fn api_v1(state: &AppState) -> Router<AppState> {
    use axum::routing::{get, post};

    // Login carries its own bucket *in addition to* the general one, exactly like the
    // route-level `Depends(rate_limit("login"))` in the Python router.
    let login = Router::new()
        .route("/auth/login", post(routes::auth::login))
        .layer(axum_middleware::from_fn_with_state(
            (
                state.clone(),
                rate_limit::Bucket {
                    prefix: "login",
                    exempt_prefixes: &[],
                },
            ),
            rate_limit::limit,
        ));

    // Sign-up and recovery each carry the stricter bucket the Python router attaches to them.
    let register = Router::new()
        .route("/auth/register", post(routes::auth::register))
        .layer(axum_middleware::from_fn_with_state(
            (
                state.clone(),
                rate_limit::Bucket {
                    prefix: "register",
                    exempt_prefixes: &[],
                },
            ),
            rate_limit::limit,
        ));
    let confirm = Router::new()
        .route(
            "/auth/register/confirm",
            post(routes::auth::confirm_registration),
        )
        .route(
            "/auth/change-email/confirm",
            post(routes::auth::confirm_email_change),
        )
        .layer(axum_middleware::from_fn_with_state(
            (
                state.clone(),
                rate_limit::Bucket {
                    prefix: "email_confirm",
                    exempt_prefixes: &[],
                },
            ),
            rate_limit::limit,
        ));
    let verify = Router::new()
        .route(
            "/auth/register/resend-code",
            post(routes::auth::resend_registration_code),
        )
        .route(
            "/auth/change-email",
            post(routes::auth::request_email_change),
        )
        .layer(axum_middleware::from_fn_with_state(
            (
                state.clone(),
                rate_limit::Bucket {
                    prefix: "email_verify",
                    exempt_prefixes: &[],
                },
            ),
            rate_limit::limit,
        ));
    let password_reset = Router::new()
        .route(
            "/auth/request-password-reset",
            post(routes::auth::request_password_reset),
        )
        .route("/auth/reset-password", post(routes::auth::reset_password))
        .route("/auth/change-password", post(routes::auth::change_password))
        .layer(axum_middleware::from_fn_with_state(
            (
                state.clone(),
                rate_limit::Bucket {
                    prefix: "password_reset",
                    exempt_prefixes: &[],
                },
            ),
            rate_limit::limit,
        ));

    // The tip bucket is the one that moves real money, so it gets its own ceiling rather than the
    // general one (Python: `Depends(rate_limit("tip"))`).
    let tip = Router::new()
        .route("/authors/{author_id}/tip", post(routes::wallet::tip_author))
        .layer(axum_middleware::from_fn_with_state(
            (
                state.clone(),
                rate_limit::Bucket {
                    prefix: "tip",
                    exempt_prefixes: &[],
                },
            ),
            rate_limit::limit,
        ));

    // Reports carry their own bucket: `RATE_LIMIT_REPORT_PER_MINUTE` existed since the port and was
    // attached to nothing. It matters most now that a copyright notice needs no account (F-96), so
    // the client IP is the only thing standing between the queue and a flood.
    let reports = Router::new()
        .route(
            "/reports/content",
            post(routes::moderation::create_content_report)
                .get(routes::moderation::list_content_reports),
        )
        .route(
            "/reports/copyright",
            post(routes::moderation::create_copyright_report)
                .get(routes::moderation::list_copyright_reports),
        )
        .route(
            "/reports/error",
            post(routes::moderation::create_error_report)
                .get(routes::moderation::list_error_reports),
        )
        .route(
            "/reports/content/{report_id}",
            get(routes::moderation::get_content_report)
                .patch(routes::moderation::update_content_report),
        )
        .route(
            "/reports/copyright/{report_id}",
            get(routes::moderation::get_copyright_report)
                .patch(routes::moderation::update_copyright_report),
        )
        .route(
            "/reports/error/{report_id}",
            get(routes::moderation::get_error_report)
                .patch(routes::moderation::update_error_report),
        )
        .layer(axum_middleware::from_fn_with_state(
            (
                state.clone(),
                rate_limit::Bucket {
                    prefix: "report",
                    exempt_prefixes: &[],
                },
            ),
            rate_limit::limit,
        ));
    // Comment **writes** carry their own bucket: a comment is the one free-text write a reader can
    // repeat without limit, and `RATE_LIMIT_COMMENT_PER_MINUTE` was registered at the port and
    // attached to nothing (B-91). Reading the thread stays on the general bucket — 20 reads/min
    // would throttle an ordinary reader.
    let comment_writes = Router::new()
        .route(
            "/stories/{story_id}/chapters/{chapter_id}/comments",
            post(routes::social::create_comment),
        )
        .route(
            "/comments/{comment_id}",
            axum::routing::patch(routes::social::update_comment)
                .delete(routes::social::delete_comment),
        )
        .layer(axum_middleware::from_fn_with_state(
            (
                state.clone(),
                rate_limit::Bucket {
                    prefix: "comment",
                    exempt_prefixes: &[],
                },
            ),
            rate_limit::limit,
        ));

    // A data export is a complete dump of one account, so it has its own small budget
    // (`RATE_LIMIT_EXPORT_PER_MINUTE`, 2/min) — documented in ADR-030, registered, and until now
    // attached to no route (B-91).
    let data_export = Router::new()
        .route("/users/me/export", get(routes::users::export_my_data))
        .layer(axum_middleware::from_fn_with_state(
            (
                state.clone(),
                rate_limit::Bucket {
                    prefix: "export",
                    exempt_prefixes: &[],
                },
            ),
            rate_limit::limit,
        ));

    Router::new()
        .merge(tip)
        .merge(reports)
        .merge(comment_writes)
        .merge(data_export)
        .route("/auth/refresh", post(routes::auth::refresh))
        .route("/auth/logout", post(routes::auth::logout))
        .route("/auth/logout-all", post(routes::auth::logout_all))
        .route(
            "/users/me",
            get(routes::users::me)
                .patch(routes::users::update_me)
                .delete(routes::users::delete_my_account),
        )
        .route(
            "/categories",
            get(routes::taxonomy::list_categories).post(routes::admin_taxonomy::create_category),
        )
        .route(
            "/categories/{category_id}",
            get(routes::taxonomy::get_category).patch(routes::admin_taxonomy::update_category),
        )
        .route(
            "/tags",
            get(routes::taxonomy::list_tags).post(routes::admin_taxonomy::create_tag),
        )
        .route(
            "/tags/{tag_id}",
            get(routes::taxonomy::get_tag).patch(routes::admin_taxonomy::update_tag),
        )
        .route(
            "/admin/categories",
            get(routes::admin_taxonomy::list_categories),
        )
        .route(
            "/admin/categories/{category_id}/detach",
            post(routes::admin_taxonomy::detach_category),
        )
        .route("/admin/tags", get(routes::admin_taxonomy::list_tags))
        .route(
            "/admin/tags/{tag_id}/detach",
            post(routes::admin_taxonomy::detach_tag),
        )
        .route(
            "/admin/users/{user_id}/role",
            axum::routing::patch(routes::admin_moderation::change_role),
        )
        .route("/ai-stories/config", get(routes::ai_stories::config))
        .route(
            "/ai-stories/jobs",
            get(routes::ai_stories::list_jobs).post(routes::ai_stories::create_job),
        )
        .route(
            "/ai-stories/jobs/{job_id}",
            get(routes::ai_stories::get_job),
        )
        .route(
            "/ai-stories/jobs/{job_id}/cancel",
            post(routes::ai_stories::cancel_job),
        )
        .route(
            "/ai-stories/jobs/{job_id}/start",
            post(routes::ai_stories::start_job),
        )
        .route(
            "/ai-stories/jobs/{job_id}/progress",
            post(routes::ai_stories::progress),
        )
        .route(
            "/ai-stories/jobs/{job_id}/result",
            post(routes::ai_stories::result),
        )
        .route(
            "/ai-stories/jobs/{job_id}/failure",
            post(routes::ai_stories::failure),
        )
        .route(
            "/admin/ai-stories/prices",
            get(routes::ai_stories::admin_prices).patch(routes::ai_stories::update_prices),
        )
        .route(
            "/admin/ai-stories/settings",
            get(routes::ai_stories::admin_settings).patch(routes::ai_stories::update_settings),
        )
        .route(
            "/admin/ai-stories/jobs",
            get(routes::ai_stories::admin_jobs),
        )
        .route(
            "/admin/ai-stories/jobs/{job_id}/refund",
            post(routes::ai_stories::admin_refund),
        )
        .route("/admin/automation/status", get(routes::automation::status))
        .route(
            "/admin/automation/mode",
            axum::routing::patch(routes::automation::update_mode),
        )
        .route("/admin/outbox", get(routes::automation::list_outbox))
        .route(
            "/admin/outbox/{event_id}/requeue",
            post(routes::automation::requeue),
        )
        .route(
            "/admin/service-accounts",
            get(routes::automation::list_service_accounts),
        )
        .route(
            "/admin/service-accounts/{account_id}/keys/{key_id}/revoke",
            post(routes::automation::revoke_service_key),
        )
        .route("/admin/users", get(routes::admin_moderation::list_users))
        .route(
            "/admin/users/{user_id}",
            get(routes::admin_moderation::get_user),
        )
        .route(
            "/admin/users/{user_id}/ban",
            post(routes::admin_moderation::ban_user),
        )
        .route(
            "/admin/users/{user_id}/unban",
            post(routes::admin_moderation::unban_user),
        )
        .route(
            "/admin/users/{user_id}/suspend",
            post(routes::admin_moderation::suspend_user),
        )
        .route(
            "/admin/users/{user_id}/shadow-ban",
            post(routes::admin_moderation::shadow_ban_user),
        )
        .route(
            "/admin/audit-log",
            get(routes::admin_moderation::list_audit_log),
        )
        .route(
            "/admin/banned-terms",
            get(routes::admin_moderation::list_banned_terms)
                .post(routes::admin_moderation::add_banned_term),
        )
        .route(
            "/admin/banned-terms/{term_id}",
            axum::routing::delete(routes::admin_moderation::remove_banned_term),
        )
        .route(
            "/moderation/queue/{story_id}/approve",
            post(routes::moderation::approve_story),
        )
        .route(
            "/moderation/queue/{story_id}/reject",
            post(routes::moderation::reject_story),
        )
        .route(
            "/moderation/queue/{story_id}/unpublish",
            post(routes::moderation::unpublish_story),
        )
        .route(
            "/moderation/queue/{story_id}/claim",
            post(routes::moderation::claim_story),
        )
        .route(
            "/moderation/queue/{story_id}/release",
            post(routes::moderation::release_story),
        )
        .route(
            "/moderation/queue/{story_id}/reopen",
            post(routes::moderation::reopen_story),
        )
        .route("/moderation/queue", get(routes::moderation::list_queue))
        .route(
            "/moderation/queue/{story_id}/context",
            get(routes::moderation::story_context),
        )
        .route(
            "/moderation/chapters/{chapter_id}/context",
            get(routes::moderation::chapter_context),
        )
        .route(
            "/moderation/reviews",
            post(routes::moderation::create_review),
        )
        .route(
            "/moderation/chapters/{chapter_id}/approve",
            post(routes::moderation::approve_chapter),
        )
        .route(
            "/moderation/chapters/{chapter_id}/reject",
            post(routes::moderation::reject_chapter),
        )
        .route(
            "/moderation/chapters/{chapter_id}/unpublish",
            post(routes::moderation::unpublish_chapter),
        )
        .route(
            "/moderation/chapters/{chapter_id}/claim",
            post(routes::moderation::claim_chapter),
        )
        .route(
            "/moderation/chapters/{chapter_id}/release",
            post(routes::moderation::release_chapter),
        )
        .route(
            "/moderation/chapters/{chapter_id}/reopen",
            post(routes::moderation::reopen_chapter),
        )
        .route(
            "/moderation/notes",
            get(routes::moderation::list_notes).post(routes::moderation::create_note),
        )
        .route("/ads", get(routes::ads::get_ads))
        .route("/ads/slots", get(routes::ads::get_slots))
        .route("/ads/{campaign_id}/click", post(routes::ads::record_click))
        .route(
            "/admin/ad-placements",
            get(routes::ads::list_placements).post(routes::ads::create_placement),
        )
        .route(
            "/admin/ad-placements/{placement_id}",
            axum::routing::patch(routes::ads::update_placement),
        )
        .route(
            "/admin/ad-campaigns",
            get(routes::ads::list_campaigns).post(routes::ads::create_campaign),
        )
        .route(
            "/admin/ad-campaigns/{campaign_id}",
            axum::routing::patch(routes::ads::update_campaign),
        )
        .route("/admin/ads/flush", post(routes::ads::flush_counters))
        .route("/users/me/stories", get(routes::users::my_stories))
        .route(
            "/users/{user_id}/stories",
            get(routes::users::author_stories),
        )
        .route("/users/{user_id}", get(routes::users::public_profile))
        .route(
            "/users/{user_id}/favorites",
            get(routes::social::list_favorites),
        )
        .route(
            "/users/{user_id}/follow",
            post(routes::social::toggle_follow),
        )
        .route(
            "/users/{user_id}/social",
            get(routes::social::user_social_state),
        )
        .route(
            "/users/{user_id}/followers",
            get(routes::social::list_followers),
        )
        .route(
            "/users/{user_id}/following",
            get(routes::social::list_following),
        )
        .route(
            "/stories",
            get(routes::stories::list_stories).post(routes::stories::create_story),
        )
        .route(
            "/stories/{story_id}",
            get(routes::stories::get_story)
                .patch(routes::stories::update_story)
                .delete(routes::stories::delete_story),
        )
        .route(
            "/stories/{story_id}/submit",
            post(routes::stories::submit_story),
        )
        .route(
            "/stories/{story_id}/withdraw",
            post(routes::stories::withdraw_story),
        )
        .route(
            "/stories/{story_id}/unpublish",
            post(routes::stories::unpublish_story),
        )
        .route(
            "/stories/{story_id}/chapters",
            get(routes::chapters::list_chapters).post(routes::chapters::create_chapter),
        )
        .route(
            "/stories/{story_id}/chapters/{chapter_id}",
            get(routes::chapters::get_chapter)
                .patch(routes::chapters::update_chapter)
                .delete(routes::chapters::delete_chapter),
        )
        .route(
            "/stories/{story_id}/chapters/{chapter_id}/submit",
            post(routes::chapters::submit_chapter),
        )
        .route(
            "/stories/{story_id}/chapters/{chapter_id}/withdraw",
            post(routes::chapters::withdraw_chapter),
        )
        .route(
            "/stories/{story_id}/chapters/{chapter_id}/unpublish",
            post(routes::chapters::unpublish_chapter),
        )
        .route(
            "/stories/{story_id}/chapters/{chapter_id}/autosave",
            get(routes::chapters::get_autosave).post(routes::chapters::save_autosave),
        )
        .route("/search/stories", get(routes::search::search_stories))
        .route(
            "/stories/{story_id}/like",
            post(routes::social::toggle_like),
        )
        .route(
            "/stories/{story_id}/favorite",
            post(routes::social::toggle_favorite),
        )
        .route(
            "/stories/{story_id}/social",
            get(routes::social::story_social_state),
        )
        .route(
            "/stories/{story_id}/chapters/{chapter_id}/comments",
            get(routes::social::list_comments),
        )
        .route(
            "/reading-progress/{story_id}/{chapter_id}",
            axum::routing::patch(routes::social::update_reading_progress),
        )
        .route("/notifications", get(routes::social::list_notifications))
        .route(
            "/notifications/unread-count",
            get(routes::social::unread_notification_count),
        )
        .route(
            "/notifications/read-all",
            axum::routing::patch(routes::social::mark_all_notifications_read),
        )
        .route(
            "/notifications/{notification_id}/read",
            axum::routing::patch(routes::social::mark_notification_read),
        )
        .route("/wallet", get(routes::wallet::get_wallet))
        .route("/wallet/purchase", post(routes::wallet::purchase_coins))
        .route(
            "/stories/{story_id}/chapters/{chapter_id}/unlock",
            post(routes::wallet::unlock_chapter),
        )
        .route("/tips/config", get(routes::wallet::tip_config))
        .route("/authors/me/earnings", get(routes::wallet::my_earnings))
        .route(
            "/authors/me/payout-requests",
            get(routes::wallet::my_payout_requests),
        )
        .route(
            "/authors/me/payout-request",
            post(routes::wallet::create_payout_request),
        )
        .route(
            "/payment-providers",
            get(routes::order::list_payment_providers),
        )
        .route(
            "/orders",
            get(routes::order::list_my_orders).post(routes::order::create_order),
        )
        .route("/orders/{order_id}", get(routes::order::get_order))
        .route(
            "/webhooks/{provider}",
            post(routes::order::provider_webhook),
        )
        .route("/subscription-plans", get(routes::order::list_plans))
        .route("/subscriptions", post(routes::order::subscribe))
        .route("/subscriptions/me", get(routes::order::my_subscription))
        .route(
            "/subscriptions/me/renew",
            post(routes::order::renew_subscription),
        )
        .route(
            "/subscriptions/{subscription_id}/cancel",
            axum::routing::patch(routes::order::cancel_subscription),
        )
        .route("/admin/orders", get(routes::order::list_orders))
        .route(
            "/admin/orders/{order_id}/approve",
            post(routes::order::approve_order),
        )
        .route(
            "/admin/orders/{order_id}/reject",
            post(routes::order::reject_order),
        )
        .route(
            "/admin/orders/{order_id}/refund",
            post(routes::order::refund_order),
        )
        .route(
            "/admin/payout-requests",
            get(routes::wallet::list_payout_requests),
        )
        .route(
            "/admin/payout-requests/{payout_id}",
            axum::routing::patch(routes::wallet::update_payout_request),
        )
        .route(
            "/admin/earnings/release",
            post(routes::wallet::release_earnings),
        )
        .route(
            "/admin/wallets/{user_id}/adjust",
            post(routes::wallet::adjust_wallet),
        )
        .route(
            "/admin/subscription-plans",
            get(routes::order::list_all_plans).post(routes::order::create_plan),
        )
        .route(
            "/admin/subscription-plans/{plan_id}",
            axum::routing::patch(routes::order::update_plan),
        )
        .route(
            "/admin/subscriptions",
            get(routes::order::list_subscriptions),
        )
        .route(
            "/admin/subscriptions/reminders",
            post(routes::order::send_subscription_reminders),
        )
        .route("/blocklist", get(routes::social::list_blocked_users))
        .route(
            "/blocklist/{blocked_id}",
            post(routes::social::block_user).delete(routes::social::unblock_user),
        )
        .route(
            "/admin/settings",
            get(routes::admin_settings::get_settings).put(routes::admin_settings::update_settings),
        )
        .route(
            "/analytics/config",
            get(routes::analytics::analytics_config),
        )
        .route(
            "/admin/integrations",
            get(routes::admin_integrations::list_integrations),
        )
        .route(
            "/admin/integrations/smtp/test-email",
            post(routes::admin_integrations::send_test_email),
        )
        .route(
            "/admin/integrations/{integration}",
            axum::routing::put(routes::admin_integrations::update_integration),
        )
        .route(
            "/admin/integrations/{integration}/test",
            post(routes::admin_integrations::test_integration),
        )
        .merge(login)
        .merge(register)
        .merge(confirm)
        .merge(verify)
        .merge(password_reset)
        // Provider callbacks authenticate with their own signature; the client limiter must not
        // throttle a busy processor (`_GENERAL_RATE_LIMIT_EXEMPT`).
        .layer(axum_middleware::from_fn_with_state(
            (
                state.clone(),
                rate_limit::Bucket {
                    prefix: "general",
                    exempt_prefixes: &["/api/v1/webhooks/"],
                },
            ),
            rate_limit::limit,
        ))
        // Outermost: one settings read per request (ADR-100). Every sub-router's limiter and every
        // handler then reads the same snapshot, so the map is loaded once instead of twice (B-93).
        .layer(axum_middleware::from_fn_with_state(
            state.clone(),
            crate::extract::settings::snapshot,
        ))
}

/// Build the application router for the given state.
pub fn build_app(state: AppState) -> Router {
    let config = state.config.clone();

    Router::new()
        .route("/health", get(routes::health::health))
        .route("/ready", get(routes::health::ready))
        .merge(openapi_route(&config))
        .nest("/api/v1", api_v1(&state))
        .fallback(fallback)
        .with_state(state)
        // Innermost: turn axum's empty 405 body into the documented JSON shape while keeping
        // the `Allow` header the router produced.
        .layer(axum_middleware::from_fn(normalize_error_bodies))
        .layer(cors_layer(&config))
        .layer(axum_middleware::from_fn_with_state(
            config.clone(),
            trusted_host,
        ))
        .layer(axum_middleware::from_fn(add_request_id))
        .layer(axum_middleware::from_fn_with_state(
            config,
            security_headers,
        ))
}

/// CORS exactly as the Python application configured it: an explicit origin list (credentials
/// are allowed, so a wildcard origin would be invalid), the static method list Starlette
/// advertises, the requested headers echoed back and the same preflight cache lifetime.
fn cors_layer(config: &Config) -> CorsLayer {
    let origins: Vec<HeaderValue> = config
        .cors_origins_list()
        .iter()
        .filter_map(|origin| HeaderValue::from_str(origin).ok())
        .collect();

    CorsLayer::new()
        .allow_origin(AllowOrigin::list(origins))
        .allow_credentials(true)
        .allow_methods(CORS_METHODS)
        .allow_headers(AllowHeaders::mirror_request())
        .max_age(CORS_MAX_AGE)
}

async fn fallback() -> Response {
    not_found_response()
}

/// `/openapi.json` — the document `npm run gen:api` reads.
///
/// Served outside production only, and only when `OPENAPI_JSON_ENABLED` is on: the interactive
/// Swagger console is a development aid, and the raw document carries no console but still
/// describes every accepted input. A disabled document answers the framework 404, exactly like the
/// Python application where `openapi_url` becomes `None`.
fn openapi_route(config: &Config) -> Router<AppState> {
    if !config.openapi_json_enabled || config.is_production() {
        return Router::new();
    }
    Router::new().route("/openapi.json", get(|| async { Json(openapi::document()) }))
}
