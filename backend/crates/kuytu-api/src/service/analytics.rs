//! The Umami analytics integration.
//!
//! Two facts live here because they must not be duplicated anywhere else (ADR-083):
//!
//! * **Where the tracker posts.** The hosted product serves its script from `cloud.umami.is` but
//!   collects on `gateway.umami.is`; a self-hosted instance does both on its own origin. Getting
//!   this wrong is invisible: the tag loads, the beacon is blocked, and the dashboard stays empty.
//!   The derived `collect_url` is what the page writes into `data-host-url` *and* what the content
//!   security policy allows, so the two can never disagree.
//! * **What "it works" means.** A TCP connect proves nothing for analytics, so the probe loads the
//!   script and then posts one real pageview. That writes a single visit into the operator's
//!   dashboard; it is the only way to prove the website id and the collection host together, and
//!   the panel says so before the button is pressed.
//!
//! The website id is not a secret: it is rendered into every page by design.

use std::collections::HashMap;

use kuytu_core::error::ApiError;

use crate::dto::analytics::{AnalyticsConfigDto, AnalyticsTestDto};

/// The host Umami Cloud serves its tracker from.
pub const CLOUD_SCRIPT_HOST: &str = "https://cloud.umami.is";
/// The collection endpoint that belongs to [`CLOUD_SCRIPT_HOST`].
pub const CLOUD_COLLECT_URL: &str = "https://gateway.umami.is";

/// How long the probe waits for the script and for the collection endpoint.
const PROBE_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(5);

/// One integration value, trimmed; an absent key reads as the empty string.
fn read(values: &HashMap<String, String>, key: &str) -> String {
    values
        .get(key)
        .map(|value| value.trim().to_owned())
        .unwrap_or_default()
}

/// Everything the tracker needs, derived from the stored rows.
///
/// Returns the explicit disabled marker when the integration is off or half-configured: a page must
/// never render a tag that cannot report, and a disabled integration must not leave a stale script
/// on the site.
pub fn config(values: &HashMap<String, String>) -> AnalyticsConfigDto {
    let disabled = AnalyticsConfigDto {
        enabled: false,
        script_url: None,
        collect_url: None,
        website_id: None,
    };

    if !read(values, "enabled").eq_ignore_ascii_case("true") {
        return disabled;
    }
    let base_url = read(values, "base_url").trim_end_matches('/').to_owned();
    let website_id = read(values, "website_id");
    if base_url.is_empty() || website_id.is_empty() {
        return disabled;
    }

    let (script_url, default_collect_url) = if base_url == CLOUD_SCRIPT_HOST {
        (format!("{CLOUD_SCRIPT_HOST}/script.js"), CLOUD_COLLECT_URL)
    } else {
        // A self-hosted instance serves both the script and the collection endpoint.
        (format!("{base_url}/script.js"), base_url.as_str())
    };

    // An explicit collection URL wins: it is the documented escape hatch for a proxy in front of
    // the collector. Empty means "use the provider's own endpoint".
    let configured_collect = read(values, "collect_url");
    let collect_url = if configured_collect.is_empty() {
        default_collect_url.to_owned()
    } else {
        configured_collect.trim_end_matches('/').to_owned()
    };

    AnalyticsConfigDto {
        enabled: true,
        script_url: Some(script_url),
        collect_url: Some(collect_url),
        website_id: Some(website_id),
    }
}

/// The host name the probe reports as the page's hostname.
fn host_of(site_url: &str) -> String {
    site_url
        .split_once("://")
        .map(|(_, rest)| rest)
        .unwrap_or(site_url)
        .split('/')
        .next()
        .unwrap_or("")
        .to_owned()
}

/// Prove the integration: load the script, then post one real pageview.
///
/// The 4xx case names the *field* the operator has to fix and never echoes a stored value, the
/// same rule the rest of the integration surface follows.
pub async fn probe(
    values: &HashMap<String, String>,
    site_url: &str,
) -> Result<AnalyticsTestDto, ApiError> {
    let derived = config(values);
    let (Some(script_url), Some(collect_url), Some(website_id)) = (
        derived.script_url.clone(),
        derived.collect_url.clone(),
        derived.website_id.clone(),
    ) else {
        return Err(ApiError::validation(
            "Enable the Umami integration and save a base URL and a website id before testing it",
        )
        .with_field("website_id"));
    };

    let http = reqwest::Client::new();

    // 1. The tracker itself. A 404 here is the common self-hosted mistake (wrong base URL).
    let response = http
        .get(&script_url)
        .timeout(PROBE_TIMEOUT)
        .send()
        .await
        .map_err(|error| {
            ApiError::new(
                http::StatusCode::BAD_GATEWAY,
                "INTEGRATION_CONNECTION_FAILED",
                format!("Could not load the tracker from {script_url}: {error}"),
            )
        })?;
    if !response.status().is_success() {
        return Err(ApiError::validation(format!(
            "The script URL answered {}. Check the base URL.",
            response.status().as_u16()
        ))
        .with_field("base_url"));
    }
    let script = response.text().await.unwrap_or_default();
    if !script.contains("umami") {
        // A captive portal or an HTML error page: a 200 that is not the tracker.
        return Err(ApiError::validation(
            "The script URL answered something that is not the Umami tracker. Check the base URL.",
        )
        .with_field("base_url"));
    }

    // 2. One real pageview, in the payload shape the tracker itself sends.
    let payload = serde_json::json!({
        "type": "event",
        "payload": {
            "website": website_id,
            "hostname": host_of(site_url),
            "url": "/admin/integrations/test",
            "title": "Integration test",
            "language": "en",
            "screen": "1x1",
        }
    });
    let endpoint = format!("{collect_url}/api/send");
    let response = http
        .post(&endpoint)
        .header("content-type", "application/json")
        .header("x-umami-website-id", &website_id)
        .timeout(PROBE_TIMEOUT)
        .json(&payload)
        .send()
        .await
        .map_err(|error| {
            ApiError::new(
                http::StatusCode::BAD_GATEWAY,
                "INTEGRATION_CONNECTION_FAILED",
                format!("Could not reach the collection endpoint at {endpoint}: {error}"),
            )
        })?;

    let status = response.status();
    if !status.is_success() {
        // The collector answers 4xx for an unknown website id, which is exactly the mistake this
        // probe exists to catch.
        return Err(ApiError::validation(format!(
            "The collection endpoint answered {}. Check the website id and the collection URL.",
            status.as_u16()
        ))
        .with_field("website_id"));
    }
    let body: serde_json::Value = response.json().await.unwrap_or(serde_json::Value::Null);
    if body
        .get("disabled")
        .and_then(serde_json::Value::as_bool)
        .unwrap_or(false)
    {
        return Err(ApiError::validation(
            "The analytics dashboard reports this website as disabled. Enable it there first.",
        )
        .with_field("website_id"));
    }

    Ok(AnalyticsTestDto {
        reachable: true,
        pageview_accepted: true,
        message: format!("The tracker loaded and {endpoint} accepted a test pageview"),
        detail: Some(
            "One real pageview was written to the analytics dashboard, titled \"Integration test\"."
                .to_owned(),
        ),
    })
}
#[cfg(test)]
mod tests {
    use super::*;

    fn values(pairs: &[(&str, &str)]) -> HashMap<String, String> {
        let mut map = crate::service::integration_settings::defaults("umami");
        for (key, value) in pairs {
            map.insert((*key).to_owned(), (*value).to_owned());
        }
        map
    }

    #[test]
    fn a_disabled_integration_renders_nothing() {
        let derived = config(&values(&[("website_id", "abc")]));
        assert!(!derived.enabled);
        assert_eq!(derived.script_url, None);
        assert_eq!(derived.collect_url, None);
    }

    #[test]
    fn a_missing_website_id_renders_nothing() {
        let derived = config(&values(&[("enabled", "true")]));
        assert!(!derived.enabled);
    }

    #[test]
    fn cloud_serves_the_script_and_collects_on_the_gateway() {
        let derived = config(&values(&[("enabled", "true"), ("website_id", "abc")]));
        assert!(derived.enabled);
        assert_eq!(
            derived.script_url.as_deref(),
            Some("https://cloud.umami.is/script.js")
        );
        assert_eq!(
            derived.collect_url.as_deref(),
            Some("https://gateway.umami.is")
        );
        assert_eq!(derived.website_id.as_deref(), Some("abc"));
    }

    #[test]
    fn a_self_hosted_instance_collects_on_its_own_origin() {
        let derived = config(&values(&[
            ("enabled", "true"),
            ("website_id", "abc"),
            ("base_url", "https://stats.example.com/"),
        ]));
        assert_eq!(
            derived.script_url.as_deref(),
            Some("https://stats.example.com/script.js")
        );
        assert_eq!(
            derived.collect_url.as_deref(),
            Some("https://stats.example.com")
        );
    }

    #[test]
    fn an_explicit_collection_url_wins() {
        let derived = config(&values(&[
            ("enabled", "true"),
            ("website_id", "abc"),
            ("collect_url", "https://collect.example.com/"),
        ]));
        assert_eq!(
            derived.collect_url.as_deref(),
            Some("https://collect.example.com")
        );
    }

    #[test]
    fn the_pageview_reports_the_site_host() {
        assert_eq!(host_of("https://kuytu.com/path?q=1"), "kuytu.com");
        assert_eq!(host_of("http://127.0.0.1:3000"), "127.0.0.1:3000");
    }
}
