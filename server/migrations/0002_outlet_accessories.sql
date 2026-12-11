-- Plugged-in accessories / loads attached to outlet fixtures for circuit load calculation
CREATE TABLE outlet_accessories (
    id          TEXT PRIMARY KEY,
    fixture_id  TEXT NOT NULL REFERENCES fixtures(id) ON DELETE CASCADE,
    catalog_key TEXT,
    name        TEXT NOT NULL,
    category    TEXT NOT NULL DEFAULT 'other',
    amps        REAL NOT NULL CHECK (amps > 0.0 AND amps <= 200.0),
    voltage     INTEGER NOT NULL DEFAULT 120 CHECK (voltage IN (120, 240)),
    quantity    INTEGER NOT NULL DEFAULT 1 CHECK (quantity >= 1 AND quantity <= 99),
    notes       TEXT NOT NULL DEFAULT '',
    created_at  TEXT NOT NULL,
    updated_at  TEXT NOT NULL
);

CREATE INDEX idx_outlet_accessories_fixture_id ON outlet_accessories(fixture_id);
