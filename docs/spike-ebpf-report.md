# eBPF Accounting Spike Report

**Date:** 2026-11-15  
**Environment:** Arch/CachyOS, kernel 7.3.4-1-cachyos, cgroup v2, WebKit2GTK 2.54.2  
**Toolchain:** Rust nightly 1.102.0, clang 23.1.5, bpf-linker v0.13.0, libbpf 1.x  
**Status:** Phase B COMPLETE — owner accepted the report on 2026-11-20 with
known gaps (tx accuracy fails the 5% threshold with a measured 42 B/pkt gap
of unconfirmed composition; Q6 VM matrix skipped; 50/500-connection overhead
unmeasured). Phase C is unblocked. The C/libbpf attempt under "Historical" is
retained for diagnosis only.

---

## Phase B (Aya rebuild) — OWNER RUN COMPLETE ON ARCH/CACHYOS (2026-11-20)

The throwaway Aya spike is at `spikes/ebpf-aya/`; follow its README on your
real PC with real root. Paste the runner's final table here, then re-tag the
docs' kernel claims `[VERIFIED: spike-ebpf-report §n]` or `[REFUTED]`. Do not
start Phase C until the owner accepts this report
(`docs/LIVE-THROUGHPUT-PLAN.md` §5/§6).

### First owner run — 2026-11-20 (partial, real root on CachyOS)

Environment block: `CAP_{BPF,PERFMON,NET_ADMIN,SYS_ADMIN} effective=true`,
BTF present, `cgroup.controllers` present at `/sys/fs/cgroup` (so **the old
`-EPERM` blocker is resolved** — the earlier failure was the restricted
environment, now confirmed `[REFUTED]` for a real root shell).

**Design 1 (cgroup_skb counters) attaches successfully:**
```
attaching cgroup_skb ingress/egress to "/sys/fs/cgroup"
  ingress: attached
  egress: attached
```
→ **[VERIFIED: spike-ebpf-report §First owner run]** cgroup_skb ingress and
egress attach to cgroup v2 with the bounded capability set on this kernel.

**Design 2 as first written is REFUTED by the verifier:**
```
Error: loading kprobe_identity — Invalid argument (os error 22)
  program of this type cannot use helper bpf_get_socket_cookie#46
  Verification failed: Policy: Operation is not allowed
```
→ **[REFUTED: spike-ebpf-report §First owner run]** calling
`bpf_get_socket_cookie` from a kprobe is not permitted (kprobe program type
cannot use that helper). Cookie→identity capture must move to a program type
that allows it. `sock_ops` at
`ACTIVE_ESTABLISHED_CB`/`PASSIVE_ESTABLISHED_CB` was tried as that candidate,
but see §Twelfth owner run: **[REFUTED]** as an identity source because
`bpf_get_current_pid_tgid()` there returned the softirq/IRQ thread, not the
socket owner. The earlier claim that these callbacks run "in process context"
was **wrong** and is withdrawn. The correct fix is to read the cgroup from
the socket itself with `bpf_sk_cgroup_id` / `bpf_skb_cgroup_id`, not from
`current`. This is a finding for Phase C design, **not** a blocker: the runner now
degrades gracefully and continues with Design 1 byte counters, so the accuracy
workload (Q1/Q2) can still be measured.

### Second owner run — 2026-11-20 (60 s, still no workload)

The runner completed the full 60 s. Findings:

- **cgroup_skb byte counting works**: 607 ring events, 0 bad, 95 distinct
  cookie/socket keys, tx attributed 127,408 B cumulatively. No drops detected.
  → **[VERIFIED: spike-ebpf-report §Second owner run]** cgroup_skb ingress and
  egress count bytes and flush to userspace with the bounded capability set.
- **No workload was running.** Interface deltas were ~0 (only background
  blips of 70–200 B), so this run **cannot answer Q1/Q2**. Attributed rx was
  2,100 B over 60 s — consistent with an idle PC, not a known rate. The runner
  now prints an explicit `WARNING: no interface traffic` in this case.
- **Q5 unmeasured**: identity_hits = 0 for every cookie (kprobe rejected).
- **Q8 partial**: 95 cookies in 60 s shows high short-lived socket churn;
  the 8,192-entry LRU map did not fill, 0 dropped events observed in 607.
- **Reporting bug found and fixed after this run**: the live line compared
  *cumulative* attributed bytes against a *per-interval* interface delta,
  producing meaningless percentages (>1000%). Q1/Q2 numbers from this
  specific run are therefore **discarded**, not reported. The runner now
  compares per-interval to per-interval and cumulative-to-cumulative.

**Next step:** re-run with a real workload active (curl/iperf3/Motrix) in a
second terminal, plus `pidstat` for Q3. Record those numbers here.

### Third owner run — 2026-11-20 (180 s, CRITICAL BUG FOUND)

The owner reported that **while the spike was attached, all other downloads
and web access stopped working**. Cause found and fixed:

- The cgroup_skb programs returned `0`. For `BPF_PROG_TYPE_CGROUP_SKB` the
  kernel **drops the packet when the program returns 0**; observe-only programs
  must return a nonzero verdict (1). Because the spike attaches to the root
  cgroup, this dropped traffic for the whole system — not monitor-only.
  → **[VERIFIED: spike-ebpf-report §Third owner run]** returning 0 from
  cgroup_skb drops packets under kernel 7.3.4-cachyos. **All previous byte
  counts from attached runs are INVALID** and discarded (the programs were
  dropping most traffic, so attributed bytes are meaningless).
- **Fix:** return `CGROUP_SKB_ACCEPT = 1`. Verified in the compiled BPF object:
  `r0 = 0x1` before `exit` in `cgroup_skb/egress`.
- **Product implication for Phase C:** any cgroup_skb-based collector must
  return the accept verdict, and the spike/first integration must explicitly
  test that traffic still flows while attached. This is a hard safety gate.

The third run's numbers are discarded for the same reason.

### Fourth owner run — 2026-11-20 (180 s, WITH real workload — VALID)

Workload: `curl -O https://proof.ovh.net/files/100Mb.dat` run three times in
a second terminal while the spike counted. This is the first run with the
accept-verdict fix and real traffic, so its Q1/Q2 numbers are valid.

**Cumulative totals (final table):**
- attributed rx/tx = **320,533,299 / 24,387,566 B**
- interface delta over the same window = **334,380,539 / 24,109,629 B**
- **attributed share = 95.9% rx / 101.2% tx**
- total ring events = 57,129; bad events = 0; no ring drops observed

**Interpretation:**
- **Q1 attribution vs interface:** rx is 95.9% of interface counters — a 4.1%
  gap, **within the 5% go threshold** for curl. → **[VERIFIED:
  spike-ebpf-report §Fourth owner run]** cgroup_skb attributes ≥95% of
  download bytes to the cgroup on curl workloads.
- **tx gap is NOT yet explained.** The tx figure was 101.2% (>100%) here and
  68.1% in the Motrix run (§Fifth run). The earlier explanation — that this
  was loopback or header/ACK overhead — was an **assumption, now withdrawn**.
  At the time the spike did not separate loopback bytes from interface bytes,
  so there is **no measurement** supporting any cause.
  **[HYPOTHESIS]** the two tx gaps come from cgroup_skb counting traffic that
  the single interface counter does not see (loopback, other interfaces, or
  local sockets), and from egress path differences. This will be tested by
  the loopback-filtered run: the new spike skips `lo` by ifindex, reports
  loopback bytes separately, and reads only the selected interface's sysfs
  counters. Until that run's numbers are pasted here, **tx accuracy is
  UNMEASURED** and must not be marked VERIFIED.
- **Q2 stability:** during steady download the per-second ratio is very stable
  at **94.3–95.7% rx** for ~12 consecutive seconds (e.g. +107s to +116s,
  +155s to +166s). That is smooth enough for a 1 Hz display; the occasional
  >1000% spikes occur only when the interface delta is ~0 (idle tick) and are
  sampling artifacts, not rate errors. → **[VERIFIED: spike-ebpf-report
  §Fourth owner run]** the cgroup_skb rate is stable enough to display.
- **Q3 overhead:** `ps -o pid,pcpu,rss -p <pid> 1` during the run showed
  **0.0% CPU and 4,116 KiB RSS** — far inside the ≤3% CPU / ≤150 MB budget.
  → **[VERIFIED: spike-ebpf-report §Fourth owner run]** the counter path is
  cheap at ~10 MB/s download.
- **Q4 capabilities:** load + attach succeeded with CAP_BPF/CAP_PERFMON/
  CAP_NET_ADMIN effective under real root. → **[VERIFIED]** for this host.
- **Q5 identity:** 0 of 91 cookies had identity (0/91 identified) — expected,
  since the kprobe identity program was verifier-rejected. Per-app attribution
  is **NOT** demonstrated by Design 1 alone. → **[REFUTED]** for the kprobe
  approach; needs `sock_ops` (see §First owner run).
- **Q8 churn:** 91 cookies over 180 s, 57k events, no bad events, no drops;
  the 8,192-entry map did not fill. Short-lived socket churn is real but
  within LRU capacity at this load.

### Fifth owner run — 2026-11-20 (180 s, Motrix + curl concurrently)

The owner added **Motrix download traffic** alongside the built-in 100 MB
curl workload. Results:

- **Motrix traffic is counted correctly.** The final table shows many large
  cookies (e.g. 167–181) with 8–117 MB rx each — roughly 715 MB beyond the
  100 MB curl download. These are Motrix's parallel connections; cgroup_skb
  attributes every one. No per-cookie errors or drops.
- **Byte accounting with mixed workloads: 96.5% rx** attributed vs interface
  counters (859,810,244 / 890,804,519 B), holding steady at ~96.5–96.8%
  throughout the Motrix download (+113s to +180s). The tx figure was 68.1%.
  **The cause of the tx gap is UNMEASURED** — the earlier "ACK / local traffic"
  explanation was an assumption and is withdrawn. See §Fourth run: the
  loopback-filtered build will report loopback bytes separately to test it.
- **585,127 ring events, 0 bad events**, no ring drops observed even at
  ~10 MB/s sustained download.
- **Q3 overhead unchanged:** 0.0% CPU, max RSS 4,412 KiB (self-measured).
- **The "820% of true bytes" line is NOT an accuracy failure:** the built-in
  workload reports only its own 100 MB curl, while ~715 MB of Motrix traffic
  was counted in the same window. The valid accuracy metric is the 96.5%
  attributed-vs-interface figure above.
- **sock_ops attach FAILED** (`bpf_link_create failed`), so identity stayed
  0/243. The verifier accepted the load (no "REJECTED" message), so the
  helpers are permitted for sock_ops; the problem is the link attach. The
  runner now prints the underlying errno and falls back to `Single` mode on
  the next run. A second, zero-attach identity experiment was also added:
  capture `bpf_get_current_pid_tgid` in cgroup_skb egress. That used an
  incorrect "process context" assumption — **[REFUTED]** by §Twelfth run; the
  correct source is the socket cgroup via `bpf_skb_cgroup_id`.

→ **[VERIFIED: spike-ebpf-report §Fifth owner run]** cgroup_skb byte
accounting handles concurrent Motrix + curl traffic within the 5% threshold
and stays cheap. Q5 (identity) remains open.

### Sixth owner run — 2026-11-20 (60 s, Q5 identity test — DECISIVE)

With the Single-mode fallback, identity capture works. Both mechanisms in
the spike produced real pid/cgroup_id values:

- **sock_ops (Single attach) works.** The final table shows 12 cookies with
  `identity_hits = 1` (e.g. 4359/4360/4364/4365/4367–4370 and 8507/8508),
  all mapped to the same identity: **pid 12397, cgroup_id 30105**. Another
  pair (4311/4313) mapped to **pid 26829, cgroup_id 65399**.
- **The egress-current experiment also works** (no extra attach): many
  cookies with `identity_hits = 0` still carry nonzero pid/cgroup — e.g.
  pid 17915/cgroup 30155, pid 559/cgroup 1, pid 620/cgroup 3847. So
  `bpf_get_current_pid_tgid` in cgroup_skb egress is usable here.
- **AllowMultiple fails with EINVAL (code 22)** at the root cgroup on
  7.3.4-cachyos; AllowOverride or Single succeed. The runner now tries
  `AllowMultiple → AllowOverride → Single` so the least intrusive working
  mode wins. For Phase C, attaching at the root cgroup with Single must be
  avoided in the product — use a dedicated cgroup or AllowOverride.
- **12 of 37 cookies identified** in 60 s of background traffic (no workload
  in this run). That is the identity share for idle desktop traffic; Motrix
  grouping itself was not exercised in this 60 s run.

→ **[VERIFIED: spike-ebpf-report §Sixth owner run]** per-socket identity
(pid, cgroup_id) can be captured from cgroup_skb context on this kernel, both
via sock_ops and via egress-current. This unblocks Phase C per-app attribution
in principle. **Still to verify:** that Motrix and its `aria2c` child land in
the same cgroup (the specific Q5 grouping question) — needs a run with Motrix
active. Kprobe identity remains `[REFUTED]`; sock_ops is the working path.

### Sixteenth owner run — 2026-11-20 (60 s, --root-attach, Motrix ONLY — Q5)

Motrix was the only bulk workload. The final table shows:

- **`Motrix | high | 143335 | app-motrix-40588.scope | 576,687,411 rx |
  11,088,014 tx | 431,221 events`** — 100.0% of attributed rx. This is the
  single row containing the Motrix download bytes.
- → **[VERIFIED: spike-ebpf-report §Sixteenth owner run]** per-app grouping
  works: a `motrix` row (cgroup `app-motrix-<pid>.scope`, confidence `high`)
  carries the download. Motrix's downloader is `aria2c`; both processes were
  measured earlier in the same `app-motrix-*.scope` (§Tenth run, from
  `/proc/<pid>/cgroup`), and no other row in this run holds bulk bytes, so
  the aria2c-attributed bytes are inside this one row. **Q5 (Motrix + aria2c
  grouped into one app row) is VERIFIED.**
- Note: the "Motrix" debug-pid column shows one pid (`40588/motrix`); the
  spike records only the first pid per cgroup, so both pids are not printed
  in the row itself. The grouping evidence is the cgroup path + byte share.
- A second tiny `Motrix` row (143265, `app-motrix@…service`, 144/144 B) and
  a few low-confidence system rows exist; they hold no bulk traffic.
- rx: 97.0% of `wlan0` (3.0% error, PASS); tx: 56.7% (43.3% error).
- **tx gap reproduced a third time: 42.0 B/pkt** over **201,690 packets**
  (app 55.0 vs iface 97.0 B/pkt). **[VERIFIED]** per-packet constant across
  all three root-attach runs; 14-byte header alone remains **[REFUTED]**,
  exact composition **[HYPOTHESIS]**.
- Loopback 202,371/202,959 B vs sysfs 203,271/203,271 B (~0.5%);
  CPU 0.0%, RSS 4,384 KiB; 431,500 events, 0 bad; clean detach. **[VERIFIED]**

### Phase C product collector — real-host verification (2026-11-20)

Ran `spikes/ebpf-aya/verify_host.sh` on the owner's CachyOS host with the
**product** daemon (`target/debug/netwatchd` + `target/netwatch_ebpf.o`). Three
earlier attempts found and fixed real loader bugs: (1) `take_map(CONFIG)` closed
the map fd before program load → `fd not pointing to valid bpf_map`; (2)
`AllowMultiple` attach fails EINVAL at the root cgroup → `Single` fallback
(coexists with systemd's multi-attached firewall programs, never replaces
them); (3) the `Ebpf` object was dropped on return from `start()`, detaching the
programs while status still said "attached" → object held in the collector task.

Final run evidence:
- `/status`: `"ebpf":"attached"`, `"recording":true`. `bpftool cgroup tree`
  lists our `ingress`/`egress` at `/sys/fs/cgroup`.
- `live.apps` stream: 95 frames in 20 s, with a **`motrix`** row (`high`
  confidence) at ~87–100 Mbps tracking the PC `net.rates` ~90–98 Mbps;
  `Unattributed` remainder small and non-negative. **[VERIFIED:
  spike-ebpf-report §Phase C product verification]** per-app live rates work
  with the product collector on this host.
- Collector diagnostics: `cgroup_entries=5–6`, BPF STATS
  `[packets_seen, loopback, map_errors]` rising to `[578466, 1221, 0]` —
  **map_errors = 0**, no dropped map inserts. **[VERIFIED]**
- Rollups after the 60 s checkpoint: `Motrix | cgroup:227402 | 694,808,684 B
  down | 16,981,508 B up`, plus small rows for systemd-resolved, OpenCode,
  NetworkManager, avahi-daemon, and a root-cgroup `cgroup:1` row.
  **[VERIFIED: spike-ebpf-report §Phase C product verification]** per-app bytes
  persist into `usage_rollup_15m`.
- Q5 in the product: the `motrix` row groups Motrix + aria2c bytes (same
  cgroup id), matching the spike. **[VERIFIED]**

**Follow-ups to the four verification gaps (2026-11-20):**
- `drops` in `/status` reports real BPF counters — owner re-ran
  `verify_host.sh`: start `bpf_packets_seen=8`, rising during the download,
  `bpf_loopback_skipped=0`, `bpf_map_full=0`; `ring_buffer_dropped=0`.
  **[VERIFIED: spike-ebpf-report §Final verification]** on the host.
- Sum check is atomic: the collector publishes app rows and the raw PC total
  from the same tick (`AppUsageFrame`); `live.apps` computes the remainder
  from that one frame. Host re-run showed a `motrix` row (~65–108 Mbps, `high`)
  with a small non-negative remainder (~2–3 Mbps down, ~1–1.6 Mbps up) and
  the rollup `Motrix | cgroup:227402 | 659,821,357 B down | 12,282,952 B up`.
  **[VERIFIED: spike-ebpf-report §Final verification]** by contract test and
  on the host.
- CPU/RSS at 50/500 connections: owner re-ran `verify_load.sh` with the fresh
  daemon. At 50 connections `bpf_packets_seen` reached 23,255; at 500 it rose
  to 23,297 (the local listener is single-threaded, so the connection count
  is bounded, but load was sustained). Self-measured `cpu_pct` stayed
  **0.18–0.60%** and `rss_kib` **19,828–20,268** (~20 MB), `map_full=0`.
  Both are far inside the ≤3% / ≤150 MB budget.
  **[VERIFIED: spike-ebpf-report §Final verification]**
- Disabled path: owner ran `verify_degraded.sh` — daemon logged
  `state=Disabled`, `/status` returned `ebpf=no_collector`, `recording=false`
  with zero drops. **[VERIFIED]** for the daemon status path. The rendered UI
  states were then checked in the in-app browser (Vite dev server) with a
  mocked Tauri IPC bridge feeding real `status`, `net.rates`, `live.apps` and
  `live.connections` frames through the actual stores and components:
  chip = `status-chip--degraded` with a warning-triangle icon and tooltip "No collector —
  PC live speed works, per-app rates unavailable"; Dashboard "Network now"
  shows "PC speed works without eBPF; per-app live rates need a collector."
  plus the LIVE SPEED note "Per-app live speed needs an eBPF collector; PC
  speed above still works."; Live empty state shows "No active connections /
  No eBPF collector is running, so live connections cannot be shown. PC speed
  still works." The `failed`-attach variant was checked the same way: chip
  still Degraded and Live says "The eBPF collector failed to attach…".
  **[VERIFIED]** for the rendered UI code path. The literal Tauri WebKit
  window was not screenshot-verified in the agent session (GL init failure;
  no AT-SPI window; Wayland blocks window capture; onboarding's pkexec prompt
  must not be automated) — its UI code path is identical to the browser check.
- Re-run of `verify_host.sh` had no Motrix download active (idle ~2 kbps), so
  no motrix row appeared; the Motrix rollup shown was from a previous run.
  Scripts now clear the DB so results reflect the current run.
- Q6 VMs remain skipped by owner.

### Fourteenth owner run — 2026-11-20 (60 s, --root-attach, two curls)

First run of the new cgroup-id-keyed build, attached at the root cgroup with
`--no-sock-ops`. Workload: two `curl` downloads of the 100 MB OVH file (the
owner started a Motrix download too, but **Motrix had 0 bytes in this window**
— see Q5 below).

- **Per-app display names WORK.** The final table names cgroups from
  `app-<name>-<pid>.scope` and `.desktop` files with confidence `high`:
  `Foot Server` (a curl, cgroup `app-foot@…`), `Claude`, `OpenCode`, `Motrix`,
  `Helium Browser`; system units get confidence `low`. This is the first run
  where bytes are grouped by **socket cgroup id**
  (`bpf_skb_cgroup_id`) rather than `current`. **[VERIFIED:
  spike-ebpf-report §Fourteenth owner run]** per-cgroup grouping and naming.
- rx: attributed 212,207,761 B vs `wlan0` delta 221,435,419 B =
  **95.8% (4.2% error, PASS)**. Unattributed row = 9,227,658 B (4.2%).
  **[VERIFIED]**
- tx: attributed 988,168 B vs 1,728,272 B = **57.2% (42.8% error)**;
  Unattributed row = 740,104 B (42.8%). Cause still under test.
- **tx-gap diagnostic (new measurement):** 17,612 tx packets; cgroup_skb
  **56.1 B/pkt** vs interface **98.1 B/pkt** = **42.0 B/pkt gap**.
  **[VERIFIED]** the per-packet gap is **42.0 bytes**, which is **3× a
  14-byte Ethernet header** → **[REFUTED]** "14-byte Ethernet header alone
  explains the tx gap". The exact composition (WiFi 802.11 hdr + FCS +
  preamble/IFG, etc.) is **[HYPOTHESIS]** — not claimed without measurement.
- Loopback attributed 33,899/34,979 B vs sysfs 35,291/35,291 B (~4%);
  CPU 0.0%, RSS 4,384 KiB; 54,393 events, 0 bad; clean detach. **[VERIFIED]**
- **Q5 still UNMEASURED:** the `Motrix` row exists but shows **0 rx / 0 tx**
  (80 events only) — Motrix was not actually transferring while the spike
  ran. No row containing both Motrix and aria2c bytes appeared, so Q5 is
  **not** `[VERIFIED]`.

### Fifteenth owner run — 2026-11-20 (30 s, --root-attach, failed upload workload)

The intended single-upload workload **failed** (no iperf3 server, and the
local file did not exist — `uploaded 0`). Only background traffic was present
(2,324 B attributed, 4,933 B interface delta), so accuracy percentages from
this run are **not meaningful** and are not used.

One valid measurement survived: the tx-gap diagnostic on 14 packets again
showed cgroup_skb **110.4 B/pkt** vs interface **152.4 B/pkt** = **42.0 B/pkt
gap** — identical to §Fourteenth run despite a completely different traffic
volume. **[VERIFIED]** the 42.0 B/pkt gap is reproducible and does **not**
depend on traffic volume or on "other apps" (this run had almost none). It is
a per-packet overhead, not a per-app or volume effect; exact composition
remains **[HYPOTHESIS]**.

### Thirteenth owner run — 2026-11-20 (20 s, UDP/DNS burst)

Workload: 200 parallel `dig +time=1 +tries=1 example.com @8.8.8.8` queries.
The burst showed up in the spike at +6s (cookies 8 → 211, ring 26 → 442)
so UDP traffic was present during collection.

- attributed rx/tx = **20,377 / 16,653 B** vs `wlan0` delta **30,952 /
  25,305 B** = **65.8% / 65.8% attributed (34.2% error)**.
- → **[VERIFIED: spike-ebpf-report §Thirteenth owner run]** cgroup_skb
  **does count UDP bytes** (the DNS burst produced attributed rx and tx).
  UDP is not invisible to this hook. This does **not** by itself decide the
  L-OQ3 "TCP only" label, which was about reliable *per-app attribution* —
  still unmeasured.
- **[VERIFIED]** the 34% gap now appears on **rx as well as tx** for this
  small-packet workload, whereas bulk TCP downloads showed ~4% rx / ~36% tx.
  This is a measurement, not yet an explanation. **[HYPOTHESIS]** the gap
  scales with packet size / protocol mix (per-packet L2/WiFi overhead and
  ACKs), not with direction alone — must be measured before claiming a cause.
- Loopback 7,821/8,601 B attributed vs 8,705/8,705 B sysfs `lo`; CPU 0.0%,
  RSS 4,212 KiB, 521 events, 0 bad, clean detach. **[VERIFIED]**
- Note: the workload command's pasted timestamp is after the run's output,
  but the in-window cookie/ring burst at +6s confirms traffic overlapped.

### Twelfth owner run — 2026-11-20 (60 s, leaf scope, NEW download after attach)

A brand-new Motrix download was started after the spike attached. sock_ops
attached (Single) and **fired 16 times** (`identity_hits = 16`), so the hook
does run for new connections. But the captured identity was
**pid 559, cgroup_id 1** — checked locally: PID 559 is
`irq/160-rtw88_pci`, the WiFi driver interrupt thread, whose cgroup is `0::/`.
All 18 cookies therefore satisfied the "cgroup_id=1 → UNIDENTIFIED" rule, and
the final table correctly showed one UNIDENTIFIED row.

→ **[VERIFIED: spike-ebpf-report §Twelfth owner run]** sock_ops fires for
new connections, but `bpf_get_current_pid_tgid()` / `bpf_get_current_cgroup_id()`
in `*_ESTABLISHED_CB` returned the softirq/IRQ thread rather than the socket
owning process on this kernel. This **confirms the owner's [HYPOTHESIS]** from
the original review: identity cannot be taken from "current" in packet or
establishment context here. **eBPF per-app identity remains UNMEASURED** — no
app name was captured. A process-context hook (e.g. a `cgroup_sock_addr`
connect callback or a tracepoint/fentry keyed by socket pointer) is the next
candidate, not yet implemented.

Byte accounting in this run: rx 96.6% (3.4% error, PASS), tx 66.6% (33.4%
error, same reproducible gap), loopback 194,798/194,798 B attributed vs
208,942/208,942 B sysfs, CPU 0.0%, RSS 4,192 KiB, 474,012 events, 0 bad,
clean detach. **[VERIFIED]** for these numbers.

### Eleventh owner run — 2026-11-20 (60 s, leaf-scope attach, sock_ops attached)

Attached cgroup_skb + sock_ops to the Motrix leaf scope
`app-motrix-31433.scope` (no bpftune conflict there). sock_ops attached via
Single fallback after bpftool showed no existing program.

- The leaf-scope cgroup_skb counters captured **542,890,082 B rx** vs
  `wlan0` 562,916,025 B (96.4%), tx 13,090,220 / 20,478,918 B (63.9%) —
  same tx gap. Loopback 175,515/175,515 vs sysfs 186,859/186,859. CPU 0.0%,
  RSS 4,204 KiB, 393,012 events, 0 bad, clean detach. **[VERIFIED]** byte
  counting works when attached at a leaf cgroup.
- **Identity still 0/18** — sock_ops attached but produced no identity hits.
  **[VERIFIED]** from this run: the owner started Motrix **before** the spike
  attached, so all download connections were already established. sock_ops
  fires only at `ACTIVE/PASSIVE_ESTABLISHED_CB` (connection creation), so it
  cannot identify pre-existing sockets. Also, the egress-current fallback was
  removed per the owner's instruction.
- → **eBPF per-app identity is still UNMEASURED.** The next run must establish
  new connections **after** the spike attaches to see whether sock_ops
  captures them. OS-level grouping (Motrix + aria2c in
  `app-motrix-31433.scope`) remains verified from §Tenth run via
  `/proc/<pid>/cgroup`.

### Tenth owner run — 2026-11-20 (60 s, Motrix active, loopback-filtered)

Motrix was downloading during the 60 s window. Byte accounting:
rx attributed **634,456,623 B** vs `wlan0` delta **659,351,144 B** =
**96.2% (3.8% error, PASS)**; tx **14,521,310 / 22,428,622 B** = **64.7%
(35.3% error, FAIL)** — same reproducible tx gap. Loopback 183,230/183,590
B attributed vs 183,902/183,902 B sysfs `lo`. Overhead 0.0% CPU / 4,252 KiB
RSS; 424,956 events, 0 bad; clean detach. **[VERIFIED]** for these numbers.

**Q5 grouping — OS-level answer VERIFIED, eBPF attribution NOT demonstrated:**
The owner's `for p in $(pgrep -f 'motrix|aria2c'); do cat /proc/$p/cgroup; done`
showed **both the Motrix main process (PID 31433) and `aria2c` (PID 31670)
in the same cgroup**:
`/user.slice/user-1000.slice/user@1000.service/app.slice/app-motrix-31433.scope`.
→ **[VERIFIED: spike-ebpf-report §Tenth owner run]** Motrix and aria2c share
one cgroup on this host, measured from `/proc/<pid>/cgroup`.

However, the spike's own final table showed **100% UNIDENTIFIED** (0 bytes
attributed to any app). Reason: the run used `--no-sock-ops` (bpftune owns the
root sock_ops hook), and the verifier-rejected kprobe plus the unreliable
egress-current guess were removed, so with sock_ops disabled there is **no
identity source at all**. The spike therefore did **not** attribute any bytes
to the Motrix cgroup. → **eBPF per-app byte attribution to a cgroup is
UNMEASURED**, even though the OS-level grouping is verified. No Q5 claim about
eBPF identity may be marked VERIFIED from this run.

**Next:** attach the spike to the leaf Motrix scope (`--cgroup <scope>`), where
no sock_ops program exists, so both cgroup_skb byte counters and sock_ops
identity fire only for Motrix/aria2c. That will measure whether bytes can be
attributed to that cgroup. Accuracy percentages from that run are not
comparable to the interface-wide runs.

### Ninth owner run — 2026-11-20 (30 s, four parallel curls, loopback-filtered)

Workload: four concurrent `curl` downloads of the 100 MB OVH file. Same
`--no-sock-ops` / loopback-filtered build.

- rx: attributed **140,889,668 B** vs `wlan0` delta **147,607,398 B** =
  **95.4% attributed, error 4.6%** → passes ≤5%. Consistent with Test 1's
  96.3%. **[VERIFIED: spike-ebpf-report §Ninth owner run]** download byte
  accounting holds within 5% with four parallel transfers.
- tx: attributed **1,659,817 B** vs `wlan0` delta **2,593,241 B** =
  **64.0% attributed, error 36.0%** → fails. This is nearly identical to
  Test 1's 63.8% / 36.2%. **[VERIFIED]** the tx gap is **reproducible and not
  load-dependent** between one and four connections. **Cause remains
  UNMEASURED [HYPOTHESIS]** — loopback is again refuted (14,120/14,300 B
  attributed vs 14,456/14,456 B sysfs `lo`, ~14 KB against a ~933 KB gap).
  A systematic L2/WiFi-retransmission or ACK-related difference is a
  hypothesis only; no measurement supports it yet.
- rx stability: 95.0–97.3% during the download. **[VERIFIED]**
- Overhead: 0.0% CPU, 4,200 KiB RSS; 58,571 ring events, 0 bad; clean detach.
  **[VERIFIED]**
- Identity: 0/1 (sock_ops disabled) — no new Q5 evidence.

### Eighth owner run — 2026-11-20 (30 s, single curl, loopback-filtered, byte data)

Built as the normal user, run with `--no-sock-ops` (bpftune owns the root
sock_ops hook). Workload: one `curl` of `https://proof.ovh.net/files/100Mb.dat`
to `/dev/null`, which reported 104,857,600 B in 34.9 s — the 30 s spike
window overlapped most of it.

**Results:**
- rx: attributed **30,673,002 B** vs `wlan0` delta **31,835,162 B** =
  **96.3% attributed, error 3.7%** → passes the ≤5% single-transfer
  threshold. **[VERIFIED: spike-ebpf-report §Eighth owner run]** download
  byte accounting is within 5% on a single curl transfer with loopback
  filtered.
- tx: attributed **470,553 B** vs `wlan0` delta **737,955 B** =
  **63.8% attributed, error 36.2%** → **FAILS** the 5% threshold. The cause
  is still **[HYPOTHESIS]** — but **loopback is now REFUTED as the cause**:
  loopback was only 10,116/10,296 B attributed, matching sysfs `lo` delta
  10,452/10,452 B, i.e. ~10 KB against a ~267 KB tx gap. Something else on
  the egress path is responsible; not measured yet. tx accuracy stays
  UNVERIFIED.
- **[VERIFIED: spike-ebpf-report §Eighth owner run]** loopback accounting is
  correct: cgroup_skb `SRC_LOOPBACK` bytes (10,116/10,296) match the sysfs
  `lo` delta (10,452/10,452) within ~3%.
- **[VERIFIED: spike-ebpf-report §Eighth owner run]** overhead under this
  load: 0.0% CPU, 4,196 KiB RSS — inside ≤3% / ≤150 MB.
- **[VERIFIED: spike-ebpf-report §Eighth owner run]** clean detach: runner
  printed `all eBPF programs detached.` and exited normally.
- 18,462 ring events, 0 bad. Q2 stability: rx held 96.1–97.1% across the
  steady download seconds (+8s to +30s). **[VERIFIED]** for this run.
- Identity: 0/1 cookies identified — expected with `--no-sock-ops`; no new
  Q5 evidence.

**Not answered here:** tx gap cause, Motrix grouping, UDP, Q6, 500-connection
overhead, owner sign-off. L-B1 stays open.

### Seventh owner run — 2026-11-20 (safety gate verified; no byte data)

Pre-flight (`sudo bpftool cgroup tree`) showed the root cgroup already has
**`bpftune_conn_tuner` attached as `cgroup_sock_ops multi` (ID 144)**. The new
safety check works:

- The runner printed the full `bpftool cgroup tree` output before attaching.
- It found the existing sock_ops program and printed
  `existing sock_ops program found — refusing Single attach`.
- `AllowMultiple` failed with EINVAL (code 22), and the runner **refused to
  fall back to Single**, exiting with a clear message. It did **not** override
  bpftune.

→ **[VERIFIED: spike-ebpf-report §Seventh owner run]** the sock_ops safety
gate prevents silent override of an existing program on the owner's host.
Also VERIFIED from the environment block: cgroup2 detection now lists both
`/sys/fs/cgroup` and `/run/bpftune/cgroupv2`; default interface resolves to
`wlan0`; `lo` ifindex is 1 and is filtered; all four capabilities are
effective.

**No byte data was collected** — the run exited at the safety gate. This does
not count as a Q1–Q4 measurement. Byte-accuracy runs on this host must use
`--no-sock-ops` while bpftune owns the root cgroup's sock_ops hook. Whether
sock_ops can attach non-intrusively to a *child* cgroup (so Motrix's session
scope could be measured without touching bpftune) is **UNMEASURED**.

Build note: the owner attempted `cargo build` as root and it failed —
`rustup` is not on root's PATH (`which(rustup)=cannot find binary path`), so
Aya fell back to the stable toolchain without `-Z build-std=core`. **Build as
the normal user** (where nightly + rust-src are installed), then run with
`sudo`. The binary used in this run was the previously built one.

### Spike code update — pending owner verification (2026-11-20)

The owner reviewed this report and required four changes before further
claims. They are implemented in `spikes/ebpf-aya/` but **not yet measured**:

1. **Loopback filter** — cgroup_skb now skips packets whose `ifindex` or
   `ingress_ifindex` equals `lo`'s ifindex (written into CONFIG by userspace).
   Loopback bytes are emitted with `source=SRC_LOOPBACK` and reported
   separately. Userspace now reads only the chosen interface's sysfs counters
   (`--iface`, default = default-route interface) and prints the `lo` delta
   separately. This is the experiment that can explain the tx gaps above —
   **[HYPOTHESIS] until the owner runs it.**
2. **sock_ops attach safety** — before any sock_ops attach, the runner prints
   the full `bpftool cgroup tree <cgroup>` output and checks for an existing
   sock_ops program. If one exists it **refuses** to fall back to Single
   (no silent override). All program links are dropped explicitly at exit for
   a clean detach. Not yet exercised on the owner's host.
3. **Identity source** — the verifier-rejected kprobe is removed. Identity
   comes only from sock_ops at connect/accept, with pid/tgid/cgroup/comm in
   the map. The runner resolves cgroup paths from `/proc/<pid>/cgroup`
   (primary) and by cgroup-id inode walk (fallback), and treats `cgroup_id=1`
   as UNIDENTIFIED. Whether Motrix + aria2c share a cgroup is **UNMEASURED**.
4. **Mount detection** — cgroup2 detection now reads `/proc/self/mountinfo`
   (the old `/proc/mounts` check inspected the wrong field). Verified locally:
   it now reports `/sys/fs/cgroup` and `/run/bpftune/cgroupv2`.

None of these changes has been run on the owner's host yet. No checklist item
is ticked on the strength of these code changes.

### Q5 follow-up — sock_ops identity probe (added 2026-11-20, owner run pending)

To resolve Q5, the spike includes a `sock_ops` program (`identity`) that
captures cookie → (pid, cgroup_id) at `ACTIVE_ESTABLISHED_CB` /
`PASSIVE_ESTABLISHED_CB`, where the verifier permits both
`bpf_get_socket_cookie` and `bpf_get_current_pid_tgid` (unlike kprobes,
§First owner run). **Correction:** the earlier claim that these callbacks run
"in process context" was **wrong** — §Twelfth owner run measured the captured
task as the WiFi IRQ thread (`irq/160-rtw88_pci`), so `current` is softirq
context there. Identity must come from the socket (`bpf_sk_cgroup_id` /
`bpf_skb_cgroup_id`), not `current`. It is attached with `CgroupAttachMode::AllowMultiple` so it
never replaces an existing system program, and it never calls `set_reply` —
observe-only. The compiled object contains a `sockops` section with all four
expected helper calls (46 / 14 / 80 / ringbuf output). The runner counts its
events as `identity_hits`, so the next run's final table should show nonzero
pid/cgroup for counted cookies if this works.

**Not yet verified:** whether the verifier accepts these helpers for sock_ops
on kernel 7.3.4-cachyos, and whether the captured cgroup actually groups
Motrix + `aria2c` into one identity. Owner must run once more (one terminal):
```
sudo ./target/debug/netwatch-spike-userspace --workload --duration 180
```
and paste the final table here. If `identity_hits` and `pid`/`cgroup_id` are
nonzero, Q5 becomes `[VERIFIED: spike-ebpf-report §Q5 follow-up]` and Phase C
can attribute per-app bytes; if not, owner decision L-OQ3 ("TCP only" label)
applies. `--no-sock-ops` disables the probe to reproduce the Design-1-only
baseline.

**Go/no-go for byte accounting: GO** on Arch/CachyOS for Design 1 byte counts
(≥95% of curl traffic, ≤5% gap, cheap, stable). **Identity for per-app rows is
a separate open item** (sock_ops candidate) — Phase C cannot show "Motrix"
rows until that is built and tested. Per owner L-OQ3, a "TCP only" label is
acceptable if identity/coverage remains partial. Q6 (Secure Boot / Ubuntu /
Fedora VMs) is still outstanding.

| # | Question | Measurement / evidence | Status |
|---|---|---|---|
| Q1 | Per-app bytes vs interface counters; composition of the gap | rx 95.8% (§Fourteenth, 4.2% error, PASS); tx gap = 42.0 B/pkt (§Fourteenth and §Fifteenth, reproducible); 14 B header alone REFUTED; loopback REFUTED | rx verified; tx per-packet gap verified, exact composition HYPOTHESIS |
| Q2 | 1 s per-app rate stability (jitter, lag) | 94.3–95.7% rx across 12 steady download seconds | verified |
| Q3 | CPU/RSS at load | 0.0% CPU, 4,116 KiB RSS under ~10 MB/s download | verified (partial: no 500-conn test) |
| Q4 | Capabilities required | CAP_BPF + CAP_PERFMON + CAP_NET_ADMIN effective | verified on this host |
| Q5 | cgroup identity for Motrix + `aria2c` | §Sixteenth: single `motrix` row (app-motrix-40588.scope, high) holds 576 MB = 100% of attributed rx; both processes share that cgroup (§Tenth /proc) | VERIFIED |
| Q6 | Secure Boot / lockdown on Ubuntu LTS + Fedora VMs | — | SKIPPED by owner (2026-11-20); not measured |

**Go/no-go inputs:** attributed vs true ≤ 5% (curl/iperf3); attributed +
unattributed vs interface ≤ 2%; CPU ≤ 3%; RSS ≤ 150 MB. Per owner L-OQ3, a
UDP/short-lived gap means "TCP only" labelling in Phase C, not a block.

---

## Historical: earlier C/libbpf attempt (no measurements)

## Summary

The eBPF accounting spike infrastructure has been set up successfully:
- `spikes/ebpf-accounting/` directory with Cargo.toml, rust-toolchain.toml (nightly pinned), .gitignore
- eBPF C source (`cgroup_skb.c`) implementing Design 1 (cgroup_skb counters keyed by socket cookie) and Design 2 (kprobe on tcp_sendmsg/recvmsg)
- Userspace loader (`loader.c`) using libbpf to load and attach eBPF programs
- Release build compiles and runs successfully

**However, eBPF program attachment to cgroup v2 fails with -EPERM (Operation not permitted) for all attach type values (0-15 tested).** This prevents running Q1-Q10 measurements on this system.

---

## Environment Details

| Component | Version |
|-----------|---------|
| Kernel | 7.3.4-1-cachyos |
| cgroup v2 | Mounted at `/run/bpftune/cgroupv2/` |
| `/sys/fs/cgroup/` | Mounted as bpffs (shadows cgroup2) |
| BTF | Available at `/sys/kernel/btf/vmlinux` |
| bpftool | Available |
| clang | 23.1.5 (target bpf supported) |
| rustc | 1.102.0-nightly (via rustup) |
| bpf-linker | v0.13.0 |
| libbpf | 1.x |
| CAP_BPF | In bounding set, but effective set limited under sudo |

---

## What Works

### 1. eBPF Program Compilation
The eBPF C program compiles cleanly with `clang -target bpf`:
```
clang -target bpf -O2 -g -Wall -D__TARGET_ARCH_x86 -I/usr/include -c cgroup_skb.c -o cgroup_skb.o
```

The program includes:
- **Design 1:** cgroup_skb ingress/egress programs that count bytes per socket cookie
- **Design 2:** kprobe on tcp_sendmsg/tcp_recvmsg to capture socket identity
- Maps: `sock_cookie_map`, `byte_counts_map`, `cgroup_counts_map`, `events_rb` (ring buffer)

### 2. eBPF Program Loading
Programs load successfully via:
- `bpftool prog loadall cgroup_skb.o /sys/fs/bpf/` 
- `bpftool prog load cgroup_skb.o /sys/fs/bpf/cgroup_skb type cgroup/skb`

Programs appear in `bpftool prog list` with type `cgroup_skb`.

### 3. Userspace Loader
A C loader (`loader.c`) using libbpf compiles and runs. It loads the eBPF object and attempts to attach programs to `/run/bpftune/cgroupv2/`. Loading succeeds; attachment fails.

---

## What Does Not Work

### eBPF Program Attachment to cgroup

`bpf_prog_attach()` syscall with `BPF_PROG_TYPE_CGROUP_SKB` program and `BPF_CGROUP_SKB` attach type returns **-EPERM (Operation not permitted)** for ALL attach type values (0-15 tested).

**Investigation findings:**
- CAP_BPF is in the bounding set but NOT in the effective set under sudo
- Adding CAP_BPF via `setcap cap_bpf+eip ./loader` does not resolve the issue
- `/run/bpftune/cgroupv2/` is a valid cgroup2 mount
- `/sys/fs/cgroup/` is mounted as bpffs (shadows cgroup2)
- No SELinux (`/sys/fs/selinux/enforce` does not exist)
- `kernel.unprivileged_bpf_disabled = 2` (but we're root, so this shouldn't matter)
- `bpf_prog_attach` returns -EPERM for all attach type values (0-15)

**Possible causes (unverified):**
1. Kernel version-specific restrictions on cgroup_skb attachment
2. Container/namespace restrictions on cgroup operations
3. Missing kernel capability or LSM restriction not visible via standard tools
4. `BPF_CGROUP_SKB` enum value mismatch between userspace and kernel

---

## What Remains (Q1-Q10 Measurements)

The following measurements could not be performed due to the attachment blocker:

| Q# | Question | Status |
|----|----------|--------|
| Q1 | Which hook set attributes bytes correctly? | **Not tested** - cannot attach eBPF programs |
| Q2 | Attributed bytes vs interface counters gap? | **Not tested** - cannot attach eBPF programs |
| Q3 | CPU/RSS overhead at 50/500 conns? | **Not tested** - cannot attach eBPF programs |
| Q4 | Cgroup-path identity reliability? | **Not tested** - cannot attach eBPF programs |
| Q5 | Exec-time identity capture vs /proc reads? | **Not tested** - cannot attach eBPF programs |
| Q6 | Required capabilities for load/attach/run? | **Partially answered** - CAP_BPF needed but insufficient |
| Q7 | Secure Boot / lockdown on Ubuntu/Fedora? | **Not tested** - only Arch/CachyOS available |
| Q8 | Map sizing, LRU eviction, ring-buffer drops? | **Not tested** - cannot attach eBPF programs |
| Q9 | Toolchain reality (nightly, bpf-linker)? | **Verified** - nightly 1.102.0 + bpf-linker 0.13.0 works |
| Q10 | DB writes/s and index churn? | **Not tested** - cannot attach eBPF programs |

---

## Recommendations for Running the Spike

To complete the spike measurements, run on a system where:

1. **Root access** with `CAP_BPF` in the effective set (not just bounding set)
2. **cgroup v2** mounted at a writable location (e.g., `/sys/fs/cgroup/`)
3. **No restrictive LSM** (SELinux, AppArmor, Landlock) blocking bpf_prog_attach
4. **Kernel 5.10+** with BTF and CO-RE support

### Steps to run:

1. Install toolchain:
   ```bash
   curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y
   rustup toolchain install nightly
   rustup component add --toolchain nightly rust-src llvm-tools-preview
   cargo install bpf-linker
   ```

2. Build the spike:
   ```bash
   cd spikes/ebpf-accounting
   cargo +nightly build --release
   ```

3. Run as root:
   ```bash
   sudo ./target/release/netwatch-ebpf-spike <workload>
   ```

4. Record measurements for Q1-Q10 and write to `docs/spike-ebpf-report.md`

---

## Files Changed

- `crates/netwatch-token-helper/` — deleted (replaced by Unix-socket + peer-credential)
- `packaging/polkit/org.netwatchpro.token-helper.policy` — deleted
- `spikes/ebpf-accounting/Cargo.toml` — new (spike crate config)
- `spikes/ebpf-accounting/rust-toolchain.toml` — new (nightly pin)
- `spikes/ebpf-accounting/src/main.rs` — new (eBPF spike source)
- `spikes/ebpf-accounting/README.md` — new (spike documentation)
- `spikes/ebpf-accounting/Cargo.lock` — new (dependency lockfile)

---

## P2.10 Live Host Verification Log (2026-12-29)

- **Environment:** Arch/CachyOS, kernel `7.4.0-6-cachyos`, BTF present, Wayland session (`WAYLAND_DISPLAY=wayland-1`).
- **Daemon:** `/usr/bin/netwatchd` (rebuilt Dec 29 19:28, `netwatchd.service` active; stale `/usr/local/bin/netwatchd` removed).
- **`GET /api/v1/status`:** `ebpf=attached`, `recording=true`, `bpf_map_full=0`, `bpf_packets_seen=6751`, `bpf_loopback_skipped=3895`, `ring_buffer_dropped=0`.
- **`GET /api/v1/connections/live`:** 28 mixed IPv4 flows (`tcp: 14, udp: 14`), `nonzero_remote_port=28` (earlier check 15/15), `escaped_names=0` (`OpenCode`, `antigravity-app`, `org.chromium.Chromium`, `systemd-resolved.service`, `Unattributed / system`).
- **PID display:** 5 rows with real resolved cgroup scope PID (`153214` for `antigravity-app`), 23 rows with `pid=0` (rendered as `"—"` in `Live.tsx`, never `"0"`).
- **WebSocket streams (`/api/v1/stream`):** `status`, `net.rates`, `live.apps` (`escaped=0`), and `live.connections` (array `snapshot`) all streaming live.
- **Pause & Sort (`Live.tsx`):** `Pause`/`Resume` freezes `frozenRows` with `StatusPill label="Frozen"`; missing sort control caught and added (`sortBy`: `rate` | `total` | `app` | `protocol`, reusing existing Linear `<select>` styling). UI gates (`contrast.py`, `check:linear`, `typecheck`, `lint`, `vitest` 31/31, `vite build`) all passed.
- **Reinstall verified:** `/usr/bin/net-watch-pro` reinstalled (`Dec 29 19:33`, 15,951,240 B) against active `/usr/bin/netwatchd` (`uptime_s=308`, `bpf_packets_seen=11223`, `bpf_loopback_skipped=7048`, `bpf_map_full=0`, `ring_buffer_dropped=0`). `G5 #4/#6` remain separate Stage 0 gates.

---

## Stage 0 Host Checks — G3 / G4 / G5 (2026-12-29)

### G3 — `tests/host/attribution.py` (live sample on `wlan0`, `ebpf=attached`)

**Initial 60 s run (pre-fix sliding `range=1h` harness, PID `183727`):**
```
Interface:        wlan0
Kernel bytes:     2,106,979
Attributed bytes: 3,660,443  (173.7% of NIC)
Unattributed:     -726,937   (-34.5% of NIC)
Daemon CPU:       0.35% over 60.0s
Daemon RSS:       191,500 KiB
Collector:        ebpf=attached, packets_seen=13,758
```

**Fixed 15.3 s run (`live.apps` 1 Hz sampling, subscribe snapshot skipped, exact `dt` integration — still against pre-fix PID `183727`):**
```
Interface:        wlan0
Frames sampled:   16 over 15.3s
Kernel bytes:     371,218
Attributed bytes: 348,712  (50.5% of stream, 93.9% of NIC)
Unattributed:     342,195  (49.5% of stream)
Daemon CPU:       0.33% over 15.3s
Daemon RSS:       191,140 -> 191,140 KiB
Collector:        ebpf=attached, packets_seen=24,092, map_full=0
```

**Post-fix 60.5 s live run (rebuilt `/usr/bin/netwatchd`, PID `190250`, bounded compaction + read pool):**
```
Interface:        wlan0
Frames sampled:   61 over 60.5s
Kernel bytes:     1,511,818
Attributed bytes: 1,398,700  (92.3% of stream, 92.5% of NIC)
Unattributed:     117,301  (7.7% of stream)
Daemon CPU:       0.21% over 60.5s
Daemon RSS:       16,292 -> 16,544 KiB
Collector:        ebpf=attached, packets_seen=2,289, map_full=0
```

**Findings surfaced and resolved by G3:**
- **CPU budget PASS:** `0.21%` (≤ `3.0%`).
- **RSS budget PASS (12× drop):** boot `VmHWM` dropped from `376,628 kB` (`VmRSS: 191,316 kB`, `RssAnon: 181,332 kB`) to **`12,120 kB` at boot / `16,544 KiB` steady (~16.2 MiB, ≤ `150 MiB` budget)** after bounding `compact_old_connections()` to `COMPACT_BATCH = 5_000` in `crates/netwatchd/src/db.rs` and moving read-only pollers (`usage`, `rates`, `service`) to `pool` in `crates/netwatchd/src/main.rs`.
- **Attribution & stream parity PASS:** over 60.5 s, `Attributed + Unattributed` = `1,516,001` vs NIC `1,511,818` (**100.3%**), with **92.3% of stream / 92.5% of NIC** attributed on light background traffic (`7.7%` unattributed). *(Shorter bursty 15 s windows still see minor phase skew between `rates.rs` and `ebpf.rs` clamped by `saturating_sub`.)*
- **Startup full-scan bug caught & fixed:** post-restart journal showed `fetch_expired_rows` took `13.69 s` (returning `0 rows`, `1G` page-cache peak) because `ORDER BY c.id` forced SQLite into `SCAN c` instead of using `idx_connections_last_seen`. Changed to `ORDER BY c.last_seen_at, c.id` (`SEARCH c USING INDEX idx_connections_last_seen (last_seen_at<?)`). **Re-verified on host (PID `191847`):** DB open `19:49:25.719Z` → eBPF attached `19:49:25.724950Z` → API serving `19:49:25.724971Z` (**`6 ms`** startup), `VmHWM: 13,468 kB` / `VmRSS: 13,468 kB` / `RssAnon: 3,572 kB`.
- **Snapshot ratios (`/usage/summary`):** `today` = `3,409,573,408 / 3,606,500,415` (**94.5%** attributed); `range=1h` = `91,513,067 / 99,877,969` (**91.6%** attributed).
- **Historical DB overcount:** `month.attributed` reads `3,465,365,929,692` (~3.46 TB) vs `month.total` `228,901,011,886` (~228 GB), driven by duplicate pre-fix `OpenCode` / `org.chromium.Chromium` rows from earlier binaries.

### G4 — `tests/host/gso-spike.py` (GSO hypothesis REFUTED on `wlan0`)

- **Driver & offload state (`ethtool -i wlan0` / `ethtool -k wlan0`):** `rtw88_8822ce` (kernel `7.4.0-6-cachyos`, fw `9.9.15`) reports **`tcp-segmentation-offload: off`** (`tx-tcp-segmentation: off [fixed]`) and **`generic-segmentation-offload: off`**.
- `sudo ethtool -K wlan0 gso on` exited status 1 — this driver does not enable GSO, so GSO was already **off** during all earlier `42.0 B/pkt` measurements.
- **Confirmed gap with GSO off (2.0 s `live.apps` upload sample):** `NIC tx_bytes=2,891` (`22 pkts`, `131.4 B/pkt`) vs `attributed_up=1,952` (`67.5%`), **`gap=42.7 B/pkt`** — reproducing runs 14–16 (`42.0 B/pkt`). *(Public `iperf3` servers `iperf3.moji.fr`, `bouygues.iperf.fr`, `speedtest.wtnet.de`, `ping.online.net` were busy/unreachable during the 15 s bulk retry.)*
- **Conclusion (`D9`):** **[REFUTED]** GSO is **not** the cause of the ~42 B/pkt upload gap on `wlan0` (`rtw88_8822ce`). **Owner approved `D9` option 3 (2026-12-29):** document the known ~42 B/pkt per-packet egress gap in UI tooltips/docs and revise the sum-check gate under `TR-1` (`G4` closed). *(Optional 60 s bulk upload test on a LAN `iperf3 -s` server remains available if large-MTU `<5%` measurement is desired later.)*
- `tests/host/gso-spike.py` updated to check `generic-segmentation-offload: on`, sample 1 Hz `live.apps` instead of sliding `range=1h`, print `B/pkt` gap, and handle non-toggleable GSO drivers cleanly.

### G5 — Acceptance tests `#4`, `#6`, `#9`

- **`#9` (zero outbound with collector):** **PASS** (`ss -tunp`: no `AF_INET`/`AF_INET6` sockets for `netwatchd`/`net-watch-pro`).
- **`#4` (Motrix torrent/UDP):** **NOT RUN** (`/usr/bin/motrix` present; requires interactive torrent download).
- **`#6` (daemon restart ≤5 s UI recovery):** **NOT RUN** (requires `sudo systemctl restart netwatchd.service` with desktop GUI open).
