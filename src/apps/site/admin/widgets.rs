//! Custom admin form widgets.

use lahak::askama::Template;
use lahak::core::extractors::TemplateMeta;
use lahak::core::forms::{Attrs, BoundField, Media, Widget};

const EDITOR_CSS_PATH: &str = "/static/site/css/admin-markdown-editor.min.css";
const EDITOR_JS_PATH: &str = "/static/site/js/admin-markdown-editor.js";

/// Markdown editor backed by CodeMirror 6.
///
/// Renders a regular `<textarea>` so the form keeps working without
/// JavaScript, then enhances it client-side using a self-hosted asset bundle.
/// The `dir` and `lang` attributes (for example `rtl`/`he` or `ltr`/`en`) are
/// passed to the editor and preview panes.
#[derive(Clone, Debug)]
pub struct MarkdownEditor {
    attrs: Attrs,
    rows: Option<u32>,
}

impl Default for MarkdownEditor {
    fn default() -> Self {
        Self {
            attrs: Attrs::new(),
            rows: Some(18),
        }
    }
}

impl MarkdownEditor {
    /// Create a Markdown editor widget.
    pub fn new() -> Self {
        Self::default()
    }

    /// Set the visible number of rows for the fallback textarea and editor.
    pub fn rows(mut self, rows: u32) -> Self {
        self.rows = Some(rows);
        self
    }

    /// Add or replace one HTML attribute on the textarea.
    pub fn attr(mut self, name: impl Into<String>, value: impl Into<String>) -> Self {
        self.attrs.set(name, value);
        self
    }

    /// Add or replace several HTML attributes on the textarea.
    pub fn attrs<I, K, V>(mut self, attrs: I) -> Self
    where
        I: IntoIterator<Item = (K, V)>,
        K: Into<String>,
        V: Into<String>,
    {
        self.attrs.extend(attrs);
        self
    }
}

impl Widget for MarkdownEditor {
    fn name(&self) -> &'static str {
        "MarkdownEditor"
    }

    fn render_control(&self, field: &BoundField<'_>, _meta: &TemplateMeta) -> String {
        render_editor(field, &self.attrs, self.rows)
    }

    fn media(&self) -> Media {
        Media::new()
            .with_css(EDITOR_CSS_PATH)
            .with_js(EDITOR_JS_PATH)
    }
}

fn render_editor(field: &BoundField<'_>, attrs: &Attrs, rows: Option<u32>) -> String {
    let direction = attrs
        .get("dir")
        .filter(|value| !value.is_empty())
        .unwrap_or("ltr")
        .to_owned();
    let lang = attrs
        .get("lang")
        .filter(|value| !value.is_empty())
        .map(str::to_owned);

    MarkdownEditorTemplate {
        field,
        attrs,
        rows,
        direction,
        lang,
    }
    .render()
    .expect("markdown editor widget template")
}

#[derive(Template)]
#[template(path = "admin/markdown_editor.html", askama = lahak::askama)]
struct MarkdownEditorTemplate<'a> {
    field: &'a BoundField<'a>,
    attrs: &'a Attrs,
    rows: Option<u32>,
    direction: String,
    lang: Option<String>,
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;

    fn test_field(widget: impl Widget + 'static) -> BoundField<'static> {
        BoundField {
            widget: Arc::new(widget),
            id: "id_body_he".to_owned(),
            name: "body_he".to_owned(),
            label: "Body (Hebrew)".to_owned(),
            help_text: None,
            value: "שלום <script>alert(1)</script> & \"quotes\"".to_owned(),
            checked: false,
            required: true,
            disabled: false,
            readonly: false,
            options: Vec::new(),
            selected_values: Vec::new(),
            errors: None,
        }
    }

    #[test]
    fn renders_fallback_textarea_with_direction_and_escaped_value() {
        let mut attrs = Attrs::new();
        attrs.set("dir", "rtl");
        attrs.set("lang", "he");
        let field = test_field(
            MarkdownEditor::new()
                .rows(12)
                .attr("dir", "rtl")
                .attr("lang", "he"),
        );
        let html = render_editor(&field, &attrs, Some(12));

        assert!(html.contains("data-markdown-editor"));
        assert!(html.contains("data-direction=\"rtl\""));
        assert!(html.contains("dir=\"rtl\""));
        assert!(html.contains("data-lang=\"he\""));
        assert!(html.contains("lang=\"he\""));
        assert!(html.contains("rows=\"12\""));
        assert!(html.contains("required"));
        assert!(html.contains("id=\"id_body_he\""));
        assert!(html.contains("name=\"body_he\""));
        assert!(html.contains("&#60;script&#62;alert(1)&#60;/script&#62;"));
        assert!(!html.contains("<script>alert(1)</script>"));
        assert!(html.contains("<script src=\"/static/site/js/admin-markdown-editor.js\"></script>"));
    }

    #[test]
    fn defaults_to_ltr_without_lang() {
        let field = test_field(MarkdownEditor::new());
        let html = render_editor(&field, &Attrs::new(), Some(18));

        assert!(html.contains("data-direction=\"ltr\""));
        assert!(!html.contains("data-lang="));
        assert!(!html.contains(" lang="));
    }

    #[test]
    fn media_declares_self_hosted_assets() {
        let media = MarkdownEditor::new().media();
        assert_eq!(media.css, vec![EDITOR_CSS_PATH.to_owned()]);
        assert_eq!(media.js, vec![EDITOR_JS_PATH.to_owned()]);
    }

    #[test]
    fn bundled_editor_script_loads_the_built_stylesheet() {
        let bundle = std::fs::read_to_string(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/assets/js/admin-markdown-editor.js"
        ))
        .expect("admin markdown editor bundle should exist");
        assert!(
            bundle.contains(EDITOR_CSS_PATH),
            "bundle should load {EDITOR_CSS_PATH}"
        );
    }
}
