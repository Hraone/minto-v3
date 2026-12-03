//! Pure Trip Mode balance calculations over whole paise.
//!
//! Monetary input conversion is deliberately outside this module. Callers
//! should provide amounts that have already been converted to integer paise.

use std::collections::{BTreeMap, HashMap};

use icu_casemap::CaseMapper;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TripMember {
    pub id: String,
    pub aliases: Vec<String>,
    pub is_owner: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TripExpense {
    pub id: String,
    pub amount_paise: u64,
    pub payer_member_id: Option<String>,
    pub paid_by: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShareStatus {
    Pending,
    Accepted,
    Settled,
    Rejected,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TripShare {
    pub expense_id: String,
    pub amount_paise: u64,
    pub member_id: Option<String>,
    pub participant_name: Option<String>,
    pub status: ShareStatus,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SettlementStatus {
    Pending,
    Paid,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TripSettlement {
    pub amount_paise: u64,
    pub from_member_id: Option<String>,
    pub to_member_id: Option<String>,
    pub from_person: Option<String>,
    pub to_person: Option<String>,
    pub status: SettlementStatus,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LegacySplit {
    pub expense_id: String,
    pub share_amount_paise: u64,
    pub member_id: Option<String>,
    pub participant_name: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TripBalance {
    pub paid_paise: u128,
    pub owed_paise: u128,
    pub net_paise: i128,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SettlementSuggestion {
    pub from_member_id: String,
    pub to_member_id: String,
    pub amount_paise: u128,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TripAccountingError {
    Overflow,
}

fn normalized(value: &str) -> String {
    CaseMapper::new().fold_string(value.trim()).into_owned()
}

fn aliases_for(members: &[TripMember]) -> HashMap<String, String> {
    let mut aliases = HashMap::new();
    for member in members {
        aliases.insert(member.id.clone(), member.id.clone());
        for alias in &member.aliases {
            if !alias.trim().is_empty() {
                aliases.insert(normalized(alias), member.id.clone());
            }
        }
        if member.is_owner {
            aliases.insert("you".to_owned(), member.id.clone());
        }
    }
    aliases
}

fn resolve(value: Option<&str>, aliases: &HashMap<String, String>) -> Option<String> {
    let value = value?;
    aliases
        .get(value)
        .or_else(|| aliases.get(&normalized(value)))
        .cloned()
}

fn add_u128(target: &mut u128, amount: u64) -> Result<(), TripAccountingError> {
    *target = target
        .checked_add(u128::from(amount))
        .ok_or(TripAccountingError::Overflow)?;
    Ok(())
}

/// Returns paid, owed, and net whole-paise totals keyed by stable trip member ID.
///
/// Pending, accepted, and settled shares count as owed; rejected shares do
/// not. Pending settlements never change a balance. Legacy name-only splits
/// are used only if an expense has no share rows at all, matching V2.
pub fn calculate_balances(
    members: &[TripMember],
    expenses: &[TripExpense],
    shares: &[TripShare],
    settlements: &[TripSettlement],
    legacy_splits: &[LegacySplit],
) -> Result<BTreeMap<String, TripBalance>, TripAccountingError> {
    let aliases = aliases_for(members);
    let mut paid = BTreeMap::<String, u128>::new();
    let mut owed = BTreeMap::<String, u128>::new();
    for member in members {
        paid.entry(member.id.clone()).or_default();
        owed.entry(member.id.clone()).or_default();
    }

    for expense in expenses {
        let payer = expense
            .payer_member_id
            .clone()
            .or_else(|| resolve(expense.paid_by.as_deref(), &aliases));
        if let Some(payer) = payer
            && let Some(amount) = paid.get_mut(&payer)
        {
            add_u128(amount, expense.amount_paise)?;
        }
    }

    let mut expenses_with_shares = std::collections::HashSet::new();
    for share in shares {
        expenses_with_shares.insert(share.expense_id.clone());
        if !matches!(
            share.status,
            ShareStatus::Pending | ShareStatus::Accepted | ShareStatus::Settled
        ) {
            continue;
        }

        let member_id = share
            .member_id
            .clone()
            .or_else(|| resolve(share.participant_name.as_deref(), &aliases));
        if let Some(member_id) = member_id
            && let Some(amount) = owed.get_mut(&member_id)
        {
            add_u128(amount, share.amount_paise)?;
        }
    }

    for split in legacy_splits {
        if expenses_with_shares.contains(&split.expense_id) {
            continue;
        }
        let member_id = split
            .member_id
            .clone()
            .or_else(|| resolve(split.participant_name.as_deref(), &aliases));
        if let Some(member_id) = member_id
            && let Some(amount) = owed.get_mut(&member_id)
        {
            add_u128(amount, split.share_amount_paise)?;
        }
    }

    let mut balances = BTreeMap::new();
    for member in members {
        let paid_paise = paid.get(&member.id).copied().unwrap_or_default();
        let owed_paise = owed.get(&member.id).copied().unwrap_or_default();
        let net_paise = i128::try_from(paid_paise)
            .and_then(|paid| i128::try_from(owed_paise).map(|owed| paid - owed))
            .map_err(|_| TripAccountingError::Overflow)?;
        balances.insert(
            member.id.clone(),
            TripBalance {
                paid_paise,
                owed_paise,
                net_paise,
            },
        );
    }

    for settlement in settlements {
        if settlement.status != SettlementStatus::Paid {
            continue;
        }
        let from = settlement
            .from_member_id
            .clone()
            .or_else(|| resolve(settlement.from_person.as_deref(), &aliases));
        let to = settlement
            .to_member_id
            .clone()
            .or_else(|| resolve(settlement.to_person.as_deref(), &aliases));
        let (Some(from), Some(to)) = (from, to) else {
            continue;
        };
        if from == to || !balances.contains_key(&from) || !balances.contains_key(&to) {
            continue;
        }

        let amount = i128::from(settlement.amount_paise);
        let from_balance = balances
            .get_mut(&from)
            .ok_or(TripAccountingError::Overflow)?;
        from_balance.net_paise = from_balance
            .net_paise
            .checked_add(amount)
            .ok_or(TripAccountingError::Overflow)?;
        let to_balance = balances.get_mut(&to).ok_or(TripAccountingError::Overflow)?;
        to_balance.net_paise = to_balance
            .net_paise
            .checked_sub(amount)
            .ok_or(TripAccountingError::Overflow)?;
    }

    Ok(balances)
}

/// Minimizes the number of transfers needed to clear a net balance map.
pub fn suggested_settlements(net_paise: &[(String, i128)]) -> Vec<SettlementSuggestion> {
    let mut creditors: Vec<(String, u128)> = net_paise
        .iter()
        .filter(|(_, amount)| *amount > 0)
        .map(|(member, amount)| (member.clone(), *amount as u128))
        .collect();
    let mut debtors: Vec<(String, u128)> = net_paise
        .iter()
        .filter(|(_, amount)| *amount < 0)
        .map(|(member, amount)| (member.clone(), amount.unsigned_abs()))
        .collect();

    // `sort_by` is stable, preserving V2's input-map order for tied amounts.
    creditors.sort_by_key(|entry| std::cmp::Reverse(entry.1));
    debtors.sort_by_key(|entry| std::cmp::Reverse(entry.1));

    let mut suggestions = Vec::new();
    let (mut creditor_index, mut debtor_index) = (0, 0);
    while creditor_index < creditors.len() && debtor_index < debtors.len() {
        let amount = creditors[creditor_index].1.min(debtors[debtor_index].1);
        suggestions.push(SettlementSuggestion {
            from_member_id: debtors[debtor_index].0.clone(),
            to_member_id: creditors[creditor_index].0.clone(),
            amount_paise: amount,
        });
        creditors[creditor_index].1 -= amount;
        debtors[debtor_index].1 -= amount;
        if creditors[creditor_index].1 == 0 {
            creditor_index += 1;
        }
        if debtors[debtor_index].1 == 0 {
            debtor_index += 1;
        }
    }
    suggestions
}

/// Pending, accepted, and settled unpaid shares for a user's trip member rows, in whole paise.
pub fn payables_for_user(
    member_ids: &[String],
    expenses: &[TripExpense],
    shares: &[TripShare],
    settlements: &[TripSettlement],
) -> Result<u128, TripAccountingError> {
    let member_ids: std::collections::HashSet<&str> =
        member_ids.iter().map(String::as_str).collect();
    let payer_by_expense: HashMap<&str, Option<&str>> = expenses
        .iter()
        .map(|expense| (expense.id.as_str(), expense.payer_member_id.as_deref()))
        .collect();
    let mut owed = HashMap::<String, i128>::new();

    for share in shares {
        let Some(member_id) = share.member_id.as_deref() else {
            continue;
        };
        if !member_ids.contains(member_id)
            || !matches!(
                share.status,
                ShareStatus::Pending | ShareStatus::Accepted | ShareStatus::Settled
            )
            || payer_by_expense
                .get(share.expense_id.as_str())
                .is_some_and(|payer| *payer == Some(member_id))
        {
            continue;
        }
        let entry = owed.entry(member_id.to_owned()).or_default();
        *entry = entry
            .checked_add(i128::from(share.amount_paise))
            .ok_or(TripAccountingError::Overflow)?;
    }

    for settlement in settlements {
        if settlement.status != SettlementStatus::Paid {
            continue;
        }
        let Some(from_member_id) = settlement.from_member_id.as_deref() else {
            continue;
        };
        if !member_ids.contains(from_member_id) {
            continue;
        }
        let entry = owed.entry(from_member_id.to_owned()).or_default();
        *entry = entry
            .checked_sub(i128::from(settlement.amount_paise))
            .ok_or(TripAccountingError::Overflow)?;
    }

    owed.values().try_fold(0_u128, |total, amount| {
        let positive =
            u128::try_from((*amount).max(0)).map_err(|_| TripAccountingError::Overflow)?;
        total
            .checked_add(positive)
            .ok_or(TripAccountingError::Overflow)
    })
}

#[cfg(test)]
mod tests {
    use super::{
        LegacySplit, SettlementStatus, ShareStatus, TripExpense, TripMember, TripSettlement,
        TripShare, calculate_balances, payables_for_user, suggested_settlements,
    };
    use crate::money::{AmountPaise, ParsedAmount, parse_v2_amount};
    use serde_json::Value;

    fn fixture_id(value: &Value) -> String {
        value
            .as_str()
            .map(str::to_owned)
            .unwrap_or_else(|| value.to_string())
    }

    fn fixture_optional_id(row: &Value, keys: &[&str]) -> Option<String> {
        keys.iter()
            .find_map(|key| row.get(*key).filter(|value| !value.is_null()))
            .map(fixture_id)
    }

    fn fixture_amount_paise(value: &Value) -> u64 {
        let raw = value
            .as_str()
            .map(str::to_owned)
            .unwrap_or_else(|| value.to_string());
        match parse_v2_amount(Some(&raw), true).expect("fixture amount is valid") {
            ParsedAmount::Paise(amount) => amount,
            ParsedAmount::Missing => panic!("fixture amount is present"),
        }
    }

    fn run_trip_compatibility_case(case: &Value) {
        let input = &case["input"];
        let expected = &case["expected"];

        if let Some(member_rows) = input.get("members").and_then(Value::as_array) {
            let members: Vec<TripMember> = member_rows
                .iter()
                .map(|member| TripMember {
                    id: fixture_optional_id(member, &["id", "member_id"])
                        .expect("fixture member has an id"),
                    aliases: ["display_name", "guest_name", "name"]
                        .iter()
                        .filter_map(|key| member.get(*key).and_then(Value::as_str))
                        .map(str::to_owned)
                        .collect(),
                    is_owner: member.get("role").and_then(Value::as_str) == Some("owner"),
                })
                .collect();
            let expenses: Vec<TripExpense> = input["expenses"]
                .as_array()
                .expect("trip fixture has expenses")
                .iter()
                .map(|expense| TripExpense {
                    id: fixture_optional_id(expense, &["id", "trip_expense_id"])
                        .expect("fixture expense has an id"),
                    amount_paise: fixture_amount_paise(&expense["amount"]),
                    payer_member_id: fixture_optional_id(expense, &["payer_member_id"]),
                    paid_by: expense
                        .get("paid_by")
                        .and_then(Value::as_str)
                        .map(str::to_owned),
                })
                .collect();
            let shares: Vec<TripShare> = input["shares"]
                .as_array()
                .expect("trip fixture has shares")
                .iter()
                .map(|share| TripShare {
                    expense_id: fixture_optional_id(share, &["trip_expense_id", "expense_id"])
                        .expect("fixture share has an expense id"),
                    amount_paise: fixture_amount_paise(
                        share
                            .get("amount")
                            .or_else(|| share.get("share_amount"))
                            .expect("fixture share has an amount"),
                    ),
                    member_id: fixture_optional_id(share, &["trip_member_id", "member_id"]),
                    participant_name: share
                        .get("participant_name")
                        .and_then(Value::as_str)
                        .map(str::to_owned),
                    status: match share["status"].as_str() {
                        Some("pending") => ShareStatus::Pending,
                        Some("accepted") => ShareStatus::Accepted,
                        Some("settled") => ShareStatus::Settled,
                        Some("rejected") => ShareStatus::Rejected,
                        other => panic!("unknown fixture share status: {other:?}"),
                    },
                })
                .collect();
            let legacy: Vec<LegacySplit> = input
                .get("legacy_splits")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .map(|split| LegacySplit {
                    expense_id: fixture_optional_id(split, &["trip_expense_id", "expense_id"])
                        .expect("fixture split has an expense id"),
                    share_amount_paise: fixture_amount_paise(&split["share_amount"]),
                    member_id: fixture_optional_id(split, &["trip_member_id", "member_id"]),
                    participant_name: split
                        .get("participant_name")
                        .and_then(Value::as_str)
                        .map(str::to_owned),
                })
                .collect();
            let settlements: Vec<TripSettlement> = input["settlements"]
                .as_array()
                .expect("trip fixture has settlements")
                .iter()
                .map(|settlement| TripSettlement {
                    amount_paise: fixture_amount_paise(&settlement["amount"]),
                    from_member_id: fixture_optional_id(settlement, &["from_member_id"]),
                    to_member_id: fixture_optional_id(settlement, &["to_member_id"]),
                    from_person: settlement
                        .get("from_person")
                        .and_then(Value::as_str)
                        .map(str::to_owned),
                    to_person: settlement
                        .get("to_person")
                        .and_then(Value::as_str)
                        .map(str::to_owned),
                    status: match settlement["status"].as_str() {
                        Some("pending") => SettlementStatus::Pending,
                        Some("paid") => SettlementStatus::Paid,
                        other => panic!("unknown fixture settlement status: {other:?}"),
                    },
                })
                .collect();

            let balances = calculate_balances(&members, &expenses, &shares, &settlements, &legacy)
                .expect("fixture balances fit");
            for (metric, field) in [
                ("paid_paise", "paid_paise"),
                ("owed_paise", "owed_paise"),
                ("net_paise", "net_paise"),
            ] {
                if let Some(expected_values) = expected.get(metric).and_then(Value::as_object) {
                    for (id, expected_value) in expected_values {
                        let balance = balances.get(id).expect("expected member exists");
                        let actual = match field {
                            "paid_paise" => i128::try_from(balance.paid_paise).unwrap(),
                            "owed_paise" => i128::try_from(balance.owed_paise).unwrap(),
                            _ => balance.net_paise,
                        };
                        assert_eq!(
                            actual,
                            expected_value.as_i64().unwrap().into(),
                            "{}",
                            case["id"]
                        );
                    }
                }
            }

            let member_ids: Vec<String> = input["payable_member_ids"]
                .as_array()
                .expect("trip fixture has payable members")
                .iter()
                .map(fixture_id)
                .collect();
            let payables = payables_for_user(&member_ids, &expenses, &shares, &settlements)
                .expect("fixture payables fit");
            let expected_payables =
                u128::from(expected["trip_payables_rupees"].as_u64().unwrap()) * 100;
            assert_eq!(payables, expected_payables, "{}", case["id"]);
        }

        if let Some(net_values) = input.get("net_paise").and_then(Value::as_object) {
            let net: Vec<(String, i128)> = net_values
                .iter()
                .map(|(id, amount)| (id.clone(), i128::from(amount.as_i64().unwrap())))
                .collect();
            let suggestions = suggested_settlements(&net);
            let expected_payments = expected["payments"].as_array().unwrap();
            assert_eq!(suggestions.len(), expected_payments.len(), "{}", case["id"]);
            for (suggestion, payment) in suggestions.iter().zip(expected_payments) {
                assert_eq!(
                    suggestion.from_member_id,
                    fixture_id(&payment["from_member_id"])
                );
                assert_eq!(
                    suggestion.to_member_id,
                    fixture_id(&payment["to_member_id"])
                );
                assert_eq!(
                    suggestion.amount_paise,
                    u128::from(fixture_amount_paise(&payment["amount_rupees"])),
                    "{}",
                    case["id"]
                );
            }
        }

        if let Some(total) = input.get("total_paise").and_then(Value::as_u64) {
            let names = input["names"].as_array().unwrap();
            let split = AmountPaise::new(total)
                .unwrap()
                .split_equally(names.len())
                .unwrap();
            assert_eq!(
                split.iter().map(|amount| amount.paise()).sum::<u64>(),
                total
            );
            for (name, amount) in names.iter().zip(split) {
                assert_eq!(
                    expected["shares_paise"][name.as_str().unwrap()].as_u64(),
                    Some(amount.paise()),
                    "{}",
                    case["id"]
                );
            }
        }
    }

    #[test]
    fn v2_trip_accounting_fixture_cases_match_rust_calculations() {
        let fixtures: Value = serde_json::from_str(include_str!(
            "../../tests/compatibility/v2_trip_accounting.json"
        ))
        .unwrap();
        for case in fixtures["cases"].as_array().unwrap() {
            run_trip_compatibility_case(case);
        }
    }

    fn members() -> Vec<TripMember> {
        vec![
            TripMember {
                id: "owner".into(),
                aliases: vec!["Alice".into()],
                is_owner: true,
            },
            TripMember {
                id: "friend".into(),
                aliases: vec!["Bob".into()],
                is_owner: false,
            },
            TripMember {
                id: "guest".into(),
                aliases: vec!["Guest".into()],
                is_owner: false,
            },
        ]
    }

    #[test]
    fn pending_shares_count_by_default_and_rejected_shares_are_ignored() {
        let expenses = vec![TripExpense {
            id: "e1".into(),
            amount_paise: 900,
            payer_member_id: Some("owner".into()),
            paid_by: None,
        }];
        let shares = vec![
            TripShare {
                expense_id: "e1".into(),
                amount_paise: 300,
                member_id: Some("friend".into()),
                participant_name: None,
                status: ShareStatus::Accepted,
            },
            TripShare {
                expense_id: "e1".into(),
                amount_paise: 300,
                member_id: Some("guest".into()),
                participant_name: None,
                status: ShareStatus::Pending,
            },
            TripShare {
                expense_id: "e1".into(),
                amount_paise: 300,
                member_id: Some("owner".into()),
                participant_name: None,
                status: ShareStatus::Rejected,
            },
        ];

        let balances = calculate_balances(&members(), &expenses, &shares, &[], &[]).unwrap();
        assert_eq!(balances["friend"].owed_paise, 300);
        assert_eq!(balances["guest"].owed_paise, 300);
        assert_eq!(balances["owner"].owed_paise, 0);
    }

    #[test]
    fn legacy_aliases_use_full_unicode_case_folding() {
        let mut members = members();
        members[1].aliases = vec!["Straße".into()];
        let shares = vec![TripShare {
            expense_id: "e1".into(),
            amount_paise: 125,
            member_id: None,
            participant_name: Some("STRASSE".into()),
            status: ShareStatus::Pending,
        }];

        let balances = calculate_balances(&members, &[], &shares, &[], &[]).unwrap();
        assert_eq!(balances["friend"].owed_paise, 125);
    }

    #[test]
    fn legacy_splits_apply_only_when_an_expense_has_no_share_rows() {
        let members = members();
        let expenses = vec![
            TripExpense {
                id: "old".into(),
                amount_paise: 500,
                payer_member_id: None,
                paid_by: Some("you".into()),
            },
            TripExpense {
                id: "new".into(),
                amount_paise: 500,
                payer_member_id: None,
                paid_by: Some("Alice".into()),
            },
        ];
        let shares = vec![TripShare {
            expense_id: "new".into(),
            amount_paise: 100,
            member_id: Some("friend".into()),
            participant_name: None,
            status: ShareStatus::Rejected,
        }];
        let legacy = vec![
            LegacySplit {
                expense_id: "old".into(),
                share_amount_paise: 200,
                member_id: None,
                participant_name: Some("Bob".into()),
            },
            LegacySplit {
                expense_id: "new".into(),
                share_amount_paise: 400,
                member_id: Some("guest".into()),
                participant_name: None,
            },
        ];

        let balances = calculate_balances(&members, &expenses, &shares, &[], &legacy).unwrap();
        assert_eq!(balances["guest"].owed_paise, 0);
        assert_eq!(balances["friend"].paid_paise, 0);
        assert_eq!(balances["owner"].paid_paise, 1_000);
        assert_eq!(balances["friend"].owed_paise, 200);
    }

    #[test]
    fn paid_settlements_change_net_and_pending_settlements_do_not() {
        let members = members();
        let shares = vec![TripShare {
            expense_id: "e1".into(),
            amount_paise: 700,
            member_id: Some("friend".into()),
            participant_name: None,
            status: ShareStatus::Accepted,
        }];
        let pending = TripSettlement {
            amount_paise: 250,
            from_member_id: Some("friend".into()),
            to_member_id: Some("owner".into()),
            from_person: None,
            to_person: None,
            status: SettlementStatus::Pending,
        };
        let paid = TripSettlement {
            status: SettlementStatus::Paid,
            ..pending.clone()
        };

        let original = calculate_balances(&members, &[], &shares, &[pending], &[]).unwrap();
        assert_eq!(original["friend"].net_paise, -700);

        let after = calculate_balances(&members, &[], &shares, &[paid], &[]).unwrap();
        assert_eq!(after["friend"].net_paise, -450);
        assert_eq!(after["owner"].net_paise, -250);
    }

    #[test]
    fn suggestions_preserve_total_and_emit_only_needed_payments() {
        let net = vec![
            ("owner".to_owned(), 700),
            ("friend".to_owned(), -200),
            ("guest".to_owned(), -500),
        ];
        let suggestions = suggested_settlements(&net);

        assert_eq!(suggestions.len(), 2);
        assert_eq!(suggestions[0].amount_paise, 500);
        assert_eq!(suggestions[0].from_member_id, "guest");
        assert_eq!(suggestions[1].amount_paise, 200);
        assert_eq!(suggestions[1].from_member_id, "friend");
    }

    #[test]
    fn tied_suggestions_preserve_v2_member_input_order() {
        let net = vec![
            ("credit-z".to_owned(), 500),
            ("credit-a".to_owned(), 500),
            ("debt-z".to_owned(), -500),
            ("debt-a".to_owned(), -500),
        ];
        let suggestions = suggested_settlements(&net);

        assert_eq!(suggestions.len(), 2);
        assert_eq!(suggestions[0].from_member_id, "debt-z");
        assert_eq!(suggestions[0].to_member_id, "credit-z");
        assert_eq!(suggestions[1].from_member_id, "debt-a");
        assert_eq!(suggestions[1].to_member_id, "credit-a");
    }

    #[test]
    fn user_payables_exclude_own_expenses_and_subtract_paid_settlements() {
        let member_ids = vec!["friend".to_owned()];
        let expenses = vec![TripExpense {
            id: "e1".into(),
            amount_paise: 1_000,
            payer_member_id: Some("friend".into()),
            paid_by: None,
        }];
        let shares = vec![
            TripShare {
                expense_id: "e1".into(),
                amount_paise: 500,
                member_id: Some("friend".into()),
                participant_name: None,
                status: ShareStatus::Accepted,
            },
            TripShare {
                expense_id: "e2".into(),
                amount_paise: 800,
                member_id: Some("friend".into()),
                participant_name: None,
                status: ShareStatus::Settled,
            },
        ];
        let settlements = vec![TripSettlement {
            amount_paise: 300,
            from_member_id: Some("friend".into()),
            to_member_id: Some("owner".into()),
            from_person: None,
            to_person: None,
            status: SettlementStatus::Paid,
        }];

        assert_eq!(
            payables_for_user(&member_ids, &expenses, &shares, &settlements).unwrap(),
            500
        );
    }
}
