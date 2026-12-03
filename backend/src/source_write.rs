//! Authenticated account-source creation for savings, cash, and credit cards.

use axum::{
    Extension, Json,
    extract::{Path, State},
    http::StatusCode,
};
use serde::{Deserialize, Serialize};

use crate::{
    AppState,
    auth::AuthenticatedUser,
    money::{AmountParseError, ParsedAmount, parse_v2_amount},
    user_transaction::begin_user_transaction,
};

#[derive(Deserialize)]
pub(super) struct CreateSourceRequest {
    name: Option<String>,
    source_type: Option<String>,
    account_identifier: Option<String>,
    account_identifier_position: Option<String>,
    opening_balance: Option<String>,
    minimum_balance: Option<String>,
    cash_opening_balance: Option<String>,
    credit_limit: Option<String>,
    outstanding: Option<String>,
    statement_day: Option<String>,
    payment_due_days: Option<String>,
}

#[derive(Serialize)]
pub(super) struct CreateSourceResponse {
    id: i32,
    name: String,
    source_type: String,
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

fn parse_optional_amount(raw: Option<&str>, default: Option<u64>) -> Result<Option<u64>, ()> {
    match parse_v2_amount(raw, true) {
        Ok(ParsedAmount::Paise(value)) => Ok(Some(value)),
        Ok(ParsedAmount::Missing) => Ok(default),
        Err(
            AmountParseError::InvalidNumber
            | AmountParseError::Negative
            | AmountParseError::Zero
            | AmountParseError::AboveLimit,
        ) => Err(()),
    }
}

fn decimal_amount(value: u64) -> String {
    format!("{}.{:02}", value / 100, value % 100)
}

fn normalize_name(value: &str) -> String {
    value.trim().chars().take(60).collect()
}

fn account_identifier_is_valid(value: &str) -> bool {
    value.is_empty() || (value.len() == 4 && value.bytes().all(|byte| byte.is_ascii_digit()))
}

fn parse_card_cycle(
    statement_day: Option<&str>,
    payment_due_days: Option<&str>,
) -> (Option<i32>, Option<i32>) {
    let parse = |value: Option<&str>| {
        value
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(str::parse::<i32>)
            .transpose()
    };
    match (parse(statement_day), parse(payment_due_days)) {
        (Ok(statement_day), Ok(payment_due_days)) => (statement_day, payment_due_days),
        _ => (None, None),
    }
}

pub(super) async fn create_source(
    State(state): State<AppState>,
    Extension(user): Extension<AuthenticatedUser>,
    Json(request): Json<CreateSourceRequest>,
) -> Result<Json<CreateSourceResponse>, (StatusCode, Json<ApiError>)> {
    let name = request
        .name
        .as_deref()
        .map(normalize_name)
        .unwrap_or_default();
    let Some(source_type) = request.source_type.as_deref() else {
        return Err(error_response(
            StatusCode::BAD_REQUEST,
            "invalid_source",
            "Add a name and choose an account type.",
        ));
    };
    if name.is_empty() || !matches!(source_type, "savings" | "cash" | "credit_card") {
        return Err(error_response(
            StatusCode::BAD_REQUEST,
            "invalid_source",
            "Add a name and choose an account type.",
        ));
    }

    let identifier = request.account_identifier.as_deref().unwrap_or("").trim();
    if !account_identifier_is_valid(identifier) {
        return Err(error_response(
            StatusCode::BAD_REQUEST,
            "invalid_source",
            "Enter exactly four digits, or leave the identifier blank.",
        ));
    }
    let identifier_position = request
        .account_identifier_position
        .as_deref()
        .unwrap_or("last");
    if !matches!(identifier_position, "first" | "last") {
        return Err(error_response(
            StatusCode::BAD_REQUEST,
            "invalid_source",
            "Choose whether the identifier uses the first or last four digits.",
        ));
    }

    let zero = Some(0_u64);
    let opening = match source_type {
        "savings" => parse_optional_amount(request.opening_balance.as_deref(), zero),
        "cash" => parse_optional_amount(request.cash_opening_balance.as_deref(), zero),
        "credit_card" => parse_optional_amount(request.outstanding.as_deref(), zero),
        _ => unreachable!(),
    }
    .map_err(|_| {
        error_response(
            StatusCode::BAD_REQUEST,
            "invalid_source",
            "Check the amounts. They must be plain numbers, zero or more.",
        )
    })?
    .ok_or_else(|| {
        error_response(
            StatusCode::BAD_REQUEST,
            "invalid_source",
            "Check the amounts. They must be plain numbers, zero or more.",
        )
    })?;

    let minimum = if source_type == "savings" {
        Some(
            parse_optional_amount(request.minimum_balance.as_deref(), zero)
                .map_err(|_| {
                    error_response(
                        StatusCode::BAD_REQUEST,
                        "invalid_source",
                        "Check the amounts. They must be plain numbers, zero or more.",
                    )
                })?
                .ok_or_else(|| {
                    error_response(
                        StatusCode::BAD_REQUEST,
                        "invalid_source",
                        "Check the amounts. They must be plain numbers, zero or more.",
                    )
                })?,
        )
    } else {
        None
    };

    let credit_limit = if source_type == "credit_card" {
        let raw = request
            .credit_limit
            .as_deref()
            .filter(|value| !value.trim().is_empty());
        parse_optional_amount(raw, None).map_err(|_| {
            error_response(
                StatusCode::BAD_REQUEST,
                "invalid_source",
                "Check the amounts. They must be plain numbers, zero or more.",
            )
        })?
    } else {
        None
    };

    let (statement_day, payment_due_days) = if source_type == "credit_card" {
        let (day, due_days) = parse_card_cycle(
            request.statement_day.as_deref(),
            request.payment_due_days.as_deref(),
        );
        if day.is_some_and(|value| !(1..=31).contains(&value))
            || due_days.is_some_and(|value| !(0..=60).contains(&value))
        {
            return Err(error_response(
                StatusCode::BAD_REQUEST,
                "invalid_source",
                "Statement day must be 1–31 and payment due days must be 0–60.",
            ));
        }
        (day, due_days)
    } else {
        (None, None)
    };

    let Some(pool) = state.database.as_ref() else {
        return Err(error_response(
            StatusCode::SERVICE_UNAVAILABLE,
            "database_unavailable",
            "Account sources are temporarily unavailable.",
        ));
    };
    let mut transaction = begin_user_transaction(pool, &user).await.map_err(|_| {
        error_response(
            StatusCode::SERVICE_UNAVAILABLE,
            "database_unavailable",
            "Account sources are temporarily unavailable.",
        )
    })?;

    let insert_result = match source_type {
        "savings" => {
            sqlx::query_scalar::<_, i32>(
                "INSERT INTO public.user_sources \
                 (user_id, name, source_type, account_identifier, account_identifier_position, \
                  opening_balance, minimum_balance) \
                 VALUES ($1, $2, 'savings', $3, $4, $5::numeric, $6::numeric) RETURNING id",
            )
            .bind(user.user_id)
            .bind(&name)
            .bind(if identifier.is_empty() {
                None
            } else {
                Some(identifier)
            })
            .bind(identifier_position)
            .bind(decimal_amount(opening))
            .bind(decimal_amount(minimum.expect("savings minimum was validated")))
            .fetch_one(&mut *transaction)
            .await
        }
        "cash" => {
            sqlx::query_scalar::<_, i32>(
                "INSERT INTO public.user_sources \
                 (user_id, name, source_type, account_identifier, account_identifier_position, \
                  opening_balance) \
                 VALUES ($1, $2, 'cash', $3, $4, $5::numeric) RETURNING id",
            )
            .bind(user.user_id)
            .bind(&name)
            .bind(if identifier.is_empty() {
                None
            } else {
                Some(identifier)
            })
            .bind(identifier_position)
            .bind(decimal_amount(opening))
            .fetch_one(&mut *transaction)
            .await
        }
        "credit_card" => {
            sqlx::query_scalar::<_, i32>(
                "INSERT INTO public.user_sources \
                 (user_id, name, source_type, account_identifier, account_identifier_position, \
                  opening_balance, credit_limit, statement_day, payment_due_days, billing_cycle_enabled) \
                 VALUES ($1, $2, 'credit_card', $3, $4, $5::numeric, $6::numeric, $7, $8, $9) \
                 RETURNING id",
            )
            .bind(user.user_id)
            .bind(&name)
            .bind(if identifier.is_empty() {
                None
            } else {
                Some(identifier)
            })
            .bind(identifier_position)
            .bind(decimal_amount(opening))
            .bind(credit_limit.map(decimal_amount))
            .bind(statement_day)
            .bind(payment_due_days)
            .bind(statement_day.is_some())
            .fetch_one(&mut *transaction)
            .await
        }
        _ => unreachable!(),
    };

    let id = match insert_result {
        Ok(id) => id,
        Err(sqlx::Error::Database(error)) if error.code().as_deref() == Some("23505") => {
            return Err(error_response(
                StatusCode::CONFLICT,
                "source_already_exists",
                "An account with this name and identifier already exists.",
            ));
        }
        Err(_) => {
            return Err(error_response(
                StatusCode::SERVICE_UNAVAILABLE,
                "database_unavailable",
                "Account sources are temporarily unavailable.",
            ));
        }
    };
    transaction.commit().await.map_err(|_| {
        error_response(
            StatusCode::SERVICE_UNAVAILABLE,
            "database_unavailable",
            "Account sources are temporarily unavailable.",
        )
    })?;

    Ok(Json(CreateSourceResponse {
        id,
        name,
        source_type: source_type.to_owned(),
    }))
}

#[derive(Deserialize)]
pub(super) struct UpdateIdentifierRequest {
    account_identifier: Option<String>,
    account_identifier_position: Option<String>,
}

#[derive(Serialize)]
pub(super) struct UpdateIdentifierResponse {
    id: i32,
    updated: bool,
}

pub(super) async fn update_source_identifier(
    State(state): State<AppState>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(source_id): Path<i32>,
    Json(request): Json<UpdateIdentifierRequest>,
) -> Result<Json<UpdateIdentifierResponse>, (StatusCode, Json<ApiError>)> {
    let identifier = request.account_identifier.as_deref().unwrap_or("").trim();
    if !account_identifier_is_valid(identifier) {
        return Err(error_response(
            StatusCode::BAD_REQUEST,
            "invalid_source",
            "Enter exactly four digits, or leave the identifier blank.",
        ));
    }
    let position = request
        .account_identifier_position
        .as_deref()
        .unwrap_or("last");
    if !matches!(position, "first" | "last") {
        return Err(error_response(
            StatusCode::BAD_REQUEST,
            "invalid_source",
            "Choose whether the identifier uses the first or last four digits.",
        ));
    }

    let Some(pool) = state.database.as_ref() else {
        return Err(error_response(
            StatusCode::SERVICE_UNAVAILABLE,
            "database_unavailable",
            "Account sources are temporarily unavailable.",
        ));
    };
    let mut transaction = begin_user_transaction(pool, &user).await.map_err(|_| {
        error_response(
            StatusCode::SERVICE_UNAVAILABLE,
            "database_unavailable",
            "Account sources are temporarily unavailable.",
        )
    })?;

    let update = sqlx::query_scalar::<_, i32>(
        "UPDATE public.user_sources \
         SET account_identifier = $1, account_identifier_position = $2 \
         WHERE id = $3 AND user_id = $4 RETURNING id",
    )
    .bind(if identifier.is_empty() {
        None
    } else {
        Some(identifier)
    })
    .bind(position)
    .bind(source_id)
    .bind(user.user_id)
    .fetch_optional(&mut *transaction)
    .await;

    let updated_id = match update {
        Ok(Some(id)) => id,
        Ok(None) => {
            return Err(error_response(
                StatusCode::NOT_FOUND,
                "source_not_found",
                "That account could not be found.",
            ));
        }
        Err(sqlx::Error::Database(error)) if error.code().as_deref() == Some("23505") => {
            return Err(error_response(
                StatusCode::CONFLICT,
                "source_identifier_conflict",
                "An account with this name and identifier already exists.",
            ));
        }
        Err(_) => {
            return Err(error_response(
                StatusCode::SERVICE_UNAVAILABLE,
                "database_unavailable",
                "Account sources are temporarily unavailable.",
            ));
        }
    };

    transaction.commit().await.map_err(|_| {
        error_response(
            StatusCode::SERVICE_UNAVAILABLE,
            "database_unavailable",
            "Account sources are temporarily unavailable.",
        )
    })?;

    Ok(Json(UpdateIdentifierResponse {
        id: updated_id,
        updated: true,
    }))
}

#[derive(Deserialize)]
pub(super) struct UpdateCardCycleRequest {
    statement_day: Option<i32>,
    payment_due_days: Option<i32>,
}

#[derive(Serialize)]
pub(super) struct UpdateCardCycleResponse {
    id: i32,
    updated: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CardCycleInputError {
    MissingOrInvalid,
    OutOfRange,
}

fn validate_card_cycle_values(
    statement_day: Option<i32>,
    payment_due_days: Option<i32>,
) -> Result<(i32, i32), CardCycleInputError> {
    let (Some(statement_day), Some(payment_due_days)) = (statement_day, payment_due_days) else {
        return Err(CardCycleInputError::MissingOrInvalid);
    };
    if !(1..=31).contains(&statement_day) || !(0..=60).contains(&payment_due_days) {
        return Err(CardCycleInputError::OutOfRange);
    }
    Ok((statement_day, payment_due_days))
}

pub(super) async fn update_card_cycle(
    State(state): State<AppState>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(source_id): Path<i32>,
    Json(request): Json<UpdateCardCycleRequest>,
) -> Result<Json<UpdateCardCycleResponse>, (StatusCode, Json<ApiError>)> {
    let (statement_day, payment_due_days) =
        validate_card_cycle_values(request.statement_day, request.payment_due_days).map_err(
            |error| {
                let message = match error {
                    CardCycleInputError::MissingOrInvalid => {
                        "Enter a valid statement day and days until payment."
                    }
                    CardCycleInputError::OutOfRange => {
                        "Statement day must be 1–31 and payment due days must be 0–60."
                    }
                };
                error_response(StatusCode::BAD_REQUEST, "invalid_card_cycle", message)
            },
        )?;

    let Some(pool) = state.database.as_ref() else {
        return Err(error_response(
            StatusCode::SERVICE_UNAVAILABLE,
            "database_unavailable",
            "Account sources are temporarily unavailable.",
        ));
    };
    let mut transaction = begin_user_transaction(pool, &user).await.map_err(|_| {
        error_response(
            StatusCode::SERVICE_UNAVAILABLE,
            "database_unavailable",
            "Account sources are temporarily unavailable.",
        )
    })?;

    let update = sqlx::query_scalar::<_, i32>(
        "UPDATE public.user_sources \\
         SET statement_day = $1, payment_due_days = $2, billing_cycle_enabled = TRUE \\
         WHERE id = $3 AND user_id = $4 AND source_type = 'credit_card' RETURNING id",
    )
    .bind(statement_day)
    .bind(payment_due_days)
    .bind(source_id)
    .bind(user.user_id)
    .fetch_optional(&mut *transaction)
    .await;

    let updated_id = match update {
        Ok(Some(id)) => id,
        Ok(None) => {
            return Err(error_response(
                StatusCode::NOT_FOUND,
                "source_not_found",
                "That credit-card account could not be found.",
            ));
        }
        Err(_) => {
            return Err(error_response(
                StatusCode::SERVICE_UNAVAILABLE,
                "database_unavailable",
                "Account sources are temporarily unavailable.",
            ));
        }
    };

    transaction.commit().await.map_err(|_| {
        error_response(
            StatusCode::SERVICE_UNAVAILABLE,
            "database_unavailable",
            "Account sources are temporarily unavailable.",
        )
    })?;

    Ok(Json(UpdateCardCycleResponse {
        id: updated_id,
        updated: true,
    }))
}

#[cfg(test)]
mod tests {
    use super::{
        CardCycleInputError, account_identifier_is_valid, decimal_amount, normalize_name,
        parse_card_cycle, validate_card_cycle_values,
    };

    #[test]
    fn normalizes_name_and_identifier_as_v2_source_creation_does() {
        assert_eq!(normalize_name("  Primary account  "), "Primary account");
        assert_eq!(normalize_name(&"x".repeat(70)).len(), 60);
        assert!(account_identifier_is_valid(""));
        assert!(account_identifier_is_valid("0042"));
        assert!(!account_identifier_is_valid("42"));
        assert!(!account_identifier_is_valid("１２３４"));
    }

    #[test]
    fn converts_amounts_to_exact_rupee_text_and_optional_cycle_numbers() {
        assert_eq!(decimal_amount(0), "0.00");
        assert_eq!(decimal_amount(1_234), "12.34");
        assert_eq!(
            parse_card_cycle(Some(" 31 "), Some("15")),
            (Some(31), Some(15))
        );
        assert_eq!(parse_card_cycle(Some("bad"), Some("15")), (None, None));
    }

    #[test]
    fn card_cycle_updates_require_both_values_and_enforce_v2_ranges() {
        assert_eq!(
            validate_card_cycle_values(Some(31), Some(60)),
            Ok((31, 60))
        );
        assert_eq!(
            validate_card_cycle_values(None, Some(20)),
            Err(CardCycleInputError::MissingOrInvalid)
        );
        assert_eq!(
            validate_card_cycle_values(Some(0), Some(20)),
            Err(CardCycleInputError::OutOfRange)
        );
        assert_eq!(
            validate_card_cycle_values(Some(10), Some(61)),
            Err(CardCycleInputError::OutOfRange)
        );
    }
}
