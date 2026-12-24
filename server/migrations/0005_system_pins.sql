-- Phase 3: Multi-layer house map pins (Plumbing, HVAC & Gas, Network, Safety)

-- 23. Non-electrical system & emergency shutoff pins on floor plans
CREATE TABLE system_pins (
    id                   TEXT PRIMARY KEY,
    floor_id             TEXT NOT NULL REFERENCES floors(id) ON DELETE CASCADE,
    room_id              TEXT REFERENCES rooms(id) ON DELETE SET NULL,
    asset_id             TEXT REFERENCES assets(id) ON DELETE SET NULL,
    system_layer         TEXT NOT NULL
                         CHECK (system_layer IN ('plumbing', 'hvac', 'network', 'safety')),
    pin_type             TEXT NOT NULL
                         CHECK (pin_type IN (
                             'water_shutoff', 'water_valve', 'water_heater', 'sump_pump',
                             'hose_bib', 'cleanout',
                             'gas_shutoff', 'furnace', 'ac_condenser', 'thermostat', 'air_return',
                             'network_rack', 'access_point', 'ethernet_drop', 'camera', 'fiber_coax_entry',
                             'fire_extinguisher', 'first_aid', 'radon_fan', 'egress',
                             'other'
                         )),
    name                 TEXT NOT NULL,
    x                    REAL NOT NULL,
    y                    REAL NOT NULL,
    is_emergency_shutoff INTEGER NOT NULL DEFAULT 0 CHECK (is_emergency_shutoff IN (0, 1)),
    photo_path           TEXT,
    notes                TEXT NOT NULL DEFAULT '',
    created_at           TEXT NOT NULL,
    updated_at           TEXT NOT NULL
);

CREATE INDEX idx_system_pins_floor_id ON system_pins(floor_id);
CREATE INDEX idx_system_pins_shutoff ON system_pins(is_emergency_shutoff);
