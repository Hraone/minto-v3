//! Authenticated read-only category budget status for the current V2 business month.

use std::collections::HashMap;

use axum::{Extension, Json, extract::State, http::StatusCode};
use serde::Serialize;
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

fn error_response(status: StatusCode, code: &'static str) -> (StatusCode, Json<ApiError>) {
    (status, Json(ApiError { code }))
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
    use super::{percent_text, rounded_percent_tenths};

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
