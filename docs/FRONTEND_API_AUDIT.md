# Minto V2 — Frontend/API Contract Audit (Initial)

> Static inspection of selected Jinja templates. This is an initial endpoint-discovery pass, not a complete request/response schema. Full payload and response inspection remains pending.

## Templates inspected

- `templates/base.html`
- `templates/dashboard.html`
- `templates/entry.html`
- `templates/trips.html`
- `templates/trip_detail.html`
- `templates/chat_hub.html`
- `templates/direct_friend_chat.html`

## Browser-side API calls observed

| Endpoint / route | Observed use | Template |
|---|---|---|
| `/api/trip-chat/unread-counts` | Fetch unread trip-chat counts | base.html |
| `/api/fixed-reminders` | Fetch fixed payment reminders | base.html |
| `/api/notifications` | Load notification inbox and delete/dismiss notifications | base.html |
| `/api/realtime-token` | Obtain token for Realtime subscription | base.html |
| `/categories/add` | Add category asynchronously | entry.html |
| `/api/chats/friends/<username>/messages` | GET messages and POST a new direct message | direct_friend_chat.html |
| `/api/trips/<trip_id>/chat` | Trip chat API endpoint referenced from trip_detail.html | trip_detail.html |

## Navigation and page dependencies observed

- Global navigation in `base.html` links dashboard, entry, sources, fixed expenses, budgets, credit-card bill payment, cash withdrawal, bank transfer, reports, chats, trips, friends, profile, wishlist, feedback, net worth, and monthly finance audit.
- Dashboard template links to net worth, fixed expenses, budgets, transaction deletion, and report downloads.
- Entry template submits category creation and transaction forms using JavaScript-enhanced form submission.
- Trip detail template exposes trip membership, trip edits, expenses, advances, settlements, settlement status/receipt, expense shares, linked personal transactions, report download, and chat.
- Direct friend chat uses JSON request/response flows for message history and sending.

## Contract details still to extract

For each API endpoint and asynchronous form:
1. HTTP method, headers, cookies, and CSRF/origin requirements.
2. Query parameters and JSON/form-data request fields.
3. Success and error response JSON shapes and status codes.
4. Pagination, sorting, unread/read semantics, and cache behavior.
5. Ownership checks, friendship/trip membership requirements, and RLS assumptions.
6. Client retry, polling, realtime subscription, and optimistic-update behavior.

## Important implementation rule

Do not design a new mobile API by guessing from route names. First record the exact V2 payloads and semantics, then define a versioned V3 contract that supports both the existing web UI and future Android/iOS clients.
