//! Authenticated, read-only personal transaction listing.

use axum::{
    Extension, Json,
    extract::{Query, State},
    http::StatusCode,
};
use serde::{Deserialize, Serialize};
use sqlx::{Row, postgres::PgRow};

use crate::{AppState, auth::AuthenticatedUser, user_transaction::begin_user_transaction};

const PAGE_SIZE: i64 = 20;

#[derive(Deserialize)]
pub(super) struct TransactionQuery {
    page: Option<String>,
}

#[derive(Serialize)]
pub(super) struct TransactionSource {
    name: Option<String>,
    source_type: Option<String>,
}

#[derive(Serialize)]
pub(super) struct TransactionView {
    id: i32,
    direction: String,
    category: String,
    expense_category: Option<String>,
    amount_paise: Option<String>,
    transaction_date: Option<String>,
    description: Option<String>,
    created_at: Option<String>,
    source: TransactionSource,
}

#[derive(Serialize)]
pub(super) struct TransactionListResponse {
    transactions: Vec<TransactionView>,
    page: i64,
    page_size: i64,
    total_count: i64,
    total_pages: i64,
}

#[derive(Serialize)]
pub(super) struct ApiError {
    code: &'static str,
}

fn error_response(status: StatusCode, code: &'static str) -> (StatusCode, Json<ApiError>) {
    (status, Json(ApiError { code }))
}

fn page_count(total_count: i64) -> i64 {
    if total_count <= 0 {
        1
    } else {
        total_count / PAGE_SIZE + if total_count % PAGE_SIZE == 0 { 0 } else { 1 }
    }
}

fn normalized_page(raw: Option<&str>, pages: i64) -> i64 {
    raw.and_then(|value| value.parse::<i64>().ok())
        .unwrap_or(1)
        .max(1)
        .min(pages)
}

fn transaction_view(row: &PgRow) -> Result<TransactionView, sqlx::Error> {
    Ok(TransactionView {
        id: row.try_get("id")?,
        direction: row.try_get("direction")?,
        category: row.try_get("category")?,
        expense_category: row.try_get("expense_category")?,
        amount_paise: row.try_get("amount_paise")?,
        transaction_date: row.try_get("transaction_date")?,
        description: row.try_get("description")?,
        created_at: row.try_get("created_at")?,
        source: TransactionSource {
            name: row.try_get("source_name")?,
            source_type: row.try_get("source_type")?,
        },
    })
}

pub(super) async fn list_transactions(
    State(state): State<AppState>,
    Extension(user): Extension<AuthenticatedUser>,
    Query(query): Query<TransactionQuery>,
) -> Result<Json<TransactionListResponse>, (StatusCode, Json<ApiError>)> {
    let Some(pool) = state.database.as_ref() else {
        return Err(error_response(
            StatusCode::SERVICE_UNAVAILABLE,
            "database_unavailable",
        ));
    };
    let mut transaction = begin_user_transaction(pool, &user)
        .await
        .map_err(|_| error_response(StatusCode::SERVICE_UNAVAILABLE, "database_unavailable"))?;

    let total_count = sqlx::query_scalar::<_, i64>(
        "SELECT count(*)::bigint FROM public.transactions WHERE user_id = $1",
    )
    .bind(user.user_id)
    .fetch_one(&mut *transaction)
    .await
    .map_err(|_| error_response(StatusCode::SERVICE_UNAVAILABLE, "database_unavailable"))?;

    let total_pages = page_count(total_count);
    let page = normalized_page(query.page.as_deref(), total_pages);
    let offset = (page - 1) * PAGE_SIZE;

    let rows = sqlx::query(
        "SELECT t.id, t.direction, t.category, t.expense_category, \
         CASE WHEN t.amount IS NULL THEN NULL ELSE round(t.amount * 100)::text END AS amount_paise, \
         t.transaction_date::text AS transaction_date, t.description, t.created_at::text AS created_at, \
         s.name AS source_name, s.source_type AS source_type \
         FROM public.transactions AS t \
         LEFT JOIN public.user_sources AS s \
           ON s.id = t.source_id AND s.user_id = t.user_id \
         WHERE t.user_id = $1 \
         ORDER BY t.transaction_date DESC NULLS LAST, t.created_at DESC NULLS LAST, t.id DESC \
         LIMIT $2 OFFSET $3",
    )
    .bind(user.user_id)
    .bind(PAGE_SIZE)
    .bind(offset)
    .fetch_all(&mut *transaction)
    .await
    .map_err(|_| error_response(StatusCode::SERVICE_UNAVAILABLE, "database_unavailable"))?;

    let items = rows
        .iter()
        .map(transaction_view)
        .collect::<Result<Vec<_>, _>>()
        .map_err(|_| error_response(StatusCode::SERVICE_UNAVAILABLE, "database_unavailable"))?;

    transaction
        .commit()
        .await
        .map_err(|_| error_response(StatusCode::SERVICE_UNAVAILABLE, "database_unavailable"))?;

    Ok(Json(TransactionListResponse {
        transactions: items,
        page,
        page_size: PAGE_SIZE,
        total_count,
        total_pages,
    }))
}

#[cfg(test)]
mod tests {
    use super::{normalized_page, page_count};

    #[test]
    fn page_count_has_one_empty_page_and_rounds_up() {
        assert_eq!(page_count(0), 1);
        assert_eq!(page_count(1), 1);
        assert_eq!(page_count(20), 1);
        assert_eq!(page_count(21), 2);
    }

    #[test]
    fn page_input_defaults_and_clamps_to_existing_pages() {
        assert_eq!(normalized_page(None, 3), 1);
        assert_eq!(normalized_page(Some("bad"), 3), 1);
        assert_eq!(normalized_page(Some("-2"), 3), 1);
        assert_eq!(normalized_page(Some("99"), 3), 3);
    }
}
