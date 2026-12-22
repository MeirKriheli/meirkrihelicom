use std::collections::{BTreeMap, HashMap};

use lahak::askama::Template;
use lahak::axum::extract::{Path, Request, State};
use lahak::axum::http::{header, StatusCode};
use lahak::axum::middleware::Next;
use lahak::axum::response::{IntoResponse, Response};
use time::format_description::well_known::Rfc2822;
use time::{Date, OffsetDateTime};

use lahak::core::extractors::TemplateMeta;
use lahak::core::state::AppState;
use lahak::i18n_args;
use lahak::TemplateResponse;

use super::content::{
    absolute_url, build_alternates, build_chrome, count_posts, count_posts_by_language, format_date,
    iso_date, iso_timestamp, load_feed_posts, load_page, load_post_by_slug, load_post_cards,
    load_post_tags, load_post_translations, load_tag_cloud, load_tag_languages, load_tag_page,
    load_talks, localized_path, page_languages, post_logical_path, Chrome, PageHead, PageRecord,
    PostCardView, TagCloudView,
};
use super::markdown::{first_image_src, html_to_text};

const POSTS_PER_PAGE: i64 = 9;
const DISQUS_SHORTNAME: &str = "meirkriheli";

enum SiteError {
    NotFound,
    Internal(String),
}

impl From<String> for SiteError {
    fn from(value: String) -> Self {
        Self::Internal(value)
    }
}

fn site_result<T: IntoResponse>(result: Result<T, SiteError>) -> Response {
    match result {
        Ok(value) => value.into_response(),
        Err(SiteError::NotFound) => (StatusCode::NOT_FOUND, "Not found").into_response(),
        Err(SiteError::Internal(message)) => {
            lahak::tracing::error!("site request failed: {message}");
            (StatusCode::INTERNAL_SERVER_ERROR, "Internal server error").into_response()
        }
    }
}

async fn render_not_found(
    state: &AppState,
    meta: TemplateMeta,
    path: &str,
) -> Result<Response, SiteError> {
    let pool = &state.db_pool;
    let chrome = build_chrome(pool, &meta, None, &HashMap::new()).await?;
    let title = meta.fluent("not-found-title");
    let message = meta.fluent("not-found-message");
    let back_home = meta.fluent("back-home");
    let logical_path = if meta.language == "en" {
        path.strip_prefix("/en")
            .filter(|rest| rest.is_empty() || rest.starts_with('/'))
            .unwrap_or(path)
    } else {
        path
    };
    let logical_path = if logical_path.is_empty() {
        "/"
    } else {
        logical_path
    };
    let mut head = PageHead::new(
        &meta,
        base_url(state),
        &title,
        message.clone(),
        logical_path,
        "website",
        Vec::new(),
        "/feed.rss",
        String::new(),
        None,
        None,
        None,
    );
    head.noindex = true;
    let template = NotFoundTemplate {
        meta,
        chrome,
        head,
        title,
        message,
        back_home,
    };
    Ok((StatusCode::NOT_FOUND, template).into_response())
}

/// Replace plain 404 responses with the localized HTML not-found page.
pub async fn not_found_middleware(
    State(state): State<AppState>,
    meta: TemplateMeta,
    request: Request,
    next: Next,
) -> Response {
    let path = request.uri().path().to_owned();
    let response = next.run(request).await;
    if response.status() != StatusCode::NOT_FOUND {
        return response;
    }
    let admin_url = state.settings.application.admin_url.trim_end_matches('/');
    if !admin_url.is_empty()
        && (path == admin_url
            || path
                .strip_prefix(admin_url)
                .is_some_and(|rest| rest.starts_with('/')))
    {
        return response;
    }
    match render_not_found(&state, meta, &path).await {
        Ok(not_found) => not_found,
        Err(SiteError::Internal(message)) => {
            lahak::tracing::debug!("not found page render failed: {message}");
            response
        }
        Err(SiteError::NotFound) => response,
    }
}

fn permanent_redirect(url: &str) -> Response {
    Response::builder()
        .status(StatusCode::MOVED_PERMANENTLY)
        .header(header::LOCATION, url)
        .body(lahak::axum::body::Body::empty())
        .unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response())
}

fn language_key(language: &str) -> Option<&'static str> {
    match language {
        "he" => Some("he"),
        "en" => Some("en"),
        _ => None,
    }
}

fn language_path_map(languages: &[String], logical_path: &str) -> HashMap<&'static str, String> {
    let mut paths = HashMap::new();
    for language in super::content::LANGUAGES {
        if languages.iter().any(|value| value == language) {
            paths.insert(language, logical_path.to_owned());
        }
    }
    paths
}

fn base_url(state: &AppState) -> &str {
    &state.settings.application.base_url
}

fn page_description(page: &PageRecord) -> String {
    if !page.description.trim().is_empty() {
        page.description.trim().to_owned()
    } else {
        html_to_text(&page.body_html)
    }
}

fn total_pages_for(total: i64) -> u32 {
    ((total.max(0) + POSTS_PER_PAGE - 1) / POSTS_PER_PAGE).max(1) as u32
}

fn page_url_for(language: &str, page: usize) -> String {
    let logical = if page <= 1 {
        "/posts/".to_owned()
    } else {
        format!("/posts/page/{page}/")
    };
    localized_path(language, &logical)
}

fn encode_component(value: &str) -> String {
    let mut encoded = String::new();
    for byte in value.as_bytes() {
        match *byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                encoded.push(*byte as char);
            }
            other => encoded.push_str(&format!("%{:02X}", other)),
        }
    }
    encoded
}

fn xml_escape(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

fn feed_item_description(summary_html: &str, link: &str, read_more: &str) -> String {
    let summary = summary_html.trim_end();
    let html = if summary.is_empty() {
        format!("<p><a href=\"{link}\">{read_more}</a></p>")
    } else {
        format!("{summary}\n<p><a href=\"{link}\">{read_more}</a></p>")
    };
    xml_escape(&html)
}

const SOCIAL_PROFILES: [&str; 3] = [
    "https://x.com/mkriheli",
    "https://github.com/MeirKriheli",
    "https://www.linkedin.com/in/meirkriheli",
];

/// Serialize JSON-LD for embedding inside a `<script>` element.
fn json_ld_string(value: &lahak::serde_json::Value) -> String {
    lahak::serde_json::to_string(value)
        .unwrap_or_default()
        .replace('<', "\\u003c")
        .replace('>', "\\u003e")
        .replace('&', "\\u0026")
        .replace('\u{2028}', "\\u2028")
        .replace('\u{2029}', "\\u2029")
}

fn home_json_ld(base_url: &str, meta: &TemplateMeta, description: &str) -> String {
    let base = base_url.trim_end_matches('/');
    let value = lahak::serde_json::json!({
        "@context": "https://schema.org",
        "@graph": [
            {
                "@type": "WebSite",
                "@id": format!("{base}/#website"),
                "url": format!("{base}/"),
                "name": &meta.site_name,
                "description": description,
                "inLanguage": &meta.language
            },
            {
                "@type": "Person",
                "@id": format!("{base}/#person"),
                "name": &meta.site_name,
                "url": format!("{base}/"),
                "sameAs": SOCIAL_PROFILES
            }
        ]
    });
    json_ld_string(&value)
}

fn page_json_ld(base_url: &str, meta: &TemplateMeta, head: &PageHead, schema_type: &str) -> String {
    let base = base_url.trim_end_matches('/');
    let value = lahak::serde_json::json!({
        "@context": "https://schema.org",
        "@type": schema_type,
        "name": &head.title,
        "description": &head.description,
        "url": &head.canonical_url,
        "inLanguage": &meta.language,
        "image": &head.og_image,
        "isPartOf": {
            "@type": "WebSite",
            "name": &meta.site_name,
            "url": format!("{base}/")
        }
    });
    json_ld_string(&value)
}

fn post_json_ld(
    base_url: &str,
    meta: &TemplateMeta,
    head: &PageHead,
    title: &str,
    published: &str,
    modified: &str,
) -> String {
    let base = base_url.trim_end_matches('/');
    let author = lahak::serde_json::json!({
        "@type": "Person",
        "name": &meta.site_name,
        "url": format!("{base}/"),
        "sameAs": SOCIAL_PROFILES
    });
    let mut article = lahak::serde_json::json!({
        "@type": "BlogPosting",
        "headline": title,
        "description": &head.description,
        "url": &head.canonical_url,
        "mainEntityOfPage": {"@type": "WebPage", "@id": &head.canonical_url},
        "datePublished": published,
        "dateModified": modified,
        "inLanguage": &meta.language,
        "author": author.clone(),
        "publisher": author,
        "image": &head.og_image
    });
    if !head.keywords.is_empty() {
        article["keywords"] = lahak::serde_json::json!(&head.keywords);
    }
    let value = lahak::serde_json::json!({
        "@context": "https://schema.org",
        "@graph": [
            article,
            {
                "@type": "BreadcrumbList",
                "itemListElement": [
                    {
                        "@type": "ListItem",
                        "position": 1,
                        "name": meta.fluent("home"),
                        "item": format!("{}{}", base, localized_path(&meta.language, "/"))
                    },
                    {
                        "@type": "ListItem",
                        "position": 2,
                        "name": title,
                        "item": &head.canonical_url
                    }
                ]
            }
        ]
    });
    json_ld_string(&value)
}

fn truncate_description(value: String) -> String {
    let mut chars: Vec<char> = value.chars().collect();
    if chars.len() > 200 {
        chars.truncate(200);
        let mut text: String = chars.into_iter().collect();
        text.push('…');
        text
    } else {
        value
    }
}

// ---------------------------------------------------------------------------
// Home
// ---------------------------------------------------------------------------

/// Render the homepage.
pub async fn home(State(state): State<AppState>, meta: TemplateMeta) -> Response {
    site_result(home_inner(state, meta).await)
}

async fn home_inner(state: AppState, meta: TemplateMeta) -> Result<HomeTemplate, SiteError> {
    let pool = &state.db_pool;
    let page = load_page(pool, "home", &meta.language)
        .await?
        .ok_or(SiteError::NotFound)?;
    let languages = page_languages(pool, page.id).await?;
    let paths = language_path_map(&languages, "/");
    let chrome = build_chrome(pool, &meta, None, &paths).await?;
    let posts_page = load_page(pool, "posts", &meta.language).await?;
    let posts_title = posts_page
        .as_ref()
        .map(|page| page.title.clone())
        .unwrap_or_else(|| "Blog".to_owned());
    let recent = load_post_cards(pool, &meta.language, 6, 0).await?;

    let recent_title =
        meta.fluent_with_args("recent-title", i18n_args!("title" => posts_title.as_str()));
    let all_posts_label =
        meta.fluent_with_args("all-posts", i18n_args!("title" => posts_title.as_str()));

    let hero_description = if page.description.trim().is_empty() {
        None
    } else {
        Some(page.description.clone())
    };
    let mut head = PageHead::new(
        &meta,
        base_url(&state),
        &page.title,
        truncate_description(page_description(&page)),
        "/",
        "website",
        build_alternates(base_url(&state), &paths),
        "/feed.rss",
        String::new(),
        page.featured_image.clone(),
        Some(page.title.clone()),
        hero_description,
    );
    let json_ld = home_json_ld(base_url(&state), &meta, &head.description);
    head.json_ld = Some(json_ld);

    Ok(HomeTemplate {
        meta,
        chrome,
        head,
        body_html: page.body_html,
        recent,
        recent_title,
        all_posts_label,
    })
}

// ---------------------------------------------------------------------------
// Post list / pagination
// ---------------------------------------------------------------------------

/// Render the first blog listing page.
pub async fn post_list(State(state): State<AppState>, meta: TemplateMeta) -> Response {
    site_result(post_list_inner(state, meta, 1).await)
}

/// Render a blog listing page; page 1 redirects to `/posts/`.
pub async fn post_page(
    State(state): State<AppState>,
    meta: TemplateMeta,
    Path(page): Path<u32>,
) -> Response {
    if page == 1 {
        return permanent_redirect(&localized_path(&meta.language, "/posts/"));
    }
    site_result(post_list_inner(state, meta, page).await)
}

async fn post_list_inner(
    state: AppState,
    meta: TemplateMeta,
    page_number: u32,
) -> Result<PostListTemplate, SiteError> {
    if page_number == 0 {
        return Err(SiteError::NotFound);
    }
    let pool = &state.db_pool;
    let page = load_page(pool, "posts", &meta.language)
        .await?
        .ok_or(SiteError::NotFound)?;
    let mut languages = page_languages(pool, page.id).await?;
    if page_number > 1 {
        let counts = count_posts_by_language(pool).await?;
        languages.retain(|language| {
            counts
                .get(language)
                .copied()
                .map(total_pages_for)
                .is_some_and(|pages| pages >= page_number)
        });
    }
    let logical_path = if page_number <= 1 {
        "/posts/".to_owned()
    } else {
        format!("/posts/page/{page_number}/")
    };
    let paths = language_path_map(&languages, &logical_path);
    let chrome = build_chrome(pool, &meta, Some("posts"), &paths).await?;

    let total = count_posts(pool, &meta.language).await?;
    let total_pages = total_pages_for(total);
    if page_number > total_pages {
        return Err(SiteError::NotFound);
    }
    let offset = i64::from(page_number - 1) * POSTS_PER_PAGE;
    let posts = load_post_cards(pool, &meta.language, POSTS_PER_PAGE, offset).await?;

    let mut pages = Vec::new();
    for number in 1..=total_pages {
        pages.push(PaginationLink {
            label: number.to_string(),
            url: page_url_for(&meta.language, number as usize),
            current: number == page_number,
        });
    }
    let prev_url =
        (page_number > 1).then(|| page_url_for(&meta.language, page_number as usize - 1));
    let next_url =
        (page_number < total_pages).then(|| page_url_for(&meta.language, page_number as usize + 1));

    let hero_description = if page.description.trim().is_empty() {
        None
    } else {
        Some(page.description.clone())
    };
    let page_label = (page_number > 1).then(|| {
        meta.fluent_with_args("page-number", i18n_args!("number" => page_number))
    });
    let page_title = match &page_label {
        Some(label) => format!("{} – {}", page.title, label),
        None => page.title.clone(),
    };
    let base_description = truncate_description(page_description(&page));
    let description = match &page_label {
        Some(label) if base_description.is_empty() => label.clone(),
        Some(label) => format!("{base_description} – {label}"),
        None => base_description,
    };
    let mut head = PageHead::new(
        &meta,
        base_url(&state),
        &page_title,
        description,
        &logical_path,
        "website",
        build_alternates(base_url(&state), &paths),
        "/posts/feed.rss",
        String::new(),
        page.featured_image.clone(),
        Some(page.title.clone()),
        hero_description,
    );
    let json_ld = page_json_ld(base_url(&state), &meta, &head, "CollectionPage");
    head.json_ld = Some(json_ld);

    Ok(PostListTemplate {
        meta,
        chrome,
        head,
        posts,
        pages,
        prev_url,
        next_url,
        total_pages,
    })
}

// ---------------------------------------------------------------------------
// Post detail
// ---------------------------------------------------------------------------

/// Render a single post.
pub async fn post_detail(
    State(state): State<AppState>,
    meta: TemplateMeta,
    Path((year, month, slug)): Path<(String, String, String)>,
) -> Response {
    let Some((year, month)) = parse_post_date(&year, &month) else {
        return site_result::<()>(Err(SiteError::NotFound));
    };
    site_result(post_detail_inner(state, meta, year, month, slug).await)
}

fn parse_post_date(year: &str, month: &str) -> Option<(i32, u32)> {
    Some((year.parse().ok()?, month.parse().ok()?))
}

async fn post_detail_inner(
    state: AppState,
    meta: TemplateMeta,
    year: i32,
    month: u32,
    slug: String,
) -> Result<Response, SiteError> {
    let pool = &state.db_pool;
    let post = load_post_by_slug(pool, &slug, &meta.language)
        .await?
        .ok_or(SiteError::NotFound)?;
    let logical_path = post_logical_path(post.published_date, &post.slug);
    if post.published_date.year() != year || post.published_date.month() as u32 != month {
        return Ok(permanent_redirect(&localized_path(
            &meta.language,
            &logical_path,
        )));
    }

    let translations = load_post_translations(pool, post.id).await?;
    let mut paths = HashMap::new();
    for (language, _) in &translations {
        if let Some(key) = language_key(language) {
            paths.insert(key, logical_path.clone());
        }
    }
    let chrome = build_chrome(pool, &meta, None, &paths).await?;
    let tags = load_post_tags(pool, post.id, &meta.language).await?;

    let translation_links: Vec<TranslationLink> = translations
        .iter()
        .filter(|(language, _)| language != &meta.language)
        .map(|(language, title)| TranslationLink {
            language: language.clone(),
            name: meta.fluent(&format!("language-{language}")),
            title: title.clone(),
            url: localized_path(language, &logical_path),
            direction: if language == "he" { "rtl" } else { "ltr" }.to_owned(),
        })
        .collect();

    let canonical = format!(
        "{}{}",
        base_url(&state).trim_end_matches('/'),
        localized_path(&meta.language, &logical_path)
    );
    let encoded_url = encode_component(&canonical);
    let encoded_title = encode_component(&post.title);
    let share_twitter_url =
        format!("https://twitter.com/share?url={encoded_url}&text={encoded_title}");
    let share_linkedin_url = format!(
        "https://www.linkedin.com/shareArticle?mini=true&url={encoded_url}&title={encoded_title}"
    );

    let keywords = tags
        .iter()
        .map(|tag| tag.name.as_str())
        .collect::<Vec<_>>()
        .join(", ");
    let description = truncate_description(html_to_text(&post.summary_html));
    let mut head = PageHead::new(
        &meta,
        base_url(&state),
        &post.title,
        description,
        &logical_path,
        "article",
        build_alternates(base_url(&state), &paths),
        "/posts/feed.rss",
        keywords,
        None,
        None,
        None,
    );
    if let Some(image) = first_image_src(&post.body_html) {
        head.og_image = absolute_url(base_url(&state), &image);
    }
    let published_iso = iso_timestamp(post.published_at);
    let modified_iso = iso_timestamp(post.updated_at);
    head.published_time = Some(published_iso.clone());
    head.modified_time = Some(modified_iso.clone());
    let json_ld = post_json_ld(
        base_url(&state),
        &meta,
        &head,
        &post.title,
        &published_iso,
        &modified_iso,
    );
    head.json_ld = Some(json_ld);

    let date_display = format_date(post.published_date, &meta.language);
    let iso_date_value = iso_date(post.published_date);

    Ok(PostTemplate {
        meta,
        chrome,
        head,
        title: post.title,
        body_html: post.body_html,
        toc_html: post.toc_html,
        date_display,
        iso_date: iso_date_value,
        tags,
        translation_links,
        share_twitter_url,
        share_linkedin_url,
        disqus_shortname: DISQUS_SHORTNAME.to_owned(),
    }
    .into_response())
}

// ---------------------------------------------------------------------------
// Static pages and talks
// ---------------------------------------------------------------------------

/// Render the talks page.
pub async fn talks_page(State(state): State<AppState>, meta: TemplateMeta) -> Response {
    site_result(talks_page_inner(state, meta).await)
}

async fn talks_page_inner(
    state: AppState,
    meta: TemplateMeta,
) -> Result<TalksTemplate, SiteError> {
    let pool = &state.db_pool;
    let page = load_page(pool, "talks", &meta.language)
        .await?
        .ok_or(SiteError::NotFound)?;
    let languages = page_languages(pool, page.id).await?;
    let paths = language_path_map(&languages, "/talks/");
    let chrome = build_chrome(pool, &meta, Some("talks"), &paths).await?;
    let talks = load_talks(pool, &meta.language)
        .await?
        .into_iter()
        .map(|talk| {
            let image_alt = meta.fluent_with_args(
                "talk-image-alt",
                i18n_args!("title" => talk.title.as_str()),
            );
            TalkCardView {
                slug: talk.slug,
                title: talk.title,
                description: talk.description,
                url: talk.talk_url,
                image: talk.thumbnail_url,
                image_alt,
            }
        })
        .collect();
    let hero_description = if page.description.trim().is_empty() {
        None
    } else {
        Some(page.description.clone())
    };
    let mut head = PageHead::new(
        &meta,
        base_url(&state),
        &page.title,
        truncate_description(page_description(&page)),
        "/talks/",
        "article",
        build_alternates(base_url(&state), &paths),
        "/feed.rss",
        String::new(),
        page.featured_image.clone(),
        Some(page.title.clone()),
        hero_description,
    );
    let json_ld = page_json_ld(base_url(&state), &meta, &head, "WebPage");
    head.json_ld = Some(json_ld);
    Ok(TalksTemplate {
        meta,
        chrome,
        head,
        page,
        talks,
    })
}

/// Render a Markdown/HTML page (`/about/`, `/talks/`, etc.).
pub async fn page_detail(
    State(state): State<AppState>,
    meta: TemplateMeta,
    Path(slug): Path<String>,
) -> Response {
    // Lahak serves the localized app root at `/en` (without a trailing slash).
    // Old links use `/en/`; redirect them to the canonical root.
    if slug == "en" {
        return permanent_redirect("/en");
    }
    site_result(page_detail_inner(state, meta, slug).await)
}

async fn page_detail_inner(
    state: AppState,
    meta: TemplateMeta,
    slug: String,
) -> Result<PageTemplate, SiteError> {
    let pool = &state.db_pool;
    let page = load_page(pool, &slug, &meta.language)
        .await?
        .ok_or(SiteError::NotFound)?;
    if !matches!(page.kind.as_str(), "page" | "talks") {
        return Err(SiteError::NotFound);
    }
    let languages = page_languages(pool, page.id).await?;
    let logical_path = format!("/{}/", page.slug);
    let paths = language_path_map(&languages, &logical_path);
    let chrome = build_chrome(pool, &meta, Some(&page.slug), &paths).await?;
    let hero_description = if page.description.trim().is_empty() {
        None
    } else {
        Some(page.description.clone())
    };
    let mut head = PageHead::new(
        &meta,
        base_url(&state),
        &page.title,
        truncate_description(page_description(&page)),
        &logical_path,
        "article",
        build_alternates(base_url(&state), &paths),
        "/feed.rss",
        String::new(),
        page.featured_image.clone(),
        Some(page.title.clone()),
        hero_description,
    );
    let json_ld = page_json_ld(base_url(&state), &meta, &head, "WebPage");
    head.json_ld = Some(json_ld);
    Ok(PageTemplate {
        meta,
        chrome,
        head,
        page,
    })
}

// ---------------------------------------------------------------------------
// Tags
// ---------------------------------------------------------------------------

/// Render the tag cloud page.
pub async fn tags_index(State(state): State<AppState>, meta: TemplateMeta) -> Response {
    site_result(tags_index_inner(state, meta).await)
}

async fn tags_index_inner(
    state: AppState,
    meta: TemplateMeta,
) -> Result<TagsIndexTemplate, SiteError> {
    let pool = &state.db_pool;
    let page = load_page(pool, "tags", &meta.language)
        .await?
        .ok_or(SiteError::NotFound)?;
    let languages = page_languages(pool, page.id).await?;
    let paths = language_path_map(&languages, "/tags/");
    let chrome = build_chrome(pool, &meta, Some("tags"), &paths).await?;
    let tags = load_tag_cloud(pool, &meta.language).await?;
    let hero_description = if page.description.trim().is_empty() {
        None
    } else {
        Some(page.description.clone())
    };
    let mut head = PageHead::new(
        &meta,
        base_url(&state),
        &page.title,
        truncate_description(page_description(&page)),
        "/tags/",
        "website",
        build_alternates(base_url(&state), &paths),
        "/tags/feed.rss",
        String::new(),
        page.featured_image.clone(),
        Some(page.title.clone()),
        hero_description,
    );
    let json_ld = page_json_ld(base_url(&state), &meta, &head, "CollectionPage");
    head.json_ld = Some(json_ld);
    Ok(TagsIndexTemplate {
        meta,
        chrome,
        head,
        tags,
        body_html: page.body_html,
    })
}

/// Render one tag page.
pub async fn tag_detail(
    State(state): State<AppState>,
    meta: TemplateMeta,
    Path(slug): Path<String>,
) -> Response {
    site_result(tag_detail_inner(state, meta, slug).await)
}

async fn tag_detail_inner(
    state: AppState,
    meta: TemplateMeta,
    slug: String,
) -> Result<TagTemplate, SiteError> {
    let pool = &state.db_pool;
    let tag_page = load_tag_page(pool, &slug, &meta.language)
        .await?
        .ok_or(SiteError::NotFound)?;
    let tags_index_page = load_page(pool, "tags", &meta.language).await?;
    let tag_languages = load_tag_languages(pool, &slug).await?;
    let logical_path = format!("/tags/{slug}/");
    let paths = language_path_map(&tag_languages, &logical_path);
    let chrome = build_chrome(pool, &meta, Some("tags"), &paths).await?;
    let intro = meta.fluent_with_args(
        "tag-intro",
        i18n_args!("name" => tag_page.tag.name.as_str()),
    );
    let mut head = PageHead::new(
        &meta,
        base_url(&state),
        &tag_page.tag.name,
        intro.clone(),
        &logical_path,
        "website",
        build_alternates(base_url(&state), &paths),
        &format!("/tags/{slug}/feed.rss"),
        tag_page.tag.name.clone(),
        tags_index_page.and_then(|page| page.featured_image),
        Some(tag_page.tag.name.clone()),
        None,
    );
    if !tag_languages
        .iter()
        .any(|language| language == &meta.language)
    {
        head.noindex = true;
    }
    let json_ld = page_json_ld(base_url(&state), &meta, &head, "CollectionPage");
    head.json_ld = Some(json_ld);
    Ok(TagTemplate {
        meta,
        chrome,
        head,
        intro,
        posts: tag_page.posts,
    })
}

// ---------------------------------------------------------------------------
// Feeds
// ---------------------------------------------------------------------------

/// Render the site feed.
pub async fn feed(State(state): State<AppState>, meta: TemplateMeta) -> Response {
    let title = meta.site_name.clone();
    let description = format!("Recent content on {}", meta.site_name);
    site_result(
        feed_inner(&state, &meta, None, "/", "/feed.rss", title, description)
            .await
            .map(IntoResponse::into_response),
    )
}

/// Render the posts feed.
pub async fn posts_feed(State(state): State<AppState>, meta: TemplateMeta) -> Response {
    site_result(posts_feed_inner(state, meta).await)
}

async fn posts_feed_inner(state: AppState, meta: TemplateMeta) -> Result<Response, SiteError> {
    let page = load_page(&state.db_pool, "posts", &meta.language)
        .await?
        .ok_or(SiteError::NotFound)?;
    let title = format!("{} on {}", page.title, meta.site_name);
    let description = format!("Recent content in {} on {}", page.title, meta.site_name);
    feed_inner(
        &state,
        &meta,
        None,
        "/posts/",
        "/posts/feed.rss",
        title,
        description,
    )
    .await
}

/// Render the tags feed.
pub async fn tags_feed(State(state): State<AppState>, meta: TemplateMeta) -> Response {
    site_result(tags_feed_inner(state, meta).await)
}

async fn tags_feed_inner(state: AppState, meta: TemplateMeta) -> Result<Response, SiteError> {
    let page = load_page(&state.db_pool, "tags", &meta.language)
        .await?
        .ok_or(SiteError::NotFound)?;
    let title = format!("{} on {}", page.title, meta.site_name);
    let description = format!("Recent content in {} on {}", page.title, meta.site_name);
    feed_inner(
        &state,
        &meta,
        None,
        "/tags/",
        "/tags/feed.rss",
        title,
        description,
    )
    .await
}

/// Render one tag feed.
pub async fn tag_feed(
    State(state): State<AppState>,
    meta: TemplateMeta,
    Path(slug): Path<String>,
) -> Response {
    site_result(tag_feed_inner(state, meta, slug).await)
}

async fn tag_feed_inner(
    state: AppState,
    meta: TemplateMeta,
    slug: String,
) -> Result<Response, SiteError> {
    let name: Option<String> = sqlx::query_scalar("SELECT name FROM tags WHERE slug = $1")
        .bind(&slug)
        .fetch_optional(&state.db_pool)
        .await
        .map_err(|error| format!("database error loading tag: {error}"))?;
    let Some(name) = name else {
        return Err(SiteError::NotFound);
    };
    let title = format!("{} on {}", name, meta.site_name);
    let description = format!("Recent content in {} on {}", name, meta.site_name);
    let logical_page = format!("/tags/{slug}/");
    let logical_feed = format!("/tags/{slug}/feed.rss");
    feed_inner(
        &state,
        &meta,
        Some(slug.as_str()),
        &logical_page,
        &logical_feed,
        title,
        description,
    )
    .await
}

async fn feed_inner(
    state: &AppState,
    meta: &TemplateMeta,
    tag_slug: Option<&str>,
    logical_page: &str,
    logical_feed: &str,
    title: String,
    description: String,
) -> Result<Response, SiteError> {
    let posts = load_feed_posts(&state.db_pool, &meta.language, tag_slug).await?;
    let base = base_url(state).trim_end_matches('/');
    let feed_link = format!("{}{}", base, localized_path(&meta.language, logical_page));
    let self_link = format!("{}{}", base, localized_path(&meta.language, logical_feed));
    let read_more = meta.fluent("read-more");
    let items: Vec<FeedItemView> = posts
        .into_iter()
        .map(|post| {
            let link = format!(
                "{}{}",
                base,
                localized_path(
                    &meta.language,
                    &post_logical_path(post.published_date, &post.slug)
                )
            );
            let description = feed_item_description(&post.summary_html, &link, &read_more);
            FeedItemView {
                title: post.title,
                link: link.clone(),
                guid: link,
                pub_date: post.published_at.format(&Rfc2822).unwrap_or_default(),
                description,
                categories: post.tags,
            }
        })
        .collect();
    let last_build_date = items
        .first()
        .map(|item| item.pub_date.clone())
        .unwrap_or_else(|| {
            OffsetDateTime::now_utc()
                .format(&Rfc2822)
                .unwrap_or_default()
        });
    let template = FeedTemplate {
        feed_title: title,
        feed_description: description,
        feed_link,
        self_link,
        language: meta.language.clone(),
        last_build_date,
        items,
    };
    let body = template
        .render()
        .map_err(|error| SiteError::Internal(format!("feed render error: {error}")))?;
    let response = Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, "application/rss+xml; charset=utf-8")
        .body(lahak::axum::body::Body::from(body))
        .map_err(|error| SiteError::Internal(format!("feed response error: {error}")))?;
    Ok(response)
}

// ---------------------------------------------------------------------------
// Sitemap, robots, redirects
// ---------------------------------------------------------------------------

/// Render `/sitemap.xml`.
pub async fn sitemap(State(state): State<AppState>) -> Response {
    let result = sitemap_inner(state).await;
    match result {
        Ok(body) => Response::builder()
            .status(StatusCode::OK)
            .header(header::CONTENT_TYPE, "application/xml; charset=utf-8")
            .body(lahak::axum::body::Body::from(body))
            .unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response()),
        Err(error) => site_result::<()>(Err(error)),
    }
}

async fn sitemap_inner(state: AppState) -> Result<String, SiteError> {
    let base = base_url(&state).trim_end_matches('/').to_owned();
    let mut urls = Vec::new();

    // Pages and special routes.
    let page_rows: Vec<(String, String, String, OffsetDateTime)> = sqlx::query_as(
        "SELECT p.slug, p.kind, pt.language, p.updated_at
         FROM pages p JOIN page_translations pt ON pt.page_id = p.id
         ORDER BY p.id, pt.language",
    )
    .fetch_all(&state.db_pool)
    .await
    .map_err(|error| format!("database error loading sitemap pages: {error}"))?;
    let mut pages: BTreeMap<String, (String, OffsetDateTime, Vec<String>)> = BTreeMap::new();
    for (slug, kind, language, updated_at) in page_rows {
        let entry = pages
            .entry(slug)
            .or_insert_with(|| (kind, updated_at, Vec::new()));
        if updated_at > entry.1 {
            entry.1 = updated_at;
        }
        if !entry.2.contains(&language) {
            entry.2.push(language);
        }
    }
    let mut posts_index_languages: Vec<String> = Vec::new();
    for (slug, (kind, updated_at, languages)) in pages {
        if kind == "posts_index" {
            posts_index_languages = languages.clone();
        }
        let logical = match kind.as_str() {
            "home" => "/".to_owned(),
            "posts_index" => "/posts/".to_owned(),
            "tags_index" => "/tags/".to_owned(),
            "talks" => "/talks/".to_owned(),
            _ => format!("/{slug}/"),
        };
        push_sitemap_urls(
            &mut urls,
            &base,
            &language_path_map(&languages, &logical),
            Some(iso_timestamp(updated_at)),
        );
    }

    // Paginated post listing pages.
    let post_counts: Vec<(String, i64, OffsetDateTime)> = sqlx::query_as(
        "SELECT pt.language, COUNT(*), MAX(p.updated_at)
         FROM posts p
         JOIN post_translations pt ON pt.post_id = p.id
         WHERE NOT p.is_draft
         GROUP BY pt.language",
    )
    .fetch_all(&state.db_pool)
    .await
    .map_err(|error| format!("database error loading sitemap post counts: {error}"))?;
    let post_counts: HashMap<String, (u32, OffsetDateTime)> = post_counts
        .into_iter()
        .map(|(language, count, updated_at)| (language, (total_pages_for(count), updated_at)))
        .collect();
    let max_pages = post_counts
        .values()
        .map(|(pages, _)| *pages)
        .max()
        .unwrap_or(1);
    for page_number in 2..=max_pages {
        let mut page_languages = Vec::new();
        let mut lastmod: Option<OffsetDateTime> = None;
        for language in &posts_index_languages {
            if let Some((pages, updated_at)) = post_counts.get(language) {
                if *pages >= page_number {
                    page_languages.push(language.clone());
                    lastmod = Some(match lastmod {
                        Some(current) if current >= *updated_at => current,
                        _ => *updated_at,
                    });
                }
            }
        }
        if page_languages.is_empty() {
            continue;
        }
        let logical = format!("/posts/page/{page_number}/");
        push_sitemap_urls(
            &mut urls,
            &base,
            &language_path_map(&page_languages, &logical),
            lastmod.map(iso_timestamp),
        );
    }

    // Tags, limited to languages that actually have published posts.
    let tag_rows: Vec<(String, String, OffsetDateTime)> = sqlx::query_as(
        "SELECT t.slug, pt.language, MAX(GREATEST(p.updated_at, t.updated_at))
         FROM tags t
         JOIN post_tags ptg ON ptg.tag_id = t.id
         JOIN posts p ON p.id = ptg.post_id AND NOT p.is_draft
         JOIN post_translations pt ON pt.post_id = p.id
         GROUP BY t.slug, pt.language
         ORDER BY t.slug, pt.language",
    )
    .fetch_all(&state.db_pool)
    .await
    .map_err(|error| format!("database error loading sitemap tags: {error}"))?;
    let mut tags: BTreeMap<String, (OffsetDateTime, Vec<String>)> = BTreeMap::new();
    for (slug, language, updated_at) in tag_rows {
        let entry = tags.entry(slug).or_insert_with(|| (updated_at, Vec::new()));
        if updated_at > entry.0 {
            entry.0 = updated_at;
        }
        if !entry.1.contains(&language) {
            entry.1.push(language);
        }
    }
    for (slug, (updated_at, languages)) in tags {
        let logical = format!("/tags/{slug}/");
        push_sitemap_urls(
            &mut urls,
            &base,
            &language_path_map(&languages, &logical),
            Some(iso_timestamp(updated_at)),
        );
    }

    // Posts.
    let post_rows: Vec<(String, Date, OffsetDateTime, String)> = sqlx::query_as(
        "SELECT p.slug, p.published_date, p.updated_at, pt.language
         FROM posts p JOIN post_translations pt ON pt.post_id = p.id
         WHERE NOT p.is_draft
         ORDER BY p.published_date DESC, p.id DESC",
    )
    .fetch_all(&state.db_pool)
    .await
    .map_err(|error| format!("database error loading sitemap posts: {error}"))?;
    let mut posts: BTreeMap<String, (Date, OffsetDateTime, Vec<String>)> = BTreeMap::new();
    for (slug, date, updated_at, language) in post_rows {
        let entry = posts
            .entry(slug)
            .or_insert_with(|| (date, updated_at, Vec::new()));
        if updated_at > entry.1 {
            entry.1 = updated_at;
        }
        if !entry.2.contains(&language) {
            entry.2.push(language);
        }
    }
    for (slug, (date, updated_at, languages)) in posts {
        let logical = post_logical_path(date, &slug);
        push_sitemap_urls(
            &mut urls,
            &base,
            &language_path_map(&languages, &logical),
            Some(iso_timestamp(updated_at)),
        );
    }

    let template = SitemapTemplate { urls };
    template
        .render()
        .map_err(|error| SiteError::Internal(format!("sitemap render error: {error}")))
}

fn push_sitemap_urls(
    urls: &mut Vec<SitemapUrl>,
    base: &str,
    paths: &HashMap<&'static str, String>,
    lastmod: Option<String>,
) {
    if paths.is_empty() {
        return;
    }
    let alternates: Vec<SitemapAlternate> = build_alternates(base, paths)
        .into_iter()
        .map(|link| SitemapAlternate {
            hreflang: link.hreflang,
            href: link.url,
        })
        .collect();
    for (language, logical) in paths {
        let loc = format!("{}{}", base, localized_path(language, logical));
        urls.push(SitemapUrl {
            loc,
            lastmod: lastmod.clone(),
            alternates: alternates.clone(),
        });
    }
}

/// Render `/robots.txt`.
pub async fn robots(State(state): State<AppState>) -> Response {
    let production = state.settings.application.production;
    let sitemap_url = format!("{}/sitemap.xml", base_url(&state).trim_end_matches('/'));
    let template = RobotsTemplate {
        allow: production,
        sitemap_url,
    };
    match template.render() {
        Ok(body) => Response::builder()
            .status(StatusCode::OK)
            .header(header::CONTENT_TYPE, "text/plain; charset=utf-8")
            .body(lahak::axum::body::Body::from(body))
            .unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response()),
        Err(error) => {
            lahak::tracing::error!("robots render failed: {error}");
            StatusCode::INTERNAL_SERVER_ERROR.into_response()
        }
    }
}

/// Redirect legacy `/blog.rss` to the posts feed.
pub async fn legacy_blog_rss(meta: TemplateMeta) -> Response {
    permanent_redirect(&localized_path(&meta.language, "/posts/feed.rss"))
}

/// Redirect legacy `/tag.rss` to the site feed.
pub async fn legacy_tag_rss(meta: TemplateMeta) -> Response {
    permanent_redirect(&localized_path(&meta.language, "/feed.rss"))
}

/// Redirect the legacy Hugo categories feed to the tags feed.
pub async fn legacy_categories_feed(meta: TemplateMeta) -> Response {
    permanent_redirect(&localized_path(&meta.language, "/tags/feed.rss"))
}

/// Redirect the legacy Hugo `/tags/tags/feed.rss` feed to the tags feed.
pub async fn legacy_tags_feed(meta: TemplateMeta) -> Response {
    permanent_redirect(&localized_path(&meta.language, "/tags/feed.rss"))
}

/// Redirect a legacy `/tags/<slug>/tag.rss/` feed to the current tag feed.
pub async fn legacy_tag_feed(meta: TemplateMeta, Path(slug): Path<String>) -> Response {
    permanent_redirect(&legacy_tag_feed_target(&meta.language, &slug))
}

fn legacy_tag_feed_target(language: &str, slug: &str) -> String {
    localized_path(language, &format!("/tags/{slug}/feed.rss"))
}

// ---------------------------------------------------------------------------
// Templates
// ---------------------------------------------------------------------------

#[derive(Template, TemplateResponse)]
#[template(path = "home.html", askama = lahak::askama)]
pub struct HomeTemplate {
    meta: TemplateMeta,
    chrome: Chrome,
    head: PageHead,
    body_html: String,
    recent: Vec<PostCardView>,
    recent_title: String,
    all_posts_label: String,
}

#[derive(Clone, Debug)]
pub struct PaginationLink {
    label: String,
    url: String,
    current: bool,
}

#[derive(Template, TemplateResponse)]
#[template(path = "post_list.html", askama = lahak::askama)]
pub struct PostListTemplate {
    meta: TemplateMeta,
    chrome: Chrome,
    head: PageHead,
    posts: Vec<PostCardView>,
    pages: Vec<PaginationLink>,
    prev_url: Option<String>,
    next_url: Option<String>,
    total_pages: u32,
}

#[derive(Clone, Debug)]
pub struct TranslationLink {
    language: String,
    name: String,
    title: String,
    url: String,
    direction: String,
}

#[derive(Template, TemplateResponse)]
#[template(path = "post.html", askama = lahak::askama)]
pub struct PostTemplate {
    meta: TemplateMeta,
    chrome: Chrome,
    head: PageHead,
    title: String,
    body_html: String,
    toc_html: Option<String>,
    date_display: String,
    iso_date: String,
    tags: Vec<super::content::TagLinkView>,
    translation_links: Vec<TranslationLink>,
    share_twitter_url: String,
    share_linkedin_url: String,
    disqus_shortname: String,
}

#[derive(Clone, Debug)]
pub struct TalkCardView {
    slug: String,
    title: String,
    description: String,
    url: String,
    image: String,
    image_alt: String,
}

#[derive(Template, TemplateResponse)]
#[template(path = "talks.html", askama = lahak::askama)]
pub struct TalksTemplate {
    meta: TemplateMeta,
    chrome: Chrome,
    head: PageHead,
    page: PageRecord,
    talks: Vec<TalkCardView>,
}

#[derive(Template, TemplateResponse)]
#[template(path = "page.html", askama = lahak::askama)]
pub struct PageTemplate {
    meta: TemplateMeta,
    chrome: Chrome,
    head: PageHead,
    page: PageRecord,
}

#[derive(Template, TemplateResponse)]
#[template(path = "tags_index.html", askama = lahak::askama)]
pub struct TagsIndexTemplate {
    meta: TemplateMeta,
    chrome: Chrome,
    head: PageHead,
    tags: Vec<TagCloudView>,
    body_html: String,
}

#[derive(Template, TemplateResponse)]
#[template(path = "tag.html", askama = lahak::askama)]
pub struct TagTemplate {
    meta: TemplateMeta,
    chrome: Chrome,
    head: PageHead,
    intro: String,
    posts: Vec<PostCardView>,
}

#[derive(Template, TemplateResponse)]
#[template(path = "not_found.html", askama = lahak::askama)]
pub struct NotFoundTemplate {
    meta: TemplateMeta,
    chrome: Chrome,
    head: PageHead,
    title: String,
    message: String,
    back_home: String,
}

struct FeedItemView {
    title: String,
    link: String,
    guid: String,
    pub_date: String,
    description: String,
    categories: Vec<String>,
}

#[derive(Template)]
#[template(path = "feed.xml", askama = lahak::askama)]
struct FeedTemplate {
    feed_title: String,
    feed_description: String,
    feed_link: String,
    self_link: String,
    language: String,
    last_build_date: String,
    items: Vec<FeedItemView>,
}

#[derive(Clone)]
struct SitemapAlternate {
    hreflang: String,
    href: String,
}

struct SitemapUrl {
    loc: String,
    lastmod: Option<String>,
    alternates: Vec<SitemapAlternate>,
}

#[derive(Template)]
#[template(path = "sitemap.xml", askama = lahak::askama)]
struct SitemapTemplate {
    urls: Vec<SitemapUrl>,
}

#[derive(Template)]
#[template(path = "robots.txt", askama = lahak::askama)]
struct RobotsTemplate {
    allow: bool,
    sitemap_url: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pagination_page_counts_round_up() {
        assert_eq!(total_pages_for(0), 1);
        assert_eq!(total_pages_for(9), 1);
        assert_eq!(total_pages_for(10), 2);
        assert_eq!(total_pages_for(18), 2);
        assert_eq!(total_pages_for(19), 3);
    }

    #[test]
    fn production_robots_does_not_advertise_internal_paths() {
        use lahak::askama::Template as _;

        let template = RobotsTemplate {
            allow: true,
            sitemap_url: "https://meirkriheli.com/sitemap.xml".to_owned(),
        };
        let rendered = template.render().expect("robots template renders");
        assert!(rendered.contains("User-agent: *"));
        assert!(rendered.contains("Allow: /"));
        assert!(rendered.contains("Sitemap: https://meirkriheli.com/sitemap.xml"));
        assert!(!rendered.contains("/admin"));
        assert!(!rendered.contains("/health-check"));
    }

    #[test]
    fn feed_item_description_appends_escaped_read_more_link() {
        let description = feed_item_description(
            "<p>Hello &amp; bye</p>",
            "https://meirkriheli.com/2026/12/post/",
            "read more",
        );
        assert!(description.contains("&lt;p&gt;Hello &amp;amp; bye&lt;/p&gt;"));
        assert!(description.contains(
            "&lt;p&gt;&lt;a href=&quot;https://meirkriheli.com/2026/12/post/&quot;&gt;read more&lt;/a&gt;&lt;/p&gt;"
        ));
    }

    #[test]
    fn legacy_tag_feed_targets_current_feed() {
        assert_eq!(
            legacy_tag_feed_target("he", "floss"),
            "/tags/floss/feed.rss"
        );
        assert_eq!(
            legacy_tag_feed_target("en", "floss"),
            "/en/tags/floss/feed.rss"
        );
    }

    #[test]
    fn post_date_rejects_non_numeric_path_segments() {
        assert_eq!(parse_post_date("2024", "07"), Some((2024, 7)));
        assert_eq!(parse_post_date("tags", "floss"), None);
        assert_eq!(parse_post_date("2024", "july"), None);
    }

    #[test]
    fn json_ld_escapes_html_sensitive_characters() {
        let value = lahak::serde_json::json!({"title": "</script><b>&\u{2028}"});
        let rendered = json_ld_string(&value);
        assert!(!rendered.contains('<'));
        assert!(!rendered.contains('>'));
        assert!(!rendered.contains('&'));
        assert!(!rendered.contains('\u{2028}'));
        assert!(rendered.contains("\\u003c/script\\u003e"));
    }
}
