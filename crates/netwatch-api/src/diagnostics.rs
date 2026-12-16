//! S3 `GET /diagnostics` and S4 `GET /events` (API.md §2.1).
//!
//! One payload for the Diagnostics screen: health checks, a short journal
//! excerpt from `daemon_events`, DB metadata, and the plain-language `health`
//! block (P10-T.4). Checks the local API process cannot honestly perform
//! (service-unit state, kernel compatibility) are reported as `skip` with a
//! `detail` — never guessed.

use serde::Serialize;
use sqlx::{Row, SqlitePool};

use crate::error::ApiError;
use netwatch_common::EbpfState;

/// One health check row (API.md S3).
#[derive(Debug, Serialize, PartialEq, Eq)]
pub struct Check {
    /// Stable check name (`service_unit`, `kernel`, `ebpf_attach`, `database`).
    pub name: &'static str,
    /// `pass` | `fail` | `skip`.
    pub result: &'static str,
    /// Human-readable context; required for `skip`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
    /// Optional self-help reference for a failed check.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub guidance_url: Option<&'static str>,
}

/// One journal excerpt row (API.md S3).
#[derive(Debug, Serialize, PartialEq, Eq)]
pub struct JournalRow {
    /// Epoch second of the event.
    pub occurred_at: i64,
    /// `info` / `warn` / `error`.
    pub level: String,
    /// Stable event code.
    pub code: String,
    /// Human-readable message.
    pub message: String,
}

/// DB metadata for the modal (API.md S3).
#[derive(Debug, Serialize, PartialEq, Eq)]
pub struct DiagnosticsData {
    /// `page_count * page_size` from SQLite.
    pub db_size_bytes: i64,
    /// Configured retention in days.
    pub retention_days: i64,
}

/// Collector health in plain language (P10-T.4, API.md S3 `health.collector`).
///
/// Every field is derived from a fact the API process can observe: the
/// published `ebpf` state and the attach type the collector actually uses.
/// Nothing here is a guess about the kernel.
#[derive(Debug, Serialize, PartialEq, Eq)]
pub struct CollectorHealth {
    /// Mirrors S2 `ebpf`: `attached|failed|unsupported|unattached|no_collector`.
    pub state: String,
    /// `cgroup_skb` while a collector is attached (the measured attach type:
    /// `cgroup_skb` ingress/egress at the cgroup v2 root), else `none`.
    pub attach_mode: String,
    /// One-line plain-language meaning of the state.
    pub summary: String,
    /// Plain-language next steps; empty when the collector is healthy.
    pub remediation: Vec<String>,
}

/// Permission diagnostics in plain language (P10-T.4, API.md S3
/// `health.permissions`).
#[derive(Debug, Serialize, PartialEq, Eq)]
pub struct PermissionHealth {
    /// Always `enforcing`: the socket checks `SO_PEERCRED` on every connect.
    pub socket_peer_credential: String,
    /// Peer-credential rejections since the API started.
    pub rejected_connects: u64,
    /// `ok` (attach succeeded), `missing` (attach failed), `unknown` (no
    /// collector running, so privileges were never exercised).
    pub collector_privileges: String,
    /// One-line plain-language meaning.
    pub summary: String,
    /// Plain-language next steps; empty when nothing needs fixing.
    pub remediation: Vec<String>,
}

/// The additive `health` block of S3 (P10-T.4).
#[derive(Debug, Serialize, PartialEq, Eq)]
pub struct HealthReport {
    /// Collector state, attach mode and remediation.
    pub collector: CollectorHealth,
    /// Socket authorization and capability diagnostics.
    pub permissions: PermissionHealth,
}

/// Full S3 response.
#[derive(Debug, Serialize, PartialEq, Eq)]
pub struct DiagnosticsResponse {
    /// Health checks rendered as ✓ / ✗ / — in the modal.
    pub checks: Vec<Check>,
    /// Newest 40 `daemon_events` rows.
    pub journal_excerpt: Vec<JournalRow>,
    /// Database metadata.
    pub data: DiagnosticsData,
    /// Connection rejection statistics (Task 2).
    pub rejected_connections: crate::peer::RejectedConnections,
    /// Plain-language health for the Monitoring Health screen (P10-T.4).
    pub health: HealthReport,
}

/// One S4 row.
#[derive(Debug, Serialize, PartialEq, Eq)]
pub struct EventRow {
    /// Stable event id (keyset cursor).
    pub id: i64,
    /// Epoch second of the event.
    pub occurred_at: i64,
    /// `info` / `warn` / `error`.
    pub level: String,
    /// Stable event code.
    pub code: String,
    /// Human-readable message.
    pub message: String,
    /// Optional structured context as JSON text.
    pub detail_json: Option<String>,
}

/// S4 paginated envelope.
#[derive(Debug, Serialize, PartialEq, Eq)]
pub struct EventsEnvelope {
    /// Page rows, newest first.
    pub data: Vec<EventRow>,
    /// Opaque cursor for the next page.
    pub next_cursor: Option<String>,
    /// Whether more rows exist.
    pub has_more: bool,
}

fn skip(name: &'static str, detail: &str) -> Check {
    Check {
        name,
        result: "skip",
        detail: Some(detail.to_string()),
        guidance_url: None,
    }
}

/// Build the plain-language `health` block from observable facts only.
///
/// `ebpf` is the published collector state and `rejected` the peer-credential
/// rejection count. Nothing is inferred about the kernel beyond what those two
/// values already state (ARCHITECTURE.md §7.1 honest-status principle).
#[must_use]
pub fn health_report(ebpf: EbpfState, rejected: u64) -> HealthReport {
    let (collector, collector_privileges) = match ebpf {
        EbpfState::Attached => (
            CollectorHealth {
                state: "attached".to_string(),
                attach_mode: "cgroup_skb".to_string(),
                summary: "Per-app attribution is running: the cgroup_skb ingress and egress \
                          programs are attached at the cgroup v2 root."
                    .to_string(),
                remediation: Vec::new(),
            },
            "ok",
        ),
        EbpfState::Failed => (
            CollectorHealth {
                state: "failed".to_string(),
                attach_mode: "none".to_string(),
                summary: "The kernel refused to load or attach the eBPF programs, so per-app \
                          rates and connection rows are unavailable. Live PC speed and interface \
                          totals still work."
                    .to_string(),
                remediation: vec![
                    "Confirm the daemon unit keeps CAP_BPF, CAP_PERFMON and CAP_NET_ADMIN \
                     (packaging/systemd/netwatchd.service)."
                        .to_string(),
                    "Read the exact loader error: journalctl -u netwatchd -n 100".to_string(),
                    "Confirm the kernel exposes BTF and cgroup v2: ls /sys/kernel/btf/vmlinux \
                     and stat -f /sys/fs/cgroup"
                        .to_string(),
                    "Restart the daemon after fixing: sudo systemctl restart netwatchd"
                        .to_string(),
                ],
            },
            "missing",
        ),
        EbpfState::Unsupported => (
            CollectorHealth {
                state: "unsupported".to_string(),
                attach_mode: "none".to_string(),
                summary: "This kernel does not provide what the eBPF collector needs (BTF and \
                          cgroup v2). PC speed and interface totals still work."
                    .to_string(),
                remediation: vec![
                    "Boot a kernel built with CONFIG_DEBUG_INFO_BTF and cgroup v2 (unified \
                     hierarchy), then restart netwatchd."
                        .to_string(),
                    "Check the current kernel: uname -r".to_string(),
                ],
            },
            "unknown",
        ),
        EbpfState::NoCollector => (
            CollectorHealth {
                state: "no_collector".to_string(),
                attach_mode: "none".to_string(),
                summary: "No eBPF collector is running. Live PC speed and interface totals still \
                          work; per-app attribution is off."
                    .to_string(),
                remediation: vec![
                    "If NETWATCH_DISABLE_EBPF is set in the service environment, remove it and \
                     restart netwatchd."
                        .to_string(),
                    "Development builds with no embedded object need `cargo run -p xtask -- bpf` \
                     before building netwatchd."
                        .to_string(),
                    "Check the daemon log: journalctl -u netwatchd -n 100".to_string(),
                ],
            },
            "unknown",
        ),
        EbpfState::Unattached => (
            CollectorHealth {
                state: "unattached".to_string(),
                attach_mode: "none".to_string(),
                summary: "The daemon has not attempted to attach the collector yet (starting \
                          up)."
                    .to_string(),
                remediation: vec![
                    "If this state persists, restart the daemon: sudo systemctl restart netwatchd"
                        .to_string(),
                ],
            },
            "unknown",
        ),
    };

    let mut remediation = Vec::new();
    let summary = match collector_privileges {
        "ok" => "Socket access is enforced by peer credentials (SO_PEERCRED) against the \
                 allowed-UID list. The collector attached, so its bounded capabilities were \
                 present."
            .to_string(),
        "missing" => "Socket access is enforced. The collector failed to attach, which is the \
                      symptom of a missing capability or a kernel restriction."
            .to_string(),
        _ => "Socket access is enforced. No collector is running, so its privileges were never \
              exercised."
            .to_string(),
    };
    if collector_privileges == "missing" {
        remediation.push(
            "Check the unit's capability set: systemctl show netwatchd -p CapabilityBoundingSet"
                .to_string(),
        );
        remediation.push(
            "Capability drops and sandbox denials are logged by the kernel: journalctl -u \
             netwatchd -n 100"
                .to_string(),
        );
    }
    if rejected > 0 {
        remediation.push(
            "A local process was refused by the UID allowlist. Add its numeric UID to \
             /etc/netwatch-pro/allowed-uids (one per line) and reconnect."
                .to_string(),
        );
    }

    HealthReport {
        collector,
        permissions: PermissionHealth {
            socket_peer_credential: "enforcing".to_string(),
            rejected_connects: rejected,
            collector_privileges: collector_privileges.to_string(),
            summary,
            remediation,
        },
    }
}

/// Build the S3 payload from live status plus the diagnostics DB.
///
/// # Errors
///
/// `DB_ERROR` if the journal or DB metadata cannot be read.
pub async fn diagnostics(
    pool: &SqlitePool,
    ebpf: EbpfState,
    stats: &crate::peer::PeerStats,
) -> Result<DiagnosticsResponse, ApiError> {
    let ebpf_check = match ebpf {
        EbpfState::Attached => Check {
            name: "ebpf_attach",
            result: "pass",
            detail: None,
            guidance_url: None,
        },
        EbpfState::Failed | EbpfState::Unsupported => Check {
            name: "ebpf_attach",
            result: "fail",
            detail: None,
            guidance_url: Some("docs:kernel-btf"),
        },
        EbpfState::Unattached | EbpfState::NoCollector => skip(
            "ebpf_attach",
            "no collector attached — PC rate sampling still works (degraded mode)",
        ),
    };

    // Acquire a transaction via pool.begin() and immediately roll it back;
    // this tests writability without mutating rows and ensures the connection
    // is safely returned to the pool without an uncommitted transaction.
    let database = match pool.begin().await {
        Ok(tx) => {
            let _ = tx.rollback().await;
            Check {
                name: "database",
                result: "pass",
                detail: None,
                guidance_url: None,
            }
        }
        Err(err) => Check {
            name: "database",
            result: "fail",
            detail: Some(format!("write probe failed: {err}")),
            guidance_url: None,
        },
    };

    let page_count: i64 = sqlx::query_scalar("PRAGMA page_count")
        .fetch_one(pool)
        .await
        .map_err(crate::history::db_error)?;
    let page_size: i64 = sqlx::query_scalar("PRAGMA page_size")
        .fetch_one(pool)
        .await
        .map_err(crate::history::db_error)?;
    let retention_days = crate::usage::setting(pool, "retention_days", "90")
        .await?
        .parse::<i64>()
        .unwrap_or(90);

    let rows = sqlx::query(
        "SELECT occurred_at, level, code, message
           FROM daemon_events ORDER BY occurred_at DESC, id DESC LIMIT 40",
    )
    .fetch_all(pool)
    .await
    .map_err(crate::history::db_error)?;
    let journal_excerpt = rows
        .iter()
        .map(|row| {
            Ok(JournalRow {
                occurred_at: row
                    .try_get("occurred_at")
                    .map_err(crate::history::db_error)?,
                level: row.try_get("level").map_err(crate::history::db_error)?,
                code: row.try_get("code").map_err(crate::history::db_error)?,
                message: row.try_get("message").map_err(crate::history::db_error)?,
            })
        })
        .collect::<Result<Vec<_>, ApiError>>()?;

    let rejected_connections = stats.snapshot();
    let health = health_report(ebpf, rejected_connections.count);

    Ok(DiagnosticsResponse {
        checks: vec![
            skip(
                "service_unit",
                "service-unit state is not observable from the local API process",
            ),
            skip(
                "kernel",
                "kernel/BTF compatibility is not observable from the local API process",
            ),
            ebpf_check,
            database,
        ],
        journal_excerpt,
        data: DiagnosticsData {
            db_size_bytes: page_count.saturating_mul(page_size),
            retention_days,
        },
        rejected_connections,
        health,
    })
}

/// Build the S4 page from `daemon_events` (newest first, keyset by id).
///
/// # Errors
///
/// `QUERY_INVALID` for bad parameters; `DB_ERROR` if the query fails.
pub async fn events(
    pool: &SqlitePool,
    raw_query: Option<&str>,
) -> Result<EventsEnvelope, ApiError> {
    let mut limit = 40_i64;
    let mut cursor: Option<i64> = None;
    let mut level: Option<String> = None;
    let mut code: Option<String> = None;
    for (key, value) in crate::history::parse_query_params(raw_query.unwrap_or(""))? {
        match key.as_str() {
            "limit" => {
                limit = value
                    .parse::<i64>()
                    .map_err(|_| ApiError::query_invalid(format!("invalid limit: {value}")))?;
            }
            "cursor" => {
                cursor =
                    Some(value.parse::<i64>().map_err(|_| {
                        ApiError::query_invalid(format!("invalid cursor: {value}"))
                    })?);
            }
            "level" => {
                if !["info", "warn", "error"].contains(&value.as_str()) {
                    return Err(ApiError::query_invalid(format!("invalid level: {value}")));
                }
                level = Some(value);
            }
            "code" => code = Some(value),
            other => {
                return Err(ApiError::query_invalid(format!(
                    "invalid query parameter '{other}': unknown"
                )));
            }
        }
    }
    if !(1..=500).contains(&limit) {
        return Err(ApiError::query_invalid("limit must be 1..=500"));
    }

    // Fixed placeholder positions: absent filters bind NULL and match all.
    let rows = sqlx::query(
        "SELECT id, occurred_at, level, code, message, detail_json
           FROM daemon_events
          WHERE (?1 IS NULL OR id < ?1)
            AND (?2 IS NULL OR level = ?2)
            AND (?3 IS NULL OR code = ?3)
          ORDER BY id DESC LIMIT ?4",
    )
    .bind(cursor)
    .bind(level)
    .bind(code)
    .bind(limit + 1)
    .fetch_all(pool)
    .await
    .map_err(crate::history::db_error)?;

    let has_more = rows.len() > usize::try_from(limit).unwrap_or(usize::MAX);
    let take = usize::try_from(limit).unwrap_or(usize::MAX);
    let page: Vec<&sqlx::sqlite::SqliteRow> = rows.iter().take(take).collect();
    let data = page
        .iter()
        .map(|row| {
            Ok(EventRow {
                id: row.try_get("id").map_err(crate::history::db_error)?,
                occurred_at: row
                    .try_get("occurred_at")
                    .map_err(crate::history::db_error)?,
                level: row.try_get("level").map_err(crate::history::db_error)?,
                code: row.try_get("code").map_err(crate::history::db_error)?,
                message: row.try_get("message").map_err(crate::history::db_error)?,
                detail_json: row
                    .try_get("detail_json")
                    .map_err(crate::history::db_error)?,
            })
        })
        .collect::<Result<Vec<_>, ApiError>>()?;
    let next_cursor = if has_more {
        data.last().map(|row| row.id.to_string())
    } else {
        None
    };
    Ok(EventsEnvelope {
        data,
        next_cursor,
        has_more,
    })
}
