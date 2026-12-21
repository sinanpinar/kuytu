//! Transactional e-mail: the SMTP integration reader and the console fallback.
//!
//! Two behaviours are contract and are why this module exists:
//!
//! * **The relay is an integration, not an env value.** Host, port, username, password and sender
//!   live in the shared `settings` table under `service='smtp'`, the password encrypted with
//!   `SETTINGS_ENCRYPTION_KEY` (ADR-056).
//! * **An unconfigured relay is not a failure.** The Python service logs the message and reports
//!   `(delivered = true, "logged (console backend)")`, which is what lets the automated suites — and
//!   a developer without a mailbox — finish a sign-up. A production deployment cannot boot in that
//!   state, so this is not a hole.
//!
//! An undecryptable secret degrades to "unset" with a log line (the B-57 pattern): a rotated
//! encryption key must not turn every sign-up into a 500.

use std::collections::HashMap;
use std::time::Duration;

use kuytu_core::config::Config;
use lettre::message::{Mailbox, MultiPart};
use lettre::transport::smtp::authentication::Credentials;
use lettre::{AsyncSmtpTransport, AsyncTransport, Message, Tokio1Executor};
use sqlx::MySqlPool;

/// One send attempt's result; `detail` mirrors the Python `(delivered, detail)` tuple because the
/// 503 body names the failure class.
#[derive(Debug, Clone)]
pub struct Delivery {
    pub delivered: bool,
    pub detail: String,
}

impl Delivery {
    fn console() -> Self {
        Self {
            delivered: true,
            detail: "logged (console backend)".to_owned(),
        }
    }

    fn failure(detail: impl Into<String>) -> Self {
        Self {
            delivered: false,
            detail: detail.into(),
        }
    }
}

/// The resolved relay configuration.
#[derive(Debug, Clone)]
pub struct SmtpSettings {
    pub enabled: bool,
    pub host: String,
    pub port: u16,
    pub username: String,
    pub password: String,
    pub from_email: String,
}

impl SmtpSettings {
    /// Read the integration from the shared `settings` table.
    ///
    /// Delegates to `integration_settings::values`, so there is exactly one decryption
    /// implementation in the workspace: the SMTP reader used to carry its own copy, and two
    /// copies of an AES-GCM reader is two chances to diverge on the error path.
    pub async fn load(pool: &MySqlPool, config: &Config) -> sqlx::Result<Self> {
        let values = match crate::service::integration_settings::values(pool, config, "smtp").await
        {
            Ok(values) => values,
            Err(error) => {
                tracing::warn!(error = %error, "the SMTP integration could not be read");
                return Ok(Self::disabled());
            }
        };
        Ok(Self::from_values(&values))
    }

    /// Apply the merged values to this struct.
    pub fn from_values(values: &HashMap<String, String>) -> Self {
        let read = |key: &str| values.get(key).cloned().unwrap_or_default();
        Self {
            enabled: read("enabled").eq_ignore_ascii_case("true"),
            host: read("host"),
            port: read("port").trim().parse().unwrap_or(587),
            username: read("username"),
            password: read("password"),
            from_email: read("from_email"),
        }
    }

    /// The relay as it reads when nothing is configured.
    pub fn disabled() -> Self {
        Self {
            enabled: false,
            host: String::new(),
            port: 587,
            username: String::new(),
            password: String::new(),
            from_email: String::new(),
        }
    }

    /// A relay that can actually deliver: switched on, with a host and a sender.
    pub fn is_configured(&self) -> bool {
        self.enabled && !self.host.trim().is_empty() && !self.from_email.trim().is_empty()
    }

    /// Build the transport for one send.
    fn transport(&self) -> Option<AsyncSmtpTransport<Tokio1Executor>> {
        let builder = AsyncSmtpTransport::<Tokio1Executor>::starttls_relay(&self.host)
            .or_else(|_| AsyncSmtpTransport::<Tokio1Executor>::relay(&self.host))
            .ok()?
            .port(self.port)
            .timeout(Some(Duration::from_secs(15)));
        let builder = if self.username.trim().is_empty() {
            builder
        } else {
            builder.credentials(Credentials::new(
                self.username.clone(),
                self.password.clone(),
            ))
        };
        Some(builder.build())
    }
}

/// Send one message, reporting a delivery class instead of a bare boolean.
pub async fn send(
    settings: &SmtpSettings,
    site_url: &str,
    to: &str,
    subject: &str,
    text: &str,
) -> Delivery {
    if !settings.is_configured() {
        // Console backend: the code is deliberately visible in the log (ADR-023) and the flow
        // still completes. A production deployment cannot boot with the relay off.
        tracing::info!(to = %to, subject = %subject, body = %text, "email (console)");
        return Delivery::console();
    }

    let (Ok(from), Ok(to)) = (
        settings.from_email.parse::<Mailbox>(),
        to.parse::<Mailbox>(),
    ) else {
        return Delivery::failure("invalid-mailbox");
    };

    let html = render_html(subject, text, site_url);
    let Some(transport) = settings.transport() else {
        return Delivery::failure("smtp-unreachable");
    };

    // A multipart alternative sets its own Content-Type; adding one by hand would conflict.
    let built = Message::builder()
        .from(from)
        .to(to)
        .subject(subject)
        .multipart(MultiPart::alternative_plain_html(text.to_owned(), html));

    let message = match built {
        Ok(message) => message,
        Err(_) => return Delivery::failure("compose"),
    };

    match transport.send(message).await {
        Ok(_) => Delivery {
            delivered: true,
            detail: "sent".to_owned(),
        },
        Err(error) => {
            tracing::warn!(error = %error, to = %subject, "SMTP delivery failed");
            Delivery::failure(classify(&error.to_string()))
        }
    }
}

/// The failure classes the Python service maps to an error code (`delivery_error_code`).
fn classify(detail: &str) -> String {
    let lowered = detail.to_ascii_lowercase();
    if lowered.contains("auth") || lowered.contains("credential") {
        return "smtp-auth".to_owned();
    }
    if lowered.contains("connect") || lowered.contains("refused") || lowered.contains("dns") {
        return "smtp-unreachable".to_owned();
    }
    if lowered.contains("timeout") || lowered.contains("timed out") {
        return "smtp-timeout".to_owned();
    }
    "smtp-send".to_owned()
}

/// A minimal HTML body. The plain-text part carries the code; the subject never does, because a
/// lock-screen preview shows subjects.
fn render_html(subject: &str, text: &str, site_url: &str) -> String {
    let escaped = text
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;");
    format!(
        "<!doctype html><html><body style=\"font-family:system-ui,sans-serif;line-height:1.5\">\
         <h2>{subject}</h2><pre style=\"white-space:pre-wrap;font:inherit\">{escaped}</pre>\
         <p><a href=\"{site_url}\">{site_url}</a></p></body></html>"
    )
}

/// Mail a verification code. The code stays out of the subject on purpose.
pub async fn send_verification_code(
    settings: &SmtpSettings,
    site_url: &str,
    to: &str,
    code: &str,
    ttl_minutes: i64,
) -> Delivery {
    let text = format!(
        "Your Kuytu verification code is {code}\n\n\
         It expires in {ttl_minutes} minutes. If you did not ask for this, ignore this message.\n\n\
         {site_url}"
    );
    send(
        settings,
        site_url,
        to,
        "Your Kuytu verification code",
        &text,
    )
    .await
}

/// Mail a password-reset code.
pub async fn send_password_reset_code(
    settings: &SmtpSettings,
    site_url: &str,
    to: &str,
    code: &str,
    ttl_minutes: i64,
) -> Delivery {
    let text = format!(
        "Your Kuytu password reset code is {code}\n\n\
         It expires in {ttl_minutes} minutes. If you did not ask for this, ignore this message \
         and your password stays unchanged.\n\n{site_url}"
    );
    send(settings, site_url, to, "Reset your Kuytu password", &text).await
}

/// Mail a code that confirms a new address (sent to the *new* address).
pub async fn send_email_change_code(
    settings: &SmtpSettings,
    site_url: &str,
    to: &str,
    code: &str,
    ttl_minutes: i64,
) -> Delivery {
    let text = format!(
        "Your Kuytu e-mail change code is {code}\n\n\
         It expires in {ttl_minutes} minutes. Enter it to make this your sign-in address.\n\n\
         {site_url}"
    );
    send(
        settings,
        site_url,
        to,
        "Confirm your new Kuytu e-mail address",
        &text,
    )
    .await
}

/// Send one real test message and report *why* it failed.
///
/// Unlike the transactional senders this must not fall back to the console: the admin pressed a
/// button and expects to learn whether the relay works, so a disabled or incomplete relay is a
/// failure here, not a logged message.
pub async fn send_test(settings: &SmtpSettings, site_url: &str, to: &str) -> Delivery {
    if !settings.is_configured() {
        return Delivery::failure("smtp-disabled");
    }
    let missing: Vec<&str> = [
        ("host", settings.host.as_str()),
        ("from_email", settings.from_email.as_str()),
    ]
    .into_iter()
    .filter(|(_, value)| value.trim().is_empty())
    .map(|(key, _)| key)
    .collect();
    if !missing.is_empty() {
        return Delivery::failure("smtp-incomplete");
    }

    let text = format!(
        "This is a test message from Kuytu.\n\nIf you can read it, the relay, the login and \
         the sender address all work.\n\n{site_url}"
    );
    send(settings, site_url, to, "Kuytu test message", &text).await
}
