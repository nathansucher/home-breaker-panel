# Home Breaker Panel

Self-hosted residential circuit breaker & house floor plan tracker running in a single lightweight Docker container with SQLite persistence.

## Features

- **Visual Electrical Panels**: Supports modern toggle load centers, subpanels, and **Bulldog (ITE/Siemens) Pushmatic** split-bus ("Rule of Six") panels.
- **Interactive Multi-Floor Layout**: Built-in SVG room builder with optional floor-plan image underlay and typed electrical fixture pins.
- **Bidirectional Circuit Tracing**: Trace from breaker to house fixtures/rooms or from any fixture back to its breaker and upstream GFCI.
- **Panel Upgrade Planner**: Plan panel replacements side-by-side with printable cutover sheets, parts lists, and atomic cutover.
- **Single-User Auth & Single Container**: Argon2id password auth, `HttpOnly` session cookies, and SQLite storage under `/data`.

## Quick Start (Docker Compose)

Create a `docker-compose.yml` file (no repo clone required):

```yaml
services:
  home-breaker-panel:
    image: ghcr.io/nathansucher/home-breaker-panel:latest
    container_name: home-breaker-panel
    restart: unless-stopped
    ports:
      - "127.0.0.1:8080:8080"
    volumes:
      - ./data:/data
    environment:
      PORT: "8080"
      DATA_DIR: "/data"
      COOKIE_SECURE: "auto"
      TRUST_PROXY: "false"
      # Optional: seed initial credentials on first startup only (minimum 8-char password; remove after first boot)
      # APP_USERNAME: "admin"
      # APP_PASSWORD: "change-me-please"
      # APP_PASSWORD_FILE: "/run/secrets/app_password"
```

Pull the latest image and start it immediately:

```bash
docker compose pull && docker compose up -d
```

Then open `http://localhost:8080` (configure your login on first visit, or set `APP_USERNAME` and `APP_PASSWORD` above).

- **Persistence & Backups**: All data (`breaker-panel.db` and `uploads/`) is stored in `./data`. You can also export/import full ZIP backups from **Backup & Restore** in the top bar.
- **Updating**: Run `docker compose pull && docker compose up -d`.
- **Building from source**: If you cloned the repository, run `docker compose up -d --build`.

## Environment Variables

| Variable | Default | Description |
| :--- | :--- | :--- |
| `HOST` | `0.0.0.0` | Listen address inside the container. |
| `PORT` | `8080` | HTTP port inside the container. |
| `DATA_DIR` | `./data` (`/data` in Docker) | Directory storing `breaker-panel.db` and `uploads/`. |
| `STATIC_DIR` | `../client/dist` (`/app/static` in Docker) | Path to built frontend static assets. |
| `COOKIE_SECURE` | `auto` | `auto` (checks `X-Forwarded-Proto: https` when `TRUST_PROXY=true`), `true`, or `false`. |
| `TRUST_PROXY` | `false` | Trust `X-Forwarded-For` / `X-Real-IP` / `X-Forwarded-Host` / `X-Forwarded-Proto` from a reverse proxy. |
| `APP_USERNAME` | *(unset)* | Optional initial username (seeded only when DB has no user). |
| `APP_PASSWORD` | *(unset)* | Optional initial password (min 8 chars, seeded only when DB has no user; must be paired with `APP_USERNAME`). |
| `APP_PASSWORD_FILE` | *(unset)* | Path to a file/Docker secret containing the initial password (preferred over `APP_PASSWORD`). |

## CLI Subcommands

- Healthcheck (used by Docker `HEALTHCHECK`):
  ```bash
  home-breaker-panel --healthcheck
  ```
- Reset or create the local user password directly against SQLite (reads password from stdin):
  ```bash
  printf '%s\n' '<new_password>' | docker compose exec -T home-breaker-panel home-breaker-panel reset-password <username> --password-stdin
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
