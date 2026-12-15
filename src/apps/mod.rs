//! Application registrations for this site.

pub mod site;

use lahak::core::app::AppRegistration;
use lahak::core::configuration::Settings;

/// Register the site's apps and validate their registrations.
pub fn register_apps(_settings: &Settings) -> Vec<AppRegistration> {
    let registrations = vec![site::register(), crate::auth::register()];
    lahak::core::app::validate_registrations(&registrations)
        .expect("invalid app registrations");
    registrations
}
