# Minto V2 — Database Map (Preliminary SQL Inventory)

> Extracted from `schema.sql` and `minto_v2_migration.sql` only. This is not live Supabase introspection and does not establish which statements have been applied in production.

## Tables (28)

- `public.category_budgets`
- `public.credit_card_loan_payments`
- `public.credit_card_loans`
- `public.entries`
- `public.fixed_expense_payments`
- `public.fixed_expenses`
- `public.fixed_income_payments`
- `public.fixed_incomes`
- `public.friend_requests`
- `public.friends`
- `public.monthly_report_sends`
- `public.net_worth_items`
- `public.net_worth_security`
- `public.net_worth_snapshots`
- `public.profiles`
- `public.report_history`
- `public.transactions`
- `public.trip_expense_shares`
- `public.trip_expense_splits`
- `public.trip_expenses`
- `public.trip_members`
- `public.trip_participants`
- `public.trip_settlement_events`
- `public.trip_settlements`
- `public.trips`
- `public.user_categories`
- `public.user_sources`
- `public.wishlists`

## Functions (31)

- `public.accept_trip_expense_share`
- `public.add_trip_minto_member`
- `public.create_minto_transaction`
- `public.create_shared_trip_expense`
- `public.create_trip_owner_member`
- `public.create_trip_settlement`
- `public.current_trip_expense_permissions`
- `public.current_trip_member_id`
- `public.current_trip_payables`
- `public.current_trip_settlement_links`
- `public.current_trip_share_links`
- `public.delete_unlinked_trip_expense`
- `public.is_trip_expense_author`
- `public.is_trip_member`
- `public.is_trip_owner`
- `public.list_minto_friend_requests`
- `public.list_minto_friends`
- `public.list_trip_friend_suggestions`
- `public.preserve_trip_member_snapshot_on_user_delete`
- `public.reassign_rejected_trip_share`
- `public.record_trip_settlement_receipt`
- `public.reject_trip_expense_share`
- `public.remove_minto_friend`
- `public.respond_friend_request`
- `public.search_minto_users`
- `public.send_friend_request`
- `public.set_trip_settlement_paid`
- `public.trip_is_mutable`
- `public.trip_member_net`
- `public.update_solo_trip_expense`
- `public.update_unlinked_trip_expense`

## RLS policies (39)

- `"authors delete mutable trip expenses"`
- `"authors update mutable trip expenses"`
- `"friend pairs visible to participants"`
- `"friend requests visible to participants"`
- `"members add trip expenses"`
- `"own categories"`
- `"own category budgets"`
- `"own credit card loan payments"`
- `"own credit card loans"`
- `"own entries"`
- `"own fixed expense payments"`
- `"own fixed expenses"`
- `"own fixed income payments"`
- `"own fixed incomes"`
- `"own monthly report sends"`
- `"own profile"`
- `"own report history"`
- `"own sources"`
- `"own transactions"`
- `"own trip expense splits"`
- `"own trip expenses"`
- `"own trip participants"`
- `"own trip settlements"`
- `"own trips"`
- `"trip expense shares visible to members"`
- `"trip expense split author writes"`
- `"trip expense splits visible to members"`
- `"trip expenses visible to members"`
- `"trip members visible to members"`
- `"trip owners add members"`
- `"trip owners create trips"`
- `"trip owners delete mutable trips"`
- `"trip owners remove members"`
- `"trip owners update members"`
- `"trip owners update mutable trips"`
- `"trip settlement events visible to members"`
- `"trip settlements visible to members"`
- `"trips visible to active members"`
- `"users manage own wishlist"`

## Indexes (39)

- `category_budgets_user_month_idx`
- `credit_card_loan_payments_loan_idx`
- `credit_card_loan_payments_user_idx`
- `credit_card_loans_source_idx`
- `credit_card_loans_user_idx`
- `entries_user_id_idempotency_key_uidx`
- `fixed_expense_payments_txn_idx`
- `fixed_expenses_user_loan_unique_idx`
- `fixed_income_payments_txn_idx`
- `fixed_incomes_one_salary_per_user_idx`
- `friend_requests_one_active_pair_idx`
- `friend_requests_receiver_idx`
- `friend_requests_sender_idx`
- `friends_user_b_idx`
- `net_worth_items_user_date_idx`
- `net_worth_items_user_idx`
- `net_worth_snapshots_user_date_idx`
- `profiles_username_lower_uidx`
- `report_history_user_idx`
- `transactions_transfer_group_idx`
- `transactions_trip_expense_idx`
- `transactions_trip_share_idx`
- `transactions_user_date_idx`
- `transactions_user_source_date_idx`
- `trip_expense_shares_expense_idx`
- `trip_expense_shares_member_status_idx`
- `trip_expense_splits_member_idx`
- `trip_expenses_category_idx`
- `trip_members_guest_name_uidx`
- `trip_members_trip_active_idx`
- `trip_members_user_idx`
- `trip_members_user_uidx`
- `trip_settlement_events_settlement_idx`
- `trip_settlements_from_member_idx`
- `trip_settlements_to_member_idx`
- `trip_settlements_trip_idx`
- `trips_dates_idx`
- `trips_status_idx`
- `wishlists_user_status_created_idx`

## Triggers (2)

- `create_trip_owner_member`
- `preserve_trip_member_snapshot_on_user_delete`

## Limitations and next steps

- Review every additional SQL migration in the repository and establish execution order/status.
- Map columns, types, defaults, nullability, primary/foreign keys, checks, grants, RLS expressions, trigger bodies, function bodies, and dependencies.
- Inspect the live Supabase catalog using read-only queries before proposing schema changes.
- Storage buckets/policies, Realtime publication membership, extensions, Auth settings, and pg_cron configuration are not covered here.
- Runtime queries may reference objects not fully represented in these two files.

No SQL was executed. Do not apply this inventory as a migration. Preserve RLS, grants, constraints, triggers, and backward compatibility while V2 and V3 coexist.
