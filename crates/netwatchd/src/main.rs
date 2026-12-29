//! Net Watch Pro daemon — composition root (ARCHITECTURE.md §6.2).
//!
//! Phase 1' walking skeleton: config → Unix-socket API serving
//! `/health`, `/status`, `/stream` with a stub "monitoring" status.
//! Phase 2 in progress: DB open + forward-only migrations at boot (P2.4);
//! `ebpf_loader`, `collector`, `writer`, `pruner` tasks still to come.
//!
//! # Exit codes (§7.1 fail-fast startup classes)
//! 2 config · 3 token (retired, D1a) · 4 runtime · 5 server

// Tests are not daemon paths (ARCHITECTURE.md §7.1): unwrapping in test
// assertions is standard and expected.
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used))]

mod app_usage;
mod config;
mod db;
mod ebpf;
mod live;
mod pruner;
mod rates;
mod sampler;
mod service;
mod usage;

use netwatch_common::{
    DaemonEvent, DaemonState, EbpfState, EventLevel, RateSnapshot, StatusSnapshot,
};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};
use tokio::sync::{broadcast, mpsc, watch};

/// Startup failure classes, each with its §7.1 exit code.
enum StartupError {
    /// DB open/migration failed — runtime class.
    Db(db::DbError),
    /// API server failed — server class.
    Server(String),
}

/// Record a degraded-state event without letting diagnostics writes break the
/// daemon path that discovered the problem (ARCHITECTURE.md §7.1).
pub(crate) async fn record_degraded_event(
    pool: &sqlx::SqlitePool,
    now: i64,
    code: &str,
    message: String,
) {
    let event = DaemonEvent {
        level: EventLevel::Warn,
        code: code.to_string(),
        message,
        detail_json: None,
    };
    if let Err(e) = db::record_event(pool, now, &event).await {
        tracing::warn!("cannot record daemon event {code}: {e}");
    }
}

/// Current epoch seconds, shared with scheduled tasks.
pub(crate) fn epoch_now() -> i64 {
    i64::try_from(
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs(),
    )
    .unwrap_or_default()
}

fn main() {
    // Fail-fast startup (§7.1): env/config errors crash with a message;
    // runtime errors never do.
    let cfg = match config::Config::from_env() {
        Ok(c) => c,
        Err(e) => {
            eprintln!("netwatchd: config error: {e}");
            std::process::exit(2);
        }
    };

    // NETWATCH_LOG_LEVEL (default info) via the standard env-filter syntax.
    let filter = tracing_subscriber::EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info"));
    tracing_subscriber::fmt().with_env_filter(filter).init();

    let runtime = match tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
    {
        Ok(rt) => rt,
        Err(e) => {
            eprintln!("netwatchd: cannot start async runtime: {e}");
            std::process::exit(4);
        }
    };

    match runtime.block_on(run(cfg)) {
        Ok(()) => {}
        Err(StartupError::Db(e)) => {
            eprintln!("netwatchd: database: {e}");
            std::process::exit(4);
        }
        Err(StartupError::Server(e)) => {
            eprintln!("netwatchd: {e}");
            std::process::exit(5);
        }
    }
}

/// Open the database, apply migrations, then serve until SIGINT/SIGTERM.
/// Status is a stub "monitoring" state (PLAN.md P1.6 explicitly allows the
/// stub until the Phase 2 collector).
/// Boot-time raw-window compaction; failure is degraded, never fatal (§7.1).
async fn boot_compaction(pool: &sqlx::SqlitePool, now: i64) {
    match db::compact_old_connections(pool, now, netwatch_core::retention::DEFAULT_ENDPOINT_CAP)
        .await
    {
        Ok(report) if report.compacted_connections > 0 => tracing::info!(
            connections = report.compacted_connections,
            rollups = report.rollup_rows,
            endpoints = report.endpoint_rows,
            "raw-window compaction complete"
        ),
        Ok(_) => {}
        Err(error) => {
            let message = format!("compaction failed; raw rows kept: {error}");
            tracing::warn!("{message}");
            record_degraded_event(pool, now, "COMPACTION_FAILED", message).await;
        }
    }
}

/// Start the eBPF collector and translate its outcome into an honest status.
/// The returned watch receiver feeds `live.apps` in C5; holding it here keeps
/// the channel alive until that wiring lands.
async fn start_collector(
    pool: &sqlx::SqlitePool,
    rates: watch::Receiver<std::sync::Arc<RateSnapshot>>,
    names: Arc<netwatch_common::app_names::AppNames>,
    events: crate::live::LiveEventSender,
) -> (
    EbpfState,
    ebpf::AppUsageRx,
    Option<tokio::task::JoinHandle<()>>,
) {
    let disabled = std::env::var_os("NETWATCH_DISABLE_EBPF").is_some();
    let object_override = std::env::var_os("NETWATCH_EBPF_OBJECT").map(PathBuf::from);
    let (state, rx, task) = ebpf::start(
        disabled,
        object_override,
        rates,
        pool.clone(),
        names,
        Some(events),
    );
    let ebpf_state = match state {
        ebpf::CollectorState::Attached => EbpfState::Attached,
        ebpf::CollectorState::Disabled => EbpfState::NoCollector,
        ebpf::CollectorState::Failed => EbpfState::Failed,
    };
    if ebpf_state == EbpfState::Failed {
        record_degraded_event(
            pool,
            epoch_now(),
            "EBPF_ATTACH_FAILED",
            "eBPF collector failed to load or attach; per-app rates unavailable".to_string(),
        )
        .await;
    }
    tracing::info!(?state, "eBPF collector state");
    (ebpf_state, rx, task)
}

async fn run(cfg: config::Config) -> Result<(), StartupError> {
    // P2.4: open SQLite and apply embedded migrations at boot (DATABASE.md
    // §8). Unwritable dir / newer schema → fail-fast with exit 4.
    let db_path = cfg.data_dir.join("netwatch.db");
    std::fs::create_dir_all(&cfg.data_dir)
        .map_err(|e| StartupError::Server(format!("cannot create data dir: {e}")))?;
    // Audit #9: read pool for the API/queries, single-connection writer pool
    // for every write path (sampler, episodes, checkpoints, pruning, events).
    let (pool, writer_pool) = db::open_both(&db_path).await.map_err(StartupError::Db)?;
    db::migrate(&writer_pool).await.map_err(StartupError::Db)?;
    tracing::info!(?db_path, "database open, migrations applied");

    // P4.1: compact raw episodes that already aged past the raw window on boot.
    let now = epoch_now();
    boot_compaction(&writer_pool, now).await;

    // P4.2: interface counters use their own cadence; the first tick only
    // establishes the cumulative-counter baseline. Read-only pollers use the
    // read pool (`pool`) so they never contend with the single writer (audit #9).
    let sampler_abort = sampler::spawn(writer_pool.clone());
    let (totals_tx, totals_abort) = usage::spawn(pool.clone());
    // A3: 1 Hz rate task for live PC speed (net.rates). The same task also
    // fills the bounded last-hour ring served by U4 (owner L-OQ1).
    let (rates_tx, rates_rx) = watch::channel(Arc::new(RateSnapshot::default()));
    // The collector needs this tick's raw PC total for the atomic sum check.
    let collector_rates_rx = rates_tx.subscribe();
    let rate_history = Arc::new(netwatch_common::RateHistory::default());
    let rates_abort = rates::spawn(pool.clone(), rates_tx, Arc::clone(&rate_history));
    // P7.1: recurring tier-aware retention pruning, with a first pass at boot.
    let pruner_abort = pruner::spawn(writer_pool.clone());
    // P7.7: keep systemd's startup enablement in sync with the setting.
    let service_abort = service::spawn(pool.clone());

    // P2.5/P2.6 wiring: live service owns the episode store; the writer
    // task persists flush batches (≤ 1 tx/s); the API serves snapshot +
    // deltas. The eBPF collector holds the event sender and emits per-socket
    // Open/Bytes/Close events (P2.2).
    let start_id = db::max_connection_id(&pool)
        .await
        .map_err(StartupError::Db)?
        + 1;
    let (event_tx, event_rx) = mpsc::channel(1024);
    let (snapshot_tx, snapshot_rx) = watch::channel(Arc::new(Vec::new()));
    let (delta_tx, _) = broadcast::channel(256);
    let delta_tx = delta_tx.clone();
    let (flush_tx, mut flush_rx) = mpsc::channel::<Vec<netwatch_core::episode::EpisodeRow>>(64);
    let events = live::LiveEventSender::new(event_tx);
    tokio::spawn(live::run(
        event_rx,
        live::LivePublishers {
            snapshot: snapshot_tx,
            deltas: delta_tx.clone(),
        },
        flush_tx,
        start_id,
    ));
    let episode_writer_pool = writer_pool.clone();
    tokio::spawn(async move {
        let writer_pool = episode_writer_pool;
        while let Some(batch) = flush_rx.recv().await {
            // Degraded, not dead (§7.1): a failed batch is logged and the
            // next checkpoint upserts absolute totals — no accumulation
            // error possible.
            if let Err(e) = db::persist_episodes(&writer_pool, &batch).await {
                let message = format!("episode flush failed ({} rows): {e}", batch.len());
                tracing::warn!("{message}");
                record_degraded_event(&writer_pool, epoch_now(), "EPISODE_WRITE_FAILED", message)
                    .await;
            }
        }
        tracing::info!("writer task stopped");
    });

    // Phase C (C1/C6) + P2.2: start the collector; failures are degraded,
    // never fatal. One shared name resolver serves rollups and episodes.
    let names = Arc::new(netwatch_common::app_names::AppNames::default());
    let (ebpf_state, app_usage_rx, collector_task) =
        start_collector(&writer_pool, collector_rates_rx, Arc::clone(&names), events).await;
    let app_usage_task = app_usage::spawn(writer_pool.clone(), app_usage_rx.clone(), names);

    let (status_tx, _status_rx) = watch::channel(StatusSnapshot {
        daemon: DaemonState::Monitoring,
        ebpf: ebpf_state,
        recording: ebpf_state == EbpfState::Attached,
    });

    // Install signal handlers up front (fail-fast on handler errors).
    let mut sigterm = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
        .map_err(|e| StartupError::Server(format!("cannot install SIGTERM handler: {e}")))?;
    let shutdown = async move {
        tokio::select! {
            _ = tokio::signal::ctrl_c() => {},
            _ = sigterm.recv() => {},
        }
        tracing::info!("shutdown signal received");
    };

    tracing::info!("serving API on {}", cfg.socket_path.display());
    let result = netwatch_api::serve_unix(
        &cfg.socket_path,
        cfg.api_gid,
        status_tx,
        netwatch_api::LiveFeed {
            snapshot: snapshot_rx,
            deltas: delta_tx,
            totals: totals_tx.subscribe(),
            rates: rates_rx,
            apps: app_usage_rx,
            rate_history,
        },
        pool,
        shutdown,
    )
    .await
    .map_err(|e| StartupError::Server(format!("api server: {e}")));
    if let Some(task) = collector_task {
        task.abort();
    }
    app_usage_task.abort();
    sampler_abort.abort();
    totals_abort.abort();
    rates_abort.abort();
    pruner_abort.abort();
    service_abort.abort();
    result
}
