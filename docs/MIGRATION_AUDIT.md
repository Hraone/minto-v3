# Minto V2 — Initial Migration Audit

> Status: initial static-source inventory. This is not yet a complete behavior or security audit. No production systems were accessed and no database changes were made.

## Source examined

- Repository: [Hraone/minto](https://github.com/Hraone/minto)
- Primary backend: `app.py` (8,369 lines; 359,138 characters)
- Database files: `schema.sql` and `minto_v2_migration.sql`
- Additional modules: `dashboard_finance.py`, `trip_accounting.py`, `admin_panel.py`, `report_pdf.py`, `login_performance.py`, `feedback_validation.py`, `admin_validation.py`, `user_nicknames.py`
- Frontend: Jinja templates under `templates/`, browser assets under `static/`
- Tests: Python unittest suite under `tests/`

## Initial findings

1. Flask application has **104 route decorators** in `app.py`, spanning authentication, profile, personal finance, trips, chat, notifications, reports, admin, and PWA support.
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
| /signup | GET,POST | `signup()` | 1319 |
| /login | GET,POST | `login()` | 1357 |
| /auth/passkey-login | POST | `passkey_login()` | 1475 |
| /auth/passkey-flag | POST | `passkey_flag()` | 1522 |
| /auth/passkey-token | POST | `passkey_token()` | 1540 |
| /friends/sharing | POST | `save_friend_sharing_preferences()` | 1626 |
| /friends/<username>/wishlist/data | GET | `friend_wishlist_data()` | 1648 |
| /friends/<username>/wishlist | GET | `view_friend_wishlist()` | 1665 |
| /friends | GET | `friends()` | 1686 |
| /feedback | GET,POST | `feedback()` | 1725 |
| /wishlist | GET,POST | `wishlist()` | 1806 |
| /wishlist/<int:item_id>/update | POST | `update_wishlist_item()` | 1847 |
| /profile/change-password | POST | `profile_change_password()` | 1905 |
| /profile/reset-password | POST | `profile_reset_password()` | 1949 |
| /profile | GET | `profile()` | 1956 |
| /profile/trip-chat-notifications | POST | `update_trip_chat_notifications()` | 2078 |
| /profile/browser-push | POST | `update_browser_push_notifications()` | 2115 |
| /profile/daily-expense-notifications | POST | `update_daily_expense_notifications()` | 2211 |
| /profile/daily-expense-notifications/test | POST | `send_daily_expense_notification_test()` | 2285 |
| /internal/daily-expense-notifications | POST | `daily_expense_notifications_cron()` | 2667 |
| /profile/finance-audit | GET,POST | `monthly_finance_audit()` | 2684 |
| /profile/contact-sharing | POST | `update_profile_contact_sharing()` | 2817 |
| /profile/username | POST | `update_profile_username()` | 2847 |
| /profile/default-expense-account | POST | `update_default_expense_account()` | 2869 |
| /friends/requests | POST | `send_friend_request()` | 2896 |
| /friends/requests/<int:request_id> | POST | `respond_friend_request()` | 2922 |
| /friends/remove | POST | `remove_minto_friend()` | 2940 |
| /profile/genz-mode | POST | `update_profile_genz_mode()` | 2954 |
| /profile/emoji | POST | `update_profile_emoji()` | 2968 |
| /profile/money-plan | POST | `update_money_plan()` | 2992 |
| /profile/theme | POST | `update_profile_theme()` | 3026 |
| /profile/color-theme | POST | `update_profile_color_theme()` | 3049 |
| /profile/name | POST | `update_profile_name()` | 3069 |
| /planner | GET | `planner()` | 3131 |
| /reports | GET | `reports()` | 3290 |
| /reports/history | GET | `reports_history()` | 3313 |
| /transactions/download.csv | GET | `download_transactions_csv()` | 3369 |
| /reports/download | GET | `download_report()` | 3428 |
| /internal/monthly-reports | POST | `monthly_reports_cron()` | 3644 |
| /info | GET | `info()` | 3662 |
| /privacy | GET | `privacy_policy()` | 3667 |
| /terms | GET | `terms_conditions()` | 3672 |
| /logout | GET | `logout()` | 3677 |
| /net-worth | GET,POST | `net_worth()` | 3683 |
| /net-worth/lock | POST | `lock_net_worth()` | 3863 |
| / | GET,POST | `entry()` | 3900 |
| /pay-cc-bill | GET,POST | `pay_cc_bill()` | 4037 |
| /categories/add | POST | `add_category()` | 4187 |
| /transactions/<int:entry_id>/delete | POST | `delete_transaction()` | 4218 |
| /mode | GET,POST | `set_mode()` | 4473 |
| /trip-home | GET | `trip_home()` | 4483 |
| /trips | GET,POST | `trips()` | 4717 |
| /trips/<int:trip_id>/update | POST | `update_trip()` | 4895 |
| /trips/<int:trip_id>/friends | POST | `add_trip_friends()` | 4951 |
| /trips/<int:trip_id>/friends/<int:friend_id>/delete | POST | `remove_trip_friend()` | 4987 |
| /trips/<int:trip_id>/expenses | POST | `add_trip_expense()` | 5020 |
| /trips/<int:trip_id>/expenses/<int:expense_id>/personal-link | POST | `link_trip_expense_to_personal()` | 5071 |
| /trips/<int:trip_id>/expenses/<int:expense_id>/edit | GET,POST | `edit_trip_expense()` | 5099 |
| /trips/<int:trip_id>/expenses/<int:expense_id>/delete | POST | `delete_trip_expense()` | 5202 |
| /trips/<int:trip_id>/advances | POST | `add_trip_advance()` | 5227 |
| /trips/<int:trip_id>/advances/<int:settlement_id>/delete | POST | `delete_trip_advance()` | 5261 |
| /trips/<int:trip_id>/settlements | POST | `add_trip_settlement()` | 5286 |
| /trips/<int:trip_id>/settlements/<int:settlement_id>/status | POST | `update_trip_settlement_status()` | 5326 |
| /trips/<int:trip_id>/shares/<int:share_id>/accept | POST | `accept_trip_expense_share()` | 5374 |
| /trips/<int:trip_id>/shares/<int:share_id>/reject | POST | `reject_trip_expense_share()` | 5387 |
| /trips/<int:trip_id>/shares/<int:share_id>/reassign | POST | `reassign_rejected_trip_share()` | 5400 |
| /trips/<int:trip_id>/settlements/<int:settlement_id>/receipt | POST | `record_trip_settlement_receipt()` | 5417 |
| /transactions/<int:transaction_id>/linked/delete | POST | `delete_linked_trip_expense_transaction()` | 5434 |
| /transactions/<int:transaction_id>/linked | GET | `linked_transaction()` | 5449 |
| /trips/<int:trip_id>/delete | POST | `delete_trip()` | 5460 |
| /trips/<int:trip_id>/status | POST | `update_trip_status()` | 5479 |
| /trips/<int:trip_id>/report.pdf | GET | `download_trip_report()` | 5506 |
| /trips/<int:trip_id> | GET | `trip_detail()` | 5598 |
| /chats | GET | `chat_hub()` | 5824 |
| /chats/friends/<username> | GET | `direct_friend_chat()` | 5956 |
| /api/chats/friends/<username>/messages | GET,POST | `direct_friend_chat_api()` | 5975 |
| /api/trip-chat/unread-counts | GET | `trip_chat_unread_counts()` | 6076 |
| /trips/<int:trip_id>/chat | GET | `trip_chat()` | 6097 |
| /api/trips/<int:trip_id>/chat | GET,POST | `trip_chat_api()` | 6255 |
| /withdraw-cash | GET,POST | `withdraw_cash()` | 6434 |
| /bank-transfer | GET,POST | `bank_transfer()` | 6518 |
| /budgets | GET,POST | `budgets()` | 6938 |
| /budgets/<int:budget_id>/delete | POST | `delete_budget()` | 6984 |
| /fixed-expenses | GET,POST | `fixed_expenses()` | 6997 |
| /fixed-expenses/<int:fixed_expense_id>/edit | POST | `edit_fixed_expense()` | 7091 |
| /fixed-expenses/<int:fixed_expense_id>/pay | POST | `pay_fixed_expense()` | 7128 |
| /fixed-expenses/<int:fixed_expense_id>/delete | POST | `delete_fixed_expense()` | 7321 |
| /fixed-income/add | POST | `add_fixed_income()` | 7331 |
| /fixed-income/<int:fixed_income_id>/receive | POST | `receive_fixed_income()` | 7374 |
| /fixed-income/<int:fixed_income_id>/delete | POST | `delete_fixed_income()` | 7441 |
| /api/notifications | GET,DELETE | `user_notifications()` | 7450 |
| /api/realtime-token | GET | `realtime_token()` | 7494 |
| /api/fixed-reminders | GET | `fixed_reminders()` | 7512 |
| /sources/<int:source_id>/cc-loan | POST | `update_cc_loan()` | 7576 |
| /sources/<int:source_id>/card-cycle | POST | `update_card_cycle()` | 7691 |
| /sources | GET,POST | `sources()` | 7719 |
| /transactions | GET | `transactions()` | 7852 |
| /wrapped/<kind>/<period_key> | GET | `wrapped()` | 7974 |
| /dashboard | GET | `dashboard()` | 8018 |
| /sw.js | GET | `service_worker()` | 8324 |
| /manifest.json | GET | `web_manifest()` | 8334 |
| /favicon.ico | GET | `favicon()` | 8341 |
| /health | GET | `health()` | 8349 |
| /version | GET | `version()` | 8354 |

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
