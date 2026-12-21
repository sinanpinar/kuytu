//! Ad placements and campaigns.

use sqlx::{MySql, MySqlPool, QueryBuilder};

/// The four slots the product ships with; the migration seeds them, and an empty table is repaired
/// on read so a fresh install still renders a header ad slot.
pub const DEFAULT_PLACEMENTS: [(&str, &str); 12] = [
    // Legacy locations, kept so a row from an earlier deploy still resolves.
    ("header", "Above the page content"),
    ("sidebar", "Side column"),
    ("between_chapters", "Between chapter paragraphs"),
    ("footer", "Below the page content"),
    // Page placements (ADR-133).
    ("home_hero", "Home: the band under the hero"),
    ("home_infeed", "Home: in the newest-stories grid"),
    ("list_infeed", "List surfaces: in the card grid"),
    ("list_bottom", "List surfaces: above the pagination"),
    ("story_sidebar", "Story detail: the sticky rail"),
    ("reader_inarticle", "Chapter reader: inside the prose"),
    (
        "reader_end",
        "Chapter reader: before the chapter navigation",
    ),
    ("reader_sticky", "Chapter reader: the mobile sticky band"),
];

/// One ad slot.
#[derive(Debug, Clone, sqlx::FromRow)]
pub struct PlacementRow {
    pub id: i64,
    pub name: String,
    pub description: Option<String>,
    pub location: String,
    /// The network that fills this slot, or `None` for no network ad. An unknown value fails closed.
    pub provider: Option<String>,
    /// The provider's zone for a wide viewport.
    pub zone_id: Option<String>,
    /// The provider's zone for a narrow viewport; `None` reuses [`Self::zone_id`].
    pub zone_id_mobile: Option<String>,
    /// The provider's zone for the middle box (the 728 step of a 900 → 728 → 300 band, ADR-135).
    pub zone_id_mid: Option<String>,
    pub is_active: bool,
}

impl PlacementRow {
    /// The `SELECT` list (`ad_placements` unaliased).
    pub const COLUMNS: &'static str = "id, name, description, location, provider, zone_id, zone_id_mobile, zone_id_mid, is_active";
}

/// One campaign with its counters.
#[derive(Debug, Clone, sqlx::FromRow)]
pub struct CampaignRow {
    pub id: i64,
    pub title: String,
    pub placement_id: i64,
    pub target_url: String,
    pub text_html: String,
    pub impression_limit: i64,
    pub click_limit: i64,
    pub impressions_count: i64,
    pub clicks_count: i64,
    pub starts_at: Option<chrono::NaiveDateTime>,
    pub ends_at: Option<chrono::NaiveDateTime>,
    pub is_active: bool,
    pub created_at: chrono::NaiveDateTime,
    pub updated_at: chrono::NaiveDateTime,
}

impl CampaignRow {
    /// The `SELECT` list (`ad_campaigns` unaliased).
    pub const COLUMNS: &'static str = "id, title, placement_id, target_url, text_html, \
        impression_limit, click_limit, impressions_count, clicks_count, starts_at, ends_at, \
        is_active, created_at, updated_at";
}

/// Create the default slots that are missing (idempotent).
pub async fn ensure_default_placements(pool: &MySqlPool) -> sqlx::Result<()> {
    for (name, description) in DEFAULT_PLACEMENTS {
        let now = chrono::Utc::now().naive_utc();
        sqlx::query(
            "INSERT IGNORE INTO ad_placements (name, description, location, is_active, \
             created_at, updated_at) VALUES (?, ?, ?, 1, ?, ?)",
        )
        .bind(name)
        .bind(description)
        .bind(name)
        .bind(now)
        .bind(now)
        .execute(pool)
        .await?;
    }
    Ok(())
}

/// Every slot, optionally only the active ones.
pub async fn placements(pool: &MySqlPool, active_only: bool) -> sqlx::Result<Vec<PlacementRow>> {
    let mut sql = format!("SELECT {} FROM ad_placements", PlacementRow::COLUMNS);
    if active_only {
        sql.push_str(" WHERE is_active = 1");
    }
    sql.push_str(" ORDER BY id ASC");
    sqlx::query_as::<_, PlacementRow>(sqlx::AssertSqlSafe(sql))
        .fetch_all(pool)
        .await
}

/// One slot by id.
pub async fn placement(pool: &MySqlPool, id: i64) -> sqlx::Result<Option<PlacementRow>> {
    sqlx::query_as::<_, PlacementRow>(sqlx::AssertSqlSafe(format!(
        "SELECT {} FROM ad_placements WHERE id = ?",
        PlacementRow::COLUMNS
    )))
    .bind(id)
    .fetch_optional(pool)
    .await
}

/// One slot by its location or its name (delivery asks for `header`, both columns hold it).
pub async fn placement_by_location_or_name(
    pool: &MySqlPool,
    value: &str,
) -> sqlx::Result<Option<PlacementRow>> {
    sqlx::query_as::<_, PlacementRow>(sqlx::AssertSqlSafe(format!(
        "SELECT {} FROM ad_placements WHERE location = ? OR name = ? LIMIT 1",
        PlacementRow::COLUMNS
    )))
    .bind(value)
    .bind(value)
    .fetch_optional(pool)
    .await
}

/// Insert a slot.
pub async fn create_placement(
    pool: &MySqlPool,
    name: &str,
    description: Option<&str>,
    location: &str,
    is_active: bool,
) -> sqlx::Result<PlacementRow> {
    let now = chrono::Utc::now().naive_utc();
    let result = sqlx::query(
        "INSERT INTO ad_placements (name, description, location, is_active, created_at, \
         updated_at) VALUES (?, ?, ?, ?, ?, ?)",
    )
    .bind(name)
    .bind(description)
    .bind(location)
    .bind(is_active)
    .bind(now)
    .bind(now)
    .execute(pool)
    .await?;
    placement(pool, result.last_insert_id() as i64)
        .await?
        .ok_or(sqlx::Error::RowNotFound)
}

/// The columns one placement edit may touch.
///
/// Every field is `Option<Option<T>>`: the outer `Option` is "the request mentioned this column",
/// the inner one is "and set it to NULL". Collapsing the two would make clearing a zone
/// indistinguishable from leaving it alone — and a zone must be clearable, because that is how an
/// operator switches a slot's network off without deactivating the slot.
#[derive(Debug, Default, Clone)]
pub struct PlacementEdit<'a> {
    pub description: Option<Option<&'a str>>,
    pub location: Option<&'a str>,
    pub provider: Option<Option<&'a str>>,
    pub zone_id: Option<Option<&'a str>>,
    pub zone_id_mobile: Option<Option<&'a str>>,
    pub zone_id_mid: Option<Option<&'a str>>,
    pub is_active: Option<bool>,
}

/// Update the columns a placement edit may touch.
pub async fn update_placement(
    pool: &MySqlPool,
    id: i64,
    edit: &PlacementEdit<'_>,
) -> sqlx::Result<Option<PlacementRow>> {
    let mut builder: sqlx::QueryBuilder<sqlx::MySql> =
        sqlx::QueryBuilder::new("UPDATE ad_placements SET ");
    {
        let mut separated = builder.separated(", ");
        if let Some(description) = edit.description {
            separated.push("description = ");
            separated.push_bind_unseparated(description.map(str::to_owned));
        }
        if let Some(location) = edit.location {
            separated.push("location = ");
            separated.push_bind_unseparated(location.to_owned());
        }
        if let Some(provider) = edit.provider {
            separated.push("provider = ");
            separated.push_bind_unseparated(provider.map(str::to_owned));
        }
        if let Some(zone_id) = edit.zone_id {
            separated.push("zone_id = ");
            separated.push_bind_unseparated(zone_id.map(str::to_owned));
        }
        if let Some(zone_id_mobile) = edit.zone_id_mobile {
            separated.push("zone_id_mobile = ");
            separated.push_bind_unseparated(zone_id_mobile.map(str::to_owned));
        }
        if let Some(zone_id_mid) = edit.zone_id_mid {
            separated.push("zone_id_mid = ");
            separated.push_bind_unseparated(zone_id_mid.map(str::to_owned));
        }
        if let Some(is_active) = edit.is_active {
            separated.push("is_active = ");
            separated.push_bind_unseparated(is_active);
        }
        separated.push_unseparated(", updated_at = ");
        separated.push_bind_unseparated(chrono::Utc::now().naive_utc());
    }
    builder.push(" WHERE id = ");
    builder.push_bind(id);
    builder.build().execute(pool).await?;
    placement(pool, id).await
}

/// One page of campaigns.
/// The campaign filters, shared by the page query and its `COUNT(*)` (ADR-116).
#[derive(Debug, Default, Clone)]
pub struct CampaignFilters {
    pub placement_id: Option<i64>,
}

/// Append the shared `WHERE` clause for a campaign query.
fn push_campaign_filters(builder: &mut QueryBuilder<MySql>, filters: &CampaignFilters) {
    if let Some(placement_id) = filters.placement_id {
        builder.push(" WHERE placement_id = ");
        builder.push_bind(placement_id);
    }
}

/// One page of campaigns, newest first.
pub async fn campaigns(
    pool: &MySqlPool,
    filters: &CampaignFilters,
    skip: u64,
    limit: u64,
) -> sqlx::Result<Vec<CampaignRow>> {
    let mut builder: QueryBuilder<MySql> =
        QueryBuilder::new(format!("SELECT {} FROM ad_campaigns", CampaignRow::COLUMNS));
    push_campaign_filters(&mut builder, filters);
    builder.push(" ORDER BY id DESC LIMIT ");
    builder.push_bind(limit as i64);
    builder.push(" OFFSET ");
    builder.push_bind(skip as i64);
    builder
        .build_query_as::<CampaignRow>()
        .fetch_all(pool)
        .await
}

/// How many campaigns the same filters match — the admin list's "of N" (ADR-116).
pub async fn campaigns_total(pool: &MySqlPool, filters: &CampaignFilters) -> sqlx::Result<i64> {
    let mut builder: QueryBuilder<MySql> = QueryBuilder::new("SELECT COUNT(*) FROM ad_campaigns");
    push_campaign_filters(&mut builder, filters);
    builder.build_query_scalar::<i64>().fetch_one(pool).await
}

/// One campaign by id.
pub async fn campaign(pool: &MySqlPool, id: i64) -> sqlx::Result<Option<CampaignRow>> {
    let sql = format!(
        "SELECT {} FROM ad_campaigns WHERE id = ?",
        CampaignRow::COLUMNS
    );
    sqlx::query_as::<_, CampaignRow>(sqlx::AssertSqlSafe(sql))
        .bind(id)
        .fetch_optional(pool)
        .await
}

/// Campaigns of one slot that are active and inside their flight window.
pub async fn eligible_campaigns(
    pool: &MySqlPool,
    placement_id: i64,
    now: chrono::NaiveDateTime,
) -> sqlx::Result<Vec<CampaignRow>> {
    let sql = format!(
        "SELECT {} FROM ad_campaigns WHERE placement_id = ? AND is_active = 1 \
         AND (starts_at IS NULL OR starts_at <= ?) AND (ends_at IS NULL OR ends_at >= ?) \
         ORDER BY id ASC",
        CampaignRow::COLUMNS
    );
    sqlx::query_as::<_, CampaignRow>(sqlx::AssertSqlSafe(sql))
        .bind(placement_id)
        .bind(now)
        .bind(now)
        .fetch_all(pool)
        .await
}

/// Insert a campaign.
#[allow(clippy::too_many_arguments)]
pub async fn create_campaign(
    pool: &MySqlPool,
    title: &str,
    placement_id: i64,
    target_url: &str,
    text_html: &str,
    impression_limit: i64,
    click_limit: i64,
    starts_at: Option<chrono::NaiveDateTime>,
    ends_at: Option<chrono::NaiveDateTime>,
    is_active: bool,
) -> sqlx::Result<CampaignRow> {
    let now = chrono::Utc::now().naive_utc();
    let result = sqlx::query(
        "INSERT INTO ad_campaigns (title, placement_id, target_url, text_html, \
         impression_limit, click_limit, impressions_count, clicks_count, starts_at, ends_at, \
         is_active, created_at, updated_at) \
         VALUES (?, ?, ?, ?, ?, ?, 0, 0, ?, ?, ?, ?, ?)",
    )
    .bind(title)
    .bind(placement_id)
    .bind(target_url)
    .bind(text_html)
    .bind(impression_limit)
    .bind(click_limit)
    .bind(starts_at)
    .bind(ends_at)
    .bind(is_active)
    .bind(now)
    .bind(now)
    .execute(pool)
    .await?;
    campaign(pool, result.last_insert_id() as i64)
        .await?
        .ok_or(sqlx::Error::RowNotFound)
}

/// The columns a campaign edit may touch.
#[derive(Debug, Default)]
pub struct CampaignChanges<'a> {
    pub title: Option<&'a str>,
    pub placement_id: Option<i64>,
    pub target_url: Option<&'a str>,
    pub text_html: Option<&'a str>,
    pub impression_limit: Option<i64>,
    pub click_limit: Option<i64>,
    pub starts_at: Option<Option<chrono::NaiveDateTime>>,
    pub ends_at: Option<Option<chrono::NaiveDateTime>>,
    pub is_active: Option<bool>,
}

/// Apply a campaign change set.
pub async fn update_campaign(
    pool: &MySqlPool,
    id: i64,
    changes: &CampaignChanges<'_>,
) -> sqlx::Result<Option<CampaignRow>> {
    let mut builder: sqlx::QueryBuilder<sqlx::MySql> =
        sqlx::QueryBuilder::new("UPDATE ad_campaigns SET ");
    {
        let mut separated = builder.separated(", ");
        if let Some(value) = changes.title {
            separated.push("title = ");
            separated.push_bind_unseparated(value.to_owned());
        }
        if let Some(value) = changes.placement_id {
            separated.push("placement_id = ");
            separated.push_bind_unseparated(value);
        }
        if let Some(value) = changes.target_url {
            separated.push("target_url = ");
            separated.push_bind_unseparated(value.to_owned());
        }
        if let Some(value) = changes.text_html {
            separated.push("text_html = ");
            separated.push_bind_unseparated(value.to_owned());
        }
        if let Some(value) = changes.impression_limit {
            separated.push("impression_limit = ");
            separated.push_bind_unseparated(value);
        }
        if let Some(value) = changes.click_limit {
            separated.push("click_limit = ");
            separated.push_bind_unseparated(value);
        }
        if let Some(value) = changes.starts_at {
            separated.push("starts_at = ");
            separated.push_bind_unseparated(value);
        }
        if let Some(value) = changes.ends_at {
            separated.push("ends_at = ");
            separated.push_bind_unseparated(value);
        }
        if let Some(value) = changes.is_active {
            separated.push("is_active = ");
            separated.push_bind_unseparated(value);
        }
        separated.push_unseparated(", updated_at = ");
        separated.push_bind_unseparated(chrono::Utc::now().naive_utc());
    }
    builder.push(" WHERE id = ");
    builder.push_bind(id);
    builder.build().execute(pool).await?;
    campaign(pool, id).await
}

/// Add buffered counters to a campaign row.
pub async fn add_counters(
    pool: &MySqlPool,
    id: i64,
    impressions: i64,
    clicks: i64,
) -> sqlx::Result<()> {
    sqlx::query(
        "UPDATE ad_campaigns SET impressions_count = impressions_count + ?, \
         clicks_count = clicks_count + ?, updated_at = ? WHERE id = ?",
    )
    .bind(impressions)
    .bind(clicks)
    .bind(chrono::Utc::now().naive_utc())
    .bind(id)
    .execute(pool)
    .await
    .map(|_| ())
}
