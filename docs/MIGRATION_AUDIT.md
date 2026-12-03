# Minto V2 — Initial Migration Audit

> Status: initial static-source inventory. This is not yet a complete behavior or security audit. No production systems were accessed and no database changes were made.

## Source examined

- Repository: [Hraone/minto](https://github.com/Hraone/minto)
- Primary backend: `app.py` at V2 source commit `d3ac50c07c6d758382deca3905b66a981f40df94` (8,673 lines; 371,891 characters)
- Database files: `schema.sql` and `minto_v2_migration.sql`
- Additional modules: `dashboard_finance.py`, `trip_accounting.py`, `admin_panel.py`, `report_pdf.py`, `login_performance.py`, `feedback_validation.py`, `admin_validation.py`, `user_nicknames.py`
- Frontend: Jinja templates under `templates/`, browser assets under `static/`
- Tests: Python unittest suite under `tests/`

## Initial findings

1. Flask application has **105 route decorators** in `app.py`, spanning authentication, profile, personal finance, trips, chat, notifications, reports, admin, and PWA support.
2. Cross-cutting request behavior includes four `before_request` hooks, two `after_request` hooks, and a template context processor.
3. The app uses Supabase's Python client and directly invokes table query chains throughout route handlers and helper functions.
4. Session state drives authentication, mode, theme, and profile preferences. A Trip-mode endpoint allow-list prevents personal finance pages from appearing in Trip mode.
5. Request timing is already instrumented: total request duration is logged and returned as a `Server-Timing` header. Template-context timing is also logged.
6. The frontend is server-rendered Jinja with JavaScript-enhanced pages and APIs; the mobile/API contract must therefore be extracted from both route handlers and templates.
7. Existing test coverage includes dashboard finance calculations, login profile loading, admin validation, and feedback validation. These tests are useful parity anchors but do not cover the full route surface.

## Route inventory

The following inventory is extracted from Flask route decorators. It records declared methods (Flask's default is GET when no methods list is specified), handler names, and source line numbers. Decorators or methods assembled dynamically elsewhere may need separate review.

| Path | Declared methods | Handler | app.py line |
|---|---|---|---:|
| /signup | GET,POST | `signup()` | 1360 |
| /login | GET,POST | `login()` | 1398 |
| /auth/passkey-login | POST | `passkey_login()` | 1516 |
| /auth/passkey-flag | POST | `passkey_flag()` | 1563 |
| /auth/passkey-token | POST | `passkey_token()` | 1581 |
| /friends/sharing | POST | `save_friend_sharing_preferences()` | 1667 |
| /friends/<username>/wishlist/data | GET | `friend_wishlist_data()` | 1689 |
| /friends/<username>/wishlist | GET | `view_friend_wishlist()` | 1706 |
| /friends | GET | `friends()` | 1727 |
| /feedback | GET,POST | `feedback()` | 1766 |
| /wishlist | GET,POST | `wishlist()` | 1847 |
| /wishlist/<int:item_id>/update | POST | `update_wishlist_item()` | 1888 |
| /profile/change-password | POST | `profile_change_password()` | 1946 |
| /profile/reset-password | POST | `profile_reset_password()` | 1990 |
| /profile | GET | `profile()` | 1997 |
| /profile/trip-chat-notifications | POST | `update_trip_chat_notifications()` | 2121 |
| /profile/browser-push | POST | `update_browser_push_notifications()` | 2158 |
| /profile/daily-expense-notifications | POST | `update_daily_expense_notifications()` | 2254 |
| /profile/daily-expense-notifications/test | POST | `send_daily_expense_notification_test()` | 2328 |
| /internal/daily-expense-notifications | POST | `daily_expense_notifications_cron()` | 2710 |
| /profile/finance-audit | GET,POST | `monthly_finance_audit()` | 2727 |
| /profile/contact-sharing | POST | `update_profile_contact_sharing()` | 2860 |
| /profile/username | POST | `update_profile_username()` | 2900 |
| /profile/default-expense-account | POST | `update_default_expense_account()` | 2922 |
| /friends/requests | POST | `send_friend_request()` | 2950 |
| /friends/requests/<int:request_id> | POST | `respond_friend_request()` | 2976 |
| /friends/remove | POST | `remove_minto_friend()` | 2994 |
| /profile/genz-mode | POST | `update_profile_genz_mode()` | 3008 |
| /profile/emoji | POST | `update_profile_emoji()` | 3022 |
| /profile/money-plan | POST | `update_money_plan()` | 3046 |
| /profile/theme | POST | `update_profile_theme()` | 3080 |
| /profile/color-theme | POST | `update_profile_color_theme()` | 3103 |
| /profile/name | POST | `update_profile_name()` | 3123 |
| /planner | GET | `planner()` | 3185 |
| /reports | GET | `reports()` | 3344 |
| /reports/history | GET | `reports_history()` | 3367 |
| /transactions/download.csv | GET | `download_transactions_csv()` | 3423 |
| /reports/download | GET | `download_report()` | 3482 |
| /internal/monthly-reports | POST | `monthly_reports_cron()` | 3698 |
| /info | GET | `info()` | 3716 |
| /privacy | GET | `privacy_policy()` | 3721 |
| /terms | GET | `terms_conditions()` | 3726 |
| /logout | GET | `logout()` | 3731 |
| /net-worth | GET,POST | `net_worth()` | 3737 |
| /net-worth/lock | POST | `lock_net_worth()` | 3984 |
| / | GET,POST | `entry()` | 4027 |
| /pay-cc-bill | GET,POST | `pay_cc_bill()` | 4164 |
| /categories/add | POST | `add_category()` | 4314 |
| /transactions/<int:entry_id>/delete | POST | `delete_transaction()` | 4345 |
| /mode | GET,POST | `set_mode()` | 4600 |
| /trip-home | GET | `trip_home()` | 4610 |
| /trips | GET,POST | `trips()` | 4844 |
| /trips/<int:trip_id>/update | POST | `update_trip()` | 5022 |
| /trips/<int:trip_id>/friends | POST | `add_trip_friends()` | 5078 |
| /trips/<int:trip_id>/friends/<int:friend_id>/delete | POST | `remove_trip_friend()` | 5114 |
| /trips/<int:trip_id>/expenses | POST | `add_trip_expense()` | 5147 |
| /trips/<int:trip_id>/expenses/<int:expense_id>/personal-link | POST | `link_trip_expense_to_personal()` | 5198 |
| /trips/<int:trip_id>/expenses/<int:expense_id>/edit | GET,POST | `edit_trip_expense()` | 5226 |
| /trips/<int:trip_id>/expenses/<int:expense_id>/delete | POST | `delete_trip_expense()` | 5329 |
| /trips/<int:trip_id>/advances | POST | `add_trip_advance()` | 5354 |
| /trips/<int:trip_id>/advances/<int:settlement_id>/delete | POST | `delete_trip_advance()` | 5388 |
| /trips/<int:trip_id>/settlements | POST | `add_trip_settlement()` | 5413 |
| /trips/<int:trip_id>/settlements/<int:settlement_id>/status | POST | `update_trip_settlement_status()` | 5453 |
| /trips/<int:trip_id>/shares/<int:share_id>/accept | POST | `accept_trip_expense_share()` | 5501 |
| /trips/<int:trip_id>/shares/<int:share_id>/reject | POST | `reject_trip_expense_share()` | 5514 |
| /trips/<int:trip_id>/shares/<int:share_id>/reassign | POST | `reassign_rejected_trip_share()` | 5527 |
| /trips/<int:trip_id>/settlements/<int:settlement_id>/receipt | POST | `record_trip_settlement_receipt()` | 5544 |
| /transactions/<int:transaction_id>/linked/delete | POST | `delete_linked_trip_expense_transaction()` | 5561 |
| /transactions/<int:transaction_id>/linked | GET | `linked_transaction()` | 5576 |
| /trips/<int:trip_id>/delete | POST | `delete_trip()` | 5587 |
| /trips/<int:trip_id>/status | POST | `update_trip_status()` | 5606 |
| /trips/<int:trip_id>/report.pdf | GET | `download_trip_report()` | 5633 |
| /trips/<int:trip_id> | GET | `trip_detail()` | 5725 |
| /chats | GET | `chat_hub()` | 6007 |
| /chats/friends/<username> | GET | `direct_friend_chat()` | 6146 |
| /api/chats/friends/<username>/messages | GET,POST | `direct_friend_chat_api()` | 6165 |
| /api/trip-chat/unread-counts | GET | `trip_chat_unread_counts()` | 6343 |
| /trips/<int:trip_id>/chat | GET | `trip_chat()` | 6352 |
| /api/trips/<int:trip_id>/chat | GET,POST | `trip_chat_api()` | 6513 |
| /withdraw-cash | GET,POST | `withdraw_cash()` | 6692 |
| /bank-transfer | GET,POST | `bank_transfer()` | 6776 |
| /budgets | GET,POST | `budgets()` | 7196 |
| /budgets/<int:budget_id>/delete | POST | `delete_budget()` | 7242 |
| /fixed-expenses | GET,POST | `fixed_expenses()` | 7255 |
| /fixed-expenses/<int:fixed_expense_id>/edit | POST | `edit_fixed_expense()` | 7349 |
| /fixed-expenses/<int:fixed_expense_id>/pay | POST | `pay_fixed_expense()` | 7386 |
| /fixed-expenses/<int:fixed_expense_id>/delete | POST | `delete_fixed_expense()` | 7579 |
| /fixed-income/add | POST | `add_fixed_income()` | 7589 |
| /fixed-income/<int:fixed_income_id>/receive | POST | `receive_fixed_income()` | 7632 |
| /fixed-income/<int:fixed_income_id>/delete | POST | `delete_fixed_income()` | 7699 |
| /api/notifications | GET,DELETE | `user_notifications()` | 7708 |
| /api/realtime-token | GET | `realtime_token()` | 7752 |
| /api/fixed-reminders | GET | `fixed_reminders()` | 7770 |
| /sources/<int:source_id>/cc-loan | POST | `update_cc_loan()` | 7834 |
| /sources/<int:source_id>/card-cycle | POST | `update_card_cycle()` | 7949 |
| /sources/<int:source_id>/identifier | POST | `update_source_identifier()` | 7977 |
| /sources | GET,POST | `sources()` | 8002 |
| /transactions | GET | `transactions()` | 8150 |
| /wrapped/<kind>/<period_key> | GET | `wrapped()` | 8272 |
| /dashboard | GET | `dashboard()` | 8316 |
| /sw.js | GET | `service_worker()` | 8628 |
| /manifest.json | GET | `web_manifest()` | 8638 |
| /favicon.ico | GET | `favicon()` | 8645 |
| /health | GET | `health()` | 8653 |
| /version | GET | `version()` | 8658 |
## Main domain areas identified

- Identity and profile: signup/login, passkey endpoints, password changes, profile settings, theme, avatar, username, mode.
- Personal finance: entry, transactions, categories, sources/accounts, transfers, cash withdrawals, credit-card payments, budgets, fixed income/expenses, dashboard, net worth, monthly finance audit.
- Reporting: CSV export, report downloads/history, PDF reports, monthly report cron.
- Social: friends, requests, sharing preferences, wishlists, feedback.
- Trips: trip lifecycle, membership, expenses, splits/shares, advances, settlements, receipt recording, linked personal transactions, trip reports.
- Messaging: direct friend messages, trip chat, unread counts.
- Notifications: inbox, Realtime token, browser push, trip chat push, daily expense notifications, scheduled reminders.
- Operations: internal cron endpoints, health/version, service worker, manifest, favicon.
- Administration: admin panel and admin validation are in separate modules and require dedicated route/template mapping.

## Cross-cutting behavior to preserve

- Origin validation for unsafe HTTP methods; internal daily-expense cron endpoint has a dedicated secret-based bypass.
- Secure session cookie settings and long-lived Flask session configuration.
- Trip-mode allow-list behavior.
- JSON response detection for XMLHttpRequest.
- No-store cache headers on dynamic responses.
- Supabase public anon key is passed into the template context for browser-side auth flows; server-only keys must never be exposed.
- Existing error/redirect/flash semantics must be captured route by route.
- Request timing and Server-Timing behavior should be replaced with equivalent structured tracing/metrics in V3.

## Known migration risks

- Financial operations may span multiple Supabase requests or rely on SQL RPC/functions/triggers; transaction boundaries need to be identified before porting.
- Some helpers intentionally swallow database errors and fall back to defaults. V3 must preserve intended behavior but should not blindly copy silent failure handling.
- Session and Supabase token refresh behavior must be documented precisely.
- Realtime, browser push, scheduled jobs, PDF generation, and PWA behavior are not covered by a simple REST route translation.
- Existing table names and legacy compatibility columns must be retained until V2 is retired.

## Next audit work

1. Build the authoritative database map from schema, migrations, RLS policies, functions, triggers, indexes, and grants.
2. Trace every route to tables, queries, RPC calls, and template/API consumers.
3. Inspect the Jinja templates and JavaScript for actual HTTP calls, payload formats, and navigation dependencies.
4. Review authentication, admin authorization, cron secrets, storage, Realtime, and push integrations.
5. Expand existing Python tests into language-neutral behavior fixtures for Rust parity.
6. Establish V2 performance baseline from safe, reproducible request logs and browser traces.
