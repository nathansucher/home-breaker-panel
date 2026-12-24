-- Phase 4: Multi-user household accounts, share links, outbound notification channels, and consumables inventory.

CREATE TABLE household_users (
    id            TEXT PRIMARY KEY,
    username      TEXT NOT NULL UNIQUE COLLATE NOCASE,
    password_hash TEXT NOT NULL,
    role          TEXT NOT NULL DEFAULT 'member'
                  CHECK (role IN ('admin', 'member', 'viewer')),
    is_active     INTEGER NOT NULL DEFAULT 1
                  CHECK (is_active IN (0, 1)),
    created_at    TEXT NOT NULL,
    updated_at    TEXT NOT NULL
);

CREATE TABLE household_sessions (
    token_hash  TEXT PRIMARY KEY,
    user_id     TEXT NOT NULL REFERENCES household_users(id) ON DELETE CASCADE,
    expires_at  TEXT NOT NULL,
    created_at  TEXT NOT NULL
);

CREATE INDEX idx_household_sessions_expires_at ON household_sessions(expires_at);

CREATE TABLE share_links (
    id           TEXT PRIMARY KEY,
    label        TEXT NOT NULL,
    token_hash   TEXT NOT NULL UNIQUE,
    scope        TEXT NOT NULL DEFAULT 'emergency'
                 CHECK (scope IN ('emergency', 'contractor')),
    expires_at   TEXT,
    revoked_at   TEXT,
    last_used_at TEXT,
    created_at   TEXT NOT NULL,
    updated_at   TEXT NOT NULL
);

CREATE TABLE notification_channels (
    id                    TEXT PRIMARY KEY,
    name                  TEXT NOT NULL,
    channel_type          TEXT NOT NULL
                          CHECK (channel_type IN ('ntfy', 'pushover', 'discord', 'slack', 'webhook')),
    endpoint_url          TEXT NOT NULL,
    auth_token            TEXT NOT NULL DEFAULT '',
    user_key              TEXT NOT NULL DEFAULT '',
    is_enabled            INTEGER NOT NULL DEFAULT 1
                          CHECK (is_enabled IN (0, 1)),
    notify_overdue        INTEGER NOT NULL DEFAULT 1
                          CHECK (notify_overdue IN (0, 1)),
    notify_due_soon_days  INTEGER NOT NULL DEFAULT 7
                          CHECK (notify_due_soon_days >= 0 AND notify_due_soon_days <= 90),
    notify_warranty_days  INTEGER NOT NULL DEFAULT 30
                          CHECK (notify_warranty_days >= 0 AND notify_warranty_days <= 180),
    notify_low_stock      INTEGER NOT NULL DEFAULT 1
                          CHECK (notify_low_stock IN (0, 1)),
    digest_interval_hours INTEGER NOT NULL DEFAULT 24
                          CHECK (digest_interval_hours >= 1 AND digest_interval_hours <= 168),
    last_sent_at          TEXT,
    last_status           TEXT NOT NULL DEFAULT '',
    last_error            TEXT NOT NULL DEFAULT '',
    created_at            TEXT NOT NULL,
    updated_at            TEXT NOT NULL
);

CREATE TABLE consumables (
    id                  TEXT PRIMARY KEY,
    name                TEXT NOT NULL,
    category            TEXT NOT NULL DEFAULT 'other'
                        CHECK (category IN ('hvac_filter', 'light_bulb', 'battery', 'water_filter', 'salt_chemical', 'belt_part', 'other')),
    part_spec           TEXT NOT NULL DEFAULT '',
    brand               TEXT NOT NULL DEFAULT '',
    quantity_on_hand    INTEGER NOT NULL DEFAULT 0
                        CHECK (quantity_on_hand >= 0),
    reorder_threshold   INTEGER NOT NULL DEFAULT 1
                        CHECK (reorder_threshold >= 0),
    unit_cost_cents     INTEGER
                        CHECK (unit_cost_cents IS NULL OR unit_cost_cents >= 0),
    purchase_url        TEXT NOT NULL DEFAULT '',
    asset_id            TEXT REFERENCES assets(id) ON DELETE SET NULL,
    maintenance_task_id TEXT REFERENCES maintenance_tasks(id) ON DELETE SET NULL,
    room_id             TEXT REFERENCES rooms(id) ON DELETE SET NULL,
    last_restocked_at   TEXT,
    notes               TEXT NOT NULL DEFAULT '',
    created_at          TEXT NOT NULL,
    updated_at          TEXT NOT NULL
);

CREATE INDEX idx_consumables_asset_id ON consumables(asset_id);
CREATE INDEX idx_consumables_maintenance_task_id ON consumables(maintenance_task_id);
CREATE INDEX idx_consumables_stock ON consumables(quantity_on_hand, reorder_threshold);
