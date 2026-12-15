use lahak::core::migrations::AppMigration;

/// Database migrations owned by the site application.
pub const SITE_MIGRATIONS: &[AppMigration] = &[
    AppMigration::new(
        "0001_create_content",
        "Create posts, translations, tags, and pages",
        &[],
        include_str!("../../../migrations/0001_create_content.up.sql"),
        Some(include_str!(
            "../../../migrations/0001_create_content.down.sql"
        )),
    ),
    AppMigration::new(
        "0002_add_post_draft",
        "Add draft status to posts",
        &[],
        include_str!("../../../migrations/0002_add_post_draft.up.sql"),
        Some(include_str!("../../../migrations/0002_add_post_draft.down.sql")),
    ),
];
