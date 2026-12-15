//! Main website application.

mod routes;

use axum::{http::StatusCode, routing::get, Router};
use lahak::core::app::AppRegistration;

/// Register the website application.
pub fn register() -> AppRegistration {
    AppRegistration::new(
        "site",
        "",
        Router::new()
            .route("/", get(routes::index))
            .route("/health-check", get(StatusCode::OK)),
    )
}
