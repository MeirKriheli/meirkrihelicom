use std::borrow::Cow;
use std::collections::HashSet;
use std::sync::LazyLock;

use ammonia::{Builder, UrlRelative};
use pulldown_cmark::{CodeBlockKind, Event, Options, Parser, Tag, TagEnd};
use regex::Regex;
use syntect::highlighting::ThemeSet;
use syntect::html::{ClassStyle, ClassedHTMLGenerator};
use syntect::parsing::SyntaxSet;
use syntect::util::LinesWithEndings;

/// Result of rendering one Markdown document.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RenderedMarkdown {
    /// Rendered and sanitized HTML.
    pub html: String,
    /// Optional table of contents HTML when headings exist.
    pub toc_html: Option<String>,
}

struct SyntaxAssets {
    syntaxes: SyntaxSet,
    theme_css: String,
}

static SYNTAX_ASSETS: LazyLock<SyntaxAssets> = LazyLock::new(|| {
    let syntaxes = SyntaxSet::load_defaults_newlines();
    let themes = ThemeSet::load_defaults();
    let theme = themes
        .themes
        .get("Solarized (dark)")
        .or_else(|| themes.themes.values().next())
        .expect("syntect ships with default themes");
    let theme_css = syntect::html::css_for_theme_with_class_style(
        theme,
        ClassStyle::SpacedPrefixed { prefix: "tok-" },
    )
    .unwrap_or_default();
    SyntaxAssets { syntaxes, theme_css }
});

/// Return the CSS for syntax highlighting classes emitted by [`render_markdown`].
pub fn syntax_highlight_css() -> &'static str {
    &SYNTAX_ASSETS.theme_css
}

/// Render Markdown to sanitized HTML and an optional table of contents.
pub fn render_markdown(source: &str) -> RenderedMarkdown {
    let options = Options::ENABLE_TABLES
        | Options::ENABLE_STRIKETHROUGH
        | Options::ENABLE_TASKLISTS
        | Options::ENABLE_SMART_PUNCTUATION
        | Options::ENABLE_FOOTNOTES;
    let parser = Parser::new_ext(source, options);
    let mut html = String::new();
    let mut pending: Vec<Event<'_>> = Vec::new();
    let mut in_code = false;
    let mut code_language = String::new();
    let mut code_buffer = String::new();

    for event in parser {
        if in_code {
            match event {
                Event::Text(text) => code_buffer.push_str(&text),
                Event::End(TagEnd::CodeBlock) => {
                    html.push_str(&render_code_block(&code_language, &code_buffer));
                    code_buffer.clear();
                    code_language.clear();
                    in_code = false;
                }
                _ => {}
            }
            continue;
        }

        match event {
            Event::Start(Tag::CodeBlock(kind)) => {
                if !pending.is_empty() {
                    pulldown_cmark::html::push_html(&mut html, pending.drain(..));
                }
                code_language = match kind {
                    CodeBlockKind::Fenced(info) => info
                        .split_whitespace()
                        .next()
                        .unwrap_or_default()
                        .to_owned(),
                    CodeBlockKind::Indented => String::new(),
                };
                in_code = true;
            }
            other => pending.push(other),
        }
    }
    if !pending.is_empty() {
        pulldown_cmark::html::push_html(&mut html, pending.drain(..));
    }

    let (with_heading_ids, headings) = add_heading_ids(&html);
    let toc_html = render_toc(&headings);
    let sanitized = sanitize_content(&with_heading_ids);

    RenderedMarkdown {
        html: sanitized,
        toc_html,
    }
}

fn render_code_block(language: &str, code: &str) -> String {
    let assets = &*SYNTAX_ASSETS;
    let token = alias_language(language);
    let syntax = assets
        .syntaxes
        .find_syntax_by_token(token)
        .unwrap_or_else(|| assets.syntaxes.find_syntax_plain_text());
    let mut generator = ClassedHTMLGenerator::new_with_class_style(
        syntax,
        &assets.syntaxes,
        ClassStyle::SpacedPrefixed { prefix: "tok-" },
    );
    for line in LinesWithEndings::from(code) {
        let _ = generator.parse_html_for_line_which_includes_newline(line);
    }
    let highlighted = generator.finalize();
    let language_class = if language.is_empty() {
        String::new()
    } else {
        format!(
            " class=\"language-{}\"",
            escape_attr(&sanitize_language(label_language(language)))
        )
    };
    format!(
        "<div class=\"highlight\"><pre><code{language_class}>{highlighted}</code></pre></div>"
    )
}

fn alias_language(language: &str) -> &str {
    match language.to_ascii_lowercase().as_str() {
        "py" | "python" => "python",
        "bash" | "shell" | "sh" => "bash",
        "sass" | "scss" => "sass",
        "css" => "css",
        "ini" => "ini",
        _ => language,
    }
}

fn label_language(language: &str) -> &str {
    match language.to_ascii_lowercase().as_str() {
        "py" => "python",
        "sh" | "shell" => "bash",
        other => {
            // Return a static-ish fallback; callers sanitize it.
            match other {
                "python" => "python",
                "bash" => "bash",
                "sass" => "sass",
                "scss" => "scss",
                "css" => "css",
                "ini" => "ini",
                _ => language,
            }
        }
    }
}

fn sanitize_language(language: &str) -> String {
    language
        .chars()
        .filter(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '+' | '#' | '-' | '_'))
        .take(32)
        .collect()
}

fn escape_attr(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('"', "&quot;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

#[derive(Debug, Clone)]
struct HeadingInfo {
    level: u8,
    id: String,
    text: String,
}

fn add_heading_ids(html: &str) -> (String, Vec<HeadingInfo>) {
    static HEADING_RE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?s)<h([1-6])>(.*?)</h([1-6])>").expect("valid heading regex")
    });
    static TAG_RE: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"(?s)<[^>]+>").expect("valid tag regex"));

    let mut headings = Vec::new();
    let mut used_ids: HashSet<String> = HashSet::new();
    let mut result = String::with_capacity(html.len() + 64);
    let mut last = 0usize;

    for caps in HEADING_RE.captures_iter(html) {
        let full = caps.get(0).expect("full match");
        let level = caps
            .get(1)
            .and_then(|m| m.as_str().parse::<u8>().ok())
            .unwrap_or(1);
        let inner = caps.get(2).map(|m| m.as_str()).unwrap_or_default();
        let plain = TAG_RE.replace_all(inner, "");
        let text = decode_basic_entities(plain.trim());
        let base = heading_slug(&text);
        let id = unique_id(&base, &mut used_ids);

        result.push_str(&html[last..full.start()]);
        result.push_str(&format!("<h{level} id=\"{}\">", escape_attr(&id)));
        result.push_str(inner);
        result.push_str(&format!("</h{level}>"));
        last = full.end();

        headings.push(HeadingInfo {
            level,
            id,
            text,
        });
    }
    result.push_str(&html[last..]);

    (result, headings)
}

fn unique_id(base: &str, used: &mut HashSet<String>) -> String {
    let base = if base.is_empty() { "section" } else { base };
    if used.insert(base.to_owned()) {
        return base.to_owned();
    }
    let mut counter = 1;
    loop {
        let candidate = format!("{base}-{counter}");
        if used.insert(candidate.clone()) {
            return candidate;
        }
        counter += 1;
    }
}

fn heading_slug(text: &str) -> String {
    let mut slug = String::new();
    let mut last_dash = true;
    for ch in text.chars().flat_map(char::to_lowercase) {
        if ch.is_alphanumeric() || ch == '_' {
            slug.push(ch);
            last_dash = false;
        } else if !last_dash {
            slug.push('-');
            last_dash = true;
        }
    }
    slug.trim_matches('-').to_owned()
}

fn render_toc(headings: &[HeadingInfo]) -> Option<String> {
    if headings.is_empty() {
        return None;
    }
    let mut toc = String::from("<ul class=\"toc\">");
    for heading in headings {
        toc.push_str(&format!(
            "<li class=\"toc-level-{}\"><a href=\"#{}\">{}</a></li>",
            heading.level,
            escape_attr(&heading.id),
            escape_html(&heading.text)
        ));
    }
    toc.push_str("</ul>");
    Some(toc)
}

/// Render a summary (front matter summary or small inline Markdown) to sanitized HTML.
pub fn render_summary(source: &str) -> String {
    let rendered = render_markdown(source);
    let html = rendered.html.trim();
    // Front matter summaries are usually a single paragraph.
    if let Some(inner) = html
        .strip_prefix("<p>")
        .and_then(|value| value.strip_suffix("</p>"))
    {
        if !inner.contains("</p>") {
            return inner.to_owned();
        }
    }
    html.to_owned()
}

/// Extract the first image source from rendered HTML.
pub fn first_image_src(html: &str) -> Option<String> {
    static IMG_RE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r#"(?is)<img\b[^>]*\bsrc\s*=\s*(?:"([^"]+)"|'([^']+)')"#)
            .expect("valid img regex")
    });
    let caps = IMG_RE.captures(html)?;
    let src = caps
        .get(1)
        .or_else(|| caps.get(2))
        .map(|matched| matched.as_str().trim())?;
    if src.is_empty() {
        None
    } else {
        Some(decode_basic_entities(src))
    }
}

/// Strip HTML tags and decode common entities for meta descriptions.
pub fn html_to_text(html: &str) -> String {
    static TAG_RE: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"(?s)<[^>]+>").expect("valid tag regex"));
    let without_tags = TAG_RE.replace_all(html, "");
    decode_basic_entities(without_tags.trim())
}

fn decode_basic_entities(value: &str) -> String {
    value
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&apos;", "'")
        .replace("&rsquo;", "’")
        .replace("&lsquo;", "‘")
        .replace("&ldquo;", "“")
        .replace("&rdquo;", "”")
        .replace("&ndash;", "–")
        .replace("&mdash;", "—")
        .replace("&nbsp;", " ")
}

fn escape_html(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

/// Sanitize rendered content with a strict allowlist.
pub fn sanitize_content(html: &str) -> String {
    let mut builder = Builder::default();

    builder
        .add_tags(&["iframe"])
        .add_tag_attributes(
            "iframe",
            &[
                "src",
                "title",
                "allow",
                "allowfullscreen",
                "loading",
                "referrerpolicy",
                "width",
                "height",
            ],
        )
        .add_tag_attributes("h1", &["id"])
        .add_tag_attributes("h2", &["id"])
        .add_tag_attributes("h3", &["id"])
        .add_tag_attributes("h4", &["id"])
        .add_tag_attributes("h5", &["id"])
        .add_tag_attributes("h6", &["id"])
        .add_generic_attributes(&["class"])
        .url_relative(UrlRelative::PassThrough)
        .link_rel(Some("noopener noreferrer"))
        .url_schemes(HashSet::from(["http", "https", "mailto"]))
        .clean_content_tags(HashSet::from([
            "script", "style", "object", "embed", "form", "input", "textarea", "select",
            "button", "noscript", "template", "svg", "math",
        ]))
        .attribute_filter(|element, attribute, value| {
            match (element, attribute) {
                ("iframe", "src") => {
                    if is_allowed_youtube_embed(value) {
                        Some(Cow::Borrowed(value))
                    } else {
                        None
                    }
                }
                ("iframe", "allowfullscreen") | ("iframe", "loading") | ("iframe", "title") => {
                    Some(Cow::Borrowed(value))
                }
                (_, "class") => {
                    if class_list_allowed(value) {
                        Some(Cow::Borrowed(value))
                    } else {
                        None
                    }
                }
                _ => Some(Cow::Borrowed(value)),
            }
        });

    builder.clean(html).to_string()
}

fn is_allowed_youtube_embed(src: &str) -> bool {
    let Some(rest) = src
        .strip_prefix("https://www.youtube.com/embed/")
        .or_else(|| src.strip_prefix("https://www.youtube-nocookie.com/embed/"))
    else {
        return false;
    };
    let id = rest.split(['?', '&']).next().unwrap_or_default();
    !id.is_empty()
        && id.len() <= 32
        && !id.contains('/')
        && id
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || ch == '-' || ch == '_')
}

fn class_list_allowed(value: &str) -> bool {
    const EXACT_ALLOWED: &[&str] = &[
        "highlight",
        "talk-grid",
        "talk-card",
        "image-grid",
        "video-embed",
        "toc",
    ];
    value.split_whitespace().all(|class_name| {
        EXACT_ALLOWED.contains(&class_name)
            || class_name.starts_with("tok-")
            || class_name.starts_with("language-")
            || class_name.starts_with("toc-level-")
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renders_markdown_and_heading_ids() {
        let rendered = render_markdown("# Hello world\n\nSome **bold** text.\n\n## Next");
        assert!(rendered.html.contains("<h1 id=\"hello-world\">Hello world</h1>"));
        assert!(rendered.html.contains("<strong>bold</strong>"));
        assert!(rendered.html.contains("<h2 id=\"next\">Next</h2>"));
        let toc = rendered.toc_html.expect("toc exists");
        assert!(toc.contains("href=\"#hello-world\""));
        assert!(toc.contains("href=\"#next\""));
    }

    #[test]
    fn highlights_fenced_code_without_inline_styles() {
        let rendered = render_markdown("```python\ndef add(a, b):\n    return a + b\n```");
        assert!(rendered.html.contains("class=\"highlight\""));
        assert!(rendered.html.contains("class=\"language-python\""));
        assert!(rendered.html.contains("tok-"));
        assert!(!rendered.html.contains("style="));
    }

    #[test]
    fn sanitizes_dangerous_html() {
        let input = "<script>alert(1)</script><p onclick=\"evil()\">safe</p><a href=\"javascript:alert(1)\">bad</a><img src=\"/img/x.png\" onerror=\"evil()\"><iframe src=\"https://evil.example/embed/x\"></iframe><span style=\"color:red\">x</span>";
        let cleaned = sanitize_content(input);
        assert!(!cleaned.contains("script"), "{cleaned}");
        assert!(!cleaned.contains("onclick"), "{cleaned}");
        assert!(!cleaned.contains("javascript:"), "{cleaned}");
        assert!(!cleaned.contains("onerror"), "{cleaned}");
        assert!(!cleaned.contains("evil.example"), "{cleaned}");
        assert!(!cleaned.contains("style"), "{cleaned}");
        assert!(cleaned.contains("safe"), "{cleaned}");
        assert!(cleaned.contains("src=\"/img/x.png\""), "{cleaned}");
    }

    #[test]
    fn allows_youtube_iframes_only() {
        let allowed = sanitize_content(
            "<iframe src=\"https://www.youtube.com/embed/bgV39DlmZ2U\" title=\"YouTube video\" allowfullscreen></iframe>",
        );
        assert!(allowed.contains("https://www.youtube.com/embed/bgV39DlmZ2U"));
        assert!(allowed.contains("allowfullscreen"));
        let disallowed = sanitize_content(
            "<iframe src=\"https://www.youtube.com/embed/abc/../../evil\"></iframe>",
        );
        assert!(!disallowed.contains("src="), "{disallowed}");
        assert!(!disallowed.contains("evil"), "{disallowed}");
    }

    #[test]
    fn preserves_allowed_classes_and_removes_untrusted_ones() {
        let cleaned = sanitize_content(
            "<div class=\"highlight\"><code class=\"language-python\"><span class=\"tok-k\">def</span></code></div><p class=\"evil-class\">x</p>",
        );
        assert!(cleaned.contains("class=\"highlight\""), "{cleaned}");
        assert!(cleaned.contains("class=\"language-python\""), "{cleaned}");
        assert!(cleaned.contains("class=\"tok-k\""), "{cleaned}");
        assert!(!cleaned.contains("evil-class"), "{cleaned}");
    }

    #[test]
    fn extracts_first_image_source() {
        let html = "<p>intro</p><img src=\"/img/a.png\" alt=\"A\"><img src='/img/b.png'>";
        assert_eq!(first_image_src(html).as_deref(), Some("/img/a.png"));
        assert_eq!(
            first_image_src("<img alt=\"x\" src=\"/img/c.png?x=1&amp;y=2\">").as_deref(),
            Some("/img/c.png?x=1&y=2")
        );
        assert_eq!(first_image_src("<p>no images</p>"), None);
    }

    #[test]
    fn summary_is_inline_and_text_is_plain() {
        let summary = render_summary("Released with <code>uv</code> and **tests**.");
        assert!(!summary.starts_with("<p>"), "{summary}");
        assert!(summary.contains("<strong>tests</strong>"));
        assert_eq!(html_to_text("<p>Hello &amp; <code>world</code></p>"), "Hello & world");
    }
}
