# Home Breaker Panel — Architecture & Implementation Plan

## 1. Overview & Goals

**Home Breaker Panel** is a self-hosted, single-container web application for documenting residential electrical panels and mapping circuits onto an interactive floor plan of your home. Inspired by the clean visual aesthetic of [`rbibby53/Circuit-breaker-tracker`](https://github.com/rbibby53/Circuit-breaker-tracker), it strips away commercial/enterprise complexity (multi-site hierarchies, 3-phase transformers, NEC load-flow math, SSO/RBAC) and focuses on what a homeowner actually needs:

- **Visual breaker panels** with first-class support for **Bulldog (ITE/Siemens) Pushmatic** split-bus panels as well as modern main-breaker and subpanel load centers.
- **Interactive multi-floor house layout** combining a built-in SVG Room Builder (with rectangle and polygon rooms) and an optional background floor-plan image underlay.
- **Bidirectional circuit tracing** between panel slots and house fixtures/rooms across both desktop split view and mobile basement mode.
- **Panel Upgrade / Replacement Planner** for planning migrations from legacy boxes (such as a Bulldog Pushmatic split-bus) to modern load centers, with side-by-side circuit mapping, printable electrician cutover sheet, parts/shopping list BOM, and atomic cutover with revert.
- **Single-user login** and **single-container Docker deployment** backed by one persistent `/data` volume (SQLite database + uploaded images).

---

## 2. Locked-In Tech Stack (Option E)

| Layer | Choice | Details |
| :--- | :--- | :--- |
| **Backend** | **Rust** (Edition 2024; `rustc 1.94.0` locally / `rust:1.94-bookworm` in Docker) | `axum` 0.8, `tokio`, `tower-http` (static serving, tracing, upload limits), `serde` / `serde_json`, `uuid`, `chrono`, `zip`, `tracing`, `tracing-subscriber` |
| **Database** | **SQLite** via `sqlx` 0.8 (runtime `sqlx::query_as::<_, T>`, **no `macros` feature**; `runtime-tokio`, `sqlite`, `migrate`, bundled SQLite) | Single file at `/data/breaker-panel.db`. Configured via `SqliteConnectOptions` with `.foreign_keys(true)`, `.journal_mode(SqliteJournalMode::Wal)`, and `.busy_timeout(Duration::from_secs(5))` so every pooled connection inherits them. Verified via integration tests against `sqlite::memory:` + `sqlx::migrate!()`, eliminating `.sqlx/` offline cache friction in Docker builds. |
| **Authentication** | `argon2` + `rand` + `sha2` | Argon2id password hashing (`tokio::task::spawn_blocking` behind a bounded concurrency semaphore) + SHA-256-hashed opaque session tokens stored in SQLite (`HttpOnly`, `SameSite=Lax` cookie) |
| **Frontend** | **React 19 + TypeScript + Vite + Tailwind CSS v4 + `lucide-react`** | Pure SVG rendering for both the **Breaker Panel** and **Interactive Floor Plan Canvas**; mobile-first responsive basement layout + desktop split view |
| **Container & CLI** | **3-stage `Dockerfile` + `docker-compose.yml`** | `node:22-alpine` (Vite build) → `rust:1.94-bookworm` (installing `cargo-chef` in the chef stage for cached dependency layers) → `debian:bookworm-slim` non-root runtime on port `8080`, mounting `./data:/data`. Includes built-in `home-breaker-panel --healthcheck` (raw `TcpStream` HTTP check to `127.0.0.1:<PORT>/api/health` so no `curl`/`wget` is needed) and `home-breaker-panel reset-password` CLI subcommand. |

---

## 3. Core Features & Decisions

### Single-User Authentication & Security Hardening
- **Configuration & Seeding:** Optional `APP_USERNAME` and `APP_PASSWORD` environment variables in `docker-compose.yml` for headless provisioning, or a one-time initial setup screen if `auth_user` is empty. Env vars seed the user **only** when `auth_user` has zero rows (if env vars remain set on later boots, log a startup warning and do not overwrite user-updated credentials). Provide `home-breaker-panel reset-password` as an explicit CLI recovery escape hatch.
- **Sessions & Cookies:** `HttpOnly`, `SameSite=Lax` cookie backed by opaque random tokens (stored as SHA-256 hashes in `auth_sessions`) with configurable expiry ("Remember me" up to 30 days), sign-out, and in-app password change (which invalidates all *other* active sessions). Expired `auth_sessions` rows are pruned on startup and login.
- **Cookie `Secure` Flag (`COOKIE_SECURE`):** Configurable `COOKIE_SECURE=auto|true|false` (default `auto`, checking `X-Forwarded-Proto: https` behind reverse proxies while still working cleanly on plain LAN HTTP).
- **Rate Limiting & CPU Protection:** IP-based rate limiter on `/api/auth/login` and `/api/auth/setup` (e.g., 5 attempts/minute + exponential backoff), with Argon2id hashing executed inside `tokio::task::spawn_blocking` behind a small concurrency semaphore to prevent CPU exhaustion on low-power home servers.
- **CSRF Defense:** Validate `Origin`/`Host` (or require a custom `X-Requested-With` header) on all mutating endpoints, including multipart file uploads.
- **Route Protection:** All `/api/*` endpoints (except `/api/health`, `/api/auth/status`, `/api/auth/setup`, `/api/auth/login`) and `/api/uploads/*` require an authenticated session.

### Bulldog (ITE/Siemens) Pushmatic & Full Residential Panel Support
- **Bus Architectures (`bus_type`) & Service Role (`panel_role`):**
  - `panel_role`: `main_service` (holds main neutral-ground bonding jumper & grounding electrode connection), `subpanel` (isolated neutral and ground bars), or `meter_main`.
  - `bus_type`:
    - `main_breaker`: Standard residential panel with a single top/bottom main disconnect.
    - `main_lug`: Main Lug Only (MLO), typical for garage/workshop subpanels.
    - `split_bus`: **Bulldog Pushmatic "Rule of Six"** panel—no single main breaker; visually divided into an **Upper Bus** (up to 6 double-pole service disconnects) and a **Lower Bus** (branch lighting/appliance circuits) separated by a physical divider bar. Restricted to `odd_even` numbering to match real split-bus panels cleanly. One upper 2-pole breaker can be designated `lower_bus_main`; clicking or hovering it highlights the entire lower bus section and all downstream circuits.
    - **Split-Bus Safety Rules:** Turning off `lower_bus_main` leaves all other upper-bus breakers and lugs energized. The UI and **printed panel directory** display a prominent **"SPLIT-BUS: Multiple Mains — Turn off ALL upper disconnects"** banner, and the validator raises soft warnings if the upper section exceeds 6 disconnects ("Rule of Six") or if a `generator_interlock` is placed on a `split_bus` panel.
- **Visual Breaker Styles (`breaker_style`):**
  - `toggle`: Modern toggle-handle breakers.
  - `pushmatic`: Bulldog Pushmatic rectangular push-button face with `ON`/`OFF` flag indicator window. (UI presets/hints reflect that Pushmatic panels never had plug-on SPDs or GFCI/AFCI breakers—using external/side-mounted Type 2 SPDs and downstream GFCI receptacles or dead-front GFCIs instead.)
- **Column & Phase Layouts (`column_layout` & `phase_layout`):**
  - `column_layout`: `odd_even` (2-column: odds left, evens right), `sequential` (2-column: `1..N/2` left, `N/2+1..N` right; not allowed for `split_bus`), or `single` (1-column narrow subpanels / compact boxes).
  - `phase_layout`: Models **L1 / L2 bus leg mapping** per slot:
    - `alternating_rows` (default for modern 2-column `toggle` panels: rows alternate `L1`/`L2`, so 2-pole breakers span vertically like `1 & 3`).
    - `split_columns` (default for classic 2-column `pushmatic` panels: left column = `L1`, right column = `L2`, so 2-pole Pushmatic breakers like `P230`/`P250`/`P260` span horizontally across `1 & 2`).
    - `alternating_single` (required for `single` 1-column panels: vertical `L1`/`L2` alternation).
- **Slot-Mounted Devices (`breaker_slots`, `device_role`, wiring metadata & geometry):**
  - **Normalized Slot Occupancy:** Each breaker owns explicit `(slot_number, half_slot)` claims in `breaker_slots` (`'A'` and `'B'` per physical space), supporting:
    - **1-pole (120V):** Claims `(s, A)` + `(s, B)`.
    - **Vertical 2-pole / 3-pole:** Claims both halves across 2 or 3 vertically adjacent slots in the same column (`alternating_rows` / `alternating_single`).
    - **Horizontal / Full-Width 2-Column Breakers:** Claims both halves across left + right adjacent slots (`split_columns`, e.g., slots `1 & 2` for Bulldog Pushmatic 2-pole breakers and upper mains).
    - **Tandem / Twin:** Claims a single half-slot `(s, A)` or `(s, B)`.
    - **Quad Breakers:** Modeled cleanly as a single `breakers` row owning non-contiguous half-slots (e.g., inner 30A 2-pole owning `(1, B)` + `(3, A)` while outer 20A legs own `(1, A)` and `(3, B)`), so fixtures link directly to the single logical circuit.
    - **MWBC Handle Ties:** `handle_tie_group` links two distinct 120V `breakers` rows that share a handle tie.
  - **Amperage & Wiring Metadata:** Standard residential presets (`15, 20, 25, 30, 35, 40, 45, 50, 60, 70, 80, 90, 100, 125, 150, 200` + custom), optional `circuit_voltage` (`120V` | `240V` | `120/240V`), `wire_gauge` (`14 AWG`, `12 AWG`, `10 AWG`, `8 AWG`, `6 AWG`, etc.), `conductor_material` (`copper` | `aluminum` | `copper_clad` | `unknown`), `is_grounded` (`yes` | `no` | `unknown`), and `is_generator_backed` (boolean for manual Reliance-style transfer switch circuit tagging & outage filtering).
  - **Non-Blocking Electrical Sanity Warnings (computed in Rust):**
    - Over-fused conductor warnings (e.g., `20A` on `14 AWG` copper, `30A` on `12 AWG` copper, aluminum branch circuit caution).
    - **Same-leg (`L1+L1` or `L2+L2`) hard error** for 2-pole 240V breakers / 2-pole SPDs, and **warning** if MWBC (`handle_tie_group`) circuits land on the same leg (shared-neutral overload hazard).
    - `poles` cross-checked against `breaker_slots` count/geometry.
  - **Protection Types (`protection_type`):** `standard`, `gfci`, `afci`, `dual` (AFCI+GFCI), `gfep`.
  - **Device Roles (`device_role`):** `branch`, `surge_protector` (plug-on whole-house SPD), `subpanel_feeder` (links directly to a child panel), `lower_bus_main` (split-bus upper-to-lower feeder), `generator_interlock` (renders mechanical interlock indicator), `solar_backfeed`, `battery_inverter`, `spare`, `blank` (filler plate).
- **Panel-Level / Side-Mounted Accessories (`panel_accessories`):**
  - External Whole-House Surge Protector (e.g., Eaton CHSPT2ULTRA), Energy Monitor / CT Clamps (Emporia Vue, Sense, Shelly EM), Generator Interlock Kit, Transfer Switch, Low-Voltage Transformer (doorbell/thermostat), Grounding/Bonding notes, and Other.
  - Each accessory stores manufacturer/model, install date, `health_status` (`ok` | `replace` | `unknown`) + `last_inspected_date` (for sacrificial SPD LED checks), notes, and an optional `breaker_id` link to the breaker feeding it.
  - Panels also support attaching a reference photo of the physical breaker box.
- **Destructive Edit & Delete Guardrails:**
  - Confirmation prompts display exact impact counts (e.g., *"Deleting Breaker #14 will unlink 6 fixtures and 1 accessory"*).
  - Shrinking `total_slots` or changing `bus_type`/`column_layout` on a populated panel fails with exact conflicting slot numbers if existing breakers would fall out of bounds.

### File Upload Safety & Cleanup
- **Allowlist & Size Cap:** Raster images only (`PNG`, `JPEG`, `WebP`), verified by **magic bytes** (never trusting client `Content-Type` or file extensions), capped at `10 MB` (SVG uploads are rejected to prevent Stored XSS).
- **Hardened Serving:** `/api/uploads/:filename` is auth-gated, sanitizes filenames strictly against path traversal, and sets `X-Content-Type-Options: nosniff` and `Content-Security-Policy: default-src 'none'; sandbox`.
- **Automatic Orphan Cleanup:** Replacing or deleting a floor background or panel photo (or deleting the parent floor/panel) removes the old file from `/data/uploads/` if no longer referenced.

### House Floor Plan & Circuit Linking
- **Multi-Floor Tabs:** Basement, 1st Floor, 2nd Floor, Attic, Garage/Exterior, etc. (`floors`).
- **Primary Built-in SVG Room Builder:** Draw, drag, resize, color, and label rectangular rooms on a snap-to-grid SVG canvas (`rooms`), plus optional **`points_json` polygon vertices** for L-shaped rooms and T-shaped hallways.
- **Room–Fixture Spatial Sync:** Dropping a fixture pin automatically resolves `fixtures.room_id` via point-in-room containment; dragging a room optionally moves its contained pins together (enabled by default).
- **Optional Background Floor Plan Image Underlay:** Upload a floor-plan photo, realtor sketch, or blueprint per floor with an opacity slider and scale/alignment controls (`floors.background_image`, `background_opacity`).
- **Typed Fixture Pins (`fixtures`) & Downstream GFCI Chains:** Drop pins onto the canvas (`outlet`, `gfci_outlet`, `dead_front_gfci`, `outlet_240v`, `light`, `switch`, `ceiling_fan`, `appliance`, `hvac`, `smoke_co`, `exterior`, `ev_charger`, `network`, `panel_location`, `junction_box`, `other`) and link each pin to a `breaker_id`.
  - **Downstream GFCI Protection (`protected_by_fixture_id`):** Regular outlets can reference an upstream GFCI outlet or `dead_front_gfci` protecting their `LOAD` terminals, so clicking a dead outlet traces both its breaker and its upstream GFCI (e.g., *"Fed by Breaker #8 → Protected by Garage Wall GFCI"*).
  - **Panel Pins (`panel_location`):** Place physical panels on the basement/garage floor plan (`linked_panel_id`) so clicking a panel pin jumps directly to that panel view.
- **Unassigned Fixtures, Generator Filter & Color-by-Circuit Mode:** Filter badges highlighting unlinked fixtures (`breaker_id IS NULL`) or `is_generator_backed` circuits (for outage readiness), plus a circuit color-coding toggle so all fixtures sharing a breaker display matching badges.

### Bidirectional Trace, Mobile UX, Search, Print & Backup
- **Desktop Split View & Mobile / Basement Mode:**
  - Desktop split view (Panel left + Floor Plan right) plus focused single-pane modes.
  - First-class **Mobile / Basement UX** for standing in front of the physical panel with a phone: responsive bottom tab bar (`Panel` / `Floors` / `Search`), large tap targets on breaker slots, a **Read-Only Lock Toggle** (prevents accidental room/pin drags while scrolling or tracing), and dark mode enabled by default.
- **Panel → House Trace:** Hovering or selecting a breaker highlights every linked fixture and room across floors (displaying floor badges if a circuit spans floors, and cascading across the lower bus if tracing a split-bus `lower_bus_main`).
- **House → Panel Trace:** Clicking any fixture or room spotlights its breaker slot on the panel (automatically switching to the right subpanel if fed from one).
- **Global Search (`Cmd/Ctrl+K`):** Instant search across panels, breakers, accessories, floors, rooms, and fixtures.
- **Print-Ready Panel Directory:** Clean `@media print` sheet matching the panel's physical left/right layout for taping inside the breaker box door, with a complete header (Panel Name, Location, Main/Service Amps, Voltage, Panel Role / Fed-From Panel) and the bold **Split-Bus Multi-Main Warning** banner when applicable.
- **Full `.zip` & JSON Export / Import:** `/api/backup/export` defaults to a **`.zip` archive** containing `backup.json` (`schema_version: 1`) plus `/data/uploads/*` (with an optional `?format=json` mode). `/api/backup/import` validates `schema_version`, foreign keys, and slot rules inside a single `BEGIN IMMEDIATE` transaction before committing.

### Panel Upgrade / Replacement Planner
- **Draft Target Panels (`panels.status` & `plug_on_neutral`):** Panels carry `status` (`active` | `planned` | `archived`) and `plug_on_neutral` (`bool`). Normal panel views, search, floor-plan breaker pickers, and live tracing filter to `status = 'active'` by default, and Rust validation forbids linking live fixtures to `planned` or `archived` breakers. Multiple competing `draft` upgrade plans against the same `source_panel_id` are supported (e.g., comparing Square D QO vs. Eaton CH); executing cutover on one automatically cancels sibling drafts.
- **Side-by-Side Circuit Migration (`upgrade_circuit_mappings`):** View the live source panel alongside the `planned` target panel and map each live circuit via `move` (1→1), `split` (1→many), `merge` (many→1), or `retire` (decommissioned), plus add brand-new circuits (EV charger, plug-on SPD, generator interlock, spares). When upgrading `split_bus → main_breaker`, Bulldog `lower_bus_main` breakers are automatically suggested as `retire`.
- **Drift Detection & Split-Circuit Fixture Overrides:** A dynamic **"Unmapped Source Breakers"** checklist detects any live edits made to the source panel after draft creation and blocks cutover until 100% of active source breakers are mapped. For `split` (1→many) circuits, `upgrade_fixture_overrides` requires assigning every affected fixture to a specific target breaker (or explicitly marking it unassigned) before cutover.
- **Electrical Swap Guardrails & Pre-Swap Code Checklist:**
  - Flags mapped `handle_tie_group` (**MWBC — Shared Neutral**) circuits on the Cutover Sheet and warns if mapped to separate 1-pole AFCI/GFCI/Dual breakers (nuisance-trip hazard) or same-phase slots (shared-neutral overload hazard).
  - Auto-flags mapped `conductor_material = 'aluminum'` and `is_grounded = 'no'` circuits directly on the Cutover Sheet.
  - Optional non-blocking NEC 2020/2023 code checklist (`checklist_json`): Whole-House SPD (NEC 230.67), Exterior Emergency Disconnect / Meter-Main (NEC 230.85, supporting `main_service → subpanel` role change + separate ground bar), Grounding Electrode System, and Permit/Inspection notes.
  - Per-mapping `cutover_notes` for physical cable entry direction or short-wire placement notes.
- **Printable Electrician Cutover Sheet & Shopping List (BOM):**
  - `@media print` Cutover Sheet (`Old Slot & Label / Wire / Flags → New Slot, Amps, Protection, Cutover Notes`).
  - Auto-grouped Shopping List / BOM: Target enclosure (with `plug_on_neutral` indicator), grouped new breakers by `(poles, amperage, protection_type, device_role)` + filler plates, separating **New Accessories** (`source_accessory_id IS NULL`) from **Carried-Over Accessories** (`source_accessory_id IS NOT NULL`, preserving historical accessories on the archived panel).
- **Atomic Cutover & Revert:**
  - Displays a **Dry-Run Impact Summary** before execution.
  - Executes inside a single `BEGIN IMMEDIATE` SQLite transaction: promotes target panel (`active`), archives source panel (`archived`), cancels sibling drafts for the same source panel, saves `pre_cutover_snapshot_json` for safe **Revert Cutover**, and atomically remaps: (1) `fixtures.breaker_id`, (2) `fixtures.linked_panel_id`, (3) upstream `breakers.target_panel_id` (when upgrading a subpanel), and (4) downstream `target_panel_id` inherited by mapped `subpanel_feeder` breakers.

---

## 4. SQLite Database Schema (12 Tables)

All domain tables use `TEXT` UUID primary keys, ISO-8601 UTC timestamps, and `ON DELETE CASCADE` / `ON DELETE SET NULL` foreign keys (enforced on every connection via `SqliteConnectOptions::foreign_keys(true)`).

```sql
-- 1. Single local user (DB-enforced single row)
CREATE TABLE auth_user (
    id            INTEGER PRIMARY KEY CHECK (id = 1),
    username      TEXT NOT NULL UNIQUE,
    password_hash TEXT NOT NULL,
    created_at    TEXT NOT NULL,
    updated_at    TEXT NOT NULL
);

-- 2. Hashed opaque session tokens
CREATE TABLE auth_sessions (
    token_hash  TEXT PRIMARY KEY,
    user_id     INTEGER NOT NULL REFERENCES auth_user(id) ON DELETE CASCADE,
    expires_at  TEXT NOT NULL,
    created_at  TEXT NOT NULL
);

-- 3. Electrical panels (Main, Subpanels, Bulldog Split-Bus, plus Planned/Archived upgrade panels)
CREATE TABLE panels (
    id                TEXT PRIMARY KEY,
    name              TEXT NOT NULL,
    location          TEXT NOT NULL DEFAULT '',
    status            TEXT NOT NULL DEFAULT 'active'
                      CHECK (status IN ('active', 'planned', 'archived')),
    panel_role        TEXT NOT NULL DEFAULT 'main_service'
                      CHECK (panel_role IN ('main_service', 'subpanel', 'meter_main')),
    bus_type          TEXT NOT NULL CHECK (bus_type IN ('main_breaker', 'main_lug', 'split_bus')),
    breaker_style     TEXT NOT NULL CHECK (breaker_style IN ('toggle', 'pushmatic')),
    column_layout     TEXT NOT NULL CHECK (column_layout IN ('odd_even', 'sequential', 'single')),
    phase_layout      TEXT NOT NULL DEFAULT 'alternating_rows'
                      CHECK (phase_layout IN ('alternating_rows', 'split_columns', 'alternating_single')),
    plug_on_neutral   INTEGER NOT NULL DEFAULT 0 CHECK (plug_on_neutral IN (0, 1)),
    total_slots       INTEGER NOT NULL CHECK (total_slots > 0),
    split_upper_slots INTEGER, -- Required when bus_type = 'split_bus' (e.g., 12 slots = 6 2-pole upper spaces)
    main_amperage     INTEGER, -- Nullable for split_bus panels without a single main
    voltage           TEXT NOT NULL DEFAULT '120/240V',
    manufacturer      TEXT NOT NULL DEFAULT '',
    model_number      TEXT NOT NULL DEFAULT '',
    photo_path        TEXT,
    notes             TEXT NOT NULL DEFAULT '',
    sort_order        INTEGER NOT NULL DEFAULT 0,
    created_at        TEXT NOT NULL,
    updated_at        TEXT NOT NULL,
    CHECK (
        (column_layout = 'single' AND phase_layout = 'alternating_single')
        OR (column_layout != 'single' AND phase_layout IN ('alternating_rows', 'split_columns'))
    ),
    CHECK (
        bus_type != 'split_bus' OR (
            column_layout = 'odd_even'
            AND split_upper_slots IS NOT NULL
            AND split_upper_slots > 0
            AND split_upper_slots < total_slots
            AND split_upper_slots % 2 = 0
        )
    )
);

-- 4. Breakers & slot-mounted devices
-- Note: Canonical subpanel relationship lives here via target_panel_id -> panels(id)
-- to avoid circular foreign keys with the panels table.
CREATE TABLE breakers (
    id                  TEXT PRIMARY KEY,
    panel_id            TEXT NOT NULL REFERENCES panels(id) ON DELETE CASCADE,
    bus_section         TEXT NOT NULL DEFAULT 'main' CHECK (bus_section IN ('main', 'upper', 'lower')),
    handle_tie_group    TEXT, -- Shared identifier for MWBCs (two distinct 120V circuits tied together)
    poles               INTEGER NOT NULL DEFAULT 1 CHECK (poles IN (1, 2, 3)),
    amperage            INTEGER, -- Nullable for blanks/spares or some SPDs
    circuit_voltage     TEXT CHECK (circuit_voltage IN ('120V', '240V', '120/240V') OR circuit_voltage IS NULL),
    wire_gauge          TEXT, -- e.g., '14 AWG', '12 AWG', '10 AWG', '8 AWG', '6 AWG'
    conductor_material  TEXT NOT NULL DEFAULT 'unknown'
                        CHECK (conductor_material IN ('copper', 'aluminum', 'copper_clad', 'unknown')),
    is_grounded         TEXT NOT NULL DEFAULT 'unknown'
                        CHECK (is_grounded IN ('yes', 'no', 'unknown')),
    is_generator_backed INTEGER NOT NULL DEFAULT 0 CHECK (is_generator_backed IN (0, 1)),
    protection_type     TEXT NOT NULL DEFAULT 'standard'
                        CHECK (protection_type IN ('standard', 'gfci', 'afci', 'dual', 'gfep')),
    device_role         TEXT NOT NULL DEFAULT 'branch'
                        CHECK (device_role IN (
                            'branch', 'surge_protector', 'subpanel_feeder', 'lower_bus_main',
                            'generator_interlock', 'solar_backfeed', 'battery_inverter',
                            'spare', 'blank'
                        )),
    target_panel_id     TEXT REFERENCES panels(id) ON DELETE SET NULL,
    label               TEXT NOT NULL DEFAULT '',
    category            TEXT NOT NULL DEFAULT 'general',
    color               TEXT NOT NULL DEFAULT '#64748b',
    is_on               INTEGER NOT NULL DEFAULT 1 CHECK (is_on IN (0, 1)),
    notes               TEXT NOT NULL DEFAULT '',
    created_at          TEXT NOT NULL,
    updated_at          TEXT NOT NULL
);

-- 5. Normalized slot & half-slot claims (supports 1P, vertical 2P/3P, wide 2-col 2P, tandem A/B, and quad breakers)
CREATE TABLE breaker_slots (
    breaker_id  TEXT NOT NULL REFERENCES breakers(id) ON DELETE CASCADE,
    panel_id    TEXT NOT NULL REFERENCES panels(id) ON DELETE CASCADE,
    slot_number INTEGER NOT NULL CHECK (slot_number >= 1),
    half_slot   TEXT NOT NULL CHECK (half_slot IN ('A', 'B')),
    PRIMARY KEY (breaker_id, slot_number, half_slot),
    UNIQUE (panel_id, slot_number, half_slot)
);

-- 6. Panel-level & side-mounted accessories
CREATE TABLE panel_accessories (
    id                  TEXT PRIMARY KEY,
    panel_id            TEXT NOT NULL REFERENCES panels(id) ON DELETE CASCADE,
    breaker_id          TEXT REFERENCES breakers(id) ON DELETE SET NULL,
    source_accessory_id TEXT REFERENCES panel_accessories(id) ON DELETE SET NULL, -- Set when carried over in an upgrade plan
    accessory_type      TEXT NOT NULL CHECK (accessory_type IN (
                            'surge_protector', 'energy_monitor', 'interlock_kit',
                            'transfer_switch', 'transformer', 'grounding', 'other'
                        )),
    name                TEXT NOT NULL,
    manufacturer        TEXT NOT NULL DEFAULT '',
    model_number        TEXT NOT NULL DEFAULT '',
    install_date        TEXT,
    health_status       TEXT NOT NULL DEFAULT 'unknown'
                        CHECK (health_status IN ('ok', 'replace', 'unknown')),
    last_inspected_date TEXT,
    notes               TEXT NOT NULL DEFAULT '',
    created_at          TEXT NOT NULL,
    updated_at          TEXT NOT NULL
);

-- 7. House floors / levels
CREATE TABLE floors (
    id                 TEXT PRIMARY KEY,
    name               TEXT NOT NULL,
    level_order        INTEGER NOT NULL DEFAULT 0,
    canvas_width       INTEGER NOT NULL DEFAULT 1200,
    canvas_height      INTEGER NOT NULL DEFAULT 800,
    background_image   TEXT,
    background_opacity REAL NOT NULL DEFAULT 0.35 CHECK (background_opacity >= 0.0 AND background_opacity <= 1.0),
    created_at         TEXT NOT NULL,
    updated_at         TEXT NOT NULL
);

-- 8. Rooms drawn on the floor canvas (rectangle via x/y/width/height, or polygon via points_json)
CREATE TABLE rooms (
    id          TEXT PRIMARY KEY,
    floor_id    TEXT NOT NULL REFERENCES floors(id) ON DELETE CASCADE,
    name        TEXT NOT NULL,
    x           REAL NOT NULL,
    y           REAL NOT NULL,
    width       REAL NOT NULL CHECK (width > 0),
    height      REAL NOT NULL CHECK (height > 0),
    points_json TEXT, -- Optional JSON array of {x, y} vertices for L/T-shaped rooms; NULL uses rect bounds
    color       TEXT NOT NULL DEFAULT '#334155',
    notes       TEXT NOT NULL DEFAULT '',
    created_at  TEXT NOT NULL,
    updated_at  TEXT NOT NULL
);

-- 9. Electrical fixtures / pins on floors linked to breakers & upstream GFCIs
CREATE TABLE fixtures (
    id                      TEXT PRIMARY KEY,
    floor_id                TEXT NOT NULL REFERENCES floors(id) ON DELETE CASCADE,
    room_id                 TEXT REFERENCES rooms(id) ON DELETE SET NULL,
    breaker_id              TEXT REFERENCES breakers(id) ON DELETE SET NULL,
    protected_by_fixture_id TEXT REFERENCES fixtures(id) ON DELETE SET NULL,
    linked_panel_id         TEXT REFERENCES panels(id) ON DELETE SET NULL,
    name                    TEXT NOT NULL,
    fixture_type            TEXT NOT NULL CHECK (fixture_type IN (
                                'outlet', 'gfci_outlet', 'dead_front_gfci', 'outlet_240v',
                                'light', 'switch', 'ceiling_fan', 'appliance', 'hvac',
                                'smoke_co', 'exterior', 'ev_charger', 'network',
                                'panel_location', 'junction_box', 'other'
                            )),
    x                       REAL NOT NULL,
    y                       REAL NOT NULL,
    notes                   TEXT NOT NULL DEFAULT '',
    created_at              TEXT NOT NULL,
    updated_at              TEXT NOT NULL,
    CHECK (protected_by_fixture_id IS NULL OR protected_by_fixture_id != id)
);

-- 10. Panel upgrade / replacement plans
CREATE TABLE panel_upgrades (
    id                        TEXT PRIMARY KEY,
    name                      TEXT NOT NULL,
    source_panel_id           TEXT NOT NULL REFERENCES panels(id) ON DELETE RESTRICT,
    target_panel_id           TEXT NOT NULL UNIQUE REFERENCES panels(id) ON DELETE CASCADE,
    status                    TEXT NOT NULL DEFAULT 'draft'
                              CHECK (status IN ('draft', 'ready', 'completed', 'cancelled')),
    target_date               TEXT,
    electrician_notes         TEXT NOT NULL DEFAULT '',
    checklist_json            TEXT NOT NULL DEFAULT '{}', -- NEC 230.67 SPD, 230.85 disconnect, grounding, permit
    pre_cutover_snapshot_json TEXT, -- Populated atomically on cutover to enable safe revert
    completed_at              TEXT,
    created_at                TEXT NOT NULL,
    updated_at                TEXT NOT NULL
);

-- 11. Circuit migration mappings (move, split, merge, retire)
CREATE TABLE upgrade_circuit_mappings (
    id                TEXT PRIMARY KEY,
    upgrade_id        TEXT NOT NULL REFERENCES panel_upgrades(id) ON DELETE CASCADE,
    source_breaker_id TEXT NOT NULL REFERENCES breakers(id) ON DELETE CASCADE,
    target_breaker_id TEXT REFERENCES breakers(id) ON DELETE CASCADE, -- NULL only when action = 'retire'
    action            TEXT NOT NULL CHECK (action IN ('move', 'split', 'merge', 'retire')),
    cutover_notes     TEXT NOT NULL DEFAULT '',
    created_at        TEXT NOT NULL,
    CHECK (
        (action = 'retire' AND target_breaker_id IS NULL)
        OR (action != 'retire' AND target_breaker_id IS NOT NULL)
    ),
    UNIQUE (upgrade_id, source_breaker_id, target_breaker_id)
);

CREATE UNIQUE INDEX idx_upgrade_retire_unique
    ON upgrade_circuit_mappings(upgrade_id, source_breaker_id)
    WHERE action = 'retire';

-- 12. Explicit per-fixture assignments for split (1->many) circuits during cutover
CREATE TABLE upgrade_fixture_overrides (
    upgrade_id        TEXT NOT NULL REFERENCES panel_upgrades(id) ON DELETE CASCADE,
    fixture_id        TEXT NOT NULL REFERENCES fixtures(id) ON DELETE CASCADE,
    target_breaker_id TEXT REFERENCES breakers(id) ON DELETE SET NULL, -- NULL = explicitly unassign on cutover
    PRIMARY KEY (upgrade_id, fixture_id)
);
```

### Rust & DB Slot-Overlap, Phase & Electrical Validation Rules
Every `POST /api/panels/:id/breakers`, `PUT /api/breakers/:id`, and `PUT /api/panels/:id` passes through a pure Rust domain validator (`domain/slot_validation.rs`) inside a transaction, backed by SQLite's `UNIQUE (panel_id, slot_number, half_slot)` constraint:

1. **Slot Bounds, Poles & Geometry:**
   - A breaker must declare a non-empty list of `(slot_number, half_slot)` claims, all satisfying `1 <= slot_number <= panel.total_slots`.
   - `poles` is cross-checked against slot claims (e.g., a 2-pole breaker must span two distinct poles/legs, not a single 1-pole slot).
   - **Vertical spanning** (`alternating_rows` / `alternating_single`) and **horizontal / full-width 2-column spanning** (`split_columns`, e.g., wide Bulldog Pushmatic 2-pole breakers and upper mains) are validated as contiguous physical footprints respecting `column_layout` boundaries.
   - **Tandem (`A`/`B`) & Quad breakers:** Tandem circuits claim one half-slot `(s, 'A')` or `(s, 'B')`; quad inner 2-pole circuits claim non-adjacent half-slots across two vertical spaces (e.g., `(1, 'B')` + `(3, 'A')`).
2. **Phase (`L1`/`L2`) Leg Mapping & Same-Leg Enforcement:**
   - Each slot maps deterministically to `L1` or `L2` from `panel.phase_layout` (`alternating_rows`, `split_columns`, or `alternating_single`).
   - **Hard error (`HTTP 400 Bad Request`):** A 2-pole 240V breaker or 2-pole SPD cannot occupy slots on the same leg (`L1+L1` or `L2+L2`).
   - **Non-blocking warnings (returned in panel/breaker payloads):** MWBCs (`handle_tie_group`) sharing the same leg (shared-neutral overload hazard), over-fused wire gauges (`20A` on `14 AWG`, `30A` on `12 AWG`, aluminum branch caution), `split_bus` upper section >6 disconnects ("Rule of Six"), and `generator_interlock` on a `split_bus` panel.
3. **Split-Bus Section Bounds:**
   - When `panel.bus_type == 'split_bus'` (which requires `column_layout == 'odd_even'` and even `split_upper_slots`), `upper` breakers must stay strictly within `1..=split_upper_slots`, and `lower` breakers must stay strictly within `(split_upper_slots + 1)..=total_slots`.
   - At most one breaker per split-bus panel can have `device_role == 'lower_bus_main'` (and it must reside in the `upper` section).
4. **Atomic Collision Enforcement:**
   - Any overlap against existing `breaker_slots` on the same panel (excluding the breaker being edited) returns **`HTTP 409 Conflict`** naming the exact colliding slot(s) and breaker label.
   - Updating `panel.total_slots`, `bus_type`, `split_upper_slots`, `column_layout`, or `phase_layout` re-validates all existing breakers in that panel and returns **`HTTP 409 Conflict`** listing every conflicting slot if any breaker would become invalid.
5. **Cycle & Isolation Enforcement (Subpanels, GFCI Chains & Planned Upgrades):**
   - Setting `breakers.target_panel_id` traverses the panel feeder graph and rejects self-loops or indirect cycles with **`HTTP 400 Bad Request`**. `planned` panels can only feed `active` panels or the same upgrade's `planned` target.
   - Setting `fixtures.protected_by_fixture_id` rejects self-references and upstream GFCI cycles with **`HTTP 400 Bad Request`**.
   - Live `fixtures.breaker_id` cannot reference breakers belonging to `planned` or `archived` panels (`HTTP 400 Bad Request`).
   - During upgrade validation, mapped MWBCs (`handle_tie_group`) trigger warnings if split onto separate 1-pole AFCI/GFCI/Dual breakers (nuisance-trip hazard) or placed on the same leg (`L1+L1` / `L2+L2`).

---

## 5. REST API Endpoints

### Health & Auth
- `GET /api/health` — Returns `{ status: "ok", version }` (unauthenticated, also queried by `home-breaker-panel --healthcheck`).
- `GET /api/auth/status` — Returns `{ initialized: bool, authenticated: bool, username: string | null }`.
- `POST /api/auth/setup` — One-time initial user creation (rate-limited; succeeds only when `auth_user` is empty).
- `POST /api/auth/login` — Rate-limited; verifies Argon2id hash via `spawn_blocking`, sets `HttpOnly`, `SameSite=Lax` (plus `Secure` per `COOKIE_SECURE`) session cookie.
- `POST /api/auth/logout` — Deletes active session token and clears cookie.
- `POST /api/auth/password` — Updates password after verifying current password and invalidates all other sessions.

### Panels, Breakers & Accessories
- `GET /api/panels?status=active|planned|archived|all` — List panels (defaults to `active`) with summary counts & feeder relationships.
- `POST /api/panels` — Create panel.
- `GET /api/panels/:id` — Full panel detail including ordered `breakers` (with `slots` and linked fixture/accessory impact counts) and `accessories`.
- `PUT /api/panels/:id` — Update panel metadata/layout (re-validates existing breakers; returns exact slot conflicts on failure).
- `DELETE /api/panels/:id` — Delete panel (cascades breakers & accessories; cleans up panel photo).
- `POST /api/panels/:id/photo` — Upload panel reference photo (magic-byte validated PNG/JPEG/WebP, max 10 MB; removes replaced file).
- `POST /api/panels/:id/breakers` — Add breaker/slot device (runs slot-overlap validator).
- `PUT /api/breakers/:id` — Update breaker/slot device (runs slot-overlap validator).
- `DELETE /api/breakers/:id` — Remove breaker (nullifies `fixtures.breaker_id` & `panel_accessories.breaker_id`).
- `POST /api/panels/:id/accessories` — Add panel accessory.
- `PUT /api/accessories/:id` — Update accessory.
- `DELETE /api/accessories/:id` — Delete accessory.

### Floors, Rooms & Fixtures
- `GET /api/floors` — List floors ordered by `level_order`.
- `POST /api/floors` — Create floor.
- `GET /api/floors/:id` — Full floor detail including `rooms` and `fixtures`.
- `PUT /api/floors/:id` — Update floor name, dimensions, opacity, or order.
- `DELETE /api/floors/:id` — Delete floor (cascades rooms & fixtures; cleans up background image).
- `POST /api/floors/:id/background` — Upload optional floor plan image (magic-byte validated PNG/JPEG/WebP, max 10 MB; removes replaced file).
- `DELETE /api/floors/:id/background` — Remove background image and delete file.
- `POST /api/floors/:id/rooms` — Create room (rect or polygon `points_json`).
- `PUT /api/rooms/:id` — Move/resize/reshape/recolor/rename room (supports optionally translating contained fixtures).
- `DELETE /api/rooms/:id` — Delete room (nullifies `fixtures.room_id`).
- `POST /api/floors/:id/fixtures` — Place fixture pin (auto-resolves `room_id` if omitted).
- `PUT /api/fixtures/:id` — Move/edit/link fixture pin to a breaker (auto-updates `room_id`).
- `DELETE /api/fixtures/:id` — Delete fixture pin.

### Search, Uploads & Backup
- `GET /api/search?q=...` — Searches active panels, breakers, accessories, floors, rooms, and fixtures.
- `GET /api/uploads/:filename` — Authenticated file serving from `/data/uploads/` with strict filename sanitization, `X-Content-Type-Options: nosniff`, and `Content-Security-Policy: default-src 'none'; sandbox`.
- `GET /api/backup/export?format=zip|json` — Downloads complete `.zip` archive (`backup.json` with `schema_version: 1` including upgrade plans/mappings/overrides + `uploads/*` by default, or JSON-only).
- `POST /api/backup/import` — Validates `schema_version`, foreign keys (in topological FK order), slot rules, and image magic bytes, then restores atomically inside a `BEGIN IMMEDIATE` SQLite transaction.

### Panel Upgrades
- `GET /api/upgrades` — List all upgrade plans with status, source/target panel summaries, and mapping progress.
- `POST /api/upgrades` — Create upgrade plan (provisions `planned` target panel + auto-suggests `retire` for `lower_bus_main` on `split_bus → main_breaker`).
- `GET /api/upgrades/:id` — Full upgrade detail: source panel, target panel, circuit mappings, unmapped source breakers (drift detection), split-fixture overrides, MWBC/code warnings, and generated BOM/shopping list.
- `PUT /api/upgrades/:id` — Update upgrade metadata, NEC checklist (`checklist_json`), or status (`draft` / `ready` / `cancelled`).
- `DELETE /api/upgrades/:id` — Delete draft/cancelled upgrade (cascades its `planned` target panel).
- `PUT /api/upgrades/:id/mappings` — Upsert/remove circuit mappings (`move`/`split`/`merge`/`retire` + `cutover_notes`).
- `PUT /api/upgrades/:id/fixture-overrides` — Assign split-circuit fixtures to specific target breakers (or mark explicitly unassigned).
- `GET /api/upgrades/:id/cutover-preview` — Dry-run cutover validation & impact summary (blocking errors, warnings, and exact fixture/subpanel/accessory remap counts).
- `POST /api/upgrades/:id/cutover` — Atomic `BEGIN IMMEDIATE` cutover execution (promotes target, archives source, cancels sibling drafts, saves `pre_cutover_snapshot_json`, remaps all 5 FK targets).
- `POST /api/upgrades/:id/revert` — Revert a completed cutover cleanly using `pre_cutover_snapshot_json`.

---

## 6. Repository Directory Structure

```text
home-breaker-panel/
├── PLAN.md
├── README.md
├── Dockerfile
├── docker-compose.yml
├── .dockerignore
├── .gitignore
├── client/                         # React 19 + TypeScript + Vite + Tailwind v4
│   ├── index.html
│   ├── package.json
│   ├── tsconfig.json
│   ├── vite.config.ts
│   └── src/
│       ├── main.tsx
│       ├── App.tsx
│       ├── api/                    # Typed fetch wrapper (sends X-Requested-With) & endpoint clients
│       ├── types/                  # Shared TS interfaces matching Rust DTOs
│       ├── components/
│       │   ├── auth/               # LoginScreen, SetupScreen, ChangePasswordModal
│       │   ├── layout/             # AppShell, TopBar, MobileNav, SearchPalette (Cmd/Ctrl+K)
│       │   ├── panel/              # PanelBoard, BreakerSlot, PushmaticFace,
│       │   │                       # SplitBusDivider, BreakerEditorModal,
│       │   │                       # AccessoriesDrawer, PrintDirectory
│       │   ├── floorplan/          # FloorCanvas (SVG), RoomShape, FixturePin,
│       │   │                       # FloorToolbar, BackgroundLayerModal, UnassignedBadge
│       │   ├── upgrades/           # UpgradePlanner, MappingBoard, CutoverSheetPrint,
│       │   │                       # ShoppingListModal, CutoverConfirmModal
│       │   └── settings/           # BackupExportImport
│       └── utils/                  # Slot geometry helpers, point-in-room helpers, color-by-circuit
└── server/                         # Rust (Edition 2024) + Axum + SQLx
    ├── Cargo.toml
    ├── Cargo.lock
    ├── migrations/                 # Embedded SQLx migrations (0001_init.sql, ...)
    └── src/
        ├── main.rs                 # CLI (--healthcheck, reset-password), DB init, seed, Axum router
        ├── config.rs               # Env config (PORT, DATA_DIR, COOKIE_SECURE, APP_USERNAME/PASSWORD)
        ├── error.rs                # Typed AppError -> HTTP status & JSON responses
        ├── auth/                   # Argon2id (spawn_blocking + semaphore), rate limiter,
        │                           # CSRF middleware, session tokens, cookie extractor
        ├── domain/
        │   ├── slot_validation.rs  # Slot-overlap, L1/L2 phase mapping, NEC warnings, split-bus & cycles
        │   ├── upgrade_planner.rs  # Drift detection, MWBC swap checks, BOM grouping, cutover/revert
        │   └── upload_safety.rs    # Magic-byte verification, filename sanitization, orphan cleanup
        ├── models/                 # Serde + SQLx row/DTO structs
        └── routes/                 # auth, panels, breakers, accessories, floors,
                                    # rooms, fixtures, upgrades, search, uploads, backup
```

---

## 7. Phased Build Roadmap & Verification Checklist

### Phase 1 — Foundation, Hardened Auth & Docker Pipeline
- **Build:**
  - Initialize `server/` Cargo crate (`axum`, runtime `sqlx`, `tokio`, `argon2`, `zip`, etc.) and `client/` Vite + React + TypeScript + Tailwind v4 app.
  - Author initial SQLx migration (`0001_init.sql`) covering all 12 tables (including `panels.status`, `panels.plug_on_neutral`, `panel_accessories.source_accessory_id`, and upgrade tables), `SqliteConnectOptions` (`WAL`, `foreign_keys = ON`, `busy_timeout`), and DB-enforced single `auth_user`.
  - Implement hardened single-user auth (`APP_USERNAME`/`APP_PASSWORD` first-boot seeding, rate limiting, `spawn_blocking` + semaphore for Argon2id, `COOKIE_SECURE=auto|true|false`, CSRF protection, session pruning, `/api/auth/*`), `/api/health`, and CLI subcommands (`--healthcheck`, `reset-password`).
  - Create multi-stage `Dockerfile` (`node:22-alpine` → `rust:1.94-bookworm` + `cargo-chef` → `debian:bookworm-slim`) using `--healthcheck` and `docker-compose.yml` (`./data:/data`, port `8080`).
- **Verify:**
  - `cargo test` passes unit & `sqlite::memory:` migration tests; `npm run build` succeeds.
  - Setup/login/rate-limit/logout/password-change flow works end-to-end against SQLite.
  - `docker compose up --build` starts cleanly and `HEALTHCHECK` reports healthy via `/api/health`.

### Phase 2 — Breaker Panel Engine & Bulldog Pushmatic UI
- **Build:**
  - Implement Rust `slot_validation.rs` covering `odd_even`/`sequential`/`single`, `phase_layout` L1/L2 mapping (`alternating_rows`, `split_columns`, `alternating_single`), vertical & wide horizontal 2P/3P, tandem `A`/`B`, quad non-contiguous half-slots, `split_bus` upper/lower rules, non-blocking NEC sanity warnings (wire gauge, MWBC same-leg, Rule of Six, split-bus interlock), panel resize re-validation, and subpanel cycle prevention.
  - Build CRUD routes for `panels` (`panel_role`, `phase_layout`), `breakers` (with `breaker_slots`, wiring metadata, `is_generator_backed`), `panel_accessories` (with SPD `health_status` & `last_inspected_date`), magic-byte-verified panel photo upload + orphan cleanup, and delete impact counts.
  - Build visual React/SVG `PanelBoard` supporting both `toggle` and `pushmatic` faces, `split_bus` upper/lower divider + multi-main safety banner, plug-on & external SPD status badges, interlock badges, spare/blank slots, subpanel links, NEC warning badges, delete-impact confirmation dialogs, and `BreakerEditorModal` (with residential amp presets) + `AccessoriesDrawer`.
- **Verify:**
  - Comprehensive Rust unit & SQLite integration tests for every slot-collision, L1/L2 phase check, NEC warning, quad, horizontal/vertical 2-pole, tandem, split-bus, and resize edge case.
  - Can create a Bulldog Pushmatic split-bus panel (`split_columns`), assign an upper 2-pole `lower_bus_main`, add an external surge protector with health status, add wiring metadata, and create a linked subpanel.

### Phase 3 — Interactive Floor Plan & Fixture Linking
- **Build:**
  - Build CRUD routes for `floors`, `rooms` (rect + `points_json` polygon), `fixtures` (including `panel_location`, `junction_box`, `dead_front_gfci`, `linked_panel_id`, and `protected_by_fixture_id` cycle validation), magic-byte-verified floor background image uploads + orphan cleanup, and hardened auth-gated `/api/uploads/:filename`.
  - Build SVG `FloorCanvas` with pan/zoom, snap-to-grid room drawing/resizing + L/T-shaped polygon support, optional background image underlay with opacity slider, automatic `room_id` containment resolution + move-with-room dragging, fixture pin palette, unassigned fixtures & generator-backed filter badges, upstream GFCI chain UI, color-by-circuit mode, and breaker assignment picker.
- **Verify:**
  - Can create multiple floors, draw/resize rectangle and polygon rooms, optionally upload a floor-plan image (and verify non-image/SVG uploads are rejected), drop typed fixture pins (including `panel_location` jump & downstream GFCI chain), filter unassigned/generator pins, and bind them to breakers across main/subpanels.

### Phase 4 — Bidirectional Trace, Mobile Mode, Search, Print, Backup & Docker Verification
- **Build:**
  - Build desktop Split View (Panel + Floor Plan) AND responsive Mobile / Basement mode (bottom tab bar, large tap targets, read-only lock toggle, dark mode default) with bidirectional hover/click tracing (including multi-floor badges, split-bus lower-bus cascade, downstream GFCI chain display, and automatic subpanel focus).
  - Implement global search (`Cmd/Ctrl+K`), `@media print` panel directory (including complete panel header & split-bus multi-main warning), and `/api/backup/export` (`.zip` with `schema_version: 1` + `uploads/*`, or JSON) + atomic `/api/backup/import`.
- **Verify:**
  - End-to-end verification of trace highlighting on desktop and mobile viewports, print preview formatting, and `.zip` backup/restore round-trip including uploaded images.
  - Fresh `docker compose build && docker compose up -d` smoke test confirming persistence and `--healthcheck` across container restarts via `./data`.

### Phase 5 — Panel Upgrade / Replacement Planner
- **Build:**
  - Implement Rust `upgrade_planner.rs` domain logic: drift detection for unmapped live source breakers, split-circuit fixture override completeness checks, Bulldog `lower_bus_main` auto-retire suggestion, MWBC swap warnings (1P AFCI/GFCI & same-leg), BOM/shopping list aggregation (separating new vs. carried-over accessories), dry-run cutover preview, atomic `BEGIN IMMEDIATE` cutover across all FK targets, and `pre_cutover_snapshot_json` revert.
  - Build `/api/upgrades/*` routes and update `/api/backup/export` + `/api/backup/import` to include upgrade tables in topological FK order.
  - Build React UI under `components/upgrades/`: side-by-side `UpgradePlanner` & `MappingBoard`, NEC Pre-Swap Code Checklist, `@media print` `CutoverSheetPrint` (with aluminum/ungrounded/MWBC/short-wire notes), `ShoppingListModal` (BOM), and `CutoverConfirmModal` (dry-run preview + revert).
- **Verify:**
  - Rust integration tests covering Bulldog split-bus → 200A `main_breaker` upgrade, live-edit drift blocking, `split` fixture override enforcement, MWBC warnings, sibling draft cancellation, atomic cutover remapping all FK targets, and `revert` restoring exact prior state.
  - Verify `.zip` backup/restore round-trip preserves active, planned, and archived panels plus upgrade plans.
