use lahak::admin::admin::errors::AdminError;
use lahak::admin::admin::list::{AdminListConfig, ListPage, ListQuery};
use lahak::admin::admin::module::{AdminCrudModule, AdminForm, AdminSubmitResult};
use lahak::core::admin::AdminMeta;
use lahak::core::extractors::TemplateMeta;
use lahak::core::forms::{FormErrors, TextInput};
use lahak::core::state::AppState;
use lahak::core::urls::Url;
use lahak::{url_args, CsrfProtected, LahakForm};
use lahak::serde::Deserialize;
use sqlx::Postgres;
use lahak::validator::Validate;

use super::common::{apply_search, db_error, order_by, parse_id};
use crate::apps::site::content::slugify;

const TAG_META: AdminMeta = AdminMeta::builder("tag")
    .verbose_name("Tag")
    .verbose_name_plural("Tags")
    .group_title("Content")
    .list_columns(&["name", "slug", "posts"])
    .build();

const TAG_LIST: AdminListConfig = AdminListConfig::new()
    .per_page(50)
    .sortable(&["name", "slug"])
    .default_ordering(&["name"])
    .search(&["name", "slug"]);

/// Admin CRUD module for tags.
pub struct TagAdmin;

#[derive(Default, Deserialize, LahakForm, CsrfProtected, Validate)]
#[serde(crate = "lahak::serde")]
#[validate(crate = "lahak::validator")]
#[serde(default)]
pub struct TagForm {
    pub authentication_token: String,

    #[widget(TextInput::new(), label = "name")]
    #[validate(length(min = 1, max = 250))]
    pub name: String,

    #[widget(TextInput::new(), label = "slug")]
    #[validate(length(min = 1, max = 200))]
    pub slug: String,

    #[serde(skip)]
    pub _form_errors: Option<FormErrors>,
}

#[lahak::async_trait]
impl AdminForm for TagForm {
    async fn submit(
        &self,
        state: &AppState,
        id: Option<&str>,
    ) -> Result<AdminSubmitResult, AdminError> {
        let name = self.name.trim();
        if name.is_empty() {
            return Err(AdminError::bad_request("Name is required"));
        }
        let slug = slugify(&self.slug);
        if slug.is_empty() {
            return Err(AdminError::bad_request(
                "Slug must contain letters or digits",
            ));
        }
        let mut tx = state.db_pool.begin().await.map_err(db_error)?;
        let (tag_id, created) = if let Some(id) = id {
            let tag_id = parse_id(id)?;
            sqlx::query(
                "UPDATE tags SET name = $1, slug = $2, updated_at = now() WHERE id = $3",
            )
            .bind(name)
            .bind(&slug)
            .bind(tag_id)
            .execute(&mut *tx)
            .await
            .map_err(db_error)?;
            (tag_id, false)
        } else {
            let tag_id: i64 = sqlx::query_scalar(
                "INSERT INTO tags (name, slug) VALUES ($1, $2) RETURNING id",
            )
            .bind(name)
            .bind(&slug)
            .fetch_one(&mut *tx)
            .await
            .map_err(db_error)?;
            (tag_id, true)
        };
        tx.commit().await.map_err(db_error)?;
        if created {
            Ok(AdminSubmitResult::created(tag_id.to_string(), name.to_owned()))
        } else {
            Ok(AdminSubmitResult::updated(tag_id.to_string(), name.to_owned()))
        }
    }
}

#[lahak::async_trait]
impl AdminCrudModule for TagAdmin {
    const META: &'static AdminMeta = &TAG_META;
    const LIST: AdminListConfig = TAG_LIST;
    type AddForm = TagForm;
    type EditForm = TagForm;

    async fn get_list(
        state: &AppState,
        query: &ListQuery,
        _request: &lahak::axum::extract::Request,
    ) -> Result<ListPage, AdminError> {
        let mut count_builder =
            sqlx::QueryBuilder::<Postgres>::new("SELECT COUNT(*) FROM tags t WHERE TRUE");
        apply_search(
            &mut count_builder,
            query.search.as_deref(),
            &["t.name", "t.slug"],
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
            "SELECT t.id, t.name, t.slug,
                    (SELECT COUNT(*) FROM post_tags ptg WHERE ptg.tag_id = t.id)::bigint
             FROM tags t WHERE TRUE",
        );
        apply_search(
            &mut builder,
            query.search.as_deref(),
            &["t.name", "t.slug"],
        );
        builder.push(" ORDER BY ").push(order_by(
            &query.ordering,
            &[("name", "lower(t.name)"), ("slug", "lower(t.slug)")],
            "t.id",
        ));
        builder
            .push(" LIMIT ")
            .push_bind(query.per_page as i64)
            .push(" OFFSET ")
            .push_bind(i64::try_from(offset).unwrap_or(i64::MAX));

        let rows: Vec<(i64, String, String, i64)> = builder
            .build_query_as()
            .fetch_all(&state.db_pool)
            .await
            .map_err(db_error)?;
        let rows = rows
            .into_iter()
            .map(|(id, name, slug, count)| {
                lahak::serde_json::json!({
                    "id": id.to_string(),
                    "name": name,
                    "slug": slug,
                    "posts": count.to_string(),
                })
            })
            .collect();
        Ok(ListPage::new(rows, total))
    }

    async fn get_add_form(_state: &AppState) -> Result<Option<Self::AddForm>, AdminError> {
        Ok(Some(TagForm::default()))
    }

    async fn get_edit_form(
        state: &AppState,
        id: &str,
    ) -> Result<Option<Self::EditForm>, AdminError> {
        let tag_id = parse_id(id)?;
        let tag: Option<(String, String)> =
            sqlx::query_as("SELECT name, slug FROM tags WHERE id = $1")
                .bind(tag_id)
                .fetch_optional(&state.db_pool)
                .await
                .map_err(db_error)?;
        let Some((name, slug)) = tag else {
            return Err(AdminError::NotFound);
        };
        Ok(Some(TagForm {
            name,
            slug,
            ..TagForm::default()
        }))
    }

    async fn view_on_site_url(
        state: &AppState,
        meta: &TemplateMeta,
        id: &str,
        form: Option<&Self::EditForm>,
    ) -> Result<Option<Url>, AdminError> {
        let slug = match form {
            Some(form) => form.slug.clone(),
            None => {
                let tag_id = parse_id(id)?;
                let Some(slug) =
                    sqlx::query_scalar::<_, String>("SELECT slug FROM tags WHERE id = $1")
                        .bind(tag_id)
                        .fetch_optional(&state.db_pool)
                        .await
                        .map_err(db_error)?
                else {
                    return Ok(None);
                };
                slug
            }
        };

        meta.reverse_for_language(
            &meta.language,
            "site:tag_detail",
            url_args!("slug" => slug),
        )
        .map(Some)
        .map_err(AdminError::internal)
    }

    async fn delete(state: &AppState, id: &str) -> Result<String, AdminError> {
        let tag_id = parse_id(id)?;
        let name: String = sqlx::query_scalar("DELETE FROM tags WHERE id = $1 RETURNING name")
            .bind(tag_id)
            .fetch_one(&state.db_pool)
            .await
            .map_err(db_error)?;
        Ok(name)
    }

    async fn get_delete_item(state: &AppState, id: &str) -> Result<String, AdminError> {
        let tag_id = parse_id(id)?;
        let name: Option<String> = sqlx::query_scalar("SELECT name FROM tags WHERE id = $1")
            .bind(tag_id)
            .fetch_optional(&state.db_pool)
            .await
            .map_err(db_error)?;
        name.ok_or(AdminError::NotFound)
    }
}
