//! Starship Control plugin bridge for Net Watch Pro (NWP).
//!
//! Headless stdio surface (`net-watch-pro --mcp`, API.md §7): newline-
//! delimited JSON-RPC 2.0 on stdout via the shared `starship-plugin`
//! `PluginBridge`, diagnostics on stderr only. Every tool is a thin,
//! honest proxy over the daemon's real Unix-socket HTTP API
//! (`/run/netwatch-pro/api.sock`, the same transport the desktop shell
//! uses): when the daemon is unreachable the tool call fails with that
//! fact instead of inventing telemetry. (The previous bridge returned
//! hard-coded sample data and was never instantiated; it has been
//! replaced by these daemon-backed tools.)

use serde_json::{Value, json};
use starship_plugin::{AppManifest, PluginBridge, PluginTool, bridge_dir};
use std::io::{BufRead, Read, Write};
use std::os::unix::net::UnixStream;
use std::time::Duration;

/// Daemon API socket (same path the desktop shell and daemon config use).
const DAEMON_SOCKET: &str = "/run/netwatch-pro/api.sock";
const REQUEST_TIMEOUT: Duration = Duration::from_secs(2);

/// Builds a fully configured `PluginBridge` whose tools proxy the daemon.
#[must_use]
pub fn build_nwp_bridge() -> PluginBridge {
    let socket_path = bridge_dir().join("nwp.sock");

    let manifest = AppManifest {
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
            "tools": true
        }),
    };

    let mut bridge = PluginBridge::new(manifest);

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
        |_params, _reporter| daemon_get("/api/v1/status"),
    );

    bridge.register_tool(
        PluginTool {
            name: "nwp.interfaces".to_string(),
            description: "Lists network interfaces from GET /api/v1/interfaces.".to_string(),
            risk_tier: 1,
            parameters: json!({ "type": "object", "properties": {} }),
            resource_profile: None,
        },
        |_params, _reporter| daemon_get("/api/v1/interfaces"),
    );

    bridge.register_tool(
        PluginTool {
            name: "nwp.connections".to_string(),
            description:
                "Lists recent network connections from GET /api/v1/connections (optional limit, daemon-clamped).".to_string(),
            risk_tier: 1,
            parameters: json!({
                "type": "object",
                "properties": {
                    "limit": { "type": "integer", "default": 50 }
                }
            }),
            resource_profile: None,
        },
        |params, _reporter| {
            let limit = params.get("limit").and_then(Value::as_u64).unwrap_or(50);
            daemon_get(&format!("/api/v1/connections?limit={limit}"))
        },
    );

    bridge
}

/// One synchronous HTTP/1.1 GET against the daemon API socket. Reads until
/// EOF (`Connection: close`), then parses status line + JSON body. Any
/// failure (connect refused, timeout, non-200, malformed body) is returned
/// as the error string — never a fabricated success.
fn daemon_get(path: &str) -> Result<Value, String> {
    daemon_get_at(DAEMON_SOCKET, path)
}

fn daemon_get_at(socket_path: &str, path: &str) -> Result<Value, String> {
    let mut stream = UnixStream::connect(socket_path)
        .map_err(|err| format!("daemon unavailable at {socket_path}: {err}"))?;
    stream
        .set_read_timeout(Some(REQUEST_TIMEOUT))
        .map_err(|err| format!("daemon socket options failed: {err}"))?;
    stream
        .set_write_timeout(Some(REQUEST_TIMEOUT))
        .map_err(|err| format!("daemon socket options failed: {err}"))?;

    let request = format!("GET {path} HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n");
    stream
        .write_all(request.as_bytes())
        .map_err(|err| format!("daemon request write failed: {err}"))?;

    let mut raw = Vec::new();
    stream
        .read_to_end(&mut raw)
        .map_err(|err| format!("daemon response read failed: {err}"))?;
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

/// Runs the headless stdio loop until stdin closes (`--mcp` mode).
pub fn run_stdio_mcp() {
    let bridge = build_nwp_bridge();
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

    #[test]
    fn bridge_hello_advertises_real_tools() {
        let bridge = build_nwp_bridge();
        let manifest = bridge.manifest();
        assert_eq!(manifest.app_id, "nwp");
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
        assert_eq!(
            names,
            vec!["nwp.status", "nwp.interfaces", "nwp.connections"]
        );
    }

    #[test]
    fn daemon_get_reports_unavailable_socket_honestly() {
        let err = daemon_get_at("/nonexistent/nwp-test.sock", "/api/v1/status")
            .expect_err("missing socket must fail");
        assert!(err.contains("daemon unavailable"), "{err}");
    }
}
