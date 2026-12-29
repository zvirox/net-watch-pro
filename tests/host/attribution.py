#!/usr/bin/env python3
"""Stage 0 G3 — host attribution harness (real live eBPF on physical hardware).

Measures a running `netwatchd` with the eBPF collector attached by sampling
1 Hz `live.apps` frames (which carry per-app bytes/s plus the exact same-tick
`unattributed` remainder to the PC total) over the same window as NIC sysfs
counters, avoiding the sliding-window / 60 s checkpoint skew of polling
`/usage/summary?range=1h`.

Also prints daemon CPU %, RSS (KiB), and collector health stats.

Run (with traffic flowing during the sample):
    python3 tests/host/attribution.py
    NETWATCH_IFACE=wlan0 NETWATCH_SAMPLE_SECONDS=60 python3 tests/host/attribution.py
"""

from __future__ import annotations

import base64
import json
import os
import socket
import struct
import sys
import time
from pathlib import Path

SOCKET = os.environ.get("NETWATCH_API_SOCKET", "/run/netwatch-pro/api.sock")
IFACE = os.environ.get("NETWATCH_IFACE", "")
SECONDS = int(os.environ.get("NETWATCH_SAMPLE_SECONDS", "60"))


def fail(message: str) -> None:
    print(f"FAIL: {message}", file=sys.stderr)
    sys.exit(1)


def http_get(path: str) -> dict:
    with socket.socket(socket.AF_UNIX, socket.SOCK_STREAM) as client:
        client.settimeout(5)
        client.connect(SOCKET)
        request = f"GET {path} HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n"
        client.sendall(request.encode())
        chunks = bytearray()
        while True:
            chunk = client.recv(65536)
            if not chunk:
                break
            chunks.extend(chunk)
    body = bytes(chunks).split(b"\r\n\r\n", 1)[1]
    return json.loads(body)


def default_interface() -> str:
    """Pick the interface used for the default route from /proc/net/route."""
    with open("/proc/net/route", encoding="ascii") as routes:
        for line in routes.readlines()[1:]:
            fields = line.split()
            if len(fields) >= 2 and fields[1] == "00000000":
                return fields[0]
    fail("no default route in /proc/net/route; set NETWATCH_IFACE")


def nic_bytes(iface: str) -> tuple[int, int]:
    base = Path("/sys/class/net") / iface / "statistics"
    if not base.is_dir():
        fail(f"interface {iface} not found; set NETWATCH_IFACE")
    return (
        int((base / "rx_bytes").read_text().strip()),
        int((base / "tx_bytes").read_text().strip()),
    )


def daemon_pid() -> int:
    for proc in Path("/proc").glob("[0-9]*/comm"):
        try:
            if proc.read_text().strip() == "netwatchd":
                return int(proc.parent.name)
        except OSError:
            continue
    fail("netwatchd process not found")


def cpu_and_rss(pid: int) -> tuple[float, int]:
    fields = Path(f"/proc/{pid}/stat").read_text().split()
    ticks = int(fields[13]) + int(fields[14])
    rss_kib = 0
    for line in Path(f"/proc/{pid}/status").read_text().splitlines():
        if line.startswith("VmRSS:"):
            rss_kib = int(line.split()[1])
            break
    return ticks / os.sysconf("SC_CLK_TCK"), rss_kib


def percent(part: int, whole: int) -> float:
    return 100.0 * part / whole if whole else 0.0


def ws_connect(path: str) -> tuple[socket.socket, bytes]:
    sock = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
    sock.settimeout(5.0)
    sock.connect(SOCKET)
    key = base64.b64encode(os.urandom(16)).decode()
    req = (
        f"GET {path} HTTP/1.1\r\n"
        "Host: localhost\r\n"
        "Upgrade: websocket\r\n"
        "Connection: Upgrade\r\n"
        f"Sec-WebSocket-Key: {key}\r\n"
        "Sec-WebSocket-Version: 13\r\n\r\n"
    )
    sock.sendall(req.encode())
    buf = b""
    while b"\r\n\r\n" not in buf:
        chunk = sock.recv(4096)
        if not chunk:
            fail("websocket handshake closed early")
        buf += chunk
    head, rest = buf.split(b"\r\n\r\n", 1)
    if b"101 " not in head.split(b"\r\n", 1)[0]:
        fail(f"websocket upgrade rejected: {head.splitlines()[0]!r}")
    return sock, rest


def ws_send(sock: socket.socket, obj: dict) -> None:
    data = json.dumps(obj).encode()
    mask = os.urandom(4)
    n = len(data)
    hdr = bytearray([0x81])
    if n < 126:
        hdr.append(0x80 | n)
    elif n < 65536:
        hdr.append(0x80 | 126)
        hdr += struct.pack("!H", n)
    else:
        hdr.append(0x80 | 127)
        hdr += struct.pack("!Q", n)
    masked = bytes(b ^ mask[i % 4] for i, b in enumerate(data))
    sock.sendall(bytes(hdr) + mask + masked)


def main() -> int:
    iface = IFACE or default_interface()
    status = http_get("/api/v1/status")
    if status.get("ebpf") != "attached" or not status.get("recording"):
        fail(f"collector not attached/recording: {status.get('ebpf')}/{status.get('recording')}")
    seen = status.get("drops", {}).get("bpf_packets_seen", 0)
    if not seen:
        fail("bpf_packets_seen is 0; no packets reached the collector")

    pid = daemon_pid()
    sock, buf = ws_connect("/api/v1/stream")
    ws_send(sock, {"op": "subscribe", "channel": "live.apps"})

    def recv_exact(n: int) -> bytes:
        nonlocal buf
        while len(buf) < n:
            chunk = sock.recv(65536)
            if not chunk:
                raise EOFError("stream closed")
            buf += chunk
        out, buf = buf[:n], buf[n:]
        return out

    nic_before: tuple[int, int] | None = None
    cpu_before = 0.0
    rss_start = 0
    wall_before = 0.0
    prev_ts = 0.0
    last_ts = 0.0
    nic_after: tuple[int, int] | None = None
    cpu_after = 0.0
    rss_kib = 0
    attributed_bytes = 0.0
    unattributed_bytes = 0.0
    frames = 0

    print(f"Sampling {iface} via live.apps for {SECONDS}s — generate traffic now", flush=True)
    deadline = time.monotonic() + SECONDS + 5.0
    try:
        while time.monotonic() < deadline:
            try:
                b0, b1 = recv_exact(2)
            except (socket.timeout, EOFError):
                continue
            op = b0 & 0x0F
            n = b1 & 0x7F
            if n == 126:
                n = struct.unpack("!H", recv_exact(2))[0]
            elif n == 127:
                n = struct.unpack("!Q", recv_exact(8))[0]
            payload = recv_exact(n)
            if op != 1:
                continue
            msg = json.loads(payload.decode())
            if msg.get("channel") != "live.apps":
                continue
            now = time.monotonic()
            # First frame is the subscribe snapshot covering an earlier tick;
            # anchor the NIC/CPU/wall window here and integrate subsequent ticks.
            if nic_before is None:
                nic_before = nic_bytes(iface)
                cpu_before, rss_start = cpu_and_rss(pid)
                wall_before = now
                prev_ts = now
                deadline = wall_before + SECONDS
                continue
            dt = now - prev_ts
            prev_ts = now
            last_ts = now
            nic_after = nic_bytes(iface)
            cpu_after, rss_kib = cpu_and_rss(pid)
            data = msg.get("data", {})
            app_bps = sum(
                int(a.get("down_bps", 0)) + int(a.get("up_bps", 0))
                for a in data.get("apps", [])
            )
            unattr = data.get("unattributed", {})
            unattr_bps = int(unattr.get("down_bps", 0)) + int(unattr.get("up_bps", 0))
            attributed_bytes += (app_bps / 8.0) * dt
            unattributed_bytes += (unattr_bps / 8.0) * dt
            frames += 1
    finally:
        sock.close()

    if nic_before is None or nic_after is None or frames == 0:
        fail(f"live.apps did not advance (frames={frames})")

    wall = last_ts - wall_before
    status_after = http_get("/api/v1/status")

    attributed_int = round(attributed_bytes)
    unattributed_int = round(unattributed_bytes)
    nic_delta = (nic_after[0] - nic_before[0]) + (nic_after[1] - nic_before[1])
    if nic_delta <= 0:
        fail("interface counters did not advance; no traffic was captured")
    stream_total = attributed_int + unattributed_int
    if stream_total <= 0:
        fail(f"live.apps did not advance (frames={frames}, bytes={stream_total})")

    cpu_pct = 100.0 * (cpu_after - cpu_before) / wall if wall else 0.0
    print(f"Interface:        {iface}")
    print(f"Frames sampled:   {frames} over {wall:.1f}s")
    print(f"Kernel bytes:     {nic_delta:,}")
    print(
        f"Attributed bytes: {attributed_int:,}  "
        f"({percent(attributed_int, stream_total):.1f}% of stream, "
        f"{percent(attributed_int, nic_delta):.1f}% of NIC)"
    )
    print(
        f"Unattributed:     {unattributed_int:,}  "
        f"({percent(unattributed_int, stream_total):.1f}% of stream)"
    )
    print(f"Daemon CPU:       {cpu_pct:.2f}% over {wall:.1f}s")
    print(f"Daemon RSS:       {rss_start:,} -> {rss_kib:,} KiB")
    print(
        f"Collector:        ebpf={status_after.get('ebpf')}, "
        f"packets_seen={status_after.get('drops', {}).get('bpf_packets_seen', 0):,}, "
        f"map_full={status_after.get('drops', {}).get('bpf_map_full', 0):,}"
    )
    return 0


if __name__ == "__main__":
    sys.exit(main())
