//! Production security headers tuned for Disqus comments and YouTube embeds.

use lahak::async_trait;
use lahak::axum::extract::Request;
use lahak::axum::http::header::{HeaderValue, CONTENT_SECURITY_POLICY};
use lahak::axum::http::HeaderName;
use lahak::axum::middleware::Next;
use lahak::axum::response::Response;
use lahak::core::checks::{Check, CheckContext, CheckLevel, CheckMessage};

/// Content Security Policy used in production.
///
/// The site itself only loads same-origin scripts and styles. The additional
/// origins are limited to Disqus (comments) and YouTube (embedded videos).
/// Inline styles are allowed only because Disqus injects presentation styles
/// into its own container; scripts remain restricted to explicit origins.
pub const CONTENT_SECURITY_POLICY_VALUE: &str = concat!(
    "default-src 'self'; ",
    "base-uri 'self'; ",
    "form-action 'self'; ",
    "object-src 'none'; ",
    "frame-ancestors 'none'; ",
    "upgrade-insecure-requests; ",
    "script-src 'self' https://disqus.com https://*.disqus.com https://*.disquscdn.com; ",
    "style-src 'self' 'unsafe-inline'; ",
    "img-src 'self' data: https://disqus.com https://*.disqus.com https://*.disquscdn.com https://referrer.disqus.com; ",
    "font-src 'self' data:; ",
    "connect-src 'self' https://disqus.com https://*.disqus.com https://*.disquscdn.com; ",
    "frame-src https://disqus.com https://*.disqus.com https://www.youtube.com https://www.youtube-nocookie.com; ",
    "media-src 'self'; ",
    "manifest-src 'self'"
);

const CROSS_ORIGIN_EMBEDDER_POLICY: HeaderName =
    HeaderName::from_static("cross-origin-embedder-policy");

/// Warn when a production deployment keeps the well-known `/admin` path.
pub struct DefaultAdminUrlCheck;

#[async_trait]
impl Check for DefaultAdminUrlCheck {
    fn tags(&self) -> &'static [&'static str] {
        &["security", "deploy"]
    }

    fn deploy_only(&self) -> bool {
        true
    }

    async fn run(&self, context: &CheckContext<'_>) -> Vec<CheckMessage> {
        let app = &context.settings.application;
        if app.production && app.admin_url.trim_end_matches('/') == "/admin" {
            vec![CheckMessage::new(
                CheckLevel::Warning,
                "site.security.W001",
                "admin_url uses the default `/admin` path",
            )
            .hint(
                "Configure a non-default admin_url or restrict /admin at the reverse proxy; silence site.security.W001 if intentional.",
            )]
        } else {
            Vec::new()
        }
    }
}

/// Replace Lahak's default strict CSP with the site policy and remove COEP,
/// which would otherwise block Disqus and YouTube's cross-origin embeds.
pub async fn apply_security_headers(request: Request, next: Next) -> Response {
    let mut response = next.run(request).await;
    let headers = response.headers_mut();
    headers.insert(
        CONTENT_SECURITY_POLICY,
        HeaderValue::from_static(CONTENT_SECURITY_POLICY_VALUE),
    );
    headers.remove(CROSS_ORIGIN_EMBEDDER_POLICY);
    response
}

#[cfg(test)]
mod tests {
    use super::*;
    use lahak::core::configuration::Settings;

    #[lahak::tokio::test(crate = "lahak::tokio")]
    async fn default_admin_url_check_warns_only_for_production_default_path() {
        let mut settings = Settings::default();
        settings.application.production = true;
        settings.application.admin_url = "/admin".to_owned();
        let registrations = Vec::new();
        let context = CheckContext {
            settings: &settings,
            registrations: &registrations,
            database: None,
        };
        let messages = DefaultAdminUrlCheck.run(&context).await;
        assert_eq!(messages.len(), 1);
        assert_eq!(messages[0].id, "site.security.W001");

        settings.application.admin_url = "/secret-console".to_owned();
        let context = CheckContext {
            settings: &settings,
            registrations: &registrations,
            database: None,
        };
        assert!(DefaultAdminUrlCheck.run(&context).await.is_empty());
    }

    #[test]
    fn policy_keeps_required_directives_and_allows_expected_embeds() {
        for directive in [
            "default-src 'self'",
            "base-uri 'self'",
            "form-action 'self'",
            "object-src 'none'",
            "frame-ancestors 'none'",
            "https://*.disqus.com",
            "https://www.youtube.com",
            "script-src 'self'",
        ] {
            assert!(
                CONTENT_SECURITY_POLICY_VALUE.contains(directive),
                "missing directive: {directive}"
            );
        }
        assert!(!CONTENT_SECURITY_POLICY_VALUE.contains("script-src 'self' 'unsafe-inline'"));
    }
}
