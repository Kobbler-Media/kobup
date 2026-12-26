# Kobup

Kobup is a small self-hosted over-the-air update server for Android and Android TV apps: you upload an APK, it versions it into a release channel, and paired devices pick it up and install it. It exists for sideloaded apps that can't or don't want to go through the Play Store.

Licensed under [AGPL-3.0](LICENSE). Contributions welcome — see [CONTRIBUTING.md](CONTRIBUTING.md).

## What's in the box

| Component | What it is |
|---|---|
| `crates/kobup-service` | Rust/Axum API server, SQLite storage, APK artifacts on disk |
| `crates/kobup-cli` | `kobup` CLI for CI pipelines and local publishing |
| `apps/kobup-web` | SvelteKit 5 admin dashboard (static build, nginx in Docker) |
| `apps/kobup-android` | The updater app itself (Kotlin/Compose, phone + TV) |
| `apps/kobup-sdk` | Android library so a host app can query update status over IPC |
| `apps/kobup-sample-host` | Minimal app demonstrating the SDK |

## How it relates to Kobbler

[Kobbler](https://github.com/Kobbler-Media/kobbler) is a self-hosted media and ebook server; its Android app (`kobapp`) is sideloaded onto TVs and set-top boxes, and it uses Kobup for over-the-air updates. That dependency is one-directional and configuration-only: the Kobbler app points at a Kobup server URL. Kobup itself knows nothing about Kobbler and is useful for any sideloaded Android app.

## Prerequisites

- Docker with Compose v2 — that's all you need for the quickstart.
- For local (non-Docker) development: a recent stable Rust toolchain and Node.js 24+.
- For the Android apps: Android Studio, or a JDK plus the Android SDK.

Images are published to `ghcr.io/kobbler-media` for linux/amd64 and linux/arm64. `:latest` follows `main`; each [release](https://github.com/Kobbler-Media/kobup/releases) is also tagged `:0.1.0` and `:0.1`, and `:sha-<commit>` pins any build. Set `KOBUP_TAG` in `.env` to stay on one. There are no sibling-checkout requirements to build them yourself either; `docker compose up -d --build` builds the whole stack from this repo.

The updater app's APK is attached to this repo's [GitHub Releases](https://github.com/Kobbler-Media/kobup/releases) (`android-v*` tags), signed with the certificate whose SHA-256 digest is `fc5f97ce1b202438853089cdfb634fd1db4abf6824f82e5ed6b879bad5f91813` (`apksigner verify --print-certs <apk>`).

## Quickstart

```bash
git clone https://github.com/Kobbler-Media/kobup.git
cd kobup
cp .env.example .env        # edit it — at minimum set ADMIN_BOOTSTRAP_PASSWORD
docker compose pull
docker compose up -d
```

- Web UI: <http://localhost:5175>
- API: <http://localhost:8080>

The admin user is created on first boot from `ADMIN_EMAIL` / `ADMIN_BOOTSTRAP_PASSWORD`. If you left the password blank, a random one is printed to the API logs (`docker compose logs api`). The SQLite database and uploaded APKs live in the `kobup_data` named volume; set `KOBUP_DATA` to a host path if you'd rather bind-mount.

### First run, end to end

1. **Create a project** in the web UI: a display name, a URL slug, and the Android package name.
2. **Upload an APK** on the project page, then publish the release to put it in the catalog.
3. **Set up the CLI** for CI or scripted publishing:
   ```bash
   cargo install --path crates/kobup-cli
   kobup login                                  # prints a PIN; enter it under "Login CLI" in the web UI
   kobup init --project my-app                  # creates or links the project, writes .kobup.json
   kobup push --apk app-release.apk --publish --push-refresh
   ```
4. **Pair a device**: install the Kobup Android app, which displays a 6-digit PIN. Enter that PIN in the web UI. The device then pulls the catalog and installs updates; FCM push (if configured) makes it immediate rather than on the next poll.

   For a TV, use **Settings → Set up a TV** in Kobup on your phone. It finds the TVs on the network, puts Kobup on the one you pick and signs it in, with a choice of ways to get there:

   | Way | Turn on first | Network |
   |-----|---------------|---------|
   | Downloader app | Nothing | Cable or Wi-Fi |
   | USB debugging (network ADB) | Developer options, USB debugging. Fire TV, Google TV Streamer and others that open port 5555 | Cable or Wi-Fi |
   | Wireless debugging | Developer options, Wireless debugging. Android 11+ | Wi-Fi |

   Without a phone, install Downloader from the TV's app store and enter `<your server>/tv`, which is always the current Kobup APK. A device that shows a PIN can also be signed in from the phone app, with **Settings → Sign in a device**.

## Releases from GitHub

Link a project to a GitHub repository (**New project**, or **GitHub** on the project's page) and Kobup publishes the repository's latest release whenever it changes. Every earlier release with an APK is listed too: on the device, **All versions** on an app's page shows each changelog and installs any of them. The server only downloads an older version's APKs when a device first asks for it, and prunes them again with the usual retention.

Android refuses to install an older version over a newer one, so going back uninstalls the app first, which erases its data on that device. Kobup says so before it does, and leaves the app out of automatic updates until it is updated by hand.

Apps that are uploaded instead have the same list and changelogs, for as many releases as the server keeps.

## Inviting people

**Users → Invites** makes a link that one person can sign up with, once. Their account only sees the apps you chose, on every device they pair, and you can change which apps those are later. To hand out a single app without an account, use a share link on the project's page instead.

## Local development

### API

```bash
cp .env.example .env
cargo run -p kobup-service      # http://localhost:8080
```

### Web UI

```bash
cd apps/kobup-web
npm install
VITE_API_BASE_URL=http://localhost:8080 npm run dev
```

### Hot-reload Docker stack

```bash
docker compose -f docker-compose.dev.yml up --build
```

### Android

Open `apps/kobup-android` in Android Studio. Two things are **not** in the repo and you must supply them yourself:

- **`app/google-services.json`** — Firebase config for push notifications. Copy `app/google-services.json.example` and fill it in from your own Firebase project (Firebase console → Project settings → Your apps → Android app → *Download google-services.json*). The build does **not** fail without it: `app/build.gradle.kts` applies the Google Services plugin only when the file exists, so the app compiles and runs with FCM push simply disabled.
- **`.kobup.json`** — deployment target for `./gradlew :app:publishToKobup`. Copy `.kobup.json.example` to `.kobup.json` in `apps/kobup-android/` and set `server` to your Kobup instance. This file is read from a fixed path (`<project root>/.kobup.json`) and only by the `publishToKobup` task, so a plain build or `assembleDebug` does not need it. Publishing also needs `KOBUP_TOKEN` (a CI token created in the web admin) in the environment or in `apps/kobup-android/.env`, and a release keystore (see below). An optional `"github": {"repo": "owner/name", "user": "<gh account>", "tagPrefix": "v"}` entry also attaches the signed APKs to a GitHub release of that repo via the `gh` CLI (kobapp uses the same helper and option). The changelog is the commits since the last published version, or `RELEASE_NOTES` from the environment.

Both files are gitignored.

**Release signing.** `app/build.gradle.kts` signs release builds with the key aliased `kobup` in `apps/kobup-android/keystore/release.jks`, or the keystore at `KOBUP_KEYSTORE_PATH` (read from the environment only). The store and key passwords come from `KOBUP_KEYSTORE_PASSWORD` / `KOBUP_KEY_PASSWORD`, in the environment or `apps/kobup-android/.env` (see `.env.template` there); unset, they fall back to `CHANGEME`. Without a keystore the release build comes out unsigned and `publishToKobup` refuses to run. `scripts/setup-android.sh` generates the Gradle wrappers if they are missing.

## Build and test

```bash
make          # fmt + lint + check + build + test
make quick    # same, skipping tests
make web      # frontend only
make install  # npm ci for apps/kobup-web
```

See [CONTRIBUTING.md](CONTRIBUTING.md).

## Configuration

| Variable | Default | Required | Description |
|---|---|---|---|
| `DATABASE_URL` | `sqlite:data/kobup.db?mode=rwc` | No | SQLite connection string |
| `BIND_ADDR` | `0.0.0.0:8080` | No | Listen address |
| `STORAGE_ROOT` | `data` | No | Directory for APK artifacts |
| `KOBUP_BASE_URL` | `http://localhost:8080` | In production | Public base URL, embedded in download links and pairing payloads |
| `KOBUP_WEB_ORIGINS` | *(empty = allow all)* | In production | Comma-separated CORS origins |
| `ADMIN_EMAIL` | `admin@localhost` | No | Bootstrap admin email |
| `ADMIN_BOOTSTRAP_PASSWORD` | *(generated)* | Recommended | Bootstrap admin password; first boot only |
| `KOBUP_DATA` | `kobup_data` | No | Named volume or host path for `/data` (Docker only) |
| `KOBUP_API_PORT` / `KOBUP_WEB_PORT` | `8080` / `5175` | No | Host ports (Docker only) |
| `FCM_SERVICE_ACCOUNT_JSON` | *(none)* | For push | In-container path to a Firebase service account JSON |
| `KOBUP_GITHUB_TOKEN` | *(none)* | For private repositories | PAT for reading linked GitHub repositories; also raises the API limit from 60 requests an hour |
| `KOBUP_GITHUB_API_URL` | `https://api.github.com` | No | GitHub API base, for GitHub Enterprise |
| `GITHUB_POLL_INTERVAL_SECS` | `3600` | No | GitHub poll interval |
| `MAX_RELEASES_PER_CHANNEL` | `10` | No | Retention per project/channel; older releases pruned hourly |
| `KOBUP_TRUSTED_PROXY_HOPS` | `1` | No | Reverse proxies in front of the API whose `X-Forwarded-For` is trusted for login rate limiting; `1` is the bundled nginx, `2` with an outer proxy too |
| `KOBUP_PIN_SERVICE_URL` | `https://pin.biboop.com` | No | PIN pairing relay |
| `RUST_LOG` | `info` | No | Tracing filter |

`.env.example` is the authoritative list and documents each one inline.

PIN pairing (device and `kobup login`) goes through an external relay, the public `https://pin.biboop.com` by default. To use your own, set `KOBUP_PIN_SERVICE_URL` on the server, the same variable when running `kobup login`, and build `kobup-android` with `-PpinServiceUrl=<url>`.

## CLI reference

```
kobup login                      Print a PIN; enter it under "Login CLI" in the web UI to authenticate
kobup init --project <slug>      Create the project, or link an existing one (.kobup.json)
kobup push --apk <file.apk>      Upload and create a release; --publish makes it live, --push-refresh notifies devices
kobup push --apk a.apk --apk b.apk   Several APKs (e.g. ABI splits) as one release
kobup push --apk <file.apk> --channel beta
kobup push-refresh               Trigger an FCM push without uploading
kobup status                     Server connectivity and auth status
kobup doctor                     Validate local config and credentials
```

## Architecture

```
                +-------------+
                |  kobup-web  |  SvelteKit admin UI
                |  (nginx)    |  static build
                +------+------+
                       |
                       v
+----------+   +------+------+   +-----------+
| kobup-cli| > |kobup-service| > |  SQLite   |
| (CI/dev) |   |   (Axum)    |   +-----------+
+----------+   +------+------+   +-----------+
                       ^          | artifacts |
                       |          |  (disk)   |
                +------+------+   +-----------+
                |kobup-android|
                |  (Kotlin)   |
                +-------------+
```

### Auth model

| Scope | How you get it | Expiry | Can do |
|---|---|---|---|
| `admin` | Password or passkey login in the web UI | 30 days | Everything |
| `device` | PIN pairing from the Android app | 365 days | Read catalog, download, register, sign in further devices as the same user |
| `ci` | PIN flow or an admin-created API token | 90 days | Create projects (unless scoped to one), upload, publish, push-refresh |

Tokens are SHA-256 hashed before storage. The admin session cookie is `kobup_session` (HttpOnly, SameSite=Lax). Login is rate-limited to 5 attempts per minute per IP.

**Passkeys** are added per account under Profile. They need HTTPS (or localhost) and a domain name in `KOBUP_BASE_URL`, or in the first `KOBUP_WEB_ORIGINS` entry when that is set; they are tied to that domain, so changing it means adding them again.

**Approving devices** — a device or CLI that has been signed in to a server before shows a link (a QR code on TVs) to approve its PIN there, instead of asking you to type it.

**Share links** — an admin can create links, on a project page or with the share button in the Android app, that give someone one app without an account. A link is either for a single version or for every update on a channel. Both open a download page; a link to every update can also be opened in Kobup ("Open in Kobup" on that page, or paste it during setup), which then lists just the apps shared with that person and keeps them up to date. A link can expire and can be removed at any time, which also ends the updates of everyone using it. The token is stored hashed, so the link is shown once. A link decides what a guest's Kobup shows, but public projects stay visible to anyone who queries the API.

**Private projects** — a project is public unless you turn on Private in its settings. A private one is only listed for paired devices, CI and people with a share link to it. APK downloads take no credential, private or not, so someone who already has an APK's address can still fetch it.

**Devices** — the Devices page shows who paired each device and which ones are guests. Removing one signs it out. A guest can join again for as long as their share link works, so remove the link too if you want them gone.

**Project icons** come from the APK's launcher icon, adaptive icons included. An icon uploaded in the web UI takes precedence until it is reset.

## API overview

**Public (no auth)** — `GET /health`, `GET /api/v1/catalog`, `GET /api/v1/projects/{slug}/latest`, `GET /api/v1/projects/{slug}/latest/download`, `GET /api/v1/projects/{id}/icon`, `GET /api/v1/packages/{package}/latest`, `GET /api/v1/artifacts/{id}/download`, `GET /api/v1/artifacts/{id}/dm/{minApi}`, `GET /api/v1/share/{token}`, `POST /api/v1/share/{token}/join`, `POST /api/v1/admin/login/passkey/{start,finish}`, `POST /api/v1/devices/register`

**Admin (bearer token or session cookie)** — `POST /api/v1/admin/login`, `GET/POST /api/v1/admin/projects`, `POST /api/v1/admin/projects/{id}/upload`, `POST/DELETE /api/v1/admin/projects/{id}/icon`, `GET/POST /api/v1/admin/projects/{id}/share-links`, `DELETE /api/v1/admin/share-links/{id}`, `GET /api/v1/admin/devices`, `DELETE /api/v1/admin/devices/{id}`, `GET /api/v1/admin/passkeys`, `POST /api/v1/admin/releases/{id}/publish`, `POST /api/v1/admin/push-refresh`

**CI (API token)** — `POST /api/v1/ci/projects/{slug}/release`, `POST /api/v1/ci/projects/{slug}/push-refresh`

**ABI splits** — an upload may carry several `apk` fields; they must share package name, version code and signing key, and become one release. `latest` takes the device's `abis` (most preferred first, as `Build.SUPPORTED_ABIS` lists them) and serves the smallest APK whose native code covers the most preferred ABI it can; an APK with no native code fits every device. Without `abis` only a universal APK (no native code, or every ABI the release ships) is served, so upload one alongside the splits for browser downloads and older clients. `publishToKobup` uploads every APK the release build produces.

**Baseline profiles** — an upload may carry the APK's dex metadata as `dm_<minApi>` fields, one per API band (AGP writes them under `baselineProfiles/` with an `output-metadata.json` beside the APK; `kobup push` and `publishToKobup` send them automatically). `latest` returns the band matching the `sdkInt` query as `dexMetadata`, and the Android app stages it with the APK so ART compiles the app at install time instead of leaving it on the JIT.

## Production notes

- Run behind a reverse proxy that terminates TLS.
- Set `KOBUP_BASE_URL` to the public URL — devices use it to fetch APKs.
- Set `KOBUP_WEB_ORIGINS` to your web UI origin; leaving it empty allows all origins.
- Always set `ADMIN_BOOTSTRAP_PASSWORD` explicitly.
- For push: create a Firebase project, enable Cloud Messaging, download a service account key, mount it into the container and point `FCM_SERVICE_ACCOUNT_JSON` at the in-container path.

## Known limitations

- The device endpoints (`/api/v1/devices/register`, `push-token`, `heartbeat`, `install-event`)
  take no credential at all — any client that can reach the API can register a device, attach
  a push token to an existing device ID, or post a heartbeat/install event for one. This matches
  the Android app's own pairing-free bootstrap, but it means these calls are not currently
  authenticated the way admin/CI routes are. Fixing it needs a device-credential protocol shared
  between this service and the Android client; tracked as a follow-up rather than fixed here.

## Troubleshooting

| Problem | Fix |
|---|---|
| Can't connect to the database | Check `/data` is writable; in Docker verify the `kobup_data` volume exists |
| Login returns 401 | `ADMIN_BOOTSTRAP_PASSWORD` only applies on first boot — delete the database to re-bootstrap |
| Upload fails | `STORAGE_ROOT` must exist and be writable (`/data` in Docker) |
| FCM not working | Verify `FCM_SERVICE_ACCOUNT_JSON` points at a valid service account JSON inside the container; check API logs |
| Web UI can't reach the API | Locally, set `VITE_API_BASE_URL=http://localhost:8080`; in Docker, the API must pass its health check first |
| CORS errors | Set `KOBUP_WEB_ORIGINS` to the exact origin including protocol and port |
