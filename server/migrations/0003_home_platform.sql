-- Home Ops platform tables: scheduled maintenance & home improvement projects

-- 13. Scheduled maintenance tasks
CREATE TABLE maintenance_tasks (
    id                   TEXT PRIMARY KEY,
    title                TEXT NOT NULL,
    description          TEXT NOT NULL DEFAULT '',
    category             TEXT NOT NULL DEFAULT 'general'
                         CHECK (category IN (
                             'hvac', 'plumbing', 'electrical', 'exterior',
                             'appliance', 'safety', 'yard', 'general'
                         )),
    priority             TEXT NOT NULL DEFAULT 'normal'
                         CHECK (priority IN ('low', 'normal', 'high')),
    status               TEXT NOT NULL DEFAULT 'active'
                         CHECK (status IN ('active', 'paused', 'archived')),
    schedule_type        TEXT NOT NULL DEFAULT 'interval'
                         CHECK (schedule_type IN ('interval', 'seasonal', 'one_time')),
    interval_value       INTEGER CHECK (interval_value IS NULL OR interval_value > 0),
    interval_unit        TEXT CHECK (interval_unit IS NULL OR interval_unit IN ('days', 'weeks', 'months', 'years')),
    anchor_mode          TEXT NOT NULL DEFAULT 'completion'
                         CHECK (anchor_mode IN ('completion', 'schedule')),
    next_due_date        TEXT,
    last_completed_at    TEXT,
    estimated_minutes    INTEGER CHECK (estimated_minutes IS NULL OR estimated_minutes >= 0),
    estimated_cost_cents INTEGER CHECK (estimated_cost_cents IS NULL OR estimated_cost_cents >= 0),
    consumables_notes    TEXT NOT NULL DEFAULT '',
    floor_id             TEXT REFERENCES floors(id) ON DELETE SET NULL,
    room_id              TEXT REFERENCES rooms(id) ON DELETE SET NULL,
    fixture_id           TEXT REFERENCES fixtures(id) ON DELETE SET NULL,
    panel_id             TEXT REFERENCES panels(id) ON DELETE SET NULL,
    created_at           TEXT NOT NULL,
    updated_at           TEXT NOT NULL
);

CREATE INDEX idx_maintenance_tasks_status_due ON maintenance_tasks(status, next_due_date);
CREATE INDEX idx_maintenance_tasks_room_id ON maintenance_tasks(room_id);
CREATE INDEX idx_maintenance_tasks_panel_id ON maintenance_tasks(panel_id);

-- 14. Maintenance completion logs
CREATE TABLE maintenance_logs (
    id                TEXT PRIMARY KEY,
    task_id           TEXT NOT NULL REFERENCES maintenance_tasks(id) ON DELETE CASCADE,
    completed_at      TEXT NOT NULL,
    performed_by      TEXT NOT NULL DEFAULT '',
    actual_cost_cents INTEGER CHECK (actual_cost_cents IS NULL OR actual_cost_cents >= 0),
    duration_minutes  INTEGER CHECK (duration_minutes IS NULL OR duration_minutes >= 0),
    notes             TEXT NOT NULL DEFAULT '',
    photo_path        TEXT,
    created_at        TEXT NOT NULL
);

CREATE INDEX idx_maintenance_logs_task_id ON maintenance_logs(task_id, completed_at DESC);

-- 15. Home improvement projects
CREATE TABLE projects (
    id                 TEXT PRIMARY KEY,
    title              TEXT NOT NULL,
    description        TEXT NOT NULL DEFAULT '',
    category           TEXT NOT NULL DEFAULT 'general'
                       CHECK (category IN (
                           'remodel', 'electrical', 'plumbing', 'hvac',
                           'exterior', 'landscaping', 'repair', 'upgrade', 'general'
                       )),
    status             TEXT NOT NULL DEFAULT 'idea'
                       CHECK (status IN ('idea', 'planning', 'in_progress', 'on_hold', 'completed', 'cancelled')),
    priority           TEXT NOT NULL DEFAULT 'normal'
                       CHECK (priority IN ('low', 'normal', 'high')),
    budget_cents       INTEGER CHECK (budget_cents IS NULL OR budget_cents >= 0),
    target_start_date  TEXT,
    target_end_date    TEXT,
    completed_at       TEXT,
    contractor_name    TEXT NOT NULL DEFAULT '',
    contractor_contact TEXT NOT NULL DEFAULT '',
    permit_number      TEXT NOT NULL DEFAULT '',
    permit_status      TEXT NOT NULL DEFAULT 'none'
                       CHECK (permit_status IN ('none', 'required', 'applied', 'approved', 'inspected')),
    floor_id           TEXT REFERENCES floors(id) ON DELETE SET NULL,
    room_id            TEXT REFERENCES rooms(id) ON DELETE SET NULL,
    panel_upgrade_id   TEXT REFERENCES panel_upgrades(id) ON DELETE SET NULL,
    notes              TEXT NOT NULL DEFAULT '',
    created_at         TEXT NOT NULL,
    updated_at         TEXT NOT NULL
);

CREATE INDEX idx_projects_status ON projects(status);

-- 16. Project tasks / checklist items
CREATE TABLE project_tasks (
    id           TEXT PRIMARY KEY,
    project_id   TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
    phase        TEXT NOT NULL DEFAULT '',
    title        TEXT NOT NULL,
    is_completed INTEGER NOT NULL DEFAULT 0 CHECK (is_completed IN (0, 1)),
    due_date     TEXT,
    completed_at TEXT,
    sort_order   INTEGER NOT NULL DEFAULT 0,
    notes        TEXT NOT NULL DEFAULT '',
    created_at   TEXT NOT NULL,
    updated_at   TEXT NOT NULL
);

CREATE INDEX idx_project_tasks_project_id ON project_tasks(project_id, sort_order);

-- 17. Project expenses & quotes
CREATE TABLE project_expenses (
    id            TEXT PRIMARY KEY,
    project_id    TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
    title         TEXT NOT NULL,
    expense_type  TEXT NOT NULL DEFAULT 'materials'
                  CHECK (expense_type IN ('materials', 'labor', 'permit', 'tool', 'quote', 'other')),
    amount_cents  INTEGER NOT NULL CHECK (amount_cents >= 0),
    vendor        TEXT NOT NULL DEFAULT '',
    incurred_date TEXT,
    status        TEXT NOT NULL DEFAULT 'purchased'
                  CHECK (status IN ('planned', 'ordered', 'purchased', 'quoted')),
    notes         TEXT NOT NULL DEFAULT '',
    created_at    TEXT NOT NULL,
    updated_at    TEXT NOT NULL
);

CREATE INDEX idx_project_expenses_project_id ON project_expenses(project_id);

-- 18. Project photos (before, during, in-wall, after, receipts)
CREATE TABLE project_photos (
    id         TEXT PRIMARY KEY,
    project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
    stage      TEXT NOT NULL DEFAULT 'during'
               CHECK (stage IN ('before', 'during', 'in_wall', 'after', 'receipt')),
    caption    TEXT NOT NULL DEFAULT '',
    file_path  TEXT NOT NULL,
    taken_at   TEXT,
    created_at TEXT NOT NULL
);

CREATE INDEX idx_project_photos_project_id ON project_photos(project_id);
