# PLAN.md — Net Watch Pro implementation roadmap

Checkbox slices in order; this file consolidates the former `CHECKLIST.md`, `docs/ROADMAP.md`, `docs/decisions.md`, `docs/release-audit.md`, `docs/LIVE-THROUGHPUT-PLAN.md`, `docs/inbox/ROADMAP-PLAN-2026-11-23.md`, and `docs/vm-matrix-runbook.md` into one audited execution plan. Each task targets **1–2 hours** (split larger integrations before starting) and lists what to build, the files it touches, and how to verify it. `Deps:` names the tasks that must be done first. Phases are **vertical slices** — the app runs and does something useful after every phase.

Legend: `[x]` done (verified in code/repo) · `[ ]` open (pending or unverified on host) · `Deps:` prerequisite task IDs.

**Audit baseline.** Audited against `main` at commit `2488e6f` (13 unreleased commits past tag `v0.9.2-beta.8`, 2026-12-29). The duplicate standalone planning docs listed above were removed; `PLAN.md` is the single source of truth for roadmap, checklist, decisions, and release-audit tracking.

**Rules for every slice.** Follow [AGENTS.md](AGENTS.md) source-of-truth priority (`PRD.md` → `DESIGN.md` v3.1 locked → `ARCHITECTURE.md` → `DATABASE.md` → `API.md`). Keep zero outbound network calls, peer-credential Unix socket auth (`D1a`), and no new dependencies without owner approval. Unmeasured kernel/eBPF claims must be tagged `[HYPOTHESIS]`. Run Rust (`cargo fmt --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace`) and UI (`python3 tests/a11y/contrast.py && npm --prefix app run check:linear && npm --prefix app run typecheck && npm --prefix app run lint && npm --prefix app test && npm --prefix app run build`) checks after code changes. Any phase touching privileged execution or capabilities requires an entry in [docs/security-review.md](docs/security-review.md) before implementation. Keep unapproved decisions (`D9`–`D13`) gated before promoting dependent slices.

**Core v1.0 rule: no new data source.** Through `v1.0.0`, Net Watch Pro uses only existing sources: sysfs interface counters (`/sys/class/net/*`), kernel Aya eBPF `cgroup_skb` + `FLOWS` map, local procfs / `.desktop` metadata, and the peer-credential Unix socket API.

---

## Phase 0 — Foundation & tooling (`v0.0.1-alpha.1`)

*Goal: workspace exists, checks run in CI, and a themed empty Tauri window opens.*

- [x] **P0.1 — Cargo workspace root configs** · Deps: none
  - Build: root workspace `Cargo.toml` (edition 2024, members, lints denying `unsafe_code` and warning on `unwrap_used`/`expect_used`), `rust-toolchain.toml`, `deny.toml`, `clippy.toml`.
  - Files: `Cargo.toml`, `rust-toolchain.toml`, `deny.toml`, `clippy.toml`.
  - Verify: `cargo check` / `cargo fmt --check` / `cargo clippy --workspace --all-targets -- -D warnings` clean.
- [x] **P0.2 — Workspace crate skeletons** · Deps: P0.1
  - Build: create `netwatch-common`, `netwatch-core`, `netwatchd`, `netwatch-api`, and `xtask` crates.
  - Files: `crates/{netwatch-common,netwatch-core,netwatch-api,netwatchd}/`, `xtask/`.
  - Verify: `cargo build` compiles all workspace members cleanly.
- [x] **P0.3 — UI workspace** · Deps: none
  - Build: Vite + React 19 + TypeScript strict + Tailwind CSS v4 + Zustand + ESLint/Prettier + Vitest (migrated from initial Svelte 5 scaffold).
  - Files: `app/package.json`, `app/src/main.tsx`, `app/src/App.tsx`, `app/vite.config.*`, `app/tsconfig.*`.
  - Verify: `npm --prefix app run typecheck && npm --prefix app run lint && npm --prefix app test && npm --prefix app run build` green.
- [x] **P0.4 — Tauri 2 shell** · Deps: P0.3
  - Build: `1280×800` undecorated default window (`1024×640` minimum), least-privilege capabilities, CSP with no external origins.
  - Files: `app/src-tauri/Cargo.toml`, `app/src-tauri/tauri.conf.json`, `app/src-tauri/capabilities/default.json`, `app/src-tauri/src/main.rs`.
  - Verify: `cargo build -p netwatch-app` clean and window opens.
- [x] **P0.5 — Shared Linear UI primitives** · Deps: P0.4
  - Build: 13 flat Linear primitives plus ECharts Linear theme helper (`BreadcrumbBar`, `DataTable`, `DonutLegend`, `LinearButton`, `LinearCard`, `LinearDialog`, `ProgressRow`, `RangeTabs`, `Sidebar`, `StatCard`, `StatusPill`, `ThemeToggle`, `TitleBar`, `echarts-linear-theme.ts`).
  - Files: `app/src/lib/components/linear/*`, `app/scripts/check-linear.mjs`.
  - Verify: `npm --prefix app run check:linear` passes against frozen theme checksum and zero green/teal hue bans.
- [x] **P0.6 — Token CSS + self-hosted fonts** · Deps: P0.5
  - Build: locked Linear dark charcoal (`#1C1C1C`) & light (`#F8F9FA`) theme tokens (`linear-theme.css`), Royal blue accent (`app-accent.css`, `#346AFE`/`#2563EB`), self-hosted `InterVariable` and `JetBrainsMono`.
  - Files: `app/src/styles/linear-theme.css`, `app/src/styles/app-accent.css`, `app/src/tailwind.css`, `app/src/lib/theme/fonts/*`, `tests/a11y/contrast.py`.
  - Verify: `python3 tests/a11y/contrast.py` passes all dark/light WCAG 2.2 pairs.
- [x] **P0.7 — CI pipelines** · Deps: P0.2, P0.3
  - Build: GitHub Actions workflows for Rust fmt/clippy/BPF/tests, UI typecheck/check:linear/lint/tests, contrast check, hardening harnesses, and container smoke tests.
  - Files: `.github/workflows/ci.yml`, `.github/workflows/hardening.yml`, `.github/workflows/release.yml`.
  - Verify: workflows exist and match current React 19 + `xtask bpf` + `nfpm` pipeline.
- [x] **P0.8 — Doc mirrors** · Deps: none
  - Build: contract mirror files generated/referenced alongside source-of-truth docs.
  - Files: `docs/api-contract.md`, `docs/db-schema.md`, `docs/env-vars.md`.
  - Verify: mirror files exist and `docs/api-contract.md` updated through commit `28c8ae0`.

**Definition of Done — Phase 0:** themed blank window runs, `cargo check` and CI workflows are in place, and tag `v0.0.1-alpha.1` is published.

---

## Phase S — eBPF spike

*Goal: replace guesses about eBPF accounting with real-host measurements before production collector code.*

- [x] **S.1 — Spike setup** · Deps: P0.2
  - Build: isolated spike crates (`spikes/ebpf-accounting/` C/libbpf historical attempt and `spikes/ebpf-aya/` Aya rebuild) with dedicated toolchains and verification scripts.
  - Files: `spikes/ebpf-accounting/**`, `spikes/ebpf-aya/**`.
  - Verify: Aya spike builds and provides `verify_load.sh`, `verify_host.sh`, `verify_degraded.sh`, `verify_product.py`.
- [x] **S.2 — Compare Designs 1–3** · Deps: S.1
  - Build: compare `cgroup_skb` cookie/cgroup counting vs kprobe/function hooks vs `sock_ops` hybrid.
  - Files: `spikes/ebpf-aya/**`, `docs/spike-ebpf-report.md`.
  - Verify: `cgroup_skb` accept-verdict (`1`) verified; kprobe `bpf_get_socket_cookie` refuted by verifier; `current` identity in `sock_ops`/`egress` refuted; socket cgroup (`bpf_skb_cgroup_id`) chosen.
- [x] **S.3 — Measure Q1–Q10** · Deps: S.2
  - Build: measure attribution vs NIC, stability, CPU/RSS overhead, capabilities, churn, and attach modes on CachyOS host (kernel 7.3.4).
  - Files: `docs/spike-ebpf-report.md`.
  - Verify: Q1–Q5 and Q7–Q10 recorded; Q6 VM matrix explicitly skipped by owner decision.
- [x] **S.4 — Workload runs** · Deps: S.2
  - Build: run curl, iperf3, Motrix/aria2c concurrent downloads, idle, and loopback-filtered runs.
  - Files: `spikes/ebpf-aya/**`, `docs/spike-ebpf-report.md`.
  - Verify: rx 95.9%–97.0% PASS; Motrix + `aria2c` cgroup grouping verified; tx ~42 B/pkt undercount reproduced (composition still `[HYPOTHESIS]`).
- [x] **S.5 — Spike report & go/no-go** · Deps: S.3, S.4
  - Build: publish `docs/spike-ebpf-report.md` with `[VERIFIED]` / `[REFUTED]` / `[HYPOTHESIS]` tags.
  - Files: `docs/spike-ebpf-report.md`.
  - Verify: owner accepted report on 2026-11-20 with known gaps (tx 42 B/pkt undercount, Q6 skipped), unblocking Phase C.

**Definition of Done — Phase S:** spike report exists and is owner-accepted; kernel claims are explicitly tagged `[VERIFIED]`, `[REFUTED]`, or `[HYPOTHESIS]`.

---

## Phase D — Doc fixes & consistency pass

*Goal: apply F-01–F-11 plan-fix findings across source-of-truth docs.*

- [x] **D.1 — Record owner decisions D1–D7** · Deps: none
  - Build: document D1–D7 in `docs/decisions.md` (later extended with `OQ4`, `L-OQ1`–`L-OQ4`, `D8`–`D14`).
  - Files: `docs/decisions.md`.
  - Verify: D1–D7 present with rationale and scope changes.
- [x] **D.2 — Apply F-01–F-11 to core contract docs** · Deps: D.1
  - Build: update `PRD.md`, `DESIGN.md`, `ARCHITECTURE.md`, `DATABASE.md`, `API.md`, `AUTH_SECURITY.md`.
  - Files: `PRD.md`, `DESIGN.md`, `ARCHITECTURE.md`, `DATABASE.md`, `API.md`, `AUTH_SECURITY.md`.
  - Verify: D1a peer-cred transport, D2 endpoint rollups, D3 interface totals, D4 15m/IANA tz, D5 cgroup identity, D6 metered MVP reflected.
- [x] **D.3 — Apply findings to secondary docs** · Deps: D.2
  - Build: synchronize `PLAN.md`, `CHECKLIST.md`, `TESTING.md`, `FEATURES.md`, `AGENTS.md`, `SETUP.md`, `README.md`.
  - Files: `PLAN.md`, `CHECKLIST.md`, `TESTING.md`, `FEATURES.md`, `AGENTS.md`, `SETUP.md`, `README.md`.
  - Verify: no contradictions on retention, transport, capabilities, or timezone.
- [x] **D.4 — Consistency grep pass** · Deps: D.3
  - Build: remove retired loopback token-auth and Svelte/glass references across docs.
  - Files: repo `*.md`, `docs/*.md`.
  - Verify: peer-cred Unix socket and locked Linear UI rules reflected consistently.
- [x] **D.5 — Traceability matrix cross-check** · Deps: D.4
  - Build: independently verified every `PRD.md` §7 user story against real DB tables and API endpoints (`PRD.md` §13.1, `API.md` §5 Flag F7, `DATABASE.md` §9) and every `PRD.md` §10 risk against real automated/Docker/host tests (`TESTING.md` §9). Follow-up closed code gaps: `S10` custom per-app budgets (`0007_app_budgets.sql` + `GET/PUT/DELETE /apps/{id}/budget`), `R6` WireGuard/TUN double-count deduplication + tests, `R5` tray fallback unit tests, and `tests/docker/run_checks.sh` (no VM tests).
  - Files: `PRD.md`, `API.md`, `DATABASE.md`, `TESTING.md`, `docs/{api-contract,db-schema}.md`, `crates/netwatch-{core,api,d}/**`, `app/src-tauri/src/{tray,main}.rs`, `tests/docker/run_checks.sh`.
  - Verify: 18/18 MVP stories mapped (incl. custom per-app overrides; 3 V2 stories deferred); `R1`/`R2`/`R6`/`R7` covered, `R5` fallback unit-tested, `R3`/`R4` seeded+Docker harnesses green (only root live-eBPF `G3`/`G5 #4` and 14-day wall-clock `RC-4` remain).

**Definition of Done — Phase D:** all F-01–F-11 findings merged, stale terms cleaned, and `D.5` story/risk traceability matrix independently verified. *(Complete.)*

---

## Phase 1 — Walking skeleton (`v0.1.0-alpha.1` untagged)

*Goal: daemon and UI communicate over a peer-credential-gated Unix domain socket with live status chip.*

- [x] **P1.1 — Unix-socket listener + `SO_PEERCRED` allowlist** · Deps: P0.2
  - Build: `PeerCredListener` enforcing `/etc/netwatch-pro/allowed-uids` (plus root, self, `SUDO_UID`); fail-closed symlink/mode/owner checks; `NETWATCH_ALLOWED_UIDS_FILE` override; rejection counters.
  - Files: `crates/netwatch-api/src/peer.rs`, `crates/netwatch-api/src/lib.rs`, `crates/netwatchd/src/config.rs`.
  - Verify: unit tests verify `accept_decision()` rejects foreign UIDs and fails closed on bad allowlist files.
- [x] **P1.2 — `GET /health` + `GET /status` endpoints** · Deps: P1.1
  - Build: peer-gated `/api/v1/health` (audit #3 updated contract) and `/api/v1/status` exposing daemon/ebpf/recording/ws_clients/uptime/drops.
  - Files: `crates/netwatch-api/src/routes.rs`, `crates/netwatch-api/tests/integration.rs`, `API.md`, `docs/api-contract.md`.
  - Verify: integration tests assert payload shapes and peer gating.
- [x] **P1.3 — Error envelope + status mapping** · Deps: P1.2
  - Build: shared `ApiError` envelope with 401/403/404/405/409/429/500 mappings and fallback handlers.
  - Files: `crates/netwatch-api/src/error.rs`, `crates/netwatch-api/src/routes.rs`.
  - Verify: integration tests assert 404/405 JSON envelopes.
- [x] **P1.4 — WebSocket stream skeleton** · Deps: P1.3
  - Build: `/api/v1/stream` with `subscribe`/`unsubscribe`/`ping`→`pong` and `QUERY_INVALID` error frames.
  - Files: `crates/netwatch-api/src/stream.rs`.
  - Verify: stream integration tests pass.
- [x] **P1.5 — Tauri Unix-socket bridge + UI client** · Deps: P1.4
  - Build: `daemon_connect`, `daemon_http_request`, `daemon_ws_send`, `daemon_ws_disconnect` commands with strict HTTP method/path validation; UI client with capped exponential backoff (≤16 s).
  - Files: `app/src-tauri/src/main.rs`, `app/src/lib/api/client.ts`, `app/src/lib/api/transport.ts`, `app/src/lib/api/client.test.ts`.
  - Verify: `client.test.ts` covers reconnect backoff; request-smuggling checks in Rust bridge.
- [x] **P1.6 — Status chip (4 states)** · Deps: P1.5, P0.6
  - Build: `StatusChip.tsx` wired to `status` stream channel showing honest monitoring/degraded/stopped/auth states.
  - Files: `app/src/lib/components/StatusChip.tsx`, `app/src/lib/stores/useDaemonStore.ts`.
  - Verify: chip maps `EbpfState::NoCollector` and failures to warning/degraded, never green.
- [x] **P1.7 — App shell, sidebar & titlebar** · Deps: P0.5
  - Build: undecorated shell with `TitleBar`, `Sidebar`, route navigation across all 9 React screens, responsive `1024×640` minimum layout.
  - Files: `app/src/App.tsx`, `app/src/lib/components/linear/{Sidebar,TitleBar,BreadcrumbBar}.tsx`.
  - Verify: `npm --prefix app run build` and `check:linear` green.
- [x] **P1.8 — Dev systemd unit** · Deps: P1.2
  - Build: development systemd unit pointing at Unix socket path (separate from hardened release unit).
  - Files: `packaging/systemd/netwatchd-dev.service`.
  - Verify: file present and distinct from `netwatchd.service`.

**Definition of Done — Phase 1:** UI ↔ daemon connected over peer-credential Unix socket with capped reconnect and no per-launch admin prompt. *(Historical note: tag `v0.1.0-alpha.1` was never published; superseded by later beta tags.)*

---

## Phase 2 — Live slice (`v0.2.0-alpha.2` untagged)

*Goal: real traffic flows from the Aya eBPF collector to the Live Connections screen with honest degraded states.*

- [x] **P2.1 — eBPF `cgroup_skb` collector + maps** · Deps: P1.1, S.5
  - Build: `netwatch-ebpf` crate with `CONFIG`, `BYTES`, `FLOWS`, and `STATS` maps; returns `CGROUP_SKB_ACCEPT = 1`; loader in `netwatchd/src/ebpf.rs` with `AllowMultiple` → `Single` fallback and clean degraded reporting.
  - Files: `crates/netwatch-ebpf/src/main.rs`, `crates/netwatchd/src/ebpf.rs`.
  - Verify: embedded ELF unit test and real-host run verified in `docs/spike-ebpf-report.md` §Phase C.
- [x] **P2.2 — 1 Hz `FLOWS` + `BYTES` deltas & IPv4 header parsing** · Deps: P2.1
  - Build: poll `BYTES` and `FLOWS` every second; parse IPv4 protocol and TCP/UDP ports via `bpf_skb_load_bytes` (audit #8, `a123084`); emit initial flow bytes (`c4f9ad0`); evict closed flows from BPF map (audit #4, `5c6548d`); split `process_flows` by job (audit #12, `83e1c74`).
  - Files: `crates/netwatch-ebpf/src/main.rs`, `crates/netwatchd/src/ebpf.rs`, `crates/netwatchd/src/rates.rs`.
  - Verify: unit tests in `ebpf.rs` and `rates.rs` cover parsing, initial bytes, and map eviction.
- [x] **P2.3 — Cgroup-first app attribution + `apps` upserts** · Deps: P2.2
  - Build: resolve app identity via socket `cgroup_id`, `.desktop` metadata, and best-effort PID (0 when unknown); upsert `apps` and persist per-app bytes.
  - Files: `crates/netwatch-common/src/app_names.rs`, `crates/netwatchd/src/app_usage.rs`, `crates/netwatchd/src/db.rs`.
  - Verify: unit tests and host Motrix run verify grouping and upserts.
- [x] **P2.4 — Migrations `0001` + `0002` at boot** · Deps: P1.1
  - Build: forward-only SQLite migrations initializing core tables, settings, `apps`, and `connections`.
  - Files: `crates/netwatchd/src/db/migrations/0001_init_core.sql`, `crates/netwatchd/src/db/migrations/0002_apps_connections.sql`, `crates/netwatchd/src/db.rs`.
  - Verify: fresh DB boots with tables and seeds; split writer/read pool prevents write lock contention (audit #9, `57c4768`).
- [x] **P2.5 — Batched `connections` writer** · Deps: P2.3, P2.4
  - Build: `persist_episodes` chunked upsert transactions (checkpoint cadence ~60 s, `befc02e`), honest sqlx error labeling.
  - Files: `crates/netwatchd/src/db.rs`, `crates/netwatchd/src/live.rs`, `crates/netwatch-core/src/episode.rs`.
  - Verify: daemon DB unit tests green.
- [x] **P2.6 — `live.connections` stream channel** · Deps: P2.5, P1.4
  - Build: `Channel::LiveConnections` snapshot + delta frames over `/api/v1/stream` at ≤1 Hz.
  - Files: `crates/netwatch-api/src/stream.rs`, `crates/netwatch-api/src/state.rs`, `crates/netwatchd/src/live.rs`.
  - Verify: live socket snapshot/delta integration tests green.
- [x] **P2.7 — Live Connections screen** · Deps: P2.6, P0.5
  - Build: `Live.tsx` in Linear React 19 UI with search, protocol filter, pause, live sparkline, loading/empty/error/degraded states.
  - Files: `app/src/lib/screens/Live.tsx`, `app/src/lib/components/TrafficChart.tsx`, `app/src/lib/stores/useDaemonStore.ts`.
  - Verify: `typecheck`, `lint`, `check:linear`, `build` green.
- [x] **P2.8 — REST `GET /connections/live` + honest status** · Deps: P2.6
  - Build: snapshot endpoint reading the same state as `live.connections`, exposing `attached`/`no_collector`/`failed` and real BPF counters.
  - Files: `crates/netwatch-api/src/routes.rs`.
  - Verify: REST == WS snapshot integration test passes.
- [x] **P2.9 — Degraded path (`NETWATCH_DISABLE_EBPF`)** · Deps: P2.1, P1.6
  - Build: disabling eBPF or failed attach reports `no_collector`/`failed` honestly in `/status`, chip, `Live.tsx`, and `Diagnostics.tsx` without crashing.
  - Files: `crates/netwatchd/src/main.rs`, `app/src/lib/screens/Live.tsx`, `app/src/lib/screens/Diagnostics.tsx`.
  - Verify: `spikes/ebpf-aya/verify_degraded.sh` and UI degraded states verified.
- [x] **P2.10 — Live host-root GUI flow verification** · Deps: P2.7, P2.8, G5
  - Build: run installed desktop app against root `netwatchd` under real mixed traffic; verify live rows, pause, sort, and PID display. Added missing `sortBy` selector (`rate|total|app|protocol`) and `Frozen` pill to `Live.tsx`.
  - Files: `app/src/lib/screens/Live.tsx`, `docs/spike-ebpf-report.md`.
  - Verify: `[VERIFIED 2026-12-29 host]` rebuilt `/usr/bin/net-watch-pro` (`19:33`) + `/usr/bin/netwatchd` (`19:28`, `uptime_s=308`, `bpf_packets_seen=11223`, `bpf_map_full=0`); 28 mixed IPv4 flows (`tcp: 14, udp: 14`, `escaped_names=0`), real PID `153214` + `pid=0` → `"—"`; UI gates + 31 Vitest green. Evidence in `docs/spike-ebpf-report.md` §P2.10. *(Historical note: tag `v0.2.0-alpha.2` was never published; `G5` torrent/restart checks tracked separately under Stage 0.)*

**Definition of Done — Phase 2:** collector streams IPv4 flows and per-app bytes honestly (IPv6 bytes per app only, `D8`); host-root GUI flow (`P2.10`) passes. *(Complete.)*

---

## Phase 3 — History slice (`v0.3.0-alpha.3` untagged)

*Goal: data survives daemon restarts and free History search works with Pro advanced-filter gating.*

- [x] **P3.1 — Migration `0003`: rollup tables & indexes** · Deps: P2.4
  - Build: `usage_rollup_15m`, `usage_endpoint_day`, and `usage_interface_15m` tables with named-query indexes.
  - Files: `crates/netwatchd/src/db/migrations/0003_rollups.sql`.
  - Verify: migration applies cleanly over `0001`–`0002`.
- [x] **P3.2 — `GET /connections` (keyset pagination & filters)** · Deps: P2.5, P1.3
  - Build: keyset-paginated history query with literal `LIKE` wildcard escaping (`\`), basic filters, and aggregate fallback beyond raw window.
  - Files: `crates/netwatch-api/src/history.rs`, `crates/netwatch-api/src/routes.rs`.
  - Verify: API pagination and filter tests green.
- [x] **P3.3 — Pro advanced-filter 403 gate** · Deps: P3.2
  - Build: server-side `license::is_pro` gate rejecting advanced filters on free tier with `403`.
  - Files: `crates/netwatch-api/src/history.rs`, `crates/netwatch-api/src/license.rs`.
  - Verify: gating tests pass.
- [x] **P3.4 — `GET /connections/{id}` + pruned 404 wording** · Deps: P3.2
  - Build: single-connection detail lookup with API-contract 404 wording for missing/pruned rows.
  - Files: `crates/netwatch-api/src/history.rs`, `crates/netwatch-api/src/routes.rs`.
  - Verify: API tests pass.
- [x] **P3.5 — History screen** · Deps: P3.2, P0.5
  - Build: `History.tsx` with search, remote host/port/protocol filters, usage chart, keyset pagination, loading/empty/error states.
  - Files: `app/src/lib/screens/History.tsx`.
  - Verify: `typecheck`, `lint`, `check:linear`, `build` green.
- [x] **P3.6 — Restart persistence test** · Deps: P3.2
  - Build: process-level integration test killing and restarting real `netwatchd` and asserting preserved rows.
  - Files: `tests/integration/tests/restart_persistence.rs`.
  - Verify: `cargo test --workspace` passes.
- [x] **P3.7 — Soft delete for stale `apps`** · Deps: P2.3, P3.1
  - Build: idempotent `apps.deleted_at` soft-delete helper preserving history names.
  - Files: `crates/netwatchd/src/db.rs`, `crates/netwatch-core/src/attribution.rs`.
  - Verify: unit test green.

**Definition of Done — Phase 3:** daemon restart preserves history and free History search works. *(Historical note: tag `v0.3.0-alpha.3` was never published.)*

---

## Phase 4 — Dashboard slice (`v0.4.0-alpha.4`)

*Goal: headline totals match kernel interface counters, show the Unattributed gap, and respect timezone/billing-cycle boundaries.*

- [x] **P4.1 — Compaction job** · Deps: P3.1
  - Build: transactional raw → `usage_rollup_15m` + `usage_endpoint_day` (50-endpoint cap) compaction at boot and schedule.
  - Files: `crates/netwatch-core/src/retention.rs`, `crates/netwatchd/src/db.rs`, `crates/netwatchd/src/main.rs`.
  - Verify: core + daemon compaction tests pass.
- [x] **P4.2 — Interface-counter sampler** · Deps: P3.1
  - Build: 15 s sysfs sampler (`/sys/class/net/*/statistics`, `lo` excluded) persisting `usage_interface_15m`; rolls back counter baselines when DB persist fails (audit #2, `490e5f8`).
  - Files: `crates/netwatch-core/src/interfaces.rs`, `crates/netwatchd/src/sampler.rs`.
  - Verify: synthetic sysfs + failed-persist rollback unit tests green.
- [x] **P4.3 — `GET /usage/summary`** · Deps: P4.1, P4.2
  - Build: U1 summary (total/attributed/unattributed, top apps, budgets, IANA timezone & billing cycle via `chrono`/`chrono-tz`).
  - Files: `crates/netwatch-api/src/usage.rs`, `crates/netwatch-api/src/calendar.rs`, `crates/netwatch-api/src/range.rs`.
  - Verify: calendar and API tests green.
- [x] **P4.4 — `GET /usage/timeline`** · Deps: P4.1
  - Build: U2 timeline with raw+rollup seam union, 15m/hour/day buckets in configured timezone, interface filter.
  - Files: `crates/netwatch-api/src/timeline.rs`.
  - Verify: calendar and timeline API tests green.
- [x] **P4.5 — `GET /usage/interfaces`** · Deps: P4.2
  - Build: U3 interface breakdown from `usage_interface_15m` (`lo` excluded) plus local sysfs Wi-Fi link metadata.
  - Files: `crates/netwatch-api/src/interfaces_usage.rs`.
  - Verify: unit and API tests pass.
- [x] **P4.6 — ECharts Linear theme wrapper** · Deps: P0.6
  - Build: token-derived ECharts theme with `MutationObserver` on `data-theme` for live dark/light switching and zero hex literals.
  - Files: `app/src/lib/components/linear/echarts-linear-theme.ts`, `app/src/lib/components/TrafficChart.tsx`, `app/src/lib/components/AppUsageChart.tsx`.
  - Verify: `check:linear` and build green.
- [x] **P4.7 — Dashboard screen** · Deps: P4.2–P4.6
  - Build: `Dashboard.tsx` with headline cards, throughput chart, top apps donut/list, Unattributed row, interfaces, and click-to-App routing.
  - Files: `app/src/lib/screens/Dashboard.tsx`, `app/src/lib/stores/useDaemonStore.ts`.
  - Verify: loading/empty/error states and light/dark themes verified.
- [x] **P4.8 — `usage.totals` live stream** · Deps: P4.3, P1.5
  - Build: 1 Hz publisher feeding headline cards over `Channel::UsageTotals`.
  - Files: `crates/netwatchd/src/usage.rs`, `crates/netwatch-api/src/stream.rs`.
  - Verify: Rust unit/stream tests pass.
- [x] **P4.9 — Dashboard empty state** · Deps: P4.7
  - Build: fresh-DB dashboard displays `—` and consistent empty panels instead of misleading zeros.
  - Files: `app/src/lib/screens/Dashboard.tsx`.
  - Verify: empty-state rendering confirmed.

**Definition of Done — Phase 4:** totals equal kernel counters by construction, charts re-theme cleanly, and tag `v0.4.0-alpha.4` is published. *(Note: real-host ≥95% attribution verification with live eBPF is tracked under `G3`.)*

---

## Phase 5 — Apps slice (`v0.5.0-alpha.5`)

*Goal: every visible app opens a meaningful detail page with usage, connections, and endpoints.*

- [x] **P5.1 — `GET /apps`** · Deps: P4.2
  - Build: A1 ranking endpoint with range totals, sort/limit whitelist, and `include_deleted`.
  - Files: `crates/netwatch-api/src/apps.rs`, `crates/netwatch-api/src/routes.rs`.
  - Verify: API tests verify ranking matches summary.
- [x] **P5.2 — `GET /apps/{id}` + icon resource** · Deps: P5.1
  - Build: A2 app detail (including soft-deleted apps) and ID-keyed icon endpoint with allowlisted MIME types.
  - Files: `crates/netwatch-api/src/apps.rs`, `crates/netwatch-api/src/routes.rs`.
  - Verify: API tests pass.
- [x] **P5.3 — `GET /apps/{id}/usage` + `/endpoints`** · Deps: P5.1
  - Build: A3 app-scoped raw/rollup timeline and A4 merged endpoint ranking.
  - Files: `crates/netwatch-api/src/timeline.rs`, `crates/netwatch-api/src/apps.rs`.
  - Verify: API tests pass.
- [x] **P5.4 — App Detail screen** · Deps: P5.2, P5.3, P2.6
  - Build: `AppDetail.tsx` with usage chart, connections table, and endpoints tabs.
  - Files: `app/src/lib/screens/AppDetail.tsx`.
  - Verify: `typecheck`, `lint`, `build` green.
- [x] **P5.5 — Click-through routes** · Deps: P5.4
  - Build: Dashboard/Apps/Live rows navigate cleanly to app detail.
  - Files: `app/src/lib/screens/{Dashboard,Apps,Live}.tsx`.
  - Verify: routing wired across all three screens.
- [x] **P5.6 — Attribution edge cases** · Deps: P2.3
  - Build: cgroup-first identity key dedup, PID cache, Flatpak/Snap parsing, and heuristic/unknown confidence badges.
  - Files: `crates/netwatch-core/src/attribution.rs`, `crates/netwatch-common/src/app_names.rs`.
  - Verify: attribution core unit tests pass.

**Definition of Done — Phase 5:** every visible app opens a meaningful detail view and tag `v0.5.0-alpha.5` is published.

---

## Phase 6 — Freemium slice (`v0.6.0-alpha.6`)

*Goal: offline Ed25519 license gating, export engine, and MVP free-tier budgets work with zero network calls.*

- [x] **P6.1 — Migration `0004`: `daemon_events`** · Deps: P3.1
  - Build: immutable bounded daemon event journal table + index for degraded paths.
  - Files: `crates/netwatchd/src/db/migrations/0004_daemon_events.sql`.
  - Verify: migration and DB event tests pass.
- [x] **P6.2 — Offline license verifier** · Deps: P2.4
  - Build: Ed25519 `NWP1-...` signature verifier with embedded public key (`packaging/licenses/nwp-public.hex`), SHA-256 fingerprint storage, debug-only override compiled out of release.
  - Files: `crates/netwatch-core/src/license.rs`, `packaging/licenses/nwp-public.hex`.
  - Verify: core license tests cover valid/tampered/expired keys.
- [x] **P6.3 — License endpoints (`GET`/`POST /activate`/`DELETE`)** · Deps: P6.2
  - Build: L1–L3 routes with conflict checks, status broadcast, and **runtime expiry recheck on every `current()` read** (audit #1, `28f266e`).
  - Files: `crates/netwatch-api/src/license.rs`, `crates/netwatch-api/src/routes.rs`.
  - Verify: unit test `expired_pro_key_reads_as_free_after_expiry` and API tests pass.
- [x] **P6.4 — Server-side Pro gating** · Deps: P6.3, P3.3
  - Build: shared `license::is_pro` gates C2 advanced filters and T2 retention ceiling (90-day free default).
  - Files: `crates/netwatch-api/src/history.rs`, `crates/netwatch-api/src/settings.rs`.
  - Verify: gating tests pass.
- [x] **P6.5 — Export engine (CSV/JSON, rate limits, caps)** · Deps: P6.4
  - Build: E1–E3 async job endpoints, 100k-row / 48 MiB / 5-concurrent caps, 5/min create & 10/min download limiters, CSV formula-injection escaping, direct row encoding without intermediate `Value` copy (audit #7, `738282b`).
  - Files: `crates/netwatch-api/src/exports.rs`, `crates/netwatch-api/src/ratelimit.rs`.
  - Verify: export API tests pass.
- [x] **P6.6 — Upgrade modal & license states** · Deps: P6.3, P0.5
  - Build: `Upgrade.tsx` dialog with offline key entry, inline errors, focus trap, and WS-driven instant unlock/relock.
  - Files: `app/src/lib/screens/Upgrade.tsx`, `app/src/lib/stores/license.ts`.
  - Verify: `typecheck`, `lint`, `build` green.
- [x] **P6.7 — History Pro filter locks** · Deps: P6.6, P3.5
  - Build: disabled Pro filter chips on free tier that open Upgrade; cleared on deactivation.
  - Files: `app/src/lib/screens/History.tsx`.
  - Verify: UI build and store logic green.
- [x] **P6.8 — Export menu + native save dialog** · Deps: P6.5, P6.7
  - Build: E1→E2→E3 flow in `export.ts` plus validated `save_export_file` Tauri command using native save dialog.
  - Files: `app/src/lib/stores/export.ts`, `app/src/lib/stores/export.test.ts`, `app/src-tauri/src/main.rs`.
  - Verify: `export.test.ts` and Rust build green.
- [x] **P6.9 — Usage budgets & alerts (MVP free tier)** · Deps: P7.2
  - Build: core budget evaluator, 5 typed settings keys, metered-aware U1 budget reporting, level-deduped notifications.
  - Files: `crates/netwatch-core/src/budgets.rs`, `crates/netwatch-api/src/budgets.rs`, `app/src/lib/stores/budgets.ts`, `app/src/lib/stores/budgets.test.ts`.
  - Verify: core + Vitest budget tests pass.

**Definition of Done — Phase 6:** offline activate/deactivate unlocks and relocks instantly with zero network calls, and tag `v0.6.0-alpha.6` is published.

---

## Phase 7 — System slice (`v0.7.0-alpha.7`)

*Goal: tray icon, typed settings, interfaces/metered labeling, themes, and retention pruning.*

- [x] **P7.1 — Retention pruner** · Deps: P4.1, P6.2
  - Build: hourly tier-aware pruner re-clamping free (90 d) / Pro retention, deleting expired raw connections and endpoint-day rows while preserving rollups.
  - Files: `crates/netwatch-core/src/retention.rs`, `crates/netwatchd/src/pruner.rs`.
  - Verify: core + daemon pruner tests pass.
- [x] **P7.2 — `GET/PUT /settings`** · Deps: P6.4
  - Build: typed, closed-key-set T1/T2 endpoints with bounds validation and free retention ceiling.
  - Files: `crates/netwatch-core/src/settings.rs`, `crates/netwatch-api/src/settings.rs`.
  - Verify: settings validation tests pass.
- [x] **P7.3 — Settings screen** · Deps: P7.2
  - Build: `Settings.tsx` with General, Data, Budgets, Interfaces, Daemon, License, and About tabs backed by T1/T2.
  - Files: `app/src/lib/screens/Settings.tsx`.
  - Verify: `typecheck`, `lint`, `check:linear`, `build` green.
- [x] **P7.4 — Interfaces + metered labeling** · Deps: P4.4
  - Build: `GET /interfaces` (I1) and `PATCH /interfaces/{id}` (I2) toggling `metered` and `excluded`, broadcasting status on exclusion change.
  - Files: `crates/netwatch-api/src/interfaces.rs`, `app/src/lib/screens/Settings.tsx`.
  - Verify: interface API tests pass.
- [x] **P7.5 — Tray icon & menu** · Deps: P1.8
  - Build: tray icon with Open, Pause notifications, Quit (exits UI only — leaves `netwatchd` running), and `set_tray_tooltip`.
  - Files: `app/src-tauri/src/tray.rs`, `app/src-tauri/src/main.rs`.
  - Verify: compiles cleanly with `tray-icon` feature.
- [x] **P7.6 — Persisted theme switching** · Deps: P4.6
  - Build: `TitleBar`-only `ThemeToggle`, pre-paint `ui-theme` script in `index.html`, live ECharts re-theme via `MutationObserver`.
  - Files: `app/src/lib/components/linear/ThemeToggle.tsx`, `app/index.html`, `app/src/lib/components/linear/echarts-linear-theme.ts`.
  - Verify: `check:linear` and `contrast.py` pass both themes.
- [x] **P7.7 — `metered_policy` & async `start_on_boot`** · Deps: P7.2, P7.4
  - Build: policy applied to new interfaces only; daemon service task runs `systemctl` asynchronously so startup never stalls (audit #9 follow-up, `2488e6f`).
  - Files: `crates/netwatch-core/src/interfaces.rs`, `crates/netwatchd/src/service.rs`.
  - Verify: core policy tests and async `service.rs` build green.

**Definition of Done — Phase 7:** tray quit keeps daemon alive, retention clamps per tier, settings persist, and tag `v0.7.0-alpha.7` is published.

---

## Phase 8 — Packaging slice & embedded eBPF (`v0.8.0-alpha.8`)

*Goal: ship installable Linux packages with embedded eBPF object, dedicated Polkit onboarding, and clean uninstall/upgrade scripts.*

> **Packaging policy (locked):** every `v*` tag ships **exclusively** three native x86_64 packages built by `nfpm` from [packaging/nfpm.yaml](packaging/nfpm.yaml) — `.deb`, `.rpm`, and `.pkg.tar.zst` — plus `SHA256SUMS` (and `.sig` when signed) via `zvirox/release-workflows`. AppImage, Flatpak, tarballs, AUR `PKGBUILD`, and self-hosted apt/dnf repos are permanently retired. Verification uses CI clean containers (`ubuntu:22.04`, `ubuntu:24.04`, `fedora:latest`, `archlinux:latest`); manual VM release-package testing is retired.

- [x] **P8.1 — Hardened systemd unit** · Deps: P1.8
  - Build: `netwatchd.service` with `ProtectSystem=strict`, `PrivateTmp`, `RestrictAddressFamilies=AF_UNIX`, `IPAddressDeny=any`, `UMask=0077`, `CapabilityBoundingSet=CAP_BPF CAP_PERFMON CAP_NET_ADMIN CAP_CHOWN`.
  - Files: `packaging/systemd/netwatchd.service`.
  - Verify: unit hardened per `docs/security-review.md`. *(Minor cleanup noted in `REL-5`: comment above `UMask=0077` still mentions `0022`.)*
- [x] **P8.2–P8.4 — Unified `nfpm` manifest & scripts** · Deps: P8.1
  - Build: single `packaging/nfpm.yaml` producing `.deb`, `.rpm`, `.pkg.tar.zst`; `postinstall.sh` / `preremove.sh`; shared desktop file and icons. (Replaces retired `packaging/{deb,rpm,arch}`.)
  - Files: `packaging/nfpm.yaml`, `packaging/scripts/postinstall.sh`, `packaging/scripts/preremove.sh`, `packaging/net-watch-pro.desktop`.
  - Verify: `nfpm.yaml` lists all binaries, helper, unit, policy, desktop file, icons, and license.
- [x] **P8.5 — Onboarding flow + dedicated Polkit helper** · Deps: P8.2, P1.6
  - Build: 3-card `Onboarding.tsx` calling `enable_monitoring` Tauri command → `pkexec /usr/libexec/netwatch-pro/enable-monitoring` (`pro.netwatch.enable-monitoring.policy`); validates `PKEXEC_UID`, appends to `allowed-uids`, fails non-zero on error (`G7`).
  - Files: `app/src/lib/screens/Onboarding.tsx`, `app/src-tauri/src/main.rs`, `packaging/polkit/enable-monitoring`, `packaging/polkit/pro.netwatch.enable-monitoring.policy`.
  - Verify: `tests/host/polkit-helper.sh` covers 5/5 failure paths.
- [x] **P8.6 — Failure path + in-memory demo mode (`OQ4`)** · Deps: P8.5
  - Build: actionable error card with retry and "See a demo instead" feeding in-memory fixtures with persistent Demo mode badge and exit.
  - Files: `app/src/lib/screens/Onboarding.tsx`, `app/src/lib/fixtures/demo.ts`.
  - Verify: demo fixture present and wired into stores.
- [x] **P8.7 — Uninstall completeness** · Deps: P8.2
  - Build: removal script cleans drop-in, allowed-UID list, config dir, and data unless `/etc/netwatch-pro/keep-data` marker is present.
  - Files: `packaging/scripts/preremove.sh`, `packaging/tests/test-uninstall.sh`.
  - Verify: `packaging/tests/test-uninstall.sh` runs in `hardening.yml` container matrix.
- [x] **P8.8 — Signed release workflow** · Deps: P8.2
  - Build: `.github/workflows/release.yml` builds eBPF via `xtask bpf`, `netwatchd`, Tauri binary, and delegates `nfpm` + GPG signing + GitHub Release publishing to `zvirox/release-workflows`.
  - Files: `.github/workflows/release.yml`, `.github/workflows/README.md`.
  - Verify: YAML invokes reusable workflow on `v*` tags (`v0.8.0-alpha.8` through `v0.9.2-beta.8` published).
- [x] **P8.9 — Embed BPF object in `netwatchd`** · Deps: P8.1
  - Build: `build.rs` copies prebuilt `netwatch_ebpf.o` into `OUT_DIR`; `aya::include_bytes_aligned!` embeds it; `NETWATCH_EBPF_OBJECT` stays dev override only.
  - Files: `crates/netwatchd/build.rs`, `crates/netwatchd/src/ebpf.rs`, `crates/netwatchd/src/main.rs`.
  - Verify: embedded-object ELF test and no-object fallback path compile cleanly.
- [x] **P8.10 — Build BPF object via `xtask bpf`** · Deps: P8.9
  - Build: stable `RUSTC_BOOTSTRAP=1` + `rust-src` + prebuilt `bpf-linker` 0.13.0 build step (`NWP_BPF_NIGHTLY=1` optional); no `.o` committed to git.
  - Files: `xtask/src/main.rs`, `.github/workflows/ci.yml`, `.github/workflows/release.yml`.
  - Verify: CI and release workflows call `cargo run -p xtask -- bpf`.
- [x] **P8.11 — Clean-install verification script** · Deps: P8.10
  - Build: clean-install check script verified on host before `nfpm` consolidation; container smoke tests in `hardening.yml` + reusable release workflow.
  - Files: `packaging/tests/test-clean-install.sh`, `packaging/tests/test-helper.sh`.
  - Verify: scripts present and host clean-install recorded in `CHANGELOG.md` `v0.9.1-beta.2`.
- [x] **P8.12 — Restart active `netwatchd` on upgrade only** · Deps: P8.11
  - Build: `postinstall.sh` calls `systemctl restart` only when `systemctl is-active --quiet netwatchd.service` succeeds; never enables a stopped unit.
  - Files: `packaging/scripts/postinstall.sh`, `packaging/tests/test-upgrade.sh`.
  - Verify: `packaging/tests/test-upgrade.sh` runs in `hardening.yml` container matrix.

**Definition of Done — Phase 8:** install → onboard → monitor works from GitHub Releases with embedded eBPF collector and safe upgrade/uninstall; tags `v0.8.0-alpha.8` through `v0.8.10-alpha.8` published.

---

## Phase 9 — Diagnostics & accessibility (`v0.9.0-beta.1`)

*Goal: all degraded states are honest and recoverable; WCAG 2.2 AA contrast, keyboard nav, table fallbacks, and reduced motion pass.*

- [x] **P9.1 — `GET /diagnostics` + `GET /events` + modal** · Deps: P6.1
  - Build: S3 diagnostics payload (health checks, 40-row journal, DB metadata, `rejected_connections`, `last_rejected_uid`) and S4 paginated journal; `Diagnostics.tsx` with copy report and restart action.
  - Files: `crates/netwatch-api/src/diagnostics.rs`, `crates/netwatch-api/src/routes.rs`, `app/src/lib/screens/Diagnostics.tsx`.
  - Verify: diagnostics API tests and UI build pass.
- [x] **P9.2 — Degraded states end-to-end** · Deps: P9.1, P2.9
  - Build: honest rendering for no-daemon, no-eBPF, attach-failed, and auth-required states.
  - Files: `app/src/lib/stores/useDaemonStore.ts`, `app/src/lib/screens/{Live,Dashboard,Diagnostics}.tsx`.
  - Verify: `verify_degraded.sh` + mocked-bridge UI checks recorded.
- [x] **P9.3 — Daemon-stopped banner & recovery** · Deps: P9.2
  - Build: non-dismissible banner wired to disconnected/connecting states with Start daemon (`enable_monitoring`) and Open diagnostics actions.
  - Files: `app/src/App.tsx`, `app/src/lib/components/StatusChip.tsx`.
  - Verify: build and UI logic green.
- [x] **P9.4 — Automated WCAG 2.2 contrast check** · Deps: P0.6
  - Build: `tests/a11y/contrast.py` checking all light and dark token pairs in CI.
  - Files: `tests/a11y/contrast.py`, `.github/workflows/ci.yml`.
  - Verify: CI `a11y-check` job passes.
- [x] **P9.5 — Keyboard navigation, focus traps & SR labels** · Deps: P9.4
  - Build: skip link, arrow-key nav, focus return on modals, focus rings, accessible labels.
  - Files: `app/src/lib/components/linear/*`, `app/src/lib/screens/*`.
  - Verify: implemented per `DESIGN.md` v3.1 (manual live-row SR walkthrough still noted as optional check).
- [x] **P9.6 — Chart data-table fallbacks** · Deps: P4.6
  - Build: screen-reader `sr-only` data tables accompanying charts and live sparkline.
  - Files: `app/src/lib/components/TrafficChart.tsx`, `app/src/lib/components/AppUsageChart.tsx`.
  - Verify: present in chart components.
- [x] **P9.7 — Reduced motion & 200% zoom** · Deps: P9.5
  - Build: `prefers-reduced-motion` guards and overflow-safe `sr-only` CSS for 200% zoom.
  - Files: `app/src/tailwind.css`, `app/src/styles/linear-theme.css`.
  - Verify: code guards present; 200% zoom overflow verified.

**Definition of Done — Phase 9:** zero a11y blockers, degraded/recovery paths wired, and tag `v0.9.0-beta.1` published.

---

## Phase L — Live throughput, range presets & locked Linear UI

*Goal: 1 Hz live PC and per-app throughput (`Mbps`/`MB/s`), range presets (`1h`/`24h`/`7d`/`30d`/`cycle`), and finalized Linear Design System (`DESIGN.md` v3.1).*

- [x] **L-A1–A8 — Phase A live PC throughput & `no_collector` honesty** · Deps: P4.2
  - Build: docs updates, pure rate math (`rates.rs`), 1 Hz sysfs rate task, `Channel::Rates` (`net.rates`), Dashboard Network now card + 60-point sparkline, `speed_unit` setting (migration `0005_speed_unit.sql`), honest `EbpfState::NoCollector` status/chip.
  - Files: `crates/netwatch-core/src/rates.rs`, `crates/netwatchd/src/rates.rs`, `crates/netwatchd/src/db/migrations/0005_speed_unit.sql`, `app/src/lib/stores/rates.ts`, `app/src/lib/stores/rates.test.ts`, `app/src/lib/screens/Dashboard.tsx`.
  - Verify: `rates.test.ts` and Rust rate tests pass.
- [x] **L-OQ1 — 1-minute in-memory rate history (`GET /usage/rate-history`)** · Deps: L-A1–A8
  - Build: bounded 60-point `VecDeque` in `netwatch-common` exposed with `in_memory: true` (lost on restart).
  - Files: `crates/netwatch-common/src/lib.rs`, `crates/netwatch-api/src/routes.rs`.
  - Verify: unit and contract tests pass.
- [x] **L-OQ4 — Wi-Fi signal/link on U3** · Deps: L-A1–A8
  - Build: local sysfs Wi-Fi reader (returns `—` when missing, zero network calls).
  - Files: `crates/netwatch-api/src/interfaces_usage.rs`, `app/src/lib/fixtures/demo.ts`.
  - Verify: unit tests pass.
- [x] **L-B1 — Aya eBPF spike accepted** · Deps: L-A1–A8
  - Build: owner-run Motrix spike documented in `docs/spike-ebpf-report.md`.
  - Files: `docs/spike-ebpf-report.md`.
  - Verify: accepted 2026-11-20 (known gaps tracked under `G4`/`G5`).
- [x] **L-C1–C6 — Product collector, `live.apps`, & rollup persistence** · Deps: L-B1
  - Build: embedded `netwatch-ebpf` loader, BPF counters in `/status` & Diagnostics, `bpf_skb_cgroup_id` attribution, `.desktop` names, `live.apps` 1 Hz smoothed stream with `holdOrder`, episode + rollup persistence.
  - Files: `crates/netwatch-ebpf/src/main.rs`, `crates/netwatchd/src/ebpf.rs`, `crates/netwatchd/src/app_usage.rs`, `app/src/lib/stores/live-apps.ts`, `app/src/lib/stores/live-apps.test.ts`.
  - Verify: `live-apps.test.ts` and real-host collector verification in `docs/spike-ebpf-report.md` §Phase C.
- [x] **L-C7 — Real-host GUI check: Apps live speed columns** · Deps: L-C1–C6, G5
  - Build: verify `Apps.tsx` live speed columns and ~2 s `holdOrder` stabilization in desktop GUI against live root daemon. Fixed `Apps.tsx` to respect `holdOrder()` on `sortBy === 'speed'`, fixed Unattributed footer `colSpan={2}`, removed synthetic `MiniRowSpark`, and added `unescape_systemd_unit` in `app_names.rs` for `\x2d` scope names (`eba95fa`).
  - Files: `app/src/lib/screens/Apps.tsx`, `app/src/lib/stores/live-apps.ts`, `app/src/lib/stores/useDaemonStore.ts`, `crates/netwatch-common/src/app_names.rs`.
  - Verify: `[VERIFIED 2026-12-29 host]` rebuilt `/usr/bin/netwatchd` + `/usr/bin/net-watch-pro` (stale `/usr/local/bin/netwatchd` removed); `live.apps` WS streams 8 rows with `escaped=0` (`antigravity-app`, `org.chromium.Chromium`, `systemd-resolved.service`); UI gates + 31 Vitest + 9 `netwatch-common` tests green.
- [x] **L-C8 — Real-host GUI check: Live Connections rows** · Deps: L-C1–C6, P2.2, G5
  - Build: verify `Live.tsx` renders live IPv4 rows from `FLOWS` map episodes (protocol/ports via `a123084`, initial bytes via `c4f9ad0`, map eviction via `5c6548d`) and shows empty state only when idle. Fixed `useDaemonStore.ts` to parse `live.connections` array `snapshot` frames and apply `delta` frames (`eba95fa`).
  - Files: `app/src/lib/screens/Live.tsx`, `app/src/lib/stores/useDaemonStore.ts`, `crates/netwatchd/src/ebpf.rs`.
  - Verify: `[VERIFIED 2026-12-29 host]` rebuilt `/usr/bin/netwatchd` active (`ebpf=attached`, `recording=true`, `bpf_map_full=0`); `/api/v1/connections/live` returned 15/15 real IPv4 flows (`tcp: 8, udp: 7`, `nonzero_remote_port=15`, `escaped_names=0`, down from 4,073 leaked `"other"` rows); WS `live.connections` snapshot streaming cleanly.
- [x] **L-C9 — Degraded path honest everywhere** · Deps: L-C1–C6
  - Build: `NETWATCH_DISABLE_EBPF` and failed attach render honestly across chip, Dashboard, Live, Diagnostics.
  - Files: `app/src/lib/screens/{Dashboard,Live,Diagnostics}.tsx`, `spikes/ebpf-aya/verify_degraded.sh`.
  - Verify: verified via `verify_degraded.sh` and mocked-bridge UI checks.
- [x] **L-D1–D5 — Range presets, `Apps.tsx` & billing-cycle card** · Deps: L-A1–A8
  - Build: `1h`/`24h`/`7d`/`30d`/`cycle` presets persisted via `range_default` (migration `0006_range_default.sql`), IANA `Asia/Kolkata` midnight & cycle tests, `Minute15` buckets, `Apps.tsx` screen, billing-cycle card.
  - Files: `crates/netwatchd/src/db/migrations/0006_range_default.sql`, `crates/netwatch-api/src/range.rs`, `app/src/lib/screens/Apps.tsx`, `app/src/lib/screens/Dashboard.tsx`.
  - Verify: `range.rs` and U1/A1/A3 API tests pass.
- [x] **L-UI — Locked Linear Design System (`DESIGN.md` v3.1)** · Deps: P0.5, P0.6
  - Build: solid matte `#1C1C1C`/`#F8F9FA` surfaces, Royal blue accent (`#346AFE`/`#2563EB`), zero green/teal hues, `.shadow-card`, 13 primitives, 9 React screens, automated `check-linear.mjs` + `contrast.py` gates, `docs/color-audit.md`.
  - Files: `DESIGN.md`, `docs/color-audit.md`, `app/src/styles/{linear-theme,app-accent}.css`, `app/scripts/check-linear.mjs`, `tests/a11y/contrast.py`.
  - Verify: tags `v0.9.2-beta.6` & `v0.9.2-beta.7` published; `check:linear` and `contrast.py` pass.
- [x] **DEV-1 — Debug-only license key generator & override** · Deps: P6.2
  - Build: `xtask license-dev-key` minting ephemeral Ed25519 `NWP1-...` keys and debug-only `NETWATCH_LICENSE_PUBLIC_KEY` override (compiled out of release builds).
  - Files: `xtask/src/main.rs`, `crates/netwatch-core/src/license.rs`.
  - Verify: release binary ignores override; local test documented in `CHANGELOG.md` `v0.9.1-beta.2`.

**Definition of Done — Phase L:** 1 Hz PC/app speeds, range presets, and locked Linear UI (`DESIGN.md` v3.1) shipped and host-verified (`L-C7`, `L-C8`). *(Complete.)*

---

## Phase 10 — Beta hardening, Stage 0 gaps & audit fixes (`v0.9.2-beta.5`–`beta.9`)

*Goal: close Stage 0 audit gaps, verify harnesses/security, and release the 13 unreleased audit/branding commits past `v0.9.2-beta.8`.*

### 10A · Hardening harnesses & Stage 0 gaps

- [x] **P10.1 — Accuracy harness (CI seeded)** · Deps: P4.2
  - Build: seeded 6-bucket accuracy harness comparing daemon API against expected profile.
  - Files: `tests/accuracy/accuracy.py`, `.github/workflows/hardening.yml`.
  - Verify: runs in `hardening.yml` (measured ratio 0.960).
- [x] **P10.2 — Performance budget harness (CI)** · Deps: P10.1
  - Build: samples `/proc` CPU/RSS p95 under seeded load against ≤3% CPU / ≤150 MB RSS budget.
  - Files: `tests/integration/perf_budget.py`, `.github/workflows/hardening.yml`.
  - Verify: runs in `hardening.yml` (`cpu_p95` ~0%, `rss_p95` ~25 MB).
- [x] **P10.3 — 1-year retention soak test (CI)** · Deps: P7.1
  - Build: seeds 1,401,600 rollups + 292,000 endpoint rows and verifies DB < 1.5 GiB.
  - Files: `tests/integration/soak.py`, `.github/workflows/hardening.yml`.
  - Verify: runs in `hardening.yml` (DB ~0.113 GiB).
- [x] **P10.4 — Distro container smoke matrix** · Deps: P8.2
  - Build: `hardening.yml` runs upgrade/uninstall script smoke tests across `ubuntu:24.04`, `archlinux:latest`, `fedora:41`; `release.yml` runs `nfpm` container smoke tests via `zvirox/release-workflows`. (Manual VM matrix retired.)
  - Files: `.github/workflows/hardening.yml`, `.github/workflows/release.yml`.
  - Verify: matrix configured in both workflows.
- [x] **P10.5 — Security review** · Deps: P8.1
  - Build: review systemd sandbox, `peer.rs` socket authorization, API surface, Tauri CSP, license verifier; delete stale `auth.rs`; tighten `UMask=0077`; add future privileged component review policy.
  - Files: `docs/security-review.md`, `crates/netwatch-api/src/peer.rs`, `packaging/systemd/netwatchd.service`.
  - Verify: findings documented and dispositions tracked in `docs/security-review.md`.
- [x] **G1 — Reconcile IPv6 documentation** · Deps: none
  - Build: document that IPv6 bytes are counted per app via `BYTES`, while per-connection IPv6 flows are not tracked (`D8`, reverted in `2249397`).
  - Files: `docs/decisions.md`, `CHANGELOG.md`, `README.md`.
  - Verify: no doc claims per-connection IPv6 flow tracking. *(Code doc comment cleanup tracked in `AUD-13`.)*
- [x] **G2 — Reconcile spike report vs tracker** · Deps: S.5
  - Build: align `Phase S` and `L-C1`–`L-C6` with `docs/spike-ebpf-report.md` evidence.
  - Files: `CHECKLIST.md`, `docs/spike-ebpf-report.md`.
  - Verify: verified items matched to spike sections.
- [x] **G3 — Live-eBPF host attribution, CPU & RSS run** · Deps: P10.1, P10.2
  - Build: execute `tests/host/attribution.py` with live eBPF attached on physical hardware (not seeded mock data). *(2026-12-29 verified on rebuilt `/usr/bin/netwatchd` PID `190250`: 60.5 s `live.apps` run gave **CPU `0.21%`**, **RSS `16,292 -> 16,544 KiB` (~16.2 MiB, down 12× from `191,500 KiB` / `VmHWM 376 MiB`)**, `92.3%` of stream / `92.5%` of NIC attributed (`1,516,001` vs `1,511,818` B = 100.3%), `map_full=0`; `today` `94.5%`, `1h` `91.6%`. Also fixed `fetch_expired_rows` `ORDER BY c.last_seen_at, c.id` to use `idx_connections_last_seen` instead of 13.7 s `SCAN c`.)*
  - Files: `tests/host/attribution.py`, `crates/netwatchd/src/db.rs`, `crates/netwatchd/src/main.rs`, `docs/spike-ebpf-report.md`.
  - Verify: `[VERIFIED 2026-12-29 host]` recorded in `docs/spike-ebpf-report.md` §Stage 0 Host Checks.
- [x] **G4 — Upload GSO undercount spike (`D9`)** · Deps: S.5
  - Build: run `tests/host/gso-spike.py` as root (60 s iperf3 upload, GSO on vs off) to investigate ~42 B/pkt NIC vs `cgroup_skb` egress gap. *(2026-12-29: **`ethtool -k wlan0` (`rtw88_8822ce`) confirmed `generic-segmentation-offload: off` and `tcp-segmentation-offload: off [fixed]`**; `ethtool -K wlan0 gso on` exits 1. With GSO already off, a 2 s `live.apps` sample reproduced **`42.7 B/pkt` gap** (`2,891` NIC vs `1,952` attributed, 22 pkts), refuting GSO as the cause on `wlan0`. Updated `gso-spike.py` to sample `live.apps` and handle non-toggleable drivers. **Owner approved `D9` option 3 (2026-12-29):** disclose the ~42 B/pkt per-packet egress gap in UI/docs and update sum-check gate in `TR-1`.)*
  - Files: `tests/host/gso-spike.py`, `PLAN.md` (`D9`).
  - Verify: `[VERIFIED 2026-12-29]` GSO refuted on `wlan0`; `D9` option 3 approved by owner (`TR-1` unblocked).
- [ ] **G5 — Remaining host acceptance tests (`#4`, `#6`)** · Deps: L-C1–C6
  - Build: run live-throughput acceptance tests `#4` (Motrix torrent/UDP) and `#6` (daemon restart ≤5 s UI recovery) on physical Linux hardware. Test `#9` (zero outbound with collector) **PASS** (`ss -tunp`, 2026-12-29).
  - Files: `PLAN.md` (this slice), `docs/spike-ebpf-report.md`.
  - Verify: both `#4` and `#6` recorded as PASS/FAIL with measured numbers.
- [x] **G6 — Retire VM release-package matrix** · Deps: none
  - Build: replace manual VM testing with automated CI clean containers + physical host runs.
  - Files: `docs/ROADMAP.md`, `docs/security-review.md`, `.github/workflows/hardening.yml`.
  - Verify: recorded across planning docs.
- [x] **G7 — Harden Polkit helper error handling** · Deps: P8.5
  - Build: remove silent `|| true`; fail non-zero with explicit stderr on `usermod` or drop-in failures.
  - Files: `packaging/polkit/enable-monitoring`, `tests/host/polkit-helper.sh`.
  - Verify: `tests/host/polkit-helper.sh` passes 5/5 failure paths.
- [x] **G8 — License expiry recheck on every entitlement read** · Deps: P6.3, D14
  - Build: `license::current()` returns `free` whenever stored Pro `expires_at` has passed, so exports/filters/retention stop granting Pro without restart (commit `28f266e`).
  - Files: `crates/netwatch-api/src/license.rs`, `crates/netwatch-api/src/history.rs`, `crates/netwatch-api/src/settings.rs`, `crates/netwatch-api/src/routes.rs`.
  - Verify: `expired_pro_key_reads_as_free_after_expiry` unit test passes.

### 10B · Unreleased audit & branding fixes (post-`v0.9.2-beta.8`)

- [x] **AUD-1–12 — Completed audit fixes on `main`** · Deps: P10.5
  - Build: runtime license expiry recheck (`28f266e`), sampler baseline rollback on DB failure (`490e5f8`), peer-gated `/health` + unified warn range + drop unused deps (`28c8ae0`), bridge real API field names (`69196be`), bounded bridge client threads (`7e360df`), BPF map eviction of closed flows (`5c6548d`), direct export encoding without `Value` copy (`738282b`), split DB writer/read pool (`57c4768`), IPv4 proto/port parsing (`a123084`), `process_flows` refactor (`83e1c74`), async `systemctl` (`2488e6f`), unified 3D rounded-square logo/icons (`8eb9af1`).
  - Files: `crates/netwatch-{api,core,ebpf,d}/**`, `app/public/*`, `app/src-tauri/icons/*`, `docs/assets/net-watch-pro-logo.png`, `API.md`, `docs/api-contract.md`.
  - Verify: committed on `main` (`8eb9af1`..`2488e6f`).
- [x] **AUD-13 — Unreleased changelog & optional patch tag (`P10.6`)** · Deps: AUD-1–12
  - Build: stale doc comments cleaned (`crates/netwatch-ebpf/src/main.rs`, `crates/netwatch-common/src/lib.rs`, `packaging/systemd/netwatchd.service`, `packaging/tests/test-clean-install.sh`); `CHANGELOG.md` `[Unreleased]` updated for all 22 commits since `v0.9.2-beta.8` and compare/release link refs brought up to `v0.9.2-beta.8`. Optional `v0.9.2-beta.9` tag not cut yet (Phase 10 DoD still awaits `G5 #4/#6`).
  - Files: `CHANGELOG.md`, `Cargo.toml`, `app/package.json`, `app/src-tauri/tauri.conf.json`.
  - Verify: `[VERIFIED 2026-12-29]` `CHANGELOG.md` matches `git log v0.9.2-beta.8..HEAD`; clean comments.

**Definition of Done — Phase 10:** `G1`, `G2`, `G6`, `G7`, `G8`, `P10.1`–`P10.5`, and `AUD-1–12` complete; `G3`, `G4`, `G5`, and `AUD-13` closed; beta feedback triaged.

---

## Phase 11 — Starship Control bridge integration

*Goal: expose live, read-only Net Watch Pro telemetry to Starship Control over same-UID Unix socket and `--mcp` stdio.*

- [x] **BRG-1 — `starship-plugin` SDK & manifest builder** · Deps: P8.1
  - Build: `build_nwp_bridge` and `build_nwp_bridge_for_socket` in `netwatch-api`.
  - Files: `crates/netwatch-api/src/starship_bridge.rs`.
  - Verify: unit tests pass in `cargo test -p netwatch-api`.
- [x] **BRG-2 — Live daemon-backed telemetry tools & `--mcp` stdio** · Deps: BRG-1
  - Build: real HTTP-over-UDS queries against `/run/netwatch-pro/api.sock` for `nwp.status`, `nwp.interfaces`, `nwp.connections`, `nwp.network.capture_packets`, `network.query_top_talkers`, and `network.audit_connections`; `--mcp` stdio entrypoint; fixed field names (`69196be`).
  - Files: `crates/netwatch-api/src/starship_bridge.rs`, `app/src-tauri/src/main.rs`, `API.md`.
  - Verify: shipped in `v0.9.2-beta.8` (`7cdb6ca`, `7ee4666`) + audit fix `69196be`.
- [x] **BRG-3 — Desktop-hosted UDS bridge server** · Deps: BRG-2
  - Build: `serve_nwp_starship_socket()` serving `$XDG_RUNTIME_DIR/starship/bridges/nwp.sock` (same-UID `peer_cred()`, bounded client threads `7e360df`) and publishing `$XDG_DATA_HOME/starship/plugins/nwp.json`.
  - Files: `crates/netwatch-api/src/starship_bridge.rs`, `app/src-tauri/src/main.rs`.
  - Verify: wired at startup in `app/src-tauri/src/main.rs:461–474`.
- [x] **BRG-4 — Reconcile host process (desktop vs `netwatchd`) & docs** · Deps: BRG-3
  - Build: ratified desktop-hosted UDS (`app/src-tauri/src/main.rs`) + `--mcp` stdio as final host process (keeps user-session `$XDG_RUNTIME_DIR`/`$XDG_DATA_HOME`, same-UID `SO_PEERCRED`, and `starship-plugin` outside root `netwatchd` while preserving `D1a` allowlist). Updated `AGENTS.md` §1 line 6, `API.md` v1.11 §7 (incl. exact endpoint table matching `starship_bridge.rs`), and `ARCHITECTURE.md`. Verified all 6 tools are strictly read-only (`GET`-only).
  - Files: `AGENTS.md`, `API.md`, `ARCHITECTURE.md`, `PLAN.md`.
  - Verify: `[VERIFIED 2026-12-29]` docs match `app/src-tauri/src/main.rs` and `crates/netwatch-api/src/starship_bridge.rs` with zero stale prototype wording.

**Definition of Done — Phase 11:** every exposed Starship tool serves live read-only daemon telemetry and `AGENTS.md`/`API.md` accurately describe the bridge host process.

---

## Phase 12 — Release & packaging audit alignment

*Goal: finish remaining hygiene items from the release & packaging audit (matrix below).*

- [x] **REL-1 — Replace custom deb/rpm/AUR scripts with `packaging/nfpm.yaml`** · Deps: P8.2
  - Build: delete legacy `packaging/{deb,rpm,arch}` and `.tar.gz`/AUR release outputs; build `.deb`, `.rpm`, and `.pkg.tar.zst` strictly from `packaging/nfpm.yaml`.
  - Files: `packaging/nfpm.yaml`, `packaging/scripts/*`.
  - Verify: legacy dirs absent; `nfpm.yaml` covers all 3 native packages.
- [x] **REL-2 — Delegate release build/signing/smoke to `zvirox/release-workflows`** · Deps: REL-1
  - Build: configure `.github/workflows/release.yml` calling `linux-release.yml` with `extra_binaries_cmd` for `xtask bpf` + `netwatchd`, Tauri build, and `nfpm_config`.
  - Files: `.github/workflows/release.yml`.
  - Verify: releases `v0.9.2-beta.5`–`beta.8` tagged against this workflow.
- [x] **REL-3 — Version parity across manifests** · Deps: REL-2
  - Build: keep `Cargo.toml`, `app/package.json`, and `app/src-tauri/tauri.conf.json` aligned (`0.9.2-beta.8`).
  - Files: `Cargo.toml`, `app/package.json`, `app/src-tauri/tauri.conf.json`.
  - Verify: all three manifests read `0.9.2-beta.8`.
- [x] **REL-4 — Standardized binary paths, icons, polkit, desktop & systemd layout** · Deps: REL-1
  - Build: `/usr/bin/net-watch-pro`, `/usr/bin/netwatchd`, `/usr/libexec/netwatch-pro/enable-monitoring`, Polkit policy, `netwatchd.service`, desktop file, hicolor icons (32/128/256/512).
  - Files: `packaging/nfpm.yaml`.
  - Verify: all `src:` paths present in manifest.
- [ ] **REL-5 — Pin release workflow SHA & verify `deb` `polkit` dep** · Deps: REL-2
  - Build: pin `.github/workflows/release.yml` from `@v1` to a reviewed commit SHA; check whether `overrides.deb.depends` in `packaging/nfpm.yaml` should declare `polkitd` / `pkexec` (currently only `rpm` and `archlinux` declare `polkit`).
  - Files: `.github/workflows/release.yml`, `packaging/nfpm.yaml`, `PLAN.md`.
  - Verify: SHA pin active, `deb` onboarding deps confirmed, and packaging matrix below matches repo state.

**Definition of Done — Phase 12:** locked `nfpm` release pipeline is SHA-pinned and runtime deps are consistent across all 3 distro overrides.

---

## Phase 13 — Trust (`v0.9.3`, target Dec 20, 2026 — past target)

*Goal: make measurement limits, collector health, and database integrity completely transparent to users.*

- [ ] **TR-1 — Ship `D9` option 3 upload gap disclosure & revised sum-check gate** · Deps: G4
  - Build: disclose the known ~42 B/pkt per-packet egress gap (WiFi L2/driver overhead; GSO refuted on `wlan0`) in UI tooltips/docs and update sum-check gate (`D9` option 3, approved 2026-12-29).
  - Files: `app/src/lib/screens/{Dashboard,Apps}.tsx`, `TESTING.md`, `PLAN.md` (`D9`).
  - Verify: owner-approved disclosure live and documented; sum-check gate updated.
- [ ] **TR-2 — Verify locked `nfpm` container smoke tests across release tags** · Deps: P10.4, REL-5
  - Build: confirm `.deb`, `.rpm`, and `.pkg.tar.zst` install, validate desktop entry, and remove cleanly across `ubuntu:22.04`, `ubuntu:24.04`, `fedora:latest`, and `archlinux:latest`.
  - Files: `.github/workflows/release.yml`, `.github/workflows/hardening.yml`.
  - Verify: green CI container matrix runs attached to release tag.
- [ ] **TR-3 — IPv6 header-parsing spike (`bpf_skb_load_bytes`)** · Deps: P2.1
  - Build: test reading IPv6 addresses and transport headers in `cgroup_skb` via `bpf_skb_load_bytes` (avoiding rejected `local_ip6`/`remote_ip6` ctx offsets per `D8`).
  - Files: `spikes/ebpf-aya/**`, `docs/spike-ebpf-report.md`, `docs/decisions.md` (`D8`).
  - Verify: verifier result and accuracy logged as `[VERIFIED]` or `[REFUTED]`; only promote to `FLOWS` if passed.
- [ ] **TR-4 — Dedicated Monitoring Health & Self-Diagnostics screen** · Deps: P9.1
  - Build: promote Diagnostics modal details into a full screen (Catalogue 23): collector status, attach mode, capability drops, kernel BTF status, permission diagnostics, plain-language remediation.
  - Files: `app/src/lib/screens/Diagnostics.tsx`, `crates/netwatch-api/src/diagnostics.rs`.
  - Verify: disabling eBPF or missing permissions shows clear remediation steps on all 4 test distros.
- [ ] **TR-5 — Data Attribution Transparency view** · Deps: TR-1, TR-4
  - Build: in-app guide (Catalogue 23) explaining socket packet accounting, loopback exclusions, GSO effects, and host-vs-router/ISP discrepancies.
  - Files: `app/src/lib/screens/Diagnostics.tsx` (or help section), `app/src/lib/components/linear/*`.
  - Verify: every metric explains derivation using locked Linear primitives.
- [ ] **TR-6 — `nwp check` CLI diagnostic command** · Deps: P4.1
  - Build: introduce `nwp` CLI binary (none exists in `Cargo.toml` yet) with `nwp check` verifying SQLite rollups consistency against raw counters and offering safe repair guidance (Catalogue 22).
  - Files: `Cargo.toml`, `crates/nwp-cli/` (or `crates/netwatch-cli/`), `docs/API.md`.
  - Verify: detects intentionally corrupted rollup rows and reports exact mismatch; no network calls.

**Definition of Done — Phase 13:** user breaking the collector (no permission / no eBPF) sees what is wrong and how to fix it; `nwp check` validates rollups; tag `v0.9.3` pre-release published.

---

## Phase 14 — Plan (`v0.10.0`, target Jan 24, 2027)

*Goal: turn historical rollups into actionable budgets, forecasts, alerts, heatmaps, leaderboards, and headless CLI export.*

- [ ] **PL-1 — Smart Budget System** · Deps: P6.9, TR-6
  - Build: quotas for total/upload/download, per-app and per-interface budgets, warning (80%)/critical (95%)/max thresholds, remaining and daily allowance (Catalogue 7, 8).
  - Files: `crates/netwatch-core/src/budgets.rs`, `crates/netwatch-api/src/budgets.rs`, `app/src/lib/screens/Settings.tsx`, `DATABASE.md`.
  - Verify: Day 1 seeded cycle triggers warnings at exact configured percentages.
- [ ] **PL-2 — Usage Forecasting** · Deps: PL-1
  - Build: linear + weekday-weighted projection for month-end, weekly, budget exhaustion date, overage cost, and FUP tracking with visible formulas and historical inputs (Catalogue 7).
  - Files: `crates/netwatch-core/src/`, `crates/netwatch-api/src/`, `app/src/lib/screens/Dashboard.tsx`.
  - Verify: 7-day replay forecast error displayed in UI alongside formula inputs.
- [ ] **PL-3 — Enhanced Desktop Notifications** · Deps: PL-1, PL-2
  - Build: threshold-crossing alerts, quiet hours, deduplication, and projected overage warnings (Catalogue 11, 23).
  - Files: `app/src/lib/stores/budgets.ts`, `app/src-tauri/src/`.
  - Verify: 10 GB budget alerts exactly at 8.0 GB (80%) and respects quiet hours.
- [ ] **PL-4 — Usage Leaderboard** · Deps: P5.1
  - Build: top apps ranked by total, upload, download, and peak throughput (Catalogue 18).
  - Files: `crates/netwatch-api/src/apps.rs`, `app/src/lib/screens/Apps.tsx`.
  - Verify: sort matches SQL totals across ranges.
- [ ] **PL-5 — Usage Heatmaps** · Deps: P4.4
  - Build: GitHub-style daily calendar heatmap, hourly distribution, and weekday pattern derived from rollups (Catalogue 17).
  - Files: `crates/netwatch-api/src/timeline.rs`, `app/src/lib/screens/Dashboard.tsx` (or analytics view), `app/src/lib/components/*`.
  - Verify: heatmap values match rollup totals and re-theme cleanly in dark/light modes.
- [ ] **PL-6 — CLI & headless export (`nwp status`, `top`, `export`)** · Deps: TR-6
  - Build: scriptable `nwp status`, `nwp top --json`, and `nwp export` (CSV/JSON) over peer-credential Unix socket (Catalogue 13, 23).
  - Files: `crates/nwp-cli/**` (or `crates/netwatch-cli/**`).
  - Verify: `nwp top --json` conforms to public schema in <200 ms on 90 days of history.
- [ ] **PL-7 — Compact Monitor Mode & Tray Indicator** · Deps: P7.5
  - Build: enhanced StatusNotifierItem tray menu showing live speeds plus compact floating view using locked Linear tokens (Catalogue 11).
  - Files: `app/src-tauri/src/tray.rs`, `app/src/App.tsx`.
  - Verify: compact toggle works without spawning extra daemons or breaking Wayland/X11.

**Definition of Done — Phase 14:** seeded budget alerts fire accurately, forecast math and error display in UI, `nwp` CLI works within 200 ms, and tag `v0.10.0` pre-release published.

---

## Phase 15 — Explore (`v0.11.0`, target Mar 7, 2027)

*Goal: deep forensic inspection, app profiles, comparisons, basic network identity, tiered archives, and portable backup/restore.*

- [ ] **EX-1 — Network Forensic Explorer** · Deps: P3.2, TR-3
  - Build: filter/search by app, IP, port, protocol, state, duration, volume, LAN/WAN, loopback filter, listening sockets, service names (IPv4; IPv6 only if `TR-3` passed) (Catalogue 4).
  - Files: `crates/netwatch-api/src/history.rs`, `app/src/lib/screens/History.tsx`, `DATABASE.md`.
  - Verify: multi-column filter over seeded 100k connections returns in <500 ms.
- [ ] **EX-2 — App Network Profile Page** · Deps: P5.4
  - Build: lifetime total, daily average, peak rate, connection count, network-active time, trend, up/down ratio; sessions explicitly labelled as **cgroup lifetime** (`D12`, Catalogue 1, 2).
  - Files: `crates/netwatch-api/src/apps.rs`, `app/src/lib/screens/AppDetail.tsx`.
  - Verify: UI explicitly states "Session duration represents cgroup lifetime."
- [ ] **EX-3 — Traffic Comparison Studio** · Deps: P4.4, P5.3
  - Build: side-by-side comparison of apps, time periods, interfaces, and up vs down (Catalogue 16).
  - Files: `crates/netwatch-api/src/`, `app/src/lib/screens/*`.
  - Verify: comparisons reconcile with U1/A1 totals.
- [ ] **EX-4 — Network Identity Basics** · Deps: P7.4
  - Build: interface/gateway switching history, new network detection, user-set trust/metered flag (Catalogue 10).
  - Files: `crates/netwatchd/src/sampler.rs`, `crates/netwatch-api/src/interfaces.rs`, `DATABASE.md`.
  - Verify: switching interfaces records transition without outbound calls.
- [ ] **EX-5 — Smart History Archive** · Deps: P7.1
  - Build: configurable retention per data type, tiered downsampling (15 m for 90 d, daily for 1 y) preserving totals, archive size view (Catalogue 22).
  - Files: `crates/netwatch-core/src/retention.rs`, `crates/netwatchd/src/pruner.rs`, `app/src/lib/screens/Settings.tsx`.
  - Verify: downsampled totals match raw totals to the byte.
- [ ] **EX-6 — Portable Backup & Restore** · Deps: EX-5
  - Build: full SQLite database backup/restore with pre-restore checksum & integrity validation (Catalogue 13, 23).
  - Files: `crates/netwatch-api/src/`, `crates/nwp-cli/`, `app/src/lib/screens/Settings.tsx`.
  - Verify: backup restored on clean machine reproduces per-app totals to the byte.

**Definition of Done — Phase 15:** 100k-row forensic filter <500 ms, backup/restore byte-exact, cgroup-session wording accurate, and tag `v0.11.0` pre-release published.

---

## Phase 16 — Release candidate hardening (`v1.0.0-rc.1`, target Apr 4, 2027)

*Goal: freeze features, run sustained real-host soak tests, refresh security review, and finalize documentation.*

- [ ] **RC-1 — Strict feature freeze** · Deps: EX-1–EX-6
  - Build: freeze feature additions; allow bug fixes and doc/test fixes only.
  - Files: repo-wide.
  - Verify: release branch/tag policy enforced.
- [ ] **RC-2 — Locked native package verification** · Deps: REL-5, RC-1
  - Build: verify `.deb`, `.rpm`, and `.pkg.tar.zst` via `packaging/nfpm.yaml` with embedded eBPF object across clean CI containers (`ubuntu:22.04`, `ubuntu:24.04`, `fedora:latest`, `archlinux:latest`).
  - Files: `packaging/nfpm.yaml`, `.github/workflows/release.yml`.
  - Verify: install, service start, desktop validation, and clean purge pass in CI containers.
- [ ] **RC-3 — Security review refresh** · Deps: RC-1
  - Build: refresh [docs/security-review.md](docs/security-review.md) and maintainer-script hardening checks.
  - Files: `docs/security-review.md`, `.github/workflows/hardening.yml`.
  - Verify: zero open P0/P1 security findings.
- [ ] **RC-4 — 14-day continuous host soak test** · Deps: RC-2
  - Build: run daemon on physical hardware with eBPF attached for 14 days including daemon restarts.
  - Files: `tests/integration/soak.py` / host report.
  - Verify: zero crashes, zero data loss, CPU ≤3.0%, RSS ≤150 MiB flat.
- [ ] **RC-5 — Final documentation suite** · Deps: RC-1
  - Build: complete User Guide, Known Limits, migration notes, offline troubleshooting manual, and updated screenshots.
  - Files: `README.md`, `docs/*.md`, `.github/assets/screenshots/*`.
  - Verify: no placeholders or broken links.

**Definition of Done — Phase 16:** zero P0/P1 bugs, 14-day soak passes inside perf budget, and tag `v1.0.0-rc.1` pre-release published.

---

## Phase 17 — General availability (`v1.0.0`, target Apr 25, 2027)

*Goal: ship stable GA v1.0.0 with signed native packages and verified zero-outbound privacy promise.*

- [ ] **GA-1 — PRD §11 Definition of Done sign-off** · Deps: RC-4, RC-5
  - Build: sign off every `PRD.md` §11 DoD `#1–#8` item with physical hardware evidence.
  - Files: `PRD.md`, `PLAN.md`.
  - Verify: all DoD items checked with recorded evidence.
- [ ] **GA-2 — Signed GA GitHub Release** · Deps: GA-1, RC-2
  - Build: publish non-prerelease `v1.0.0` with `.deb`, `.rpm`, `.pkg.tar.zst`, `SHA256SUMS`, and `SHA256SUMS.sig`. (AUR/apt/dnf repos remain retired.)
  - Files: `.github/workflows/release.yml`, `packaging/nfpm.yaml`.
  - Verify: signatures verify against release public key and container smoke checks pass.
- [ ] **GA-3 — Production release notes & zero-outbound proof** · Deps: GA-1
  - Build: publish final `CHANGELOG.md` entry and release notes documenting zero-outbound verification.
  - Files: `CHANGELOG.md`.
  - Verify: release notes match actual shipped behavior.
- [ ] **GA-4 — Tag `v1.0.0` & open post-1.0 planning** · Deps: GA-2, GA-3
  - Build: push annotated `v1.0.0` tag and confirm GitHub release is marked stable (not prerelease).
  - Files: git tag `v1.0.0`.
  - Verify: stable release live on GitHub Releases.

**Definition of Done — Phase 17:** all Phases 0 through 17 checked with evidence; `v1.0.0` stable GA published.

---

## Post-1.0 roadmap phases (one new data source per release)

> **Prerequisite:** requires owner approval of `D10`–`D13` and a pre-implementation entry in [docs/security-review.md](docs/security-review.md) for any privileged component or new capability.

### Phase 18 — Insight (`v1.1`, target Jun 2027)
*New data source: local statistical baselines + `systemd-logind` D-Bus `IdleHint`/`LockedHint`.*

- [ ] **IN-1 — Local baseline engine & anomaly alerts** · Deps: GA-4 *(Catalogue 3, 14)*
- [ ] **IN-2 — Idle Activity Investigator (`systemd-logind` D-Bus)** · Deps: IN-1 *(Catalogue 19)*
- [ ] **IN-3 — Explainable Application Activity Score (0–100, no "risk" labels)** · Deps: IN-1 *(Catalogue 2)*
- [ ] **IN-4 — Application Traffic Fingerprinting (factual metrics)** · Deps: IN-1 *(Catalogue 21)*

### Phase 19 — Destinations (`v1.2`, target Aug 2027)
*New data source: passive local DNS response observation (DoH/DoT labelled "unknown"; security review required first).*

- [ ] **DS-1 — Passive DNS observer + security review** · Deps: GA-4 *(Catalogue 6)*
- [ ] **DS-2 — Domain tracking & destination leaderboard** · Deps: DS-1 *(Catalogue 6, 18)*
- [ ] **DS-3 — Optional offline IP geolocation DB (off by default)** · Deps: DS-1 *(Catalogue 6, `D12`)*

### Phase 20 — Network Health (`v1.3`, target Oct 2027)
*New data source: unprivileged ICMP/UDP active probes + wireless nl80211 stats (security review required first).*

- [ ] **NH-1 — Latency, jitter, packet loss & gateway health probes** · Deps: GA-4 *(Catalogue 9)*
- [ ] **NH-2 — Contextual Wi-Fi/SSID network profiles & per-network budgets** · Deps: NH-1, EX-4 *(Catalogue 10)*

### Phase 21 — Time Machine (`v1.4`, target Dec 2027)
*New data source: unified local event store.*

- [ ] **TM-1 — Scrubbable Network Time Machine playback** · Deps: IN-1, DS-2 *(Catalogue 5, 15)*
- [ ] **TM-2 — Multi-entity event correlation engine** · Deps: TM-1 *(Catalogue 20)*
- [ ] **TM-3 — Scheduled PDF reports & chart exports** · Deps: TM-1 *(Catalogue 13)*

### Phase 22 — Desktop Adapters (`v1.5`, target Q1 2028)
*New data source: compositor / desktop environment adapter layers.*

- [ ] **DA-1 — Wayland layer-shell widgets, GNOME/KDE panels** · Deps: GA-4 *(Catalogue 11)*
- [ ] **DA-2 — Global hotkeys & quick-view panels** · Deps: DA-1 *(Catalogue 11)*

### Phase 23 — Control & Extend (`v2.0+`, target Q2 2028 — conditional, owner approval required)
*New data source: isolated standalone `netwatch-guard` nftables daemon + unprivileged user-space plugins.*

- [ ] **CE-1 — Owner decision on whether traffic control belongs in NWP (`D13`)** · Deps: GA-4
- [ ] **CE-2 — Standalone `netwatch-guard` blocking daemon (fail-open, separate Polkit)** · Deps: CE-1 *(Catalogue 12)*
- [ ] **CE-3 — Unprivileged user-space hooks/webhooks & layout composition** · Deps: CE-1 *(Catalogue 23)*

---

## Decisions ledger (merged from `docs/decisions.md`)

| ID | Status | Decision summary | Code / spec impact |
|---|---|---|---|
| **D1** | APPROVED (2026-11-15) | Unix domain socket + `SO_PEERCRED` UID allowlist (`D1a`); no bearer token or loopback TCP | `crates/netwatch-api/src/peer.rs`, `AUTH_SECURITY.md` |
| **D2** | APPROVED (2026-11-15) | `usage_endpoint_day` daily rollup table with top-N cap per app/day | `0003_rollups.sql`, `retention.rs` |
| **D3** | APPROVED (2026-11-15) | Headline total from kernel sysfs counters + explicit Unattributed row | `sampler.rs`, `usage.rs`, `Dashboard.tsx` |
| **D4** | APPROVED (2026-11-15) | 15-minute base rollup grain; IANA timezone & `billing_cycle_day` at query time | `calendar.rs`, `range.rs`, `timeline.rs` |
| **D5** | APPROVED (2026-11-15) | Cgroup-derived app identity first; `exe_path` non-unique fallback | `attribution.rs`, `app_names.rs` |
| **D6** | APPROVED (2026-11-15) | MVP positioning: metered data-usage tracking; budgets/alerts in MVP | `PRD.md`, `P6.9` |
| **D7** | APPROVED (2026-11-15) | Single full-time builder (40+ h/week); hour estimates labelled estimates | Timeline sizing |
| **OQ4** | DECIDED (2026-11-19) | Minimal read-only in-memory demo mode after onboarding failure | `app/src/lib/fixtures/demo.ts`, `P8.6` |
| **L-OQ1** | DECIDED (2026-11-19) | 60-point 1-min in-memory rate history (lost on restart, labelled honestly) | `GET /usage/rate-history` |
| **L-OQ2** | DECIDED (2026-11-19) | `mbps` default `speed_unit`; `mbytes` selectable | `0005_speed_unit.sql` |
| **L-OQ3** | DECIDED (2026-11-19) | Ship partial attribution with explicit "TCP only" label if needed | `Live.tsx`, `Apps.tsx` |
| **L-OQ4** | DECIDED (2026-11-19) | Wi-Fi signal/link from local sysfs (`—` when missing); `wireless/link` unit `[HYPOTHESIS]` | `interfaces_usage.rs` |
| **D8** | REVERTED (2026-11-21) | Per-connection IPv6 reverted (`2249397`, verifier rejected ctx offsets); IPv6 counted per app in `BYTES` | `crates/netwatch-ebpf/src/main.rs`; spike tracked in `TR-3` |
| **D9** | APPROVED (2026-12-29) | Option 3: GSO refuted on `wlan0` (`rtw88_8822ce`); disclose ~42 B/pkt per-packet egress gap in UI/docs and revise sum-check gate | Unblocks `TR-1` (`G4` closed) |
| **D10** | **PROPOSED** (pending owner) | Scope boundary: `v1.0` adds zero new data sources | Governs Phases 13–17 |
| **D11** | **PROPOSED** (pending owner) | Post-1.0 release sequence (`v1.1` → `v2.0`, 1 data source per release) | Governs Phases 18–23 |
| **D12** | **PROPOSED** (pending owner) | Reshape 7 catalogue items for Linux/Wayland truthfulness & zero-outbound | See Vision & Reshaped Items below |
| **D13** | **PROPOSED** (pending owner) | Isolate traffic controls (`netwatch-guard`) & plugins to `v2.0+` | Governs Phase 23 |
| **D14** | APPROVED (2026-11-23) | 100% free through `v1.0`; `G8` expiry recheck mandatory before any paid tier | Implemented in `28f266e` (`G8`) |

---

## Architecture, packaging & naming matrix (merged from `docs/release-audit.md`, refreshed)

| Aspect | Current repo state | Notes |
|---|---|---|
| **GitHub repo** | `zvirox/net-watch-pro` | Release workflow delegates to `zvirox/release-workflows@v1` (pin SHA in `REL-5`) |
| **Current version** | `0.9.2-beta.8` | Exact match in `Cargo.toml`, `app/package.json`, `app/src-tauri/tauri.conf.json` |
| **Installed binaries** | `/usr/bin/net-watch-pro` (GUI `netwatch-app`), `/usr/bin/netwatchd` (daemon) | Root helper: `/usr/libexec/netwatch-pro/enable-monitoring` |
| **Tauri identity** | `productName: "Net Watch Pro"`, identifier `pro.netwatch.app` | Bundler inactive; `nfpm` handles all packaging |
| **Systemd & Polkit** | `netwatchd.service` (hardened, disabled by default), `pro.netwatch.enable-monitoring.policy` | Dev unit: `netwatchd-dev.service` |
| **Desktop & icons** | `/usr/share/applications/net-watch-pro.desktop`, hicolor `32/128/256/512` | Updated branding icons in commit `8eb9af1` |
| **Runtime deps** | `deb`: `libwebkit2gtk-4.1-0`, `libgtk-3-0`, `libayatana-appindicator3-1` *(check `polkit` in `REL-5`)* · `rpm`: `webkit2gtk4.1`, `gtk3`, `libayatana-appindicator-gtk3`, `polkit` · `archlinux`: `webkit2gtk-4.1`, `gtk3`, `libayatana-appindicator`, `polkit` | From `packaging/nfpm.yaml` |
| **Packages shipped** | `.deb`, `.rpm`, `.pkg.tar.zst` + `SHA256SUMS` / `.sig` | AppImage, Flatpak, tarballs, AUR `PKGBUILD` retired |
| **Secrets** | `SIGNING_KEY`, `SIGNING_KEY_ID`, `SIGNING_PASSPHRASE`, `GITHUB_TOKEN` | No runtime API secrets (`D1a` peer-cred) |
| **Latest release gap** | 13 commits past `v0.9.2-beta.8` unreleased | Tracked in `AUD-13` |

---

## Vision map & reshaped items (merged from `docs/ROADMAP.md` §7–§8)

| # | Vision section | Delivered in | # | Vision section | Delivered in |
|---|---|---|---|---|---|
| 1 | Deep Application Intelligence | v0.11, v1.1 | 13 | Reporting, Automation, Export | v0.10, v0.11, v1.4 |
| 2 | Application Behavior Score | v0.11, v1.1 | 14 | Network Intelligence Engine | v1.1 |
| 3 | Anomaly Detection and Alerts | v1.1 | 15 | Network Time Machine | v1.4 |
| 4 | Network Forensic Explorer | v0.11, v1.2 | 16 | Traffic Comparison Studio | v0.11, v1.3, v1.4 |
| 5 | Connection Timeline & Investigation | v1.2, v1.4 | 17 | Usage Heatmap | v0.10 |
| 6 | Domain and Destination Intelligence | v1.2 | 18 | Usage Leaderboard | v0.10, v1.2 |
| 7 | Forecasting and Usage Planning | v0.10 | 19 | Idle Activity Investigator | v1.1 |
| 8 | Smart Budget System | v0.10 | 20 | Event Correlation Engine | v1.4 |
| 9 | Network Performance Intelligence | v1.3 | 21 | Application Traffic Fingerprinting | v1.1 |
| 10 | Network Profiles and Context | v0.11, v1.3 | 22 | Smart History Archive | v0.9.3, v0.11 |
| 11 | Interface and System Integration | v0.10, v1.5 | 23 | Additional Ultimate-Level Features | v0.9.3–v0.10, v0.11, v1.4, v2.0 |
| 12 | Advanced Traffic Controls | v2.0 (approval req.) | | | |

**Reshaped for Linux truthfulness & zero-outbound (`D12`):**

| Vision item | Reshaped implementation |
|---|---|
| Foreground vs background usage | `systemd-logind` D-Bus `active`/`idle`/`locked` (X11 focus optional only) |
| Application session tracking | Kernel cgroup lifetime (labelled explicitly) |
| Traffic classification | Heuristic estimate with rule & confidence shown |
| Activity scoring | Explainable weighted sum of measured factors (no "threat"/"risk" labels) |
| Domain intelligence | Passive local DNS only; DoH/DoT labelled `"unknown"` |
| Desktop overlays & widgets | Wayland layer-shell / GNOME & KDE panel adapters |
| Destination location lookup | Optional offline DB (MaxMind/IP2Location), disabled by default |

---

## Release gate summary

| Gate | Requirement |
|---|---|
| `*-alpha.N` | Phase DoD ticked; native `nfpm` packages on GitHub Releases |
| `*-beta.N` | Container smoke matrix green; zero a11y blockers; crash-free ≥99.5% |
| `v1.0.0` | `PRD.md` §11 DoD `#1–#8` signed with physical hardware evidence; signed GA packages; zero-outbound verified |

**Release sequence (`AGENTS.md` §6):** verify all phase slices + DoD → update `CHANGELOG.md` → check off release slice → commit (`docs(release): ...`) → annotated tag → push commit + tag → publish GitHub Release (`--prerelease` until `v1.0.0`).

---

## Critical path & dependency summary

```text
P0.1 → P0.2 → P1.1 → P1.2 → P1.3 → P1.4 → P1.5 → P1.6 → P1.7 → P1.8
P0.3 → P0.4 → P0.5 → P0.6 → P0.7
P0.2 → S.1 → S.2 → S.3 → S.4 → S.5 → P2.1 → P2.2 → P2.3 → P2.5 → P2.6 → P2.7 → P2.10
P1.1 → P2.4 → P3.1 → P3.2 → P3.3/P3.4/P3.5/P3.6/P3.7
P3.1 → P4.1/P4.2 → P4.3/P4.4/P4.5 → P4.7 → P4.8 → P4.9
P4.2 → P5.1 → P5.2/P5.3 → P5.4 → P5.5/P5.6
P3.1 → P6.1 ; P2.4 → P6.2 → P6.3 → P6.4 → P6.5 → P6.8 ; P6.3 → P6.6 → P6.7 ; P7.2 → P6.9
P4.1 + P6.2 → P7.1 ; P6.4 → P7.2 → P7.3/P7.4/P7.7 ; P1.8 → P7.5 ; P4.6 → P7.6
P1.8 → P8.1 → P8.2–P8.4 → P8.5 → P8.6 ; P8.2 → P8.7/P8.8 ; P8.1 → P8.9 → P8.10 → P8.11 → P8.12
P6.1 → P9.1 → P9.2 → P9.3 ; P0.6 → P9.4 → P9.5 → P9.7 ; P4.6 → P9.6
P4.2 → L-A1–A8 → L-B1 → L-C1–C6 → L-C7/L-C8 (host GUI) ; L-A1–A8 → L-D1–D5
P10.1–P10.5 + G1–G8 + AUD-1–12 → AUD-13
BRG-1 → BRG-2 → BRG-3 → BRG-4
REL-1 → REL-2 → REL-3/REL-4 → REL-5
# Remaining v1.0 critical path
G4 → TR-1 → TR-5 ; TR-4 → TR-5 ; P4.1 → TR-6 → PL-6 ; P2.1 → TR-3 → EX-1
P6.9 + TR-6 → PL-1 → PL-2/PL-3 ; P5.1 → PL-4 ; P4.4 → PL-5 ; P7.5 → PL-7
EX-1–EX-6 → RC-1 → RC-2/RC-3/RC-4/RC-5 → GA-1 → GA-2/GA-3 → GA-4
# Post-1.0 (gated on D10–D13 + security-review.md)
GA-4 → Phase 18 (v1.1) / Phase 19 (v1.2) / Phase 20 (v1.3) → Phase 21 (v1.4)
GA-4 → Phase 22 (v1.5) ; GA-4 → CE-1 → Phase 23 (v2.0+)
```

**Parallelizable:** `G5` (`#4`/`#6`), `REL-5`, and `TR-3` (IPv6 spike) are independent and can execute in parallel. Once `TR-6` lands, `PL-1`–`PL-7` can split across backend/CLI and UI tracks.

---

## Post-v1 backlog & deferred items outside the active queue

| Item | Reason deferred / gated | Revisit after |
|---|---|---|
| **D9–D13 owner sign-off** | Still marked `PROPOSED` in `docs/decisions.md` | Before Phase 13 / Post-1.0 |
| **Historical tags `v0.1.0-alpha.1`–`v0.3.0-alpha.3`** | Never published; superseded by later alpha/beta tags | Leave untagged (do not retroactively mutate history) |
| **Q6 eBPF VM matrix & manual VM package matrix** | Retired by owner directive (`G6`); CI containers + host runs govern | Permanently retired |
| **AUR / Flatpak / AppImage / tarballs / apt & dnf repos** | Retired by locked `nfpm` policy (`83e3ae0`) | Permanently retired |
| **Paid Pro commercial rollout** | Free through `v1.0` (`D14`); `G8` expiry recheck now implemented (`28f266e`) | Post-`v1.0` |
| **Firewall / app blocking (`netwatch-guard`) & plugins** | Trust-model change (`D13`); requires `docs/security-review.md` entry + owner approval | Phase 23 (`v2.0+`) |
| **DNS observation & active ICMP/UDP probes** | New privileged/probe data sources (`D10`, `D11`); require security review entries | Phases 19–20 (`v1.2`–`v1.3`) |
