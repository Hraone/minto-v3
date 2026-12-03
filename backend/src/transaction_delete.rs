//! Authenticated deletion of personal transactions and linked transfer legs.

use axum::{
    Extension, Json,
    extract::{Path, State},
    http::StatusCode,
};
use serde::Serialize;
use sqlx::Row;
use uuid::Uuid;

use crate::{AppState, auth::AuthenticatedUser, user_transaction::begin_user_transaction};

#[derive(Serialize)]
pub(super) struct ApiError {
    code: &'static str,
}

#[derive(Serialize)]
pub(super) struct DeleteTransactionResponse {
    ok: bool,
    deleted_ids: Vec<i32>,
    linked_transfer: bool,
}

fn error_response(status: StatusCode, code: &'static str) -> (StatusCode, Json<ApiError>) {
    (status, Json(ApiError { code }))
}

fn deletion_ids(entry_id: i32, transfer_group: Option<Uuid>, mut paired_ids: Vec<i32>) -> Vec<i32> {
    if transfer_group.is_none() {
        return vec![entry_id];
    }
    paired_ids.push(entry_id);
    paired_ids.sort_unstable();
    paired_ids.dedup();
    paired_ids
}

pub(super) async fn delete_transaction(
    State(state): State<AppState>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(entry_id): Path<i32>,
) -> Result<Json<DeleteTransactionResponse>, (StatusCode, Json<ApiError>)> {
    let Some(pool) = state.database.as_ref() else {
        return Err(error_response(
            StatusCode::SERVICE_UNAVAILABLE,
            "database_unavailable",
        ));
    };
    let mut transaction = begin_user_transaction(pool, &user)
        .await
        .map_err(|_| error_response(StatusCode::SERVICE_UNAVAILABLE, "database_unavailable"))?;

    let transfer_group = sqlx::query_scalar::<_, Option<Uuid>>(
        "SELECT transfer_group FROM public.transactions WHERE id = $1 AND user_id = $2",
    )
    .bind(entry_id)
    .bind(user.user_id)
    .fetch_optional(&mut *transaction)
    .await
    .map_err(|_| error_response(StatusCode::SERVICE_UNAVAILABLE, "database_unavailable"))?;
    let Some(transfer_group) = transfer_group else {
        return Err(error_response(
            StatusCode::NOT_FOUND,
            "transaction_not_found",
        ));
    };

    let paired_ids = if let Some(group) = transfer_group {
        sqlx::query_scalar::<_, i32>(
            "SELECT id FROM public.transactions \
             WHERE user_id = $1 AND transfer_group = $2 ORDER BY id",
        )
        .bind(user.user_id)
        .bind(group)
        .fetch_all(&mut *transaction)
        .await
        .map_err(|_| error_response(StatusCode::SERVICE_UNAVAILABLE, "database_unavailable"))?
    } else {
        Vec::new()
    };
    let ids_to_delete = deletion_ids(entry_id, transfer_group, paired_ids);

    if let Some(group) = transfer_group {
        let has_card_loan_payments = sqlx::query_scalar::<_, bool>(
            "SELECT to_regclass('public.credit_card_loan_payments') IS NOT NULL",
        )
        .fetch_one(&mut *transaction)
        .await
        .map_err(|_| error_response(StatusCode::SERVICE_UNAVAILABLE, "database_unavailable"))?;

        if has_card_loan_payments {
            let payments = sqlx::query(
                "SELECT loan_id, amount::text AS amount
                 FROM public.credit_card_loan_payments
                 WHERE user_id = $1 AND transfer_group = $2
                 FOR UPDATE",
            )
            .bind(user.user_id)
            .bind(group)
            .fetch_all(&mut *transaction)
            .await
            .map_err(|_| {
                error_response(StatusCode::SERVICE_UNAVAILABLE, "database_unavailable")
            })?;

            if !payments.is_empty() {
                let has_fixed_expense_loan_link = sqlx::query_scalar::<_, bool>(
                    "SELECT EXISTS (
                         SELECT 1 FROM information_schema.columns
                         WHERE table_schema = 'public' AND table_name = 'fixed_expenses'
                           AND column_name = 'loan_id'
                     )",
                )
                .fetch_one(&mut *transaction)
                .await
                .map_err(|_| {
                    error_response(StatusCode::SERVICE_UNAVAILABLE, "database_unavailable")
                })?;

                for payment in &payments {
                    let loan_id = payment.try_get::<i64, _>("loan_id").map_err(|_| {
                        error_response(StatusCode::SERVICE_UNAVAILABLE, "database_unavailable")
                    })?;
                    let amount = payment.try_get::<String, _>("amount").map_err(|_| {
                        error_response(StatusCode::SERVICE_UNAVAILABLE, "database_unavailable")
                    })?;
                    let restored_id = sqlx::query_scalar::<_, i64>(
                        "UPDATE public.credit_card_loans
                         SET outstanding_amount = LEAST(original_amount, outstanding_amount + $3::numeric),
                             active = CASE WHEN outstanding_amount = 0 THEN TRUE ELSE active END,
                             updated_at = now()
                         WHERE id = $1 AND user_id = $2
                         RETURNING id",
                    )
                    .bind(loan_id)
                    .bind(user.user_id)
                    .bind(amount)
                    .fetch_optional(&mut *transaction)
                    .await
                    .map_err(|_| {
                        error_response(StatusCode::SERVICE_UNAVAILABLE, "database_unavailable")
                    })?;
                    if restored_id.is_none() {
                        return Err(error_response(
                            StatusCode::SERVICE_UNAVAILABLE,
                            "database_unavailable",
                        ));
                    }

                    if has_fixed_expense_loan_link {
                        sqlx::query(
                            "UPDATE public.fixed_expenses AS expense
                             SET active = loan.active AND loan.outstanding_amount > 0
                                 AND (loan.end_date IS NULL OR
                                      (now() AT TIME ZONE 'Asia/Kolkata')::date <= loan.end_date)
                             FROM public.credit_card_loans AS loan
                             WHERE expense.user_id = $1 AND expense.loan_id = loan.id
                               AND loan.id = $2 AND loan.user_id = $1",
                        )
                        .bind(user.user_id)
                        .bind(loan_id)
                        .execute(&mut *transaction)
                        .await
                        .map_err(|_| {
                            error_response(
                                StatusCode::SERVICE_UNAVAILABLE,
                                "database_unavailable",
                            )
                        })?;
                    }
                }

                sqlx::query(
                    "DELETE FROM public.credit_card_loan_payments
                     WHERE user_id = $1 AND transfer_group = $2",
                )
                .bind(user.user_id)
                .bind(group)
                .execute(&mut *transaction)
                .await
                .map_err(|_| {
                    error_response(StatusCode::SERVICE_UNAVAILABLE, "database_unavailable")
                })?;
            }
        }
    }

    let has_fixed_expense_payments = sqlx::query_scalar::<_, bool>(
        "SELECT to_regclass('public.fixed_expense_payments') IS NOT NULL",
    )
    .fetch_one(&mut *transaction)
    .await
    .map_err(|_| error_response(StatusCode::SERVICE_UNAVAILABLE, "database_unavailable"))?;
    if has_fixed_expense_payments {
        sqlx::query(
            "DELETE FROM public.fixed_expense_payments \
             WHERE user_id = $1 AND transaction_id = ANY($2)",
        )
        .bind(user.user_id)
        .bind(&ids_to_delete)
        .execute(&mut *transaction)
        .await
        .map_err(|_| error_response(StatusCode::SERVICE_UNAVAILABLE, "database_unavailable"))?;
    }

    let mut deleted_ids = sqlx::query_scalar::<_, i32>(
        "DELETE FROM public.entries WHERE user_id = $1 AND id = ANY($2) RETURNING id",
    )
    .bind(user.user_id)
    .bind(&ids_to_delete)
    .fetch_all(&mut *transaction)
    .await
    .map_err(|_| error_response(StatusCode::SERVICE_UNAVAILABLE, "database_unavailable"))?;
    if deleted_ids.len() != ids_to_delete.len() {
        return Err(error_response(
            StatusCode::SERVICE_UNAVAILABLE,
            "database_unavailable",
        ));
    }
    deleted_ids.sort_unstable();

    transaction
        .commit()
        .await
        .map_err(|_| error_response(StatusCode::SERVICE_UNAVAILABLE, "database_unavailable"))?;

    Ok(Json(DeleteTransactionResponse {
        ok: true,
        deleted_ids,
        linked_transfer: transfer_group.is_some(),
    }))
}

#[cfg(test)]
mod tests {
    use super::deletion_ids;
    use uuid::Uuid;

    #[test]
    fn deleting_a_transfer_leg_includes_each_linked_owned_id_once() {
        let group = Uuid::nil();
        assert_eq!(
            deletion_ids(2, Some(group), vec![1, 2, 3, 3]),
            vec![1, 2, 3]
        );
    }

    #[test]
    fn deleting_a_personal_transaction_does_not_include_unrelated_ids() {
        assert_eq!(deletion_ids(5, None, vec![4, 6]), vec![5]);
    }
}
