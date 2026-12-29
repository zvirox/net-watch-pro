//! Net Watch Pro eBPF collector programs (Phase C, C1–C3).
//!
//! Design validated by `spikes/ebpf-aya/` and `docs/spike-ebpf-report.md`:
//! cgroup_skb ingress/egress count L3 bytes into a per-cgroup map. The
//! aggregation key is the SOCKET's cgroup id (`bpf_skb_cgroup_id`) — never
//! `current`, which is softirq/IRQ context and names the wrong task.
//!
//! Observe-only: cgroup_skb returns CGROUP_SKB_ACCEPT (1); returning 0 drops
//! every packet (learned in the spike). No sock_ops program: identity comes
//! from the socket cgroup, which avoids the bpftune conflict at the root.

#![no_std]
#![no_main]

use core::ffi::c_void;

use aya_ebpf::{
    bindings::__sk_buff,
    helpers::generated::{bpf_get_socket_cookie, bpf_skb_cgroup_id, bpf_skb_load_bytes},
    macros::{cgroup_skb, map},
    maps::{Array, HashMap},
    programs::SkBuffContext,
    EbpfContext as _,
};

/// Must be nonzero: the kernel drops the packet when cgroup_skb returns 0.
const CGROUP_SKB_ACCEPT: i32 = 1;
const MAX_CGROUPS: u32 = 4096;

/// CONFIG[0] = ifindex of `lo`, written by the daemon before attach.
#[map]
static CONFIG: Array<u32> = Array::with_max_entries(1, 0);

/// Cumulative byte counters per socket cgroup id.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Counts {
    pub rx_bytes: u64,
    pub tx_bytes: u64,
    pub packets: u32,
}

#[map]
static BYTES: HashMap<u64, Counts> = HashMap::with_max_entries(MAX_CGROUPS, 0);

/// Per-socket flow identity and absolute counters, keyed by socket cookie.
/// `bpf_get_socket_cookie` is measured-legal in cgroup_skb (spike report §Sixth);
/// tuple fields come straight from `__sk_buff`. Tracks IPv4 (`family == 2`)
/// flows only; IPv6 bytes remain in `BYTES` per app (D8 reverted in 2249397).
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Flow {
    pub cgroup_id: u64,
    pub local_ip: [u32; 4],
    pub remote_ip: [u32; 4],
    pub local_port: u32,
    pub remote_port: u32,
    pub protocol: u32,
    pub _pad: u32,
    pub bytes_up: u64,
    pub bytes_down: u64,
    pub packets_up: u32,
    pub packets_down: u32,
    pub family: u32,
    pub _pad2: u32,
}

#[map]
static FLOWS: HashMap<u64, Flow> = HashMap::with_max_entries(MAX_CGROUPS, 0);

/// STATS counters (indexes documented alongside the loader).
/// 0 = packets seen, 1 = loopback packets skipped, 2 = map insert failures.
#[map]
static STATS: Array<u64> = Array::with_max_entries(4, 0);

fn bump_stat(index: u32) {
    if let Some(ptr) = STATS.get_ptr_mut(index) {
        unsafe { *ptr += 1 };
    }
}

/// Parse the IPv4 + transport header at the network header (audit #8).
///
/// `skb.protocol` on `__sk_buff` is the L2 ethertype (0x0800), not the IP
/// protocol number — storing it made every flow read "other". The transport
/// protocol lives at IPv4 offset 9; ports follow a variable-length IP header
/// (IHL clamped to 20..=60). Offsets are fixed maximums, so the verifier
/// accepts the bounded reads; all loads are bounds-checked against
/// `data_end` by the helper. `skb.local_ip4`/`remote_ip4` are already
/// checksum-validated by the kernel and need no parsing.
///
/// Returns `(ip_protocol, remote_port, local_port)`; ports are 0 when the
/// header is truncated or the protocol carries no ports (e.g. ICMP).
fn parse_ipv4_headers(skb: &__sk_buff) -> (u32, u32, u32) {
    // aya-ebpf-bindings __sk_buff has no network_header field; in cgroup_skb
    // `data` points at the network header, and load offsets are relative to
    // it. The helper bounds-checks every load against data_end.
    let network_offset = 0u32;
    let ihl: u32;
    let mut first = [0u8; 1];
    let mut proto_byte = [0u8; 1];
    let header_ok = unsafe {
        bpf_skb_load_bytes(
            skb as *const __sk_buff as *mut c_void,
            network_offset,
            first.as_mut_ptr() as *mut c_void,
            1,
        ) == 0
            && bpf_skb_load_bytes(
                skb as *const __sk_buff as *mut c_void,
                network_offset + 9,
                proto_byte.as_mut_ptr() as *mut c_void,
                1,
            ) == 0
    };
    if !header_ok {
        return (0, 0, 0);
    }
    let version_ihl = u32::from(first[0]);
    if version_ihl >> 4 != 4 {
        return (0, 0, 0);
    }
    ihl = (version_ihl & 0x0f) * 4;
    if !(20..=60).contains(&ihl) {
        return (0, 0, 0);
    }
    let ip_proto = u32::from(proto_byte[0]);
    if ip_proto != 6 && ip_proto != 17 {
        // ICMP and others carry no port pair; protocol alone is the win.
        return (ip_proto, 0, 0);
    }
    let mut ports = [0u8; 4];
    if unsafe {
        bpf_skb_load_bytes(
            skb as *const __sk_buff as *mut c_void,
            network_offset + ihl,
            ports.as_mut_ptr() as *mut c_void,
            4,
        ) != 0
    } {
        return (ip_proto, 0, 0);
    }
    let remote_port = u32::from(u16::from_be_bytes([ports[2], ports[3]]));
    let local_port = u32::from(u16::from_be_bytes([ports[0], ports[1]]));
    (ip_proto, remote_port, local_port)
}

#[cgroup_skb(ingress)]
pub fn ingress(ctx: SkBuffContext) -> i32 {
    count_skb(&ctx, 0)
}

#[cgroup_skb(egress)]
pub fn egress(ctx: SkBuffContext) -> i32 {
    count_skb(&ctx, 1)
}

fn count_skb(ctx: &SkBuffContext, direction: u32) -> i32 {
    let skb_ptr = ctx.as_ptr();
    let skb = unsafe { &*(skb_ptr as *const __sk_buff) };
    let len = u64::from(ctx.len());

    // Loopback is filtered by ifindex, not by name or hardcoded value.
    let lo = CONFIG.get(0).copied().unwrap_or(0);
    if lo != 0 && (skb.ifindex == lo || skb.ingress_ifindex == lo) {
        bump_stat(1);
        return CGROUP_SKB_ACCEPT;
    }

    bump_stat(0);
    // The socket's cgroup — the app identity (Motrix + aria2c share one id).
    let cgroup_id = unsafe { bpf_skb_cgroup_id(skb_ptr as *mut __sk_buff) };
    if cgroup_id == 0 {
        // Not attributable to a cgroup; the daemon's Unattributed row covers it.
        return CGROUP_SKB_ACCEPT;
    }

    // Per-socket flow for Live/History. `family == 2` is AF_INET; IPv6 bytes
    // stay in BYTES for per-app rollups (cgroup_skb cannot read local_ip6/remote_ip6).
    let cookie = unsafe { bpf_get_socket_cookie(skb_ptr) };
    if cookie != 0 && skb.family == 2 {
        let mut flow = match FLOWS.get_ptr_mut(&cookie) {
            Some(ptr) => unsafe { *ptr },
            None => Flow {
                cgroup_id,
                local_ip: [0; 4],
                remote_ip: [0; 4],
                local_port: 0,
                remote_port: 0,
                protocol: 0,
                _pad: 0,
                bytes_up: 0,
                bytes_down: 0,
                packets_up: 0,
                packets_down: 0,
                family: 2,
                _pad2: 0,
            },
        };
        flow.cgroup_id = cgroup_id;
        flow.local_ip = [skb.local_ip4, 0, 0, 0];
        flow.remote_ip = [skb.remote_ip4, 0, 0, 0];
        // Audit #8: parse real IP-protocol/ports; skb.protocol is ethertype.
        let (ip_proto, parsed_remote, parsed_local) = parse_ipv4_headers(skb);
        if ip_proto != 0 {
            flow.protocol = ip_proto;
        }
        if parsed_remote != 0 {
            flow.remote_port = parsed_remote;
        }
        if parsed_local != 0 {
            flow.local_port = parsed_local;
        }
        flow.family = 2;
        if direction == 0 {
            flow.bytes_down = flow.bytes_down.saturating_add(len);
            flow.packets_down = flow.packets_down.saturating_add(1);
        } else {
            flow.bytes_up = flow.bytes_up.saturating_add(len);
            flow.packets_up = flow.packets_up.saturating_add(1);
        }
        if FLOWS.insert(&cookie, &flow, 0).is_err() {
            bump_stat(2);
        }
    }

    let mut counts = match BYTES.get_ptr_mut(&cgroup_id) {
        Some(ptr) => unsafe { *ptr },
        None => Counts {
            rx_bytes: 0,
            tx_bytes: 0,
            packets: 0,
        },
    };
    if direction == 0 {
        counts.rx_bytes = counts.rx_bytes.saturating_add(len);
    } else {
        counts.tx_bytes = counts.tx_bytes.saturating_add(len);
    }
    counts.packets = counts.packets.saturating_add(1);
    if BYTES.insert(&cgroup_id, &counts, 0).is_err() {
        bump_stat(2); // map pressure; surfaced in Diagnostics
    }
    CGROUP_SKB_ACCEPT
}

#[cfg(not(test))]
#[panic_handler]
fn panic(_info: &core::panic::PanicInfo) -> ! {
    loop {}
}
