use lahak::admin::admin::errors::AdminError;
use lahak::admin::admin::list::{AdminListConfig, ListPage, ListQuery};
use lahak::admin::admin::module::{AdminCrudModule, AdminFieldset, AdminForm, AdminSubmitResult};
use lahak::core::admin::AdminMeta;
use lahak::core::forms::{Choices, FormErrors, Select, Textarea, TextInput};
use lahak::core::state::AppState;
use lahak::{CsrfProtected, LahakForm};
use serde::Deserialize;
use sqlx::Postgres;
use validator::Validate;

use super::common::{
    apply_search, body_format_choices, db_error, kind_choices, order_by, parse_id,
};
use crate::apps::site::import::slugify;
use crate::apps::site::markdown::{render_markdown, sanitize_content};

const PAGE_META: AdminMeta = AdminMeta::new(
    "page",
    "Page",
    "Pages",
    "Content",
    &[
        "Title (Hebrew)",
        "Title (English)",
        "Slug",
        "Kind",
        "Menu order",
    ],
);

const PAGE_LIST: AdminListConfig = AdminListConfig::new()
    .per_page(25)
    .sortable(&["Title (Hebrew)", "Title (English)", "Slug", "Kind"])
    .default_ordering(&["Slug"])
    .search(&["Title (Hebrew)", "Title (English)", "Slug"]);

const PAGE_FIELDSETS: &[AdminFieldset] = &[
    AdminFieldset::new(Some("Page details")).fields(&[
        "slug",
        "kind",
        "body_format",
        "featured_image",
        "menu_order",
        "show_in_menu",
    ]),
    AdminFieldset::new(Some("Hebrew")).fields(&["title_he", "description_he", "body_he"]),
    AdminFieldset::new(Some("English")).fields(&["title_en", "description_en", "body_en"]),
];

/// Admin CRUD module for static and section pages.
pub struct PageAdmin;

#[derive(Default, Deserialize, LahakForm, CsrfProtected, Validate)]
#[serde(default)]
pub struct PageForm {
    pub authentication_token: String,

    #[widget(label = "Slug")]
    #[validate(length(min = 1, max = 200))]
    pub slug: String,

    #[widget(Select::new(), options = "kind_options", label = "Kind")]
    pub kind: String,
    pub kind_options: Choices,

    #[widget(Select::new(), options = "body_format_options", label = "Body format")]
    pub body_format: String,
    pub body_format_options: Choices,

    #[widget(
        TextInput::new(),
        label = "Featured image URL",
        required = false
    )]
    pub featured_image: String,

    #[widget(
        TextInput::new(),
        label = "Menu order (optional)",
        required = false
    )]
    pub menu_order: String,

    #[widget(label = "Show in menu")]
    pub show_in_menu: bool,

    #[widget(
        TextInput::new().attr("dir", "rtl").attr("lang", "he"),
        label = "Title (Hebrew)"
    )]
    #[validate(length(min = 1, max = 500))]
    pub title_he: String,

    #[widget(
        Textarea::new()
            .rows(3)
            .attr("dir", "rtl")
            .attr("lang", "he"),
        label = "Description (Hebrew)",
        required = false
    )]
    pub description_he: String,

    #[widget(
        Textarea::new()
            .rows(18)
            .attr("dir", "rtl")
            .attr("lang", "he"),
        label = "Body (Hebrew)",
        required = false
    )]
    pub body_he: String,

    #[widget(
        TextInput::new().attr("dir", "ltr").attr("lang", "en"),
        label = "Title (English)"
    )]
    #[validate(length(min = 1, max = 500))]
    pub title_en: String,

    #[widget(
        Textarea::new()
            .rows(3)
            .attr("dir", "ltr")
            .attr("lang", "en"),
        label = "Description (English)",
        required = false
    )]
    pub description_en: String,

    #[widget(
        Textarea::new()
            .rows(18)
            .attr("dir", "ltr")
            .attr("lang", "en"),
        label = "Body (English)",
        required = false
    )]
    pub body_en: String,

    #[serde(skip)]
    pub _form_errors: Option<FormErrors>,
}

struct RenderedPageTranslation {
    language: &'static str,
    title: String,
    description: String,
    body_source: String,
    body_html: String,
}

impl PageForm {
    fn prepare_choices(&mut self) {
        self.kind_options = kind_choices();
        self.body_format_options = body_format_choices();
    }

    fn rendered_translations(&self) -> Vec<RenderedPageTranslation> {
        let body_format = self.body_format.as_str();
        let render_body = |source: &str| -> String {
            if body_format == "html" {
                sanitize_content(source)
            } else {
                render_markdown(source).html
            }
        };
        vec![
            RenderedPageTranslation {
                language: "he",
                title: self.title_he.trim().to_owned(),
                description: self.description_he.trim().to_owned(),
                body_source: self.body_he.clone(),
                body_html: render_body(&self.body_he),
            },
            RenderedPageTranslation {
                language: "en",
                title: self.title_en.trim().to_owned(),
                description: self.description_en.trim().to_owned(),
                body_source: self.body_en.clone(),
                body_html: render_body(&self.body_en),
            },
        ]
    }
}

#[async_trait::async_trait]
impl AdminForm for PageForm {
    async fn prepare(&mut self, _state: &AppState, _id: Option<&str>) -> Result<(), AdminError> {
        self.prepare_choices();
        Ok(())
    }

    async fn submit(
        &self,
        state: &AppState,
        id: Option<&str>,
    ) -> Result<AdminSubmitResult, AdminError> {
        let slug = slugify(&self.slug);
        if slug.is_empty() {
            return Err(AdminError::bad_request(
                "Slug must contain letters or digits",
            ));
        }
        let kind = self.kind.trim();
        if !matches!(
            kind,
            "home" | "posts_index" | "tags_index" | "talks" | "page"
        ) {
            return Err(AdminError::bad_request("Invalid page kind"));
        }
        match kind {
            "home" if slug != "home" => {
                return Err(AdminError::bad_request("The home page slug must be `home`"));
            }
            "posts_index" if slug != "posts" => {
                return Err(AdminError::bad_request(
                    "The posts index slug must be `posts`",
                ));
            }
            "tags_index" if slug != "tags" => {
                return Err(AdminError::bad_request(
                    "The tags index slug must be `tags`",
                ));
            }
            "talks" if slug != "talks" => {
                return Err(AdminError::bad_request("The talks page slug must be `talks`"));
            }
            _ => {}
        }

        let body_format = self.body_format.trim();
        if !matches!(body_format, "markdown" | "html") {
            return Err(AdminError::bad_request("Invalid body format"));
        }

        let menu_order = if self.menu_order.trim().is_empty() {
            None
        } else {
            Some(
                self.menu_order
                    .trim()
                    .parse::<i32>()
                    .map_err(|_| AdminError::bad_request("Menu order must be a number"))?,
            )
        };
        let featured_image = {
            let value = self.featured_image.trim();
            (!value.is_empty()).then(|| value.to_owned())
        };

        let mut tx = state.db_pool.begin().await.map_err(db_error)?;
        let (page_id, created) = if let Some(id) = id {
            let page_id = parse_id(id)?;
            sqlx::query(
                "UPDATE pages
                 SET slug = $1, kind = $2, body_format = $3, featured_image = $4,
                     menu_order = $5, show_in_menu = $6, updated_at = now()
                 WHERE id = $7",
            )
            .bind(&slug)
            .bind(kind)
            .bind(body_format)
            .bind(&featured_image)
            .bind(menu_order)
            .bind(self.show_in_menu)
            .bind(page_id)
            .execute(&mut *tx)
            .await
            .map_err(db_error)?;
            (page_id, false)
        } else {
            let page_id: i64 = sqlx::query_scalar(
                "INSERT INTO pages
                    (slug, kind, body_format, featured_image, menu_order, show_in_menu)
                 VALUES ($1, $2, $3, $4, $5, $6)
                 RETURNING id",
            )
            .bind(&slug)
            .bind(kind)
            .bind(body_format)
            .bind(&featured_image)
            .bind(menu_order)
            .bind(self.show_in_menu)
            .fetch_one(&mut *tx)
            .await
            .map_err(db_error)?;
            (page_id, true)
        };

        let translations = self.rendered_translations();
        for translation in &translations {
            sqlx::query(
                "INSERT INTO page_translations
                    (page_id, language, title, description, body_source, body_html)
                 VALUES ($1, $2, $3, $4, $5, $6)
                 ON CONFLICT (page_id, language) DO UPDATE SET
                    title = EXCLUDED.title,
                    description = EXCLUDED.description,
                    body_source = EXCLUDED.body_source,
                    body_html = EXCLUDED.body_html",
            )
            .bind(page_id)
            .bind(translation.language)
            .bind(&translation.title)
            .bind(&translation.description)
            .bind(&translation.body_source)
            .bind(&translation.body_html)
            .execute(&mut *tx)
            .await
            .map_err(db_error)?;
        }
        tx.commit().await.map_err(db_error)?;

        let repr = translations
            .first()
            .map(|translation| translation.title.clone())
            .filter(|title| !title.is_empty())
            .unwrap_or_else(|| slug.clone());
        if created {
            Ok(AdminSubmitResult::created(page_id.to_string(), repr))
        } else {
            Ok(AdminSubmitResult::updated(page_id.to_string(), repr))
        }
    }
}

#[async_trait::async_trait]
impl AdminCrudModule for PageAdmin {
    const META: &'static AdminMeta = &PAGE_META;
    const LIST: AdminListConfig = PAGE_LIST;
    type AddForm = PageForm;
    type EditForm = PageForm;

    fn fieldsets(_is_add: bool) -> &'static [AdminFieldset] {
        PAGE_FIELDSETS
    }

    async fn get_list(
        state: &AppState,
        query: &ListQuery,
        _request: &axum::extract::Request,
    ) -> Result<ListPage, AdminError> {
        let mut count_builder = sqlx::QueryBuilder::<Postgres>::new(
            "SELECT COUNT(*)
             FROM pages p
             LEFT JOIN page_translations pt_he ON pt_he.page_id = p.id AND pt_he.language = 'he'
             LEFT JOIN page_translations pt_en ON pt_en.page_id = p.id AND pt_en.language = 'en'
             WHERE TRUE",
        );
        apply_search(
            &mut count_builder,
            query.search.as_deref(),
            &["p.slug", "pt_he.title", "pt_en.title"],
        );
        let total: i64 = count_builder
            .build_query_scalar()
            .fetch_one(&state.db_pool)
            .await
            .map_err(db_error)?;
        let total = usize::try_from(total).unwrap_or(usize::MAX);
        let offset = query.offset().min(total);
        if offset >= total {
            return Ok(ListPage::new(Vec::new(), total));
        }

        let mut builder = sqlx::QueryBuilder::<Postgres>::new(
            "SELECT p.id, p.slug, p.kind, p.menu_order,
                    COALESCE(pt_he.title, ''), COALESCE(pt_en.title, '')
             FROM pages p
             LEFT JOIN page_translations pt_he ON pt_he.page_id = p.id AND pt_he.language = 'he'
             LEFT JOIN page_translations pt_en ON pt_en.page_id = p.id AND pt_en.language = 'en'
             WHERE TRUE",
        );
        apply_search(
            &mut builder,
            query.search.as_deref(),
            &["p.slug", "pt_he.title", "pt_en.title"],
        );
        builder.push(" ORDER BY ").push(order_by(
            &query.ordering,
            &[
                ("Title (Hebrew)", "pt_he.title"),
                ("Title (English)", "pt_en.title"),
                ("Slug", "p.slug"),
                ("Kind", "p.kind"),
            ],
            "p.id",
        ));
        builder
            .push(" LIMIT ")
            .push_bind(query.per_page as i64)
            .push(" OFFSET ")
            .push_bind(i64::try_from(offset).unwrap_or(i64::MAX));

        let rows: Vec<(i64, String, String, Option<i32>, String, String)> = builder
            .build_query_as()
            .fetch_all(&state.db_pool)
            .await
            .map_err(db_error)?;
        let rows = rows
            .into_iter()
            .map(|(id, slug, kind, menu_order, title_he, title_en)| {
                serde_json::json!({
                    "id": id.to_string(),
                    "Title (Hebrew)": title_he,
                    "Title (English)": title_en,
                    "Slug": slug,
                    "Kind": kind,
                    "Menu order": menu_order.map(|value| value.to_string()).unwrap_or_default(),
                })
            })
            .collect();
        Ok(ListPage::new(rows, total))
    }

    async fn get_add_form(_state: &AppState) -> Result<Option<Self::AddForm>, AdminError> {
        let mut form = PageForm {
            kind: "page".to_owned(),
            body_format: "markdown".to_owned(),
            ..PageForm::default()
        };
        form.prepare_choices();
        Ok(Some(form))
    }

    async fn get_edit_form(
        state: &AppState,
        id: &str,
    ) -> Result<Option<Self::EditForm>, AdminError> {
        let page_id = parse_id(id)?;
        let page: Option<(String, String, String, Option<String>, Option<i32>, bool)> =
            sqlx::query_as(
                "SELECT slug, kind, body_format, featured_image, menu_order, show_in_menu
                 FROM pages WHERE id = $1",
            )
            .bind(page_id)
            .fetch_optional(&state.db_pool)
            .await
            .map_err(db_error)?;
        let Some((slug, kind, body_format, featured_image, menu_order, show_in_menu)) = page else {
            return Err(AdminError::NotFound);
        };

        let translations: Vec<(String, String, String, String)> = sqlx::query_as(
            "SELECT language, title, description, body_source
             FROM page_translations WHERE page_id = $1",
        )
        .bind(page_id)
        .fetch_all(&state.db_pool)
        .await
        .map_err(db_error)?;

        let mut form = PageForm {
            slug,
            kind,
            body_format,
            featured_image: featured_image.unwrap_or_default(),
            menu_order: menu_order.map(|value| value.to_string()).unwrap_or_default(),
            show_in_menu,
            ..PageForm::default()
        };
        form.prepare_choices();
        for (language, title, description, body_source) in translations {
            match language.as_str() {
                "he" => {
                    form.title_he = title;
                    form.description_he = description;
                    form.body_he = body_source;
                }
                "en" => {
                    form.title_en = title;
                    form.description_en = description;
                    form.body_en = body_source;
                }
                _ => {}
            }
        }
        Ok(Some(form))
    }

    async fn delete(state: &AppState, id: &str) -> Result<String, AdminError> {
        let page_id = parse_id(id)?;
        let slug: String = sqlx::query_scalar("DELETE FROM pages WHERE id = $1 RETURNING slug")
            .bind(page_id)
            .fetch_one(&state.db_pool)
            .await
            .map_err(db_error)?;
        Ok(slug)
    }

    async fn get_delete_item(state: &AppState, id: &str) -> Result<String, AdminError> {
        let page_id = parse_id(id)?;
        let title: Option<String> = sqlx::query_scalar(
            "SELECT COALESCE(
                (SELECT title FROM page_translations WHERE page_id = p.id AND language = 'he'),
                p.slug
             ) FROM pages p WHERE p.id = $1",
        )
        .bind(page_id)
        .fetch_optional(&state.db_pool)
        .await
        .map_err(db_error)?;
        title.ok_or(AdminError::NotFound)
    }
}
