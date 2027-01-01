# Kobup — engineering conventions

Over-the-air update server for sideloaded Android / Android TV apps.

Machine-specific notes — your paths, your deployment, your local tooling — belong in the gitignored `CLAUDE.local.md` / `AGENTS.local.md`, not here.

## Build

- `make` — full build: fmt + lint + check + build + test. Required before calling anything done.
- `make quick` — fast: fmt + lint + check + build (skip tests)
- `make web` — frontend only
- `make sqlx-prepare` — regenerate the `.sqlx/` offline cache after changing queries
- Warnings are errors: clippy runs with `-D warnings`
- All Rust build targets use `SQLX_OFFLINE=true`, so no database is needed to compile

## Architecture

- **kobup-service** — Rust/Axum backend with SQLite
- **kobup-web** — SvelteKit 5 admin UI (static adapter)
- **kobup-cli** — Rust CLI for CI/dev
- **kobup-android** — Android updater app (Kotlin/Compose)
- **kobup-sdk** — Android SDK library (ContentProvider IPC)

## Backend patterns

- Repository pattern: all DB operations in `crates/kobup-service/src/repositories/`
- Use `sqlx::query!` / `query_as!` / `query_scalar!` macros (compile-time checked)
- After changing any SQL, run `make sqlx-prepare` to regenerate the `.sqlx/` cache
- Dynamic SQL (catalog search, project update) uses runtime `sqlx::query()` — these are the exceptions
- Auth extractors in `routes/mod.rs`: `SessionUser` (any web user), `AuthUser` (admin role), `CiAuth` (CI), `ShareAuth` (admin session or an admin's device), `DeviceOwner` (any session or paired device, to sign another device in as the same user), `Access` (public routes: what the caller may see; a bearer token that no longer works is a 401, never anonymous)
- Tokens SHA-256 hashed before storage, never stored plaintext
- Session cookie: `kobup_session` (HttpOnly, SameSite=Lax)
- Passkeys (`src/passkeys.rs`, webauthn-rs) sign in to a normal `session`. The relying party is the first of `KOBUP_WEB_ORIGINS`, else `KOBUP_BASE_URL`; without a domain name there they are off
- Project icons are rendered from the APK's launcher icon (`src/apk_icon/`) on upload and publish, unless an admin uploaded one (`projects.icon_custom`)
- Share links (`/share/{token}` in the web UI) give one project without a login: a single release (`release_id` set, kept by retention while the link lives) or a channel's latest. The latter can also be opened in Kobup (`kobup://share/{token}?server=`), which joins as a guest
- `src/versions.rs` is the one list of installable versions: releases stored here plus those only in the GitHub index, whose APKs are fetched when a device first asks and pruned again by retention. A release uploaded another way is matched to its tag by version
- Invites (`/invite/{token}`) work once and create a `limited` viewer, who sees only the projects in `user_projects`: `Access::Projects` on the public routes, `SessionUser::project` on the admin ones
- Private projects (`projects.visibility`) are only in the catalog and `latest` for paired devices, CI and guests they were shared with. The `kobup` project has to stay public
- Removing a device revokes the sign-in recorded on it at register or heartbeat
- PIN login is delegated to an external PIN broker (default `https://pin.biboop.com`, override with `KOBUP_PIN_SERVICE_URL` / `-PpinServiceUrl`), namespace `kobup`
- Config from env vars via `Config::from_env()`
- SQLite with WAL mode, foreign keys enabled
- Login rate-limited (5 attempts/minute per IP)
- Tests in `crates/kobup-service/tests/integration.rs`. Bug fixes are test-first — reproduce, then fix.
- Comments explain non-obvious *why*. No docstrings restating what the code does.

## Auth scopes

- `session` — web password or passkey login, 30-day expiry; what it can do depends on the user's role:
  `admin` (everything) or `viewer` (browse projects/releases, only their own if limited, and PIN-authorise their own devices)
- `device` — PIN flow, 365-day expiry renewed at each heartbeat, read-only (catalog/download/register), plus signing in further devices as the same user, and managing share links when an admin approved it
- guest — a device that joined by share link (`guests` table, no user). Its catalog is the projects of its live links, on the links' channels, plus Kobup itself
- `ci` — PIN flow or admin-created API token, 90-day expiry, write (create projects unless project-scoped, upload/publish/push-refresh)

## Database

- SQLite, structured for easy Postgres migration later
- Migrations in `crates/kobup-service/migrations/`
- UUIDs as TEXT (generated as `Uuid::now_v7().to_string()`)
- Booleans as INTEGER (0/1) — use `"col: bool"` type override in `query_as!`
- Timestamps as TEXT with `datetime('now')`

## Background tasks

- **Artifact retention** (`src/retention.rs`) — prunes releases beyond `MAX_RELEASES_PER_CHANNEL` per project/channel, runs hourly
- **GitHub polling** (`src/github/`) — for linked projects, indexes every release of the repository (`github_releases`) and stores the latest one's APKs, interval via `GITHUB_POLL_INTERVAL_SECS`

## Web frontend

- Svelte 5 with SvelteKit, static adapter
- API client at `apps/kobup-web/src/lib/api/client.ts`
- All fetch calls use `credentials: 'include'`
- `VITE_API_BASE_URL` env var for API base

## Android

- `app/google-services.json` and `.kobup.json` are per-developer and gitignored; copy the `.example` files next to them
- The Google Services plugin is applied only if `google-services.json` exists, so builds work without FCM
- Release signing reads `KOBUP_KEYSTORE_PASSWORD` / `KOBUP_KEY_PASSWORD` from `.env` (and `KOBUP_KEYSTORE_PATH` from the environment)
- Android refuses downgrades, so going back to an older version uninstalls first (after downloading). `VersionHistory` then holds the app: no automatic update until the user updates it
- The catalog is one row per app (`AppRow`). `AppInstallers` holds one process-wide `AppInstaller` per package, so every screen shows the same progress and downloads run side by side; only one app at a time is handed to Android (`androidsTurn`), and Kobup's own update goes last
- On TV, focusable buttons sit beside a clickable area, never inside it: a remote can't reach them there. A button that disappears when pressed has to pass its focus on first
- App icons are clipped to the device's own launcher mask (`AppIcon`); the web UI uses circles
- Set up a TV (`service/tv/`) has two transports. `TvRemote`/`TvPairing` speak the Android TV Remote protocol v2, only to pair and open links: Downloader's store page, then a `downloader://` link to `/api/v1/projects/kobup/latest/download` (which nginx also serves as `/tv`). `TvAdb` (Kadb) installs over port 5555 or wireless debugging. A TV forgets a paired remote when another with the same certificate subject pairs
- The phone signs the TV in by approving a PIN itself and opening `kobup://pair/{pin}?server=` there, which Kobup only follows after asking, and only when not set up yet
- SDK uses ContentProvider IPC (`com.kobup.app.provider`) for `getUpdateStatus()`
- Intent-based IPC for `openKobup()` (`com.kobup.action.OPEN_APP`)
- All SDK methods are safe when Kobup is not installed
