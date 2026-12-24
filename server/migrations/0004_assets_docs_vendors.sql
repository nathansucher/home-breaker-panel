-- Phase 2: Assets & Appliances, Room Spec Sheets, Vendors, and Document Vault

-- 19. Major home assets & appliances
CREATE TABLE assets (
    id                      TEXT PRIMARY KEY,
    name                    TEXT NOT NULL,
    category                TEXT NOT NULL DEFAULT 'other'
                            CHECK (category IN (
                                'hvac', 'plumbing', 'appliance', 'electrical',
                                'exterior', 'network', 'safety', 'tool', 'other'
                            )),
    status                  TEXT NOT NULL DEFAULT 'active'
                            CHECK (status IN ('active', 'needs_repair', 'retired')),
    manufacturer            TEXT NOT NULL DEFAULT '',
    model_number            TEXT NOT NULL DEFAULT '',
    serial_number           TEXT NOT NULL DEFAULT '',
    purchase_date           TEXT,
    install_date            TEXT,
    purchase_price_cents    INTEGER CHECK (purchase_price_cents IS NULL OR purchase_price_cents >= 0),
    warranty_expires_date   TEXT,
    expected_lifespan_years INTEGER CHECK (expected_lifespan_years IS NULL OR expected_lifespan_years > 0),
    photo_path              TEXT,
    floor_id                TEXT REFERENCES floors(id) ON DELETE SET NULL,
    room_id                 TEXT REFERENCES rooms(id) ON DELETE SET NULL,
    fixture_id              TEXT REFERENCES fixtures(id) ON DELETE SET NULL,
    panel_id                TEXT REFERENCES panels(id) ON DELETE SET NULL,
    notes                   TEXT NOT NULL DEFAULT '',
    created_at              TEXT NOT NULL,
    updated_at              TEXT NOT NULL
);

CREATE INDEX idx_assets_status ON assets(status);
CREATE INDEX idx_assets_warranty ON assets(warranty_expires_date);
CREATE INDEX idx_assets_room_id ON assets(room_id);

-- 20. Room spec sheets (paint colors, flooring, bulbs, filters, etc.)
CREATE TABLE room_specs (
    id                TEXT PRIMARY KEY,
    room_id           TEXT NOT NULL REFERENCES rooms(id) ON DELETE CASCADE,
    spec_type         TEXT NOT NULL DEFAULT 'other'
                      CHECK (spec_type IN (
                          'paint', 'flooring', 'tile', 'lighting',
                          'filter', 'window', 'hardware', 'other'
                      )),
    label             TEXT NOT NULL,
    brand             TEXT NOT NULL DEFAULT '',
    color_name        TEXT NOT NULL DEFAULT '',
    color_hex         TEXT,
    finish_or_sku     TEXT NOT NULL DEFAULT '',
    dimensions_or_qty TEXT NOT NULL DEFAULT '',
    notes             TEXT NOT NULL DEFAULT '',
    created_at        TEXT NOT NULL,
    updated_at        TEXT NOT NULL
);

CREATE INDEX idx_room_specs_room_id ON room_specs(room_id);

-- 21. Contractors & vendors directory
CREATE TABLE vendors (
    id             TEXT PRIMARY KEY,
    name           TEXT NOT NULL,
    trade          TEXT NOT NULL DEFAULT 'other'
                   CHECK (trade IN (
                       'electrical', 'plumbing', 'hvac', 'roofing',
                       'general_contractor', 'landscaping', 'appliance',
                       'handyman', 'inspector', 'other'
                   )),
    phone          TEXT NOT NULL DEFAULT '',
    email          TEXT NOT NULL DEFAULT '',
    website        TEXT NOT NULL DEFAULT '',
    license_number TEXT NOT NULL DEFAULT '',
    notes          TEXT NOT NULL DEFAULT '',
    created_at     TEXT NOT NULL,
    updated_at     TEXT NOT NULL
);

-- 22. Shared document vault (manuals, receipts, warranties, permits, etc.)
CREATE TABLE documents (
    id                TEXT PRIMARY KEY,
    title             TEXT NOT NULL,
    doc_type          TEXT NOT NULL DEFAULT 'other'
                      CHECK (doc_type IN (
                          'manual', 'receipt', 'warranty', 'permit',
                          'inspection', 'insurance', 'quote', 'other'
                      )),
    file_path         TEXT NOT NULL,
    original_filename TEXT NOT NULL DEFAULT '',
    mime_type         TEXT NOT NULL,
    file_size_bytes   INTEGER NOT NULL CHECK (file_size_bytes >= 0),
    asset_id          TEXT REFERENCES assets(id) ON DELETE SET NULL,
    project_id        TEXT REFERENCES projects(id) ON DELETE SET NULL,
    room_id           TEXT REFERENCES rooms(id) ON DELETE SET NULL,
    panel_id          TEXT REFERENCES panels(id) ON DELETE SET NULL,
    vendor_id         TEXT REFERENCES vendors(id) ON DELETE SET NULL,
    notes             TEXT NOT NULL DEFAULT '',
    created_at        TEXT NOT NULL,
    updated_at        TEXT NOT NULL
);

CREATE INDEX idx_documents_asset_id ON documents(asset_id);
CREATE INDEX idx_documents_project_id ON documents(project_id);
CREATE INDEX idx_documents_room_id ON documents(room_id);

-- Optional link from maintenance tasks to a specific home asset
ALTER TABLE maintenance_tasks ADD COLUMN asset_id TEXT REFERENCES assets(id) ON DELETE SET NULL;
CREATE INDEX idx_maintenance_tasks_asset_id ON maintenance_tasks(asset_id);
