//! Authenticated credit-card loan and EMI setup management.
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
pub(super) struct SaveCardLoanRequest {
    name: Option<String>,
    original_amount: Option<String>,
    outstanding_amount: Option<String>,
    monthly_emi: Option<String>,
    start_date: Option<String>,
    end_date: Option<String>,
}

#[derive(Serialize)]
pub(super) struct CardLoanResponse {
    ok: bool,
    source_id: i32,
    loan_id: Option<String>,
    active: bool,
}

#[derive(Serialize)]
pub(super) struct ApiError {
    code: &'static str,
}

fn error_response(status: StatusCode, code: &'static str) -> (StatusCode, Json<ApiError>) {
    (status, Json(ApiError { code }))
}

fn database_unavailable() -> (StatusCode, Json<ApiError>) {
    error_response(StatusCode::SERVICE_UNAVAILABLE, "database_unavailable")
}

fn parse_amount(raw: Option<&str>, allow_zero: bool) -> Result<u64, ()> {
    match parse_v2_amount(raw, allow_zero) {
        Ok(ParsedAmount::Paise(amount)) => Ok(amount),
        Ok(ParsedAmount::Missing)
        | Err(
            AmountParseError::InvalidNumber
            | AmountParseError::Negative
            | AmountParseError::Zero
            | AmountParseError::AboveLimit,
        ) => Err(()),
    }
}

fn amount_decimal(amount_paise: u64) -> String {
    format!("{}.{:02}", amount_paise / 100, amount_paise % 100)
}

fn parse_loan_date(raw: &str) -> Option<String> {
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

fn normalized_name(raw: Option<&str>) -> String {
    let name = raw
        .unwrap_or("Credit card loan")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    let name = name.chars().take(80).collect::<String>();
    if name.is_empty() {
        "Credit card loan".to_owned()
    } else {
        name
    }
}

pub(super) async fn save_card_loan(
    Path(source_id): Path<i32>,
    State(state): State<AppState>,
    Extension(user): Extension<AuthenticatedUser>,
    Json(request): Json<SaveCardLoanRequest>,
) -> Result<Json<CardLoanResponse>, (StatusCode, Json<ApiError>)> {
    if source_id <= 0 {
        return Err(error_response(StatusCode::BAD_REQUEST, "invalid_source"));
    }

    let original_paise = parse_amount(request.original_amount.as_deref(), false)
        .map_err(|_| error_response(StatusCode::BAD_REQUEST, "invalid_loan_amount"))?;
    let outstanding_paise = parse_amount(request.outstanding_amount.as_deref(), true)
        .map_err(|_| error_response(StatusCode::BAD_REQUEST, "invalid_loan_outstanding"))?;
    let monthly_emi_paise = parse_amount(request.monthly_emi.as_deref(), false)
        .map_err(|_| error_response(StatusCode::BAD_REQUEST, "invalid_monthly_emi"))?;
    if outstanding_paise > original_paise {
        return Err(error_response(
            StatusCode::BAD_REQUEST,
            "outstanding_exceeds_original",
        ));
    }

    let Some(end_date) = request.end_date.as_deref().and_then(parse_loan_date) else {
        return Err(error_response(StatusCode::BAD_REQUEST, "invalid_end_date"));
    };

    let Some(pool) = state.database.as_ref() else {
        return Err(database_unavailable());
    };
    let mut transaction = begin_user_transaction(pool, &user)
        .await
        .map_err(|_| database_unavailable())?;

    let source_type = sqlx::query_scalar::<_, String>(
        "SELECT source_type FROM public.user_sources
         WHERE id = $1 AND user_id = $2 AND active = TRUE LIMIT 1",
    )
    .bind(source_id)
    .bind(user.user_id)
    .fetch_optional(&mut *transaction)
    .await
    .map_err(|_| database_unavailable())?;
    if source_type.as_deref() != Some("credit_card") {
        return Err(error_response(StatusCode::NOT_FOUND, "source_not_found"));
    }

    let start_date = match request
        .start_date
        .as_deref()
        .filter(|value| !value.trim().is_empty())
    {
        Some(raw) => parse_loan_date(raw)
            .ok_or_else(|| error_response(StatusCode::BAD_REQUEST, "invalid_start_date"))?,
        None => sqlx::query_scalar::<_, String>(
            "SELECT (now() AT TIME ZONE 'Asia/Kolkata')::date::text",
        )
        .fetch_one(&mut *transaction)
        .await
        .map_err(|_| database_unavailable())?,
    };
    if end_date < start_date {
        return Err(error_response(
            StatusCode::BAD_REQUEST,
            "end_date_before_start_date",
        ));
    }

    let name = normalized_name(request.name.as_deref());
    let original_amount = amount_decimal(original_paise);
    let outstanding_amount = amount_decimal(outstanding_paise);
    let monthly_emi = amount_decimal(monthly_emi_paise);
    let active = outstanding_paise > 0;

    let existing_id = sqlx::query_scalar::<_, i64>(
        "SELECT id FROM public.credit_card_loans
         WHERE user_id = $1 AND source_id = $2 LIMIT 1 FOR UPDATE",
    )
    .bind(user.user_id)
    .bind(source_id)
    .fetch_optional(&mut *transaction)
    .await
    .map_err(|_| database_unavailable())?;

    let loan_id = if let Some(existing_id) = existing_id {
        sqlx::query(
            "UPDATE public.credit_card_loans
             SET name = $3, original_amount = $4::numeric,
                 outstanding_amount = $5::numeric, monthly_emi = $6::numeric,
                 start_date = $7::date, end_date = $8::date,
                 active = $9, updated_at = now()
             WHERE id = $1 AND user_id = $2",
        )
        .bind(existing_id)
        .bind(user.user_id)
        .bind(&name)
        .bind(&original_amount)
        .bind(&outstanding_amount)
        .bind(&monthly_emi)
        .bind(&start_date)
        .bind(&end_date)
        .bind(active)
        .execute(&mut *transaction)
        .await
        .map_err(|_| database_unavailable())?;
        existing_id
    } else {
        sqlx::query_scalar::<_, i64>(
            "INSERT INTO public.credit_card_loans
             (user_id, source_id, name, original_amount, outstanding_amount,
              monthly_emi, start_date, end_date, active, updated_at)
             VALUES ($1, $2, $3, $4::numeric, $5::numeric, $6::numeric,
                     $7::date, $8::date, $9, now())
             RETURNING id",
        )
        .bind(user.user_id)
        .bind(source_id)
        .bind(&name)
        .bind(&original_amount)
        .bind(&outstanding_amount)
        .bind(&monthly_emi)
        .bind(&start_date)
        .bind(&end_date)
        .bind(active)
        .fetch_one(&mut *transaction)
        .await
        .map_err(|_| database_unavailable())?
    };

    let start_day = start_date[8..]
        .parse::<i32>()
        .expect("validated date has a two-digit day")
        .min(28);
    sqlx::query(
        "INSERT INTO public.fixed_expenses
         (user_id, name, amount, due_day, category, kind, source_id, active,
          expiry_date, loan_id)
         VALUES ($1, $2, $3::numeric, $4, 'bills', 'expense', NULL,
                 ($5 AND (now() AT TIME ZONE 'Asia/Kolkata')::date <= $6::date),
                 $6::date, $7)
         ON CONFLICT (user_id, loan_id) WHERE loan_id IS NOT NULL
         DO UPDATE SET name = EXCLUDED.name, amount = EXCLUDED.amount,
                       due_day = EXCLUDED.due_day, category = 'bills',
                       kind = 'expense', source_id = NULL,
                       active = EXCLUDED.active, expiry_date = EXCLUDED.expiry_date",
    )
    .bind(user.user_id)
    .bind(&name)
    .bind(&monthly_emi)
    .bind(start_day)
    .bind(active)
    .bind(&end_date)
    .bind(loan_id)
    .execute(&mut *transaction)
    .await
    .map_err(|_| database_unavailable())?;

    transaction
        .commit()
        .await
        .map_err(|_| database_unavailable())?;

    Ok(Json(CardLoanResponse {
        ok: true,
        source_id,
        loan_id: Some(loan_id.to_string()),
        active,
    }))
}

pub(super) async fn remove_card_loan(
    Path(source_id): Path<i32>,
    State(state): State<AppState>,
    Extension(user): Extension<AuthenticatedUser>,
) -> Result<Json<CardLoanResponse>, (StatusCode, Json<ApiError>)> {
    if source_id <= 0 {
        return Err(error_response(StatusCode::BAD_REQUEST, "invalid_source"));
    }

    let Some(pool) = state.database.as_ref() else {
        return Err(database_unavailable());
    };
    let mut transaction = begin_user_transaction(pool, &user)
        .await
        .map_err(|_| database_unavailable())?;

    let source_type = sqlx::query_scalar::<_, String>(
        "SELECT source_type FROM public.user_sources
         WHERE id = $1 AND user_id = $2 AND active = TRUE LIMIT 1",
    )
    .bind(source_id)
    .bind(user.user_id)
    .fetch_optional(&mut *transaction)
    .await
    .map_err(|_| database_unavailable())?;
    if source_type.as_deref() != Some("credit_card") {
        return Err(error_response(StatusCode::NOT_FOUND, "source_not_found"));
    }

    let loan_ids = sqlx::query_scalar::<_, i64>(
        "UPDATE public.credit_card_loans
         SET active = FALSE, updated_at = now()
         WHERE user_id = $1 AND source_id = $2 AND active = TRUE
         RETURNING id",
    )
    .bind(user.user_id)
    .bind(source_id)
    .fetch_all(&mut *transaction)
    .await
    .map_err(|_| database_unavailable())?;

    if !loan_ids.is_empty() {
        sqlx::query(
            "UPDATE public.fixed_expenses SET active = FALSE
             WHERE user_id = $1 AND loan_id = ANY($2)",
        )
        .bind(user.user_id)
        .bind(&loan_ids)
        .execute(&mut *transaction)
        .await
        .map_err(|_| database_unavailable())?;
    }

    transaction
        .commit()
        .await
        .map_err(|_| database_unavailable())?;

    Ok(Json(CardLoanResponse {
        ok: true,
        source_id,
        loan_id: loan_ids.first().map(i64::to_string),
        active: false,
    }))
}

#[cfg(test)]
mod tests {
    use super::{amount_decimal, normalized_name, parse_loan_date};

    #[test]
    fn validates_and_normalizes_iso_and_legacy_dates() {
        assert_eq!(parse_loan_date("2026-12-03").as_deref(), Some("2026-12-03"));
        assert_eq!(parse_loan_date("3-DEC-2026").as_deref(), Some("2026-12-03"));
        assert_eq!(
            parse_loan_date("29-FEB-2024").as_deref(),
            Some("2024-02-29")
        );
        assert_eq!(parse_loan_date("29-FEB-2025"), None);
        assert_eq!(parse_loan_date("2026-02-30"), None);
    }

    #[test]
    fn formats_amounts_and_trims_names_to_v2_limits() {
        assert_eq!(amount_decimal(12_345), "123.45");
        assert_eq!(
            normalized_name(Some("  Credit   card loan ")),
            "Credit card loan"
        );
        assert_eq!(normalized_name(Some("   ")), "Credit card loan");
        assert_eq!(normalized_name(Some(&"x".repeat(90))).chars().count(), 80);
    }
}
