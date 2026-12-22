use lahak::admin::admin::errors::AdminError;
use lahak::admin::admin::list::{AdminListConfig, ListPage, ListQuery};
use lahak::admin::admin::module::{AdminCrudModule, AdminFieldset, AdminForm, AdminSubmitResult};
use lahak::core::admin::AdminMeta;
use lahak::core::extractors::TemplateMeta;
use lahak::core::forms::{FormErrors, TextInput, Textarea};
use lahak::core::state::AppState;
use lahak::core::urls::Url;
use lahak::{url_args, CsrfProtected, LahakForm};
use lahak::serde::Deserialize;
use sqlx::Postgres;
use lahak::validator::Validate;

use super::common::{apply_search, db_error, order_by, parse_id};
use crate::apps::site::content::slugify;

const TALK_META: AdminMeta = AdminMeta::builder("talk")
    .verbose_name("Talk")
    .verbose_name_plural("Talks")
    .group_title("Content")
    .list_columns(&["title_he", "title_en", "slug", "position", "talk_url"])
    .build();

const TALK_LIST: AdminListConfig = AdminListConfig::new()
    .per_page(25)
    .sortable(&["title_he", "title_en", "slug", "position"])
    .default_ordering(&["-position"])
    .search(&["title_he", "title_en", "slug", "talk_url"]);

const TALK_FIELDSETS: &[AdminFieldset] = &[
    AdminFieldset::new(Some("talk-details")).fields(&[
        "slug",
        "talk_url",
        "thumbnail_url",
        "position",
    ]),
    AdminFieldset::new(Some("hebrew")).fields(&["title_he", "description_he"]),
    AdminFieldset::new(Some("english")).fields(&["title_en", "description_en"]),
];

/// Admin CRUD module for talks.
pub struct TalkAdmin;

#[derive(Default, Deserialize, LahakForm, CsrfProtected, Validate)]
#[serde(crate = "lahak::serde")]
#[validate(crate = "lahak::validator")]
#[serde(default)]
pub struct TalkForm {
    pub authentication_token: String,

    #[widget(label = "slug")]
    #[validate(length(min = 1, max = 200))]
    pub slug: String,

    #[widget(TextInput::new(), label = "talk-url")]
    #[validate(length(min = 1, max = 500))]
    pub talk_url: String,

    #[widget(TextInput::new(), label = "thumbnail-url")]
    #[validate(length(min = 1, max = 500))]
    pub thumbnail_url: String,

    #[widget(label = "position-optional")]
    pub position: String,

    #[widget(
        TextInput::new().attr("dir", "rtl").attr("lang", "he"),
        label = "title-he"
    )]
    #[validate(length(min = 1, max = 500))]
    pub title_he: String,

    #[widget(
        Textarea::new()
            .rows(3)
            .attr("dir", "rtl")
            .attr("lang", "he"),
        label = "description-he",
        required = false
    )]
    pub description_he: String,

    #[widget(
        TextInput::new().attr("dir", "ltr").attr("lang", "en"),
        label = "title-en"
    )]
    #[validate(length(min = 1, max = 500))]
    pub title_en: String,

    #[widget(
        Textarea::new()
            .rows(3)
            .attr("dir", "ltr")
            .attr("lang", "en"),
        label = "description-en",
        required = false
    )]
    pub description_en: String,

    #[serde(skip)]
    pub _form_errors: Option<FormErrors>,
}

fn validate_talk_path(raw: &str, label: &str) -> Result<String, AdminError> {
    let value = raw.trim();
    if value.is_empty() {
        return Err(AdminError::bad_request(format!("{label} is required")));
    }
    if !value.starts_with("/talks/")
        || value.contains("..")
        || value.contains('?')
        || value.contains('#')
        || value.chars().any(|ch| ch.is_whitespace() || ch.is_control())
    {
        return Err(AdminError::bad_request(format!(
            "{label} must be a static path under /talks/"
        )));
    }
    Ok(value.to_owned())
}

#[lahak::async_trait]
impl AdminForm for TalkForm {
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
        let talk_url = validate_talk_path(&self.talk_url, "Talk URL")?;
        let thumbnail_url = validate_talk_path(&self.thumbnail_url, "Thumbnail URL")?;
        let title_he = self.title_he.trim();
        let title_en = self.title_en.trim();
        if title_he.is_empty() || title_en.is_empty() {
            return Err(AdminError::bad_request("Title is required"));
        }
        let description_he = self.description_he.trim().to_owned();
        let description_en = self.description_en.trim().to_owned();
        let existing_id = id.map(parse_id).transpose()?;

        let mut tx = state.db_pool.begin().await.map_err(db_error)?;
        let position = if self.position.trim().is_empty() {
            sqlx::query_scalar(
                "SELECT COALESCE(MAX(position) + 1, 1)
                 FROM talks
                 WHERE ($1::bigint IS NULL OR id <> $1)",
            )
            .bind(existing_id)
            .fetch_one(&mut *tx)
            .await
            .map_err(db_error)?
        } else {
            let value = self
                .position
                .trim()
                .parse::<i32>()
                .map_err(|_| AdminError::bad_request("Position must be a number"))?;
            if value < 0 {
                return Err(AdminError::bad_request(
                    "Position must be zero or greater",
                ));
            }
            value
        };
        let (talk_id, created) = if let Some(talk_id) = existing_id {
            let result = sqlx::query(
                "UPDATE talks
                 SET slug = $1, talk_url = $2, thumbnail_url = $3, position = $4,
                     updated_at = now()
                 WHERE id = $5",
            )
            .bind(&slug)
            .bind(&talk_url)
            .bind(&thumbnail_url)
            .bind(position)
            .bind(talk_id)
            .execute(&mut *tx)
            .await
            .map_err(db_error)?;
            if result.rows_affected() == 0 {
                return Err(AdminError::NotFound);
            }
            (talk_id, false)
        } else {
            let talk_id: i64 = sqlx::query_scalar(
                "INSERT INTO talks (slug, talk_url, thumbnail_url, position)
                 VALUES ($1, $2, $3, $4)
                 RETURNING id",
            )
            .bind(&slug)
            .bind(&talk_url)
            .bind(&thumbnail_url)
            .bind(position)
            .fetch_one(&mut *tx)
            .await
            .map_err(db_error)?;
            (talk_id, true)
        };

        for (language, title, description) in [
            ("he", title_he, description_he.as_str()),
            ("en", title_en, description_en.as_str()),
        ] {
            sqlx::query(
                "INSERT INTO talk_translations (talk_id, language, title, description)
                 VALUES ($1, $2, $3, $4)
                 ON CONFLICT (talk_id, language) DO UPDATE SET
                    title = EXCLUDED.title,
                    description = EXCLUDED.description",
            )
            .bind(talk_id)
            .bind(language)
            .bind(title)
            .bind(description)
            .execute(&mut *tx)
            .await
            .map_err(db_error)?;
        }
        tx.commit().await.map_err(db_error)?;

        let repr = title_he.to_owned();
        if created {
            Ok(AdminSubmitResult::created(talk_id.to_string(), repr))
        } else {
            Ok(AdminSubmitResult::updated(talk_id.to_string(), repr))
        }
    }
}

#[lahak::async_trait]
impl AdminCrudModule for TalkAdmin {
    const META: &'static AdminMeta = &TALK_META;
    const LIST: AdminListConfig = TALK_LIST;
    type AddForm = TalkForm;
    type EditForm = TalkForm;

    fn fieldsets(_is_add: bool) -> &'static [AdminFieldset] {
        TALK_FIELDSETS
    }

    async fn get_list(
        state: &AppState,
        query: &ListQuery,
        _request: &lahak::axum::extract::Request,
    ) -> Result<ListPage, AdminError> {
        let mut count_builder = sqlx::QueryBuilder::<Postgres>::new(
            "SELECT COUNT(*)
             FROM talks t
             LEFT JOIN talk_translations tt_he ON tt_he.talk_id = t.id AND tt_he.language = 'he'
             LEFT JOIN talk_translations tt_en ON tt_en.talk_id = t.id AND tt_en.language = 'en'
             WHERE TRUE",
        );
        apply_search(
            &mut count_builder,
            query.search.as_deref(),
            &["t.slug", "t.talk_url", "tt_he.title", "tt_en.title"],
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
            "SELECT t.id, t.slug, t.talk_url, t.thumbnail_url, t.position,
                    COALESCE(tt_he.title, ''), COALESCE(tt_en.title, '')
             FROM talks t
             LEFT JOIN talk_translations tt_he ON tt_he.talk_id = t.id AND tt_he.language = 'he'
             LEFT JOIN talk_translations tt_en ON tt_en.talk_id = t.id AND tt_en.language = 'en'
             WHERE TRUE",
        );
        apply_search(
            &mut builder,
            query.search.as_deref(),
            &["t.slug", "t.talk_url", "tt_he.title", "tt_en.title"],
        );
        builder.push(" ORDER BY ").push(order_by(
            &query.ordering,
            &[
                ("title_he", "tt_he.title"),
                ("title_en", "tt_en.title"),
                ("slug", "t.slug"),
                ("position", "t.position"),
            ],
            "t.id",
        ));
        builder
            .push(" LIMIT ")
            .push_bind(query.per_page as i64)
            .push(" OFFSET ")
            .push_bind(i64::try_from(offset).unwrap_or(i64::MAX));

        let rows: Vec<(i64, String, String, String, i32, String, String)> = builder
            .build_query_as()
            .fetch_all(&state.db_pool)
            .await
            .map_err(db_error)?;
        let rows = rows
            .into_iter()
            .map(
                |(id, slug, talk_url, thumbnail_url, position, title_he, title_en)| {
                    lahak::serde_json::json!({
                        "id": id.to_string(),
                        "slug": slug,
                        "title_he": title_he,
                        "title_en": title_en,
                        "talk_url": talk_url,
                        "thumbnail_url": thumbnail_url,
                        "position": position.to_string(),
                    })
                },
            )
            .collect();
        Ok(ListPage::new(rows, total))
    }

    async fn get_add_form(_state: &AppState) -> Result<Option<Self::AddForm>, AdminError> {
        Ok(Some(TalkForm::default()))
    }

    async fn get_edit_form(
        state: &AppState,
        id: &str,
    ) -> Result<Option<Self::EditForm>, AdminError> {
        let talk_id = parse_id(id)?;
        let talk: Option<(String, String, String, i32)> = sqlx::query_as(
            "SELECT slug, talk_url, thumbnail_url, position FROM talks WHERE id = $1",
        )
        .bind(talk_id)
        .fetch_optional(&state.db_pool)
        .await
        .map_err(db_error)?;
        let Some((slug, talk_url, thumbnail_url, position)) = talk else {
            return Err(AdminError::NotFound);
        };

        let translations: Vec<(String, String, String)> = sqlx::query_as(
            "SELECT language, title, description FROM talk_translations WHERE talk_id = $1",
        )
        .bind(talk_id)
        .fetch_all(&state.db_pool)
        .await
        .map_err(db_error)?;

        let mut form = TalkForm {
            slug,
            talk_url,
            thumbnail_url,
            position: position.to_string(),
            ..TalkForm::default()
        };
        for (language, title, description) in translations {
            match language.as_str() {
                "he" => {
                    form.title_he = title;
                    form.description_he = description;
                }
                "en" => {
                    form.title_en = title;
                    form.description_en = description;
                }
                _ => {}
            }
        }
        Ok(Some(form))
    }

    async fn view_on_site_url(
        state: &AppState,
        _meta: &TemplateMeta,
        id: &str,
        form: Option<&Self::EditForm>,
    ) -> Result<Option<Url>, AdminError> {
        let talk_url = match form {
            Some(form) => form.talk_url.clone(),
            None => {
                let talk_id = parse_id(id)?;
                let Some(talk_url) =
                    sqlx::query_scalar::<_, String>("SELECT talk_url FROM talks WHERE id = $1")
                        .bind(talk_id)
                        .fetch_optional(&state.db_pool)
                        .await
                        .map_err(db_error)?
                else {
                    return Ok(None);
                };
                talk_url
            }
        };
        let Some(path) = talk_url.strip_prefix("/talks/") else {
            return Ok(None);
        };

        state
            .urls
            .reverse("site:talk_file", url_args!("path" => path))
            .map(Some)
            .map_err(AdminError::internal)
    }

    async fn delete(state: &AppState, id: &str) -> Result<String, AdminError> {
        let talk_id = parse_id(id)?;
        let slug: String = sqlx::query_scalar("DELETE FROM talks WHERE id = $1 RETURNING slug")
            .bind(talk_id)
            .fetch_one(&state.db_pool)
            .await
            .map_err(db_error)?;
        Ok(slug)
    }

    async fn get_delete_item(state: &AppState, id: &str) -> Result<String, AdminError> {
        let talk_id = parse_id(id)?;
        let title: Option<String> = sqlx::query_scalar(
            "SELECT COALESCE(
                (SELECT title FROM talk_translations WHERE talk_id = t.id AND language = 'he'),
                (SELECT title FROM talk_translations WHERE talk_id = t.id AND language = 'en'),
                t.slug
             ) FROM talks t WHERE t.id = $1",
        )
        .bind(talk_id)
        .fetch_optional(&state.db_pool)
        .await
        .map_err(db_error)?;
        title.ok_or(AdminError::NotFound)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_talk_static_paths() {
        assert_eq!(
            validate_talk_path(" /talks/example/index.html ", "Talk URL").unwrap(),
            "/talks/example/index.html"
        );
        assert!(validate_talk_path("/img/example.png", "Talk URL").is_err());
        assert!(validate_talk_path("/talks/../secret.html", "Talk URL").is_err());
        assert!(validate_talk_path("https://example.com/talk", "Talk URL").is_err());
        assert!(validate_talk_path("/talks/example/index.html?x=1", "Talk URL").is_err());
        assert!(validate_talk_path("/talks/example/index.html#slide", "Talk URL").is_err());
        assert!(validate_talk_path("   ", "Talk URL").is_err());
    }
}
