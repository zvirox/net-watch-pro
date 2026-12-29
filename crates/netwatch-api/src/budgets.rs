//! Budget state for U1 (API.md §2.5 additive `budgets` field, PRD §6.1 #8).
//!
//! Totals are metered-aware (D6a): when at least one interface is marked
//! metered, only those counters count against a budget. With no metered
//! interface configured, the full interface total is used (honest fallback).
//! The threshold math itself lives in `netwatch_core::budgets`.

use serde::{Deserialize, Serialize};
use sqlx::{Row, SqlitePool};

use netwatch_core::budgets::{BudgetLevel, evaluate};

use crate::calendar::Period;
use crate::error::ApiError;

const MB: i64 = 1024 * 1024;
/// Bound the per-app arrays so U1 stays a small envelope.
const MAX_PER_APP: i64 = 10;

/// One evaluated budget (DESIGN.md §7.14 usage bar).
#[derive(Debug, Serialize, PartialEq, Eq)]
pub struct BudgetState {
    /// Metered-only bytes consumed in the period.
    pub used_bytes: i64,
    /// Configured ceiling in bytes (0 when disabled).
    pub limit_bytes: i64,
    /// `ok | warning | breach`.
    pub level: &'static str,
}

/// Per-app variant of [`BudgetState`].
#[derive(Debug, Serialize, PartialEq, Eq)]
pub struct AppBudgetState {
    /// App registry id.
    pub app_id: i64,
    /// Display name.
    pub name: String,
    /// Bytes consumed in the period.
    pub used_bytes: i64,
    /// Configured ceiling in bytes (0 when disabled).
    pub limit_bytes: i64,
    /// `ok | warning | breach`.
    pub level: &'static str,
}

/// All budget states attached to U1.
#[derive(Debug, Serialize, PartialEq, Eq)]
pub struct Budgets {
    /// Current-day total against its budget.
    pub total_daily: BudgetState,
    /// Current billing-cycle total against its budget.
    pub total_monthly: BudgetState,
    /// Per-app daily budgets (top talkers).
    pub per_app_daily: Vec<AppBudgetState>,
    /// Per-app monthly budgets (top talkers).
    pub per_app_monthly: Vec<AppBudgetState>,
}

/// Per-app custom budget override row (`app_budgets`, migration `0007`).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct AppBudgetOverride {
    /// App registry id.
    pub app_id: i64,
    /// Custom daily limit in MiB (0 = disabled).
    pub daily_limit_mb: i64,
    /// Custom monthly/cycle limit in MiB (0 = disabled).
    pub monthly_limit_mb: i64,
}

/// Request body for `PUT /api/v1/apps/{id}/budget`.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AppBudgetInput {
    /// Custom daily limit in MiB (`0..=10_000_000`).
    pub daily_limit_mb: i64,
    /// Custom monthly/cycle limit in MiB (`0..=10_000_000`).
    pub monthly_limit_mb: i64,
}

const MAX_BUDGET_MB: i64 = 10_000_000;

/// Fetch an app's custom budget override, if configured (`A5`).
///
/// # Errors
///
/// Returns `NOT_FOUND` if the app does not exist or `DB_ERROR` on SQLite errors.
pub async fn get_app_budget(
    pool: &SqlitePool,
    app_id: i64,
) -> Result<Option<AppBudgetOverride>, ApiError> {
    ensure_app_exists(pool, app_id).await?;
    let row = sqlx::query(
        "SELECT app_id, daily_limit_mb, monthly_limit_mb
           FROM app_budgets WHERE app_id = ?1",
    )
    .bind(app_id)
    .fetch_optional(pool)
    .await
    .map_err(crate::history::db_error)?;
    Ok(row.map(|r| AppBudgetOverride {
        app_id: r.get("app_id"),
        daily_limit_mb: r.get("daily_limit_mb"),
        monthly_limit_mb: r.get("monthly_limit_mb"),
    }))
}

/// Create or update an app's custom budget override (`A5`).
///
/// # Errors
///
/// Returns `NOT_FOUND` for unknown app ids, `QUERY_INVALID` for out-of-range
/// limits or malformed JSON, and `DB_ERROR` on SQLite failures.
pub async fn set_app_budget(
    pool: &SqlitePool,
    app_id: i64,
    body: &[u8],
) -> Result<AppBudgetOverride, ApiError> {
    ensure_app_exists(pool, app_id).await?;
    let input: AppBudgetInput = serde_json::from_slice(body)
        .map_err(|_| ApiError::query_invalid("Invalid app budget payload"))?;
    if !(0..=MAX_BUDGET_MB).contains(&input.daily_limit_mb)
        || !(0..=MAX_BUDGET_MB).contains(&input.monthly_limit_mb)
    {
        return Err(ApiError::query_invalid(
            "Budget limits must be between 0 and 10000000 MiB",
        ));
    }
    sqlx::query(
        "INSERT INTO app_budgets (app_id, daily_limit_mb, monthly_limit_mb, created_at, updated_at)
         VALUES (?1, ?2, ?3, strftime('%s','now'), strftime('%s','now'))
         ON CONFLICT(app_id) DO UPDATE SET
            daily_limit_mb = excluded.daily_limit_mb,
            monthly_limit_mb = excluded.monthly_limit_mb,
            updated_at = strftime('%s','now')",
    )
    .bind(app_id)
    .bind(input.daily_limit_mb)
    .bind(input.monthly_limit_mb)
    .execute(pool)
    .await
    .map_err(crate::history::db_error)?;
    Ok(AppBudgetOverride {
        app_id,
        daily_limit_mb: input.daily_limit_mb,
        monthly_limit_mb: input.monthly_limit_mb,
    })
}

/// Delete an app's custom budget override so it falls back to uniform settings.
///
/// # Errors
///
/// Returns `NOT_FOUND` if the app does not exist or `DB_ERROR` on SQLite errors.
pub async fn delete_app_budget(pool: &SqlitePool, app_id: i64) -> Result<(), ApiError> {
    ensure_app_exists(pool, app_id).await?;
    sqlx::query("DELETE FROM app_budgets WHERE app_id = ?1")
        .bind(app_id)
        .execute(pool)
        .await
        .map_err(crate::history::db_error)?;
    Ok(())
}

async fn ensure_app_exists(pool: &SqlitePool, app_id: i64) -> Result<(), ApiError> {
    let exists: bool = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM apps WHERE id = ?1)")
        .bind(app_id)
        .fetch_one(pool)
        .await
        .map_err(crate::history::db_error)?;
    if !exists {
        return Err(ApiError::not_found());
    }
    Ok(())
}

/// Compute all budget states for the two current periods.
///
/// # Errors
///
/// Propagates SQLite failures (`DB_ERROR`).
pub async fn compute(
    pool: &SqlitePool,
    today: Period,
    month: Period,
    today_total: i64,
    month_total: i64,
) -> Result<Budgets, ApiError> {
    let warn = read_mb(pool, "budget_warn_pct", 80).await?;
    let warn_pct = u8::try_from(warn.clamp(1, 100)).unwrap_or(80);
    let metered = has_metered_interface(pool).await?;
    let today_used = if metered {
        metered_total(pool, today).await?
    } else {
        today_total
    };
    let month_used = if metered {
        metered_total(pool, month).await?
    } else {
        month_total
    };

    let daily_limit = read_mb(pool, "budget_total_daily_mb", 0).await? * MB;
    let monthly_limit = read_mb(pool, "budget_total_monthly_mb", 0).await? * MB;
    let app_daily_limit = read_mb(pool, "budget_per_app_daily_mb", 0).await? * MB;
    let app_monthly_limit = read_mb(pool, "budget_per_app_monthly_mb", 0).await? * MB;

    Ok(Budgets {
        total_daily: state(today_used, daily_limit, warn_pct),
        total_monthly: state(month_used, monthly_limit, warn_pct),
        per_app_daily: app_states(pool, today, app_daily_limit, warn_pct, true).await?,
        per_app_monthly: app_states(pool, month, app_monthly_limit, warn_pct, false).await?,
    })
}

fn state(used: i64, limit: i64, warn_pct: u8) -> BudgetState {
    let level = evaluate(
        u64::try_from(used.max(0)).unwrap_or(0),
        u64::try_from(limit.max(0)).unwrap_or(0),
        warn_pct,
    );
    BudgetState {
        used_bytes: used,
        limit_bytes: limit,
        level: level_str(level),
    }
}

fn level_str(level: BudgetLevel) -> &'static str {
    match level {
        BudgetLevel::Ok => "ok",
        BudgetLevel::Warning => "warning",
        BudgetLevel::Breach => "breach",
    }
}

async fn read_mb(pool: &SqlitePool, key: &str, default: i64) -> Result<i64, ApiError> {
    let raw: Option<String> = sqlx::query_scalar("SELECT value FROM settings WHERE key = ?1")
        .bind(key)
        .fetch_optional(pool)
        .await
        .map_err(crate::history::db_error)?;
    Ok(raw.and_then(|value| value.parse().ok()).unwrap_or(default))
}

async fn has_metered_interface(pool: &SqlitePool) -> Result<bool, ApiError> {
    let found: bool =
        sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM interfaces WHERE is_metered = 1)")
            .fetch_one(pool)
            .await
            .map_err(crate::history::db_error)?;
    Ok(found)
}

async fn metered_total(pool: &SqlitePool, period: Period) -> Result<i64, ApiError> {
    // PRD R6: avoid double-counting metered tunnel (`tun`) links when a
    // non-excluded physical interface also moved bytes in the window.
    let total: i64 = sqlx::query_scalar(
        "SELECT COALESCE(SUM(c.rx_bytes + c.tx_bytes), 0)
           FROM usage_interface_15m c
           JOIN interfaces i ON i.id = c.interface_id
          WHERE c.bucket_start >= ?1 AND c.bucket_start < ?2
            AND i.is_metered = 1 AND i.is_excluded = 0
            AND (
              i.kind != 'tun'
              OR NOT EXISTS (
                SELECT 1
                  FROM usage_interface_15m pc
                  JOIN interfaces pi ON pi.id = pc.interface_id
                 WHERE pc.bucket_start >= ?1 AND pc.bucket_start < ?2
                   AND pi.is_metered = 1 AND pi.is_excluded = 0
                   AND pi.kind IN ('ethernet', 'wifi')
                   AND (pc.rx_bytes + pc.tx_bytes) > 0
              )
            )",
    )
    .bind(period.start)
    .bind(period.end)
    .fetch_one(pool)
    .await
    .map_err(crate::history::db_error)?;
    Ok(total)
}

async fn app_states(
    pool: &SqlitePool,
    period: Period,
    default_limit: i64,
    warn_pct: u8,
    daily: bool,
) -> Result<Vec<AppBudgetState>, ApiError> {
    let custom_col = if daily {
        "b.daily_limit_mb"
    } else {
        "b.monthly_limit_mb"
    };
    let sql = format!(
        "SELECT a.id, a.name, COALESCE(SUM(r.bytes_up + r.bytes_down), 0) AS used,
                {custom_col} AS custom_mb
           FROM apps a
           LEFT JOIN usage_rollup_15m r
             ON r.app_id = a.id AND r.bucket_start >= ?1 AND r.bucket_start < ?2
           LEFT JOIN app_budgets b ON b.app_id = a.id
          WHERE a.deleted_at IS NULL AND (r.app_id IS NOT NULL OR b.app_id IS NOT NULL)
          GROUP BY a.id, a.name, {custom_col}
          ORDER BY (b.app_id IS NOT NULL) DESC, used DESC
          LIMIT ?3"
    );
    let rows = sqlx::query(&sql)
        .bind(period.start)
        .bind(period.end)
        .bind(MAX_PER_APP)
        .fetch_all(pool)
        .await
        .map_err(crate::history::db_error)?;
    Ok(rows
        .iter()
        .map(|row| {
            let used: i64 = row.get("used");
            let custom_mb: Option<i64> = row.get("custom_mb");
            let limit = custom_mb.map_or(default_limit, |mb| mb * MB);
            let level = evaluate(
                u64::try_from(used.max(0)).unwrap_or(0),
                u64::try_from(limit.max(0)).unwrap_or(0),
                warn_pct,
            );
            AppBudgetState {
                app_id: row.get("id"),
                name: row.get("name"),
                used_bytes: used,
                limit_bytes: limit,
                level: level_str(level),
            }
        })
        .collect())
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)] // tests

    use super::*;
    use sqlx::sqlite::{SqliteConnectOptions, SqlitePoolOptions};

    #[test]
    fn budget_state_maps_levels() {
        assert_eq!(state(10, 0, 80).level, "ok");
        assert_eq!(state(80, 100, 80).level, "warning");
        assert_eq!(state(100, 100, 80).level, "breach");
    }

    async fn budget_pool() -> SqlitePool {
        let pool = SqlitePoolOptions::new()
            .max_connections(1)
            .connect_with(SqliteConnectOptions::new().in_memory(true))
            .await
            .unwrap();
        for stmt in [
            "CREATE TABLE settings (key TEXT PRIMARY KEY, value TEXT NOT NULL)",
            "CREATE TABLE interfaces (id INTEGER PRIMARY KEY, name TEXT, kind TEXT, is_metered INTEGER, is_excluded INTEGER)",
            "CREATE TABLE usage_interface_15m (interface_id INTEGER, bucket_start INTEGER, rx_bytes INTEGER, tx_bytes INTEGER)",
            "CREATE TABLE apps (id INTEGER PRIMARY KEY, name TEXT, deleted_at INTEGER)",
            "CREATE TABLE usage_rollup_15m (app_id INTEGER, bucket_start INTEGER, bytes_up INTEGER, bytes_down INTEGER)",
            "CREATE TABLE app_budgets (app_id INTEGER PRIMARY KEY, daily_limit_mb INTEGER NOT NULL, monthly_limit_mb INTEGER NOT NULL, created_at INTEGER DEFAULT 0, updated_at INTEGER DEFAULT 0)",
        ] {
            sqlx::query(stmt).execute(&pool).await.unwrap();
        }
        pool
    }

    #[tokio::test]
    async fn custom_app_budget_overrides_uniform_setting_and_reverts_on_delete() {
        let pool = budget_pool().await;
        sqlx::query("INSERT INTO settings (key, value) VALUES ('budget_per_app_daily_mb', '100')")
            .execute(&pool)
            .await
            .unwrap();
        sqlx::query("INSERT INTO apps (id, name, deleted_at) VALUES (1, 'Browser', NULL)")
            .execute(&pool)
            .await
            .unwrap();
        sqlx::query(
            "INSERT INTO usage_rollup_15m (app_id, bucket_start, bytes_up, bytes_down) VALUES (1, 100, 0, ?1)",
        )
        .bind(60 * MB)
        .execute(&pool)
        .await
        .unwrap();

        let p = Period {
            start: 0,
            end: 1000,
        };
        let before = compute(&pool, p, p, 60 * MB, 60 * MB).await.unwrap();
        assert_eq!(before.per_app_daily[0].limit_bytes, 100 * MB);
        assert_eq!(before.per_app_daily[0].level, "ok");

        set_app_budget(&pool, 1, br#"{"daily_limit_mb":50,"monthly_limit_mb":500}"#)
            .await
            .unwrap();
        let overridden = compute(&pool, p, p, 60 * MB, 60 * MB).await.unwrap();
        assert_eq!(overridden.per_app_daily[0].limit_bytes, 50 * MB);
        assert_eq!(overridden.per_app_daily[0].level, "breach");
        assert_eq!(
            get_app_budget(&pool, 1)
                .await
                .unwrap()
                .unwrap()
                .monthly_limit_mb,
            500
        );

        delete_app_budget(&pool, 1).await.unwrap();
        assert!(get_app_budget(&pool, 1).await.unwrap().is_none());
        let reverted = compute(&pool, p, p, 60 * MB, 60 * MB).await.unwrap();
        assert_eq!(reverted.per_app_daily[0].limit_bytes, 100 * MB);
        assert_eq!(reverted.per_app_daily[0].level, "ok");
    }

    #[tokio::test]
    async fn metered_total_deduplicates_tunnel_when_physical_link_is_active() {
        let pool = budget_pool().await;
        sqlx::query(
            "INSERT INTO interfaces (id, name, kind, is_metered, is_excluded) VALUES
                (1, 'wlan0', 'wifi', 1, 0),
                (2, 'wg0', 'tun', 1, 0)",
        )
        .execute(&pool)
        .await
        .unwrap();
        sqlx::query(
            "INSERT INTO usage_interface_15m (interface_id, bucket_start, rx_bytes, tx_bytes) VALUES
                (1, 100, 1000, 200),
                (2, 100, 950, 190)",
        )
        .execute(&pool)
        .await
        .unwrap();

        let total = metered_total(
            &pool,
            Period {
                start: 0,
                end: 1000,
            },
        )
        .await
        .unwrap();
        assert_eq!(total, 1200, "wg0 must not double-count wlan0");
    }
}
