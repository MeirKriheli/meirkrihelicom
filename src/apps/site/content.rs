use std::collections::HashMap;

use lahak::core::extractors::TemplateMeta;
use sqlx::PgPool;
use time::{Date, OffsetDateTime};

use super::markdown::{render_markdown, render_summary, sanitize_content};

pub const LANGUAGES: [&str; 2] = ["he", "en"];

/// Maximum number of recent posts included in RSS feeds.
pub const FEED_ITEM_LIMIT: i64 = 20;

/// Fallback social sharing image for pages without a featured image.
pub const DEFAULT_OG_IMAGE: &str = "/img/splash/blog.jpg";

/// Map a site language to an Open Graph locale.
pub fn og_locale(language: &str) -> &'static str {
    match language {
        "he" => "he_IL",
        "en" => "en_US",
        _ => "en_US",
    }
}

/// Resolve a site-relative path to an absolute URL.
pub fn absolute_url(base_url: &str, path: &str) -> String {
    if path.starts_with("http://") || path.starts_with("https://") {
        return path.to_owned();
    }
    let base = base_url.trim_end_matches('/');
    if path.is_empty() {
        base.to_owned()
    } else if path.starts_with('/') {
        format!("{base}{path}")
    } else {
        format!("{base}/{path}")
    }
}

const HEBREW_MONTHS: [&str; 12] = [
    "ינואר",
    "פברואר",
    "מרץ",
    "אפריל",
    "מאי",
    "יוני",
    "יולי",
    "אוגוסט",
    "ספטמבר",
    "אוקטובר",
    "נובמבר",
    "דצמבר",
];

const ENGLISH_MONTHS: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];

/// Prefix for language-neutral URLs (Hebrew default is unprefixed).
pub fn language_prefix(language: &str) -> &'static str {
    if language == "en" {
        "/en"
    } else {
        ""
    }
}

/// Prefix a logical (unprefixed, Hebrew) content path for a language.
pub fn localized_path(language: &str, logical_path: &str) -> String {
    if language == "en" {
        if logical_path == "/" {
            "/en".to_owned()
        } else {
            format!("/en{logical_path}")
        }
    } else {
        logical_path.to_owned()
    }
}

/// Build the unprefixed post URL path.
pub fn post_logical_path(date: Date, slug: &str) -> String {
    format!("/{:04}/{:02}/{}/", date.year(), date.month() as u8, slug)
}

/// Localized display date, matching the old Hugo output style.
pub fn format_date(date: Date, language: &str) -> String {
    let month = date.month() as usize - 1;
    if language == "he" {
        format!("{} {}, {}", HEBREW_MONTHS[month], date.day(), date.year())
    } else {
        format!("{} {}, {}", ENGLISH_MONTHS[month], date.day(), date.year())
    }
}

/// ISO date string for `<time datetime>`.
pub fn iso_date(date: Date) -> String {
    format!(
        "{:04}-{:02}-{:02}",
        date.year(),
        date.month() as u8,
        date.day()
    )
}

/// RFC 3339/ISO timestamp for metadata.
pub fn iso_timestamp(timestamp: OffsetDateTime) -> String {
    timestamp
        .format(&time::format_description::well_known::Rfc3339)
        .unwrap_or_default()
}

/// Convert a simple slug (used for tags and admin validation).
pub fn slugify(value: &str) -> String {
    let mut slug = String::new();
    let mut last_dash = true;
    for ch in value.trim().chars().flat_map(char::to_lowercase) {
        if ch.is_alphanumeric() {
            slug.push(ch);
            last_dash = false;
        } else if !last_dash {
            slug.push('-');
            last_dash = true;
        }
    }
    slug.trim_matches('-').to_owned()
}

/// Localized UI labels shared by templates.
#[derive(Clone, Debug, Default)]
pub struct Labels {
    pub read_more: String,
    pub translations: String,
    pub image_credits: String,
    pub comments_noscript: String,
    pub pagination: String,
    pub previous_page: String,
    pub next_page: String,
    pub theme_toggle: String,
    pub theme_switch_light: String,
    pub theme_switch_dark: String,
    pub skip_to_content: String,
    pub main_navigation: String,
    pub table_of_contents: String,
    pub share_on_twitter: String,
    pub share_on_linkedin: String,
    pub comments: String,
    pub posts: String,
    pub opens_new_tab: String,
    pub site_controls: String,
    pub copy_code: String,
    pub copied: String,
    pub copy_failed: String,
    pub talk_view: String,
}

/// Navigation entry.
#[derive(Clone, Debug)]
pub struct NavItem {
    pub label: String,
    pub url: String,
    pub active: bool,
}

/// Language switcher link.
#[derive(Clone, Debug)]
pub struct LanguageLink {
    pub code: String,
    pub name: String,
    pub url: String,
}

/// Global site chrome (navigation, language links, footer).
#[derive(Clone, Debug)]
pub struct Chrome {
    pub site_name: String,
    pub home_url: String,
    pub posts_url: String,
    pub nav: Vec<NavItem>,
    pub languages: Vec<LanguageLink>,
    pub credits_url: String,
    pub current_year: i32,
    pub labels: Labels,
}

/// hreflang alternate link.
#[derive(Clone, Debug)]
pub struct AlternateLink {
    pub hreflang: String,
    pub url: String,
}

/// Per-page metadata used by the base template.
#[derive(Clone, Debug)]
pub struct PageHead {
    pub title: String,
    pub document_title: String,
    pub description: String,
    pub canonical_url: String,
    pub og_type: String,
    pub og_locale: String,
    pub og_locale_alternates: Vec<String>,
    pub og_image: String,
    pub og_image_alt: String,
    pub published_time: Option<String>,
    pub modified_time: Option<String>,
    pub alternates: Vec<AlternateLink>,
    pub rss_url: String,
    pub keywords: String,
    pub hero_image: Option<String>,
    pub hero_webp_srcset: Option<String>,
    pub hero_jpeg_srcset: Option<String>,
    pub hero_title: Option<String>,
    pub hero_description: Option<String>,
    pub json_ld: Option<String>,
    pub noindex: bool,
}

impl PageHead {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        meta: &TemplateMeta,
        base_url: &str,
        page_title: &str,
        description: String,
        logical_path: &str,
        og_type: &str,
        alternates: Vec<AlternateLink>,
        rss_logical_path: &str,
        keywords: String,
        hero_image: Option<String>,
        hero_title: Option<String>,
        hero_description: Option<String>,
    ) -> Self {
        let base = base_url.trim_end_matches('/');
        let canonical_url = format!("{}{}", base, localized_path(&meta.language, logical_path));
        let rss_url = localized_path(&meta.language, rss_logical_path);
        let locale = og_locale(&meta.language).to_owned();
        let locale_alternates = alternates
            .iter()
            .filter(|link| link.hreflang != "x-default" && link.hreflang != meta.language)
            .map(|link| og_locale(&link.hreflang).to_owned())
            .collect();
        let social_image = absolute_url(base, hero_image.as_deref().unwrap_or(DEFAULT_OG_IMAGE));
        let (hero_webp_srcset, hero_jpeg_srcset) = splash_variant_srcsets(hero_image.as_deref());
        Self {
            title: format!("{} | {}", page_title, meta.site_name),
            document_title: document_title(page_title, &meta.site_name),
            description,
            canonical_url,
            og_type: og_type.to_owned(),
            og_locale: locale,
            og_locale_alternates: locale_alternates,
            og_image: social_image,
            og_image_alt: page_title.to_owned(),
            published_time: None,
            modified_time: None,
            alternates,
            rss_url,
            keywords,
            hero_image,
            hero_webp_srcset,
            hero_jpeg_srcset,
            hero_title,
            hero_description,
            json_ld: None,
            noindex: false,
        }
    }
}

/// Build the HTML document title with each part directionally isolated.
///
/// Browser tabs/tooltips apply the Unicode bidi algorithm to the raw title;
/// isolating the page title and site name keeps mixed RTL/LTR titles in the
/// intended visual order.
fn document_title(page_title: &str, site_name: &str) -> String {
    format!("\u{2068}{page_title}\u{2069} | \u{2068}{site_name}\u{2069}")
}

const HERO_VARIANT_WIDTHS: [u32; 3] = [640, 960, 1440];

/// Build responsive WebP and JPEG srcsets for splash hero images.
///
/// Returns `(None, None)` for images without generated variants so templates
/// can fall back to a plain `<img>`.
fn splash_variant_srcsets(hero_image: Option<&str>) -> (Option<String>, Option<String>) {
    let Some(image) = hero_image else {
        return (None, None);
    };
    let Some(stem) = image
        .strip_prefix("/img/splash/")
        .and_then(|path| path.strip_suffix(".jpg"))
    else {
        return (None, None);
    };
    if stem.is_empty() || stem.contains('/') {
        return (None, None);
    }
    let srcset = |extension: &str| {
        HERO_VARIANT_WIDTHS
            .iter()
            .map(|width| format!("/img/splash/{stem}-{width}.{extension} {width}w"))
            .collect::<Vec<_>>()
            .join(", ")
    };
    (Some(srcset("webp")), Some(srcset("jpg")))
}

/// Build alternates for every available language path.
pub fn build_alternates(
    base_url: &str,
    paths: &HashMap<&'static str, String>,
) -> Vec<AlternateLink> {
    let base = base_url.trim_end_matches('/');
    let mut links = Vec::new();
    for language in LANGUAGES {
        if let Some(logical) = paths.get(language) {
            links.push(AlternateLink {
                hreflang: language.to_owned(),
                url: format!("{}{}", base, localized_path(language, logical)),
            });
        }
    }
    let default_path = paths.get("he").or_else(|| paths.get("en"));
    if let Some(logical) = default_path {
        let default_language = if paths.contains_key("he") { "he" } else { "en" };
        links.push(AlternateLink {
            hreflang: "x-default".to_owned(),
            url: format!("{}{}", base, localized_path(default_language, logical)),
        });
    }
    links
}

/// Build the site chrome for the current language.
pub async fn build_chrome(
    pool: &PgPool,
    meta: &TemplateMeta,
    active_slug: Option<&str>,
    language_paths: &HashMap<&'static str, String>,
) -> Result<Chrome, String> {
    let rows: Vec<(String, String)> = sqlx::query_as(
        "SELECT p.slug, pt.title
         FROM pages p
         JOIN page_translations pt ON pt.page_id = p.id AND pt.language = $1
         WHERE p.show_in_menu
         ORDER BY p.menu_order ASC NULLS LAST, p.id ASC",
    )
    .bind(&meta.language)
    .fetch_all(pool)
    .await
    .map_err(|error| format!("database error loading navigation: {error}"))?;

    let nav = rows
        .into_iter()
        .map(|(slug, title)| {
            let logical = match slug.as_str() {
                "posts" => "/posts/".to_owned(),
                "tags" => "/tags/".to_owned(),
                other => format!("/{other}/"),
            };
            NavItem {
                label: title,
                url: localized_path(&meta.language, &logical),
                active: active_slug.is_some_and(|active| active == slug),
            }
        })
        .collect();

    let mut languages = Vec::new();
    for language in LANGUAGES {
        if language == meta.language {
            continue;
        }
        if let Some(logical) = language_paths.get(language) {
            languages.push(LanguageLink {
                code: language.to_owned(),
                name: meta.fluent(&format!("language-{language}")),
                url: localized_path(language, logical),
            });
        }
    }

    Ok(Chrome {
        site_name: meta.site_name.clone(),
        home_url: localized_path(&meta.language, "/"),
        posts_url: localized_path(&meta.language, "/posts/"),
        nav,
        languages,
        credits_url: localized_path(&meta.language, "/credits/"),
        current_year: OffsetDateTime::now_utc().year(),
        labels: Labels {
            read_more: meta.fluent("read-more"),
            translations: meta.fluent("translations"),
            image_credits: meta.fluent("image-credits"),
            comments_noscript: meta.fluent("comments-noscript"),
            pagination: meta.fluent("pagination"),
            previous_page: meta.fluent("previous-page"),
            next_page: meta.fluent("next-page"),
            theme_toggle: meta.fluent("theme-toggle"),
            theme_switch_light: meta.fluent("theme-switch-to-light"),
            theme_switch_dark: meta.fluent("theme-switch-to-dark"),
            skip_to_content: meta.fluent("skip-to-content"),
            main_navigation: meta.fluent("main-navigation"),
            table_of_contents: meta.fluent("table-of-contents"),
            share_on_twitter: meta.fluent("share-on-twitter"),
            share_on_linkedin: meta.fluent("share-on-linkedin"),
            comments: meta.fluent("comments"),
            posts: meta.fluent("posts"),
            opens_new_tab: meta.fluent("opens-new-tab"),
            site_controls: meta.fluent("site-controls"),
            copy_code: meta.fluent("copy-code"),
            copied: meta.fluent("copied"),
            copy_failed: meta.fluent("copy-failed"),
            talk_view: meta.fluent("talk-view"),
        },
    })
}

/// A summary card for a post.
#[derive(Clone, Debug)]
pub struct PostCardView {
    pub url: String,
    pub title: String,
    pub summary_html: String,
    pub date_display: String,
    pub iso_date: String,
}

/// A tag link/pill.
#[derive(Clone, Debug)]
pub struct TagLinkView {
    pub name: String,
    pub url: String,
}

/// A tag with counts for the tag cloud.
#[derive(Clone, Debug)]
pub struct TagCloudView {
    pub name: String,
    pub url: String,
    pub count: i64,
    pub size_bucket: u8,
}

/// Stored talk metadata for one language.
#[derive(Clone, Debug, sqlx::FromRow)]
pub struct TalkRecord {
    pub slug: String,
    pub title: String,
    pub description: String,
    pub talk_url: String,
    pub thumbnail_url: String,
}

/// Load talks ordered for display in the given language.
pub async fn load_talks(pool: &PgPool, language: &str) -> Result<Vec<TalkRecord>, String> {
    sqlx::query_as(
        "SELECT t.slug, tt.title, tt.description, t.talk_url, t.thumbnail_url
         FROM talks t
         JOIN talk_translations tt ON tt.talk_id = t.id AND tt.language = $1
         ORDER BY t.position DESC, t.id DESC",
    )
    .bind(language)
    .fetch_all(pool)
    .await
    .map_err(|error| format!("database error loading talks: {error}"))
}

/// Stored page with one language translation.
#[derive(Clone, Debug, sqlx::FromRow)]
pub struct PageRecord {
    pub id: i64,
    pub slug: String,
    pub kind: String,
    pub body_format: String,
    pub featured_image: Option<String>,
    pub title: String,
    pub description: String,
    pub body_source: String,
    pub body_html: String,
}

/// Available translation languages for a page.
pub async fn page_languages(pool: &PgPool, page_id: i64) -> Result<Vec<String>, String> {
    let rows: Vec<(String,)> = sqlx::query_as(
        "SELECT language FROM page_translations WHERE page_id = $1 ORDER BY language",
    )
    .bind(page_id)
    .fetch_all(pool)
    .await
    .map_err(|error| format!("database error loading page languages: {error}"))?;
    Ok(rows.into_iter().map(|(language,)| language).collect())
}

/// Load one page translation.
pub async fn load_page(
    pool: &PgPool,
    slug: &str,
    language: &str,
) -> Result<Option<PageRecord>, String> {
    sqlx::query_as::<_, PageRecord>(
        "SELECT p.id, p.slug, p.kind, p.body_format, p.featured_image,
                pt.title, pt.description, pt.body_source, pt.body_html
         FROM pages p
         JOIN page_translations pt ON pt.page_id = p.id AND pt.language = $2
         WHERE p.slug = $1",
    )
    .bind(slug)
    .bind(language)
    .fetch_optional(pool)
    .await
    .map_err(|error| format!("database error loading page {slug}: {error}"))
}

/// Count translated posts.
pub async fn count_posts(pool: &PgPool, language: &str) -> Result<i64, String> {
    sqlx::query_scalar(
        "SELECT COUNT(*) FROM posts p
         JOIN post_translations pt ON pt.post_id = p.id AND pt.language = $1
         WHERE NOT p.is_draft",
    )
    .bind(language)
    .fetch_one(pool)
    .await
    .map_err(|error| format!("database error counting posts: {error}"))
}

/// Count published posts per language.
pub async fn count_posts_by_language(pool: &PgPool) -> Result<HashMap<String, i64>, String> {
    let rows: Vec<(String, i64)> = sqlx::query_as(
        "SELECT pt.language, COUNT(*)
         FROM posts p
         JOIN post_translations pt ON pt.post_id = p.id
         WHERE NOT p.is_draft
         GROUP BY pt.language",
    )
    .fetch_all(pool)
    .await
    .map_err(|error| format!("database error counting posts by language: {error}"))?;
    Ok(rows.into_iter().collect())
}

/// Load post summary cards.
pub async fn load_post_cards(
    pool: &PgPool,
    language: &str,
    limit: i64,
    offset: i64,
) -> Result<Vec<PostCardView>, String> {
    let rows: Vec<(String, Date, String, String)> = sqlx::query_as(
        "SELECT p.slug, p.published_date, pt.title, pt.summary_html
         FROM posts p
         JOIN post_translations pt ON pt.post_id = p.id AND pt.language = $1
         WHERE NOT p.is_draft
         ORDER BY p.published_date DESC, p.id DESC
         LIMIT $2 OFFSET $3",
    )
    .bind(language)
    .bind(limit)
    .bind(offset)
    .fetch_all(pool)
    .await
    .map_err(|error| format!("database error loading posts: {error}"))?;

    Ok(rows
        .into_iter()
        .map(|(slug, date, title, summary_html)| PostCardView {
            url: localized_path(language, &post_logical_path(date, &slug)),
            title,
            summary_html,
            date_display: format_date(date, language),
            iso_date: iso_date(date),
        })
        .collect())
}

/// Tag details and matching posts.
#[derive(Clone, Debug)]
pub struct TagPageView {
    pub tag: TagLinkView,
    pub posts: Vec<PostCardView>,
}

/// Stored post with one language translation.
#[derive(Clone, Debug, sqlx::FromRow)]
pub struct PostRecord {
    pub id: i64,
    pub slug: String,
    pub published_date: Date,
    pub published_at: OffsetDateTime,
    pub updated_at: OffsetDateTime,
    pub title: String,
    pub summary_html: String,
    pub body_html: String,
    pub toc_html: Option<String>,
}

/// Load a post by its slug for a language.
pub async fn load_post_by_slug(
    pool: &PgPool,
    slug: &str,
    language: &str,
) -> Result<Option<PostRecord>, String> {
    sqlx::query_as(
        "SELECT p.id, p.slug, p.published_date, p.published_at, p.updated_at,
                pt.title, pt.summary_html, pt.body_html, pt.toc_html
         FROM posts p
         JOIN post_translations pt ON pt.post_id = p.id AND pt.language = $2
         WHERE p.slug = $1 AND NOT p.is_draft",
    )
    .bind(slug)
    .bind(language)
    .fetch_optional(pool)
    .await
    .map_err(|error| format!("database error loading post {slug}: {error}"))
}

/// Load tags linked to a post.
pub async fn load_post_tags(
    pool: &PgPool,
    post_id: i64,
    language: &str,
) -> Result<Vec<TagLinkView>, String> {
    let rows: Vec<(String, String)> = sqlx::query_as(
        "SELECT t.slug, t.name
         FROM tags t
         JOIN post_tags ptg ON ptg.tag_id = t.id
         WHERE ptg.post_id = $1
         ORDER BY lower(t.slug)",
    )
    .bind(post_id)
    .fetch_all(pool)
    .await
    .map_err(|error| format!("database error loading post tags: {error}"))?;
    Ok(rows
        .into_iter()
        .map(|(slug, name)| TagLinkView {
            name,
            url: localized_path(language, &format!("/tags/{slug}/")),
        })
        .collect())
}

/// Load available translations for a post.
pub async fn load_post_translations(
    pool: &PgPool,
    post_id: i64,
) -> Result<Vec<(String, String)>, String> {
    let rows: Vec<(String, String)> = sqlx::query_as(
        "SELECT language, title FROM post_translations WHERE post_id = $1 ORDER BY language",
    )
    .bind(post_id)
    .fetch_all(pool)
    .await
    .map_err(|error| format!("database error loading post translations: {error}"))?;
    Ok(rows)
}

/// Load tags and counts for the tag cloud in one language.
pub async fn load_tag_cloud(pool: &PgPool, language: &str) -> Result<Vec<TagCloudView>, String> {
    let rows: Vec<(String, String, i64)> = sqlx::query_as(
        "SELECT t.slug, t.name, COUNT(*)::bigint
         FROM tags t
         JOIN post_tags ptg ON ptg.tag_id = t.id
         JOIN posts p ON p.id = ptg.post_id AND NOT p.is_draft
         JOIN post_translations tr ON tr.post_id = ptg.post_id AND tr.language = $1
         GROUP BY t.id, t.slug, t.name
         ORDER BY lower(t.slug)",
    )
    .bind(language)
    .fetch_all(pool)
    .await
    .map_err(|error| format!("database error loading tags: {error}"))?;

    let min = rows
        .iter()
        .map(|(_, _, count)| *count)
        .min()
        .unwrap_or(1)
        .max(1);
    let max = rows.iter().map(|(_, _, count)| *count).max().unwrap_or(1);
    Ok(rows
        .into_iter()
        .map(|(slug, name, count)| {
            let bucket = if max <= min {
                1
            } else {
                let ratio = ((count as f64).ln() - (min as f64).ln())
                    / ((max as f64).ln() - (min as f64).ln());
                (1.0 + ratio.clamp(0.0, 1.0) * 4.0).round() as u8
            };
            TagCloudView {
                name,
                url: localized_path(language, &format!("/tags/{slug}/")),
                count,
                size_bucket: bucket.clamp(1, 5),
            }
        })
        .collect())
}

/// Load a tag page and its posts.
pub async fn load_tag_page(
    pool: &PgPool,
    slug: &str,
    language: &str,
) -> Result<Option<TagPageView>, String> {
    let tag: Option<(i64, String, String)> =
        sqlx::query_as("SELECT id, slug, name FROM tags WHERE slug = $1")
            .bind(slug)
            .fetch_optional(pool)
            .await
            .map_err(|error| format!("database error loading tag {slug}: {error}"))?;
    let Some((tag_id, tag_slug, name)) = tag else {
        return Ok(None);
    };

    let rows: Vec<(String, Date, String, String)> = sqlx::query_as(
        "SELECT p.slug, p.published_date, pt.title, pt.summary_html
         FROM posts p
         JOIN post_translations pt ON pt.post_id = p.id AND pt.language = $1
         JOIN post_tags ptg ON ptg.post_id = p.id
         WHERE ptg.tag_id = $2 AND NOT p.is_draft
         ORDER BY p.published_date DESC, p.id DESC",
    )
    .bind(language)
    .bind(tag_id)
    .fetch_all(pool)
    .await
    .map_err(|error| format!("database error loading tag posts: {error}"))?;

    let posts = rows
        .into_iter()
        .map(|(post_slug, date, title, summary_html)| PostCardView {
            url: localized_path(language, &post_logical_path(date, &post_slug)),
            title,
            summary_html,
            date_display: format_date(date, language),
            iso_date: iso_date(date),
        })
        .collect();

    Ok(Some(TagPageView {
        tag: TagLinkView {
            name,
            url: localized_path(language, &format!("/tags/{tag_slug}/")),
        },
        posts,
    }))
}

/// Languages with at least one published post carrying the tag `slug`.
pub async fn load_tag_languages(pool: &PgPool, slug: &str) -> Result<Vec<String>, String> {
    let rows: Vec<(String,)> = sqlx::query_as(
        "SELECT DISTINCT pt.language
         FROM tags t
         JOIN post_tags ptg ON ptg.tag_id = t.id
         JOIN posts p ON p.id = ptg.post_id AND NOT p.is_draft
         JOIN post_translations pt ON pt.post_id = p.id
         WHERE t.slug = $1
         ORDER BY pt.language",
    )
    .bind(slug)
    .fetch_all(pool)
    .await
    .map_err(|error| format!("database error loading tag languages {slug}: {error}"))?;
    Ok(rows.into_iter().map(|(language,)| language).collect())
}

/// Data needed to render a feed.
#[derive(Clone, Debug, sqlx::FromRow)]
pub struct FeedPost {
    pub slug: String,
    pub published_date: Date,
    pub published_at: OffsetDateTime,
    pub title: String,
    pub summary_html: String,
    pub tags: Vec<String>,
}

/// Load posts for a feed, optionally filtered by tag slug.
pub async fn load_feed_posts(
    pool: &PgPool,
    language: &str,
    tag_slug: Option<&str>,
) -> Result<Vec<FeedPost>, String> {
    match tag_slug {
        Some(tag_slug) => sqlx::query_as(
            "SELECT p.slug, p.published_date, p.published_at, pt.title, pt.summary_html,
                    COALESCE(
                        array_agg(t.name ORDER BY t.name) FILTER (WHERE t.id IS NOT NULL),
                        ARRAY[]::text[]
                    ) AS tags
             FROM posts p
             JOIN post_translations pt ON pt.post_id = p.id AND pt.language = $1
             LEFT JOIN post_tags ptg ON ptg.post_id = p.id
             LEFT JOIN tags t ON t.id = ptg.tag_id
             WHERE NOT p.is_draft
               AND EXISTS (
                   SELECT 1
                   FROM post_tags filter_ptg
                   JOIN tags filter_tag ON filter_tag.id = filter_ptg.tag_id
                   WHERE filter_ptg.post_id = p.id AND filter_tag.slug = $2
               )
             GROUP BY p.id, p.slug, p.published_date, p.published_at, pt.title, pt.summary_html
             ORDER BY p.published_date DESC, p.id DESC
             LIMIT $3",
        )
        .bind(language)
        .bind(tag_slug)
        .bind(FEED_ITEM_LIMIT)
        .fetch_all(pool)
        .await
        .map_err(|error| format!("database error loading feed posts: {error}")),
        None => sqlx::query_as(
            "SELECT p.slug, p.published_date, p.published_at, pt.title, pt.summary_html,
                    COALESCE(
                        array_agg(t.name ORDER BY t.name) FILTER (WHERE t.id IS NOT NULL),
                        ARRAY[]::text[]
                    ) AS tags
             FROM posts p
             JOIN post_translations pt ON pt.post_id = p.id AND pt.language = $1
             LEFT JOIN post_tags ptg ON ptg.post_id = p.id
             LEFT JOIN tags t ON t.id = ptg.tag_id
             WHERE NOT p.is_draft
             GROUP BY p.id, p.slug, p.published_date, p.published_at, pt.title, pt.summary_html
             ORDER BY p.published_date DESC, p.id DESC
             LIMIT $2",
        )
        .bind(language)
        .bind(FEED_ITEM_LIMIT)
        .fetch_all(pool)
        .await
        .map_err(|error| format!("database error loading feed posts: {error}")),
    }
}

/// Re-render all stored Markdown/HTML source columns into their HTML columns.
pub async fn render_all_content(pool: &PgPool) -> Result<(), String> {
    let mut tx = pool
        .begin()
        .await
        .map_err(|error| format!("database error: {error}"))?;

    let post_rows: Vec<(i64, String, String, String, bool)> = sqlx::query_as(
        "SELECT post_id, language, summary_source, body_source, toc_requested
         FROM post_translations",
    )
    .fetch_all(&mut *tx)
    .await
    .map_err(|error| format!("database error: {error}"))?;
    for (post_id, language, summary_source, body_source, toc_requested) in post_rows {
        let summary_html = render_summary(&summary_source);
        let rendered = render_markdown(&body_source);
        let toc_html = toc_requested.then_some(rendered.toc_html).flatten();
        sqlx::query(
            "UPDATE post_translations
             SET summary_html = $3, body_html = $4, toc_html = $5
             WHERE post_id = $1 AND language = $2",
        )
        .bind(post_id)
        .bind(&language)
        .bind(summary_html)
        .bind(rendered.html)
        .bind(toc_html)
        .execute(&mut *tx)
        .await
        .map_err(|error| format!("database error: {error}"))?;
    }

    let page_rows: Vec<(i64, String, String, String)> = sqlx::query_as(
        "SELECT pt.page_id, pt.language, p.body_format, pt.body_source
         FROM page_translations pt JOIN pages p ON p.id = pt.page_id",
    )
    .fetch_all(&mut *tx)
    .await
    .map_err(|error| format!("database error: {error}"))?;
    for (page_id, language, body_format, body_source) in page_rows {
        let body_html = if body_format == "html" {
            sanitize_content(&body_source)
        } else {
            render_markdown(&body_source).html
        };
        sqlx::query(
            "UPDATE page_translations SET body_html = $3
             WHERE page_id = $1 AND language = $2",
        )
        .bind(page_id)
        .bind(&language)
        .bind(body_html)
        .execute(&mut *tx)
        .await
        .map_err(|error| format!("database error: {error}"))?;
    }
    tx.commit()
        .await
        .map_err(|error| format!("database error: {error}"))?;
    Ok(())
}

/// Determine whether a post translation exists in a language.
pub async fn post_has_language(
    pool: &PgPool,
    post_id: i64,
    language: &str,
) -> Result<bool, String> {
    sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM post_translations WHERE post_id = $1 AND language = $2)",
    )
    .bind(post_id)
    .bind(language)
    .fetch_one(pool)
    .await
    .map_err(|error| format!("database error checking translation: {error}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_absolute_urls_and_locales() {
        assert_eq!(
            absolute_url("https://example.com/", "/img/x.png"),
            "https://example.com/img/x.png"
        );
        assert_eq!(
            absolute_url("https://example.com", "img/x.png"),
            "https://example.com/img/x.png"
        );
        assert_eq!(
            absolute_url("https://example.com", "https://cdn.example/x.png"),
            "https://cdn.example/x.png"
        );
        assert_eq!(og_locale("he"), "he_IL");
        assert_eq!(og_locale("en"), "en_US");
    }

    #[test]
    fn slugifies() {
        assert_eq!(slugify("Open Knesset!"), "open-knesset");
    }

    #[test]
    fn isolates_document_title_directions() {
        assert_eq!(
            document_title("האתר עבר ל-Lahak", "Meir Kriheli"),
            "\u{2068}האתר עבר ל-Lahak\u{2069} | \u{2068}Meir Kriheli\u{2069}"
        );
    }

    #[test]
    fn builds_hero_variant_srcsets_for_splash_images() {
        let (webp, jpeg) = splash_variant_srcsets(Some("/img/splash/welcome.jpg"));
        assert_eq!(
            webp.as_deref(),
            Some(
                "/img/splash/welcome-640.webp 640w, /img/splash/welcome-960.webp 960w, /img/splash/welcome-1440.webp 1440w"
            )
        );
        assert_eq!(
            jpeg.as_deref(),
            Some(
                "/img/splash/welcome-640.jpg 640w, /img/splash/welcome-960.jpg 960w, /img/splash/welcome-1440.jpg 1440w"
            )
        );
        assert_eq!(splash_variant_srcsets(None), (None, None));
        assert_eq!(
            splash_variant_srcsets(Some("/img/meir_rtl.png")),
            (None, None)
        );
        assert_eq!(
            splash_variant_srcsets(Some("/img/splash/../welcome.jpg")),
            (None, None)
        );
    }
}
