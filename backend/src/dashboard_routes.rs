//! Authenticated dashboard flow summaries based on V2's finance rules.
use axum::{
    Extension, Json,
    extract::{Query, State},
    http::StatusCode,
};
use serde::{Deserialize, Serialize};
use sqlx::Row;

use crate::{AppState, auth::AuthenticatedUser, user_transaction::begin_user_transaction};

const NON_FLOW_CATEGORIES: &str =
    "('transfer', 'lending', 'trip_expense_payment', 'trip_settlement')";

#[derive(Deserialize)]
pub(super) struct DashboardQuery {
    period: Option<String>,
}

#[derive(Serialize)]
pub(super) struct ApiError {
    code: &'static str,
}

#[derive(Serialize)]
struct DashboardAmountRow {
    category: String,
    amount_paise: String,
}

#[derive(Serialize)]
struct DashboardSourceRow {
    source_name: String,
    amount_paise: String,
}

#[derive(Serialize)]
struct RecentTransaction {
    id: i32,
    direction: String,
    category: Option<String>,
    expense_category: Option<String>,
    investment_category: Option<String>,
    source_id: Option<String>,
    amount_paise: String,
    currency: String,
    description: Option<String>,
    transaction_date: String,
    source_name: Option<String>,
    source_type: Option<String>,
}

#[derive(Serialize)]
struct DashboardFlow {
    total_in_paise: String,
    total_out_paise: String,
    net_paise: String,
    expense_by_category: Vec<DashboardAmountRow>,
    outgoing_by_category: Vec<DashboardAmountRow>,
    spend_by_source: Vec<DashboardSourceRow>,
}

#[derive(Serialize)]
pub(super) struct DashboardResponse {
    period: String,
    period_start: Option<String>,
    flow: DashboardFlow,
    recent_transactions: Vec<RecentTransaction>,
}

fn error_response(status: StatusCode, code: &'static str) -> (StatusCode, Json<ApiError>) {
    (status, Json(ApiError { code }))
}

fn normalize_period(raw: Option<&str>) -> &'static str {
    match raw {
        Some("today") => "today",
        Some("week") => "week",
        Some("year") => "year",
        Some("all") => "all",
        _ => "month",
    }
}

async fn period_start(
    transaction: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    period: &str,
) -> Result<Option<String>, sqlx::Error> {
    sqlx::query_scalar::<_, Option<String>>(
        "SELECT CASE
             WHEN $1 = 'all' THEN NULL
             WHEN $1 = 'today' THEN local_now::date::text
             WHEN $1 = 'week' THEN (local_now::date - 7)::text
             WHEN $1 = 'year' THEN date_trunc('year', local_now)::date::text
             ELSE date_trunc('month', local_now)::date::text
         END
         FROM (SELECT now() AT TIME ZONE 'Asia/Kolkata' AS local_now) AS clock",
    )
    .bind(period)
    .fetch_one(&mut **transaction)
    .await
}

pub(super) async fn get_dashboard(
    State(state): State<AppState>,
    Extension(user): Extension<AuthenticatedUser>,
    Query(query): Query<DashboardQuery>,
) -> Result<Json<DashboardResponse>, (StatusCode, Json<ApiError>)> {
    let period = normalize_period(query.period.as_deref()).to_owned();
    let Some(pool) = state.database.as_ref() else {
        return Err(error_response(
            StatusCode::SERVICE_UNAVAILABLE,
            "database_unavailable",
        ));
    };
    let mut transaction = begin_user_transaction(pool, &user)
        .await
        .map_err(|_| error_response(StatusCode::SERVICE_UNAVAILABLE, "database_unavailable"))?;
    let start = period_start(&mut transaction, &period)
        .await
        .map_err(|_| error_response(StatusCode::SERVICE_UNAVAILABLE, "database_unavailable"))?;

    let (total_in_paise, total_out_paise, net_paise) =
        sqlx::query_as::<_, (String, String, String)>(
            "SELECT
                 COALESCE(ROUND(SUM(amount) FILTER (
                     WHERE direction = 'in'
                       AND (category IS NULL OR category NOT IN
                           ('transfer', 'lending', 'trip_expense_payment', 'trip_settlement'))
                 ) * 100)::text, '0') AS total_in_paise,
                 COALESCE(ROUND(SUM(amount) FILTER (
                     WHERE direction = 'out'
                       AND (category IS NULL OR category NOT IN
                           ('transfer', 'lending', 'trip_expense_payment', 'trip_settlement'))
                 ) * 100)::text, '0') AS total_out_paise,
                 COALESCE(ROUND(SUM(CASE
                     WHEN direction = 'in'
                      AND (category IS NULL OR category NOT IN
                          ('transfer', 'lending', 'trip_expense_payment', 'trip_settlement'))
                         THEN amount
                     WHEN direction = 'out'
                      AND (category IS NULL OR category NOT IN
                          ('transfer', 'lending', 'trip_expense_payment', 'trip_settlement'))
                         THEN -amount
                     ELSE 0
                 END) * 100)::text, '0') AS net_paise
             FROM public.transactions
             WHERE user_id = $1 AND ($2::date IS NULL OR transaction_date >= $2::date)",
        )
        .bind(user.user_id)
        .bind(start.as_deref())
        .fetch_one(&mut *transaction)
        .await
        .map_err(|_| error_response(StatusCode::SERVICE_UNAVAILABLE, "database_unavailable"))?;

    let expense_rows = sqlx::query(
        "SELECT COALESCE(NULLIF(expense_category, ''), 'other') AS category,
                ROUND(SUM(amount) * 100)::text AS amount_paise
         FROM public.transactions
         WHERE user_id = $1 AND ($2::date IS NULL OR transaction_date >= $2::date)
           AND direction = 'out' AND category = 'expense' AND amount <> 0
         GROUP BY COALESCE(NULLIF(expense_category, ''), 'other')
         ORDER BY category",
    )
    .bind(user.user_id)
    .bind(start.as_deref())
    .fetch_all(&mut *transaction)
    .await
    .map_err(|_| error_response(StatusCode::SERVICE_UNAVAILABLE, "database_unavailable"))?;
    let mut expense_by_category = Vec::with_capacity(expense_rows.len());
    for row in expense_rows {
        expense_by_category.push(DashboardAmountRow {
            category: row
                .try_get("category")
                .map_err(|_| error_response(StatusCode::SERVICE_UNAVAILABLE, "database_unavailable"))?,
            amount_paise: row
                .try_get("amount_paise")
                .map_err(|_| error_response(StatusCode::SERVICE_UNAVAILABLE, "database_unavailable"))?,
        });
    }

    let outgoing_rows = sqlx::query(
        "SELECT
             CASE
                 WHEN lower(btrim(COALESCE(NULLIF(category, ''), 'other'))) = 'expense'
                     THEN initcap(replace(COALESCE(NULLIF(btrim(expense_category), ''),
                         'Other expense'), '_', ' '))
                 WHEN lower(btrim(COALESCE(NULLIF(category, ''), 'other'))) = 'investment'
                     THEN 'Investment · ' || initcap(replace(COALESCE(
                         NULLIF(btrim(investment_category), ''), 'Other investment'), '_', ' '))
                 ELSE 'Other · ' || initcap(replace(lower(btrim(
                     COALESCE(NULLIF(category, ''), 'other'))), '_', ' '))
             END AS label,
             ROUND(SUM(amount) * 100)::text AS amount_paise
         FROM public.transactions
         WHERE user_id = $1 AND ($2::date IS NULL OR transaction_date >= $2::date)
           AND direction = 'out' AND amount <> 0
           AND (category IS NULL OR category NOT IN
               ('transfer', 'lending', 'trip_expense_payment', 'trip_settlement'))
         GROUP BY label
         ORDER BY label",
    )
    .bind(user.user_id)
    .bind(start.as_deref())
    .fetch_all(&mut *transaction)
    .await
    .map_err(|_| error_response(StatusCode::SERVICE_UNAVAILABLE, "database_unavailable"))?;
    let mut outgoing_by_category = Vec::with_capacity(outgoing_rows.len());
    for row in outgoing_rows {
        outgoing_by_category.push(DashboardAmountRow {
            category: row
                .try_get("label")
                .map_err(|_| error_response(StatusCode::SERVICE_UNAVAILABLE, "database_unavailable"))?,
            amount_paise: row
                .try_get("amount_paise")
                .map_err(|_| error_response(StatusCode::SERVICE_UNAVAILABLE, "database_unavailable"))?,
        });
    }

    let source_rows = sqlx::query(
        "SELECT source.name AS source_name, ROUND(SUM(transaction.amount) * 100)::text AS amount_paise
         FROM public.transactions AS transaction
         JOIN public.user_sources AS source
           ON source.id = transaction.source_id AND source.user_id = transaction.user_id
         WHERE transaction.user_id = $1
           AND ($2::date IS NULL OR transaction.transaction_date >= $2::date)
           AND transaction.direction = 'out' AND transaction.amount <> 0
           AND (transaction.category IS NULL OR transaction.category NOT IN
               ('transfer', 'lending', 'trip_expense_payment', 'trip_settlement'))
         GROUP BY source.name
         ORDER BY amount_paise::numeric DESC, source_name",
    )
    .bind(user.user_id)
    .bind(start.as_deref())
    .fetch_all(&mut *transaction)
    .await
    .map_err(|_| error_response(StatusCode::SERVICE_UNAVAILABLE, "database_unavailable"))?;
    let mut spend_by_source = Vec::with_capacity(source_rows.len());
    for row in source_rows {
        spend_by_source.push(DashboardSourceRow {
            source_name: row
                .try_get("source_name")
                .map_err(|_| error_response(StatusCode::SERVICE_UNAVAILABLE, "database_unavailable"))?,
            amount_paise: row
                .try_get("amount_paise")
                .map_err(|_| error_response(StatusCode::SERVICE_UNAVAILABLE, "database_unavailable"))?,
        });
    }

    let recent_rows = sqlx::query(
        "SELECT transaction.id, transaction.direction, transaction.category,
                transaction.expense_category, transaction.investment_category,
                transaction.source_id, ROUND(COALESCE(transaction.amount, 0) * 100)::text
                    AS amount_paise,
                transaction.currency, transaction.description,
                transaction.transaction_date::text AS transaction_date,
                source.name AS source_name, source.source_type
         FROM public.transactions AS transaction
         LEFT JOIN public.user_sources AS source
           ON source.id = transaction.source_id AND source.user_id = transaction.user_id
         WHERE transaction.user_id = $1
           AND ($2::date IS NULL OR transaction.transaction_date >= $2::date)
         ORDER BY transaction.transaction_date DESC, transaction.created_at DESC
         LIMIT 5",
    )
    .bind(user.user_id)
    .bind(start.as_deref())
    .fetch_all(&mut *transaction)
    .await
    .map_err(|_| error_response(StatusCode::SERVICE_UNAVAILABLE, "database_unavailable"))?;
    let mut recent_transactions = Vec::with_capacity(recent_rows.len());
    for row in recent_rows {
        let source_id = row
            .try_get::<Option<i32>, _>("source_id")
            .map_err(|_| error_response(StatusCode::SERVICE_UNAVAILABLE, "database_unavailable"))?
            .map(|id| id.to_string());
        recent_transactions.push(RecentTransaction {
            id: row
                .try_get("id")
                .map_err(|_| error_response(StatusCode::SERVICE_UNAVAILABLE, "database_unavailable"))?,
            direction: row
                .try_get("direction")
                .map_err(|_| error_response(StatusCode::SERVICE_UNAVAILABLE, "database_unavailable"))?,
            category: row
                .try_get("category")
                .map_err(|_| error_response(StatusCode::SERVICE_UNAVAILABLE, "database_unavailable"))?,
            expense_category: row
                .try_get("expense_category")
                .map_err(|_| error_response(StatusCode::SERVICE_UNAVAILABLE, "database_unavailable"))?,
            investment_category: row
                .try_get("investment_category")
                .map_err(|_| error_response(StatusCode::SERVICE_UNAVAILABLE, "database_unavailable"))?,
            source_id,
            amount_paise: row
                .try_get("amount_paise")
                .map_err(|_| error_response(StatusCode::SERVICE_UNAVAILABLE, "database_unavailable"))?,
            currency: row
                .try_get::<Option<String>, _>("currency")
                .map_err(|_| error_response(StatusCode::SERVICE_UNAVAILABLE, "database_unavailable"))?
                .unwrap_or_else(|| "INR".to_owned()),
            description: row
                .try_get("description")
                .map_err(|_| error_response(StatusCode::SERVICE_UNAVAILABLE, "database_unavailable"))?,
            transaction_date: row
                .try_get("transaction_date")
                .map_err(|_| error_response(StatusCode::SERVICE_UNAVAILABLE, "database_unavailable"))?,
            source_name: row
                .try_get("source_name")
                .map_err(|_| error_response(StatusCode::SERVICE_UNAVAILABLE, "database_unavailable"))?,
            source_type: row
                .try_get("source_type")
                .map_err(|_| error_response(StatusCode::SERVICE_UNAVAILABLE, "database_unavailable"))?,
        });
    }

    transaction
        .commit()
        .await
        .map_err(|_| error_response(StatusCode::SERVICE_UNAVAILABLE, "database_unavailable"))?;

    Ok(Json(DashboardResponse {
        period,
        period_start: start,
        flow: DashboardFlow {
            total_in_paise,
            total_out_paise,
            net_paise,
            expense_by_category,
            outgoing_by_category,
            spend_by_source,
        },
        recent_transactions,
    }))
}

#[cfg(test)]
mod tests {
    use super::normalize_period;

    #[test]
    fn accepts_supported_periods_and_defaults_unknown_values_to_month() {
        assert_eq!(normalize_period(Some("today")), "today");
        assert_eq!(normalize_period(Some("week")), "week");
        assert_eq!(normalize_period(Some("year")), "year");
        assert_eq!(normalize_period(Some("all")), "all");
        assert_eq!(normalize_period(Some("tomorrow")), "month");
        assert_eq!(normalize_period(None), "month");
    }
}
