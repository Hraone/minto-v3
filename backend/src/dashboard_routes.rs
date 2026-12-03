//! Authenticated dashboard flow summaries based on V2's finance rules.
use axum::{
    Extension, Json,
    extract::{Query, State},
    http::StatusCode,
};
use serde::{Deserialize, Serialize};
use sqlx::Row;

use crate::{AppState, auth::AuthenticatedUser, user_transaction::begin_user_transaction};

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
struct CardForecast {
    source_id: String,
    source_name: String,
    expected_bill_paise: String,
    statement_date: Option<String>,
    due_date: Option<String>,
}

#[derive(Serialize)]
struct UpcomingCommitment {
    kind: String,
    name: String,
    amount_paise: String,
    due_date: String,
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
    card_forecasts: Vec<CardForecast>,
    upcoming_commitments: Vec<UpcomingCommitment>,
}

#[derive(Serialize)]
pub(super) struct DashboardResponse {
    period: String,
    period_start: Option<String>,
    flow: DashboardFlow,
    card_forecasts: Vec<CardForecast>,
    upcoming_commitments: Vec<UpcomingCommitment>,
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
            category: row.try_get("category").map_err(|_| {
                error_response(StatusCode::SERVICE_UNAVAILABLE, "database_unavailable")
            })?,
            amount_paise: row.try_get("amount_paise").map_err(|_| {
                error_response(StatusCode::SERVICE_UNAVAILABLE, "database_unavailable")
            })?,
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
            category: row.try_get("label").map_err(|_| {
                error_response(StatusCode::SERVICE_UNAVAILABLE, "database_unavailable")
            })?,
            amount_paise: row.try_get("amount_paise").map_err(|_| {
                error_response(StatusCode::SERVICE_UNAVAILABLE, "database_unavailable")
            })?,
        });
    }

    let source_rows = sqlx::query(
        "SELECT source.name AS source_name, ROUND(SUM(txn.amount) * 100)::text AS amount_paise
         FROM public.transactions AS txn
         JOIN public.user_sources AS source
           ON source.id = txn.source_id AND source.user_id = txn.user_id
         WHERE txn.user_id = $1
           AND ($2::date IS NULL OR txn.transaction_date >= $2::date)
           AND txn.direction = 'out' AND txn.amount <> 0
           AND (txn.category IS NULL OR txn.category NOT IN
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
            source_name: row.try_get("source_name").map_err(|_| {
                error_response(StatusCode::SERVICE_UNAVAILABLE, "database_unavailable")
            })?,
            amount_paise: row.try_get("amount_paise").map_err(|_| {
                error_response(StatusCode::SERVICE_UNAVAILABLE, "database_unavailable")
            })?,
        });
    }

    let (local_today, commitment_cutoff) =
        sqlx::query_as::<_, (String, String)>(
            "SELECT today::text, (today + 31)::text
             FROM (SELECT (now() AT TIME ZONE 'Asia/Kolkata')::date AS today) AS clock",
        )
        .fetch_one(&mut *transaction)
        .await
        .map_err(|_| error_response(StatusCode::SERVICE_UNAVAILABLE, "database_unavailable"))?;

    let card_forecast_rows = sqlx::query(
        "WITH clock AS (
             SELECT (now() AT TIME ZONE 'Asia/Kolkata')::date AS today
         ),
         cards AS (
             SELECT source.id, source.name, source.statement_day,
                    source.payment_due_days,
                    (source.billing_cycle_enabled AND source.statement_day IS NOT NULL)
                        AS cycle_configured,
                    COALESCE(source.statement_day, 1) AS statement_day,
                    clock.today,
                    date_trunc('month', clock.today)::date AS month_start
             FROM public.user_sources AS source
             CROSS JOIN clock
             WHERE source.user_id = $1 AND source.active = TRUE
               AND source.source_type = 'credit_card'
         ),
         cycle_days AS (
             SELECT cards.*,
                    (month_start
                       + LEAST(statement_day,
                           EXTRACT(DAY FROM (month_start + INTERVAL '1 month'
                               - INTERVAL '1 day'))::int) - 1) AS statement_this_month,
                    ((month_start - INTERVAL '1 month')::date
                       + LEAST(statement_day,
                           EXTRACT(DAY FROM (month_start - 1))::int) - 1)
                        AS statement_previous_month,
                    ((month_start + INTERVAL '1 month')::date
                       + LEAST(statement_day,
                           EXTRACT(DAY FROM (month_start + INTERVAL '2 months'
                               - INTERVAL '1 day'))::int) - 1)
                        AS statement_next_month
             FROM cards
         ),
         cycles AS (
             SELECT cycle_days.*,
                    CASE WHEN today >= statement_this_month
                         THEN statement_this_month + 1
                         ELSE statement_previous_month + 1
                    END AS cycle_start,
                    CASE WHEN today >= statement_this_month
                         THEN statement_next_month
                         ELSE statement_this_month
                    END AS next_statement_date
             FROM cycle_days
         ),
         loans AS (
             SELECT DISTINCT ON (source_id)
                    source_id, outstanding_amount, monthly_emi
             FROM public.credit_card_loans
             WHERE user_id = $1 AND active = TRUE
             ORDER BY source_id, created_at DESC
         ),
         cycle_spend AS (
             SELECT txn.source_id,
                    SUM(CASE
                        WHEN txn.direction = 'out' THEN COALESCE(txn.amount, 0)
                        WHEN txn.direction = 'in' THEN -COALESCE(txn.amount, 0)
                        ELSE 0
                    END) AS amount
             FROM public.transactions AS txn
             JOIN cycles ON cycles.id = txn.source_id
             WHERE txn.user_id = $1 AND cycles.cycle_configured
               AND txn.transaction_date >= cycles.cycle_start
               AND txn.transaction_date <= cycles.today
               AND COALESCE(txn.category, '') <> 'transfer'
               AND NOT COALESCE(txn.is_previous_card_bill, FALSE)
               AND COALESCE(txn.affects_source_balance, TRUE)
             GROUP BY txn.source_id
         )
         SELECT cycles.id AS source_id, cycles.name AS source_name,
                ROUND(GREATEST(
                    LEAST(COALESCE(loans.monthly_emi, 0),
                          GREATEST(COALESCE(loans.outstanding_amount, 0), 0))
                    + CASE WHEN cycles.cycle_configured
                           THEN COALESCE(cycle_spend.amount, 0)
                           ELSE 0 END,
                    0
                ) * 100)::text AS expected_bill_paise,
                CASE WHEN cycles.cycle_configured
                     THEN cycles.next_statement_date::text END AS statement_date,
                CASE WHEN cycles.cycle_configured
                     THEN (cycles.next_statement_date
                           + COALESCE(cycles.payment_due_days, 0))::text END AS due_date
         FROM cycles
         LEFT JOIN loans ON loans.source_id = cycles.id
         LEFT JOIN cycle_spend ON cycle_spend.source_id = cycles.id
         ORDER BY cycles.name, cycles.id",
    )
    .bind(user.user_id)
    .fetch_all(&mut *transaction)
    .await;

    let mut card_forecasts = Vec::new();
    if let Ok(rows) = card_forecast_rows {
        for row in rows {
            card_forecasts.push(CardForecast {
                source_id: row
                    .try_get::<i32, _>("source_id")
                    .map_err(|_| error_response(StatusCode::SERVICE_UNAVAILABLE, "database_unavailable"))?
                    .to_string(),
                source_name: row
                    .try_get("source_name")
                    .map_err(|_| error_response(StatusCode::SERVICE_UNAVAILABLE, "database_unavailable"))?,
                expected_bill_paise: row
                    .try_get("expected_bill_paise")
                    .map_err(|_| error_response(StatusCode::SERVICE_UNAVAILABLE, "database_unavailable"))?,
                statement_date: row
                    .try_get("statement_date")
                    .map_err(|_| error_response(StatusCode::SERVICE_UNAVAILABLE, "database_unavailable"))?,
                due_date: row
                    .try_get("due_date")
                    .map_err(|_| error_response(StatusCode::SERVICE_UNAVAILABLE, "database_unavailable"))?,
            });
        }
    } else {
        tracing::warn!("dashboard credit-card forecasts unavailable");
    }

    let fixed_commitment_rows = sqlx::query(
        "WITH clock AS (
             SELECT (now() AT TIME ZONE 'Asia/Kolkata')::date AS today
         ),
         horizon AS (
             SELECT today, today + 31 AS cutoff,
                    date_trunc('month', today)::date AS first_month,
                    date_trunc('month', today + 31)::date AS last_month
             FROM clock
         ),
         months AS (
             SELECT generate_series(first_month, last_month, INTERVAL '1 month')::date
                        AS month_start,
                    today, cutoff
             FROM horizon
         ),
         dated_fixed AS (
             SELECT fixed.id, fixed.user_id, fixed.name, fixed.amount,
                    fixed.kind, fixed.due_day, fixed.expiry_date,
                    months.month_start, months.today, months.cutoff,
                    months.month_start
                       + LEAST(fixed.due_day,
                           EXTRACT(DAY FROM (months.month_start + INTERVAL '1 month'
                               - INTERVAL '1 day'))::int) - 1 AS due_date
             FROM public.fixed_expenses AS fixed
             CROSS JOIN months
             WHERE fixed.user_id = $1 AND fixed.active = TRUE
         )
         SELECT CASE WHEN fixed.kind = 'investment' THEN 'investment' ELSE 'fixed' END
                    AS kind,
                fixed.name,
                ROUND(fixed.amount * 100)::text AS amount_paise,
                fixed.due_date::text AS due_date
         FROM dated_fixed AS fixed
         LEFT JOIN public.fixed_expense_payments AS payment
           ON payment.fixed_expense_id = fixed.id
          AND payment.user_id = fixed.user_id
          AND payment.due_month = fixed.month_start
         WHERE payment.id IS NULL AND fixed.due_date <= fixed.cutoff
           AND fixed.due_date <= fixed.expiry_date
           AND fixed.today <= fixed.expiry_date
         ORDER BY fixed.due_date, fixed.name",
    )
    .bind(user.user_id)
    .fetch_all(&mut *transaction)
    .await;

    let mut upcoming_commitments = Vec::new();
    if let Ok(rows) = fixed_commitment_rows {
        for row in rows {
            upcoming_commitments.push(UpcomingCommitment {
                kind: row
                    .try_get("kind")
                    .map_err(|_| error_response(StatusCode::SERVICE_UNAVAILABLE, "database_unavailable"))?,
                name: row
                    .try_get("name")
                    .map_err(|_| error_response(StatusCode::SERVICE_UNAVAILABLE, "database_unavailable"))?,
                amount_paise: row
                    .try_get("amount_paise")
                    .map_err(|_| error_response(StatusCode::SERVICE_UNAVAILABLE, "database_unavailable"))?,
                due_date: row
                    .try_get("due_date")
                    .map_err(|_| error_response(StatusCode::SERVICE_UNAVAILABLE, "database_unavailable"))?,
            });
        }
    } else {
        tracing::warn!("dashboard fixed commitments unavailable");
    }

    for forecast in &card_forecasts {
        if let Some(due_date) = forecast.due_date.as_ref()
            && due_date >= &local_today
            && due_date <= &commitment_cutoff
            && forecast
                .expected_bill_paise
                .parse::<i128>()
                .unwrap_or_default()
                > 0
        {
            upcoming_commitments.push(UpcomingCommitment {
                kind: "credit_card".to_owned(),
                name: format!("{} card bill", forecast.source_name),
                amount_paise: forecast.expected_bill_paise.clone(),
                due_date: due_date.clone(),
            });
        }
    }
    upcoming_commitments.sort_by(|left, right| {
        (&left.due_date, &left.name).cmp(&(&right.due_date, &right.name))
    });

    let recent_rows = sqlx::query(
        "SELECT txn.id, txn.direction, txn.category,
                txn.expense_category, txn.investment_category,
                txn.source_id, ROUND(COALESCE(txn.amount, 0) * 100)::text
                    AS amount_paise,
                txn.currency, txn.description,
                txn.transaction_date::text AS txn_date,
                source.name AS source_name, source.source_type
         FROM public.transactions AS txn
         LEFT JOIN public.user_sources AS source
           ON source.id = txn.source_id AND source.user_id = txn.user_id
         WHERE txn.user_id = $1
           AND ($2::date IS NULL OR txn.transaction_date >= $2::date)
         ORDER BY txn.transaction_date DESC, txn.created_at DESC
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
            id: row.try_get("id").map_err(|_| {
                error_response(StatusCode::SERVICE_UNAVAILABLE, "database_unavailable")
            })?,
            direction: row.try_get("direction").map_err(|_| {
                error_response(StatusCode::SERVICE_UNAVAILABLE, "database_unavailable")
            })?,
            category: row.try_get("category").map_err(|_| {
                error_response(StatusCode::SERVICE_UNAVAILABLE, "database_unavailable")
            })?,
            expense_category: row.try_get("expense_category").map_err(|_| {
                error_response(StatusCode::SERVICE_UNAVAILABLE, "database_unavailable")
            })?,
            investment_category: row.try_get("investment_category").map_err(|_| {
                error_response(StatusCode::SERVICE_UNAVAILABLE, "database_unavailable")
            })?,
            source_id,
            amount_paise: row.try_get("amount_paise").map_err(|_| {
                error_response(StatusCode::SERVICE_UNAVAILABLE, "database_unavailable")
            })?,
            currency: row
                .try_get::<Option<String>, _>("currency")
                .map_err(|_| {
                    error_response(StatusCode::SERVICE_UNAVAILABLE, "database_unavailable")
                })?
                .unwrap_or_else(|| "INR".to_owned()),
            description: row.try_get("description").map_err(|_| {
                error_response(StatusCode::SERVICE_UNAVAILABLE, "database_unavailable")
            })?,
            transaction_date: row.try_get("transaction_date").map_err(|_| {
                error_response(StatusCode::SERVICE_UNAVAILABLE, "database_unavailable")
            })?,
            source_name: row.try_get("source_name").map_err(|_| {
                error_response(StatusCode::SERVICE_UNAVAILABLE, "database_unavailable")
            })?,
            source_type: row.try_get("source_type").map_err(|_| {
                error_response(StatusCode::SERVICE_UNAVAILABLE, "database_unavailable")
            })?,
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
            card_forecasts: card_forecasts.clone(),
            upcoming_commitments: upcoming_commitments.clone(),
        },
        card_forecasts,
        upcoming_commitments,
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
