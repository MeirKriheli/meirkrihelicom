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
    AppMigration::new(
        "0003_create_talks",
        "Create talks and translations",
        &[],
        include_str!("../../../migrations/0003_create_talks.up.sql"),
        Some(include_str!("../../../migrations/0003_create_talks.down.sql")),
    ),
    AppMigration::new(
        "0004_reverse_talk_order",
        "Sort talks by descending position",
        &[],
        include_str!("../../../migrations/0004_reverse_talk_order.up.sql"),
        Some(include_str!(
            "../../../migrations/0004_reverse_talk_order.down.sql"
        )),
    ),
];
