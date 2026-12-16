use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use regex::Regex;
use sqlx::PgPool;
use time::macros::format_description;
use time::{Date, OffsetDateTime, PrimitiveDateTime};

use super::markdown::{html_to_text, render_markdown, render_summary, sanitize_content};

/// Summary of an import run.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct ImportStats {
    /// Number of posts inserted or updated.
    pub posts: usize,
    /// Number of post translations inserted or updated.
    pub post_translations: usize,
    /// Number of canonical tags inserted or updated.
    pub tags: usize,
    /// Number of pages inserted or updated.
    pub pages: usize,
    /// Number of page translations inserted or updated.
    pub page_translations: usize,
    /// Number of talks inserted or updated.
    pub talks: usize,
    /// Number of talk translations inserted or updated.
    pub talk_translations: usize,
}

#[derive(Debug)]
struct SourceDoc {
    front: serde_yaml_ng::Value,
    body: String,
}

impl SourceDoc {
    fn from_file(path: &Path) -> Result<Self, String> {
        let text = fs::read_to_string(path)
            .map_err(|error| format!("could not read {}: {error}", path.display()))?;
        let text = text.replace("\r\n", "\n");
        let Some(after_open) = text.strip_prefix("---\n") else {
            return Err(format!("{}: missing YAML front matter", path.display()));
        };
        let Some((front, body)) = after_open.split_once("\n---\n") else {
            return Err(format!("{}: unterminated YAML front matter", path.display()));
        };
        let front: serde_yaml_ng::Value = serde_yaml_ng::from_str(front)
            .map_err(|error| format!("{}: invalid front matter: {error}", path.display()))?;
        Ok(Self {
            front,
            body: body.trim_start_matches('\n').trim_end().to_owned(),
        })
    }

    fn str(&self, key: &str) -> Option<String> {
        self.front
            .get(key)
            .and_then(|value| match value {
                serde_yaml_ng::Value::String(value) => Some(value.trim().to_owned()),
                serde_yaml_ng::Value::Number(value) => Some(value.to_string()),
                serde_yaml_ng::Value::Bool(value) => Some(value.to_string()),
                _ => None,
            })
            .filter(|value| !value.is_empty())
    }

    fn bool(&self, key: &str) -> bool {
        match self.front.get(key) {
            Some(serde_yaml_ng::Value::Bool(value)) => *value,
            Some(serde_yaml_ng::Value::Number(value)) => value.as_i64().is_some_and(|v| v != 0),
            Some(serde_yaml_ng::Value::String(value)) => {
                matches!(value.to_ascii_lowercase().as_str(), "true" | "1" | "yes")
            }
            _ => false,
        }
    }

    fn tags(&self) -> Vec<String> {
        match self.front.get("tags") {
            Some(serde_yaml_ng::Value::Sequence(values)) => values
                .iter()
                .filter_map(|value| value.as_str().map(str::trim))
                .filter(|value| !value.is_empty())
                .map(str::to_owned)
                .collect(),
            _ => Vec::new(),
        }
    }

    fn featured_image(&self, key: &str) -> Option<String> {
        self.front
            .get(key)
            .and_then(|value| value.as_str())
            .map(str::to_owned)
            .or_else(|| {
                self.front
                    .get("cascade")
                    .and_then(|cascade| cascade.get(key))
                    .and_then(|value| value.as_str())
                    .map(str::to_owned)
            })
    }

}

#[derive(Debug)]
struct PrePost {
    stem: String,
    slug: String,
    published_at: OffsetDateTime,
    published_date: Date,
    tags: Vec<String>,
    docs: BTreeMap<String, SourceDoc>,
}

#[derive(Debug)]
struct PrePage {
    slug: String,
    kind: &'static str,
    body_format: &'static str,
    featured_image: Option<String>,
    menu_order: Option<i32>,
    show_in_menu: bool,
    docs: BTreeMap<String, SourceDoc>,
}

#[derive(Debug)]
struct PreTalk {
    name: String,
    url: String,
    image: String,
    position: i32,
    translations: BTreeMap<String, (String, String)>,
}

#[derive(Debug)]
struct LegacyTalkEntry {
    name: String,
    url: String,
    image: String,
    title: String,
    description: String,
    position: i32,
}

#[derive(Debug)]
struct ConvertedTalksPage {
    intro_html: String,
    talks: Vec<LegacyTalkEntry>,
}

const LANGUAGES: [&str; 2] = ["he", "en"];

/// Import the legacy Hugo content tree into the database.
pub async fn import_hugo_content(
    pool: &PgPool,
    content_root: &Path,
) -> Result<ImportStats, String> {
    let root = content_root
        .canonicalize()
        .map_err(|error| format!("content directory {}: {error}", content_root.display()))?;
    let posts = load_posts(&root)?;
    let pages = load_pages(&root)?;
    let tag_names = canonical_tag_names(&posts);

    let mut tx = pool
        .begin()
        .await
        .map_err(|error| format!("database error: {error}"))?;

    let mut stats = ImportStats::default();
    let mut tag_ids = HashMap::new();
    for (slug, name) in &tag_names {
        let id: i64 = sqlx::query_scalar(
            "INSERT INTO tags (slug, name) VALUES ($1, $2)
             ON CONFLICT (slug) DO UPDATE SET name = EXCLUDED.name, updated_at = now()
             RETURNING id",
        )
        .bind(slug)
        .bind(name)
        .fetch_one(&mut *tx)
        .await
        .map_err(|error| format!("database error: {error}"))?;
        tag_ids.insert(slug.clone(), id);
        stats.tags += 1;
    }

    let mut reference_urls = HashMap::new();
    for post in &posts {
        reference_urls.insert(
            post.stem.clone(),
            format!(
                "/{:04}/{:02}/{}/",
                post.published_date.year(),
                post.published_date.month() as u8,
                post.slug
            ),
        );
        reference_urls.insert(post.slug.clone(), reference_urls[&post.stem].clone());
    }
    for page in &pages {
        let path = match page.kind {
            "home" => "/".to_owned(),
            "posts_index" => "/posts/".to_owned(),
            "tags_index" => "/tags/".to_owned(),
            _ => format!("/{}/", page.slug),
        };
        reference_urls.insert(page.slug.clone(), path);
    }
    reference_urls.insert("posts".to_owned(), "/posts/".to_owned());
    reference_urls.insert("tags".to_owned(), "/tags/".to_owned());

    let mut legacy_talks: Vec<PreTalk> = Vec::new();
    let mut talks_intro_by_lang: HashMap<String, String> = HashMap::new();
    for page in &pages {
        if page.kind != "talks" {
            continue;
        }
        for (language, doc) in &page.docs {
            let converted = convert_talks_page(&doc.body, language, &reference_urls)?;
            talks_intro_by_lang.insert(language.clone(), converted.intro_html);
            for entry in converted.talks {
                if let Some(existing) = legacy_talks.iter_mut().find(|talk| talk.name == entry.name)
                {
                    existing.translations.insert(
                        language.clone(),
                        (entry.title, entry.description),
                    );
                } else {
                    legacy_talks.push(PreTalk {
                        name: entry.name,
                        url: entry.url,
                        image: entry.image,
                        position: entry.position,
                        translations: BTreeMap::from([(
                            language.clone(),
                            (entry.title, entry.description),
                        )]),
                    });
                }
            }
        }
    }
    legacy_talks.sort_by_key(|talk| (talk.position, talk.name.clone()));

    for post in &posts {
        let is_draft = post.docs.values().any(|doc| doc.bool("draft"));
        let post_id: i64 = sqlx::query_scalar(
            "INSERT INTO posts (slug, published_at, published_date, is_draft)
             VALUES ($1, $2, $3, $4)
             ON CONFLICT (slug) DO UPDATE SET
                 published_at = EXCLUDED.published_at,
                 published_date = EXCLUDED.published_date,
                 updated_at = now()
             RETURNING id",
        )
        .bind(&post.slug)
        .bind(post.published_at)
        .bind(post.published_date)
        .bind(is_draft)
        .fetch_one(&mut *tx)
        .await
        .map_err(|error| format!("database error importing post {}: {error}", post.slug))?;

        for (language, doc) in &post.docs {
            let title = doc
                .str("title")
                .ok_or_else(|| format!("post {} ({language}) has no title", post.stem))?;
            let summary_source = doc.str("summary").unwrap_or_default();
            let summary_html = render_summary(&summary_source);
            let body_source = convert_markdown(&doc.body, language, &reference_urls);
            let rendered = render_markdown(&body_source);
            let toc_requested = doc.bool("toc");
            let toc_html = toc_requested.then_some(rendered.toc_html).flatten();

            sqlx::query(
                "INSERT INTO post_translations
                    (post_id, language, title, summary_source, summary_html,
                     body_source, body_html, toc_requested, toc_html)
                 VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)
                 ON CONFLICT (post_id, language) DO UPDATE SET
                    title = EXCLUDED.title,
                    summary_source = EXCLUDED.summary_source,
                    summary_html = EXCLUDED.summary_html,
                    body_source = EXCLUDED.body_source,
                    body_html = EXCLUDED.body_html,
                    toc_requested = EXCLUDED.toc_requested,
                    toc_html = EXCLUDED.toc_html",
            )
            .bind(post_id)
            .bind(language)
            .bind(&title)
            .bind(&summary_source)
            .bind(&summary_html)
            .bind(&body_source)
            .bind(&rendered.html)
            .bind(toc_requested)
            .bind(&toc_html)
            .execute(&mut *tx)
            .await
            .map_err(|error| format!("database error importing post {}: {error}", post.slug))?;
            stats.post_translations += 1;
        }

        sqlx::query("DELETE FROM post_tags WHERE post_id = $1")
            .bind(post_id)
            .execute(&mut *tx)
            .await
            .map_err(|error| format!("database error updating tags for {}: {error}", post.slug))?;
        let mut seen = HashSet::new();
        for tag in &post.tags {
            let slug = slugify(tag);
            if !seen.insert(slug.clone()) {
                continue;
            }
            let Some(tag_id) = tag_ids.get(&slug) else {
                continue;
            };
            sqlx::query("INSERT INTO post_tags (post_id, tag_id) VALUES ($1, $2)")
                .bind(post_id)
                .bind(*tag_id)
                .execute(&mut *tx)
                .await
                .map_err(|error| format!("database error linking tag {slug}: {error}"))?;
        }
        stats.posts += 1;
    }

    for page in &pages {
        let page_id: i64 = sqlx::query_scalar(
            "INSERT INTO pages
                (slug, kind, body_format, featured_image, menu_order, show_in_menu)
             VALUES ($1, $2, $3, $4, $5, $6)
             ON CONFLICT (slug) DO UPDATE SET
                kind = EXCLUDED.kind,
                body_format = EXCLUDED.body_format,
                featured_image = EXCLUDED.featured_image,
                menu_order = EXCLUDED.menu_order,
                show_in_menu = EXCLUDED.show_in_menu,
                updated_at = now()
             RETURNING id",
        )
        .bind(&page.slug)
        .bind(page.kind)
        .bind(page.body_format)
        .bind(&page.featured_image)
        .bind(page.menu_order)
        .bind(page.show_in_menu)
        .fetch_one(&mut *tx)
        .await
        .map_err(|error| format!("database error importing page {}: {error}", page.slug))?;

        for (language, doc) in &page.docs {
            let title = doc
                .str("title")
                .ok_or_else(|| format!("page {} ({language}) has no title", page.slug))?;
            let description = doc.str("description").unwrap_or_default();
            let body_source = match page.body_format {
                "html" if page.kind == "talks" => talks_intro_by_lang
                    .get(language)
                    .cloned()
                    .ok_or_else(|| {
                        format!("talks page {} ({language}) has no intro", page.slug)
                    })?,
                _ => convert_markdown(&doc.body, language, &reference_urls),
            };
            let body_html = match page.body_format {
                "html" => sanitize_content(&body_source),
                _ => render_markdown(&body_source).html,
            };

            sqlx::query(
                "INSERT INTO page_translations
                    (page_id, language, title, description, body_source, body_html)
                 VALUES ($1, $2, $3, $4, $5, $6)
                 ON CONFLICT (page_id, language) DO UPDATE SET
                    title = EXCLUDED.title,
                    description = EXCLUDED.description,
                    body_source = EXCLUDED.body_source,
                    body_html = EXCLUDED.body_html",
            )
            .bind(page_id)
            .bind(language)
            .bind(&title)
            .bind(&description)
            .bind(&body_source)
            .bind(&body_html)
            .execute(&mut *tx)
            .await
            .map_err(|error| format!("database error importing page {}: {error}", page.slug))?;
            stats.page_translations += 1;
        }
        stats.pages += 1;
    }

    for talk in &legacy_talks {
        let talk_id: i64 = sqlx::query_scalar(
            "INSERT INTO talks (slug, talk_url, thumbnail_url, position)
             VALUES ($1, $2, $3, $4)
             ON CONFLICT (slug) DO UPDATE SET
                talk_url = EXCLUDED.talk_url,
                thumbnail_url = EXCLUDED.thumbnail_url,
                position = EXCLUDED.position,
                updated_at = now()
             RETURNING id",
        )
        .bind(&talk.name)
        .bind(&talk.url)
        .bind(&talk.image)
        .bind(talk.position)
        .fetch_one(&mut *tx)
        .await
        .map_err(|error| format!("database error importing talk {}: {error}", talk.name))?;
        for (language, (title, description)) in &talk.translations {
            sqlx::query(
                "INSERT INTO talk_translations (talk_id, language, title, description)
                 VALUES ($1, $2, $3, $4)
                 ON CONFLICT (talk_id, language) DO UPDATE SET
                    title = EXCLUDED.title,
                    description = EXCLUDED.description",
            )
            .bind(talk_id)
            .bind(language)
            .bind(title)
            .bind(description)
            .execute(&mut *tx)
            .await
            .map_err(|error| {
                format!(
                    "database error importing talk {} ({language}): {error}",
                    talk.name
                )
            })?;
            stats.talk_translations += 1;
        }
        stats.talks += 1;
    }

    tx.commit()
        .await
        .map_err(|error| format!("database error committing import: {error}"))?;
    Ok(stats)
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

fn load_posts(root: &Path) -> Result<Vec<PrePost>, String> {
    let mut stems = BTreeMap::new();
    for language in LANGUAGES {
        let dir = root.join(language).join("posts");
        if !dir.is_dir() {
            continue;
        }
        for entry in fs::read_dir(&dir).map_err(|error| error.to_string())? {
            let entry = entry.map_err(|error| error.to_string())?;
            let path = entry.path();
            if path.extension().and_then(|ext| ext.to_str()) != Some("md") {
                continue;
            }
            let Some(stem) = path.file_stem().and_then(|stem| stem.to_str()) else {
                continue;
            };
            if stem == "_index" {
                continue;
            }
            stems
                .entry(stem.to_owned())
                .or_insert_with(BTreeMap::new)
                .insert(language.to_owned(), path);
        }
    }

    let mut posts = Vec::new();
    for (stem, paths) in stems {
        let mut docs = BTreeMap::new();
        let mut slugs = BTreeMap::new();
        let mut dates = BTreeMap::new();
        for (language, path) in &paths {
            let doc = SourceDoc::from_file(path)?;
            let slug = doc
                .str("slug")
                .ok_or_else(|| format!("{}: post has no slug", path.display()))?;
            let date_text = doc
                .str("date")
                .ok_or_else(|| format!("{}: post has no date", path.display()))?;
            let (published_at, published_date) = parse_date(&date_text)
                .map_err(|error| format!("{}: {error}", path.display()))?;
            slugs.insert(language.clone(), slug);
            dates.insert(language.clone(), (published_at, published_date));
            docs.insert(language.clone(), doc);
        }

        let unique_slugs: HashSet<&String> = slugs.values().collect();
        if unique_slugs.len() != 1 {
            return Err(format!("post {stem}: mirrored files have different slugs: {slugs:?}"));
        }
        let slug = slugs.values().next().expect("post has at least one language").clone();
        let (published_at, published_date) = dates
            .get("he")
            .or_else(|| dates.get("en"))
            .copied()
            .ok_or_else(|| format!("post {stem}: missing date"))?;
        for (language, (_, date)) in &dates {
            if date.year() != published_date.year() || date.month() != published_date.month() {
                return Err(format!(
                    "post {stem}: {language} date is in a different year/month than the shared URL"
                ));
            }
        }

        let mut tags = Vec::new();
        for doc in docs.values() {
            tags.extend(doc.tags());
        }
        tags = dedupe_tags(tags);

        posts.push(PrePost {
            stem,
            slug,
            published_at,
            published_date,
            tags,
            docs,
        });
    }
    posts.sort_by(|a, b| a.slug.cmp(&b.slug));
    Ok(posts)
}

fn load_pages(root: &Path) -> Result<Vec<PrePage>, String> {
    struct PageSpec {
        slug: &'static str,
        kind: &'static str,
        body_format: &'static str,
        file_for: fn(&str) -> PathBuf,
        menu_order: Option<i32>,
        show_in_menu: bool,
        featured_image_default: Option<&'static str>,
    }

    let specs = [
        PageSpec {
            slug: "home",
            kind: "home",
            body_format: "markdown",
            file_for: |language| PathBuf::from(language).join("_index.md"),
            menu_order: None,
            show_in_menu: false,
            featured_image_default: Some("/img/splash/welcome.jpg"),
        },
        PageSpec {
            slug: "posts",
            kind: "posts_index",
            body_format: "markdown",
            file_for: |language| PathBuf::from(language).join("posts").join("_index.md"),
            menu_order: Some(1),
            show_in_menu: true,
            featured_image_default: Some("/img/splash/blog.jpg"),
        },
        PageSpec {
            slug: "tags",
            kind: "tags_index",
            body_format: "markdown",
            file_for: |language| PathBuf::from(language).join("tags").join("_index.md"),
            menu_order: Some(2),
            show_in_menu: true,
            featured_image_default: Some("/img/splash/tags.jpg"),
        },
        PageSpec {
            slug: "talks",
            kind: "talks",
            body_format: "html",
            file_for: |language| PathBuf::from(language).join("talks.html"),
            menu_order: Some(3),
            show_in_menu: true,
            featured_image_default: None,
        },
        PageSpec {
            slug: "toolbox",
            kind: "page",
            body_format: "markdown",
            file_for: |language| PathBuf::from(language).join("toolbox.md"),
            menu_order: Some(4),
            show_in_menu: true,
            featured_image_default: None,
        },
        PageSpec {
            slug: "links",
            kind: "page",
            body_format: "markdown",
            file_for: |language| PathBuf::from(language).join("links.md"),
            menu_order: Some(5),
            show_in_menu: true,
            featured_image_default: None,
        },
        PageSpec {
            slug: "about",
            kind: "page",
            body_format: "markdown",
            file_for: |language| PathBuf::from(language).join("about.md"),
            menu_order: Some(6),
            show_in_menu: true,
            featured_image_default: None,
        },
        PageSpec {
            slug: "credits",
            kind: "page",
            body_format: "markdown",
            file_for: |language| PathBuf::from(language).join("credits.md"),
            menu_order: None,
            show_in_menu: false,
            featured_image_default: None,
        },
    ];

    let mut pages = Vec::new();
    for spec in specs {
        let mut docs = BTreeMap::new();
        let mut featured_image = spec.featured_image_default.map(str::to_owned);
        for language in LANGUAGES {
            let path = root.join((spec.file_for)(language));
            if path.is_file() {
                let doc = SourceDoc::from_file(&path)?;
                if let Some(image) = doc.featured_image("featured_image") {
                    featured_image = Some(image);
                }
                docs.insert(language.to_owned(), doc);
            }
        }
        if docs.is_empty() {
            return Err(format!("page {}: no source file found", spec.slug));
        }
        pages.push(PrePage {
            slug: spec.slug.to_owned(),
            kind: spec.kind,
            body_format: spec.body_format,
            featured_image,
            menu_order: spec.menu_order,
            show_in_menu: spec.show_in_menu,
            docs,
        });
    }
    Ok(pages)
}

fn canonical_tag_names(posts: &[PrePost]) -> BTreeMap<String, String> {
    let mut variants: BTreeMap<String, HashMap<String, usize>> = BTreeMap::new();
    for post in posts {
        for tag in &post.tags {
            let slug = slugify(tag);
            *variants.entry(slug).or_default().entry(tag.clone()).or_default() += 1;
        }
    }
    variants
        .into_iter()
        .map(|(slug, counts)| {
            let name = counts
                .into_iter()
                .max_by_key(|(name, count)| {
                    (
                        *count,
                        name.chars().next().is_some_and(char::is_uppercase),
                        name.clone(),
                    )
                })
                .map(|(name, _)| name)
                .unwrap_or_else(|| slug.clone());
            (slug, name)
        })
        .collect()
}

fn dedupe_tags(tags: Vec<String>) -> Vec<String> {
    let mut seen = HashSet::new();
    let mut result = Vec::new();
    for tag in tags {
        let slug = slugify(&tag);
        if seen.insert(slug) {
            result.push(tag);
        }
    }
    result
}

fn parse_date(input: &str) -> Result<(OffsetDateTime, Date), String> {
    let trimmed = input.trim();
    if let Ok(datetime) = OffsetDateTime::parse(trimmed, &time::format_description::well_known::Rfc3339)
    {
        return Ok((datetime, datetime.date()));
    }
    let formats: &[&[time::format_description::FormatItem<'static>]] = &[
        format_description!("[year]-[month]-[day]T[hour]:[minute]:[second]"),
        format_description!("[year]-[month]-[day] [hour]:[minute]:[second]"),
    ];
    for format in formats {
        if let Ok(naive) = PrimitiveDateTime::parse(trimmed, format) {
            let datetime = naive.assume_utc();
            return Ok((datetime, datetime.date()));
        }
    }
    if let Ok(date) = Date::parse(trimmed, format_description!("[year]-[month]-[day]")) {
        let datetime = date.midnight().assume_utc();
        return Ok((datetime, date));
    }
    Err(format!("invalid date `{input}`"))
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

fn decode_attr_escapes(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    let mut chars = value.chars();
    while let Some(ch) = chars.next() {
        if ch == '\\' {
            if let Some(next) = chars.next() {
                out.push(next);
            }
        } else {
            out.push(ch);
        }
    }
    out
}

fn escape_html_text(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn parse_attrs(input: &str) -> HashMap<String, String> {
    static ATTR_RE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r#"([A-Za-z_][A-Za-z0-9_-]*)\s*=\s*"((?:\\.|[^"\\])*)""#)
            .expect("valid attr regex")
    });
    ATTR_RE
        .captures_iter(input)
        .map(|caps| {
            (
                caps[1].to_owned(),
                decode_attr_escapes(&caps[2]),
            )
        })
        .collect()
}

fn localized_path(path: &str, language: &str) -> String {
    if language == "en" {
        if path == "/" {
            "/en/".to_owned()
        } else {
            format!("/en{path}")
        }
    } else {
        path.to_owned()
    }
}

/// Convert Hugo-specific Markdown shortcodes into plain Markdown/HTML.
pub fn convert_markdown(source: &str, language: &str, references: &HashMap<String, String>) -> String {
    static HIGHLIGHT_RE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
            r"(?s)\{\{<\s*highlight\s+([A-Za-z0-9_+#.-]+)\s*>\}\}(.*?)\{\{<\s*/\s*highlight\s*>\}\}",
        )
        .expect("valid highlight regex")
    });
    static FIGURE_RE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?s)\{\{<\s*figure\s+(.*?)\s*>\}\}").expect("valid figure regex")
    });
    static YOUTUBE_RE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?s)\{\{<\s*youtube\s+([A-Za-z0-9_-]+)\s*>\}\}")
            .expect("valid youtube regex")
    });
    static REF_RE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r#"(?s)\{\{<\s*ref\s+["']?([^"'\s>]+)["']?\s*>\}\}"#)
            .expect("valid ref regex")
    });
    static BXSLIDER_RE: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"(?m)^\s*\{\.bxslider\}\s*$").expect("valid attr regex"));

    let mut text = source.to_owned();

    text = HIGHLIGHT_RE
        .replace_all(&text, |caps: &regex::Captures<'_>| {
            let language = &caps[1];
            let code = caps[2].trim_matches('\n');
            format!("```{language}\n{code}\n```")
        })
        .into_owned();

    text = FIGURE_RE
        .replace_all(&text, |caps: &regex::Captures<'_>| {
            let attrs = parse_attrs(&caps[1]);
            let title = attrs.get("title").cloned().unwrap_or_default();
            let src = attrs.get("src").cloned().unwrap_or_default();
            let escaped_title = escape_html_text(&title);
            format!(
                "<figure><img src=\"{}\" alt=\"{}\"><figcaption>{}</figcaption></figure>",
                escape_html_text(&src),
                escaped_title,
                escaped_title
            )
        })
        .into_owned();

    let youtube_title = if language == "he" {
        "סרטון YouTube"
    } else {
        "YouTube video"
    };
    text = YOUTUBE_RE
        .replace_all(&text, |caps: &regex::Captures<'_>| {
            let id = escape_html_text(&caps[1]);
            format!(
                "<div class=\"video-embed\"><iframe src=\"https://www.youtube.com/embed/{id}\" title=\"{youtube_title}\" loading=\"lazy\" referrerpolicy=\"strict-origin-when-cross-origin\" allow=\"accelerometer; autoplay; clipboard-write; encrypted-media; gyroscope; picture-in-picture; web-share\" allowfullscreen></iframe></div>"
            )
        })
        .into_owned();

    text = REF_RE
        .replace_all(&text, |caps: &regex::Captures<'_>| {
            let key = &caps[1];
            let path = references
                .get(key)
                .cloned()
                .unwrap_or_else(|| format!("/{key}/"));
            localized_path(&path, language)
        })
        .into_owned();

    text = BXSLIDER_RE.replace_all(&text, "").into_owned();
    text.trim().to_owned()
}

/// Convert a legacy `talks.html` page body into its intro HTML and slide entries.
fn convert_talks_page(
    source: &str,
    language: &str,
    references: &HashMap<String, String>,
) -> Result<ConvertedTalksPage, String> {
    static SLIDES_RE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?s)\{\{<\s*slides\s+(.*?)\s*>\}\}").expect("valid slides regex")
    });
    static SECTION_RE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r#"(?s)<section\s+id="talks"[^>]*>"#).expect("valid talks section regex")
    });

    let intro_raw = SECTION_RE
        .split(source)
        .next()
        .unwrap_or_default()
        .replace("<p class=\"tj\">", "<p>");
    let intro_html = convert_markdown(intro_raw.trim(), language, references);

    let mut talks = Vec::new();
    for (index, caps) in SLIDES_RE.captures_iter(source).enumerate() {
        let attrs = parse_attrs(&caps[1]);
        let name = attrs.get("name").cloned().unwrap_or_default().trim().to_owned();
        let url = attrs.get("url").cloned().unwrap_or_default().trim().to_owned();
        let title = attrs
            .get("title")
            .cloned()
            .unwrap_or_default()
            .trim()
            .to_owned();
        let image = attrs
            .get("image")
            .cloned()
            .unwrap_or_default()
            .trim()
            .to_owned();
        let description = html_to_text(
            attrs
                .get("desc")
                .map(String::as_str)
                .unwrap_or_default()
                .trim(),
        );
        if name.is_empty() || url.is_empty() || title.is_empty() {
            return Err(format!(
                "slides entry is missing name, url, or title: {attrs:?}"
            ));
        }
        let position = i32::try_from(index + 1)
            .map_err(|_| "too many slides to assign a position".to_owned())?;
        talks.push(LegacyTalkEntry {
            name,
            url,
            image,
            title,
            description,
            position,
        });
    }
    // Higher positions sort first; keep legacy order with the first card highest.
    let total = talks.len();
    for (index, talk) in talks.iter_mut().enumerate() {
        talk.position = i32::try_from(total - index)
            .map_err(|_| "too many slides to assign a position".to_owned())?;
    }
    Ok(ConvertedTalksPage { intro_html, talks })
}

/// Default content directory used by the import command.
pub fn default_content_dir() -> PathBuf {
    PathBuf::from("content")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn refs() -> HashMap<String, String> {
        HashMap::from([
            ("posts".to_owned(), "/posts/".to_owned()),
            (
                "introducing-rusmux".to_owned(),
                "/2023/04/introducing-rusmux/".to_owned(),
            ),
        ])
    }

    #[test]
    fn parses_dates_and_slugifies() {
        let (_, date) = parse_date("2024-08-28T00:50:51+03:00").unwrap();
        assert_eq!(date.year(), 2024);
        assert_eq!(date.month() as u8, 8);
        assert_eq!(date.day(), 28);
        assert_eq!(slugify("Open Knesset!"), "open-knesset");
    }

    #[test]
    fn converts_highlight_and_ref() {
        let input = "{{< highlight py >}}\nx = 1\n{{< /highlight >}}\n\n[link]({{<ref \"introducing-rusmux\">}})";
        let converted = convert_markdown(input, "en", &refs());
        assert!(converted.contains("```py\nx = 1\n```"));
        assert!(converted.contains("(/en/2023/04/introducing-rusmux/)"));
    }

    #[test]
    fn converts_figure_youtube_and_slides() {
        let figure = convert_markdown(
            "{{< figure title=\"A & B\" src=\"/img/a.jpg\" >}}",
            "he",
            &refs(),
        );
        assert!(figure.contains("<img src=\"/img/a.jpg\" alt=\"A &amp; B\">"));
        assert!(figure.contains("<figcaption>A &amp; B</figcaption>"));
        assert!(!figure.contains("<h4>"));

        let youtube = convert_markdown("{{< youtube bgV39DlmZ2U >}}", "en", &refs());
        assert!(youtube.contains("https://www.youtube.com/embed/bgV39DlmZ2U"));
        assert!(youtube.contains("class=\"video-embed\""));

        let converted = convert_talks_page(
            "<p class=\"tj\">Intro</p>\n<section id=\"talks\" class=\"tc\">\n{{< slides name=\"x\" url=\"/talks/x/index.html\" title=\"T\" image=\"/talks/x.png\" desc=\"D &amp; <a href=\\\"/a\\\">E</a>\" >}}\n</section>",
            "en",
            &refs(),
        )
        .unwrap();
        assert!(converted.intro_html.contains("<p>Intro</p>"));
        assert_eq!(converted.talks.len(), 1);
        let talk = &converted.talks[0];
        assert_eq!(talk.name, "x");
        assert_eq!(talk.url, "/talks/x/index.html");
        assert_eq!(talk.image, "/talks/x.png");
        assert_eq!(talk.title, "T");
        assert_eq!(talk.description, "D & E");
        assert_eq!(talk.position, 1);
    }

    #[test]
    fn canonical_tag_names_prefers_frequent_variant() {
        let posts = vec![
            PrePost {
                stem: "a".into(),
                slug: "a".into(),
                published_at: OffsetDateTime::UNIX_EPOCH,
                published_date: Date::from_calendar_date(2020, time::Month::January, 1).unwrap(),
                tags: vec!["rust".into()],
                docs: BTreeMap::new(),
            },
            PrePost {
                stem: "b".into(),
                slug: "b".into(),
                published_at: OffsetDateTime::UNIX_EPOCH,
                published_date: Date::from_calendar_date(2020, time::Month::January, 2).unwrap(),
                tags: vec!["Rust".into(), "Rust".into()],
                docs: BTreeMap::new(),
            },
        ];
        let names = canonical_tag_names(&posts);
        assert_eq!(names.get("rust").map(String::as_str), Some("Rust"));
    }
}
