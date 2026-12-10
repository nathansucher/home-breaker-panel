# Contributing

Thanks for your interest in contributing to **Home Breaker Panel**!

## Branching Workflow

- `production` — stable, deployable releases.
- `development` — integration branch for upcoming features and fixes.
- `feature/*`, `fix/*`, `chore/*` — short-lived working branches cut from `development`.

All changes to `development` and `production` go through Pull Requests with passing CI checks. Direct pushes and force pushes to `production` and `development` are restricted.

## Opening a Pull Request

1. Fork the repository and create a branch from `development`:
   ```bash
   git checkout -b feature/my-change development
   ```
2. Make your changes and run local checks:
   ```bash
   # Backend (Rust)
   cd server
   cargo clippy --all-targets -- -D warnings
   cargo test

   # Frontend (React + Vite)
   cd client
   npm ci
   npm run build
   ```
3. Open a Pull Request targeting `development` and fill out the PR template.

## Reporting Issues

Use the [issue templates](.github/ISSUE_TEMPLATE) for bug reports and feature requests. For security vulnerabilities, see [SECURITY.md](SECURITY.md).
