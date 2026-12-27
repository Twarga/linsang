use serde_json::Value;
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::time::Duration;
use tauri::{Emitter, Manager};

const DEFAULT_DAEMON_ADDR: &str = "127.0.0.1:11439";
const MAX_RESPONSE_BYTES: usize = 4 * 1024 * 1024;
const MAX_REQUEST_BYTES: usize = 4 * 1024 * 1024;
const IO_TIMEOUT: Duration = Duration::from_secs(30);

fn parse_loopback_addr(raw: &str) -> Result<SocketAddr, String> {
    let addr: SocketAddr = raw
        .parse()
        .map_err(|e| format!("invalid LINSANGD_ADDR '{raw}': {e}"))?;
    if !addr.ip().is_loopback() {
        return Err(format!(
            "refusing non-loopback daemon address '{addr}'; only loopback is allowed"
        ));
    }
    Ok(addr)
}

fn validate_request(method: &str, path: &str) -> Result<(), String> {
    if !matches!(method, "GET" | "POST") {
        return Err(format!("unsupported HTTP method '{method}'"));
    }
    if !path.starts_with('/') || path.contains('\r') || path.contains('\n') || path.contains(' ') {
        return Err(format!("invalid daemon path '{path}'"));
    }
    Ok(())
}

fn parse_http_response(raw: &[u8]) -> Result<(u16, Vec<u8>), String> {
    let marker = b"\r\n\r\n";
    let header_end = raw
        .windows(marker.len())
        .position(|w| w == marker)
        .ok_or_else(|| "malformed HTTP response: missing header terminator".to_string())?;
    let head = std::str::from_utf8(&raw[..header_end])
        .map_err(|e| format!("invalid HTTP header UTF-8: {e}"))?;
    let mut lines = head.split("\r\n");
    let status_line = lines
        .next()
        .ok_or_else(|| "malformed HTTP response: missing status line".to_string())?;
    let status: u16 = status_line
        .split_whitespace()
        .nth(1)
        .ok_or_else(|| format!("malformed HTTP status line '{status_line}'"))?
        .parse()
        .map_err(|e| format!("invalid HTTP status code: {e}"))?;
    let mut content_length: Option<usize> = None;
    for line in lines {
        if let Some((name, val)) = line.split_once(':') {
            if name.trim().eq_ignore_ascii_case("content-length") {
                if content_length.is_some() {
                    return Err("malformed HTTP response: duplicate Content-Length".to_string());
                }
                let n = val
                    .trim()
                    .parse::<usize>()
                    .map_err(|e| format!("invalid HTTP Content-Length: {e}"))?;
                content_length = Some(n);
            }
        }
    }
    let body = raw[header_end + marker.len()..].to_vec();
    if let Some(expected) = content_length {
        if body.len() != expected {
            return Err(format!(
                "HTTP response body length mismatch: expected {expected} bytes, got {}",
                body.len()
            ));
        }
    }
    Ok((status, body))
}

fn send_loopback_request(
    addr: SocketAddr,
    method: &str,
    path: &str,
    body: Option<&Value>,
) -> Result<Value, String> {
    validate_request(method, path)?;
    let payload = match body {
        Some(v) if !v.is_null() => serde_json::to_vec(v).map_err(|e| e.to_string())?,
        _ => Vec::new(),
    };
    if payload.len() > MAX_REQUEST_BYTES {
        return Err("request payload exceeds 4 MiB".to_string());
    }

    let mut stream = TcpStream::connect_timeout(&addr, Duration::from_secs(3))
        .map_err(|e| format!("linsangd unreachable at {addr}: {e}"))?;
    stream
        .set_read_timeout(Some(IO_TIMEOUT))
        .map_err(|e| e.to_string())?;
    stream
        .set_write_timeout(Some(IO_TIMEOUT))
        .map_err(|e| e.to_string())?;

    // Omit Origin and Sec-Fetch-Site headers so linsangd's anti-CSRF guard stays intact.
    let header = if payload.is_empty() {
        format!(
            "{method} {path} HTTP/1.1\r\nHost: {addr}\r\nConnection: close\r\n\r\n"
        )
    } else {
        format!(
            "{method} {path} HTTP/1.1\r\nHost: {addr}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
            payload.len()
        )
    };
    let mut req_bytes = header.into_bytes();
    req_bytes.extend_from_slice(&payload);
    stream.write_all(&req_bytes).map_err(|e| e.to_string())?;
    stream.flush().map_err(|e| e.to_string())?;

    let mut raw = Vec::new();
    let limit = MAX_RESPONSE_BYTES + 65_536;
    let mut limited = stream.take((limit + 1) as u64);
    limited.read_to_end(&mut raw).map_err(|e| e.to_string())?;
    if raw.len() > limit {
        return Err("daemon response exceeded 4 MiB".to_string());
    }

    let (status, resp_body) = parse_http_response(&raw)?;
    if resp_body.len() > MAX_RESPONSE_BYTES {
        return Err("daemon response body exceeded 4 MiB".to_string());
    }
    let parsed: Value = if resp_body.is_empty() {
        Value::Object(serde_json::Map::new())
    } else {
        serde_json::from_slice(&resp_body)
            .map_err(|e| format!("invalid JSON from linsangd: {e}"))?
    };

    if (200..300).contains(&status) {
        Ok(parsed)
    } else {
        let msg = parsed
            .get("error")
            .and_then(Value::as_str)
            .unwrap_or("daemon request failed");
        Err(format!("HTTP {status}: {msg}"))
    }
}

#[tauri::command]
async fn daemon_call(method: String, path: String, body: Option<Value>) -> Result<Value, String> {
    let raw_addr = std::env::var("LINSANGD_ADDR").unwrap_or_else(|_| DEFAULT_DAEMON_ADDR.into());
    let addr = parse_loopback_addr(&raw_addr)?;
    tauri::async_runtime::spawn_blocking(move || {
        send_loopback_request(addr, &method, &path, body.as_ref())
    })
    .await
    .map_err(|e| format!("worker join error: {e}"))?
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(|app, _shortcut, event| {
                    if event.state() == tauri_plugin_global_shortcut::ShortcutState::Pressed {
                        if let Some(window) = app.get_webview_window("main") {
                            let _ = window.show();
                            let _ = window.unminimize();
                            let _ = window.set_focus();
                        }
                        let _ = app.emit("linsang:summon", ());
                    }
                })
                .build(),
        )
        .setup(|app| {
            use tauri_plugin_global_shortcut::GlobalShortcutExt;
            if let Err(err) = app.global_shortcut().register("Alt+Space") {
                eprintln!("linsang-studio: Alt+Space shortcut unavailable: {err}");
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![daemon_call])
        .run(tauri::generate_context!())
        .expect("error while running Linsang Studio");
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;

    #[test]
    fn rejects_non_loopback_daemon_addresses() {
        assert!(parse_loopback_addr("127.0.0.1:11439").is_ok());
        assert!(parse_loopback_addr("[::1]:11439").is_ok());
        assert!(parse_loopback_addr("0.0.0.0:11439").is_err());
        assert!(parse_loopback_addr("192.0.2.50:11439").is_err());
        assert!(parse_loopback_addr("198.51.100.10:80").is_err());
        assert!(parse_loopback_addr("not-an-addr").is_err());
    }

    #[test]
    fn validates_method_and_path() {
        assert!(validate_request("GET", "/health").is_ok());
        assert!(validate_request("POST", "/v1/route").is_ok());
        assert!(validate_request("DELETE", "/health").is_err());
        assert!(validate_request("GET", "health").is_err());
        assert!(validate_request("GET", "/health\r\nX-Bad: 1").is_err());
    }

    #[test]
    fn parses_http_response_and_round_trips_mock_daemon() {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind loopback");
        let addr = listener.local_addr().expect("local addr");
        let server = std::thread::spawn(move || {
            let (mut sock, _) = listener.accept().expect("accept");
            let mut buf = [0u8; 4096];
            let mut total = 0;
            loop {
                let n = sock.read(&mut buf[total..]).expect("read");
                if n == 0 {
                    break;
                }
                total += n;
                let s = String::from_utf8_lossy(&buf[..total]);
                if let Some((head, rest)) = s.split_once("\r\n\r\n") {
                    let len = head
                        .lines()
                        .find_map(|l| l.to_ascii_lowercase().strip_prefix("content-length:").and_then(|v| v.trim().parse::<usize>().ok()))
                        .unwrap_or(0);
                    if rest.len() >= len {
                        break;
                    }
                }
            }
            let req = String::from_utf8_lossy(&buf[..total]).to_lowercase();
            assert!(!req.contains("origin:"));
            assert!(!req.contains("sec-fetch-site:"));
            assert!(req.starts_with("post /v1/route http/1.1\r\n"));
            let body = r#"{"label":"humanvoice","confidence":0.9999}"#;
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                body.len(),
                body
            );
            sock.write_all(resp.as_bytes()).expect("write");
        });

        let val = send_loopback_request(
            addr,
            "POST",
            "/v1/route",
            Some(&serde_json::json!({"text": "draft a tweet"})),
        )
        .expect("round trip");
        assert_eq!(val["label"], "humanvoice");
        server.join().expect("server thread");

        let (status, body) = parse_http_response(b"HTTP/1.1 400 Bad Request\r\n\r\n{\"error\":\"bad\"}").unwrap();
        assert_eq!(status, 400);
        assert_eq!(body, br#"{"error":"bad"}"#);
        assert!(parse_http_response(b"HTTP/1.1 200 OK\r\nContent-Length: 10\r\n\r\nshort").is_err());
        assert!(parse_http_response(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nContent-Length: 2\r\n\r\nok").is_err());
    }

    #[test]
    fn rejects_oversized_daemon_response() {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind loopback");
        let addr = listener.local_addr().expect("local addr");
        let server = std::thread::spawn(move || {
            if let Ok((mut sock, _)) = listener.accept() {
                let mut req = [0u8; 512];
                let _ = sock.read(&mut req);
                let pad = vec![b'a'; MAX_RESPONSE_BYTES + 66_000];
                let head = format!(
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    pad.len()
                );
                let _ = sock.write_all(head.as_bytes());
                let _ = sock.write_all(&pad);
            }
        });
        let err = send_loopback_request(addr, "GET", "/health", None).unwrap_err();
        assert!(err.contains("exceeded"), "unexpected error: {err}");
        let _ = server.join();
    }
}
