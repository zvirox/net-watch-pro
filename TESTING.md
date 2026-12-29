# TESTING.md — Test Plan

**Version:** 1.3 · **Date:** 2026-11-25
**Sources:** `PRD.md` §9/§11 (metrics, DoD) · `FEATURES.md` (per-feature behavior + acceptance criteria) · `API.md` §1–2 (contracts, error codes) · `ARCHITECTURE.md` §4/§9 (tests/ layout, budgets) · `DESIGN.md` v3.1 (locked Linear UI invariants) · `PLAN.md` (Decisions ledger D1–D14)

**Version history:** 1.1 (2026-11-15): apply plan-fix findings — accuracy harness redefined (F-03/D3a), auth matrix → UID allowlist (F-06/D1a), timezone/billing-cycle cases (F-04/D4a), cgroup identity cases (F-05/D5a), kernel VM matrix not containers (F-08), write-rate test (F-09). 1.2 (2026-11-19): F11 live-throughput unit and acceptance cases (`PLAN.md` Phase L).

> **Working rule (binding):** tests are generated **for one feature at a time**, together with the feature code, and **must pass before the next feature starts** — same gate as FEATURES.md §11 (build → test green → update `PLAN.md` → user confirmation).

---

## 1. Tools per Layer

| Layer | Tool | One-line reason |
|---|---|---|
| Rust unit tests | `cargo test` (built-in) + `tokio` test runtime + `tempfile` | Zero extra frameworks; async tests run on Tokio exactly like production. |
| Rust property tests | `proptest` (dev-dep, core formatters/parsers only) | Randomized input for byte-formatting, keyset cursors, filter parsing. |
| Rust coverage | `cargo-llvm-cov` | Standard, fast, CI-friendly Rust coverage. |
| Mocks (Rust) | Hand-rolled fakes + `mockall` (dev-dep) for traits | Traits are few (future `PaymentsProvider`, clock, collector); mockall is the popular default. |
| API/integration tests | Rust integration tests in `tests/integration/` driving the real daemon binary + temp SQLite | Tests the真实 process boundary — real migrations, real token file, real WS. |
| DB tests | sqlx test macros against temp DBs + `VACUUM INTO` snapshots | Forward-only migrations exercised exactly as in production (DATABASE.md §8). |
| UI unit tests | Vitest 5 (`app/src/lib/**/*.test.ts`) + TypeScript (`tsc --noEmit`) + ESLint/Prettier | React 19 + Zustand + ECharts stack; tests stores, transport/API client, formatters, budgets, and CSV export escaping. |
| UI design & a11y gates | `npm --prefix app run check:linear` + `python3 tests/a11y/contrast.py` | Enforces locked Linear Design System invariants (zero blur/translucency/glow/dark-shadow) and 28 WCAG AA contrast pairs across dark & light modes. |
| UI visual verification | Headless Chromium CDP screenshot capture across all 9 screens (`1280x800` & `1024x640`, dark & light) | Confirms zero runtime exceptions, `scrollWidth <= clientWidth`, and layout integrity across all views. |
| Accuracy harness | `tests/accuracy/accuracy.py` | Proves accounting accuracy & attribution invariants against test daemon runs (run in `.github/workflows/hardening.yml`). |
| Performance & soak | `tests/integration/perf_budget.py`, `tests/integration/soak.py` | Automated CI harnesses in `.github/workflows/hardening.yml`; live 14-day host soak remains a manual Stage 0 gate. |
| Static gates | `cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `check:linear`, `eslint`, `prettier` | Enforced in `.github/workflows/ci.yml` and local pre-commit/PR verification. |

**Dev-dependency note:** `vitest`, `eslint`, `prettier`, and TypeScript strict checking cover `app/`; Rust tests use workspace dev-deps (`tempfile`, etc.) — added per AGENTS.md §5.

---

## 2. Priorities (critical paths first)

| P | What | Why |
|---|---|---|
| **P0** | Accounting accuracy (F2/F3 harness; totals equal kernel counters, ≥95% attributed); socket peer-credential auth matrix (UID in/out of allowlist); license gating server-side (F9); socket reconnect ≤ 5 s (F1); persistence across restart (F5); migration forward-only integrity | These are the product's promises; a failure here is a launch blocker (PRD §11). |
| **P1** | Feature acceptance criteria F1–F10 (§4 tables); error/loading/empty states; pagination/sort/filter contracts; rate limits | Core UX correctness per API.md contracts. |
| **P2** | Edge cases (§5); i18n-ish formatting; theme switching; virtualization at scale; reduced-motion | Polish-level; still tested, later in each feature. |

---

## 3. Test Data & Mocking Strategy

| Need | Strategy |
|---|---|
| Synthetic traffic | **Test collector** (`--feature-flag test-collector` build of the daemon, never shipped): replays recorded eBPF delta sequences from `tests/fixtures/traffic/*.jsonl` — deterministic, no kernel needed in CI. |
| Process attribution | Fixture `/proc` trees (fake pids/exe paths) mounted via test config; confidence levels exercised exactly (exact/heuristic/unknown). |
| History volumes | `tests/fixtures/db/seed_*.sql`: 10 k rows (UI virtualization), 90-day spread (pagination), 1-year soak profile (P10.3), empty db, single-row db. |
| Clock | Injectable `Clock` trait in `netwatch-core`; tests pin `now` — rollup buckets, retention pruning, month boundaries all deterministic (F2 timezone cases). |
| Daemon down / errors | Kill/deferred-start in integration tests; UI e2e uses a **mock socket server** serving canned snapshots/deltas/errors from fixtures (F1 frozen/disconnect states). Auth is peer-credential — tests run as allowed UID vs denied UID. |
| Kernel matrix | **Linux host + distro containers**: eBPF verification requires host kernel testing (`PLAN.md` `G3`–`G5`); container smoke (`ubuntu:24.04`, `archlinux:latest`, `fedora:41` in `.github/workflows/hardening.yml`) tests maintainer scripts. Manual VM package matrix is retired (`G6`). |
| Rate limits | Integration tests fire 6th export / 121st read and assert 429 + `Retry-After` shape. |
| Theme/screenshots | Headless Chromium capture runs in light + dark at `1280x800` and `1024x640` (minimum window dimensions) covering all 9 locked Linear UI screens. |

---

## 4. Test Case Tables per Feature

### F1 — Live Connections view

| Scenario | Input | Expected |
|---|---|---|
| New connection appears | fixture delta: open tcp conn | Row ≤ 2 s, correct app label + icon, mono rates |
| Same-tick open+close | delta with add then remove, same id | Row removed; no ghost, no crash; add-before-remove order held |
| Unknown attribution | connection with no app match | Fallback icon + "Unknown process", confidence `unknown` |
| IPv6 + ICMP rows | `::1` conn, icmp conn | Compressed IPv6 renders; port `—` for icmp; no column jitter |
| Sort/filter | `?sort=rate`, `?protocol=udp` | Ordered per contract; unknown filter → 400 `QUERY_INVALID` shown |
| Pause | click freeze | Banner "Frozen at HH:MM"; WS deltas ignored until resume |
| Daemon killed mid-stream | stop daemon | Chip "Connecting…", data marked stale (caption), recovers ≤ 5 s over socket reconnect |
| Degraded mode | `NETWATCH_DISABLE_EBPF=1` | Warning chip + banner; table opens empty with hint |
| Auth: UID in allowlist | run UI as allowed UID | Socket connect succeeds; endpoints return 200 |
| Auth: UID not in allowlist | run UI as non-allowed UID | Socket connection refused; chip "Stopped" |

### F2 — Per-app usage accounting

| Scenario | Input | Expected |
|---|---|---|
| Daily totals | accuracy harness, 50-conn synthetic load | Headline total equals kernel interface counters by construction; ≥95% of bytes attributed; unattributed row shows the gap |
| Compaction preserves totals | force raw window expiry | raw+rollup sum constant across the seam |
| Soft-deleted app | expire last activity, query history | Name/icon still resolve; `deleted_at` set |
| Renamed binary | same path, new hash | New `apps` row; old history untouched |
| Month boundary | clock pinned at UTC month edge | "This month" excludes last month's tail; tz caption correct |
| Clock skew/DST | pinned offsets ±1 h | UTC buckets stable; local labels shift visibly |
| Half-hour/45-min TZ | `Asia/Kolkata` (+5:30), `Asia/Kathmandu` (+5:45) | "today" resets at local midnight, not 05:30/05:45 |
| Billing-cycle day | set `billing_cycle_day` ≠ 1 | "this month" = billing cycle, not calendar month |
| Top ranking vs summary | query `/apps` + `/usage/summary` | Order and totals agree |
| top_limit bounds | `?top_limit=99` | 400 `QUERY_INVALID` (max 10) |

### F3 — Dashboard

| Scenario | Input | Expected |
|---|---|---|
| Timeline continuity | data spanning 7-day seam | Single series, no double-count (totals constant) |
| Day/Hour toggle | click tabs | Re-query per granularity; no fake interpolation |
| Excluded interface | `lo` traffic only | Never appears in totals or `/usage/interfaces` |
| Metered badge | `is_metered=1` interface | Badge shows; informational only |
| Chart decimation | > 2 k points fixture | Rendered points ≤ cap; shape preserved |
| Theme switch mid-view | toggle dark | ECharts re-registers; series colors match §3.3 |
| Empty vs zero | fresh db / zero-traffic day | Empty state first, zero-cards only after first sample |
| Data-table fallback | open a11y table | Values match chart series exactly |

### F4 — App detail

| Scenario | Input | Expected |
|---|---|---|
| Tabs populated | app with full history | Overview/Connections/Endpoints all real data |
| Soft-deleted app | open deleted app | Renders with "No longer active — last seen …" caption |
| Pruned window | old rows expired | Connections tab shows retained only + retention caption |
| Cgroup identity | Flatpak, Snap, script interpreter, systemd service | `identity_kind` set; `app_key` unique; no exe_path collapse |
| Deleted binary | `/proc/<pid>/exe` shows `(deleted)` | `exe_path` stored as provenance; `app_key` remains stable |
| No icon | app without icon path | Fallback container, never broken image |
| Endpoints cap | app with 300 remote IPs | Top 100 + "and N more" |
| 404 | unknown id | 404 with honest message |
| Click-through | from Dashboard bar / Live row | Correct id lands |

### F5 — Local history

| Scenario | Input | Expected |
|---|---|---|
| Keyset pagination walk | 10 k rows, pages of 50 | No dup/skip within a stable snapshot |
| Basic filter (free) | `app_name=fire` | Matches substring, escaped `%`/`_` |
| Advanced filter (free) | `since=…` | 403 `EXPORT_PRO_REQUIRED` + lock UI |
| Advanced filter (Pro) | same with Pro token | 200; combined filters AND-ed |
| Pruned row fetch | expired id | 404 "outside retention window" |
| Sort whitelist | `?sort=remote_port` | 400 (not in whitelist) |
| Cursor invalidation | prune under held cursor | Next page skips gracefully; `has_more=false` clean |
| Retention prune | 91-day-old rows, free tier | Rows gone; rollups survive; `daemon_events` note |
| Restart persistence | kill + restart daemon | History identical (checksum compare) |
### F6 — Daemon + install experience

| Scenario | Input | Expected |
|---|---|---|
| Fresh onboarding | clean VM + package | Enable → live data < 3 min (all 3 package paths) |
| pkexec cancelled | user denies prompt | Failure card with reason + retry; no silent loop |
| No BTF kernel | simulated kernel check fail | `EBPF_UNSUPPORTED_KERNEL` → guidance + degraded path |
| Token file unreadable | chmod 000 token file | `AUTH_INVALID` → banner, not crash |
| Daemon down banner | stop unit | Non-dismissible banner + Start/Open-diagnostics actions |
| Recovery | start via banner action | Chip returns to Monitoring ≤ 5 s |
| Diagnostics payload | trigger eBPF fail | Checks + journal excerpt + copy-report correct |
| Uninstall | remove package | Zero service residue; data opt-in honored |

### F7 — Tray integration

| Scenario | Input | Expected |
|---|---|---|
| Tray quit | menu → Quit, confirm | UI exits; `/health` still 200 (daemon alive) |
| Also stop monitoring | checkbox + pkexec | Daemon stops; cancel leaves it running |
| Tooltip | wait 5 s with traffic | Today-total updates (mono); degraded → state text |
| No-tray DE | GNOME default env | App functional; docs hint shown in Settings |

### F8 — Settings

| Scenario | Input | Expected |
|---|---|---|
| Retention change | set 120 (Pro) | 200; pruner honors; persists across restart |
| Retention > 90 (free) | set 120 free tier | 403 → upgrade modal; input reverts |
| Wrong type | `{"value": "abc"}` on int key | 400 with field name; nothing half-applied |
| Unknown key | `PUT /settings/bogus` | 400 |
| Metered toggle | switch interface | Dashboard card reflects immediately |
| Theme change | light→dark | Live apply; charts re-theme; survives restart |
| Clear data | destructive confirm | Confirm names consequence; executes; no undo offered |

### F9 — Freemium mechanics

| Scenario | Input | Expected |
|---|---|---|
| Valid key (offline) | signed test key | `tier=pro`; entitlements flip; no network packet seen |
| Tampered key | bit-flipped signature | 403 `LICENSE_INVALID` (distinct from expired) |
| Expired key | expired test key | 403 with expiry message |
| Malformed key | `NWP2-…` wrong prefix | 400 (format) before signature work |
| Double activate | activate twice | 409 `CONFLICT`, no state change |
| Deactivate mid-export | start export, then DELETE license | Job completes; new ones 403 |
| Export CSV/JSON | filtered query | Content matches rows exactly; headers per scope |
| Rate limit | 6th export/min | 429 + `Retry-After`, §1.3 body |
| Duplicate webhook (future) | same event id twice | Second is a no-op (§4.2 contract) |

### F10 — Updates & packaging

| Scenario | Input | Expected |
|---|---|---|
| Install matrix | `.deb` / `.rpm` / `.pkg.tar.zst` via `nfpm` (`packaging/nfpm.yaml`) across Debian/Ubuntu, Fedora/RHEL, Arch/CachyOS | Clean install, upgrade, and uninstall scripts pass |
| Upgrade path | v0.8 → v0.9 package update | Migrations forward-only; history intact |
| Version skew | UI newer than daemon | Honest "updating" state; destructive ops refused |
| Signature check | tampered artifact | Package manager rejects (CI verifies) |
| Migration failure | corrupted db at boot | Distinct exit code → degraded UX, no partial schema |
| Uninstall opt-in | remove with "keep data" | Service gone; data dir intact; without → gone |

### F11 — Live throughput (Phase A)

| Scenario | Input | Expected |
|---|---|---|
| Known rate | `curl`/`iperf3` download, 3 s warm-up | PC card within ~10% of tool rate |
| Idle | no traffic for 5 s | ~0 bps, no negative or flickering values |
| Counter reset/decrease | synthetic rate unit test | no negative rate; new value used as baseline |
| Interface churn | interface added/removed in unit test | per-interface list updates; total stays non-negative |
| Late tick | simulated delayed read | rate uses measured elapsed time, not nominal 1 s |
| Stale frame | no `net.rates` frame for 3 s | stale label, last value dimmed, no fresh-looking number |
| Daemon restart | kill/restart daemon | card recovers within 5 s, loading then live |
| No collector | `ebpf:no_collector` | chip is Degraded (not green), PC card still works |
| Units | toggle `speed_unit` | Mbps ↔ MB/s without restart |
| Zero outbound | Live/Dashboard open, socket capture | no outbound connection from the app |

### F12 — Range presets (Phase D)

| Scenario | Input | Expected |
|---|---|---|
| Preset changes all three | select `7d` on Dashboard | headline totals, timeline and top apps all use the same `7d` window |
| Local midnight | timezone `Asia/Kolkata`, cycle day 1, `range=24h` | "today" resets at 00:00 +05:30, not 05:30 UTC |
| Cycle day ≠ 1 | `billing_cycle_day=15`, `range=cycle` | totals start on the 15th; before it, on the previous month's 15th |
| Short month | cycle day 31 in April | cycle ends on the 30th, no overflow |
| Bucket per range | `1h`/`24h`, `7d`, `30d`/`cycle` | `15m`, `hour`, `day` buckets respectively; bar chart + sr-only table fallback |
| Remembered preset | set `range_default=7d`, restart UI | Dashboard, Apps and App detail all open on `7d` |
| Apps list | `range=30d`, sort by total | A1 rows show the 30-day `usage.range`, Unattributed row last |
| App detail | `range=7d` on an app | A3 timeline and TODAY/MONTH headline use the 7-day window |
| Cycle card | cycle day and budget set | bytes used, days left and budget level match the cycle setting |
| Invalid range | `?range=13h` | 400 `QUERY_INVALID` naming `range` |

### F13 — Diagnostics & accessibility (Phase 9)

| Scenario | Input | Expected |
|---|---|---|
| Token contrast | `python3 tests/a11y/contrast.py` | every §9.1 pair passes in both themes; CI fails on regression |
| Diagnostics payload | `GET /diagnostics` with seeded events | checks carry `pass/fail/skip`, `skip` has a `detail`; journal excerpt newest-first |
| Events journal | `GET /events?limit=40` | paginated `daemon_events` envelope, level/code filters |
| No daemon | stop service, open UI | non-dismissible banner, Start daemon + Open diagnostics actions |
| No eBPF | `NETWATCH_DISABLE_EBPF=1` | Degraded chip + explanatory copy in Live/Apps/Dashboard (already in F11/L-C9) |
| Permission denied | UID not in allowed-uids | Stopped/connecting chip, banner with Start daemon (pkexec) action |
| Focus return | open UpgradeModal, press Escape | focus returns to the trigger |
| Collapsed sidebar | window ≤1279px, Tab through nav | every icon link still has an accessible name |
| Chart fallback | Dashboard/AppDetail charts | sr-only table mirrors every series; sparkline also has one |
| Reduced motion | `prefers-reduced-motion: reduce` | no row fades/pulses; chart animation off; durations ≤1ms |
| 200% zoom / 320px | narrow viewport, both themes | no horizontal page scroll, nav names present, controls reachable |

### F14 — Self-contained eBPF collector (P8.9–P8.11)

| Scenario | Input | Expected |
|---|---|---|
| Embedded object | clean `cargo build` after `cargo run -p xtask -- bpf` | `netwatchd` loads the object with no runtime file and no `NETWATCH_EBPF_OBJECT` |
| No embedded object | build without `target/netwatch_ebpf.o` | honest `ebpf=no_collector`, no crash; dev override still readable |
| Dev override | `NETWATCH_EBPF_OBJECT=/tmp/other.o` | override bytes take precedence over embedded bytes |
| Clean install | fresh `makepkg -si` → one onboarding pkexec → `GET /status` | `ebpf=attached`, `recording=true`, no `/usr/lib/netwatch-pro/netwatch_ebpf.o` exists, no manual steps — **[VERIFIED 2026-11-20 owner host run]** via `packaging/tests/test-clean-install.sh --host`; the script restarts the unit first so an upgrade cannot be verified against a stale daemon |
| Uninstall | `pacman -R` the package | no object residue; data removed unless `/etc/netwatch-pro/keep-data` |
| CI smoke | `packaging/tests/test-clean-install.sh --ci` | binary carries the object; package install/uninstall residue checks pass (container may not allow attach) |
| Upgrade restart | `packaging/tests/test-upgrade.sh` (fake `systemctl`) | fresh install does NOT restart; upgrade of an active unit issues exactly one `restart netwatchd.service`; upgrade of a stopped unit does not start it |

`[VERIFIED]` for the clean-install row requires a real host run; containerised CI cannot be treated as proof of eBPF attach.

### F15 — Per-socket live connections (P2.2/P2.3, L-C8)

| Scenario | Input | Expected |
|---|---|---|
| Flow map | BPF map with one IPv4 flow | daemon emits Open then Bytes; `live.connections` snapshot contains the row |
| Counters | two 1 Hz observations after traffic | `Bytes` are absolute totals; live rate derived from the delta, no duplicate rows |
| Idle close | no update for the idle timeout | Close emitted; row moves to History with `is_open=false` |
| Unknown PID | cgroup scope has no parsable pid | row renders PID "—", not "0" |
| App resolution | cgroup id registered by the collector | row's `app.id` joins in `connections`; name matches `live.apps` |
| No collector | `NETWATCH_DISABLE_EBPF=1` | Live empty state explains the missing collector; PC cards still work |
| Real host | start a TCP download with the embedded collector | Live shows a row with remote host/port and non-zero rate; History shows a row after close |
| Negative gap | attributed > interface counters | summary `unattributed` is `0`, never a negative raw byte string (regression test `usage_summary_never_reports_negative_unattributed`) |
| Live render | any live row | `displayAppName` uses `row.app.name`; no stack overflow, row renders "Unknown process" for empty/unknown names |
| WS subscribe failure | reject subscribe | Live uses REST C1 snapshot; rates/live-apps show honest "Unavailable"; no unhandled rejection |

The real-host row is `[VERIFIED]` only after an owner run; unit/integration tests cover the rest.

### F17 — Beta hardening (P10.1–P10.5)

| Scenario | Input | Expected |
|---|---|---|
| Accuracy | seeded interface + app rollups over synthetic load | total equals kernel-counter sum by construction; attributed ≥ 95% on the reference profile |
| Perf budget | daemon under seeded REST/DB load, sampled from `/proc` | CPU p95 ≤ 3%, RSS p95 ≤ 150 MB; eBPF-path overhead stays owner-verified from the spike report |
| Retention soak | seeded 1-year profile from ARCHITECTURE.md §9 | DB file < 1.5 GiB; pruner keeps the free/Pro ceilings |
| Distro smoke | CI containers: `ubuntu:22.04`, `ubuntu:24.04`, `fedora:latest`, `archlinux:latest` | Locked `.deb`, `.rpm`, and `.pkg.tar.zst` packages install cleanly, desktop file validates, and uninstall completes cleanly |
| Security review | unit, peer-cred auth, API surface, CSP/capabilities | findings documented in `docs/security-review.md`; P1/P2 findings fixed or explicitly accepted by owner |

*(Note: Separate VM release-package test requirements are retired; container smoke tests in `zvirox/release-workflows` + `hardening.yml` maintainer-script checks are the authoritative release verification.)*

### F16 — Owner dev-license testing

| Scenario | Input | Expected |
|---|---|---|
| Mint | `cargo run -p xtask -- license-dev-key` | prints a fresh public-key hex and a signed `NWP1-...` key |
| Free baseline | fresh data dir, no activation | L1 `tier=free`, Pro filters/export locked |
| Activate | debug daemon with `NETWATCH_LICENSE_PUBLIC_KEY` set, paste key in Upgrade modal | L1 `tier=pro`, export + advanced filters unlock without restart |
| Bad key | random `NWP1-...` | 403 `LICENSE_INVALID`, tier stays free |
| Expired | minted key with past expiry | 403 `LICENSE_INVALID` (expired), tier stays free |
| Deactivate | `DELETE /api/v1/license` | L1 back to `tier=free`, Pro gates return |
| Release build | release daemon with the env var set | variable ignored; only the embedded public key verifies |

---

## 5. Edge & Negative Test Matrix (cross-feature)

| Class | Cases | Where |
|---|---|---|
| Invalid input | unknown params → 400 naming field; bad types; out-of-range limits; `since>until`; oversized body (>16 KB) | API contract tests, all write/query endpoints |
| Unauthorized | UID not in allowlist → socket refused; allowed UID → 200 everywhere but `/health`; WS without valid UID → refused | Socket auth matrix test (P0) |
| Forbidden | free tier: advanced filters/export/retention>90 → 403 with correct code distinction | Gating matrix (P0) |
| Network failure | daemon killed; WS drop mid-snapshot; token file gone; API addr refused | Integration + e2e (F1/F6 states) |
| Storage failure | read-only data dir; disk-full write; corrupted db page → fail-fast exit codes | Integration fault-injection |
| Kernel failure | attach failure; ring-buffer overflow → drop counter + honest Diagnostics | F1 degraded tests |
| Rate limiting | 429 on read/export/write scopes; `Retry-After` honored by UI | API.md §1.5 tests |
| Concurrency | two UI windows writing settings; WS delta during pagination walk; pruner during export read | Integration race tests |
| Unicode/locale | app names with unicode/emoji; RTL labels in UI; `strftime` locale independence | F2/F4 unit tests |
| Time | DST edges, leap-day, month-lengths (proptest on bucket math) | F2 property tests |
---

## 6. Coverage Targets & Commands

### Targets

| Scope | Target | Enforced |
|---|---|---|
| `netwatch-core` (accounting, attribution, retention, license) | **≥ 90% line** | CI gate — this is the correctness core |
| `netwatchd` + `netwatch-api` | **≥ 80%** | CI gate |
| `netwatch-common` | ≥ 90% (small, pure) | CI gate |
| TS stores/formatters (`lib/stores`, `lib/utils`) | ≥ 85% | CI gate |
| React 19 UI + Linear gates | `check:linear`, `contrast.py`, `typecheck`, `lint`, `build` | Enforced on every PR & pre-release |
| Overall (Rust) | ≥ 80% | target per crate |

### Commands

```bash
# Rust: everything (build netwatchd before running restart_persistence)
cargo build -p netwatchd -p netwatch-app
cargo fmt --check && cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace

# A11y contrast & locked Linear UI gate
python3 tests/a11y/contrast.py
npm --prefix app run check:linear

# UI: typecheck, lint, unit tests, production bundle
npm --prefix app run typecheck && npm --prefix app run lint
npm --prefix app test
npm --prefix app run build

# Hardening & packaging smoke harnesses (run in CI hardening.yml)
python3 tests/accuracy/accuracy.py
python3 tests/integration/perf_budget.py
python3 tests/integration/soak.py
bash packaging/tests/test-upgrade.sh && bash packaging/tests/test-uninstall.sh
```

### CI wiring

- **On every PR (`ci.yml`):** `cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`, `check:linear`, `contrast.py`, `typecheck`, `lint`, `vitest`, `vite build`.
- **Hardening (`hardening.yml`):** accuracy, perf budget, retention soak harnesses, and clean-container maintainer-script smoke (`ubuntu:24.04`, `archlinux:latest`, `fedora:41`).

---

## 7. Host Acceptance Checklist (pre-release; per PRD §11 + FEATURES.md)

Run on physical Linux host hardware with real eBPF attached (`PLAN.md` `G3`–`G5`; VM release-package tests permanently retired per `G6`).

**Install & onboarding**
- [ ] Install via each channel works; no dependency surprises
- [ ] Onboarding completes < 3 min; pkexec prompt once (UID allowlist registration); failure paths show guidance
- [ ] Uninstall leaves no residue; data opt-in works both ways

**Core flows**
- [ ] Dashboard numbers plausible vs `vnstat`/interface counters (totals equal kernel counters; unattributed row shows gap)
- [ ] Live view labels apps correctly during: browsing, downloads, streaming, VPN on/off
- [ ] History answers "what used data yesterday/last week"; pagination feels instant
- [ ] App detail tabs all populated for top 5 real apps + 1 unknown process
- [ ] Pro: activate test key → instant unlock → export → deactivate → locks return
- [ ] Socket auth: allowed UID connects; non-allowed UID refused; no per-launch pkexec prompt

**States & honesty**
- [ ] Kill daemon → banner + chip honest; recovery ≤ 5 s, no stale-data lies
- [ ] Empty db first-run shows empty states, never fake zeros
- [ ] Diagnostics shows real checks + journal; copy-report works

**UI quality (DESIGN.md)**
- [ ] Light+dark: tokens consistent, no hardcoded colors spotted (devtools audit)
- [ ] Keyboard-only walkthrough of every screen; focus rings visible everywhere
- [ ] Screen-reader pass: chip/status/toasts/tables announce correctly
- [ ] 200% zoom + reduced-motion honored; 960 px window usable, no clipping
- [ ] Mono numerals right-aligned everywhere; no column jitter in Live

**Trust**
- [ ] Live view shows zero non-loopback sockets **from the app itself**
- [ ] No secrets in logs; token/license never echoed; logs clean on failures
- [ ] `systemd-analyze security` score unchanged from P10.5 review

**Sign-off:** all boxes ticked on all 3 distros → PRD §11 DoD met → release tag may cut.

---

## 8. Per-Feature Test Generation Gate

For each feature F1→F10 (FEATURES.md order):

1. Write the feature code and its tests in the **same change** (unit + integration + e2e rows from §4 table).
2. Run the relevant subset: `cargo test` / `npm run test` / targeted Playwright spec — **all green**.
3. New dev-deps used by the tests get user approval at that moment (AGENTS.md §5).
4. Update `PLAN.md` (tick slice + add verification note), `FEATURES.md` §0 status.
5. **Stop. Wait for user confirmation.** A failing test blocks moving on — no "will fix later" parking.

---

## 9. `PRD.md` §10 Risk → Test Traceability Matrix (`PLAN.md` `D.5`, verified 2026-12-29)

Every risk maps to real automated tests, host scripts, or an explicitly flagged gap (no fabricated coverage):

| Risk | Automated test(s) (verified in repo) | Docker / host check (no VM tests) | Status |
|---|---|---|---|
| **R1** Kernel variance breaks eBPF attach | `netwatchd::ebpf::embedded_object_is_elf_when_present`; `spikes/ebpf-aya/verify_degraded.sh` | Docker container smoke (`tests/docker/run_checks.sh`, `hardening.yml`, `release.yml`); `docs/spike-ebpf-report.md` (kernel 7.3.4); `packaging/tests/test-clean-install.sh` | **Docker-verified** (VM matrix permanently retired, `G6`; containers share host kernel) |
| **R2** Root daemon attack surface | `netwatch-api::peer::*` (`accept_decision_rejects_foreign_uid_even_as_root`, `writable_allowlist_file_fails_closed`, `missing_file_fails_closed`, `listener_drops_disallowed_peers_and_accepts_allowed_ones`, `peer_stats_records_rejections_and_rate_limits_logs`); `netwatch-api::exports::csv_cells_neutralize_spreadsheet_formulas` | `tests/host/polkit-helper.sh` (5/5 passed); `docs/security-review.md` (`P10.5`) | **Covered** |
| **R3** Mis-attribution edge cases | `netwatch-core::attribution::*` (`cgroup_first_beats_exe_fallback`, `flatpak_and_snap_get_distinct_identity_kinds`, `same_exe_path_with_new_binary_hash_is_a_new_app`, `unknown_process_is_honest`); `netwatchd::db::persist_app_bytes_creates_cgroup_app_and_accumulates_rollup`; `tests/accuracy/accuracy.py` (`ratio=0.960` passed) | `tests/host/attribution.py` (`G3` root live-eBPF pending); `G5 #4` torrent/UDP (pending) | Seeded CI/Docker verified; root live-eBPF run pending |
| **R4** SQLite data growth | `tests/integration/soak.py` (1-yr profile, `0.113 GiB < 1.5 GiB` passed); `tests/integration/perf_budget.py` (`cpu_p95=0.00%`, `rss_p95=24088 KiB` passed); `netwatchd::db::compaction_preserves_totals_and_caps_endpoints`, `prune_expired_is_tier_aware_and_preserves_rollups`, `daemon_events_are_bounded`; `restart_persistence.rs` | 14-day wall-clock host soak (`RC-4` pending) | Accelerated soak verified; 14-day wall-clock pending |
| **R5** Wayland/X11 tray quirks | `net-watch-pro::tray::tests::menu_ids_map_strictly_and_quit_is_ui_only`, `tray_constants_and_degraded_error_match_contract` (graceful `missing_tray_error()` fallback in `app/src-tauri/src/main.rs`) | Manual Linux DE tray check (§7); `xvfb-run` available on host | **Unit-tested fallback** (visual DE check manual) |
| **R6** VPN/overlay tunnel double-count | `netwatch-core::interfaces::should_count_in_total`; `netwatch-core::rates::tunnel_is_not_double_counted_when_physical_link_is_active`, `tunnel_only_traffic_still_counts_in_total`; `netwatchd::usage::totals_deduplicate_tunnel_when_physical_link_is_active`; `netwatch-api::budgets::metered_total_deduplicates_tunnel_when_physical_link_is_active`; `netwatch-api::usage::period_totals` SQL dedup | Manual VPN toggle check (§7) | **Covered** (tunnel dedup implemented & tested) |
| **R7** Freemium offline enforcement | `netwatch-core::license::*` (`valid_key_verifies_offline`, `tampered_and_wrong_key_fail`, `expired_and_malformed_keys_are_distinct`, `embedded_public_key_is_parseable`); `netwatch-api::license::*` (`activate_stores_only_fingerprint_and_unlocks_pro`, `expired_pro_key_reads_as_free_after_expiry`, `perpetual_pro_key_never_expires`); `free_retention_ceiling_is_enforced`; `any_advanced_filter_requires_pro`; `custom_app_budget_overrides_uniform_setting_and_reverts_on_delete` | Dev-key override test (`DEV-1`, `CHANGELOG.md` `v0.9.1-beta.2`) | **Covered** (free through `v1.0`, `D14`) |
| **R8** Users expect firewall | *(product positioning — not code-testable)* | `README.md` FAQ; `PRD.md` §12 / `PLAN.md` Phase 23 | N/A (positioning) |

---

*End of TESTING.md. Tests are part of the feature's Definition of Done, not a follow-up.*
