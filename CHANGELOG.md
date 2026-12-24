# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [2.0.0] - 2026-12-24

### Added

- Home Ops dashboard with Overview, overdue/upcoming maintenance, active project budgets, 60-day warranty alerts, low-stock consumables alerts, and stacked monthly/category Annual Spend Analytics.
- Scheduled Maintenance with recurring interval/seasonal tasks, built-in templates, completion logs and photos, and `.ics` calendar export.
- Home Improvement Projects tracker with checklists, expenses, budgets, permits, and progress photos.
- Assets hub with Appliances & Assets, Room Specs (paint swatches/finishes), PDF/image Document Vault, Vendors directory, and Consumables & Parts inventory.
- Multi-layer house map (`Plumbing`, `HVAC & Gas`, `Network`, `Safety` pins with emergency shutoff flags and photos), Printable Emergency Shutoff Sheet, unified Home Timeline, hash deep-links, and CSP-safe SVG QR labels.
- Multi-user household RBAC (`admin`, `member`, `viewer`) and revocable read-only Emergency/Contractor share links (`#share=<token>`).
- Outbound HTTP reminder notifications (`ntfy`, Pushover, Discord, Slack, generic webhook) with SSRF/DNS validation and a 15-minute scheduled digest runner.

### Changed

- Rebranded UI from Home Breaker Panel to **Home Ops** while preserving existing crate, binary, and SQLite filenames (Docker image is now published at `ghcr.io/nathansucher/home-ops`).
- Enforced role-based access control on all API endpoints, moved backup export/import to admin-only, and updated `reset-password` CLI to support household accounts safely.

## [1.1.4] - 2026-12-14

### Fixed

- Widened the Trace view container (`1680px`) and enforced a `480px` minimum panel column width so the breaker panel is not squashed alongside the enlarged floor plan.

## [1.1.3] - 2026-12-14

### Changed

- Enlarged the floor plan pane in Trace view (`SplitTraceView`) and added zoom, fit, and expand/split controls.

## [1.1.2] - 2026-12-14

### Added

- Wall switches now support attaching 120V accessory loads (e.g., dishwasher or disposal switches) while defaulting to 0A when no loads are attached.

## [1.1.1] - 2026-12-14

### Added

- Expanded outlet accessory catalog with 120V furnace blower motor, 240V electric air handler/furnace, and additional household, homelab, utility, workshop, and 240V equipment options.

### Changed

- Circuit load calculations now include light fixtures (0.5A default per fixture) while excluding wall switches.

## [1.1.0] - 2026-12-13

### Added

- Outlet accessories catalog with per-circuit load calculation and overload warnings.
- Trace view fixture reassignment to move a fixture to a different breaker.
- SVG favicon and tooltips for the By Circuit and Gen floor plan buttons.

### Changed

- Floor plan canvas controls, SVG label layout, and split trace usability.
- Panel, search, and upgrade planner workflow ergonomics.
- Destructive actions, including fixture deletion, now ask for confirmation.
- Breakers now require a circuit label.
- Opening an empty half-slot defaults the breaker geometry to tandem.
- Clearer split-bus lower-bus main error message and modal hint.
- Multi-arch release images are built natively on amd64 and arm64 runners.

### Fixed

- Light mode SVG canvas, contrast, and theme persistence.
- Mobile (390px) panel and table overflow, plus modal accessibility (Escape to close, focus handling, accessible labels).
- Floor canvas interactions, polygon validation, and floor and fixture modal behavior.
- Cross-tab jump state and trace hover behavior.
- Print views: isolated sheets, deduplicated multi-pole rows, and cutover accessories included.
- Upgrade planner: mapping row sync, autosave before print, locked accessories, and ready status preserved on revert.
- Panel and breaker editor validation for slot counts, split-bus bounds, geometry snapping, and custom amperage.
- `index.html` is now revalidated so browsers load the new app bundle after an upgrade.

### Security

- Hardened authentication and sessions (password length limit, session rotation and caps, proxy header trust behind `TRUST_PROXY`).
- Hardened backup import and export, upload handling, and input validation.
- Added HTTP security headers, request timeouts, and per-route body limits.
- Hardened the reset-password CLI, Docker image, and CI workflows.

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
