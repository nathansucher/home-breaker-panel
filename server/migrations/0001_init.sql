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

CREATE INDEX idx_auth_sessions_expires_at ON auth_sessions(expires_at);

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
    split_upper_slots INTEGER,
    main_amperage     INTEGER,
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

CREATE INDEX idx_panels_status ON panels(status);

-- 4. Breakers & slot-mounted devices
CREATE TABLE breakers (
    id                  TEXT PRIMARY KEY,
    panel_id            TEXT NOT NULL REFERENCES panels(id) ON DELETE CASCADE,
    bus_section         TEXT NOT NULL DEFAULT 'main' CHECK (bus_section IN ('main', 'upper', 'lower')),
    handle_tie_group    TEXT,
    poles               INTEGER NOT NULL DEFAULT 1 CHECK (poles IN (1, 2, 3)),
    amperage            INTEGER,
    circuit_voltage     TEXT CHECK (circuit_voltage IN ('120V', '240V', '120/240V') OR circuit_voltage IS NULL),
    wire_gauge          TEXT,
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

CREATE INDEX idx_breakers_panel_id ON breakers(panel_id);

-- 5. Normalized slot & half-slot claims
CREATE TABLE breaker_slots (
    breaker_id  TEXT NOT NULL REFERENCES breakers(id) ON DELETE CASCADE,
    panel_id    TEXT NOT NULL REFERENCES panels(id) ON DELETE CASCADE,
    slot_number INTEGER NOT NULL CHECK (slot_number >= 1),
    half_slot   TEXT NOT NULL CHECK (half_slot IN ('A', 'B')),
    PRIMARY KEY (breaker_id, slot_number, half_slot),
    UNIQUE (panel_id, slot_number, half_slot)
);

CREATE INDEX idx_breaker_slots_panel_id ON breaker_slots(panel_id);

-- 6. Panel-level & side-mounted accessories
CREATE TABLE panel_accessories (
    id                  TEXT PRIMARY KEY,
    panel_id            TEXT NOT NULL REFERENCES panels(id) ON DELETE CASCADE,
    breaker_id          TEXT REFERENCES breakers(id) ON DELETE SET NULL,
    source_accessory_id TEXT REFERENCES panel_accessories(id) ON DELETE SET NULL,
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

CREATE INDEX idx_panel_accessories_panel_id ON panel_accessories(panel_id);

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

-- 8. Rooms drawn on the floor canvas
CREATE TABLE rooms (
    id          TEXT PRIMARY KEY,
    floor_id    TEXT NOT NULL REFERENCES floors(id) ON DELETE CASCADE,
    name        TEXT NOT NULL,
    x           REAL NOT NULL,
    y           REAL NOT NULL,
    width       REAL NOT NULL CHECK (width > 0),
    height      REAL NOT NULL CHECK (height > 0),
    points_json TEXT,
    color       TEXT NOT NULL DEFAULT '#334155',
    notes       TEXT NOT NULL DEFAULT '',
    created_at  TEXT NOT NULL,
    updated_at  TEXT NOT NULL
);

CREATE INDEX idx_rooms_floor_id ON rooms(floor_id);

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

CREATE INDEX idx_fixtures_floor_id ON fixtures(floor_id);
CREATE INDEX idx_fixtures_breaker_id ON fixtures(breaker_id);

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
    checklist_json            TEXT NOT NULL DEFAULT '{}',
    pre_cutover_snapshot_json TEXT,
    completed_at              TEXT,
    created_at                TEXT NOT NULL,
    updated_at                TEXT NOT NULL
);

-- 11. Circuit migration mappings (move, split, merge, retire)
CREATE TABLE upgrade_circuit_mappings (
    id                TEXT PRIMARY KEY,
    upgrade_id        TEXT NOT NULL REFERENCES panel_upgrades(id) ON DELETE CASCADE,
    source_breaker_id TEXT NOT NULL REFERENCES breakers(id) ON DELETE CASCADE,
    target_breaker_id TEXT REFERENCES breakers(id) ON DELETE CASCADE,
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
    target_breaker_id TEXT REFERENCES breakers(id) ON DELETE SET NULL,
    PRIMARY KEY (upgrade_id, fixture_id)
);
