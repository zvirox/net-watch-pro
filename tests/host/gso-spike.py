#!/usr/bin/env python3
"""Stage 0 G4 / decision D9 — GSO upload-accounting spike (owner-run, root).

The spike report measured NIC tx_bytes roughly 42 B/packet above cgroup_skb
egress (57–66% attributed). D9 hypothesis: GSO makes the collector count one
large skb where the NIC counts several wire packets.

This script tests the hypothesis without changing collector code: it runs the
same sustained iperf3 upload twice, once with GSO enabled and once disabled,
and compares per-app attributed upload bytes from the daemon with NIC tx_bytes.
If disabling GSO closes the gap, the hypothesis is supported and the daemon
correction (skb->gso_segs) is justified. Otherwise D9 option 3 applies: document
the gap in the UI and rewrite the sum-check gate.

Run (root, on the CachyOS host, with an iperf3 server reachable):
    NETWATCH_IPERF_PEER=192.168.1.5 python3 tests/host/gso-spike.py
    NETWATCH_IPERF_PEER=... NETWATCH_SECONDS=60 NETWATCH_IFACE=wlan0 python3 tests/host/gso-spike.py

Requires: root, iperf3, ethtool, a live daemon with the collector attached.
"""

from __future__ import annotations

import base64
import json
import os
import shutil
import socket
import struct
import subprocess
import sys
import time
from pathlib import Path

SOCKET = os.environ.get("NETWATCH_API_SOCKET", "/run/netwatch-pro/api.sock")
IFACE = os.environ.get("NETWATCH_IFACE", "")
PEER = os.environ.get("NETWATCH_IPERF_PEER", "")
SECONDS = int(os.environ.get("NETWATCH_SECONDS", "60"))


def fail(message: str) -> None:
    print(f"FAIL: {message}", file=sys.stderr)
    sys.exit(1)


def http_get(path: str):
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
    return json.loads(bytes(chunks).split(b"\r\n\r\n", 1)[1])


def default_interface() -> str:
    with open("/proc/net/route", encoding="ascii") as routes:
        for line in routes.readlines()[1:]:
            fields = line.split()
            if len(fields) >= 2 and fields[1] == "00000000":
                return fields[0]
    fail("no default route; set NETWATCH_IFACE")


def tx_stats(iface: str) -> tuple[int, int]:
    base = Path("/sys/class/net") / iface / "statistics"
    if not (base / "tx_bytes").is_file():
        fail(f"no tx_bytes for {iface}; set NETWATCH_IFACE")
    return (
        int((base / "tx_bytes").read_text().strip()),
        int((base / "tx_packets").read_text().strip()),
    )


def ws_connect(path: str) -> tuple[socket.socket, bytes]:
    sock = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
    sock.settimeout(3.0)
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
    else:
        hdr.append(0x80 | 126)
        hdr += struct.pack("!H", n)
    sock.sendall(bytes(hdr) + mask + bytes(b ^ mask[i % 4] for i, b in enumerate(data)))


def set_gso(iface: str, enabled: bool) -> tuple[bool, str]:
    state = "on" if enabled else "off"
    proc = subprocess.run(
        ["ethtool", "-K", iface, "gso", state], capture_output=True, text=True
    )
    if proc.returncode != 0:
        detail = (proc.stderr or proc.stdout).strip()
        return False, detail or f"exit {proc.returncode}"
    return True, ""


def gso_is_on(iface: str) -> bool:
    output = subprocess.run(
        ["ethtool", "-k", iface], capture_output=True, text=True, check=True
    ).stdout
    return "generic-segmentation-offload: on" in output


def trial(iface: str, label: str) -> dict:
    time.sleep(2)  # let in-flight skbs drain before sampling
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

    tx0 = pkt0 = 0
    started = False
    prev_ts = 0.0
    up_bytes = 0.0
    proc: subprocess.Popen[str] | None = None
    try:
        deadline = time.monotonic() + SECONDS + 10.0
        while time.monotonic() < deadline:
            try:
                b0, b1 = recv_exact(2)
            except (socket.timeout, EOFError):
                if proc and proc.poll() is not None:
                    break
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
            if not started:
                tx0, pkt0 = tx_stats(iface)
                prev_ts = now
                started = True
                proc = subprocess.Popen(
                    ["iperf3", "-c", PEER, "-t", str(SECONDS)],
                    stdout=subprocess.PIPE,
                    stderr=subprocess.PIPE,
                    text=True,
                )
                deadline = now + SECONDS + 4.0
                continue
            dt = now - prev_ts
            prev_ts = now
            apps = msg.get("data", {}).get("apps", [])
            up_bytes += (sum(int(a.get("up_bps", 0)) for a in apps) / 8.0) * dt
            if proc and proc.poll() is not None:
                break
        tx1, pkt1 = tx_stats(iface)
    finally:
        sock.close()
        out = err = ""
        rc = -1
        if proc is not None:
            out, err = proc.communicate(timeout=5)
            rc = proc.returncode

    if rc != 0:
        fail(f"iperf3 failed: {(err or out).strip()}")
    nic_delta = tx1 - tx0
    pkt_delta = pkt1 - pkt0
    up_delta = round(up_bytes)
    if nic_delta <= 0 or up_delta <= 0:
        fail(f"no upload recorded (nic={nic_delta}, attributed={up_delta})")
    return {
        "label": label,
        "nic_bytes": nic_delta,
        "nic_packets": pkt_delta,
        "attributed_bytes": up_delta,
        "ratio_pct": 100.0 * up_delta / nic_delta,
        "gap_per_pkt": (nic_delta - up_delta) / pkt_delta if pkt_delta else 0.0,
    }


def main() -> int:
    if not PEER:
        fail("set NETWATCH_IPERF_PEER to a reachable iperf3 server")
    for tool in ("iperf3", "ethtool"):
        if shutil.which(tool) is None:
            fail(f"{tool} is not installed")
    if os.geteuid() != 0:
        fail("run as root: ethtool needs CAP_NET_ADMIN")

    iface = IFACE or default_interface()
    status = http_get("/api/v1/status")
    if status.get("ebpf") != "attached":
        fail("collector is not attached")

    gso_was_on = gso_is_on(iface)
    results: list[dict] = []
    can_toggle = True
    try:
        ok, err = set_gso(iface, True)
        if not ok:
            print(f"Note: cannot toggle GSO on {iface} (currently {'on' if gso_was_on else 'off'}): {err}")
            can_toggle = False
            results.append(trial(iface, f"GSO {'on' if gso_was_on else 'off'} (fixed)"))
        else:
            results.append(trial(iface, "GSO on "))
            ok_off, err_off = set_gso(iface, False)
            if not ok_off:
                print(f"Note: cannot disable GSO on {iface}: {err_off}")
                can_toggle = False
            else:
                results.append(trial(iface, "GSO off"))
    finally:
        if can_toggle:
            set_gso(iface, gso_was_on)

    for row in results:
        print(
            f"{row['label']}: attributed {row['attributed_bytes']:,} / "
            f"NIC {row['nic_bytes']:,} ({row['nic_packets']:,} pkts) = "
            f"{row['ratio_pct']:.1f}%  (gap {row['gap_per_pkt']:.1f} B/pkt)"
        )
    if len(results) == 2:
        on, off = results
        if off["ratio_pct"] - on["ratio_pct"] >= 5:
            print("Result: disabling GSO closes most of the gap — D9 option 2 (apply gso_segs correction).")
        else:
            print("Result: GSO is not the main cause — D9 option 3 (document the gap, rewrite the gate).")
    elif not gso_was_on:
        print("Result: GSO is already off on this driver — if the gap persists, D9 option 3 applies.")
    return 0


if __name__ == "__main__":
    sys.exit(main())
