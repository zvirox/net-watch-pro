# Changelog

All notable changes to Net Watch Pro are documented here.

Format: [Keep a Changelog](https://keepachangelog.com/en/1.1.0/) ·
Versioning: SemVer with pre-release tags `vX.Y.Z-alpha.N` / `-beta.N` (PLAN.md §1).
Categories: Added / Changed / Fixed / Removed / Security.

---

## [Unreleased]

### Added
- **Per-app budgets (`S10`, migration `0007_app_budgets.sql`)**: Added `app_budgets` table and `GET`/`PUT`/`DELETE /api/v1/apps/{id}/budget` (`A5`) endpoints (`89e3347`).
- **Tunnel/WireGuard double-count deduplication (`R6`)**: Added `is_physical_kind`, `is_tunnel_kind`, and `should_count_in_total` in `netwatch-core::interfaces`, wired into `rates`, `usage`, and `budgets` (`89e3347`).
- **Live Connections sort selector & `Frozen` pill**: Added `sortBy` (`rate|total|app|protocol`) selector and `Frozen` `StatusPill` when paused in `Live.tsx` (`a69c6b8`).
- **Tray fallback unit tests (`R5`) & Docker smoke harness (`R1`)**: Extracted `TrayAction` helpers with tests in `app/src-tauri/src/tray.rs` and added `tests/docker/run_checks.sh` replacing retired VM tests (`89e3347`).

### Changed
- **Unified branding icons**: Updated app logo and desktop/Tauri icons to the unified 3D rounded-square design (`8eb9af1`).
- **Split SQLite writer/read pool (`audit #9`)**: Split writer and read pools in `netwatchd` and moved read-only pollers (`usage`, `rates`, `service`) onto the read pool (`57c4768`, `ae9591a`).
- **Direct export encoding (`audit #7`)**: Encoded exports directly from rows without intermediate `Value` copies (`738282b`).
- **Async `systemctl` sync (`audit #9` follow-up)**: Ran `systemctl` asynchronously so daemon startup never stalls (`2488e6f`).
- **Collector refactor (`audit #12`)**: Split `process_flows` by responsibility and cleared the `ihl` warning (`83e1c74`).
- **Cleanup (`audit #10`/`#11`)**: Unified warn range and dropped unused dependencies (`28c8ae0`).
- **Planning docs consolidated into `PLAN.md`**: Merged `CHECKLIST.md`, `docs/ROADMAP.md`, `docs/decisions.md`, `docs/release-audit.md`, and `docs/LIVE-THROUGHPUT-PLAN.md` into `PLAN.md`, removed duplicate docs, synced active docs, and cleaned stale comments (`562399d`).

### Fixed
- **Runtime license expiry recheck (`audit #1`, `G8`)**: Rechecked `expires_at` on every entitlement read so expired Pro keys revert to `free` without restart (`28f266e`).
- **Sampler baseline rollback (`audit #2`)**: Rolled back counter baselines when DB persistence fails so bytes are not lost (`490e5f8`).
- **BPF closed-flow eviction (`audit #4`)**: Evicted closed flows from the `FLOWS` map (`5c6548d`).
- **Starship bridge field names & thread cap (`audit #5`/`#6`)**: Read real API field names for capture deltas/status and bounded concurrent bridge client threads (`69196be`, `7e360df`).
- **IPv4 protocol & port parsing (`audit #8`)**: Parsed real IPv4 protocol and port fields in the eBPF collector (`a123084`).
- **Live Connections & Apps UI (`L-C7`/`L-C8`)**: Fixed `live.connections` array `snapshot`/`delta` parsing in `useDaemonStore.ts`, respected `holdOrder()` on `sortBy === 'speed'` in `Apps.tsx`, removed synthetic `MiniRowSpark`, and unescaped systemd `\xHH` unit names in `app_names.rs` (`eba95fa`).
- **Boot compaction memory spike & 13.7 s startup scan (`G3`)**: Bounded `compact_old_connections()` to `COMPACT_BATCH = 5_000` rows per transaction with `BTreeMap` endpoint dedup (RSS dropped from `191 MiB` / `376 MiB` peak to `~13–16 MiB`), and changed `fetch_expired_rows` to `ORDER BY c.last_seen_at, c.id` to use `idx_connections_last_seen` (startup dropped from `13.69 s` to `6 ms`) (`ae9591a`, `2ccdbbf`).
- **Host verification harnesses (`G3`/`G4`)**: Updated `tests/host/attribution.py` to sample 1 Hz `live.apps` ticks with exact `dt` integration (`ae9591a`), and updated `tests/host/gso-spike.py` to sample `live.apps` and handle fixed-off GSO drivers (`07e0969`).

### Security
- **Peer-gated `/health` contract (`audit #3`)**: Gated `/health` behind peer-credential authorization (`28c8ae0`).

### Verified & Decided
- **`G3` host run PASS**: CPU `0.21%`, RSS `16,292 -> 16,544 KiB` (`13.2 MiB` after index fix), `92.3%` stream / `92.5%` NIC attributed, `map_full=0`, `6 ms` startup (`2ccdbbf`, `07e0969`).
- **`G4` closed (`D9` option 3 approved 2026-12-29)**: GSO refuted on `wlan0` (`rtw88_8822ce`); ~42 B/pkt per-packet egress gap will be disclosed in UI/docs under `TR-1` (`07e0969`, `e4a374f`).

## [v0.9.2-beta.8] — 2026-12-13

### Added
- **Live Starship Control Plugin Bridge (`starship-plugin`)**: Wired `netwatch_api::starship_bridge` into `net-watch-pro` for both `--mcp` stdio mode and live desktop Unix domain socket serving (`$XDG_RUNTIME_DIR/starship/bridges/nwp.sock`, same-UID `peer_cred()` checked), publishing `$XDG_DATA_HOME/starship/plugins/nwp.json`.
- **Real `netwatchd` Telemetry Tooling**: Replaced hardcoded stub responses in `nwp.network.capture_packets`, `network.query_top_talkers`, and `network.audit_connections` with live HTTP-over-UDS queries to `/run/netwatch-pro/api.sock` (`/api/v1/apps`, `/api/v1/connections/live`, `/api/v1/status`, `/api/v1/usage/summary`).

### Fixed
- Resolved `clippy::map_unwrap_or` lints in `netwatch-api` and `netwatch-app`.

## [v0.9.2-beta.7] — 2026-11-26

### Changed
- **Shared Linear Palette & Royal Blue Accent (`DESIGN.md` v3.1)**: Migrated all surfaces, borders, semantic chips, ECharts series, and modal backdrops to the shared Linear token sheet (`app/src/styles/linear-theme.css`, `#1C1C1C` dark charcoal / `#F8F9FA` light) paired with Net Watch Pro's Royal blue primary accent (`app/src/styles/app-accent.css`, `#346AFE` dark / `#2563EB` light).
- **Zero Green/Teal & Dynamic Runtime Charts**: Replaced all green/teal tokens with `--sky` / `--sky-text` / `--chip-sky` across status indicators, set download/upload chart colors to `--primary` / `--orange`, ordered per-app chart series (`--primary`, `--sky`, `--amber`, `--pink`, `--gray`), enabled `.shadow-card` across dark and light cards, and wired `MutationObserver` on `data-theme` in ECharts components for live theme switching without hex literals.
- **Automated Design & Contrast Gates**: Updated `app/scripts/check-linear.mjs` to enforce the frozen `linear-theme.css` checksum, Royal blue `app-accent.css`, green-hue (`75°–170°`) and retired/foreign-color bans, `.shadow-card` rule, and allowed alpha tokens; updated `tests/a11y/contrast.py` to verify all 23 WCAG 2.2 pairs in dark and light themes (`46/46` passing).

### Documentation
- Added pre-migration color inventory (`docs/color-audit.md`) and updated `DESIGN.md` (v3.1) and `AGENTS.md` palette rules.

## [v0.9.2-beta.6] — 2026-11-25

### Added / Changed
- **Final & Locked Linear Design System (`DESIGN.md` v3.0)**: Completed full UI implementation on React 19 + Tailwind CSS v4 + Zustand + ECharts using strict solid matte surfaces (`#050505` / `#111213` / `#1A1B1E` / `#202128` dark, `#F3F4F6` / `#FFFFFF` / `#F4F5F7` light), 1px hairline borders, zero blur/translucency/glow/dark-shadow, `1280x800` default / `1024x640` minimum undecorated Tauri window, `TitleBar`-only `ThemeToggle` with pre-paint `ui-theme` script, 13 primitives in `app/src/lib/components/linear/`, and all 9 React screens (`Onboarding`, `Dashboard`, `Live`, `History`, `Apps`, `AppDetail`, `Diagnostics`, `Settings`, `Upgrade`).
- **Automated Linear & Accessibility Gates**: Added `npm --prefix app run check:linear` (`app/scripts/check-linear.mjs`) and updated `tests/a11y/contrast.py` to enforce all 28 light/dark contrast pairs cleanly.

### Fixed
- Fixed `useDaemonStore` synchronous initial listener registration so browser/preview startup no longer triggers `TypeError: Cannot read properties of undefined (reading 'onboardingDismissed')`.
- Fixed demo fixture totals, `Apps.tsx` traffic-share clamping (`<= 100%`), `History.tsx` sub-day timestamp formatting on bar charts, and `AppUsageChart.tsx` stacked donut legend layout preventing label clipping.

### Documentation
- Audited and synchronized `DESIGN.md` (locked v3.0 spec; removed Svelte/glass/tentative UI planning), `AGENTS.md`, `CHECKLIST.md`, `PLAN.md`, `FEATURES.md`, `ARCHITECTURE.md`, `PRD.md`, `SETUP.md`, `TESTING.md`, `CONTRIBUTING.md`, `MCP.md`, `AUTH_SECURITY.md`, `docs/ROADMAP.md`, and `README.md` with verified codebase state (including clarifying that `crates/netwatch-api/src/starship_bridge.rs` is a standalone prototype library module not yet spawned by `netwatchd`).

## [v0.9.2-beta.5] — 2026-11-24

### Added
- **Linear UI Foundation & Migration**: Migrated frontend shell to React 19 + Tailwind CSS v4 + Zustand with custom undecorated window chrome and dark/light tokens (`DESIGN.md`).
- **ECharts Real-Time Visuals**: Integrated Linear-themed real-time bandwidth and traffic flow analytics charts.
- **Packaging & CI Matrix**: Standardized reusable release pipeline (`packaging/nfpm.yaml` + `zvirox/release-workflows`) producing `.deb`, `.rpm`, and `.pkg.tar.zst` distributions alongside `SHA256SUMS`.
- **Starship Control Bridge Module (Prototype)**: Added `starship-plugin` JSON-RPC bridge module (`crates/netwatch-api/src/starship_bridge.rs`) with unit tests (not yet spawned inside `netwatchd` runtime).

### Documentation

- Roadmap to v1.0 (`docs/ROADMAP.md`): merged approved roadmap plan establishing
  five data layers (L0–L4), priority rubric (P0–P4), testable release gates,
  gated milestones from beta.5 to v1.0.0, and post-1.0 sequence (v1.1 to v2.0).
- Feature catalogue (`docs/FEATURE-CATALOGUE.md`): indexed all 23 vision catalogue
  sections mapped to their target releases.
- Decision log (`docs/decisions.md`): corrected D8 (IPv6 per-connection flow tracking
  reverted in commit 2249397; per-app byte accounting retained); recorded proposed
  decisions D9 (upload accounting GSO spike), D10 (v1.0 no new data source), D11
  (post-1.0 release sequence), D12 (reshaping catalogue items for truthful presentation),
  D13 (separation of traffic controls/plugins to v2.0+), and D14 (free pricing through
  v1.0; G8 key expiry recheck precondition).
- Plan tracker (`CHECKLIST.md`): added Stage 0 (beta.5) tracking gaps G1–G8, added
  sections for v0.9.3, v0.10, v0.11, v1.0.0-rc.1, and v1.0.0; reconciled L-C1–L-C8
  and Phase S against real-host evidence in `docs/spike-ebpf-report.md`.
- Live throughput plan (`docs/LIVE-THROUGHPUT-PLAN.md` §9): added Status column to
  acceptance tests marking verified host checks and unrun tests (Stage 0 G5).
- Security review (`docs/security-review.md`): added policy requiring security review
  entry prior to implementing future privileged components (DNS observation, active
  probes, `netwatch-guard`, plugins).
- Readme overview (`README.md`): added Known limits section covering IPv6 flow scope,
  upload undercount, and tested distribution matrix; linked `docs/ROADMAP.md`.

## [v0.9.2-beta.4] — 2026-11-21

Public beta: security hardening, dedicated Polkit onboarding helper, Vitest UI test suite, export safety caps, and per-app IPv6 accounting.

### Security

- API socket now enforces `SO_PEERCRED`: connections from UIDs outside
  `/etc/netwatch-pro/allowed-uids` (plus root, the daemon's own UID and
  `SUDO_UID`) are dropped before HTTP is parsed. Previously the allowlist was
  written at onboarding but never read, so group membership alone granted full
  API access (D1a). New `NETWATCH_ALLOWED_UIDS_FILE` override.
- Dedicated Polkit action (`pro.netwatch.enable-monitoring`) and root helper
  (`/usr/libexec/netwatch-pro/enable-monitoring`): replaces arbitrary `pkexec sh -c`
  onboarding execution with a dedicated binary. Validates `PKEXEC_UID` numerically,
  appends idempotently to `/etc/netwatch-pro/allowed-uids` without dropping existing
  users, writes systemd socket group drop-in, and starts `netwatchd.service`.
- Tauri bridge: HTTP method is an exact allowlist and the API path/query reject
  whitespace, control characters and non-ASCII before being written into the raw
  request line (request-smuggling hardening).
- CSP no longer allows the retired loopback `127.0.0.1:7897` origins.
- CSV exports prefix text cells that start with `= + - @ TAB CR` with `'` so a
  process named `=HYPERLINK(...)` cannot run as a spreadsheet formula.
- Peer stats & rejection tracking: daemon records `rejected_connections` count and
  `last_rejected_uid` in `/api/v1/diagnostics` (S3) with rate-limited warn logs (1/min max).
  Early socket drops are mapped to `auth-invalid` without reconnect spam.

### Added

- Vitest UI test suite (`npm test`): added 26 unit tests across 6 test suites covering
  byte/rate formatters, rates store staleness and negative unattributed rate regressions,
  live-apps `holdOrder` stabilization, budget percentage clamping, client reconnect
  exponential backoff (capped at 16s), and export job transitions.
- Export safety limits: enforced 100,000-row query cap (`LIMIT 100001` returning 400
  `QUERY_INVALID`), 48 MiB memory buffer cap, and max 5 concurrent export jobs (`RATE_LIMITED` 429).
- Literal search escaping: escaped `%`, `_`, and `\` wildcards with `ESCAPE '\'` in
  History and Export queries.
- IPv6 traffic accounting: IPv6 bytes counted per app; per-connection IPv6 not tracked
  (kernel verifier rejected cgroup_skb context reads; see docs/decisions.md D8).

### Fixed

- Per-app live rates divide by the measured interval (not an assumed 1 s) and
  the first collector read is a baseline, so a delayed tick no longer inflates
  speeds.
- Onboarding status health-check: checks `/api/v1/status` after the helper runs and displays
  specific error details and a retry button on authorization failure instead of false success.

## [v0.9.1-beta.3] — 2026-11-21

Release-pipeline fix over `v0.9.1-beta.2`: the release workflow now installs
the prebuilt `bpf-linker` 0.13.0 binary instead of compiling it (hosted runners
lack `llvm-config` for LLVM 23), so the signed `.deb`/`.rpm` artifacts are
produced and attached.

## [v0.9.1-beta.2] — 2026-11-21

Patch beta: per-socket live connections plus fixes for the first beta's
Dashboard/Live/History defects. Install from the release artifacts or the
AUR `-git` package; no manual eBPF steps are needed.

### Added

- Beta hardening harnesses: accuracy (≥95% attributed), perf-budget (≤3% CPU / ≤150 MB RSS p95), seeded 1-year retention soak (<1.5 GiB), and a documented security review with CI distro-container smoke jobs (owner-approved deviation from the VM matrix).
- Owner-only debug license test path: `NETWATCH_LICENSE_PUBLIC_KEY` (debug builds only) and `cargo run -p xtask -- license-dev-key [expiry]` to mint ephemeral Ed25519 test keys. Release binaries still verify only the embedded public key. Verified locally: free → Pro → free activation, expired-key rejection, and release-build override rejection.
- Per-socket live connections: the cgroup_skb programs maintain a cookie-keyed
  `FLOWS` map, and the daemon turns it into episode rows so Live and History
  show real traffic. IPv4 only; PID shows "—" when unresolved; flows close on
  idle timeout (no measured close callback).
- Self-contained eBPF collector: the object is embedded in `netwatchd` at build
  time, so packaged installs attach without a separate object file (P8.9–P8.11).
- Clean-install verification script and an eBPF dev-override contract. The host
  check is **[VERIFIED 2026-11-20]** on Arch/CachyOS after `makepkg -si` and the
  onboarding pkexec: no runtime object file, daemon restarted from the installed
  binary, `/status` `ebpf=attached` and `recording=true`.

### Changed

- Package upgrades restart `netwatchd` when it is active, so a new binary
  replaces the running one instead of serving stale API behavior. A stopped
  unit is never enabled or started by an upgrade.
- `NETWATCH_EBPF_OBJECT` is now a dev-only override; packaged builds need no
  runtime object path. AUR recipe gains `rust-src`, a pinned `bpf-linker` 0.13.0
  build step, `pkgrel=2`, and a regenerated `.SRCINFO`.

---

## [v0.9.0-beta.1] — 2026-11-20

Public beta: diagnostics and accessibility gate.

### Added

- `GET /api/v1/diagnostics` (S3) with health checks, a 40-row `daemon_events`
  journal excerpt and DB metadata; checks the API cannot honestly perform
  (service-unit state, kernel/BTF compatibility) report `skip` with a detail.
  `GET /api/v1/events` (S4) paginates the same journal with level/code filters.
- Diagnostics modal (checks ✓/✗/—, journal, Copy report, Restart daemon), a
  non-dismissible daemon-stopped banner with Start daemon / Open diagnostics,
  and focus return on both modals.
- Remembered range presets, the Apps list screen, per-range totals, and the
  billing-cycle card (Phase L D).

### Changed

- DESIGN.md 1.5: `border-strong`, light `text-disabled`, light chart series
  3/4/muted and the light axis label now meet the §9.1 WCAG AA ratios.
- Accessibility: accessible names on collapsed sidebar links, arrow-key nav,
  focus rings on selects and retry links, sr-only data table for the live
  sparkline, reduced-motion row fades, and a 200%-zoom reflow fix for sr-only
  tables. Lighthouse accessibility score is 1.0.
- A stdlib contrast checker (`tests/a11y/contrast.py`) runs in CI on both themes.

### Fixed

- Negative "Unattributed" values on the Dashboard: `saturating_sub` only
  clamps at integer bounds, not at zero; the gap is now explicitly clamped,
  and negative byte counts render as "—" rather than raw integers.
- Live screen crashed as soon as rows appeared: `displayAppName()` called
  itself recursively instead of reading `row.app.name`.
- Live now loads the REST `/connections/live` snapshot when WS subscribe
  fails; `net.rates`/`live.apps` report "Unavailable" instead of waiting
  forever; early subscribe calls no longer flip the client into reconnect.
- History refreshes when opened (and while empty) instead of only on daemon
  reconnect; polling no longer resets keyset pagination.
- Guard against negative budget percentages and rate values; copy report no
  longer copies literal `null`.
- The daemon-stopped banner no longer leaves the UI on a blank screen when the
  socket is unreachable.

**Phase 10 harness verification:** accuracy ratio 0.960 (≥0.95 gate), perf
p95 CPU 0.00% / RSS ~25 MB under seeded load, 1-year seeded DB 0.113 GiB
(<1.5 GiB), container smoke workflow added (not the VM matrix).

**Verification:** `cargo fmt --check`, `cargo clippy --workspace --all-targets
-- -D warnings`, `cargo test --workspace` (59 API tests, all workspace suites
green), `python3 tests/a11y/contrast.py` (34 pairs pass in both themes),
`npm run check` (0 errors/0 warnings), `npm run lint`, `npm run build`,
Lighthouse accessibility 1.0, plus browser-rendered checks of the diagnostics
modal, degraded chip, stopped banner, focus return, 200% zoom and collapsed
sidebar names. Real-daemon end-to-end for every permission path and a
`prefers-reduced-motion` emulation remain owner/manual checks.

---

## [v0.8.10-alpha.8] — 2026-11-19

Patch release: the daemon can see host network interfaces again.

### Fixed

- Removed `PrivateNetwork=yes` from the hardened unit. It placed the monitor
  in an empty network namespace, so `/sys/class/net` had no host interfaces and
  the sampler recorded nothing — Dashboard stayed empty even while the UI was
  connected and the status chip said "Monitoring".

---

## [v0.8.9-alpha.8] — 2026-11-19

Patch release: fixes the WebSocket link between the UI and daemon.

### Fixed

- The Tauri bridge built a manual WebSocket upgrade request without
  `Sec-WebSocket-Key`, so tungstenite 0.30 rejected every handshake. The app
  stayed on "Connecting…" with no live data or settings. Required upgrade
  headers are now supplied; verified `ws_clients: 1` on the running daemon.
- The client also sets `connected` immediately after the connect invoke, so a
  missed state event can no longer trap it in a reconnect loop.

---

## [v0.8.8-alpha.8] — 2026-11-19

Patch release: fixes the UI stuck in "Connecting…" after onboarding.

### Fixed

- `daemon_connect` is now idempotent. Onboarding calls `authorize()` after the
  app already connected; previously that returned "already connected" and every
  subsequent reconnect failed, leaving the status chip on "Connecting…" and
  preventing settings/history from loading.

---

## [v0.8.7-alpha.8] — 2026-11-19

Patch release: fixes all UI→daemon REST calls from the installed app.

### Fixed

- The Tauri bridge was stripping `/api/v1` before sending requests, so every
  REST call (including onboarding's health check) returned 404. The full
  versioned path is now sent unchanged, and percent-encoded query strings are
  preserved and validated.

---

## [v0.8.6-alpha.8] — 2026-11-19

Patch release: daemon can set its socket group under the hardened unit.

### Fixed

- Added `CAP_CHOWN` to the unit's capability bounding set. Without it the
  daemon failed at startup with `cannot set socket group: Operation not
  permitted` and exited with status 5, so onboarding never became healthy.

---

## [v0.8.5-alpha.8] — 2026-11-19

Patch release: production binaries now embed the UI correctly.

### Fixed

- Release builds enable Tauri's `custom-protocol` feature. Without it, plain
  `cargo build --release` produced a dev-mode binary that tried to load the
  Vite dev URL (`127.0.0.1:5173`) and showed "Connection refused" even after a
  successful install. Applied to both the AUR PKGBUILD and release workflow.

---

## [v0.8.4-alpha.8] — 2026-11-19

Patch release: AUR builds now clear all makepkg toolchain flags for Rust.

### Fixed

- AUR `PKGBUILD` clears `CFLAGS`/`CXXFLAGS`/`LDFLAGS` in `build()`, not just
  `LDFLAGS`. makepkg's `-fno-plt`/`--as-needed` flags were breaking bundled
  SQLite in `sqlx_macros` (`undefined symbol: sqlite3_free` on CachyOS).

---

## [v0.8.3-alpha.8] — 2026-11-19

Patch release: fixes AUR builds on CachyOS/Arch.

### Fixed

- AUR `PKGBUILD` now clears makepkg's `LDFLAGS` for the Rust build;
  `-Wl,--as-needed` was dropping bundled SQLite symbols from `sqlx_macros`
  and caused `undefined symbol: sqlite3_free`.

---

## [v0.8.2-alpha.8] — 2026-11-19

Patch release: fixes the AUR source bundle checksum.

### Fixed

- Regenerated `PKGBUILD`/`.SRCINFO` sha256 for `net-watch-pro-git.install`
  after the P8.7 uninstall changes, so `makepkg` source validation passes.
- `makepkg --nobuild --nodeps` now validates all sources successfully.

---

## [v0.8.1-alpha.8] — 2026-11-19

Patch release: onboarding now makes the API socket accessible immediately.

### Fixed

- The one-time pkexec step now sets `NETWATCH_API_GID` to the desktop user's
  primary group (and adds the user to the `netwatch` group), so the `0660`
  socket can be reached without logging out and back in. The allowed-UID list
  remains the peer-credential authorization boundary.
- No other behavior changed; packages and signatures are rebuilt from this tag.

---

## [v0.8.0-alpha.8] — 2026-11-19

First installable alpha: `.deb`, `.rpm` and AUR `net-watch-pro-git` sources are
published with GPG-signed release assets. Still a source/build-level alpha —
hosted apt/dnf repositories remain deferred until after beta (PLAN F-10).

### Added

- **Hardened systemd unit (P8.1):** sandboxing, capability bounding and
  systemd-managed state/runtime directories; dev unit kept separately.
- **Debian/RPM/AUR packages (P8.2–P8.4):** maintainer scripts create the
  `netwatch` socket group and GID drop-in, leave the unit disabled for
  onboarding, and share one desktop entry/unit definition.
- **Onboarding (P8.5):** first-run gate with a single pkexec prompt that
  registers the desktop UID and enables the daemon, plus health polling.
- **Failure path + demo mode (P8.6):** actionable onboarding guidance, retry,
  and a read-only in-memory demo with a persistent Demo mode badge (OQ4).
- **Uninstall contract (P8.7):** service files removed and data deleted by
  default; `/etc/netwatch-pro/keep-data` opts in to retaining data.
- **Release workflow (P8.8):** tag-triggered build, detached GPG signatures for
  every artifact plus `SHA256SUMS`, public key asset, and a clean-runner deb
  install/uninstall smoke test.

### Changed / fixed

- The API socket is now created `0660` owned by the desktop group via
  `NETWATCH_API_GID` (with `SUDO_GID` fallback), instead of root-only `0755`.

### Verification

Workspace tests 141 passed, Clippy clean; UI checks clean; RPM built and
inspected; uninstall harness 6/6; systemd security score 2.9 OK; package
signing verified with a locally generated test key.

### Known open items

- eBPF attach remains blocked by kernel `-EPERM`; the daemon uses `/sys`
  interface counters and degraded events.
- Live pkexec/systemd, GUI tray and clean-VM installs were not exercised in
  this environment; they are covered by CI once this tag is pushed.

---

## [v0.7.0-alpha.7] — 2026-11-18

Source-only alpha completing the Phase 7 system slice: retention, settings,
interfaces, tray and persisted theming.

### Added

- **Retention pruner (P7.1):** core cutoff/tier math, an hourly daemon task with
  a first pass at boot, deletion of expired `connections` and `usage_endpoint_day`
  rows, soft-delete of stale apps, and preserved rollups. The configured value is
  re-clamped to 90/365 days against the current license on every pass.
- **Settings screen (P7.3):** keyboard-navigable §8.7 tabs for General, Data,
  Budgets, Interfaces, Daemon, License and About, plus a token-only Switch
  primitive (§7.13).
- **Interfaces I1/I2 + UI (P7.4):** list all interfaces with U3 bytes and flags,
  validated boolean PATCH with 404/400 handling, a status broadcast on exclusion
  changes, and a Settings tab with Metered/Excluded switches that refresh the
  dashboard.
- **Tray (P7.5):** native menu with Open, Pause UI notifications and Quit (UI
  only — the root daemon keeps running); today's usage pushed to the tooltip from
  the existing `usage.totals` feed.
- **Theme (P7.6):** persisted `theme_default` applied at app start, OS dark-mode
  following in System mode, and ECharts re-theming via `data-theme` observation.
- **Settings plumbing (P7.7):** `metered_policy` applied to newly discovered
  interfaces (`label` marks metered; `ask`/`auto` leave manual labeling in MVP),
  and `start_on_boot` synced by the root daemon to `systemctl enable/disable`
  with change-only polling and degraded-event reporting.

### Verification

Workspace tests 141 passed, 0 failed; Clippy `-D warnings` clean; Tauri shell
builds with tray, dialog and notification features/capabilities; UI
`svelte-check`, ESLint/Prettier and `vite build` clean.

### Known open items

- eBPF attach remains blocked by kernel `-EPERM` (spike report); the daemon uses
  `/sys` interface counters and degraded events.
- Live-daemon checks (systemd sync, tray rendering, toggle → dashboard update)
  were not run in this environment; verified by contract tests and compilation.

---

## [v0.6.0-alpha.6] — 2026-11-18

Source-only alpha completing the Phase 6 freemium slice. The full loop is now
implemented: activate offline → Pro unlocks without restart → filters, exports
and retention unlock; deactivate → locks return. No outbound product traffic.

### Added

- **Offline licensing (P6.1–P6.4):** `daemon_events` migration and degraded-path
  recording; Ed25519 verifier with only the public key and a SHA-256 fingerprint
  in-repo; L1–L3 license endpoints; server-side Pro gating for C2 filters and
  the T2 retention ceiling.
- **Exports (P6.5, P6.8):** E1–E3 in-memory jobs producing CSV/JSON with 5/min
  creation and 10/min download limits, `RATE_LIMITED` details + `Retry-After`,
  deactivation grace for started jobs, and a History topbar menu that saves via
  the native Tauri dialog.
- **Freemium UI (P6.6–P6.7):** WS-driven license store, glass upgrade modal with
  inline validation, and locked History filter chips with tooltips.
- **Budgets & alerts (P6.9):** pure core evaluation with warning/breach levels,
  five free-tier budget settings keys, metered-aware budget state on U1, a
  Settings screen with usage bars, and deduped desktop notifications via the
  official Tauri notification plugin.

### Changed

- U1 gains an additive `budgets` object (top-10 per-app states); settings gains
  `budget_*` keys in whole MB with `0` meaning disabled.
- Removed the unused `reqwest` declaration from the Tauri shell so the
  zero-outbound claim is enforceable by the dependency graph.
- Plan tracker reconciled against verified code; kernel-blocked eBPF items are
  marked blocked rather than done.

### Verification

Workspace tests 134 passed, 0 failed; Clippy `-D warnings` clean; Tauri shell
builds with both plugins and their least-privilege capabilities; UI
`svelte-check`, ESLint/Prettier and `vite build` clean. Zero outbound calls
audited in product code (no fetch/XHR/CSS CDN; no daemon HTTP client).

### Known open items

- eBPF attach remains blocked by kernel `-EPERM` (spike report); the daemon uses
  `/sys` interface counters and records degraded events.
- End-to-end notification delivery and live-daemon activation were not run; they
  are verified by contract tests, capability generation and code review.
- Phase tags `v0.1.0-alpha.1` through `v0.3.0-alpha.3` were never published.

---

## [v0.5.0-alpha.5] — 2026-11-18

Source-only alpha (no `.deb`/`.rpm`/AUR packages — packaging lands in PLAN
Phase 8). Tagged at current `main`: the Phase 5 Apps slice is complete and the
first seven Phase 6 freemium tasks are already merged. Phase 6 itself is **not**
complete — P6.8 (export menu + native save dialog) and P6.9 (usage budgets and
alerts) remain — so read this tag as "Phase 5 + freemium preview", not the
Phase 6 DoD release.

### Added

- **Apps slice (P5.1–P5.6):** A1 ranking, A2 detail + icon, A3 usage and A4
  endpoint APIs; three-tab App Detail screen with click-through routes from
  Dashboard and Live; cgroup-first attribution with honest confidence badges.
- **Freemium backend (P6.1–P6.5):** `daemon_events` migration and degraded-path
  event recording; offline Ed25519 license verifier (public key only in-repo);
  L1–L3 license endpoints storing only a key fingerprint; server-side Pro gating
  for C2 filters and the T2 retention ceiling; E1–E3 export engine producing
  CSV/JSON with 5/min creation and 10/min download limits.
- **Freemium UI (P6.6–P6.7):** license store with WS-driven state refresh, glass
  upgrade modal with §7.2 inline validation, and locked History filter chips
  that open the upgrade dialog for free-tier users.

### Changed

- Settings T1/T2 report tier-aware retention bounds (90 days free, 365 Pro).
- Rate-limit failures use `RATE_LIMITED` with `details.retry_after_s` and a
  `Retry-After` header.

### Fixed

- CI builds `netwatchd` before process-level tests; workspace Clippy is clean
  under `-D warnings`.

**Verification:** workspace tests 128 passed; Clippy 0 errors; UI `svelte-check`,
ESLint/Prettier and `vite build` clean.

**Known open items:** the upgrade modal's "Buy a license" target is a placeholder
until a storefront URL is defined; end-to-end activation against a live daemon
was not exercised in this release.

---

## [v0.0.1-alpha.1] — 2026-11-14

Phase 0 — Foundation & Tooling (PLAN.md §2). Documentation-phase → scaffolded
workspace; no product features yet.

### Added

- **Specification set (source of truth, priority order per AGENTS.md §2):**
  `PRD.md`, `DESIGN.md`, `ARCHITECTURE.md`, `DATABASE.md`, `API.md`, `REAPM.md`,
  plus working docs `AGENTS.md`, `PLAN.md`/`CHECKLIST.md`, `FEATURES.md`,
  `DATABASE.md`, `API.md`, `AUTH_SECURITY.md`, `MCP.md`, `INTEGRATIONS.md`,
  `TESTING.md`, `README.md`.
- **Cargo workspace** (`Cargo.toml`, `rust-toolchain.toml` @ 1.99.1, `deny.toml`,
  `clippy.toml`, `.editorconfig`, `.gitignore`) with five crate skeletons:
  `netwatch-common`, `netwatch-core`, `netwatchd` (binary stub, fail-fast),
  `netwatch-api`, `xtask` (P0.1, P0.2).
- **UI workspace** `app/`: Vite 7 + Svelte 5 (runes-only) + TypeScript strict
  (`noUncheckedIndexedAccess`) + ESLint flat + Prettier (P0.3).
- **Tauri 2 shell** `app/src-tauri/`: least-privilege capability
  (`core:default`), strict CSP, min window 960×600 (DESIGN.md §5.4), placeholder
  brand icons in primary teal; thin `main.rs` with explicit fail-fast startup
  (P0.4).
- **Token CSS layer** `app/src/lib/theme/tokens.css`: full DESIGN.md §3–§6
  transcription — light+dark palettes, chart series, type scale, 4px spacing,
  radius, shadows, motion (with `prefers-reduced-motion` collapse), layout
  variables (P0.6, CSS half).
- **CI** `.github/workflows/ci.yml`: Rust fmt/clippy/test + UI
  check/lint/test jobs with caching (P0.7).
- **Doc mirrors** `docs/api-contract.md`, `docs/db-schema.md`,
  `docs/env-vars.md` bound to `API.md`/`DATABASE.md`/`ARCHITECTURE.md` with a
  drift-fails-CI rule (P0.8).
- **Governance:** dual license (AGPL-3.0-or-later + commercial, `LICENSE`,
  `README.md` §License), `CONTRIBUTING.md`, `CODE_OF_CONDUCT.md`,
  `SECURITY.md`, this `CHANGELOG.md`.

### Security

- Zero-outbound product contract documented and enforced by design from day one
  (`AUTH_SECURITY.md` §1): no accounts, no telemetry, no update pings.
- Token/licence secrets model defined before any code that could leak them.

---

## [v0.4.0-alpha.4] — 2026-11-17

First runnable alpha published on GitHub. This is a **source-only** alpha:
no `.deb`, `.rpm`, or AUR packages ship yet (packaging is PLAN Phase 8).
Build from source with Rust 1.99.1 and Node 20+. It includes the complete
Phase 4 dashboard slice plus the first Phase 5 backend task (P5.1); the
remaining App-detail work is still open.

### Added

- **Secure local transport (P1′):** root daemon serves a versioned JSON API and
  WebSocket stream on a Unix domain socket with `SO_PEERCRED` UID allowlist;
  Tauri shell bridges REST/WS to an unprivileged UI. No bearer token, no
  Polkit prompt per launch, and no network listeners (D1a).
- **eBPF spike (Phase S):** standalone `spikes/ebpf-accounting/` workspace with
  a nightly/BPF toolchain and `docs/spike-ebpf-report.md`, replacing guessed
  kernel claims with measured or explicitly tagged `[HYPOTHESIS]` statements.
- **Persistence and history (P2′/P3′):** forward-only SQLx migrations 0001–0003,
  batched connection writer, in-memory episode store, `live.connections`
  snapshot/delta channel, `GET /connections/live`, keyset-paginated
  `GET /connections`, `GET /connections/{id}`, and Live/History Svelte screens
  with loading, empty, and error states.
- **Lifecycle safety (P3.6–P3.7):** process-level restart-persistence test
  against the real daemon binary and idempotent soft delete of stale apps so
  history keeps resolving names.
- **Usage pipeline (P4.1–P4.5):** transactional raw-window compaction into
  15-minute rollups with a 50-endpoint/day cap, periodic interface-counter
  sampler (`/sys/class/net/*/statistics`, `lo` excluded), and REST endpoints
  `GET /usage/summary`, `GET /usage/timeline`, and `GET /usage/interfaces`
  using IANA timezone and billing-cycle boundaries (D3a/D4a).
- **Dashboard UI (P4.6–P4.9):** token-derived ECharts theme, reusable themed
  chart wrapper, full dashboard with headline cards, Day/Hour timeline, top-app
  bars, Unattributed row, interface breakdown, `usage.totals` streaming, and
  honest “Waiting for first data” empty states.
- **Apps API (P5.1):** `GET /apps` ranking with `sort`, `order`, `limit`, and
  `include_deleted`, returning A1-shaped usage rows; ranking matches U1 top
  apps.
- **Starship Control docs (Phase 12):** planned read-only bridge at
  `$XDG_RUNTIME_DIR/starship/bridges/nwp.sock` and plugin manifest location.

### Changed

- **API.md 1.2.1:** soft-deleted apps are excluded from U1 `top_apps` so A1 and
  the dashboard ranking agree.
- Authentication model changed from token file to socket peer credentials;
  `NETWATCH_API_TOKEN_FILE` and the Polkit token helper are retired.
- All chart colors, fonts, radii, and shadows come from `DESIGN.md` tokens;
  ECharts imports are tree-shaken to line/bar + grid/tooltip/legend/canvas.
- The old static dashboard placeholder was replaced by the real data-driven
  screen; History now reuses the shared byte formatter.

### Fixed

- Clippy is clean under `-D warnings` across the whole workspace (previously
  94 errors, including the reported `unnecessary_debug_formatting` in
  `netwatch-api`).
- CI now builds `netwatchd` explicitly before `cargo test --workspace` so the
  process-level restart test can spawn the binary.
- Attribute parser now reads the contents of `/proc/<pid>/cgroup` rather than
  the path string; cgroup suffix parsing is case-insensitive and lossless.
- Doc/mirror drift on auth, transport, rollups, capabilities, and certainty
  tagging was resolved across source-of-truth files.

### Security

- No outbound product traffic: no telemetry, analytics, update pings, or CDN
  fonts. All data stays in the local SQLite database.
- Authorization remains socket-level peer credentials; no secret is stored in
  code, tests, or commits.

**Verification:** GitHub Actions `main` CI green (`fmt`, `clippy -D warnings`,
workspace tests, UI check/lint/test); full workspace suite passed with 95 Rust
tests; UI `svelte-check` reported 0 errors/warnings.

---

[Unreleased]: https://github.com/zvirox/net-watch-pro/compare/v0.9.2-beta.8...HEAD
[v0.9.2-beta.8]: https://github.com/zvirox/net-watch-pro/releases/tag/v0.9.2-beta.8
[v0.9.2-beta.7]: https://github.com/zvirox/net-watch-pro/releases/tag/v0.9.2-beta.7
[v0.9.2-beta.6]: https://github.com/zvirox/net-watch-pro/releases/tag/v0.9.2-beta.6
[v0.9.2-beta.5]: https://github.com/zvirox/net-watch-pro/releases/tag/v0.9.2-beta.5
[v0.9.2-beta.4]: https://github.com/zvirox/net-watch-pro/releases/tag/v0.9.2-beta.4
[v0.9.1-beta.3]: https://github.com/zvirox/net-watch-pro/releases/tag/v0.9.1-beta.3
[v0.9.1-beta.2]: https://github.com/zvirox/net-watch-pro/releases/tag/v0.9.1-beta.2
[v0.9.0-beta.1]: https://github.com/zvirox/net-watch-pro/releases/tag/v0.9.0-beta.1
[v0.8.10-alpha.8]: https://github.com/zvirox/net-watch-pro/releases/tag/v0.8.10-alpha.8
[v0.8.9-alpha.8]: https://github.com/zvirox/net-watch-pro/releases/tag/v0.8.9-alpha.8
[v0.8.8-alpha.8]: https://github.com/zvirox/net-watch-pro/releases/tag/v0.8.8-alpha.8
[v0.8.7-alpha.8]: https://github.com/zvirox/net-watch-pro/releases/tag/v0.8.7-alpha.8
[v0.8.6-alpha.8]: https://github.com/zvirox/net-watch-pro/releases/tag/v0.8.6-alpha.8
[v0.8.5-alpha.8]: https://github.com/zvirox/net-watch-pro/releases/tag/v0.8.5-alpha.8
[v0.8.4-alpha.8]: https://github.com/zvirox/net-watch-pro/releases/tag/v0.8.4-alpha.8
[v0.8.3-alpha.8]: https://github.com/zvirox/net-watch-pro/releases/tag/v0.8.3-alpha.8
[v0.8.2-alpha.8]: https://github.com/zvirox/net-watch-pro/releases/tag/v0.8.2-alpha.8
[v0.8.1-alpha.8]: https://github.com/zvirox/net-watch-pro/releases/tag/v0.8.1-alpha.8
[v0.8.0-alpha.8]: https://github.com/zvirox/net-watch-pro/releases/tag/v0.8.0-alpha.8
[v0.7.0-alpha.7]: https://github.com/zvirox/net-watch-pro/releases/tag/v0.7.0-alpha.7
[v0.6.0-alpha.6]: https://github.com/zvirox/net-watch-pro/releases/tag/v0.6.0-alpha.6
[v0.5.0-alpha.5]: https://github.com/zvirox/net-watch-pro/releases/tag/v0.5.0-alpha.5
[v0.4.0-alpha.4]: https://github.com/zvirox/net-watch-pro/releases/tag/v0.4.0-alpha.4
[v0.0.1-alpha.1]: https://github.com/zvirox/net-watch-pro/releases/tag/v0.0.1-alpha.1
