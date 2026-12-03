//! Authenticated regular credit-card bill payments as one linked transfer.

use axum::{Extension, Json, extract::State, http::StatusCode};
use serde::{Deserialize, Serialize};
use serde_json::json;
use sqlx::Row;
use uuid::Uuid;

use crate::{
    AppState,
    auth::AuthenticatedUser,
    money::{AmountParseError, ParsedAmount, parse_v2_amount},
    user_transaction::begin_user_transaction,
};

#[derive(Deserialize)]
pub(super) struct CreateCardPaymentRequest {
    amount: Option<String>,
    from_source_id: Option<String>,
    to_source_id: Option<String>,
    notes: Option<String>,
    previous_card_bill: Option<bool>,
    submission_key: Option<String>,
    payment_type: Option<String>,
}

#[derive(Serialize)]
pub(super) struct CreateCardPaymentResponse {
    ok: bool,
    transfer_group: String,
    out_entry_id: i32,
    in_entry_id: i32,
    previous_card_bill: bool,
    payment_type: String,
    loan_id: Option<String>,
    remaining_loan_outstanding_paise: Option<String>,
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

fn previous_bill_answer(setup_completed: bool, answer: Option<bool>) -> Result<bool, ()> {
    if setup_completed {
        Ok(false)
    } else {
        answer.ok_or(())
    }
}

fn leg_idempotency_key(base: Option<&str>, leg: &str) -> Option<String> {
    let base = base.map(str::trim).filter(|value| !value.is_empty())?;
    Some(format!("{base}:{leg}"))
}

pub(super) async fn create_card_payment(
    State(state): State<AppState>,
    Extension(user): Extension<AuthenticatedUser>,
    Json(request): Json<CreateCardPaymentRequest>,
) -> Result<Json<CreateCardPaymentResponse>, (StatusCode, Json<ApiError>)> {
    let amount_paise = match parse_v2_amount(request.amount.as_deref(), false) {
        Ok(ParsedAmount::Paise(amount)) if amount > 0 => amount,
        Ok(ParsedAmount::Missing)
        | Ok(ParsedAmount::Paise(_))
        | Err(
            AmountParseError::InvalidNumber
            | AmountParseError::Negative
            | AmountParseError::Zero
            | AmountParseError::AboveLimit,
        ) => return Err(error_response(StatusCode::BAD_REQUEST, "invalid_amount")),
    };
    let payment_type = match request.payment_type.as_deref().unwrap_or("regular") {
        "regular" => "regular",
        "loan" => "loan",
        _ => {
            return Err(error_response(
                StatusCode::BAD_REQUEST,
                "invalid_payment_type",
            ));
        }
    };
    let (from_source_id, to_source_id) = parse_source_pair(
        request.from_source_id.as_deref(),
        request.to_source_id.as_deref(),
    )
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

    let setup_completed = sqlx::query_scalar::<_, bool>(
        "SELECT COALESCE((to_jsonb(p)->>'credit_card_setup_completed')::boolean, FALSE)
         FROM public.profiles AS p WHERE p.id = $1",
    )
    .bind(user.user_id)
    .fetch_optional(&mut *transaction)
    .await
    .map_err(|_| error_response(StatusCode::SERVICE_UNAVAILABLE, "database_unavailable"))?
    .unwrap_or(false);
    let previous_card_bill = previous_bill_answer(setup_completed, request.previous_card_bill)
        .map_err(|_| error_response(StatusCode::BAD_REQUEST, "previous_bill_answer_required"))?;

    let source_count = sqlx::query_scalar::<_, i64>(
        "SELECT count(*)::bigint FROM public.user_sources
         WHERE user_id = $1 AND active = TRUE
           AND ((id = $2 AND source_type IN ('savings', 'cash'))
             OR (id = $3 AND source_type = 'credit_card'))",
    )
    .bind(user.user_id)
    .bind(from_source_id)
    .bind(to_source_id)
    .fetch_one(&mut *transaction)
    .await
    .map_err(|_| error_response(StatusCode::SERVICE_UNAVAILABLE, "database_unavailable"))?;
    if source_count != 2 {
        return Err(error_response(StatusCode::BAD_REQUEST, "invalid_sources"));
    }

    let loan_payment_state = if payment_type == "loan" {
        let loan = sqlx::query(
            "SELECT id, round(outstanding_amount * 100)::bigint AS outstanding_paise,
                    active, $3::numeric <= outstanding_amount AS amount_within_outstanding
             FROM public.credit_card_loans
             WHERE user_id = $1 AND source_id = $2
             LIMIT 1 FOR UPDATE",
        )
        .bind(user.user_id)
        .bind(to_source_id)
        .bind(amount_decimal(amount_paise))
        .fetch_optional(&mut *transaction)
        .await
        .map_err(|_| error_response(StatusCode::SERVICE_UNAVAILABLE, "database_unavailable"))?
        .ok_or_else(|| error_response(StatusCode::BAD_REQUEST, "card_loan_not_found"))?;

        Some((
            loan.try_get::<i64, _>("id").map_err(|_| {
                error_response(StatusCode::SERVICE_UNAVAILABLE, "database_unavailable")
            })?,
            loan.try_get::<i64, _>("outstanding_paise").map_err(|_| {
                error_response(StatusCode::SERVICE_UNAVAILABLE, "database_unavailable")
            })?,
            loan.try_get::<bool, _>("active").map_err(|_| {
                error_response(StatusCode::SERVICE_UNAVAILABLE, "database_unavailable")
            })?,
            loan.try_get::<bool, _>("amount_within_outstanding")
                .map_err(|_| {
                    error_response(StatusCode::SERVICE_UNAVAILABLE, "database_unavailable")
                })?,
        ))
    } else {
        None
    };

    let transfer_group = Uuid::new_v4();
    let description = request
        .notes
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .unwrap_or(if payment_type == "loan" {
            "CC loan / EMI payment"
        } else {
            "Credit card bill payment"
        })
        .to_owned();
    let amount = amount_decimal(amount_paise);
    let transfer_group_text = transfer_group.to_string();
    let base_key = request
        .submission_key
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty());

    let transaction_data = |direction: &str, source_id| {
        let mut value = json!({
            "currency": "INR",
            "direction": direction,
            "category": "transfer",
            "source_id": source_id,
            "amount": amount,
            "description": description,
            "raw_text": description,
            "transfer_group": transfer_group_text,
        });
        if previous_card_bill {
            value["is_previous_card_bill"] = json!(true);
        }
        value
    };

    let out_suffix = if payment_type == "loan" {
        "loan-out"
    } else {
        "out"
    };
    let in_suffix = if payment_type == "loan" {
        "loan-in"
    } else {
        "in"
    };
    let out_entry_id = sqlx::query_scalar::<_, i32>(
        "SELECT public.create_minto_personal_transaction($1, $2, $3, $4)",
    )
    .bind(user.user_id)
    .bind(&description)
    .bind(transaction_data("out", from_source_id))
    .bind(leg_idempotency_key(base_key, out_suffix))
    .fetch_one(&mut *transaction)
    .await
    .map_err(|_| error_response(StatusCode::INTERNAL_SERVER_ERROR, "payment_save_failed"))?;

    let in_entry_id = sqlx::query_scalar::<_, i32>(
        "SELECT public.create_minto_personal_transaction($1, $2, $3, $4)",
    )
    .bind(user.user_id)
    .bind(&description)
    .bind(transaction_data("in", to_source_id))
    .bind(leg_idempotency_key(base_key, in_suffix))
    .fetch_one(&mut *transaction)
    .await
    .map_err(|_| {
                error_response(StatusCode::INTERNAL_SERVER_ERROR, "payment_save_failed")
            })?;

    let stored_group = sqlx::query_scalar::<_, Uuid>(
        "SELECT outgoing.transfer_group
         FROM public.transactions AS outgoing
         JOIN public.transactions AS incoming
           ON incoming.user_id = outgoing.user_id
          AND incoming.transfer_group = outgoing.transfer_group
         JOIN public.entries AS outgoing_entry
           ON outgoing_entry.id = outgoing.id AND outgoing_entry.user_id = outgoing.user_id
         JOIN public.entries AS incoming_entry
           ON incoming_entry.id = incoming.id AND incoming_entry.user_id = incoming.user_id
         WHERE outgoing.user_id = $1
           AND outgoing.id = $2 AND incoming.id = $3
           AND outgoing.direction = 'out' AND incoming.direction = 'in'
           AND outgoing.category = 'transfer' AND incoming.category = 'transfer'
           AND outgoing.source_id = $4 AND incoming.source_id = $5
           AND outgoing.amount = $6::numeric AND incoming.amount = $6::numeric
           AND outgoing.transfer_group IS NOT NULL
           AND outgoing.is_previous_card_bill = incoming.is_previous_card_bill
           AND outgoing_entry.entry_text = $7 AND incoming_entry.entry_text = $7
           AND outgoing_entry.idempotency_key IS NOT DISTINCT FROM $8
           AND incoming_entry.idempotency_key IS NOT DISTINCT FROM $9
         LIMIT 1",
    )
    .bind(user.user_id)
    .bind(out_entry_id)
    .bind(in_entry_id)
    .bind(from_source_id)
    .bind(to_source_id)
    .bind(&amount)
    .bind(&description)
    .bind(leg_idempotency_key(base_key, out_suffix))
    .bind(leg_idempotency_key(base_key, in_suffix))
    .fetch_optional(&mut *transaction)
    .await
    .map_err(|_| error_response(StatusCode::SERVICE_UNAVAILABLE, "database_unavailable"))?
    .ok_or_else(|| error_response(StatusCode::CONFLICT, "payment_idempotency_conflict"))?;
    let stored_previous_card_bill = sqlx::query_scalar::<_, bool>(
        "SELECT is_previous_card_bill FROM public.transactions
         WHERE user_id = $1 AND id = $2",
    )
    .bind(user.user_id)
    .bind(out_entry_id)
    .fetch_one(&mut *transaction)
    .await
    .map_err(|_| error_response(StatusCode::SERVICE_UNAVAILABLE, "database_unavailable"))?;
    if !setup_completed && stored_previous_card_bill != previous_card_bill {
        return Err(error_response(
            StatusCode::CONFLICT,
            "payment_idempotency_conflict",
        ));
    }

    let (loan_id, remaining_loan_outstanding_paise) =
        if let Some((loan_id, outstanding_paise, loan_active, amount_within_outstanding)) =
            loan_payment_state
        {
            let existing_payment = sqlx::query_scalar::<_, bool>(
                "SELECT amount = $4::numeric
                 FROM public.credit_card_loan_payments
                 WHERE user_id = $1 AND loan_id = $2 AND transfer_group = $3
                 LIMIT 1",
            )
            .bind(user.user_id)
            .bind(loan_id)
            .bind(stored_group)
            .bind(&amount)
            .fetch_optional(&mut *transaction)
            .await
            .map_err(|_| error_response(StatusCode::SERVICE_UNAVAILABLE, "database_unavailable"))?;

            match existing_payment {
                Some(true) => (
                    Some(loan_id.to_string()),
                    Some(outstanding_paise.max(0).to_string()),
                ),
                Some(false) => {
                    return Err(error_response(
                        StatusCode::CONFLICT,
                        "payment_idempotency_conflict",
                    ));
                }
                None => {
                    if !loan_active || !amount_within_outstanding {
                        return Err(error_response(
                            StatusCode::BAD_REQUEST,
                            "payment_exceeds_card_loan",
                        ));
                    }

                    let remaining = sqlx::query_scalar::<_, String>(
                        "UPDATE public.credit_card_loans
                         SET outstanding_amount = GREATEST(outstanding_amount - $3::numeric, 0),
                             active = GREATEST(outstanding_amount - $3::numeric, 0) > 0,
                             updated_at = now()
                         WHERE id = $1 AND user_id = $2
                         RETURNING round(outstanding_amount * 100)::bigint::text",
                    )
                    .bind(loan_id)
                    .bind(user.user_id)
                    .bind(&amount)
                    .fetch_one(&mut *transaction)
                    .await
                    .map_err(|_| {
                        error_response(StatusCode::SERVICE_UNAVAILABLE, "database_unavailable")
                    })?;

                    sqlx::query(
                        "INSERT INTO public.credit_card_loan_payments
                         (loan_id, user_id, amount, payment_date, transfer_group)
                         VALUES ($1, $2, $3::numeric,
                                 (now() AT TIME ZONE 'Asia/Kolkata')::date, $4)",
                    )
                    .bind(loan_id)
                    .bind(user.user_id)
                    .bind(&amount)
                    .bind(stored_group)
                    .execute(&mut *transaction)
                    .await
                    .map_err(|_| {
                        error_response(StatusCode::INTERNAL_SERVER_ERROR, "payment_save_failed")
                    })?;

                    if remaining == "0" {
                        sqlx::query(
                            "UPDATE public.fixed_expenses SET active = FALSE
                             WHERE user_id = $1 AND loan_id = $2",
                        )
                        .bind(user.user_id)
                        .bind(loan_id)
                        .execute(&mut *transaction)
                        .await
                        .map_err(|_| {
                            error_response(StatusCode::SERVICE_UNAVAILABLE, "database_unavailable")
                        })?;
                    }

                    (Some(loan_id.to_string()), Some(remaining))
                }
            }
        } else {
            (None, None)
        };

    if !setup_completed {
        let setup_column_exists = sqlx::query_scalar::<_, bool>(
            "SELECT EXISTS (SELECT 1 FROM information_schema.columns
             WHERE table_schema = 'public' AND table_name = 'profiles'
               AND column_name = 'credit_card_setup_completed')",
        )
        .fetch_one(&mut *transaction)
        .await
        .map_err(|_| error_response(StatusCode::SERVICE_UNAVAILABLE, "database_unavailable"))?;
        if setup_column_exists {
            sqlx::query(
                "UPDATE public.profiles SET credit_card_setup_completed = TRUE WHERE id = $1",
            )
            .bind(user.user_id)
            .execute(&mut *transaction)
            .await
            .map_err(|_| {
                        error_response(StatusCode::INTERNAL_SERVER_ERROR, "payment_save_failed")
                    })?;
        }
    }

    transaction
        .commit()
        .await
        .map_err(|_| {
                        error_response(StatusCode::INTERNAL_SERVER_ERROR, "payment_save_failed")
                    })?;

    Ok(Json(CreateCardPaymentResponse {
        ok: true,
        transfer_group: stored_group.to_string(),
        out_entry_id,
        in_entry_id,
        previous_card_bill: stored_previous_card_bill,
        payment_type: payment_type.to_owned(),
        loan_id,
        remaining_loan_outstanding_paise,
    }))
}

#[cfg(test)]
mod tests {
    use super::{amount_decimal, leg_idempotency_key, parse_source_pair, previous_bill_answer};

    #[test]
    fn validates_payment_source_ids_and_distinctness() {
        assert_eq!(parse_source_pair(Some("2"), Some("9")), Ok((2, 9)));
        assert!(parse_source_pair(Some("2"), Some("2")).is_err());
        assert!(parse_source_pair(Some("bad"), Some("9")).is_err());
    }

    #[test]
    fn first_card_payment_requires_a_previous_bill_answer() {
        assert_eq!(previous_bill_answer(false, Some(true)), Ok(true));
        assert_eq!(previous_bill_answer(false, Some(false)), Ok(false));
        assert!(previous_bill_answer(false, None).is_err());
        assert_eq!(previous_bill_answer(true, Some(true)), Ok(false));
    }

    #[test]
    fn formats_card_payment_amounts_and_leg_idempotency_keys() {
        assert_eq!(amount_decimal(12_345), "123.45");
        assert_eq!(
            leg_idempotency_key(Some("request-2"), "in").as_deref(),
            Some("request-2:in")
        );
        assert_eq!(leg_idempotency_key(None, "out"), None);
    }
}
