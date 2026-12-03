//! Authenticated, read-only source balances for Phase 4.
//!
//! Every read runs inside the transaction-local Supabase user/RLS context and
//! repeats the authenticated user filter. Amounts are emitted as paise strings
//! so clients cannot lose precision in JavaScript number conversion.

use axum::{Extension, Json, extract::State, http::StatusCode};
use serde::Serialize;
use sqlx::Row;

use crate::{
    AppState,
    auth::AuthenticatedUser,
    source_accounts::{
        AccountBalance, AccountSource, Direction, SourceBalanceError, SourceKind,
        SourceTransaction, compute_source_balances,
    },
    user_transaction::begin_user_transaction,
};

#[derive(Serialize)]
pub(super) struct ApiError {
    code: &'static str,
}

#[derive(Serialize)]
struct SourceBalanceView {
    id: String,
    name: String,
    source_type: &'static str,
    account_identifier: Option<String>,
    account_identifier_position: Option<String>,
    opening_balance_paise: String,
    minimum_balance_paise: String,
    credit_limit_paise: Option<String>,
    statement_day: Option<i32>,
    payment_due_days: Option<i32>,
    billing_cycle_enabled: bool,
    balance_paise: Option<String>,
    outstanding_paise: Option<String>,
    limit_left_paise: Option<String>,
    below_minimum: bool,
}

#[derive(Serialize)]
pub(super) struct SourceBalancesResponse {
    sources: Vec<SourceBalanceView>,
}

struct SourceRow {
    id: i32,
    name: String,
    source_type: &'static str,
    account_identifier: Option<String>,
    account_identifier_position: Option<String>,
    statement_day: Option<i32>,
    payment_due_days: Option<i32>,
    billing_cycle_enabled: bool,
    source: AccountSource,
}

fn source_kind(value: &str) -> Option<(SourceKind, &'static str)> {
    match value {
        "savings" => Some((SourceKind::Savings, "savings")),
        "cash" => Some((SourceKind::Cash, "cash")),
        "credit_card" => Some((SourceKind::CreditCard, "credit_card")),
        _ => None,
    }
}

fn paise_string(value: Option<i128>) -> Option<String> {
    value.map(|value| value.to_string())
}

fn unsigned_paise_string(value: Option<u128>) -> Option<String> {
    value.map(|value| value.to_string())
}

fn balance_view(source: &SourceRow, balance: &AccountBalance) -> SourceBalanceView {
    SourceBalanceView {
        id: source.id.to_string(),
        name: source.name.clone(),
        source_type: source.source_type,
        account_identifier: source.account_identifier.clone(),
        account_identifier_position: source.account_identifier_position.clone(),
        opening_balance_paise: source.source.opening_balance_paise.to_string(),
        minimum_balance_paise: source.source.minimum_balance_paise.to_string(),
        credit_limit_paise: source.source.credit_limit_paise.map(|value| value.to_string()),
        statement_day: source.statement_day,
        payment_due_days: source.payment_due_days,
        billing_cycle_enabled: source.billing_cycle_enabled,
        balance_paise: paise_string(balance.balance_paise),
        outstanding_paise: unsigned_paise_string(balance.outstanding_paise),
        limit_left_paise: unsigned_paise_string(balance.limit_left_paise),
        below_minimum: balance.below_minimum,
    }
}

fn parse_paise(value: &str) -> Result<u64, SourceBalanceError> {
    value
        .parse::<u64>()
        .map_err(|_| SourceBalanceError::Overflow)
}

fn error_response(status: StatusCode, code: &'static str) -> (StatusCode, Json<ApiError>) {
    (status, Json(ApiError { code }))
}

pub(super) async fn source_balances(
    State(state): State<AppState>,
    Extension(user): Extension<AuthenticatedUser>,
) -> Result<Json<SourceBalancesResponse>, (StatusCode, Json<ApiError>)> {
    let Some(pool) = state.database.as_ref() else {
        return Err(error_response(
            StatusCode::SERVICE_UNAVAILABLE,
            "database_unavailable",
        ));
    };
    let mut transaction = begin_user_transaction(pool, &user)
        .await
        .map_err(|_| error_response(StatusCode::SERVICE_UNAVAILABLE, "database_unavailable"))?;

    let source_rows = sqlx::query(
        "SELECT id, name, source_type, account_identifier, account_identifier_position, \
         statement_day, payment_due_days, COALESCE(billing_cycle_enabled, FALSE) AS billing_cycle_enabled, \
         round(COALESCE(opening_balance, 0) * 100)::text AS opening_paise, \
         round(COALESCE(minimum_balance, 0) * 100)::text AS minimum_paise, \
         CASE WHEN credit_limit IS NULL OR credit_limit <= 0 THEN NULL \
              ELSE round(credit_limit * 100)::text END AS credit_limit_paise \
         FROM public.user_sources \
         WHERE user_id = $1 AND active = TRUE \
         ORDER BY name, id",
    )
    .bind(user.user_id)
    .fetch_all(&mut *transaction)
    .await
    .map_err(|_| error_response(StatusCode::SERVICE_UNAVAILABLE, "database_unavailable"))?;

    let mut sources = Vec::with_capacity(source_rows.len());
    for row in source_rows {
        let source_type: String = row
            .try_get("source_type")
            .map_err(|_| error_response(StatusCode::SERVICE_UNAVAILABLE, "database_unavailable"))?;
        let Some((kind, response_type)) = source_kind(&source_type) else {
            tracing::error!(source_type, "Unsupported source type encountered");
            return Err(error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "unsupported_source_type",
            ));
        };
        let opening = row
            .try_get::<String, _>("opening_paise")
            .ok()
            .and_then(|value| parse_paise(&value).ok())
            .ok_or_else(|| {
                error_response(StatusCode::SERVICE_UNAVAILABLE, "database_unavailable")
            })?;
        let minimum = row
            .try_get::<String, _>("minimum_paise")
            .ok()
            .and_then(|value| parse_paise(&value).ok())
            .ok_or_else(|| {
                error_response(StatusCode::SERVICE_UNAVAILABLE, "database_unavailable")
            })?;
        let credit_limit = row
            .try_get::<Option<String>, _>("credit_limit_paise")
            .ok()
            .flatten()
            .map(|value| parse_paise(&value))
            .transpose()
            .map_err(|_| error_response(StatusCode::SERVICE_UNAVAILABLE, "database_unavailable"))?;

        sources.push(SourceRow {
            id: row.try_get("id").map_err(|_| {
                error_response(StatusCode::SERVICE_UNAVAILABLE, "database_unavailable")
            })?,
            name: row.try_get("name").map_err(|_| {
                error_response(StatusCode::SERVICE_UNAVAILABLE, "database_unavailable")
            })?,
            source_type: response_type,
            account_identifier: row.try_get("account_identifier").map_err(|_| {
                error_response(StatusCode::SERVICE_UNAVAILABLE, "database_unavailable")
            })?,
            account_identifier_position: row
                .try_get("account_identifier_position")
                .map_err(|_| {
                    error_response(StatusCode::SERVICE_UNAVAILABLE, "database_unavailable")
                })?,
            statement_day: row.try_get("statement_day").map_err(|_| {
                error_response(StatusCode::SERVICE_UNAVAILABLE, "database_unavailable")
            })?,
            payment_due_days: row.try_get("payment_due_days").map_err(|_| {
                error_response(StatusCode::SERVICE_UNAVAILABLE, "database_unavailable")
            })?,
            billing_cycle_enabled: row.try_get("billing_cycle_enabled").map_err(|_| {
                error_response(StatusCode::SERVICE_UNAVAILABLE, "database_unavailable")
            })?,
            source: AccountSource {
                id: row
                    .try_get::<i32, _>("id")
                    .map_err(|_| {
                        error_response(StatusCode::SERVICE_UNAVAILABLE, "database_unavailable")
                    })?
                    .to_string(),
                kind,
                opening_balance_paise: opening,
                minimum_balance_paise: minimum,
                credit_limit_paise: credit_limit,
            },
        });
    }

    let flow_rows = sqlx::query(
        "SELECT source_id, direction, sum(round(amount * 100))::text AS total_paise \
         FROM public.transactions \
         WHERE user_id = $1 AND source_id IS NOT NULL AND amount IS NOT NULL \
           AND affects_source_balance IS DISTINCT FROM FALSE \
         GROUP BY source_id, direction",
    )
    .bind(user.user_id)
    .fetch_all(&mut *transaction)
    .await
    .map_err(|_| error_response(StatusCode::SERVICE_UNAVAILABLE, "database_unavailable"))?;

    let mut transactions = Vec::with_capacity(flow_rows.len());
    for row in flow_rows {
        let direction: String = row
            .try_get("direction")
            .map_err(|_| error_response(StatusCode::SERVICE_UNAVAILABLE, "database_unavailable"))?;
        let direction = match direction.as_str() {
            "in" => Direction::In,
            "out" => Direction::Out,
            // V2 ignores non-flow directions for source balance purposes.
            _ => continue,
        };
        let source_id: i32 = row
            .try_get("source_id")
            .map_err(|_| error_response(StatusCode::SERVICE_UNAVAILABLE, "database_unavailable"))?;
        let amount_paise = row
            .try_get::<String, _>("total_paise")
            .ok()
            .and_then(|value| parse_paise(&value).ok())
            .ok_or_else(|| {
                error_response(StatusCode::SERVICE_UNAVAILABLE, "database_unavailable")
            })?;
        transactions.push(SourceTransaction {
            source_id: Some(source_id.to_string()),
            amount_paise,
            direction,
            affects_source_balance: Some(true),
        });
    }

    let balances = compute_source_balances(
        &sources
            .iter()
            .map(|source| source.source.clone())
            .collect::<Vec<_>>(),
        &transactions,
    )
    .map_err(|_| error_response(StatusCode::SERVICE_UNAVAILABLE, "database_unavailable"))?;

    transaction
        .commit()
        .await
        .map_err(|_| error_response(StatusCode::SERVICE_UNAVAILABLE, "database_unavailable"))?;

    let views = sources
        .iter()
        .zip(&balances)
        .map(|(source, balance)| balance_view(source, balance))
        .collect();
    Ok(Json(SourceBalancesResponse { sources: views }))
}

#[cfg(test)]
mod tests {
    use super::{SourceRow, balance_view, source_kind};
    use crate::source_accounts::{AccountBalance, AccountSource, SourceKind};

    #[test]
    fn recognizes_v2_source_types_and_rejects_unknown_values() {
        assert_eq!(
            source_kind("savings"),
            Some((SourceKind::Savings, "savings"))
        );
        assert_eq!(source_kind("cash"), Some((SourceKind::Cash, "cash")));
        assert_eq!(
            source_kind("credit_card"),
            Some((SourceKind::CreditCard, "credit_card"))
        );
        assert_eq!(source_kind("crypto"), None);
    }

    #[test]
    fn serializes_large_paise_values_as_precision_safe_strings() {
        let source = SourceRow {
            id: 5,
            name: "Main account".to_owned(),
            source_type: "savings",
            account_identifier: Some("0042".to_owned()),
            account_identifier_position: Some("last".to_owned()),
            statement_day: None,
            payment_due_days: None,
            billing_cycle_enabled: false,
            source: AccountSource {
                id: "5".to_owned(),
                kind: SourceKind::Savings,
                opening_balance_paise: 0,
                minimum_balance_paise: 0,
                credit_limit_paise: None,
            },
        };
        let balance = AccountBalance {
            source_id: "5".to_owned(),
            kind: SourceKind::Savings,
            balance_paise: Some(-1_234_567_890_123_456_789),
            outstanding_paise: None,
            limit_left_paise: None,
            below_minimum: true,
        };

        let view = balance_view(&source, &balance);
        assert_eq!(view.balance_paise.as_deref(), Some("-1234567890123456789"));
        assert_eq!(view.account_identifier.as_deref(), Some("0042"));
        assert_eq!(view.opening_balance_paise, "0");
        assert_eq!(view.minimum_balance_paise, "0");
        assert_eq!(view.outstanding_paise, None);
        assert!(view.below_minimum);
    }
}
