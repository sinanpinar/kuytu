//! `/api/v1/admin/integrations` — one page for every external service.
//!
//! n8n, NOWPayments and the SMTP relay are the same `settings` rows under different `service`
//! values (ADR-049, ADR-056), and each exposes a probe: a saved credential an admin cannot test is
//! a credential they only discover is wrong from a user.

use axum::Json;
use axum::extract::{Path, State};
use kuytu_core::error::ApiError;

use crate::dto::common::ErrorEnvelope;
use crate::dto::integrations::{
    ConnectionTestDto, EmailTestDto, IntegrationDto, IntegrationUpdate,
};
use crate::extract::admin::Admin;
use crate::routes::{App, Body};
use crate::service::email::{self, SmtpSettings};
use crate::service::integration_settings as integrations;
use crate::service::user as user_service;

/// `GET /api/v1/admin/integrations` — every service, secrets masked.
#[utoipa::path(
    get,
    path = "/api/v1/admin/integrations",
    tag = "admin-integrations",
    security(("bearer" = [])),
    responses(
        (status = 200, description = "The three integrations", body = Vec<IntegrationDto>),
        (status = 401, description = "Missing or invalid access token", body = ErrorEnvelope),
        (status = 403, description = "Not an administrator", body = ErrorEnvelope),
    )
)]
pub async fn list_integrations(
    State(state): App,
    _admin: Admin,
) -> Result<Json<Vec<IntegrationDto>>, ApiError> {
    let mut items = Vec::with_capacity(integrations::SERVICES.len());
    for service in integrations::SERVICES {
        let values = integrations::values(&state.db, &state.config, service).await?;
        items.push(integrations::response(service, &values));
    }
    Ok(Json(items))
}

/// `PUT /api/v1/admin/integrations/{integration}` — validate, persist, audit.
#[utoipa::path(
    put,
    path = "/api/v1/admin/integrations/{integration}",
    tag = "admin-integrations",
    security(("bearer" = [])),
    params(("integration" = String, Path, description = "n8n, nowpayments or smtp")),
    request_body = IntegrationUpdate,
    responses(
        (status = 200, description = "The saved configuration", body = IntegrationDto),
        (status = 401, description = "Missing or invalid access token", body = ErrorEnvelope),
        (status = 403, description = "Not an administrator", body = ErrorEnvelope),
        (status = 404, description = "No such integration", body = ErrorEnvelope),
        (status = 422, description = "A required value is missing or invalid", body = ErrorEnvelope),
    )
)]
pub async fn update_integration(
    State(state): App,
    Admin(actor_id): Admin,
    Path(service): Path<String>,
    Body(body): Body<IntegrationUpdate>,
) -> Result<Json<IntegrationDto>, ApiError> {
    Ok(Json(
        integrations::save(&state.db, &state.config, &service, &body, actor_id).await?,
    ))
}

/// `POST /api/v1/admin/integrations/{integration}/test` — prove what can be proven.
///
/// The probe is deliberately narrow and says so: a TCP connection proves the host, the port and the
/// network, not the credentials. NOWPayments' authenticated probe arrives with the payment provider
/// (W6); until then `detail` states the narrower result rather than claiming a green tick it did not
/// earn.
#[utoipa::path(
    post,
    path = "/api/v1/admin/integrations/{integration}/test",
    tag = "admin-integrations",
    security(("bearer" = [])),
    params(("integration" = String, Path, description = "n8n, nowpayments or smtp")),
    responses(
        (status = 200, description = "The probe result", body = ConnectionTestDto),
        (status = 401, description = "Missing or invalid access token", body = ErrorEnvelope),
        (status = 403, description = "Not an administrator", body = ErrorEnvelope),
        (status = 404, description = "No such integration", body = ErrorEnvelope),
        (status = 422, description = "The saved configuration is incomplete", body = ErrorEnvelope),
    )
)]
pub async fn test_integration(
    State(state): App,
    _admin: Admin,
    Path(service): Path<String>,
) -> Result<Json<ConnectionTestDto>, ApiError> {
    if !integrations::is_known(&service) {
        return Err(ApiError::not_found("Integration"));
    }
    let values = integrations::values(&state.db, &state.config, &service).await?;

    // Analytics is the one integration a TCP connect cannot prove: the tag can load while the
    // beacon is refused, which is a dashboard that stays empty. So Umami gets a real probe.
    if service == "umami" {
        let result = crate::service::analytics::probe(&values, &state.config.site_url).await?;
        return Ok(Json(ConnectionTestDto {
            service,
            connected: result.reachable,
            message: result.message,
            detail: result.detail,
            pageview_accepted: Some(result.pageview_accepted),
        }));
    }

    // A probe must be able to test a service that is not switched on yet.
    integrations::validate(&service, &values, state.config.is_production(), false)?;

    let (host, port) = probe_target(&service, &values)?;
    let target = format!("{host}:{port}");
    let reached = tokio::time::timeout(
        std::time::Duration::from_secs(10),
        tokio::net::TcpStream::connect(&target),
    )
    .await;

    match reached {
        Ok(Ok(_)) => Ok(Json(ConnectionTestDto {
            service: service.clone(),
            connected: true,
            message: format!("Reached {target}"),
            detail: Some(if service == "smtp" {
                "The host and port answered. A test e-mail is the only proof of the login and the \
                 sender address."
                    .to_owned()
            } else {
                "The host and port answered. The API key is proven by the first authenticated \
                 call, not by this probe."
                    .to_owned()
            }),
            // This probe proves the socket, nothing more; saying `false` would claim a pageview
            // was refused, and `null` is the honest answer.
            pageview_accepted: None,
        })),
        Ok(Err(error)) => Err(ApiError::new(
            axum::http::StatusCode::BAD_GATEWAY,
            "INTEGRATION_CONNECTION_FAILED",
            format!("Could not connect to {service} at {target}: {error}"),
        )),
        Err(_) => Err(ApiError::new(
            axum::http::StatusCode::BAD_GATEWAY,
            "INTEGRATION_CONNECTION_FAILED",
            format!("Could not connect to {service} at {target}: timed out"),
        )),
    }
}

/// The host and port a probe dials.
fn probe_target(
    service: &str,
    values: &std::collections::HashMap<String, String>,
) -> Result<(String, u16), ApiError> {
    if service == "smtp" {
        // No `enabled` requirement: the probe already runs `validate(..., require_enabled = false)`,
        // so it can test a relay that is not switched on yet. Demanding `enabled` first made the
        // panel a chicken-and-egg: proving the host and port required enabling the integration, and
        // enabling it required a complete configuration (B-87).
        return Ok((
            values.get("host").cloned().unwrap_or_default(),
            values
                .get("port")
                .and_then(|value| value.trim().parse::<u16>().ok())
                .unwrap_or(587),
        ));
    }

    let base = values.get("base_url").cloned().unwrap_or_default();
    let default_port = if base.starts_with("https") { 443 } else { 80 };
    let authority = base
        .split_once("://")
        .map(|(_, rest)| rest)
        .unwrap_or("")
        .split('/')
        .next()
        .unwrap_or("")
        .to_owned();
    Ok(match authority.rsplit_once(':') {
        Some((host, port)) => (host.to_owned(), port.parse().unwrap_or(default_port)),
        None => (authority, default_port),
    })
}

/// `POST /api/v1/admin/integrations/smtp/test-email` — one real message to the acting admin.
#[utoipa::path(
    post,
    path = "/api/v1/admin/integrations/smtp/test-email",
    tag = "admin-integrations",
    security(("bearer" = [])),
    responses(
        (status = 200, description = "Delivery attempted", body = EmailTestDto),
        (status = 401, description = "Missing or invalid access token", body = ErrorEnvelope),
        (status = 403, description = "Not an administrator", body = ErrorEnvelope),
    )
)]
pub async fn send_test_email(
    State(state): App,
    Admin(actor_id): Admin,
) -> Result<Json<EmailTestDto>, ApiError> {
    let values = integrations::values(&state.db, &state.config, "smtp").await?;
    let settings = SmtpSettings::from_values(&values);
    if !settings.is_configured() {
        // A 409, not a 200 with `delivered: false`: the admin pressed a button and must get a
        // reason they can act on, and a silent false looks like a transient relay hiccup.
        return Err(ApiError::new(
            axum::http::StatusCode::CONFLICT,
            "EMAIL_NOT_CONFIGURED",
            "Enable the SMTP integration and fill in the host and sender address before sending \
             a test message",
        ));
    }

    // The message goes to the acting admin: the point is to prove the relay to the person who
    // configured it, and nobody else's inbox should receive a stray test.
    let recipient = user_service::own_profile(&state.db, actor_id).await?.email;

    let delivery = email::send_test(&settings, &state.config.site_url, &recipient).await;
    Ok(Json(EmailTestDto {
        delivered: delivery.delivered,
        message: if delivery.delivered {
            format!("Test message delivered to {recipient}")
        } else {
            format!("The relay refused the message ({})", delivery.detail)
        },
    }))
}
