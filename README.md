# Home Breaker Panel

Self-hosted residential circuit breaker & house floor plan tracker running in a single lightweight Docker container with SQLite persistence.

## Features

- **Visual Electrical Panels**: Supports modern toggle load centers, subpanels, and **Bulldog (ITE/Siemens) Pushmatic** split-bus ("Rule of Six") panels.
- **Interactive Multi-Floor Layout**: Built-in SVG room builder with optional floor-plan image underlay and typed electrical fixture pins.
- **Bidirectional Circuit Tracing**: Trace from breaker to house fixtures/rooms or from any fixture back to its breaker and upstream GFCI.
- **Panel Upgrade Planner**: Plan panel replacements side-by-side with printable cutover sheets, parts lists, and atomic cutover.
- **Single-User Auth & Single Container**: Argon2id password auth, `HttpOnly` session cookies, and SQLite storage under `/data`.

## Quick Start (Docker Compose)

1. Review `docker-compose.yml` (optionally set `APP_USERNAME` and `APP_PASSWORD` for initial headless setup, or configure your login on first visit in the browser).
2. Start the container (pulls the prebuilt GHCR image, or add `--build` to build locally):

   ```bash
   docker compose up -d
   ```

3. Open `http://localhost:8080`.

## Environment Variables

| Variable | Default | Description |
| :--- | :--- | :--- |
| `HOST` | `0.0.0.0` | Listen address inside the container. |
| `PORT` | `8080` | HTTP port inside the container. |
| `DATA_DIR` | `./data` (`/data` in Docker) | Directory storing `breaker-panel.db` and `uploads/`. |
| `STATIC_DIR` | `../client/dist` (`/app/static` in Docker) | Path to built frontend static assets. |
| `COOKIE_SECURE` | `auto` | `auto` (checks `X-Forwarded-Proto: https`), `true`, or `false`. |
| `APP_USERNAME` | *(unset)* | Optional initial username (seeded only when DB has no user). |
| `APP_PASSWORD` | *(unset)* | Optional initial password (min 8 chars, seeded only when DB has no user). |

## CLI Subcommands

- Healthcheck (used by Docker `HEALTHCHECK`):
  ```bash
  home-breaker-panel --healthcheck
  ```
- Reset or create the local user password directly against SQLite:
  ```bash
  home-breaker-panel reset-password <username> <new_password>
  ```

## Local Development

**Backend (Rust):**
```bash
cd server
cargo test
cargo run
```

**Frontend (React + Vite + Tailwind CSS v4):**
```bash
cd client
npm install
npm run dev
```
