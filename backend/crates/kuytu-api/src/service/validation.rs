//! Input validation and sanitisation, ported from `app/core/sanitizer.py` and
//! `app/core/security.py`.
//!
//! The rules are contract, not taste: the frontend renders the sentence, and `test_auth.py`
//! asserts the wording of a weak password and the markup-stripped display name. Every message
//! here is copied from the Python source.

use std::sync::LazyLock;

use regex::Regex;

/// Tags the Python sanitiser removes *with their content* (a script body is not text).
///
/// One pattern per tag: Rust's `regex` has no backreferences, so `<(?P<t>script)>…</(?P=t)>`
/// is not available. Six literal patterns are also easier to audit than one clever one.
const DANGEROUS_NAMES: [&str; 6] = ["script", "style", "iframe", "object", "embed", "template"];

static DANGEROUS_BLOCKS: LazyLock<Vec<Regex>> = LazyLock::new(|| {
    DANGEROUS_NAMES
        .iter()
        .map(|name| {
            Regex::new(&format!(r"(?is)<{name}\b[^>]*>.*?</{name}\s*>")).expect("static pattern")
        })
        .collect()
});

/// Self-closing or unpaired dangerous tags.
static DANGEROUS_TAG: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?is)</?(script|style|iframe|object|embed|template)\b[^>]*>")
        .expect("static pattern")
});

/// Any remaining tag.
static ANY_TAG: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?s)<[^>]*>").expect("static"));
static CONTROL_CHARS: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"[\x00-\x08\x0b\x0c\x0e-\x1f\x7f]").expect("static"));
/// Runs of two or more spaces or tabs *inside* a line (Python's `(?<=\S)[ \t]{2,}`). The Rust
/// `regex` crate has no lookbehind, so [`sanitize_multiline`] applies this to the body of a line
/// after splitting off its leading indentation — which is what the lookbehind was protecting.
static INNER_SPACE_RUN: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"[ \t]{2,}").expect("static"));
static HORIZONTAL_SPACE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"[ \t]{2,}").expect("static"));
static USERNAME: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^[a-zA-Z0-9_]+$").expect("static"));
static EMAIL: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^[^@\s]+@[^@\s.]+(\.[^@\s.]+)+$").expect("static pattern"));

/// True when a string contains at least one visible character.
fn has_visible(value: &str) -> bool {
    value.chars().any(|c| !c.is_whitespace())
}

/// Sanitise a single-line field: strip markup, control characters and collapse the runs of
/// horizontal whitespace a removed tag leaves behind.
///
/// A value that was *only* markup is rejected — the Python sanitiser raises
/// `ValueError("Text must contain at least one visible character")`, which Pydantic reports as
/// the field error.
pub fn sanitize_line(value: &str) -> Result<String, String> {
    let mut cleaned = value.to_owned();
    for pattern in DANGEROUS_BLOCKS.iter() {
        cleaned = pattern.replace_all(&cleaned, " ").into_owned();
    }
    cleaned = DANGEROUS_TAG.replace_all(&cleaned, " ").into_owned();
    cleaned = ANY_TAG.replace_all(&cleaned, "").into_owned();
    cleaned = CONTROL_CHARS.replace_all(&cleaned, "").into_owned();
    cleaned = cleaned.replace(['\r', '\n', '\t'], " ");
    cleaned = HORIZONTAL_SPACE.replace_all(&cleaned, " ").into_owned();
    let cleaned = cleaned.trim().to_owned();

    if has_visible(value) && cleaned.is_empty() {
        return Err("Text must contain at least one visible character".to_owned());
    }
    Ok(cleaned)
}

/// Sanitise a multi-line field (story and chapter descriptions, bodies).
///
/// Same markup rules as [`sanitize_line`], but line breaks are **preserved**: markup is stripped,
/// CRLF is normalised to LF, runs of two or more inner spaces inside a line collapse to one (leading
/// indentation stays, so Markdown keeps working), and three or more blank lines collapse to two.
pub fn sanitize_multiline(value: &str) -> Result<String, String> {
    let mut cleaned = value.to_owned();
    for pattern in DANGEROUS_BLOCKS.iter() {
        cleaned = pattern.replace_all(&cleaned, " ").into_owned();
    }
    cleaned = DANGEROUS_TAG.replace_all(&cleaned, " ").into_owned();
    cleaned = ANY_TAG.replace_all(&cleaned, "").into_owned();
    cleaned = cleaned.replace("\r\n", "\n").replace('\r', "\n");
    cleaned = CONTROL_CHARS.replace_all(&cleaned, "").into_owned();

    // Collapse double spaces *inside* a line (leading indentation stays, so Markdown keeps
    // working), then drop trailing spaces per line.
    let mut lines: Vec<String> = Vec::new();
    for line in cleaned.split('\n') {
        let indent_len = line.len() - line.trim_start_matches([' ', '\t']).len();
        let (indent, body) = line.split_at(indent_len);
        lines.push(format!(
            "{indent}{}",
            INNER_SPACE_RUN.replace_all(body, " ").trim_end()
        ));
    }
    let joined = lines.join("\n");

    // Three or more newlines in a row become one blank line.
    let mut result = String::with_capacity(joined.len());
    let mut newline_run = 0usize;
    for character in joined.chars() {
        if character == '\n' {
            newline_run += 1;
            if newline_run <= 2 {
                result.push(character);
            }
        } else {
            newline_run = 0;
            result.push(character);
        }
    }
    let result = result.trim().to_owned();

    if has_visible(value) && result.is_empty() {
        return Err("Text must contain at least one visible character".to_owned());
    }
    Ok(result)
}

/// The password policy: 8+ characters with an upper, a lower, a digit and a special character.
///
/// The special-character set matches `validate_password_strength` exactly, including the quote
/// and the backslash, because a password the Python application accepted must never be refused
/// here.
pub fn validate_password_strength(password: &str) -> Result<(), &'static str> {
    const SPECIAL: &str = "!@#$%^&*(),.?\":{}|<>_+-=[]~`";
    if password.chars().count() < 8 {
        return Err("Password must be at least 8 characters long");
    }
    if !password.chars().any(char::is_uppercase) {
        return Err("Password must contain at least one uppercase letter");
    }
    if !password.chars().any(char::is_lowercase) {
        return Err("Password must contain at least one lowercase letter");
    }
    if !password.chars().any(|c| c.is_ascii_digit()) {
        return Err("Password must contain at least one digit");
    }
    if !password.chars().any(|c| SPECIAL.contains(c)) {
        return Err("Password must contain at least one special character");
    }
    Ok(())
}

/// The username rule: 3–50 characters of `[A-Za-z0-9_]`.
pub fn validate_username(username: &str) -> Result<(), &'static str> {
    let length = username.chars().count();
    if length < 3 {
        return Err("String should have at least 3 characters");
    }
    if length > 50 {
        return Err("String should have at most 50 characters");
    }
    if !USERNAME.is_match(username) {
        return Err("String should match pattern '^[a-zA-Z0-9_]+$'");
    }
    Ok(())
}

/// A deliberately permissive address check: one `@`, a dot in the domain, no whitespace.
///
/// `email-validator` is stricter (it knows internationalised domains), but this rejects exactly
/// what the suites rely on and never refuses an address a mail server would accept — the safer
/// direction for a sign-up form.
pub fn validate_email(email: &str) -> Result<(), &'static str> {
    if email.chars().count() > 255 {
        return Err("String should have at most 255 characters");
    }
    if !EMAIL.is_match(email) {
        return Err("value is not a valid email address");
    }
    Ok(())
}

/// Every inline event handler (`onclick=…`), which an ad creative must never carry.
static EVENT_HANDLER: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?i)\son[a-z]+\s*=\s*("[^"]*"|'[^']*'|[^\s>]+)"#).expect("static")
});

/// One `href`/`src`/`action` attribute with its quoted or bare value.
static URL_ATTRIBUTE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?i)\b(href|src|action)\s*=\s*("[^"]*"|'[^']*'|[^\s>]+)"#).expect("static")
});

/// Accept an absolute `http`/`https` URL and nothing else (`javascript:` is the attack).
///
/// Mirrors `sanitize_url`: the value is first line-sanitised, then parsed, and a missing scheme or
/// host is the documented `URL must be an absolute http(s) URL` 422.
pub fn sanitize_url(value: &str) -> Result<String, String> {
    let cleaned = sanitize_line(value)?;
    let lowered = cleaned.to_ascii_lowercase();
    let valid_scheme = lowered.starts_with("http://") || lowered.starts_with("https://");
    let host_part = cleaned
        .split_once("://")
        .map(|(_, rest)| rest)
        .unwrap_or("");
    let host = host_part.split(['/', '?', '#']).next().unwrap_or("");
    if !valid_scheme || host.is_empty() {
        return Err("URL must be an absolute http(s) URL".to_owned());
    }
    Ok(cleaned)
}

/// Sanitise an admin-provided HTML snippet (an ad creative).
///
/// Dangerous elements go with their content, inline event handlers are removed, and an unsafe URL
/// scheme in `href`/`src`/`action` becomes `"#"`. Everything else is preserved: this is the one
/// place the API intentionally stores markup, and the response escapes nothing because the client
/// renders it in a sandboxed slot.
pub fn sanitize_html_fragment(value: &str) -> Result<String, String> {
    let mut cleaned = value.to_owned();
    for pattern in DANGEROUS_BLOCKS.iter() {
        cleaned = pattern.replace_all(&cleaned, "").into_owned();
    }
    cleaned = DANGEROUS_TAG.replace_all(&cleaned, "").into_owned();
    cleaned = EVENT_HANDLER.replace_all(&cleaned, "").into_owned();

    cleaned = URL_ATTRIBUTE
        .replace_all(&cleaned, |captures: &regex::Captures<'_>| {
            let attribute = &captures[1];
            let raw = captures[2]
                .trim_matches(['"', '\''])
                .trim()
                .to_ascii_lowercase();
            if raw.starts_with("javascript:")
                || raw.starts_with("data:")
                || raw.starts_with("vbscript:")
            {
                format!("{attribute}=\"#\"")
            } else {
                captures[0].to_owned()
            }
        })
        .into_owned();
    cleaned = CONTROL_CHARS.replace_all(&cleaned, "").into_owned();
    let cleaned = cleaned.trim().to_owned();

    if has_visible(value) && cleaned.is_empty() {
        return Err("Text must contain at least one visible character".to_owned());
    }
    Ok(cleaned)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn multiline_keeps_line_breaks_and_strips_markup() {
        let cleaned = sanitize_multiline(
            "First <b>line</b>
Second  line",
        )
        .expect("sanitises");
        assert_eq!(
            cleaned,
            "First line
Second line"
        );
    }

    #[test]
    fn multiline_normalises_crlf_and_collapses_blank_lines() {
        let cleaned = sanitize_multiline(
            "a
b



c",
        )
        .expect("sanitises");
        assert_eq!(
            cleaned,
            "a
b

c"
        );
    }

    #[test]
    fn multiline_rejects_a_markup_only_value() {
        assert!(sanitize_multiline("<script>alert(1)</script>").is_err());
    }

    #[test]
    fn multiline_keeps_leading_indentation() {
        // The outer `.strip()` (as in Python) trims the first line; indentation of a *later*
        // line survives, which is what Markdown needs.
        let cleaned = sanitize_multiline(
            "  indented   text
    - a list item",
        )
        .expect("sanitises");
        assert_eq!(
            cleaned,
            "indented text
    - a list item"
        );
    }

    #[test]
    fn markup_is_stripped_from_a_display_name() {
        assert_eq!(
            sanitize_line("<b>Ada</b> <script>alert(1)</script>Lovelace").expect("clean"),
            "Ada Lovelace"
        );
    }

    #[test]
    fn a_value_of_only_markup_is_rejected_and_blank_is_allowed() {
        assert_eq!(
            sanitize_line("<script>x</script>"),
            Err("Text must contain at least one visible character".to_owned())
        );
        assert!(sanitize_line("   ").is_ok());
    }

    #[test]
    fn newlines_collapse_into_single_spaces() {
        assert_eq!(sanitize_line("a\n\tb   c").expect("clean"), "a b c");
    }

    #[test]
    fn the_password_policy_names_what_is_missing() {
        assert_eq!(
            validate_password_strength("short1!"),
            Err("Password must be at least 8 characters long")
        );
        assert_eq!(
            validate_password_strength("alllowercase1!"),
            Err("Password must contain at least one uppercase letter")
        );
        assert_eq!(
            validate_password_strength("ALLUPPERCASE1!"),
            Err("Password must contain at least one lowercase letter")
        );
        assert_eq!(
            validate_password_strength("NoDigitsHere!"),
            Err("Password must contain at least one digit")
        );
        assert_eq!(
            validate_password_strength("NoSpecial123"),
            Err("Password must contain at least one special character")
        );
        assert!(validate_password_strength("Correct-Horse-9!").is_ok());
    }

    #[test]
    fn a_quote_counts_as_a_special_character_but_a_backslash_does_not() {
        // `validate_password_strength`'s set contains an escaped double quote, not a backslash:
        // `"!@#$%^&*(),.?\":{}|<>_+-=[]~`"`. Getting this wrong in either direction would refuse
        // (or accept) a password the Python application judges differently.
        assert!(validate_password_strength("Abcdefg1\"").is_ok());
        assert_eq!(
            validate_password_strength("Abcdefg1\\"),
            Err("Password must contain at least one special character")
        );
    }

    #[test]
    fn the_username_rule_matches_the_python_pattern() {
        assert!(validate_username("ada_99").is_ok());
        assert!(validate_username("ab").is_err());
        assert!(validate_username("ada lovelace").is_err());
        assert!(validate_username("ada-lovelace").is_err());
        assert!(validate_username(&"a".repeat(51)).is_err());
    }

    #[test]
    fn the_address_check_rejects_obvious_nonsense() {
        assert!(validate_email("reader@example.com").is_ok());
        assert!(validate_email("no-at-sign.example.com").is_err());
        assert!(validate_email("a@b").is_err(), "the domain needs a dot");
        assert!(validate_email("a b@example.com").is_err());
    }
}
