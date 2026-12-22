use lahak::fluent_templates;

fluent_templates::static_loader! {
    // Translations for the public site and admin module labels.
    pub static LOCALES = {
        locales: "./locales",
        fallback_language: "en",
    };
}
