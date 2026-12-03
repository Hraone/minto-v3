//! Net-worth calculations over source-derived whole-paise inputs.
//!
//! This mirrors V2's compute_net_worth rules. The caller must pass rows scoped
//! to the authenticated user; this module performs no queries or writes.

use crate::source_accounts::{AccountBalance, AccountSource, Direction, SourceKind};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TripShareStatus {
    Pending,
    Accepted,
    Settled,
    Rejected,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NetWorthCategory {
    Investment,
    Lending,
    Other,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NetWorthTransaction {
    pub amount_paise: u64,
    pub direction: Direction,
    pub category: NetWorthCategory,
    pub trip_expense_share_id: Option<String>,
    pub trip_share_status: Option<TripShareStatus>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ManualItemType {
    Asset,
    Liability,
    Other,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ManualNetWorthItem {
    pub amount_paise: u64,
    pub item_type: ManualItemType,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NetWorthSummary {
    pub total_savings_paise: i128,
    pub total_invested_paise: i128,
    pub total_lent_paise: i128,
    pub trip_payables_paise: u128,
    pub total_credit_card_debt_paise: u128,
    pub manual_assets_paise: u128,
    pub manual_liabilities_paise: u128,
    /// Rounded to one decimal place, in tenths of a percent.
    pub overall_utilization_tenths_pct: Option<u128>,
    pub net_worth_paise: i128,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NetWorthError {
    Overflow,
}

fn add_unsigned(total: &mut u128, amount: u64) -> Result<(), NetWorthError> {
    *total = total
        .checked_add(u128::from(amount))
        .ok_or(NetWorthError::Overflow)?;
    Ok(())
}

fn add_signed(total: &mut i128, amount: u64, direction: Direction) -> Result<(), NetWorthError> {
    let amount = i128::from(amount);
    *total = match direction {
        Direction::Out => total.checked_add(amount),
        Direction::In => total.checked_sub(amount),
    }
    .ok_or(NetWorthError::Overflow)?;
    Ok(())
}

fn rounded_ratio_tenths(numerator: u128, denominator: u128) -> Result<u128, NetWorthError> {
    let scaled = numerator
        .checked_mul(1_000)
        .ok_or(NetWorthError::Overflow)?;
    let quotient = scaled / denominator;
    let remainder = scaled % denominator;
    let twice_remainder = remainder.checked_mul(2).ok_or(NetWorthError::Overflow)?;

    if twice_remainder > denominator || (twice_remainder == denominator && quotient % 2 == 1) {
        quotient.checked_add(1).ok_or(NetWorthError::Overflow)
    } else {
        Ok(quotient)
    }
}

/// Computes the user's net worth from source balances, ledger transactions,
/// manual items, and trip payables using whole paise.
pub fn compute_net_worth(
    sources: &[AccountSource],
    balances: &[AccountBalance],
    transactions: &[NetWorthTransaction],
    manual_items: &[ManualNetWorthItem],
    trip_payables_paise: u128,
) -> Result<NetWorthSummary, NetWorthError> {
    let mut total_savings_paise = 0_i128;
    let mut total_credit_card_debt_paise = 0_u128;

    for balance in balances {
        match balance.kind {
            SourceKind::Savings | SourceKind::Cash => {
                total_savings_paise = total_savings_paise
                    .checked_add(balance.balance_paise.unwrap_or_default())
                    .ok_or(NetWorthError::Overflow)?;
            }
            SourceKind::CreditCard => {
                let outstanding = balance.outstanding_paise.unwrap_or_default();
                total_credit_card_debt_paise = total_credit_card_debt_paise
                    .checked_add(outstanding)
                    .ok_or(NetWorthError::Overflow)?;
            }
        }
    }

    let mut total_credit_card_limit_paise = 0_u128;
    for source in sources
        .iter()
        .filter(|source| source.kind == SourceKind::CreditCard)
    {
        if let Some(limit) = source.credit_limit_paise.filter(|limit| *limit > 0) {
            add_unsigned(&mut total_credit_card_limit_paise, limit)?;
        }
    }

    let mut invested_paise = 0_i128;
    let mut lent_paise = 0_i128;
    for transaction in transactions {
        if transaction.amount_paise == 0 {
            continue;
        }
        match transaction.category {
            NetWorthCategory::Investment => {
                add_signed(
                    &mut invested_paise,
                    transaction.amount_paise,
                    transaction.direction,
                )?;
            }
            NetWorthCategory::Lending => {
                let counts_as_asset = transaction.trip_expense_share_id.is_none()
                    || matches!(
                        transaction.trip_share_status,
                        Some(
                            TripShareStatus::Pending
                                | TripShareStatus::Accepted
                                | TripShareStatus::Settled
                        )
                    );
                if counts_as_asset {
                    add_signed(
                        &mut lent_paise,
                        transaction.amount_paise,
                        transaction.direction,
                    )?;
                }
            }
            NetWorthCategory::Other => {}
        }
    }

    let mut manual_assets_paise = 0_u128;
    let mut manual_liabilities_paise = 0_u128;
    for item in manual_items {
        match item.item_type {
            ManualItemType::Asset => add_unsigned(&mut manual_assets_paise, item.amount_paise)?,
            ManualItemType::Liability => {
                add_unsigned(&mut manual_liabilities_paise, item.amount_paise)?
            }
            ManualItemType::Other => {}
        }
    }

    let overall_utilization_tenths_pct = if total_credit_card_limit_paise == 0 {
        None
    } else {
        Some(rounded_ratio_tenths(
            total_credit_card_debt_paise,
            total_credit_card_limit_paise,
        )?)
    };

    let net_worth_paise = total_savings_paise
        .checked_add(invested_paise)
        .and_then(|value| value.checked_add(lent_paise))
        .and_then(|value| {
            i128::try_from(manual_assets_paise)
                .ok()
                .and_then(|assets| value.checked_add(assets))
        })
        .and_then(|value| {
            i128::try_from(total_credit_card_debt_paise)
                .ok()
                .and_then(|debt| value.checked_sub(debt))
        })
        .and_then(|value| {
            i128::try_from(manual_liabilities_paise)
                .ok()
                .and_then(|liabilities| value.checked_sub(liabilities))
        })
        .and_then(|value| {
            i128::try_from(trip_payables_paise)
                .ok()
                .and_then(|payables| value.checked_sub(payables))
        })
        .ok_or(NetWorthError::Overflow)?;

    Ok(NetWorthSummary {
        total_savings_paise,
        total_invested_paise: invested_paise,
        total_lent_paise: lent_paise,
        trip_payables_paise,
        total_credit_card_debt_paise,
        manual_assets_paise,
        manual_liabilities_paise,
        overall_utilization_tenths_pct,
        net_worth_paise,
    })
}

#[cfg(test)]
mod tests {
    use super::{
        ManualItemType, ManualNetWorthItem, NetWorthCategory, NetWorthTransaction, TripShareStatus,
        compute_net_worth,
    };
    use crate::source_accounts::{AccountBalance, AccountSource, Direction, SourceKind};

    fn source(kind: SourceKind, limit: Option<u64>) -> AccountSource {
        AccountSource {
            id: format!("{kind:?}"),
            kind,
            opening_balance_paise: 0,
            minimum_balance_paise: 0,
            credit_limit_paise: limit,
        }
    }

    fn balance(kind: SourceKind, savings: Option<i128>, debt: Option<u128>) -> AccountBalance {
        AccountBalance {
            source_id: format!("{kind:?}"),
            kind,
            balance_paise: savings,
            outstanding_paise: debt,
            limit_left_paise: None,
            below_minimum: false,
        }
    }

    fn transaction(
        amount_paise: u64,
        direction: Direction,
        category: NetWorthCategory,
        share_id: Option<&str>,
        share_status: Option<TripShareStatus>,
    ) -> NetWorthTransaction {
        NetWorthTransaction {
            amount_paise,
            direction,
            category,
            trip_expense_share_id: share_id.map(str::to_owned),
            trip_share_status: share_status,
        }
    }

    #[test]
    fn matches_v2_investment_lending_manual_and_source_net_worth_rules() {
        let sources = vec![
            source(SourceKind::Savings, None),
            source(SourceKind::Cash, None),
            source(SourceKind::CreditCard, Some(10_000)),
            source(SourceKind::CreditCard, Some(5_000)),
            source(SourceKind::CreditCard, Some(0)),
        ];
        let balances = vec![
            balance(SourceKind::Savings, Some(20_000), None),
            balance(SourceKind::Cash, Some(-1_000), None),
            balance(SourceKind::CreditCard, None, Some(2_500)),
            balance(SourceKind::CreditCard, None, Some(0)),
        ];
        let transactions = vec![
            transaction(
                5_000,
                Direction::Out,
                NetWorthCategory::Investment,
                None,
                None,
            ),
            transaction(
                1_000,
                Direction::In,
                NetWorthCategory::Investment,
                None,
                None,
            ),
            transaction(2_000, Direction::Out, NetWorthCategory::Lending, None, None),
            transaction(500, Direction::In, NetWorthCategory::Lending, None, None),
            transaction(
                700,
                Direction::Out,
                NetWorthCategory::Lending,
                Some("share-1"),
                Some(TripShareStatus::Pending),
            ),
            transaction(
                300,
                Direction::Out,
                NetWorthCategory::Lending,
                Some("share-2"),
                Some(TripShareStatus::Rejected),
            ),
            transaction(900, Direction::Out, NetWorthCategory::Other, None, None),
        ];
        let manual = vec![
            ManualNetWorthItem {
                amount_paise: 4_000,
                item_type: ManualItemType::Asset,
            },
            ManualNetWorthItem {
                amount_paise: 1_000,
                item_type: ManualItemType::Liability,
            },
            ManualNetWorthItem {
                amount_paise: 7_000,
                item_type: ManualItemType::Other,
            },
        ];

        let result = compute_net_worth(&sources, &balances, &transactions, &manual, 800).unwrap();
        assert_eq!(result.total_savings_paise, 19_000);
        assert_eq!(result.total_invested_paise, 4_000);
        assert_eq!(result.total_lent_paise, 2_200);
        assert_eq!(result.trip_payables_paise, 800);
        assert_eq!(result.total_credit_card_debt_paise, 2_500);
        assert_eq!(result.manual_assets_paise, 4_000);
        assert_eq!(result.manual_liabilities_paise, 1_000);
        assert_eq!(result.overall_utilization_tenths_pct, Some(167));
        assert_eq!(result.net_worth_paise, 24_900);
    }

    #[test]
    fn returns_no_utilization_without_a_credit_limit() {
        let result = compute_net_worth(&[], &[], &[], &[], 0).unwrap();
        assert_eq!(result.overall_utilization_tenths_pct, None);
    }
}
