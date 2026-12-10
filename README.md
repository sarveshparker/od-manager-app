# OD Manager

Web app for a college to manage On-Duty (OD) permission requests. Rust (Axum + Tokio), PostgreSQL / Supabase (SQLx),
server-rendered Tera templates with Bootstrap 5.

Workflow: Student submits → Class Advisor approves → HOD approves → **Approved**.
Any pending step can be rejected (comment required). A student can cancel only while the request is
still *Pending Advisor*.

## Setup

Requires a stable Rust toolchain (<https://rustup.rs>) and a PostgreSQL database (local Postgres or Supabase).

```bash
cp .env.example .env        # adjust if needed; .env is git-ignored
cargo run                   # http://127.0.0.1:3000 (applies migrations to DATABASE_URL)
```

There are **no built-in accounts**. On a fresh database every page redirects to **/setup**, where you create
the first admin with your own email and password. Do this immediately after the first start: whoever opens
`/setup` first becomes the admin. The page disappears once any account exists.

### Accounts

* **Admin**: created on `/setup`. Then add departments (Admin → Departments).
* **HODs, professors (class advisors) and class representatives** register themselves at **/register** with
  their own email and a password. Their account stays *pending* until an admin approves it under
  Admin → Users → "Waiting for approval" (approving an HOD also fills an empty HOD seat of the department).
  Admins are emailed when someone registers (logged if SMTP is not configured).
* **Students**: created by the admin (Students → New student, or CSV import).
* An admin can make any student a class representative (Students → Make CR).

### Class representative

A CR is a student account that also has a **Class queue**: requests of classmates (same department, year and
section) that are waiting for the advisor. The CR can *recommend* or *not recommend* with a comment. This is
advice shown to the advisor; it does not change the request status, and the advisor and HOD still decide.
CRs cannot recommend their own requests.

### Environment variables (`.env`)

| Variable | Default | Meaning |
|---|---|---|
| `DATABASE_URL` | `postgres://postgres@127.0.0.1:5432/od_manager` | PostgreSQL URL. Falls back to `POSTGRES_URL_NON_POOLING`, then `POSTGRES_URL` (set by Supabase's Vercel integration) |
| `BIND_ADDR` | `127.0.0.1:3000` | Listen address |
| `SETUP_TOKEN` | empty | Secret code required on `/setup` (required in production) |
| `PRODUCTION` | `false` | `true` adds the `Secure` flag to the session cookie (use behind HTTPS) |
| `SMTP_HOST`, `SMTP_PORT`, `SMTP_USERNAME`, `SMTP_PASSWORD`, `SMTP_FROM` | empty | Optional. With no `SMTP_HOST`, emails are written to the log instead of sent |
| `RUST_LOG` | `info,od_manager=debug` | Log filter |

### Migrations

Versioned SQL files live in `./migrations` and are applied automatically on server start (`sqlx::migrate!`).
`cargo run --bin seed` applies them without starting the server.

### Tests and quality checks

Integration tests need a PostgreSQL server: `TEST_DATABASE_URL` (default
`postgres://postgres@127.0.0.1:55432/postgres`). Each test creates its own schema there.

```bash
cargo test                              # unit tests + integration tests (each test gets its own Postgres schema)
cargo fmt
cargo clippy --all-targets -- -D warnings
```

### Demo data (optional, for throwaway local testing only)

`cargo run --bin seed -- --demo` creates demo accounts (admin `admin@college.test` / `Admin@123`, HODs and
advisors `hod.cse@`, `hod.ece@`, `advisor.cse@`, `advisor.ece@college.test` / `Staff@123`, students
`student1@`…`student10@college.test` / `Student@123`). The integration tests use the same data. Never use it on a
real installation.

## CSV student import

Admin → Students → Import CSV. Columns: `name,email,roll_no,department,year` (required) and
`section,advisor_email` (optional). A preview shows every row with its errors; only valid rows are imported
on confirmation. A random initial password is generated per student and shown once on the result page.

## Layout

```
src/domain        business rules, no web/DB deps (dates, overlap, 10-day limit, documents, transitions, access)
src/models.rs     row types, enums stored as TEXT
src/repositories  parameterized SQLx queries (+ transactional decide/create)
src/handlers      thin axum handlers per role (register, cr, student, approver, admin)
src/auth.rs       argon2, session user extractor, CSRF middleware, flash messages
src/templates.rs  Tera setup (templates/ are embedded in the binary; .html is auto-escaped)
src/seed.rs       optional demo data (seed --demo) and test fixtures
migrations/       numbered SQLx migrations
tests/            integration tests
```

## Security notes

* Passwords: argon2id. Sessions: `tower-sessions` in PostgreSQL; cookie is HttpOnly, SameSite=Lax, Secure when `PRODUCTION=true`; session id is cycled on login.
* CSRF: a session-bound token checked by middleware on every non-GET request (hidden `csrf_token` field, or `X-CSRF-Token` header). Multipart forms carry the token in the form's action query string because their bodies are not buffered.
* Login is rate limited per IP (burst of 5, one more attempt every 12 s) with `tower_governor`. Behind a reverse proxy the peer IP is the proxy's; adapt the key extractor in `src/app.rs` if you need `X-Forwarded-For`.
* Records a user may not see return 404. Wrong role returns 403.
* Uploads: PDF/JPG/PNG only, ≤ 5 MB, content signature checked, stored under random names in the `documents` table and served only through `/requests/{id}/document` after an access check.
* SQL: only parameterized SQLx queries (SQLx 0.9 also rejects runtime-built SQL strings).

## Deploying (Vercel + Supabase)

The app runs on Vercel (Rust runtime; `src/main.rs` switches to Vercel's handler when `VERCEL` is set)
with its data in a Supabase PostgreSQL database, so accounts, requests and proof files survive restarts.

1. Vercel project → **Storage / Integrations → Supabase** → create or connect a project. This adds
   `POSTGRES_URL_NON_POOLING` and `POSTGRES_URL` to the project's environment variables.
   (Or set `DATABASE_URL` yourself to Supabase's **Session pooler** connection string with `?sslmode=require`.
   Avoid the transaction pooler on port 6543: SQLx uses prepared statements.)
2. Set `SETUP_TOKEN` to a secret code.
3. Redeploy, open the site, go to `/setup` and create the admin with the setup code.

## Security notes

- Responses carry hardening headers (CSP, `X-Frame-Options: DENY`, `nosniff`, referrer policy).
- First-run admin setup: set `SETUP_TOKEN` to require a secret setup code. In production
  (`PRODUCTION=true`, automatic on Vercel) setup stays disabled until `SETUP_TOKEN` is set, so nobody
  can claim an empty instance.
