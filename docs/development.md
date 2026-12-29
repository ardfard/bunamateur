# Development

This guide is for people working on BunAmateur. Install and usage instructions are in the [README](../README.md).

## Prerequisites

- Rust stable, edition 2024, 1.92 or later
- Bun 1.2 or later
- PostgreSQL 16 or later

## Configure the environment

Copy [`.env.example`](../.env.example) to `.env`. Set a database URL and a 32-byte encryption key:

```bash
cp -f .env.example .env
openssl rand -hex 32
```

The server reads process environment variables. Export the file before starting the app:

```bash
set -a
source .env
set +a
```

These are the main variables. [`.env.example`](../.env.example) lists the rest.

| Variable | Description |
| --- | --- |
| `DATABASE_URL` | PostgreSQL connection URL. Migrations and seed data run on startup. |
| `TEST_DATABASE_URL` | PostgreSQL URL used by Rust integration tests. |
| `ENCRYPTION_KEY` | 64 hex characters or a 32-byte base64 key for AES-256-GCM WaniKani token encryption. Required when `APP_ENV=production`. |
| `HOST` / `PORT` | Bind address and port. Defaults are `127.0.0.1` and `8080`. Docker sets `HOST` to `0.0.0.0`. |
| `APP_ENV` / `COOKIE_SECURE` | Set `APP_ENV=production` and `COOKIE_SECURE=true` behind HTTPS. |
| `ALLOWED_ORIGINS` | Comma-separated CORS origins. |
| `GOOGLE_CLIENT_ID` / `GOOGLE_CLIENT_SECRET` | Enables Google OAuth. The redirect URI is `<APP_PUBLIC_URL>/api/auth/google/callback`. |
| `EMAIL_PROVIDER` / `RESEND_API_KEY` | Transactional email. Values are `resend`, `log`, or the reserved `smtp`. |
| `LOG_FORMAT` / `METRICS_BEARER_TOKEN` | Log format is `pretty` or `json`. `METRICS_BEARER_TOKEN` is an optional bearer token for `GET /metrics`. |
| `AUDIO_CACHE_DIR` / `AUDIO_CDN_BASE_URL` | Local directory `./data/audio`, or a CDN base URL, for pre-generated sentence audio. |

## Run locally

```bash
# Build the frontend and a debug binary, then start http://127.0.0.1:8080
make run
```

For frontend hot reload while the Rust backend is running:

```bash
cd frontend && bun run dev
```

## Release build

```bash
make release
```

`make release` compiles frontend assets, SQL migrations, NLP and JMdict data, and the Axum server into `./target/release/bunamateur`.

Example production run:

```bash
DATABASE_URL=postgres://user:pass@127.0.0.1:5432/bunamateur \
ENCRYPTION_KEY=$(openssl rand -hex 32) \
APP_ENV=production \
LOG_FORMAT=json \
ALLOWED_ORIGINS=https://app.example.com \
./target/release/bunamateur
```

## Pre-generated sentence audio

When no audio files are present, BunAmateur uses the browser Web Speech API. To generate files:

```bash
# Dry-run hash and synthesis plan, with no TTS calls or writes
make audio-dry-run

# Generate audio with local VOICEVOX at http://127.0.0.1:50021
bun run scripts/generate_audio.ts --provider voicevox --out ./data/audio

# Or generate with Azure Neural TTS
AZURE_SPEECH_KEY=... AZURE_SPEECH_REGION=japaneast \
bun run scripts/generate_audio.ts --provider azure --voice ja-JP-NanamiNeural --out ./data/audio
```

The generator skips files that are already cached and writes a `manifest.json` index. The running server serves cached audio from `GET /api/audio/sentence/:id`, which answers `204 No Content` for a sentence without a file.

## Tests and quality checks

```bash
# Frontend unit tests
make test-frontend

# Rust linter. Fails on warnings, matching CI.
make clippy

# Rust unit and PostgreSQL integration tests
make test

# Frontend tests, frontend build, clippy, and cargo test
make check
```

Playwright end-to-end tests need the server running at `http://127.0.0.1:8080`, or at `PLAYWRIGHT_BASE_URL`:

```bash
cd frontend
bunx playwright install chromium
bunx playwright test
```

### Build cache with kache

[kache](https://github.com/kunobi-ninja/kache) caches Rust and C/C++ compile artifacts:

```bash
cargo install kache --locked
kache init

make cache-stats
make cache-doctor
```

The Makefile uses `kache` when `kache` is on `PATH`. CI and release workflows use `kunobi-ninja/kache-action@v1`.

## Docker

The [Dockerfile](../Dockerfile) builds the frontend with Bun, compiles the Rust release binary, and produces a non-root Debian runtime image with a `/healthz` health check.

```bash
make docker
# Equivalent: docker build -t bunamateur:latest .
```

Local run commands are in the [README](../README.md#run-with-docker).

## Architecture notes

- The backend is Axum, async SQLx, embedded migrations, and `rust-embed` for the frontend bundle.
- The frontend is React 19, TypeScript, and Tailwind CSS v4.
- Japanese NLP and JMdict are compiled into the binary in `src/nlp.rs`.
- Grammar lessons live in [`content/lessons/`](../content/lessons/README.md).
- UI design files are in [`design/bunamateur.pen`](../design/bunamateur.pen).

Health and metrics endpoints:

- `GET /healthz` reports liveness.
- `GET /readyz` checks PostgreSQL and audio provider readiness.
- `GET /metrics` returns Prometheus text. Set `METRICS_BEARER_TOKEN` to require a bearer token.

## Version control with jj

This repository uses [Jujutsu](https://martinvonz.github.io/jj/), called `jj`, colocated with Git:

```bash
jj status               # Inspect working-copy changes
jj diff                 # View current diff
jj log                  # View commit graph
jj describe -m "..."    # Set or update the current change description
jj commit -m "..."      # Finalize current change and start a new one
jj git fetch            # Fetch updates from Git remote
jj git push             # Push bookmarks to Git remote
```

If you cloned with `git clone` and `.jj/` is missing, run `jj git init` to enable a colocated workspace.
