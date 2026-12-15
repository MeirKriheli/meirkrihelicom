use askama::Template;
use lahak::TemplateResponse;

use lahak::core::extractors::TemplateMeta;

/// Placeholder homepage template.
#[derive(Template, TemplateResponse)]
#[template(path = "index.html")]
pub struct IndexTemplate {
    meta: TemplateMeta,
}

/// Render the homepage.
pub async fn index(meta: TemplateMeta) -> IndexTemplate {
    IndexTemplate { meta }
}
