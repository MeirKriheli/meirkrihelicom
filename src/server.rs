//! Application server assembly.
//!
//! This mirrors Lahak's default server assembly, with the admin router mounted
//! using a combined site + admin translation catalog so custom admin module
//! labels, columns, fields and sections are localized.

use std::sync::Arc;

use lahak::axum::extract::DefaultBodyLimit;
use lahak::axum::{middleware, Extension, Router};
use lahak::axum_csrf::{CsrfConfig, CsrfLayer, SameSite};
use lahak::tokio::net::TcpListener;
use lahak::tower_http::trace::{self, TraceLayer};
use lahak::tower_livereload::LiveReloadLayer;
use lahak::tower_sessions::cookie::{time::Duration, SameSite as SessionSameSite};
use lahak::tower_sessions::SessionManagerLayer;
use lahak::tower_sessions_core::Expiry;
use lahak::tower_sessions_sqlx_store::PostgresStore;
use lahak::tracing::Level;

use lahak::auth::{AuthConfig, DatabaseBackend};
use lahak::core::app::{get_routes, AppRegistration};
use lahak::core::configuration::Settings;
use lahak::core::csrf::{csrf_cookie_name, derive_csrf_fallbacks, derive_csrf_material};
use lahak::core::db::{get_db_conn, ConnOpts};
use lahak::core::http::host_validation::{validate_host, AllowedHosts};
use lahak::core::http::language_prefix::{self, LanguagePrefix};
use lahak::core::http::middleware::add_owasp_headers;
use lahak::core::http::trailing_slash::{self, TrailingSlash};
use lahak::core::state::AppState;
use lahak::core::urls::UrlRegistry;

/// Build the site application router.
pub async fn build_application(
    settings: &Settings,
    registrations: &[AppRegistration],
) -> (TcpListener, Router, PostgresStore) {
    if let Err(error) = settings.validate() {
        panic!("invalid application settings: {error}");
    }

    let mailers = lahak::core::mail::build_mailers(&settings.email)
        .unwrap_or_else(|error| panic!("could not build email mailers: {error}"));

    let db_pool = get_db_conn(&settings.database, ConnOpts::WithDB).await;
    let session_store = PostgresStore::new(db_pool.clone());
    let session_cookie_name = if settings.application.production {
        "__Host-lahak_session"
    } else {
        "lahak_session"
    };
    let session_layer = SessionManagerLayer::new(session_store.clone())
        .with_name(session_cookie_name)
        .with_secure(settings.application.production)
        .with_http_only(true)
        .with_same_site(SessionSameSite::Strict)
        .with_path("/")
        .with_expiry(Expiry::OnInactivity(Duration::days(14)));
    let auth_config = AuthConfig::single(Arc::new(DatabaseBackend::new(db_pool.clone())));

    let mut csrf_config = CsrfConfig::default()
        .with_secure(settings.application.production)
        .with_cookie_same_site(SameSite::Strict)
        .with_prefix_with_host(settings.application.production);

    if let Some(secret) = settings.application.secret_key.as_deref() {
        let material = derive_csrf_material(secret)
            .expect("validated application.secret_key must derive CSRF material");
        csrf_config = csrf_config
            .with_key(Some(material.key))
            .with_salt(material.salt);
    }

    let csrf_layer = CsrfLayer::new(csrf_config);
    let csrf_fallbacks = derive_csrf_fallbacks(
        &settings.application.secret_key_fallbacks,
        &csrf_cookie_name(settings.application.production),
    )
    .expect("validated application.secret_key_fallbacks must derive CSRF material");

    let mut template_meta_providers: Vec<Arc<dyn lahak::core::extractors::TemplateMetaProvider>> =
        Vec::new();
    if settings.i18n.enabled {
        template_meta_providers.push(Arc::new(lahak::core::i18n::I18nProvider));
    }
    template_meta_providers.extend(
        registrations
            .iter()
            .flat_map(|app| app.template_meta_providers().iter().cloned()),
    );

    let supported_languages = AppState::supported_languages(settings);
    let language_urls = Arc::new(
        lahak::core::i18n::LanguageUrlCatalog::new(&settings.i18n, &supported_languages)
            .unwrap_or_else(|error| panic!("invalid language URL configuration: {error}")),
    );
    let app_state = AppState {
        settings: settings.clone(),
        db_pool: db_pool.clone(),
        supported_languages,
        language_urls,
        template_meta_providers: Arc::new(template_meta_providers),
        mailers,
        urls: Arc::new(build_url_registry(settings, registrations)),
    };

    lahak::core::i18n::validate_language_prefixes(
        settings,
        &app_state.language_urls,
        registrations,
    )
    .unwrap_or_else(|error| panic!("invalid language URL configuration: {error}"));

    let app_routes = get_routes(registrations);
    let language_prefix = LanguagePrefix::from_routes(
        app_routes.clone(),
        app_state.clone(),
        (*app_state.language_urls).clone(),
    );
    let mut routes = lahak::core::i18n::localize_routes(app_routes, &app_state);
    if settings.i18n.enabled {
        routes = routes.merge(lahak::core::i18n::routes());
    }
    #[cfg(feature = "admin")]
    let routes = routes.merge(mount_admin(settings, registrations));

    let slash_middleware = TrailingSlash::from_routes(
        routes.clone(),
        app_state.clone(),
        settings.application.append_slash,
    );

    let not_found_state = app_state.clone();
    let mut app = Router::new()
        .merge(routes)
        .merge(lahak::core::static_assets::get_static_routes(registrations))
        .fallback(lahak::core::static_assets::serve_core_asset)
        .with_state(app_state)
        .layer(DefaultBodyLimit::max(
            settings.application.max_request_body_bytes,
        ))
        .layer(middleware::from_fn_with_state(
            slash_middleware,
            trailing_slash::redirect,
        ))
        .layer(middleware::from_fn_with_state(
            not_found_state,
            crate::apps::site::not_found_middleware,
        ))
        .layer(middleware::from_fn_with_state(
            language_prefix,
            language_prefix::redirect,
        ))
        .layer(
            TraceLayer::new_for_http()
                .make_span_with(trace::DefaultMakeSpan::new().level(Level::INFO))
                .on_response(trace::DefaultOnResponse::new().level(Level::INFO)),
        )
        .layer(middleware::from_fn_with_state(
            auth_config,
            lahak::auth::session::load_auth_session,
        ))
        .layer(session_layer)
        .layer(csrf_layer);

    if !csrf_fallbacks.is_empty() {
        app = app.layer(Extension(Arc::new(csrf_fallbacks)));
    }

    let allowed_hosts = AllowedHosts::new(&settings.application.allowed_hosts);
    if !allowed_hosts.is_empty() {
        app = app.layer(middleware::from_fn_with_state(allowed_hosts, validate_host));
    }

    if settings.application.debug && !settings.application.production {
        app = app.layer(LiveReloadLayer::new());
    }

    lahak::core::app::ensure_permissions(db_pool, registrations).await;

    if settings.application.production {
        app = app.layer(middleware::from_fn(add_owasp_headers));
    }

    let host = format!(
        "{}:{}",
        settings.application.host, settings.application.port,
    );
    let listener = TcpListener::bind(host).await.unwrap();
    (listener, app, session_store)
}

fn build_url_registry(settings: &Settings, registrations: &[AppRegistration]) -> UrlRegistry {
    #[cfg(not(feature = "admin"))]
    let _ = settings;

    let mut urls = UrlRegistry::from_registrations(registrations)
        .unwrap_or_else(|error| panic!("invalid app route manifest: {error}"));

    urls.insert_manifest("i18n", &lahak::core::i18n::route_manifest())
        .unwrap_or_else(|error| panic!("invalid i18n route manifest: {error}"));

    #[cfg(feature = "admin")]
    {
        urls.insert_manifest_at(
            "admin",
            &settings.application.admin_url,
            &lahak::admin::admin::route_manifest(registrations),
        )
        .unwrap_or_else(|error| panic!("invalid admin route manifest: {error}"));
    }

    urls
}

#[cfg(feature = "admin")]
mod admin_catalog {
    use std::borrow::Cow;
    use std::collections::HashMap;

    use lahak::fluent_templates::fluent_bundle::FluentValue;
    use lahak::fluent_templates::{LanguageIdentifier, Loader};

    /// Loader for the admin site: site catalog first (custom content admin
    /// labels), then the framework admin catalog. Core fallbacks are handled
    /// by `AppTranslationContext`.
    pub(super) struct AdminCatalog;
    pub(super) static ADMIN_CATALOG: AdminCatalog = AdminCatalog;

    impl Loader for AdminCatalog {
        fn lookup_complete(
            &self,
            lang: &LanguageIdentifier,
            text_id: &str,
            args: Option<&HashMap<Cow<'static, str>, FluentValue>>,
        ) -> String {
            self.try_lookup_complete(lang, text_id, args)
                .unwrap_or_else(|| format!("Unknown localization key: {text_id:?}"))
        }

        fn try_lookup_complete(
            &self,
            lang: &LanguageIdentifier,
            text_id: &str,
            args: Option<&HashMap<Cow<'static, str>, FluentValue>>,
        ) -> Option<String> {
            crate::apps::site::i18n::LOCALES
                .try_lookup_complete(lang, text_id, args)
                .or_else(|| lahak::admin::LOCALES.try_lookup_complete(lang, text_id, args))
        }

        fn locales(&self) -> Box<dyn Iterator<Item = &LanguageIdentifier> + '_> {
            Box::new(
                crate::apps::site::i18n::LOCALES
                    .locales()
                    .chain(lahak::admin::LOCALES.locales()),
            )
        }
    }
}

#[cfg(feature = "admin")]
fn mount_admin(
    settings: &Settings,
    registrations: &[AppRegistration],
) -> Router<lahak::core::state::AppState> {
    use lahak::axum::{middleware, Extension, Router};
    use lahak::admin::admin::history::AdminHistory;
    use lahak::admin::AdminSite;
    use lahak::auth::admin::{add_admin_noindex, admin_guard, AuthAdminAuthorizer, DbAdminHistory};
    use lahak::core::admin::AdminAuthorizer;
    use lahak::core::i18n::AppTranslationContext;
    use lahak::core::state::AppState;
    use lahak::core::urls::UrlRegistry;

    let site = AdminSite::from_registrations(registrations);
    let authorizer: Arc<dyn AdminAuthorizer> = Arc::new(AuthAdminAuthorizer);
    let history: Arc<dyn AdminHistory> = Arc::new(DbAdminHistory);

    let mut urls =
        UrlRegistry::from_registrations(registrations).expect("valid app route manifest");
    urls.insert_manifest("i18n", &lahak::core::i18n::route_manifest())
        .expect("valid i18n route manifest");
    urls.insert_manifest_at(
        "admin",
        &settings.application.admin_url,
        &lahak::admin::admin::route_manifest(registrations),
    )
    .expect("valid admin route manifest");
    let urls = Arc::new(urls);

    let routes = site
        .routes()
        .layer(Extension(authorizer))
        .layer(Extension(history))
        .layer(Extension(AppTranslationContext::new(
            "auth-admin".to_owned(),
            Some(&admin_catalog::ADMIN_CATALOG),
        )))
        .layer(middleware::from_fn_with_state(urls, admin_guard))
        .layer(middleware::from_fn(add_admin_noindex));

    Router::<AppState>::new()
        .nest(&settings.application.admin_url, routes)
        .merge(lahak::admin::static_routes())
}

#[cfg(all(test, feature = "admin"))]
mod tests {
    use lahak::fluent_templates::{LanguageIdentifier, Loader};

    use super::admin_catalog::ADMIN_CATALOG;

    #[test]
    fn admin_catalog_includes_site_and_admin_translations() {
        let he: LanguageIdentifier = "he".parse().unwrap();
        let en: LanguageIdentifier = "en".parse().unwrap();

        assert_eq!(
            ADMIN_CATALOG.try_lookup(&he, "Content").as_deref(),
            Some("תוכן")
        );
        assert_eq!(
            ADMIN_CATALOG.try_lookup(&en, "Content").as_deref(),
            Some("Content")
        );
        assert_eq!(
            ADMIN_CATALOG.try_lookup(&he, "title-he").as_deref(),
            Some("כותרת (עברית)")
        );
        assert_eq!(
            ADMIN_CATALOG.try_lookup(&he, "posts").as_deref(),
            Some("פוסטים")
        );
        assert_eq!(
            ADMIN_CATALOG.try_lookup(&he, "filters").as_deref(),
            Some("סינון")
        );
        assert_eq!(
            ADMIN_CATALOG.try_lookup(&he, "Users").as_deref(),
            Some("משתמשים")
        );
    }
}
