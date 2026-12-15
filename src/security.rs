//! Production security headers tuned for Disqus comments and YouTube embeds.

use async_trait::async_trait;
use axum::extract::Request;
use axum::http::header::{HeaderMap, HeaderValue, CONTENT_SECURITY_POLICY};
use axum::http::HeaderName;
use axum::middleware::Next;
use axum::response::Response;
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
const X_ROBOTS_TAG: HeaderName = HeaderName::from_static("x-robots-tag");
pub const ADMIN_ROBOTS_TAG: &str = "noindex, nofollow";

/// Add an `X-Robots-Tag` header to admin responses so search engines do not
/// index them, without advertising the configured admin path in robots.txt.
pub fn apply_admin_noindex_headers(headers: &mut HeaderMap) {
    headers.insert(X_ROBOTS_TAG, HeaderValue::from_static(ADMIN_ROBOTS_TAG));
}

pub async fn add_admin_noindex(request: Request, next: Next) -> Response {
    let mut response = next.run(request).await;
    apply_admin_noindex_headers(response.headers_mut());
    response
}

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

    #[test]
    fn admin_noindex_header_is_set() {
        let mut headers = HeaderMap::new();
        apply_admin_noindex_headers(&mut headers);
        assert_eq!(
            headers
                .get("x-robots-tag")
                .and_then(|value| value.to_str().ok()),
            Some("noindex, nofollow")
        );
    }

    #[tokio::test]
    async fn admin_noindex_middleware_sets_header_on_responses() {
        use axum::body::Body;
        use axum::http::{Request, StatusCode};
        use axum::routing::get;
        use axum::{middleware, Router};
        use tower::ServiceExt;

        let app = Router::new()
            .route("/admin", get(|| async { "ok" }))
            .layer(middleware::from_fn(add_admin_noindex));
        let response = app
            .oneshot(
                Request::builder()
                    .uri("/admin")
                    .body(Body::empty())
                    .expect("valid request"),
            )
            .await
            .expect("middleware response");
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(
            response
                .headers()
                .get("x-robots-tag")
                .and_then(|value| value.to_str().ok()),
            Some("noindex, nofollow")
        );
    }

    #[tokio::test]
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
