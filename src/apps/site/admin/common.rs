use std::fmt::Display;

use lahak::admin::admin::errors::AdminError;
use lahak::admin::admin::list::ListOrder;
use lahak::core::forms::Choices;
use lahak::core::state::AppState;
use sqlx::Postgres;
use time::macros::format_description;
use time::{Date, OffsetDateTime};

const DATE_FORMAT: &[time::format_description::FormatItem<'static>] =
    format_description!("[year]-[month]-[day]");

pub fn db_error(error: sqlx::Error) -> AdminError {
    if let sqlx::Error::Database(database_error) = &error {
        if database_error.is_unique_violation() {
            return AdminError::bad_request("A record with this slug already exists");
        }
        if database_error.is_foreign_key_violation() {
            return AdminError::bad_request("The record is still referenced by other content");
        }
    }
    if matches!(error, sqlx::Error::RowNotFound) {
        return AdminError::NotFound;
    }
    AdminError::internal(error)
}

pub fn internal(error: impl Display) -> AdminError {
    AdminError::internal(error)
}

pub fn parse_id(value: &str) -> Result<i64, AdminError> {
    value
        .parse::<i64>()
        .map_err(|_| AdminError::bad_request("invalid item id"))
}

pub fn parse_date(value: &str) -> Result<Date, AdminError> {
    Date::parse(value.trim(), DATE_FORMAT)
        .map_err(|_| AdminError::bad_request("invalid date; expected YYYY-MM-DD"))
}

pub fn format_date_input(date: Date) -> String {
    format!("{:04}-{:02}-{:02}", date.year(), date.month() as u8, date.day())
}

pub fn today_input() -> String {
    format_date_input(OffsetDateTime::now_utc().date())
}

pub fn like_pattern(value: &str) -> String {
    let mut pattern = String::with_capacity(value.len() + 2);
    pattern.push('%');
    for ch in value.chars() {
        if matches!(ch, '\\' | '%' | '_') {
            pattern.push('\\');
        }
        pattern.push(ch);
    }
    pattern.push('%');
    pattern
}

pub fn apply_search(
    builder: &mut sqlx::QueryBuilder<Postgres>,
    search: Option<&str>,
    columns: &[&str],
) {
    let Some(search) = search.filter(|value| !value.trim().is_empty()) else {
        return;
    };
    let pattern = like_pattern(search.trim());
    builder.push(" AND (");
    for (index, column) in columns.iter().enumerate() {
        if index > 0 {
            builder.push(" OR ");
        }
        builder.push(*column).push(" ILIKE ").push_bind(pattern.clone());
    }
    builder.push(")");
}

pub fn order_by(
    ordering: &[ListOrder],
    columns: &[(&str, &str)],
    tie_breaker: &str,
) -> String {
    let mut parts = Vec::new();
    for order in ordering {
        if let Some((_, column)) = columns.iter().find(|(key, _)| *key == order.column.as_str()) {
            parts.push(format!(
                "{} {}",
                column,
                if order.descending { "DESC" } else { "ASC" }
            ));
        }
    }
    parts.push(format!("{tie_breaker} ASC"));
    parts.join(", ")
}

pub async fn tag_choices(state: &AppState) -> Result<Choices, AdminError> {
    let rows: Vec<(i64, String)> =
        sqlx::query_as("SELECT id, name FROM tags ORDER BY lower(name), id")
            .fetch_all(&state.db_pool)
            .await
            .map_err(db_error)?;
    Ok(Choices::new(
        rows.into_iter()
            .map(|(id, name)| (id.to_string(), name))
            .collect::<Vec<_>>(),
    ))
}

pub fn kind_choices() -> Choices {
    Choices::new(vec![
        ("home".to_owned(), "Home".to_owned()),
        ("posts_index".to_owned(), "Posts index".to_owned()),
        ("tags_index".to_owned(), "Tags index".to_owned()),
        ("talks".to_owned(), "Talks".to_owned()),
        ("page".to_owned(), "Page".to_owned()),
    ])
}

pub fn body_format_choices() -> Choices {
    Choices::new(vec![
        ("markdown".to_owned(), "Markdown".to_owned()),
        ("html".to_owned(), "HTML".to_owned()),
    ])
}

pub fn escape_like_pattern_value(value: &str) -> String {
    like_pattern(value)
}
