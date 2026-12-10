# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [1.0.0] - 2026-12-10

Initial stable release of **Home Breaker Panel** — a self-hosted residential circuit breaker and house floor plan tracker running in a single lightweight Docker container with SQLite persistence.

### Added

- **Visual Electrical Panels**:
  - Modern toggle load centers, subpanels, and **Bulldog (ITE/Siemens) Pushmatic** split-bus ("Rule of Six") panels.
  - Multi-pole, tandem, and quad breaker layouts with amperage, wire gauge, and GFCI/AFCI protection tracking.
  - Panel accessories tracking (surge protectors, energy monitors, generator interlocks, etc.).
- **Interactive Multi-Floor Layout**:
  - Multi-floor SVG room builder with optional floor-plan image underlay.
  - Typed electrical fixture pins (outlets, switches, lights, appliances, hardwired loads, junction boxes) linked to circuits.
- **Bidirectional Circuit Tracing & Search**:
  - Split-view trace from any breaker to its fixtures and rooms, or from any fixture back to its breaker and upstream GFCI.
  - Global search across panels, breakers, rooms, and fixtures.
  - Printable breaker panel directory sheets.
- **Panel Upgrade & Replacement Planner**:
  - Side-by-side panel upgrade planning with circuit mapping, automatic parts lists, printable cutover sheets, and atomic cutover execution.
- **Backup & Restore**:
  - Full `.zip` export and restore of the SQLite database and uploaded floor plan images with safety validation.
- **Security, Auth & Single-Container Deployment**:
  - Single-user Argon2id password authentication with `HttpOnly` session cookies and configurable `COOKIE_SECURE` handling.
  - CLI subcommands for Docker healthchecks (`--healthcheck`) and local password resets (`reset-password`).
  - Multi-stage non-root Docker image with automated GHCR release publishing.
