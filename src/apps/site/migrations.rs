use lahak::core::migrations::AppMigration;

/// Database migrations owned by the site application.
pub const SITE_MIGRATIONS: &[AppMigration] = &[AppMigration::new(
    "0001_create_content",
    "Create posts, translations, tags, and pages",
    &[],
    include_str!("../../../migrations/0001_create_content.up.sql"),
    Some(include_str!(
        "../../../migrations/0001_create_content.down.sql"
    )),
)];
