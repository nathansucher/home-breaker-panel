# Security Policy

## Reporting a Vulnerability

Please **do not** report security vulnerabilities through public GitHub issues.

Instead, report them privately using GitHub's Private Vulnerability Reporting:

- https://github.com/nathansucher/home-breaker-panel/security/advisories/new

Include as much detail as possible (steps to reproduce, affected endpoint or component, and potential impact). You can expect an acknowledgment within 3 business days, a status update within 7 days, and coordinated disclosure once a fix is ready.

## Supported Versions

Only the latest commit on `production` (and the latest `v1.x` release image) is actively maintained with security fixes.

## Deployment Security Guidance

- Bind the container to `127.0.0.1` (`127.0.0.1:8080:8080`) behind a TLS-terminating reverse proxy when exposing beyond localhost, and set `TRUST_PROXY=true` and `COOKIE_SECURE=true`.
- Prefer `APP_PASSWORD_FILE` (or the first-run web setup screen) over leaving `APP_PASSWORD` in environment files.
