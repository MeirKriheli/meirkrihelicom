//! Production security headers tuned for Disqus comments and YouTube embeds.

use axum::extract::Request;
use axum::http::header::{HeaderValue, CONTENT_SECURITY_POLICY};
use axum::http::HeaderName;
use axum::middleware::Next;
use axum::response::Response;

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
    use super::CONTENT_SECURITY_POLICY_VALUE;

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
