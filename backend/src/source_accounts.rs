//! Source account balance calculations over whole paise.
//!
//! This module mirrors the source-flow rules in V2's compute_source_balances.
//! The caller must pass only the authenticated user's rows and preserve V2's
//! source-name ordering. It performs no database access.

use std::collections::HashMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SourceKind {
    Savings,
    Cash,
    CreditCard,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AccountSource {
    pub id: String,
    pub kind: SourceKind,
    pub opening_balance_paise: u64,
    pub minimum_balance_paise: u64,
    pub credit_limit_paise: Option<u64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    In,
    Out,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SourceTransaction {
    pub source_id: Option<String>,
    pub amount_paise: u64,
    pub direction: Direction,
    /// V2 excludes only an explicit false. Missing/null values count in balance.
    pub affects_source_balance: Option<bool>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AccountBalance {
    pub source_id: String,
    pub kind: SourceKind,
    /// Set for savings and cash sources; may be negative.
    pub balance_paise: Option<i128>,
    /// Set for credit cards and floored at zero.
    pub outstanding_paise: Option<u128>,
    /// None when the source has no configured limit.
    pub limit_left_paise: Option<u128>,
    pub below_minimum: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SourceBalanceError {
    Overflow,
}

#[derive(Default)]
struct Flows {
    incoming: u128,
    outgoing: u128,
}

fn add_flow(total: &mut u128, amount: u64) -> Result<(), SourceBalanceError> {
    *total = total
        .checked_add(u128::from(amount))
        .ok_or(SourceBalanceError::Overflow)?;
    Ok(())
}

/// Computes all-time account balances from V2-style transaction rows.
pub fn compute_source_balances(
    sources: &[AccountSource],
    transactions: &[SourceTransaction],
) -> Result<Vec<AccountBalance>, SourceBalanceError> {
    let mut flows = HashMap::<&str, Flows>::new();
    for transaction in transactions {
        if transaction.amount_paise == 0 || transaction.affects_source_balance == Some(false) {
            continue;
        }
        let Some(source_id) = transaction.source_id.as_deref() else {
            continue;
        };

        let flow = flows.entry(source_id).or_default();
        match transaction.direction {
            Direction::In => add_flow(&mut flow.incoming, transaction.amount_paise)?,
            Direction::Out => add_flow(&mut flow.outgoing, transaction.amount_paise)?,
        }
    }

    sources
        .iter()
        .map(|source| {
            let flow = flows.get(source.id.as_str());
            let incoming = flow.map(|value| value.incoming).unwrap_or_default();
            let outgoing = flow.map(|value| value.outgoing).unwrap_or_default();
            let opening = i128::from(source.opening_balance_paise);
            let incoming = i128::try_from(incoming).map_err(|_| SourceBalanceError::Overflow)?;
            let outgoing = i128::try_from(outgoing).map_err(|_| SourceBalanceError::Overflow)?;

            match source.kind {
                SourceKind::Savings | SourceKind::Cash => {
                    let balance_paise = opening
                        .checked_add(incoming)
                        .and_then(|value| value.checked_sub(outgoing))
                        .ok_or(SourceBalanceError::Overflow)?;
                    Ok(AccountBalance {
                        source_id: source.id.clone(),
                        kind: source.kind,
                        balance_paise: Some(balance_paise),
                        outstanding_paise: None,
                        limit_left_paise: None,
                        below_minimum: source.minimum_balance_paise > 0
                            && balance_paise < i128::from(source.minimum_balance_paise),
                    })
                }
                SourceKind::CreditCard => {
                    let raw_outstanding = opening
                        .checked_add(outgoing)
                        .and_then(|value| value.checked_sub(incoming))
                        .ok_or(SourceBalanceError::Overflow)?;
                    let outstanding_paise = u128::try_from(raw_outstanding.max(0))
                        .map_err(|_| SourceBalanceError::Overflow)?;
                    let limit_left_paise = source.credit_limit_paise.and_then(|limit| {
                        (limit > 0).then(|| u128::from(limit).saturating_sub(outstanding_paise))
                    });
                    Ok(AccountBalance {
                        source_id: source.id.clone(),
                        kind: source.kind,
                        balance_paise: None,
                        outstanding_paise: Some(outstanding_paise),
                        limit_left_paise,
                        below_minimum: false,
                    })
                }
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::{
        AccountSource, Direction, SourceKind, SourceTransaction, compute_source_balances,
    };

    fn source(
        id: &str,
        kind: SourceKind,
        opening_balance_paise: u64,
        minimum_balance_paise: u64,
        credit_limit_paise: Option<u64>,
    ) -> AccountSource {
        AccountSource {
            id: id.to_owned(),
            kind,
            opening_balance_paise,
            minimum_balance_paise,
            credit_limit_paise,
        }
    }

    fn transaction(
        source_id: Option<&str>,
        amount_paise: u64,
        direction: Direction,
        affects_source_balance: Option<bool>,
    ) -> SourceTransaction {
        SourceTransaction {
            source_id: source_id.map(str::to_owned),
            amount_paise,
            direction,
            affects_source_balance,
        }
    }

    #[test]
    fn savings_and_cash_add_incoming_and_subtract_outgoing_flows() {
        let sources = vec![
            source("bank", SourceKind::Savings, 10_000, 5_000, None),
            source("cash", SourceKind::Cash, 1_000, 500, None),
        ];
        let transactions = vec![
            transaction(Some("bank"), 1_000, Direction::In, None),
            transaction(Some("bank"), 6_000, Direction::Out, Some(true)),
            transaction(Some("cash"), 2_000, Direction::Out, None),
        ];

        let balances = compute_source_balances(&sources, &transactions).unwrap();
        assert_eq!(balances[0].balance_paise, Some(5_000));
        assert!(!balances[0].below_minimum);
        assert_eq!(balances[1].balance_paise, Some(-1_000));
        assert!(balances[1].below_minimum);
    }

    #[test]
    fn credit_card_flows_increase_or_reduce_outstanding_and_floor_at_zero() {
        let sources = vec![
            source("card", SourceKind::CreditCard, 1_000, 0, Some(10_000)),
            source("paid", SourceKind::CreditCard, 0, 0, Some(5_000)),
            source("uncapped", SourceKind::CreditCard, 0, 0, Some(0)),
        ];
        let transactions = vec![
            transaction(Some("card"), 2_000, Direction::Out, None),
            transaction(Some("card"), 500, Direction::In, None),
            transaction(Some("paid"), 200, Direction::In, None),
        ];

        let balances = compute_source_balances(&sources, &transactions).unwrap();
        assert_eq!(balances[0].outstanding_paise, Some(2_500));
        assert_eq!(balances[0].limit_left_paise, Some(7_500));
        assert_eq!(balances[1].outstanding_paise, Some(0));
        assert_eq!(balances[1].limit_left_paise, Some(5_000));
        assert_eq!(balances[2].limit_left_paise, None);
    }

    #[test]
    fn skips_missing_sources_zero_rows_and_explicitly_excluded_rows() {
        let sources = vec![source("bank", SourceKind::Savings, 100, 0, None)];
        let transactions = vec![
            transaction(None, 90, Direction::Out, None),
            transaction(Some("bank"), 90, Direction::Out, Some(false)),
            transaction(Some("bank"), 0, Direction::Out, Some(true)),
        ];

        let balances = compute_source_balances(&sources, &transactions).unwrap();
        assert_eq!(balances[0].balance_paise, Some(100));
    }

    #[test]
    fn preserves_input_source_order() {
        let sources = vec![
            source("z", SourceKind::Cash, 0, 0, None),
            source("a", SourceKind::Savings, 0, 0, None),
        ];

        let balances = compute_source_balances(&sources, &[]).unwrap();
        assert_eq!(balances[0].source_id, "z");
        assert_eq!(balances[1].source_id, "a");
    }

    #[test]
    fn accumulates_large_flow_totals_without_u64_overflow() {
        let sources = vec![source("bank", SourceKind::Savings, 0, 0, None)];
        let transactions = vec![
            transaction(Some("bank"), u64::MAX, Direction::In, None),
            transaction(Some("bank"), u64::MAX, Direction::In, None),
        ];

        let balances = compute_source_balances(&sources, &transactions).unwrap();
        assert_eq!(
            balances[0].balance_paise,
            Some(36_893_488_147_419_103_230_i128)
        );
    }
}
