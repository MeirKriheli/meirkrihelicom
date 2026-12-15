use lahak::admin::admin::errors::AdminError;
use lahak::admin::admin::list::{AdminListConfig, ListPage, ListQuery};
use lahak::admin::admin::module::{AdminCrudModule, AdminFieldset, AdminForm, AdminSubmitResult};
use lahak::core::admin::AdminMeta;
use lahak::core::forms::{Choices, DateInput, FormErrors, SelectMultiple, TextInput, Textarea};
use lahak::core::state::AppState;
use lahak::{CsrfProtected, LahakForm};
use serde::Deserialize;
use sqlx::Postgres;
use time::Date;
use validator::Validate;

use super::common::{
    apply_search, db_error, format_date_input, order_by, parse_date, parse_id, tag_choices,
    today_input,
};
use crate::apps::site::import::slugify;
use crate::apps::site::markdown::{render_markdown, render_summary};

const POST_META: AdminMeta = AdminMeta::new(
    "post",
    "Post",
    "Posts",
    "Content",
    &[
        "Title (Hebrew)",
        "Title (English)",
        "Slug",
        "Published",
        "Tags",
    ],
);

const POST_LIST: AdminListConfig = AdminListConfig::new()
    .per_page(25)
    .sortable(&[
        "Title (Hebrew)",
        "Title (English)",
        "Slug",
        "Published",
    ])
    .default_ordering(&["-Published"])
    .search(&["Title (Hebrew)", "Title (English)", "Slug"]);

const POST_FIELDSETS: &[AdminFieldset] = &[
    AdminFieldset::new(Some("Post details")).fields(&["slug", "published_date", "tag_ids"]),
    AdminFieldset::new(Some("Hebrew")).fields(&[
        "title_he",
        "summary_he",
        "body_he",
        "toc_he",
    ]),
    AdminFieldset::new(Some("English")).fields(&[
        "title_en",
        "summary_en",
        "body_en",
        "toc_en",
    ]),
];

/// Admin CRUD module for posts and their two translations.
pub struct PostAdmin;

#[derive(Default, Deserialize, LahakForm, CsrfProtected, Validate)]
#[serde(default)]
pub struct PostForm {
    pub authentication_token: String,

    #[widget(label = "Slug")]
    #[validate(length(min = 1, max = 200))]
    pub slug: String,

    #[widget(DateInput::new(), label = "Published date")]
    #[validate(length(min = 10, max = 10))]
    pub published_date: String,

    #[widget(
        SelectMultiple::new(),
        options = "tag_options",
        label = "Tags",
        required = false
    )]
    pub tag_ids: Vec<String>,

    pub tag_options: Choices,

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
        label = "Summary (Hebrew)",
        required = false
    )]
    pub summary_he: String,

    #[widget(
        Textarea::new()
            .rows(18)
            .attr("dir", "rtl")
            .attr("lang", "he"),
        label = "Body Markdown (Hebrew)"
    )]
    #[validate(length(min = 1))]
    pub body_he: String,

    #[widget(label = "Show table of contents (Hebrew)")]
    pub toc_he: bool,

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
        label = "Summary (English)",
        required = false
    )]
    pub summary_en: String,

    #[widget(
        Textarea::new()
            .rows(18)
            .attr("dir", "ltr")
            .attr("lang", "en"),
        label = "Body Markdown (English)"
    )]
    #[validate(length(min = 1))]
    pub body_en: String,

    #[widget(label = "Show table of contents (English)")]
    pub toc_en: bool,

    #[serde(skip)]
    pub _form_errors: Option<FormErrors>,
}

struct RenderedPostTranslation {
    language: &'static str,
    title: String,
    summary_source: String,
    summary_html: String,
    body_source: String,
    body_html: String,
    toc_requested: bool,
    toc_html: Option<String>,
}

impl PostForm {
    fn rendered_translations(&self) -> Vec<RenderedPostTranslation> {
        let summary_he_html = render_summary(&self.summary_he);
        let body_he = render_markdown(&self.body_he);
        let toc_he = self
            .toc_he
            .then_some(body_he.toc_html)
            .flatten();

        let summary_en_html = render_summary(&self.summary_en);
        let body_en = render_markdown(&self.body_en);
        let toc_en = self
            .toc_en
            .then_some(body_en.toc_html)
            .flatten();

        vec![
            RenderedPostTranslation {
                language: "he",
                title: self.title_he.trim().to_owned(),
                summary_source: self.summary_he.trim().to_owned(),
                summary_html: summary_he_html,
                body_source: self.body_he.clone(),
                body_html: body_he.html,
                toc_requested: self.toc_he,
                toc_html: toc_he,
            },
            RenderedPostTranslation {
                language: "en",
                title: self.title_en.trim().to_owned(),
                summary_source: self.summary_en.trim().to_owned(),
                summary_html: summary_en_html,
                body_source: self.body_en.clone(),
                body_html: body_en.html,
                toc_requested: self.toc_en,
                toc_html: toc_en,
            },
        ]
    }
}

#[async_trait::async_trait]
impl AdminForm for PostForm {
    async fn prepare(&mut self, state: &AppState, _id: Option<&str>) -> Result<(), AdminError> {
        self.tag_options = tag_choices(state).await?;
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
        let date = parse_date(&self.published_date)?;

        let mut tx = state.db_pool.begin().await.map_err(db_error)?;
        let (post_id, created) = if let Some(id) = id {
            let post_id = parse_id(id)?;
            sqlx::query(
                "UPDATE posts
                 SET slug = $1,
                     published_date = $2,
                     published_at = CASE
                        WHEN published_date = $2 THEN published_at
                        ELSE ($2::date + time '12:00') AT TIME ZONE 'Asia/Jerusalem'
                     END,
                     updated_at = now()
                 WHERE id = $3",
            )
            .bind(&slug)
            .bind(date)
            .bind(post_id)
            .execute(&mut *tx)
            .await
            .map_err(db_error)?;
            (post_id, false)
        } else {
            let post_id: i64 = sqlx::query_scalar(
                "INSERT INTO posts (slug, published_date, published_at)
                 VALUES ($1, $2, ($2::date + time '12:00') AT TIME ZONE 'Asia/Jerusalem')
                 RETURNING id",
            )
            .bind(&slug)
            .bind(date)
            .fetch_one(&mut *tx)
            .await
            .map_err(db_error)?;
            (post_id, true)
        };

        let translations = self.rendered_translations();
        for translation in &translations {
            sqlx::query(
                "INSERT INTO post_translations
                    (post_id, language, title, summary_source, summary_html,
                     body_source, body_html, toc_requested, toc_html)
                 VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)
                 ON CONFLICT (post_id, language) DO UPDATE SET
                    title = EXCLUDED.title,
                    summary_source = EXCLUDED.summary_source,
                    summary_html = EXCLUDED.summary_html,
                    body_source = EXCLUDED.body_source,
                    body_html = EXCLUDED.body_html,
                    toc_requested = EXCLUDED.toc_requested,
                    toc_html = EXCLUDED.toc_html",
            )
            .bind(post_id)
            .bind(translation.language)
            .bind(&translation.title)
            .bind(&translation.summary_source)
            .bind(&translation.summary_html)
            .bind(&translation.body_source)
            .bind(&translation.body_html)
            .bind(translation.toc_requested)
            .bind(&translation.toc_html)
            .execute(&mut *tx)
            .await
            .map_err(db_error)?;
        }

        let mut tag_ids = Vec::with_capacity(self.tag_ids.len());
        for raw in &self.tag_ids {
            tag_ids.push(
                raw.parse::<i64>()
                    .map_err(|_| AdminError::bad_request("invalid tag id"))?,
            );
        }
        sqlx::query("DELETE FROM post_tags WHERE post_id = $1")
            .bind(post_id)
            .execute(&mut *tx)
            .await
            .map_err(db_error)?;
        if !tag_ids.is_empty() {
            sqlx::query(
                "INSERT INTO post_tags (post_id, tag_id)
                 SELECT $1, unnest($2::bigint[])
                 ON CONFLICT DO NOTHING",
            )
            .bind(post_id)
            .bind(&tag_ids)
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
            Ok(AdminSubmitResult::created(post_id.to_string(), repr))
        } else {
            Ok(AdminSubmitResult::updated(post_id.to_string(), repr))
        }
    }
}

#[async_trait::async_trait]
impl AdminCrudModule for PostAdmin {
    const META: &'static AdminMeta = &POST_META;
    const LIST: AdminListConfig = POST_LIST;
    type AddForm = PostForm;
    type EditForm = PostForm;

    fn fieldsets(_is_add: bool) -> &'static [AdminFieldset] {
        POST_FIELDSETS
    }

    async fn get_list(
        state: &AppState,
        query: &ListQuery,
        _request: &axum::extract::Request,
    ) -> Result<ListPage, AdminError> {
        let mut count_builder = sqlx::QueryBuilder::<Postgres>::new(
            "SELECT COUNT(*)
             FROM posts p
             LEFT JOIN post_translations pt_he ON pt_he.post_id = p.id AND pt_he.language = 'he'
             LEFT JOIN post_translations pt_en ON pt_en.post_id = p.id AND pt_en.language = 'en'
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
            "SELECT p.id, p.slug, p.published_date,
                    COALESCE(pt_he.title, ''), COALESCE(pt_en.title, ''),
                    COALESCE((
                        SELECT string_agg(t.name, ', ' ORDER BY t.name)
                        FROM post_tags ptg JOIN tags t ON t.id = ptg.tag_id
                        WHERE ptg.post_id = p.id
                    ), '')
             FROM posts p
             LEFT JOIN post_translations pt_he ON pt_he.post_id = p.id AND pt_he.language = 'he'
             LEFT JOIN post_translations pt_en ON pt_en.post_id = p.id AND pt_en.language = 'en'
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
                ("Published", "p.published_date"),
            ],
            "p.id",
        ));
        builder
            .push(" LIMIT ")
            .push_bind(query.per_page as i64)
            .push(" OFFSET ")
            .push_bind(i64::try_from(offset).unwrap_or(i64::MAX));

        let rows: Vec<(i64, String, Date, String, String, String)> = builder
            .build_query_as()
            .fetch_all(&state.db_pool)
            .await
            .map_err(db_error)?;
        let rows = rows
            .into_iter()
            .map(|(id, slug, date, title_he, title_en, tags)| {
                serde_json::json!({
                    "id": id.to_string(),
                    "Title (Hebrew)": title_he,
                    "Title (English)": title_en,
                    "Slug": slug,
                    "Published": format_date_input(date),
                    "Tags": tags,
                })
            })
            .collect();
        Ok(ListPage::new(rows, total))
    }

    async fn get_add_form(state: &AppState) -> Result<Option<Self::AddForm>, AdminError> {
        Ok(Some(PostForm {
            published_date: today_input(),
            tag_options: tag_choices(state).await?,
            ..PostForm::default()
        }))
    }

    async fn get_edit_form(
        state: &AppState,
        id: &str,
    ) -> Result<Option<Self::EditForm>, AdminError> {
        let post_id = parse_id(id)?;
        let post: Option<(String, Date)> =
            sqlx::query_as("SELECT slug, published_date FROM posts WHERE id = $1")
                .bind(post_id)
                .fetch_optional(&state.db_pool)
                .await
                .map_err(db_error)?;
        let Some((slug, published_date)) = post else {
            return Err(AdminError::NotFound);
        };

        let translations: Vec<(String, String, String, String, bool)> = sqlx::query_as(
            "SELECT language, title, summary_source, body_source, toc_requested
             FROM post_translations WHERE post_id = $1",
        )
        .bind(post_id)
        .fetch_all(&state.db_pool)
        .await
        .map_err(db_error)?;

        let tag_ids: Vec<(i64,)> =
            sqlx::query_as("SELECT tag_id FROM post_tags WHERE post_id = $1 ORDER BY tag_id")
                .bind(post_id)
                .fetch_all(&state.db_pool)
                .await
                .map_err(db_error)?;

        let mut form = PostForm {
            slug,
            published_date: format_date_input(published_date),
            tag_ids: tag_ids
                .into_iter()
                .map(|(id,)| id.to_string())
                .collect(),
            tag_options: tag_choices(state).await?,
            ..PostForm::default()
        };

        for (language, title, summary_source, body_source, toc_requested) in translations {
            match language.as_str() {
                "he" => {
                    form.title_he = title;
                    form.summary_he = summary_source;
                    form.body_he = body_source;
                    form.toc_he = toc_requested;
                }
                "en" => {
                    form.title_en = title;
                    form.summary_en = summary_source;
                    form.body_en = body_source;
                    form.toc_en = toc_requested;
                }
                _ => {}
            }
        }
        Ok(Some(form))
    }

    async fn delete(state: &AppState, id: &str) -> Result<String, AdminError> {
        let post_id = parse_id(id)?;
        let slug: String = sqlx::query_scalar("DELETE FROM posts WHERE id = $1 RETURNING slug")
            .bind(post_id)
            .fetch_one(&state.db_pool)
            .await
            .map_err(db_error)?;
        Ok(slug)
    }

    async fn get_delete_item(state: &AppState, id: &str) -> Result<String, AdminError> {
        let post_id = parse_id(id)?;
        let title: Option<String> = sqlx::query_scalar(
            "SELECT COALESCE(
                (SELECT title FROM post_translations WHERE post_id = p.id AND language = 'he'),
                p.slug
             ) FROM posts p WHERE p.id = $1",
        )
        .bind(post_id)
        .fetch_optional(&state.db_pool)
        .await
        .map_err(db_error)?;
        title.ok_or(AdminError::NotFound)
    }
}
