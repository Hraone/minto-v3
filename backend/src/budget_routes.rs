//! Authenticated category budget reads and writes for the current V2 business month.

use std::collections::HashMap;

use axum::{
    Extension, Json,
    extract::{Path, State},
    http::StatusCode,
};
use serde::{Deserialize, Serialize};
use sqlx::{Row, postgres::PgRow};

use crate::{AppState, auth::AuthenticatedUser, user_transaction::begin_user_transaction};

#[derive(Serialize)]
pub(super) struct ApiError {
    code: &'static str,
}

#[derive(Serialize)]
struct BudgetView {
    id: i32,
    category: String,
    budget_paise: String,
    spent_paise: String,
    remaining_paise: String,
    /// One decimal place, matching V2's Python round(..., 1) behavior.
    percent: String,
}

#[derive(Serialize)]
pub(super) struct BudgetListResponse {
    month_start: String,
    budgets: Vec<BudgetView>,
}

#[derive(Deserialize)]
pub(super) struct UpsertBudgetRequest {
    category: Option<String>,
    amount: Option<String>,
}

#[derive(Serialize)]
pub(super) struct UpsertBudgetResponse {
    ok: bool,
    id: i32,
    category: String,
    budget_paise: String,
}

#[derive(Serialize)]
pub(super) struct DeleteBudgetResponse {
    ok: bool,
    id: i32,
}

fn error_response(status: StatusCode, code: &'static str) -> (StatusCode, Json<ApiError>) {
    (status, Json(ApiError { code }))
}

fn fixed_expense_category(category: &str) -> bool {
    matches!(
        category,
        "food"
            | "travel"
            | "bills"
            | "shopping"
            | "health"
            | "insurance"
            | "entertainment"
            | "groceries"
            | "rent"
            | "other"
    )
}

fn amount_decimal(amount_paise: u64) -> String {
    format!("{}.{:02}", amount_paise / 100, amount_paise % 100)
}

async fn current_month_start(
    transaction: &mut sqlx::Transaction<'_, sqlx::Postgres>,
) -> Result<String, sqlx::Error> {
    sqlx::query_scalar::<_, String>(
        "SELECT date_trunc('month', now() AT TIME ZONE 'Asia/Kolkata')::date::text",
    )
    .fetch_one(&mut **transaction)
    .await
}

async fn budget_category_is_allowed(
    transaction: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    user_id: uuid::Uuid,
    category: &str,
) -> Result<bool, sqlx::Error> {
    if fixed_expense_category(category) {
        return Ok(true);
    }

    sqlx::query_scalar::<_, bool>(
        "SELECT EXISTS (SELECT 1 FROM public.user_categories \\
         WHERE user_id = $1 AND kind = 'expense' AND name = $2)",
    )
    .bind(user_id)
    .bind(category)
    .fetch_one(&mut **transaction)
    .await
}

fn parse_paise(value: &str) -> Result<i128, ()> {
    value.parse::<i128>().map_err(|_| ())
}

fn rounded_percent_tenths(spent_paise: i128, budget_paise: i128) -> Option<i128> {
    if budget_paise == 0 {
        return Some(0);
    }

    let (numerator, denominator) = if budget_paise < 0 {
        (spent_paise.checked_neg()?, budget_paise.checked_neg()?)
    } else {
        (spent_paise, budget_paise)
    };
    let scaled = numerator.checked_mul(1_000)?;
    let quotient = scaled / denominator;
    let remainder = scaled % denominator;
    let twice_remainder = remainder.unsigned_abs().checked_mul(2)?;
    let denominator = denominator as u128;

    if twice_remainder > denominator
        || (twice_remainder == denominator && quotient.unsigned_abs() % 2 == 1)
    {
        quotient.checked_add(if scaled < 0 { -1 } else { 1 })
    } else {
        Some(quotient)
    }
}

fn percent_text(tenths: i128) -> String {
    let sign = if tenths < 0 { "-" } else { "" };
    let absolute = tenths.unsigned_abs();
    format!("{sign}{}.{:01}", absolute / 10, absolute % 10)
}

fn budget_view(
    row: &PgRow,
    spent_by_category: &HashMap<String, i128>,
) -> Result<BudgetView, sqlx::Error> {
    let id = row.try_get("id")?;
    let category: String = row.try_get("category")?;
    let budget_paise = parse_paise(&row.try_get::<String, _>("budget_paise")?).map_err(|_| {
        sqlx::Error::ColumnDecode {
            index: "budget_paise".to_owned(),
            source: Box::new(std::io::Error::other("invalid paise value")),
        }
    })?;
    let spent = spent_by_category
        .get(&category)
        .copied()
        .unwrap_or_default();
    let percent = rounded_percent_tenths(spent, budget_paise)
        .map(percent_text)
        .ok_or_else(|| sqlx::Error::ColumnDecode {
            index: "percent".to_owned(),
            source: Box::new(std::io::Error::other("percentage overflow")),
        })?;

    Ok(BudgetView {
        id,
        category,
        budget_paise: budget_paise.to_string(),
        spent_paise: spent.to_string(),
        remaining_paise: budget_paise
            .checked_sub(spent)
            .ok_or_else(|| sqlx::Error::ColumnDecode {
                index: "remaining_paise".to_owned(),
                source: Box::new(std::io::Error::other("remaining amount overflow")),
            })?
            .to_string(),
        percent,
    })
}

pub(super) async fn upsert_budget(
    State(state): State<AppState>,
    Extension(user): Extension<AuthenticatedUser>,
    Json(request): Json<UpsertBudgetRequest>,
) -> Result<Json<UpsertBudgetResponse>, (StatusCode, Json<ApiError>)> {
    let category = request.category.as_deref().map(str::trim).unwrap_or("");
    if category.is_empty() {
        return Err(error_response(StatusCode::BAD_REQUEST, "invalid_category"));
    }
    let amount_paise = match crate::money::parse_v2_amount(request.amount.as_deref(), false) {
        Ok(crate::money::ParsedAmount::Paise(amount)) => amount,
        Ok(crate::money::ParsedAmount::Missing)
        | Err(
            crate::money::AmountParseError::InvalidNumber
            | crate::money::AmountParseError::Negative
            | crate::money::AmountParseError::Zero
            | crate::money::AmountParseError::AboveLimit,
        ) => {
            return Err(error_response(
                StatusCode::BAD_REQUEST,
                "invalid_budget_amount",
            ));
        }
    };

    let Some(pool) = state.database.as_ref() else {
        return Err(error_response(
            StatusCode::SERVICE_UNAVAILABLE,
            "database_unavailable",
        ));
    };
    let mut transaction = begin_user_transaction(pool, &user)
        .await
        .map_err(|_| error_response(StatusCode::SERVICE_UNAVAILABLE, "database_unavailable"))?;

    let valid = budget_category_is_allowed(&mut transaction, user.user_id, category)
        .await
        .map_err(|_| error_response(StatusCode::SERVICE_UNAVAILABLE, "database_unavailable"))?;
    if !valid {
        return Err(error_response(StatusCode::BAD_REQUEST, "invalid_category"));
    }

    let month_start = current_month_start(&mut transaction)
        .await
        .map_err(|_| error_response(StatusCode::SERVICE_UNAVAILABLE, "database_unavailable"))?;
    let budget_id = sqlx::query_scalar::<_, i32>(
        "INSERT INTO public.category_budgets \\
         (user_id, month_start, category, amount, updated_at) \\
         VALUES ($1, $2::date, $3, $4::numeric, now()) \\
         ON CONFLICT (user_id, month_start, category) DO UPDATE \\
         SET amount = EXCLUDED.amount, updated_at = now() RETURNING id",
    )
    .bind(user.user_id)
    .bind(&month_start)
    .bind(category)
    .bind(amount_decimal(amount_paise))
    .fetch_one(&mut *transaction)
    .await
    .map_err(|_| error_response(StatusCode::SERVICE_UNAVAILABLE, "database_unavailable"))?;

    transaction
        .commit()
        .await
        .map_err(|_| error_response(StatusCode::SERVICE_UNAVAILABLE, "database_unavailable"))?;

    Ok(Json(UpsertBudgetResponse {
        ok: true,
        id: budget_id,
        category: category.to_owned(),
        budget_paise: amount_paise.to_string(),
    }))
}

pub(super) async fn delete_budget(
    State(state): State<AppState>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(budget_id): Path<i32>,
) -> Result<Json<DeleteBudgetResponse>, (StatusCode, Json<ApiError>)> {
    let Some(pool) = state.database.as_ref() else {
        return Err(error_response(
            StatusCode::SERVICE_UNAVAILABLE,
            "database_unavailable",
        ));
    };
    let mut transaction = begin_user_transaction(pool, &user)
        .await
        .map_err(|_| error_response(StatusCode::SERVICE_UNAVAILABLE, "database_unavailable"))?;
    let deleted = sqlx::query_scalar::<_, i32>(
        "DELETE FROM public.category_budgets WHERE id = $1 AND user_id = $2 RETURNING id",
    )
    .bind(budget_id)
    .bind(user.user_id)
    .fetch_optional(&mut *transaction)
    .await
    .map_err(|_| error_response(StatusCode::SERVICE_UNAVAILABLE, "database_unavailable"))?;
    let Some(id) = deleted else {
        return Err(error_response(StatusCode::NOT_FOUND, "budget_not_found"));
    };
    transaction
        .commit()
        .await
        .map_err(|_| error_response(StatusCode::SERVICE_UNAVAILABLE, "database_unavailable"))?;
    Ok(Json(DeleteBudgetResponse { ok: true, id }))
}

pub(super) async fn list_budgets(
    State(state): State<AppState>,
    Extension(user): Extension<AuthenticatedUser>,
) -> Result<Json<BudgetListResponse>, (StatusCode, Json<ApiError>)> {
    let Some(pool) = state.database.as_ref() else {
        return Err(error_response(
            StatusCode::SERVICE_UNAVAILABLE,
            "database_unavailable",
        ));
    };
    let mut transaction = begin_user_transaction(pool, &user)
        .await
        .map_err(|_| error_response(StatusCode::SERVICE_UNAVAILABLE, "database_unavailable"))?;

    let month_start = sqlx::query_scalar::<_, String>(
        "SELECT date_trunc('month', now() AT TIME ZONE 'Asia/Kolkata')::date::text",
    )
    .fetch_one(&mut *transaction)
    .await
    .map_err(|_| error_response(StatusCode::SERVICE_UNAVAILABLE, "database_unavailable"))?;

    let budget_rows = sqlx::query(
        "SELECT id, category, round(amount::numeric * 100)::text AS budget_paise \\
         FROM public.category_budgets \\
         WHERE user_id = $1 AND month_start = $2::date \\
         ORDER BY category, id",
    )
    .bind(user.user_id)
    .bind(&month_start)
    .fetch_all(&mut *transaction)
    .await
    .map_err(|_| error_response(StatusCode::SERVICE_UNAVAILABLE, "database_unavailable"))?;

    let spent_rows = sqlx::query(
        "SELECT COALESCE(expense_category, 'other') AS category, \\
         round(sum(amount::numeric) * 100)::text AS spent_paise \\
         FROM public.transactions \\
         WHERE user_id = $1 AND transaction_date >= $2::date \\
           AND transaction_date < ($2::date + INTERVAL '1 month')::date \\
           AND category = 'expense' AND amount IS NOT NULL \\
         GROUP BY COALESCE(expense_category, 'other')",
    )
    .bind(user.user_id)
    .bind(&month_start)
    .fetch_all(&mut *transaction)
    .await
    .map_err(|_| error_response(StatusCode::SERVICE_UNAVAILABLE, "database_unavailable"))?;

    let mut spent_by_category = HashMap::with_capacity(spent_rows.len());
    for row in spent_rows {
        let category: String = row
            .try_get("category")
            .map_err(|_| error_response(StatusCode::SERVICE_UNAVAILABLE, "database_unavailable"))?;
        let spent = row
            .try_get::<String, _>("spent_paise")
            .ok()
            .and_then(|value| parse_paise(&value).ok())
            .ok_or_else(|| {
                error_response(StatusCode::SERVICE_UNAVAILABLE, "database_unavailable")
            })?;
        spent_by_category.insert(category, spent);
    }

    let budgets = budget_rows
        .iter()
        .map(|row| budget_view(row, &spent_by_category))
        .collect::<Result<Vec<_>, _>>()
        .map_err(|_| error_response(StatusCode::SERVICE_UNAVAILABLE, "database_unavailable"))?;

    transaction
        .commit()
        .await
        .map_err(|_| error_response(StatusCode::SERVICE_UNAVAILABLE, "database_unavailable"))?;

    Ok(Json(BudgetListResponse {
        month_start,
        budgets,
    }))
}

#[cfg(test)]
mod tests {
    use super::{fixed_expense_category, percent_text, rounded_percent_tenths};

    #[test]
    fn accepts_only_v2_fixed_expense_categories() {
        for category in [
            "food",
            "travel",
            "bills",
            "shopping",
            "health",
            "insurance",
            "entertainment",
            "groceries",
            "rent",
            "other",
        ] {
            assert!(fixed_expense_category(category));
        }
        assert!(!fixed_expense_category("fuel"));
        assert!(!fixed_expense_category("crypto"));
    }

    #[test]
    fn rounds_budget_percentages_to_one_decimal_with_half_even_ties() {
        assert_eq!(percent_text(rounded_percent_tenths(1, 80).unwrap()), "1.2");
        assert_eq!(percent_text(rounded_percent_tenths(3, 80).unwrap()), "3.8");
        assert_eq!(
            percent_text(rounded_percent_tenths(-3, 80).unwrap()),
            "-3.8"
        );
        assert_eq!(percent_text(rounded_percent_tenths(3, 0).unwrap()), "0.0");
    }
}
