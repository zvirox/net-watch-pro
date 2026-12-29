-- Migration 0007: per-app custom budget overrides (DATABASE.md §2.9, PRD S10).
-- Absent row = fall back to uniform settings `budget_per_app_{daily,monthly}_mb`.
-- Limit of 0 explicitly disables that period's override for the app.

CREATE TABLE app_budgets (
    app_id INTEGER PRIMARY KEY REFERENCES apps(id) ON DELETE CASCADE,
    daily_limit_mb INTEGER NOT NULL DEFAULT 0 CHECK (daily_limit_mb >= 0),
    monthly_limit_mb INTEGER NOT NULL DEFAULT 0 CHECK (monthly_limit_mb >= 0),
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL
);

CREATE TRIGGER app_budgets_set_created_at
AFTER INSERT ON app_budgets
BEGIN
    UPDATE app_budgets SET created_at = strftime('%s','now')
    WHERE app_id = NEW.app_id;
END;

CREATE TRIGGER app_budgets_set_updated_at
AFTER UPDATE ON app_budgets
BEGIN
    UPDATE app_budgets SET updated_at = strftime('%s','now')
    WHERE app_id = NEW.app_id AND updated_at = OLD.updated_at;
END;

INSERT INTO schema_migrations (version, name, applied_at, created_at, updated_at)
VALUES (7, 'app_budgets', strftime('%s','now'), strftime('%s','now'), strftime('%s','now'));
