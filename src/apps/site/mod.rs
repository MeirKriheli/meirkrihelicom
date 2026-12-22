//! Main website application.

#[cfg(feature = "admin")]
pub mod admin;
pub mod cli;
pub mod content;
pub mod i18n;
pub mod markdown;
pub mod migrations;
mod routes;

pub(crate) use routes::not_found_middleware;

use std::path::{Path, PathBuf};

use lahak::axum::http::StatusCode;
use lahak::axum::routing::get;
use lahak::axum::Router;
use lahak::core::app::AppRegistration;
use lahak::core::state::AppState;
use lahak::core::urls::RouteManifest;
use lahak::tower_http::services::{ServeDir, ServeFile};

/// Embedded site CSS/JS assets served under `/static/site/`.
#[derive(lahak::rust_embed::RustEmbed, Clone)]
#[crate_path = "lahak::rust_embed"]
#[folder = "$OUT_DIR/assets/"]
pub struct SiteAssets;

fn static_root() -> PathBuf {
    std::env::var("SITE_STATIC_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from("static"))
}

fn static_media_router(root: &Path) -> Router<AppState> {
    Router::new()
        .nest_service("/img", ServeDir::new(root.join("img")))
        .nest_service("/font", ServeDir::new(root.join("font")))
        .route_service("/talks/{*path}", ServeDir::new(root))
        .route_service(
            "/favicon.ico",
            ServeFile::new(root.join("favicon.ico")),
        )
}

/// Register the website application.
pub fn register() -> AppRegistration {
    let static_root = static_root();
    let router = Router::<AppState>::new()
        .route("/", get(routes::home))
        .route("/posts/", get(routes::post_list))
        .route("/posts/page/{page}/", get(routes::post_page))
        .route("/{year}/{month}/{slug}/", get(routes::post_detail))
        .route("/tags/", get(routes::tags_index))
        .route("/tags/feed.rss", get(routes::tags_feed))
        .route("/tags/{slug}/", get(routes::tag_detail))
        .route("/tags/tags/feed.rss", get(routes::legacy_tags_feed))
        .route("/tags/{slug}/feed.rss", get(routes::tag_feed))
        .route("/tags/{slug}/tag.rss", get(routes::legacy_tag_feed))
        .route("/tags/{slug}/tag.rss/", get(routes::legacy_tag_feed))
        .route("/categories/feed.rss", get(routes::legacy_categories_feed))
        .route("/talks/", get(routes::talks_page))
        .route("/{slug}/", get(routes::page_detail))
        .route("/feed.rss", get(routes::feed))
        .route("/posts/feed.rss", get(routes::posts_feed))
        .route("/sitemap.xml", get(routes::sitemap))
        .route("/robots.txt", get(routes::robots))
        .route("/blog.rss", get(routes::legacy_blog_rss))
        .route("/tag.rss", get(routes::legacy_tag_rss))
        .route("/health-check", get(health_check))
        .merge(static_media_router(&static_root));

    let manifest = RouteManifest::new()
        .route("home", "/")
        .route("post_list", "/posts/")
        .route("post_page", "/posts/page/{page}/")
        .route("post_detail", "/{year}/{month}/{slug}/")
        .route("tags_index", "/tags/")
        .route("tags_feed", "/tags/feed.rss")
        .route("tag_detail", "/tags/{slug}/")
        .route("legacy_tags_feed", "/tags/tags/feed.rss")
        .route("tag_feed", "/tags/{slug}/feed.rss")
        .route("legacy_tag_feed", "/tags/{slug}/tag.rss")
        .route("legacy_tag_feed_slash", "/tags/{slug}/tag.rss/")
        .route("legacy_categories_feed", "/categories/feed.rss")
        .route("talks", "/talks/")
        .route("page_detail", "/{slug}/")
        .route("feed", "/feed.rss")
        .route("posts_feed", "/posts/feed.rss")
        .route("sitemap", "/sitemap.xml")
        .route("robots", "/robots.txt")
        .route("legacy_blog_rss", "/blog.rss")
        .route("legacy_tag_rss", "/tag.rss")
        .unnamed("/health-check")
        .unnamed("/img/{*path}")
        .unnamed("/font/{*path}")
        .route("talk_file", "/talks/{*path}")
        .unnamed("/favicon.ico");

    let registration = AppRegistration::new("site", "", router)
        .with_url_routes(manifest)
        .with_migrations(migrations::SITE_MIGRATIONS)
        .with_cli(cli::get_commands(), cli::SiteCliHandler)
        .with_translations(&*i18n::LOCALES)
        .with_static_assets::<SiteAssets>()
        .with_model_permissions(["post", "page", "tag", "talk"])
        .with_check(crate::security::DefaultAdminUrlCheck);

    #[cfg(feature = "admin")]
    let registration = registration
        .with_admin_module(lahak::admin::crud::<admin::posts::PostAdmin>())
        .with_admin_module(lahak::admin::crud::<admin::pages::PageAdmin>())
        .with_admin_module(lahak::admin::crud::<admin::tags::TagAdmin>())
        .with_admin_module(lahak::admin::crud::<admin::talks::TalkAdmin>());

    registration
}

async fn health_check() -> StatusCode {
    StatusCode::OK
}
