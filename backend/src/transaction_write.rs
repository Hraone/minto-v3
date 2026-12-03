//! Authenticated atomic personal transaction creation.
//!
//! Uses the V2-installed SECURITY INVOKER RPC; it never falls back to
//! non-atomic inserts. The RPC must exist and the authenticated role must
//! retain its deployed grant. This handler does not run migrations.

use axum::{Extension, Json, extract::State, http::StatusCode};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::{
    AppState,
    auth::AuthenticatedUser,
    money::{AmountParseError, ParsedAmount, parse_v2_amount},
    user_transaction::begin_user_transaction,
};

#[derive(Deserialize)]
pub(super) struct CreateTransactionRequest {
    amount: Option<String>,
    direction: Option<String>,
    category: Option<String>,
    expense_category: Option<String>,
    investment_category: Option<String>,
    counterparty: Option<String>,
    source_id: Option<String>,
    source_type_filter: Option<String>,
    notes: Option<String>,
    transaction_date: Option<String>,
    submission_key: Option<String>,
}

#[derive(Serialize)]
pub(super) struct CreateTransactionResponse {
    ok: bool,
    message: &'static str,
    entry_id: i32,
}

#[derive(Serialize)]
pub(super) struct ApiError {
    code: &'static str,
    message: &'static str,
}

fn error_response(
    status: StatusCode,
    code: &'static str,
    message: &'static str,
) -> (StatusCode, Json<ApiError>) {
    (status, Json(ApiError { code, message }))
}

fn validation_error(message: &'static str) -> (StatusCode, Json<ApiError>) {
    error_response(StatusCode::BAD_REQUEST, "invalid_transaction", message)
}

fn fixed_categories(kind: &str) -> &'static [&'static str] {
    match kind {
        "expense" => &[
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
        ],
        "investment" => &[
            "mutual_fund",
            "stocks",
            "sip",
            "fixed_deposit",
            "recurring_deposit",
            "gold",
            "ppf_nps",
            "crypto",
            "other",
        ],
        _ => &[],
    }
}

fn parse_iso_date(raw: &str) -> Option<String> {
    let value = raw.trim();
    if value.is_empty() {
        return None;
    }

    let is_iso = value.len() == 10
        && value.as_bytes().get(4) == Some(&b'-')
        && value.as_bytes().get(7) == Some(&b'-');
    let (year, month, day) = if is_iso {
        let mut parts = value.split('-');
        let year = parts.next()?.parse::<i32>().ok()?;
        let month = parts.next()?.parse::<u32>().ok()?;
        let day = parts.next()?.parse::<u32>().ok()?;
        if parts.next().is_some() {
            return None;
        }
        (year, month, day)
    } else {
        let mut parts = value.split('-');
        let day = parts.next()?.parse::<u32>().ok()?;
        let month = match parts.next()?.to_ascii_uppercase().as_str() {
            "JAN" => 1,
            "FEB" => 2,
            "MAR" => 3,
            "APR" => 4,
            "MAY" => 5,
            "JUN" => 6,
            "JUL" => 7,
            "AUG" => 8,
            "SEP" => 9,
            "OCT" => 10,
            "NOV" => 11,
            "DEC" => 12,
            _ => return None,
        };
        let year = parts.next()?.parse::<i32>().ok()?;
        if parts.next().is_some() {
            return None;
        }
        (year, month, day)
    };

    if !(1..=9999).contains(&year) || !(1..=12).contains(&month) {
        return None;
    }
    let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    let days_in_month = match month {
        2 if leap => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    };
    if day == 0 || day > days_in_month {
        return None;
    }
    Some(format!("{year:04}-{month:02}-{day:02}"))
}

fn amount_decimal(amount_paise: u64) -> String {
    format!("{}.{:02}", amount_paise / 100, amount_paise % 100)
}

async fn category_is_allowed(
    transaction: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    user_id: uuid::Uuid,
    kind: &str,
    name: &str,
) -> Result<bool, sqlx::Error> {
    if fixed_categories(kind).contains(&name) {
        return Ok(true);
    }

    sqlx::query_scalar::<_, bool>(
        "SELECT EXISTS (SELECT 1 FROM public.user_categories \
         WHERE user_id = $1 AND kind = $2 AND name = $3)",
    )
    .bind(user_id)
    .bind(kind)
    .bind(name)
    .fetch_one(&mut **transaction)
    .await
}

pub(super) async fn create_transaction(
    State(state): State<AppState>,
    Extension(user): Extension<AuthenticatedUser>,
    Json(request): Json<CreateTransactionRequest>,
) -> Result<Json<CreateTransactionResponse>, (StatusCode, Json<ApiError>)> {
    let amount_paise = match parse_v2_amount(request.amount.as_deref(), false) {
        Ok(ParsedAmount::Paise(amount)) => amount,
        Ok(ParsedAmount::Missing) => {
            return Err(validation_error("Enter an amount greater than zero."));
        }
        Err(
            AmountParseError::InvalidNumber
            | AmountParseError::Negative
            | AmountParseError::Zero
            | AmountParseError::AboveLimit,
        ) => return Err(validation_error("Enter an amount greater than zero.")),
    };

    let direction = request.direction.as_deref().unwrap_or("out");
    let Some(category) = request.category.as_deref() else {
        return Err(validation_error("Choose In or Out and a transaction type."));
    };
    if !matches!(direction, "in" | "out")
        || !matches!(
            category,
            "expense" | "income" | "investment" | "lending" | "transfer"
        )
    {
        return Err(validation_error("Choose In or Out and a transaction type."));
    }
    let expense_category = request
        .expense_category
        .as_deref()
        .filter(|value| !value.is_empty());
    let investment_category = request
        .investment_category
        .as_deref()
        .filter(|value| !value.is_empty());
    if category == "expense" && expense_category.is_none() {
        return Err(validation_error("Choose an expense category."));
    }
    if category == "investment" && investment_category.is_none() {
        return Err(validation_error("Choose an investment category."));
    }
    let counterparty = request
        .counterparty
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty());
    if category == "lending" && counterparty.is_none() {
        return Err(validation_error(
            "Add who the money was lent to or came back from.",
        ));
    }
    let Some(pool) = state.database.as_ref() else {
        return Err(error_response(
            StatusCode::SERVICE_UNAVAILABLE,
            "database_unavailable",
            "Transactions are temporarily unavailable.",
        ));
    };
    let mut transaction = begin_user_transaction(pool, &user).await.map_err(|_| {
        error_response(
            StatusCode::SERVICE_UNAVAILABLE,
            "database_unavailable",
            "Transactions are temporarily unavailable.",
        )
    })?;

    if let Some(name) = expense_category.filter(|_| category == "expense") {
        let valid = category_is_allowed(&mut transaction, user.user_id, "expense", name)
            .await
            .map_err(|_| {
                error_response(
                    StatusCode::SERVICE_UNAVAILABLE,
                    "database_unavailable",
                    "Transactions are temporarily unavailable.",
                )
            })?;
        if !valid {
            return Err(validation_error("Choose a valid expense category."));
        }
    }
    if let Some(name) = investment_category.filter(|_| category == "investment") {
        let valid = category_is_allowed(&mut transaction, user.user_id, "investment", name)
            .await
            .map_err(|_| {
                error_response(
                    StatusCode::SERVICE_UNAVAILABLE,
                    "database_unavailable",
                    "Transactions are temporarily unavailable.",
                )
            })?;
        if !valid {
            return Err(validation_error("Choose a valid investment category."));
        }
    }

    if request.source_type_filter.as_deref() != Some("savings")
        && request.source_type_filter.as_deref() != Some("credit_card")
    {
        return Err(validation_error(
            "Choose whether this entry uses cash/bank or a card.",
        ));
    }

    let transaction_date = match request
        .transaction_date
        .as_deref()
        .filter(|value| !value.is_empty())
    {
        Some(raw) => Some(
            parse_iso_date(raw).ok_or_else(|| validation_error("That date doesn't look right."))?,
        ),
        None => None,
    };

    let source_id_text = request
        .source_id
        .as_deref()
        .filter(|value| !value.is_empty())
        .ok_or_else(|| validation_error("Choose a cash/bank account or card."))?;
    let source_id = source_id_text
        .parse::<i32>()
        .ok()
        .filter(|value| *value > 0)
        .ok_or_else(|| validation_error("Pick one of your accounts."))?;
    let source_type = sqlx::query_scalar::<_, String>(
        "SELECT source_type FROM public.user_sources \
         WHERE id = $1 AND user_id = $2 AND active = TRUE LIMIT 1",
    )
    .bind(source_id)
    .bind(user.user_id)
    .fetch_optional(&mut *transaction)
    .await
    .map_err(|_| {
        error_response(
            StatusCode::SERVICE_UNAVAILABLE,
            "database_unavailable",
            "Transactions are temporarily unavailable.",
        )
    })?;
    let Some(source_type) = source_type else {
        return Err(validation_error("Pick one of your active accounts."));
    };
    let source_matches = match request.source_type_filter.as_deref() {
        Some("savings") => matches!(source_type.as_str(), "savings" | "cash"),
        Some("credit_card") => source_type == "credit_card",
        _ => false,
    };
    if !source_matches {
        return Err(validation_error(
            "Choose an account matching the selected source type.",
        ));
    }

    let amount = amount_decimal(amount_paise);
    let notes = request
        .notes
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty());
    let entry_text = notes
        .map(str::to_owned)
        .unwrap_or_else(|| format!("{direction} {amount} {category}"));
    let mut transaction_data = json!({
        "currency": "INR",
        "direction": direction,
        "category": category,
        "expense_category": if category == "expense" { expense_category } else { None },
        "investment_category": if category == "investment" { investment_category } else { None },
        "counterparty": if category == "lending" { counterparty } else { None },
        "source_id": source_id,
        "amount": amount,
        "description": notes,
        "raw_text": notes,
    });
    if let Some(date) = transaction_date {
        transaction_data["transaction_date"] = Value::String(date);
    }
    let idempotency_key = request
        .submission_key
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty());

    let entry_id = sqlx::query_scalar::<_, i32>(
        "SELECT public.create_minto_personal_transaction($1, $2, $3, $4)",
    )
    .bind(user.user_id)
    .bind(entry_text)
    .bind(transaction_data)
    .bind(idempotency_key)
    .fetch_one(&mut *transaction)
    .await
    .map_err(|_| {
        error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            "transaction_save_failed",
            "Couldn't save that entry. Please try again.",
        )
    })?;

    transaction.commit().await.map_err(|_| {
        error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            "transaction_save_failed",
            "Couldn't save that entry. Please try again.",
        )
    })?;

    Ok(Json(CreateTransactionResponse {
        ok: true,
        message: "Saved.",
        entry_id,
    }))
}

#[cfg(test)]
mod tests {
    use super::{amount_decimal, fixed_categories, parse_iso_date};

    #[test]
    fn validates_and_normalizes_iso_and_legacy_ui_dates() {
        assert_eq!(parse_iso_date("2026-12-03").as_deref(), Some("2026-12-03"));
        assert_eq!(parse_iso_date("3-DEC-2026").as_deref(), Some("2026-12-03"));
        assert_eq!(parse_iso_date("29-FEB-2024").as_deref(), Some("2024-02-29"));
        assert_eq!(parse_iso_date("29-FEB-2025"), None);
        assert_eq!(parse_iso_date("2026-02-30"), None);
    }

    #[test]
    fn emits_exact_rupee_decimal_for_rpc_and_loads_v2_fixed_categories() {
        assert_eq!(amount_decimal(0), "0.00");
        assert_eq!(amount_decimal(12_345), "123.45");
        assert!(fixed_categories("expense").contains(&"food"));
        assert!(fixed_categories("investment").contains(&"ppf_nps"));
        assert!(!fixed_categories("lending").contains(&"other"));
    }
}
