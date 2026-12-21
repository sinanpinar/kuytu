//! Public taxonomy reads: categories and tags.
//!
//! The list endpoints only ever expose active rows; the detail endpoint answers whatever exists,
//! because a story page may still link a record that was retired after publication (ADR-041).

use kuytu_core::error::ApiError;
use sqlx::MySqlPool;

use crate::dto::taxonomy::{CategoryDto, TagDto};
use crate::repo::taxonomy as taxonomy_repo;
use crate::service::pagination::Pagination;

/// Active categories, ordered by id.
pub async fn list_categories(
    pool: &MySqlPool,
    page: Pagination,
) -> Result<Vec<CategoryDto>, ApiError> {
    let rows = taxonomy_repo::active_categories(pool, page.skip, page.limit)
        .await
        .map_err(ApiError::internal)?;
    Ok(rows.iter().map(CategoryDto::from_row).collect())
}

/// One category or `404 NOT_FOUND` with the entity named.
pub async fn category_by_id(pool: &MySqlPool, id: i64) -> Result<CategoryDto, ApiError> {
    let row = taxonomy_repo::category_by_id(pool, id)
        .await
        .map_err(ApiError::internal)?
        .ok_or_else(|| ApiError::not_found("Category"))?;
    Ok(CategoryDto::from_row(&row))
}

/// Active tags, ordered by id.
pub async fn list_tags(pool: &MySqlPool, page: Pagination) -> Result<Vec<TagDto>, ApiError> {
    let rows = taxonomy_repo::active_tags(pool, page.skip, page.limit)
        .await
        .map_err(ApiError::internal)?;
    Ok(rows.iter().map(TagDto::from_row).collect())
}

/// One tag or `404 NOT_FOUND`.
pub async fn tag_by_id(pool: &MySqlPool, id: i64) -> Result<TagDto, ApiError> {
    let row = taxonomy_repo::tag_by_id(pool, id)
        .await
        .map_err(ApiError::internal)?
        .ok_or_else(|| ApiError::not_found("Tag"))?;
    Ok(TagDto::from_row(&row))
}

/// The admin taxonomy surface: writes, the full lists, and the bulk detach (ADR-037/ADR-040).
use crate::dto::taxonomy::{
    CategoryAdminDto, CategoryCreateRequest, CategoryUpdateRequest, TagAdminDto, TagCreateRequest,
    TagUpdateRequest, TaxonomyDetachDto,
};
use crate::repo::taxonomy::{CategoryChanges, TagChanges};
use crate::service::validation::sanitize_line;

/// A slug is lowercase ASCII, digits and single hyphens: it is a URL segment.
fn validate_slug(slug: &str, max: usize) -> Result<String, ApiError> {
    let trimmed = slug.trim();
    let valid = !trimmed.is_empty()
        && trimmed.len() <= max
        && trimmed
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-');
    if !valid {
        return Err(
            ApiError::validation("String should match pattern '^[a-z0-9-]+$'").with_field("slug"),
        );
    }
    Ok(trimmed.to_owned())
}

fn clean_name(name: &str, max: usize) -> Result<String, ApiError> {
    let cleaned =
        sanitize_line(name).map_err(|message| ApiError::validation(message).with_field("name"))?;
    if cleaned.is_empty() {
        return Err(
            ApiError::validation("String should have at least 1 character").with_field("name"),
        );
    }
    if cleaned.chars().count() > max {
        return Err(
            ApiError::validation(format!("String should have at most {max} characters"))
                .with_field("name"),
        );
    }
    Ok(cleaned)
}

/// Create a category (admin only).
pub async fn create_category(
    pool: &MySqlPool,
    body: &CategoryCreateRequest,
) -> Result<CategoryDto, ApiError> {
    let name = clean_name(&body.name, 100)?;
    let slug = validate_slug(&body.slug, 120)?;
    if taxonomy_repo::category_by_slug(pool, &slug)
        .await
        .map_err(ApiError::internal)?
        .is_some()
    {
        return Err(
            ApiError::validation(format!("Category with slug '{slug}' already exists"))
                .with_field("slug"),
        );
    }
    let description = match body.description.as_deref() {
        Some(value) if !value.trim().is_empty() => Some(
            crate::service::validation::sanitize_multiline(value)
                .map_err(|message| ApiError::validation(message).with_field("description"))?,
        ),
        _ => None,
    };
    let row =
        taxonomy_repo::create_category(pool, &name, &slug, description.as_deref(), body.parent_id)
            .await
            .map_err(ApiError::internal)?;
    Ok(CategoryDto::from_row(&row))
}

/// Update a category; deactivating one a published story carries is a 409 (ADR-037).
pub async fn update_category(
    pool: &MySqlPool,
    category_id: i64,
    body: &CategoryUpdateRequest,
) -> Result<CategoryDto, ApiError> {
    let existing = taxonomy_repo::category_by_id(pool, category_id)
        .await
        .map_err(ApiError::internal)?
        .ok_or_else(|| ApiError::not_found("Category"))?;

    let name = match body.name.as_deref() {
        Some(value) => Some(clean_name(value, 100)?),
        None => None,
    };
    let slug = match body.slug.as_deref() {
        Some(value) => Some(validate_slug(value, 120)?),
        None => None,
    };
    if let Some(slug) = slug.as_deref() {
        if slug != existing.slug
            && taxonomy_repo::category_by_slug(pool, slug)
                .await
                .map_err(ApiError::internal)?
                .is_some()
        {
            return Err(
                ApiError::validation(format!("Slug '{slug}' already in use")).with_field("slug"),
            );
        }
    }
    if body.is_active == Some(false) && existing.is_active {
        let in_use = taxonomy_repo::published_usage_category(pool, category_id)
            .await
            .map_err(ApiError::internal)?;
        if in_use > 0 {
            return Err(ApiError::new(
                http::StatusCode::CONFLICT,
                "CATEGORY_IN_USE",
                format!("{in_use} published stories still use this category"),
            ));
        }
    }

    let row = taxonomy_repo::update_category(
        pool,
        category_id,
        &CategoryChanges {
            name,
            slug,
            description: body.description.as_deref().map(|value| {
                let trimmed = value.trim();
                if trimmed.is_empty() {
                    None
                } else {
                    Some(trimmed.to_owned())
                }
            }),
            parent_id: body.parent_id.map(Some),
            is_active: body.is_active,
        },
    )
    .await
    .map_err(ApiError::internal)?
    .ok_or_else(|| ApiError::not_found("Category"))?;
    Ok(CategoryDto::from_row(&row))
}

/// Create a tag (admin only).
pub async fn create_tag(pool: &MySqlPool, body: &TagCreateRequest) -> Result<TagDto, ApiError> {
    let name = clean_name(&body.name, 50)?;
    let slug = validate_slug(&body.slug, 60)?;
    if taxonomy_repo::tag_by_slug(pool, &slug)
        .await
        .map_err(ApiError::internal)?
        .is_some()
    {
        return Err(
            ApiError::validation(format!("Tag with slug '{slug}' already exists"))
                .with_field("slug"),
        );
    }
    let row = taxonomy_repo::create_tag(pool, &name, &slug)
        .await
        .map_err(ApiError::internal)?;
    Ok(TagDto::from_row(&row))
}

/// Update a tag; deactivating one a published story carries is a 409.
pub async fn update_tag(
    pool: &MySqlPool,
    tag_id: i64,
    body: &TagUpdateRequest,
) -> Result<TagDto, ApiError> {
    let existing = taxonomy_repo::tag_by_id(pool, tag_id)
        .await
        .map_err(ApiError::internal)?
        .ok_or_else(|| ApiError::not_found("Tag"))?;
    let name = match body.name.as_deref() {
        Some(value) => Some(clean_name(value, 50)?),
        None => None,
    };
    let slug = match body.slug.as_deref() {
        Some(value) => Some(validate_slug(value, 60)?),
        None => None,
    };
    if let Some(slug) = slug.as_deref() {
        if slug != existing.slug
            && taxonomy_repo::tag_by_slug(pool, slug)
                .await
                .map_err(ApiError::internal)?
                .is_some()
        {
            return Err(
                ApiError::validation(format!("Slug '{slug}' already in use")).with_field("slug"),
            );
        }
    }
    if body.is_active == Some(false) && existing.is_active {
        let in_use = taxonomy_repo::published_usage_tag(pool, tag_id)
            .await
            .map_err(ApiError::internal)?;
        if in_use > 0 {
            return Err(ApiError::new(
                http::StatusCode::CONFLICT,
                "TAG_IN_USE",
                format!("{in_use} published stories still use this tag"),
            ));
        }
    }
    let row = taxonomy_repo::update_tag(
        pool,
        tag_id,
        &TagChanges {
            name,
            slug,
            is_active: body.is_active,
        },
    )
    .await
    .map_err(ApiError::internal)?
    .ok_or_else(|| ApiError::not_found("Tag"))?;
    Ok(TagDto::from_row(&row))
}

/// The admin category list: every row (inactive included) with its usage count and the total.
pub async fn admin_categories(
    pool: &MySqlPool,
    page: Pagination,
    sort: &str,
    order: &str,
) -> Result<(Vec<CategoryAdminDto>, i64), ApiError> {
    let clause = taxonomy_repo::category_order(sort, order == "desc").ok_or_else(|| {
        ApiError::validation(format!("Unknown sort column: {sort}")).with_field("sort")
    })?;
    let rows = taxonomy_repo::admin_categories(pool, page.skip, page.limit, clause)
        .await
        .map_err(ApiError::internal)?;
    let total = taxonomy_repo::count_categories(pool)
        .await
        .map_err(ApiError::internal)?;
    Ok((rows.iter().map(CategoryAdminDto::from_row).collect(), total))
}

/// The admin tag list.
pub async fn admin_tags(
    pool: &MySqlPool,
    page: Pagination,
    sort: &str,
    order: &str,
) -> Result<(Vec<TagAdminDto>, i64), ApiError> {
    let clause = taxonomy_repo::tag_order(sort, order == "desc").ok_or_else(|| {
        ApiError::validation(format!("Unknown sort column: {sort}")).with_field("sort")
    })?;
    let rows = taxonomy_repo::admin_tags(pool, page.skip, page.limit, clause)
        .await
        .map_err(ApiError::internal)?;
    let total = taxonomy_repo::count_tags(pool)
        .await
        .map_err(ApiError::internal)?;
    Ok((rows.iter().map(TagAdminDto::from_row).collect(), total))
}

/// Remove a category from every live story carrying it (idempotent).
pub async fn detach_category(
    pool: &MySqlPool,
    category_id: i64,
    actor_id: i64,
) -> Result<TaxonomyDetachDto, ApiError> {
    let category = taxonomy_repo::category_by_id(pool, category_id)
        .await
        .map_err(ApiError::internal)?
        .ok_or_else(|| ApiError::not_found("Category"))?;
    let outcome = taxonomy_repo::detach_category(pool, category_id)
        .await
        .map_err(ApiError::internal)?;
    if outcome.detached_stories > 0 {
        crate::repo::audit::create(
            pool,
            actor_id,
            "taxonomy_detach",
            "category",
            category_id,
            &serde_json::json!({
                "slug": category.slug,
                "detached_stories": outcome.detached_stories,
                "published_stories": outcome.published_stories,
            }),
        )
        .await
        .map_err(ApiError::internal)?;
    }
    Ok(TaxonomyDetachDto {
        detached_stories: outcome.detached_stories,
        published_stories: outcome.published_stories,
        inactive_stories: outcome.inactive_stories,
    })
}

/// Remove a tag from every live story carrying it (idempotent).
pub async fn detach_tag(
    pool: &MySqlPool,
    tag_id: i64,
    actor_id: i64,
) -> Result<TaxonomyDetachDto, ApiError> {
    let tag = taxonomy_repo::tag_by_id(pool, tag_id)
        .await
        .map_err(ApiError::internal)?
        .ok_or_else(|| ApiError::not_found("Tag"))?;
    let outcome = taxonomy_repo::detach_tag(pool, tag_id)
        .await
        .map_err(ApiError::internal)?;
    if outcome.detached_stories > 0 {
        crate::repo::audit::create(
            pool,
            actor_id,
            "taxonomy_detach",
            "tag",
            tag_id,
            &serde_json::json!({
                "slug": tag.slug,
                "detached_stories": outcome.detached_stories,
                "published_stories": outcome.published_stories,
            }),
        )
        .await
        .map_err(ApiError::internal)?;
    }
    Ok(TaxonomyDetachDto {
        detached_stories: outcome.detached_stories,
        published_stories: outcome.published_stories,
        inactive_stories: outcome.inactive_stories,
    })
}

#[cfg(test)]
mod tests {
    use super::validate_slug;

    #[test]
    fn slugs_are_lowercase_url_segments() {
        assert!(validate_slug("wife-sharing-2", 120).is_ok());
        assert!(validate_slug("Wife Sh", 120).is_err());
        assert!(validate_slug("", 120).is_err());
        assert!(validate_slug(&"a".repeat(121), 120).is_err());
    }
}
