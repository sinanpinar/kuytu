//! The third-party ad network registry: which providers exist, and what a slot's frame URL is.
//!
//! **One implementation, on the server.** A slot's `src` is built here and handed to the browser, so
//! the frontend never parses a zone id, never assembles a URL and never needs a provider table — it
//! receives an absolute `https://` string and renders it. That is what makes switching networks a
//! panel edit rather than a code change on two sides of the wire (ADR-129).
//!
//! **Fails closed.** An unknown provider, a missing zone or a zone that does not match the provider's
//! own shape produces `None`, and a slot with `None` renders nothing. A typo must cost one empty slot,
//! never a page that frames something arbitrary.

/// The providers this build understands.
///
/// - `exoclick` — a zone id; the vendor's documented iFrame endpoint builds the URL.
/// - `url` — the operator pastes the complete `https://…` address an iframe tag points at, which is
///   what most networks issue, so adopting one needs no code at all.
///
/// A provider that needs something else (a signature, a handshake) is one arm here plus one arm in
/// [`iframe_src`]. Nothing else in the product changes.
pub const PROVIDERS: [&str; 2] = ["exoclick", "url"];

/// The pixel box of each placement, per viewport class.
///
/// Geometry lives with the contract rather than in the browser because a banner's size is a property
/// of the placement, not of the network: switching vendor must not move the box, and the client has
/// no business deciding how many pixels a slot is.
///
/// **Two boxes, not one.** A vendor issues a zone *per size*: ExoClick's `iframe.php` is asked for
/// `size=WxH` and answers that creative, so a 728×90 leaderboard cannot be shown on a phone and a
/// 300×250 zone cannot answer a request shaped for 900×250. The narrow box is therefore part of the
/// contract, not a client detail.
///
/// **One phone box: 300×250 (ADR-133).** Every placement asks a phone for 300×250, which is the size
/// the vendor's mobile banner publishes and the size the operator's existing phone zones carry. A
/// 300×100 box was the previous uniform choice; it is kept only as the fallback a caller may reach
/// for when no 300×250 phone zone exists, never as the shape this server asks for.
///
/// `reader_sticky` is the one mobile-only placement: its box is 300×50 the vendor's mobile banner
/// publishes, and the reader renders it only behind `NEXT_PUBLIC_AD_STICKY`.
///
/// The legacy names (`header`, `sidebar`, `between_chapters`, `footer`) stay in the table because a
/// row may still carry them from an earlier deploy and the admin list prints a box per row.
/// One row of [`PLACEMENT_GEOMETRY`]: the placement name, the boxes it can occupy, and the viewport
/// below which its widest box must not be used.
///
/// A placement carries **up to three** boxes since 2026-12-07. The brief asked for a band that is
/// 900 px wide when the column allows it, 728 px when it does not and 300 px on a phone — three
/// fixed sizes, because the vendor serves the size it is asked for and a scaled creative is a broken
/// one (ADR-133/135). `mid` is that middle step; a placement without one behaves exactly as before.
///
/// `wide_min_viewport` is `Some` only where the wide and narrow boxes share a width
/// (`story_sidebar` is 300 px in both), so container width alone cannot choose between them — there
/// the viewport decides, which is the one thing `ResizeObserver` cannot see (ADR-135).
pub struct PlacementBoxes {
    pub location: &'static str,
    pub wide: (u32, u32),
    pub mid: Option<(u32, u32)>,
    pub narrow: (u32, u32),
    pub wide_min_viewport: Option<u32>,
}

pub const PLACEMENT_GEOMETRY: [PlacementBoxes; 12] = [
    // ── Legacy placements, kept so an existing row still resolves ───────────────────────────────
    PlacementBoxes {
        location: "header",
        wide: (728, 90),
        mid: None,
        narrow: (300, 250),
        wide_min_viewport: None,
    },
    PlacementBoxes {
        location: "sidebar",
        wide: (300, 250),
        mid: None,
        narrow: (300, 250),
        wide_min_viewport: None,
    },
    PlacementBoxes {
        location: "between_chapters",
        wide: (300, 250),
        mid: None,
        narrow: (300, 250),
        wide_min_viewport: None,
    },
    // The vendor documents a footer banner as *one* 900×250. It renders again (home and story-detail
    // bottoms) and steps down 900 → 728 → 300 by measurement (ADR-135), so its middle box is the
    // 728×90 leaderboard the account already owns.
    PlacementBoxes {
        location: "footer",
        wide: (900, 250),
        mid: Some((728, 90)),
        narrow: (300, 250),
        wide_min_viewport: None,
    },
    // ── Page placements (ADR-133) ───────────────────────────────────────────────────────────────
    // Home: one band under the hero, one in-feed unit after the third card.
    PlacementBoxes {
        location: "home_hero",
        wide: (728, 90),
        mid: None,
        narrow: (300, 250),
        wide_min_viewport: None,
    },
    PlacementBoxes {
        location: "home_infeed",
        wide: (300, 250),
        mid: None,
        narrow: (300, 250),
        wide_min_viewport: None,
    },
    // List surfaces: an in-feed unit after the sixth card and one band above the pager.
    PlacementBoxes {
        location: "list_infeed",
        wide: (300, 250),
        mid: None,
        narrow: (300, 250),
        wide_min_viewport: None,
    },
    PlacementBoxes {
        location: "list_bottom",
        wide: (728, 90),
        mid: None,
        narrow: (300, 250),
        wide_min_viewport: None,
    },
    // Story detail: the sticky rail. 300×500 is the vendor's nearest published box to a 300×600
    // skyscraper — Banner publishes 160×600, 300×250, **300×500**, 728×90, 900×250 and rejects
    // 300×600 outright (measured 2026-12-03), and 300 is the width the 328 px rail can serve without
    // squeezing. Both boxes are 300 px wide, so the split is the **viewport** (`lg` = 1024 px): a
    // phone column is also wider than 300 px, and picking by container width alone showed a 300×500
    // skyscraper there (ADR-135).
    PlacementBoxes {
        location: "story_sidebar",
        wide: (300, 500),
        mid: None,
        narrow: (300, 250),
        wide_min_viewport: Some(1024),
    },
    // Chapter reader: inside the prose and between the article and the prev/next navigation.
    PlacementBoxes {
        location: "reader_inarticle",
        wide: (300, 250),
        mid: None,
        narrow: (300, 250),
        wide_min_viewport: None,
    },
    PlacementBoxes {
        location: "reader_end",
        wide: (728, 90),
        mid: None,
        narrow: (300, 250),
        wide_min_viewport: None,
    },
    // The mobile band. 320×50 is not a published size on any ad type (measured 2026-12-03: Sticky
    // Banner publishes 160×600/300×250/728×90/900×250, Mobile Banner 300×100/300×250/300×50), so the
    // creative is the 300×50 mobile banner and the "sticky" part is our own fixed wrapper.
    PlacementBoxes {
        location: "reader_sticky",
        wide: (300, 50),
        mid: None,
        narrow: (300, 50),
        wide_min_viewport: None,
    },
];

/// The boxes one placement can occupy: `wide` from `lg` up, an optional `mid` step, `narrow` below.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Geometry {
    pub wide: (u32, u32),
    pub mid: Option<(u32, u32)>,
    pub narrow: (u32, u32),
    pub wide_min_viewport: Option<u32>,
}

/// The geometry of one placement, or `None` for a name this build does not know.
#[must_use]
pub fn geometry(location: &str) -> Option<Geometry> {
    PLACEMENT_GEOMETRY
        .iter()
        .find(|row| row.location == location)
        .map(|row| Geometry {
            wide: row.wide,
            mid: row.mid,
            narrow: row.narrow,
            wide_min_viewport: row.wide_min_viewport,
        })
}

/// Only absolute `https://` addresses may become a frame `src`.
fn https_url(value: &str) -> Option<String> {
    let trimmed = value.trim();
    trimmed
        .strip_prefix("https://")
        .filter(|rest| rest.contains('.') && !rest.starts_with('/'))
        .map(|_| trimmed.to_owned())
}

/// Build the framed document's URL for one provider and zone, or `None` when the pair is unusable.
#[must_use]
pub fn iframe_src(provider: &str, param: &str, width: u32, height: u32) -> Option<String> {
    match provider {
        "exoclick" => {
            // The vendor issues digits, and never more than ten of them.
            let digits = param.trim();
            if digits.is_empty() || digits.len() > 10 || !digits.bytes().all(|b| b.is_ascii_digit())
            {
                return None;
            }
            Some(format!(
                "https://a.magsrv.com/iframe.php?idzone={digits}&size={width}x{height}"
            ))
        }
        "url" => https_url(param),
        _ => None,
    }
}

/// Validate a zone value at **write** time, so a rejected save names the field on the operator's
/// form instead of producing a slot that silently renders nothing.
pub fn validate_zone(value: &str, provider: &str) -> Result<String, String> {
    let cleaned = value.trim();
    if cleaned.is_empty() {
        return Ok(String::new());
    }
    // `url` accepts any HTTPS address, so its real validation is the one `iframe_src` performs.
    if provider == "url" {
        return https_url(cleaned).map_or_else(
            || Err("Expected an absolute https:// iframe address".to_owned()),
            Ok,
        );
    }
    if cleaned.len() > 64 {
        return Err("Zone id is longer than 64 characters".to_owned());
    }
    if provider == "exoclick"
        && (cleaned.len() > 10 || !cleaned.bytes().all(|b| b.is_ascii_digit()))
    {
        return Err("ExoClick zone ids are numeric".to_owned());
    }
    Ok(cleaned.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn geometry_is_known_per_placement_in_both_viewports() {
        assert_eq!(geometry("sidebar").expect("sidebar").wide, (300, 250));
        assert_eq!(
            geometry("between_chapters").expect("between_chapters").wide,
            (300, 250)
        );
        assert_eq!(geometry("header").expect("header").wide, (728, 90));
        // The vendor's "Large Footer": one 900×250 that steps down to the 728×90 leaderboard and then
        // the 300×250 phone banner (ADR-135).
        let footer = geometry("footer").expect("footer");
        assert_eq!(footer.wide, (900, 250));
        assert_eq!(footer.mid, Some((728, 90)));
        assert_eq!(footer.narrow, (300, 250));
        // Page placements (ADR-133).
        assert_eq!(geometry("home_hero").expect("home_hero").wide, (728, 90));
        assert_eq!(
            geometry("list_bottom").expect("list_bottom").wide,
            (728, 90)
        );
        assert_eq!(geometry("reader_end").expect("reader_end").wide, (728, 90));
        assert_eq!(
            geometry("reader_inarticle").expect("reader_inarticle").wide,
            (300, 250)
        );
        assert_eq!(
            geometry("reader_sticky").expect("reader_sticky").narrow,
            (300, 50)
        );
        // The rail asks for the vendor's 300×500 skyscraper, but only from `lg` up: both boxes are
        // 300 px wide, so the split is the viewport, not the container (ADR-135).
        let rail = geometry("story_sidebar").expect("story_sidebar");
        assert_eq!(rail.wide, (300, 500));
        assert_eq!(rail.narrow, (300, 250));
        assert_eq!(rail.wide_min_viewport, Some(1024));
        assert_eq!(geometry("nope"), None);
    }

    /// Every placement must declare a phone box, and it is either the uniform 300×250 banner or the
    /// 300×50 mobile sticky. The panel prints it, so an omission would tell an operator to create a
    /// zone the server can never ask for.
    #[test]
    fn every_placement_declares_one_narrow_box() {
        for row in PLACEMENT_GEOMETRY {
            let known = geometry(row.location).expect(row.location);
            assert_eq!(known.narrow, row.narrow, "{}", row.location);
            assert!(
                row.narrow == (300, 250) || row.narrow == (300, 50),
                "{} asks a phone for {:?}, which no mobile zone publishes",
                row.location,
                row.narrow
            );
            // A middle box, when present, always sits between the wide and narrow boxes in width, so
            // the client's descending "widest that fits" search is well-founded.
            if let Some(mid) = row.mid {
                assert!(
                    mid.0 <= row.wide.0 && mid.0 >= row.narrow.0,
                    "{} mid box {:?} is not between {:?} and {:?}",
                    row.location,
                    mid,
                    row.wide,
                    row.narrow
                );
            }
        }
    }

    #[test]
    fn exoclick_builds_the_documented_url() {
        assert_eq!(
            iframe_src("exoclick", "6116966", 300, 250).as_deref(),
            Some("https://a.magsrv.com/iframe.php?idzone=6116966&size=300x250")
        );
        assert_eq!(
            iframe_src("exoclick", "6116966", 728, 90).as_deref(),
            Some("https://a.magsrv.com/iframe.php?idzone=6116966&size=728x90")
        );
    }

    #[test]
    fn a_bad_zone_fails_closed() {
        for bad in ["", "   ", "abc", "1;x", "1 2", "12345678901", "'1'"] {
            assert!(iframe_src("exoclick", bad, 300, 250).is_none(), "{bad}");
        }
    }

    #[test]
    fn url_accepts_https_only() {
        assert_eq!(
            iframe_src("url", "https://ads.example.com/f?id=9&w=300", 300, 250).as_deref(),
            Some("https://ads.example.com/f?id=9&w=300")
        );
        assert!(iframe_src("url", "http://ads.example.com/f", 300, 250).is_none());
        assert!(iframe_src("url", "javascript:alert(1)", 300, 250).is_none());
        assert!(iframe_src("url", "https:///nohost", 300, 250).is_none());
    }

    #[test]
    fn an_unknown_provider_fails_closed() {
        assert!(iframe_src("juicyads", "123", 300, 250).is_none());
    }

    #[test]
    fn write_time_validation_names_the_problem() {
        assert_eq!(
            validate_zone(" 6116966 ", "exoclick").as_deref(),
            Ok("6116966")
        );
        assert!(validate_zone("abc", "exoclick").is_err());
        assert!(validate_zone("http://x.com", "url").is_err());
        assert_eq!(
            validate_zone("https://x.com/a", "url").as_deref(),
            Ok("https://x.com/a")
        );
        assert_eq!(validate_zone("", "url").as_deref(), Ok(""));
    }
}
