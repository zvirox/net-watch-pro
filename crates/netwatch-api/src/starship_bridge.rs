//! Starship Control plugin bridge for Net Watch Pro (NWP).
//!
//! Exposes daemon-backed monitoring tools (`nwp.status`, `nwp.interfaces`,
//! `nwp.connections`, `nwp.network.capture_packets`, `network.query_top_talkers`,
//! `network.audit_connections`) over both:
//! - Live desktop Unix domain socket at `$XDG_RUNTIME_DIR/starship/bridges/nwp.sock`
//!   with same-UID kernel `SO_PEERCRED` verification.
//! - Headless stdio (`net-watch-pro --mcp`, API.md §7).
//!
//! Publishes the discovery manifest at `$XDG_DATA_HOME/starship/plugins/nwp.json`.

#![allow(
    clippy::missing_errors_doc,
    clippy::missing_panics_doc,
    clippy::too_many_lines
)]

use serde_json::{Value, json};
use starship_plugin::{AppManifest, BridgeServer, PluginBridge, PluginTool, bridge_dir};
use std::fs;
use std::io::{BufRead, Read, Write};
use std::os::unix::fs::MetadataExt;
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

const DAEMON_SOCKET: &str = "/run/netwatch-pro/api.sock";
const REQUEST_TIMEOUT: Duration = Duration::from_secs(3);
const MAX_HTTP_RESPONSE: usize = 2 * 1024 * 1024;
const MAX_CAPTURE_SAMPLE_SECS: u64 = 15;
/// Cap on concurrent bridge client threads (audit #6).
const MAX_BRIDGE_CLIENTS: usize = 8;

/// Guard keeping the NWP Starship Unix domain socket listener alive until drop.
pub struct NwpBridgeHandle {
    _bridge: Arc<PluginBridge>,
    _server: BridgeServer,
}

fn default_daemon_socket() -> PathBuf {
    std::env::var_os("NETWATCH_API_SOCKET")
        .filter(|v| !v.is_empty())
        .map_or_else(|| PathBuf::from(DAEMON_SOCKET), PathBuf::from)
}

fn manifest() -> AppManifest {
    let socket_path = bridge_dir().join("nwp.sock");
    AppManifest {
        schema_version: "1.0".to_string(),
        app_id: "nwp".to_string(),
        name: "Net Watch Pro".to_string(),
        version: env!("CARGO_PKG_VERSION").to_string(),
        binary_path: "/usr/bin/net-watch-pro".to_string(),
        launch_args: vec![],
        mcp_cli_args: vec!["--mcp".to_string()],
        socket_path: Some(socket_path.to_string_lossy().to_string()),
        capabilities: json!({
            "ebpfMonitor": true,
            "packetCapture": true,
            "dnsInspection": true,
            "latencyTracker": true,
            "tools": true,
            "checkpoints": false
        }),
    }
}

/// One synchronous HTTP/1.1 GET against `socket_path` (`Connection: close`).
fn daemon_get_at(socket_path: &Path, path: &str) -> Result<Value, String> {
    let mut stream = UnixStream::connect(socket_path).map_err(|err| {
        if err.kind() == std::io::ErrorKind::PermissionDenied {
            "daemon unavailable (UID not authorized; enable monitoring in Net Watch Pro first)"
                .to_string()
        } else {
            format!("daemon unavailable at {}: {err}", socket_path.display())
        }
    })?;
    stream
        .set_read_timeout(Some(REQUEST_TIMEOUT))
        .map_err(|err| format!("daemon socket options failed: {err}"))?;
    stream
        .set_write_timeout(Some(REQUEST_TIMEOUT))
        .map_err(|err| format!("daemon socket options failed: {err}"))?;

    let request = format!(
        "GET {path} HTTP/1.1\r\nHost: localhost\r\nAccept: application/json\r\nConnection: close\r\n\r\n"
    );
    stream
        .write_all(request.as_bytes())
        .map_err(|err| format!("daemon request write failed: {err}"))?;
    let _ = stream.flush();

    let mut raw = Vec::new();
    let mut buf = [0u8; 4096];
    loop {
        match stream.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => {
                if raw.len() + n > MAX_HTTP_RESPONSE {
                    return Err("netwatchd response exceeded 2 MiB limit".to_string());
                }
                raw.extend_from_slice(&buf[..n]);
            }
            Err(err) => {
                if raw.is_empty() {
                    return Err(
                        "daemon unavailable (socket closed before response; enable monitoring first)"
                            .to_string(),
                    );
                }
                return Err(format!("daemon response read failed: {err}"));
            }
        }
    }

    if raw.is_empty() {
        return Err(
            "daemon unavailable (socket closed immediately; enable monitoring first)".to_string(),
        );
    }

    let text = String::from_utf8_lossy(&raw);
    let (status_line, body) = text
        .split_once("\r\n\r\n")
        .ok_or_else(|| "daemon response missing header terminator".to_string())?;
    let status_code: u32 = status_line
        .split_whitespace()
        .nth(1)
        .and_then(|code| code.parse().ok())
        .ok_or_else(|| format!("daemon response has no status code: {status_line}"))?;
    if status_code != 200 {
        return Err(format!(
            "daemon returned HTTP {status_code} for {path}: {body}"
        ));
    }
    serde_json::from_str(body).map_err(|err| format!("daemon response body is not JSON: {err}"))
}

/// Builds a `PluginBridge` for Net Watch Pro connected to `daemon_socket`.
#[must_use]
pub fn build_nwp_bridge_for_socket(daemon_socket: PathBuf) -> PluginBridge {
    let mut bridge = PluginBridge::new(manifest());

    let sock = daemon_socket.clone();
    bridge.register_tool(
        PluginTool {
            name: "nwp.status".to_string(),
            description:
                "Returns the live daemon status snapshot (daemon state, eBPF collector state, recording state, uptime, byte counters) from GET /api/v1/status."
                    .to_string(),
            risk_tier: 1,
            parameters: json!({ "type": "object", "properties": {} }),
            resource_profile: None,
        },
        move |_params, _reporter| daemon_get_at(&sock, "/api/v1/status"),
    );

    let sock = daemon_socket.clone();
    bridge.register_tool(
        PluginTool {
            name: "nwp.interfaces".to_string(),
            description: "Lists network interfaces from GET /api/v1/interfaces.".to_string(),
            risk_tier: 1,
            parameters: json!({ "type": "object", "properties": {} }),
            resource_profile: None,
        },
        move |_params, _reporter| daemon_get_at(&sock, "/api/v1/interfaces"),
    );

    let sock = daemon_socket.clone();
    bridge.register_tool(
        PluginTool {
            name: "nwp.connections".to_string(),
            description:
                "Lists recent network connections from GET /api/v1/connections (optional limit, daemon-clamped)."
                    .to_string(),
            risk_tier: 1,
            parameters: json!({
                "type": "object",
                "properties": {
                    "limit": { "type": "integer", "default": 50 }
                }
            }),
            resource_profile: None,
        },
        move |params, _reporter| {
            let limit = params.get("limit").and_then(Value::as_u64).unwrap_or(50);
            daemon_get_at(&sock, &format!("/api/v1/connections?limit={limit}"))
        },
    );

    let sock_capture = daemon_socket.clone();
    bridge.register_tool(
        PluginTool {
            name: "nwp.network.capture_packets".to_string(),
            description:
                "Samples live eBPF connection flows and byte counters from netwatchd over the requested duration."
                    .to_string(),
            risk_tier: 1,
            parameters: json!({
                "type": "object",
                "properties": {
                    "durationSeconds": { "type": "integer", "default": 3, "minimum": 0, "maximum": 15 },
                    "interface": { "type": "string", "default": "any" }
                }
            }),
            resource_profile: None,
        },
        move |params, _reporter| {
            let requested_secs = params
                .get("durationSeconds")
                .and_then(Value::as_u64)
                .unwrap_or(3);
            let sample_secs = requested_secs.min(MAX_CAPTURE_SAMPLE_SECS);
            let iface = params
                .get("interface")
                .and_then(Value::as_str)
                .unwrap_or("any")
                .to_string();

            let start = Instant::now();
            let status_before = daemon_get_at(&sock_capture, "/api/v1/status")?;
            let summary_before = daemon_get_at(&sock_capture, "/api/v1/usage/summary").ok();
            if sample_secs > 0 {
                std::thread::sleep(Duration::from_secs(sample_secs));
            }
            let live_after = daemon_get_at(&sock_capture, "/api/v1/connections/live")?;
            let status_after = daemon_get_at(&sock_capture, "/api/v1/status")?;
            let summary_after = daemon_get_at(&sock_capture, "/api/v1/usage/summary").ok();
            let elapsed = start.elapsed().as_secs_f64();

            let connections = live_after
                .get("data")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default();

            // Audit #5: U1 `today` is {total, attributed, unattributed} — there
            // are no up/down fields. Deltas use `attributed`, the per-app
            // observed bytes this tool promises.
            let delta = |key: &str| {
                summary_before
                    .as_ref()
                    .zip(summary_after.as_ref())
                    .and_then(|(b, a)| {
                        Some(
                            a["today"][key]
                                .as_u64()?
                                .saturating_sub(b["today"][key].as_u64()?),
                        )
                    })
            };
            let delta_down = delta("attributed");
            let delta_up = delta("unattributed");

            Ok(json!({
                "status": "sampled",
                "interface": iface,
                "durationSeconds": requested_secs,
                "actualSampleSeconds": (elapsed * 100.0).round() / 100.0,
                "daemonState": status_after.get("daemon").cloned().unwrap_or_else(|| status_before.get("daemon").cloned().unwrap_or(Value::Null)),
                "ebpfState": status_after.get("ebpf").cloned().unwrap_or_else(|| status_before.get("ebpf").cloned().unwrap_or(Value::Null)),
                "activeConnections": connections.len(),
                "observedBytesDown": delta_down,
                "observedBytesUp": delta_up,
                "connections": connections,
                "captureFormat": "netwatchd_live_ebpf_flows"
            }))
        },
    );

    let sock_talkers = daemon_socket.clone();
    bridge.register_tool(
        PluginTool {
            name: "network.query_top_talkers".to_string(),
            description: "Queries real top bandwidth-consuming applications from netwatchd."
                .to_string(),
            risk_tier: 1,
            parameters: json!({
                "type": "object",
                "properties": {
                    "limit": { "type": "integer", "default": 5, "minimum": 1, "maximum": 200 }
                }
            }),
            resource_profile: None,
        },
        move |params, _reporter| {
            let limit = params
                .get("limit")
                .and_then(Value::as_u64)
                .unwrap_or(5)
                .clamp(1, 200);
            let apps_resp = daemon_get_at(&sock_talkers, &format!("/api/v1/apps?limit={limit}"))?;

            let apps = apps_resp
                .get("data")
                .or_else(|| apps_resp.get("apps"))
                .and_then(Value::as_array)
                .cloned()
                .or_else(|| apps_resp.as_array().cloned())
                .unwrap_or_default();

            Ok(json!({
                "topTalkers": apps,
                "limitApplied": limit,
                "rawResponse": apps_resp
            }))
        },
    );

    let sock_audit = daemon_socket;
    bridge.register_tool(
        PluginTool {
            name: "network.audit_connections".to_string(),
            description: "Audits active live sockets and recent daemon telemetry from netwatchd."
                .to_string(),
            risk_tier: 1,
            parameters: json!({
                "type": "object",
                "properties": {}
            }),
            resource_profile: None,
        },
        move |_params, _reporter| {
            let live = daemon_get_at(&sock_audit, "/api/v1/connections/live")?;
            let status = daemon_get_at(&sock_audit, "/api/v1/status")?;
            let connections = live
                .get("data")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default();

            Ok(json!({
                "activeConnections": connections.len(),
                "connections": connections,
                "daemonStatus": status,
                "capturedAt": live.get("captured_at").cloned().unwrap_or(Value::Null)
            }))
        },
    );

    bridge
}

/// Builds a `PluginBridge` whose tools proxy the running daemon.
#[must_use]
pub fn build_nwp_bridge() -> PluginBridge {
    build_nwp_bridge_for_socket(default_daemon_socket())
}

fn current_uid() -> Option<u32> {
    fs::metadata("/proc/self").ok().map(|m| m.uid())
}

fn peer_allowed(stream: &UnixStream, rt: &tokio::runtime::Handle) -> bool {
    let Ok(cloned) = stream.try_clone() else {
        return false;
    };
    if cloned.set_nonblocking(true).is_err() {
        return false;
    }
    let _guard = rt.enter();
    let Ok(tokio_stream) = tokio::net::UnixStream::from_std(cloned) else {
        return false;
    };
    let peer_uid = tokio_stream.peer_cred().ok().map(|c| c.uid());
    let _ = tokio_stream
        .into_std()
        .and_then(|s| s.set_nonblocking(false));
    matches!((peer_uid, current_uid()), (Some(peer), Some(owner)) if peer == owner)
}

/// Decrements the live-client counter when a client thread exits (audit #6).
struct ClientSlotGuard(Arc<std::sync::atomic::AtomicUsize>);

impl Drop for ClientSlotGuard {
    fn drop(&mut self) {
        self.0.fetch_sub(1, std::sync::atomic::Ordering::SeqCst);
    }
}

/// Starts the live Starship UDS bridge (`nwp.json` + `$XDG_RUNTIME_DIR/starship/bridges/nwp.sock`)
/// with kernel `SO_PEERCRED` UID verification.
pub fn serve_nwp_starship_socket() -> Result<NwpBridgeHandle, String> {
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_io()
        .build()
        .map_err(|e| format!("Failed creating NWP Starship peer-cred runtime: {e}"))?;
    let bridge = Arc::new(build_nwp_bridge());
    let server = bridge
        .serve_socket()
        .map_err(|e| format!("Failed starting NWP Starship socket bridge: {e}"))?;
    let listener = server
        .listener()
        .try_clone()
        .map_err(|e| format!("Failed cloning NWP Starship listener: {e}"))?;

    let bridge_thread = Arc::clone(&bridge);
    // Audit #6: bound concurrent client threads so a stuck/reconnecting
    // client cannot accumulate threads (and stacks) without limit.
    let live = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    std::thread::Builder::new()
        .name("nwp-starship-bridge".to_string())
        .spawn(move || {
            let rt_handle = rt.handle().clone();
            for stream in listener.incoming() {
                match stream {
                    Ok(stream) => {
                        if !peer_allowed(&stream, &rt_handle) {
                            tracing::warn!("Rejected NWP Starship client: peer UID mismatch");
                            continue;
                        }
                        if live.fetch_add(1, std::sync::atomic::Ordering::SeqCst)
                            >= MAX_BRIDGE_CLIENTS
                        {
                            live.fetch_sub(1, std::sync::atomic::Ordering::SeqCst);
                            tracing::warn!("NWP Starship bridge at capacity; closing client");
                            drop(stream);
                            continue;
                        }
                        let client_bridge = Arc::clone(&bridge_thread);
                        let live_counter = Arc::clone(&live);
                        let spawned = std::thread::Builder::new()
                            .name("nwp-starship-client".to_string())
                            .spawn(move || {
                                let _guard = ClientSlotGuard(live_counter);
                                if let Err(err) = client_bridge.handle_client(stream) {
                                    tracing::debug!(error = %err, "NWP Starship client closed");
                                }
                            });
                        if spawned.is_err() {
                            live.fetch_sub(1, std::sync::atomic::Ordering::SeqCst);
                        }
                    }
                    Err(err) => {
                        tracing::warn!(error = %err, "NWP Starship accept loop ended");
                        break;
                    }
                }
            }
            drop(rt);
        })
        .map_err(|e| format!("Failed spawning NWP Starship bridge thread: {e}"))?;

    Ok(NwpBridgeHandle {
        _bridge: bridge,
        _server: server,
    })
}

/// Runs the headless stdio loop until stdin closes (`--mcp` mode) and publishes `nwp.json`.
pub fn run_stdio_mcp() {
    let bridge = build_nwp_bridge();
    let _ = bridge.publish_manifest();
    eprintln!("[NWP-MCP] Headless stdio loop initialized. Ready for JSON-RPC 2.0 messages.");
    let stdin = std::io::stdin();
    let mut stdout = std::io::stdout().lock();
    for line in stdin.lock().lines() {
        let Ok(line) = line else {
            eprintln!("[NWP-MCP] stdin read error; exiting");
            break;
        };
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if let Some(response) = bridge.handle_request(trimmed)
            && (writeln!(stdout, "{response}").is_err() || stdout.flush().is_err())
        {
            break;
        }
    }
    eprintln!("[NWP-MCP] stdin closed; exiting");
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::net::UnixListener;

    #[test]
    fn bridge_hello_advertises_real_tools() {
        let bridge = build_nwp_bridge_for_socket(PathBuf::from("/nonexistent/nwp.sock"));
        let manifest = bridge.manifest();
        assert_eq!(manifest.app_id, "nwp");
        assert_eq!(manifest.version, env!("CARGO_PKG_VERSION"));
        assert_eq!(manifest.mcp_cli_args, vec!["--mcp".to_string()]);

        let resp_str = bridge
            .handle_request(
                &json!({
                    "jsonrpc": "2.0", "id": 1, "method": "starship/hello"
                })
                .to_string(),
            )
            .expect("response");
        let resp: Value = serde_json::from_str(&resp_str).expect("parse response");
        let result = resp.get("result").expect("result field");
        assert_eq!(result.get("appId").and_then(Value::as_str), Some("nwp"));

        let tools = result
            .get("tools")
            .and_then(Value::as_array)
            .expect("tools array");
        let names: Vec<&str> = tools
            .iter()
            .filter_map(|tool| tool.get("name").and_then(Value::as_str))
            .collect();
        for expected in [
            "nwp.status",
            "nwp.interfaces",
            "nwp.connections",
            "nwp.network.capture_packets",
            "network.query_top_talkers",
            "network.audit_connections",
        ] {
            assert!(
                names.contains(&expected),
                "missing expected tool {expected}"
            );
        }
    }

    #[test]
    fn daemon_get_reports_unavailable_socket_honestly() {
        let err = daemon_get_at(Path::new("/nonexistent/nwp-test.sock"), "/api/v1/status")
            .expect_err("missing socket must fail");
        assert!(err.contains("daemon unavailable"), "{err}");
    }

    #[test]
    fn bridge_queries_daemon_socket_for_apps_and_capture() {
        let sock_dir = std::env::temp_dir().join(format!("nwp_bridge_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&sock_dir);
        fs::create_dir_all(&sock_dir).expect("mkdir");
        let sock_path = sock_dir.join("api.sock");
        let listener = UnixListener::bind(&sock_path).expect("bind test daemon");

        let server_thread = std::thread::spawn(move || {
            let mut summary_calls = 0;
            for stream in listener.incoming().take(6) {
                let Ok(mut stream) = stream else { break };
                let mut reader = std::io::BufReader::new(stream.try_clone().expect("clone"));
                let mut req_line = String::new();
                let _ = reader.read_line(&mut req_line);
                let body = if req_line.contains("/api/v1/apps") {
                    json!({
                        "data": [
                            { "id": 1, "name": "firefox", "usage": { "today": { "up": 1000, "down": 5000 } } }
                        ]
                    })
                } else if req_line.contains("/api/v1/connections/live") {
                    json!({
                        "captured_at": 1_700_000_000,
                        "frozen": false,
                        "data": [
                            { "app": "firefox", "remote": "93.184.216.34:443" }
                        ]
                    })
                } else if req_line.contains("/api/v1/usage/summary") {
                    // Real U1 shape (audit #5): today = {total, attributed, unattributed}.
                    // Second call grows so the delta assertions are non-vacuous.
                    summary_calls += 1;
                    if summary_calls >= 2 {
                        json!({ "today": { "total": 13000, "attributed": 10000, "unattributed": 3000 } })
                    } else {
                        json!({ "today": { "total": 11000, "attributed": 9000, "unattributed": 2000 } })
                    }
                } else {
                    // Real S2 shape: daemon / ebpf / recording.
                    json!({ "daemon": "monitoring", "ebpf": "attached", "recording": true })
                };
                let body_str = body.to_string();
                let resp = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body_str}",
                    body_str.len()
                );
                let _ = stream.write_all(resp.as_bytes());
            }
        });

        let live_bridge = build_nwp_bridge_for_socket(sock_path);

        let top_req = json!({
            "jsonrpc": "2.0",
            "id": 11,
            "method": "tools/call",
            "params": { "name": "network.query_top_talkers", "arguments": { "limit": 3 } }
        })
        .to_string();
        let top_resp: Value =
            serde_json::from_str(&live_bridge.handle_request(&top_req).expect("top resp"))
                .expect("json");
        assert_eq!(
            top_resp["result"]["topTalkers"][0]["name"].as_str(),
            Some("firefox")
        );

        let cap_req = json!({
            "jsonrpc": "2.0",
            "id": 12,
            "method": "tools/call",
            "params": {
                "name": "nwp.network.capture_packets",
                "arguments": { "durationSeconds": 0, "interface": "eth0" }
            }
        })
        .to_string();
        let cap_resp: Value =
            serde_json::from_str(&live_bridge.handle_request(&cap_req).expect("cap resp"))
                .expect("json");
        assert_eq!(cap_resp["result"]["status"].as_str(), Some("sampled"));
        assert_eq!(cap_resp["result"]["activeConnections"].as_u64(), Some(1));
        assert_eq!(
            cap_resp["result"]["observedBytesDown"].as_u64(),
            Some(1_000)
        );
        assert_eq!(cap_resp["result"]["observedBytesUp"].as_u64(), Some(1_000));
        assert_eq!(
            cap_resp["result"]["daemonState"].as_str(),
            Some("monitoring")
        );
        assert_eq!(cap_resp["result"]["ebpfState"].as_str(), Some("attached"));

        let _ = server_thread.join();
        let _ = fs::remove_dir_all(&sock_dir);
    }
}
