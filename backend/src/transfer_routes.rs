//! Authenticated atomic bank transfers between a user's own active savings sources.

use axum::{Extension, Json, extract::State, http::StatusCode};
use serde::{Deserialize, Serialize};
use serde_json::json;
use uuid::Uuid;

use crate::{
    AppState,
    auth::AuthenticatedUser,
    money::{AmountParseError, ParsedAmount, parse_v2_amount},
    user_transaction::begin_user_transaction,
};

#[derive(Deserialize)]
pub(super) struct CreateTransferRequest {
    amount: Option<String>,
    from_source_id: Option<String>,
    to_source_id: Option<String>,
    notes: Option<String>,
    submission_key: Option<String>,
}

#[derive(Serialize)]
pub(super) struct CreateTransferResponse {
    ok: bool,
    transfer_group: String,
    out_entry_id: i32,
    in_entry_id: i32,
}

#[derive(Serialize)]
pub(super) struct ApiError {
    code: &'static str,
}

fn error_response(status: StatusCode, code: &'static str) -> (StatusCode, Json<ApiError>) {
    (status, Json(ApiError { code }))
}

fn parse_source_pair(
    from_source_id: Option<&str>,
    to_source_id: Option<&str>,
) -> Result<(i32, i32), ()> {
    let from = from_source_id
        .map(str::trim)
        .and_then(|value| value.parse::<i32>().ok())
        .filter(|value| *value > 0)
        .ok_or(())?;
    let to = to_source_id
        .map(str::trim)
        .and_then(|value| value.parse::<i32>().ok())
        .filter(|value| *value > 0)
        .ok_or(())?;
    if from == to {
        return Err(());
    }
    Ok((from, to))
}

fn amount_decimal(amount_paise: u64) -> String {
    format!("{}.{:02}", amount_paise / 100, amount_paise % 100)
}

fn leg_idempotency_key(base: Option<&str>, leg: &str) -> Option<String> {
    let base = base.map(str::trim).filter(|value| !value.is_empty())?;
    Some(format!("{base}:{leg}"))
}

pub(super) async fn create_transfer(
    State(state): State<AppState>,
    Extension(user): Extension<AuthenticatedUser>,
    Json(request): Json<CreateTransferRequest>,
) -> Result<Json<CreateTransferResponse>, (StatusCode, Json<ApiError>)> {
    let amount_paise = match parse_v2_amount(request.amount.as_deref(), false) {
        Ok(ParsedAmount::Paise(amount)) => amount,
        Ok(ParsedAmount::Missing)
        | Err(
            AmountParseError::InvalidNumber
            | AmountParseError::Negative
            | AmountParseError::Zero
            | AmountParseError::AboveLimit,
        ) => return Err(error_response(StatusCode::BAD_REQUEST, "invalid_amount")),
    };
    let (from_source_id, to_source_id) =
        parse_source_pair(request.from_source_id.as_deref(), request.to_source_id.as_deref())
            .map_err(|_| error_response(StatusCode::BAD_REQUEST, "invalid_sources"))?;

    let Some(pool) = state.database.as_ref() else {
        return Err(error_response(
            StatusCode::SERVICE_UNAVAILABLE,
            "database_unavailable",
        ));
    };
    let mut transaction = begin_user_transaction(pool, &user)
        .await
        .map_err(|_| error_response(StatusCode::SERVICE_UNAVAILABLE, "database_unavailable"))?;

    let active_savings_count = sqlx::query_scalar::<_, i64>(
        "SELECT count(*)::bigint FROM public.user_sources \\
         WHERE user_id = $1 AND active = TRUE AND source_type = 'savings' \\
           AND id = ANY($2)",
    )
    .bind(user.user_id)
    .bind(vec![from_source_id, to_source_id])
    .fetch_one(&mut *transaction)
    .await
    .map_err(|_| error_response(StatusCode::SERVICE_UNAVAILABLE, "database_unavailable"))?;
    if active_savings_count != 2 {
        return Err(error_response(
            StatusCode::BAD_REQUEST,
            "invalid_sources",
        ));
    }

    let transfer_group = Uuid::new_v4();
    let description = request
        .notes
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .unwrap_or("Bank transfer")
        .to_owned();
    let amount = amount_decimal(amount_paise);
    let base_key = request
        .submission_key
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty());
    let transfer_group_text = transfer_group.to_string();

    let out_transaction = json!({
        "currency": "INR",
        "direction": "out",
        "category": "transfer",
        "source_id": from_source_id,
        "amount": amount,
        "description": description,
        "raw_text": description,
        "transfer_group": transfer_group_text,
    });
    let out_entry_id = sqlx::query_scalar::<_, i32>(
        "SELECT public.create_minto_personal_transaction($1, $2, $3, $4)",
    )
    .bind(user.user_id)
    .bind(&description)
    .bind(out_transaction)
    .bind(leg_idempotency_key(base_key, "out"))
    .fetch_one(&mut *transaction)
    .await
    .map_err(|_| error_response(StatusCode::INTERNAL_SERVER_ERROR, "transfer_save_failed"))?;

    let in_transaction = json!({
        "currency": "INR",
        "direction": "in",
        "category": "transfer",
        "source_id": to_source_id,
        "amount": amount,
        "description": description,
        "raw_text": description,
        "transfer_group": transfer_group_text,
    });
    let in_entry_id = sqlx::query_scalar::<_, i32>(
        "SELECT public.create_minto_personal_transaction($1, $2, $3, $4)",
    )
    .bind(user.user_id)
    .bind(&description)
    .bind(in_transaction)
    .bind(leg_idempotency_key(base_key, "in"))
    .fetch_one(&mut *transaction)
    .await
    .map_err(|_| error_response(StatusCode::INTERNAL_SERVER_ERROR, "transfer_save_failed"))?;

    transaction
        .commit()
        .await
        .map_err(|_| error_response(StatusCode::INTERNAL_SERVER_ERROR, "transfer_save_failed"))?;

    Ok(Json(CreateTransferResponse {
        ok: true,
        transfer_group: transfer_group_text,
        out_entry_id,
        in_entry_id,
    }))
}

#[cfg(test)]
mod tests {
    use super::{amount_decimal, leg_idempotency_key, parse_source_pair};

    #[test]
    fn transfer_sources_must_be_distinct_positive_ids() {
        assert_eq!(parse_source_pair(Some("4"), Some("8")), Ok((4, 8)));
        assert!(parse_source_pair(Some("4"), Some("4")).is_err());
        assert!(parse_source_pair(Some("0"), Some("8")).is_err());
        assert!(parse_source_pair(Some("bad"), Some("8")).is_err());
    }

    #[test]
    fn formats_transfer_amounts_and_separates_idempotency_legs() {
        assert_eq!(amount_decimal(12_345), "123.45");
        assert_eq!(
            leg_idempotency_key(Some("request-1"), "out").as_deref(),
            Some("request-1:out")
        );
        assert_eq!(leg_idempotency_key(Some("  "), "in"), None);
    }
}
