//! One model, one request at a time. No pipelining or transfer coding.
use crate::{backend::ModelBackend, engine::Engine, err, sandbox, Result};
use serde_json::{json, Value};
use std::{
    io::{BufRead, BufReader, Read, Write},
    net::{SocketAddr, TcpListener},
    path::Path,
    time::Duration,
};
const BODY: usize = 4 * 1024 * 1024;
const HEAD: u64 = 16 * 1024;
const TIMEOUT: Duration = Duration::from_secs(10);
pub fn check_bind(addr: SocketAddr, allow: bool) -> Result<()> {
    if !allow && !addr.ip().is_loopback() {
        return Err(err("non-loopback bind requires --allow-non-loopback"));
    }
    Ok(())
}
pub fn serve<B: ModelBackend>(engine: &mut Engine<B>, addr: SocketAddr, allow: bool) -> Result<()> {
    check_bind(addr, allow)?;
    for stream in TcpListener::bind(addr)?.incoming() {
        let mut stream = stream?;
        let local = stream.local_addr().ok();
        stream.set_read_timeout(Some(TIMEOUT))?;
        stream.set_write_timeout(Some(TIMEOUT))?;
        let _ = handle(engine, &mut stream, local);
    }
    Ok(())
}
#[cfg(unix)]
pub fn unix<B: ModelBackend>(engine: &mut Engine<B>, path: &Path) -> Result<()> {
    use std::os::unix::{fs::PermissionsExt, net::UnixListener};
    let listener = UnixListener::bind(path)?;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))?;
    for stream in listener.incoming() {
        let mut stream = stream?;
        stream.set_read_timeout(Some(TIMEOUT))?;
        stream.set_write_timeout(Some(TIMEOUT))?;
        let _ = handle(engine, &mut stream, None);
    }
    Ok(())
}
fn valid_host(value: &str, expected: Option<SocketAddr>) -> bool {
    let host = value.trim();
    if host.is_empty() || host.bytes().any(|b| b <= 0x20 || b == 0x7f) {
        return false;
    }
    match expected {
        Some(addr) => {
            if host.eq_ignore_ascii_case(&addr.to_string()) {
                return true;
            }
            if addr.ip().is_loopback()
                && host.eq_ignore_ascii_case(&format!("localhost:{}", addr.port()))
            {
                return true;
            }
            if addr.port() == 80 {
                let ip_s = addr.ip().to_string();
                let bare = if addr.is_ipv6() {
                    format!("[{ip_s}]")
                } else {
                    ip_s
                };
                if host.eq_ignore_ascii_case(&bare)
                    || (addr.ip().is_loopback() && host.eq_ignore_ascii_case("localhost"))
                {
                    return true;
                }
            }
            false
        }
        None => {
            let low = host.to_ascii_lowercase();
            let authority = if let Some(rest) = low.strip_prefix("[::1]") {
                rest
            } else if let Some(rest) = low.strip_prefix("127.0.0.1") {
                rest
            } else if let Some(rest) = low.strip_prefix("localhost") {
                rest
            } else {
                return false;
            };
            authority.is_empty()
                || authority
                    .strip_prefix(':')
                    .is_some_and(|p| !p.is_empty() && p.parse::<u16>().is_ok())
        }
    }
}
fn request(r: impl Read, expected_host: Option<SocketAddr>) -> Result<(String, Value)> {
    let mut reader = BufReader::new(r);
    let mut limited = reader.by_ref().take(HEAD);
    let mut line = String::new();
    limited.read_line(&mut line)?;
    let route = line
        .strip_suffix(" HTTP/1.1\r\n")
        .ok_or_else(|| err("expected HTTP/1.1"))?
        .to_owned();
    let mut length = None;
    let mut host_header: Option<String> = None;
    loop {
        line.clear();
        limited.read_line(&mut line)?;
        let header = line
            .strip_suffix("\r\n")
            .ok_or_else(|| err("invalid or oversized headers"))?;
        if header.is_empty() {
            break;
        }
        let (name, value) = header
            .split_once(':')
            .ok_or_else(|| err("invalid header"))?;
        if !name.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-') {
            return Err(err("invalid header name"));
        }
        match name.to_ascii_lowercase().as_str() {
            "transfer-encoding" | "expect" | "origin" | "sec-fetch-site" => {
                return Err(err("unsupported browser or transfer request"))
            }
            "host" => {
                if host_header.is_some() {
                    return Err(err("duplicate host header"));
                }
                host_header = Some(value.trim().to_owned());
            }
            "content-length" => {
                if length.is_some() {
                    return Err(err("duplicate content length"));
                }
                let n = value.trim().parse::<usize>().map_err(err)?;
                if n > BODY {
                    return Err(err("body exceeds 4 MiB"));
                }
                length = Some(n)
            }
            _ => (),
        }
    }
    let host = host_header.ok_or_else(|| err("missing host header"))?;
    if !valid_host(&host, expected_host) {
        return Err(err("invalid host header"));
    }
    let mut body = vec![0; length.unwrap_or_default()];
    reader.read_exact(&mut body)?;
    let value = if body.is_empty() {
        json!({})
    } else {
        let s = std::str::from_utf8(&body).map_err(err)?;
        linsang_deltalock::validate_no_duplicate_keys(s, 64, BODY)?;
        serde_json::from_str(s)?
    };
    Ok((route, value))
}
fn handle<B: ModelBackend>(
    e: &mut Engine<B>,
    stream: &mut (impl Read + Write),
    expected_host: Option<SocketAddr>,
) -> Result<()> {
    let response = request(&mut *stream, expected_host).and_then(|(r, v)| dispatch(e, &r, &v));
    let (status, body) = match response {
        Ok(v) => ("200 OK", v),
        Err(e) => ("400 Bad Request", json!({"error":e.to_string()})),
    };
    let bytes = serde_json::to_vec(&body)?;
    write!(stream,"HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",bytes.len())?;
    stream.write_all(&bytes)?;
    Ok(())
}
pub fn dispatch<B: ModelBackend>(e: &mut Engine<B>, route: &str, v: &Value) -> Result<Value> {
    let field = |key: &str| {
        v[key]
            .as_str()
            .ok_or_else(|| err(format!("expected string {key}")))
    };
    let prompt = || field("prompt").or_else(|_| field("text"));
    match route {
        "GET /health" => Ok(json!({"ok":true})),
        "GET /telemetry" => Ok(e.telemetry()),
        "GET /packs" => Ok(json!({"packs":e.packs()})),
        "POST /packs/install" => e.install(field("id")?, Path::new(field("path")?)),
        "POST /v1/route" => e.route(prompt()?),
        "POST /v1/siteforge/generate" => e.site_generate(prompt()?),
        "POST /v1/siteforge/patch" => {
            if let Some(batch) = v.get("patch") {
                e.patch(&serde_json::to_string(batch)?)
            } else if v.get("ops").is_some() {
                e.patch(&serde_json::to_string(v)?)
            } else {
                e.site_edit(prompt()?)
            }
        }
        "POST /v1/siteforge/undo" => e.undo(),
        "POST /v1/docvault/extract" => e.extract(prompt()?, v["format"].as_str().unwrap_or("json")),
        "POST /v1/humanvoice/write" => e.write(prompt()?),
        "POST /v1/kb/query" => e.query(
            v["id"].as_str(),
            field("query")?,
            v["max_tokens"].as_u64().unwrap_or(450).min(450) as usize,
        ),
        "POST /v1/sandbox/eval" => sandbox::eval(field("script")?, &v["input"]),
        _ => Err(err("unknown endpoint")),
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn limits() {
        let addr: SocketAddr = "127.0.0.1:11439".parse().unwrap();
        for h in [
            "Host: 127.0.0.1:11439\r\nContent-Length: 4194305",
            "Host: 127.0.0.1:11439\r\nContent-Length: 1\r\nContent-Length: 1",
            "Host: 127.0.0.1:11439\r\nTransfer-Encoding: chunked",
            "Host: 127.0.0.1:11439\r\nContent-Length: -1",
            "Host: 127.0.0.1:11439\r\nOrigin: null",
            "Host: evil.example:11439\r\nContent-Length: 1",
            "Host: 127.0.0.1:11439\r\nHost: localhost:11439\r\nContent-Length: 1",
            "Content-Length: 1",
        ] {
            assert!(
                request(format!("POST / HTTP/1.1\r\n{h}\r\n\r\nx").as_bytes(), Some(addr)).is_err(),
                "expected rejection for headers: {h}"
            );
        }
        assert_eq!(
            request(
                &b"GET /health HTTP/1.1\r\nHost: 127.0.0.1:11439\r\n\r\n"[..],
                Some(addr)
            )
            .unwrap()
            .0,
            "GET /health"
        );
        assert_eq!(
            request(
                &b"GET /health HTTP/1.1\r\nHost: localhost:11439\r\n\r\n"[..],
                Some(addr)
            )
            .unwrap()
            .0,
            "GET /health"
        );
        assert!(
            request(&b"GET /health HTTP/1.1\r\n\r\n"[..], Some(addr)).is_err()
        );
        assert!(
            request(
                &b"GET /health HTTP/1.1\r\nHost: evil.example:11439\r\n\r\n"[..],
                None
            )
            .is_err()
        );
        assert!(
            request(
                &b"GET /health HTTP/1.1\r\nHost: localhost\r\n\r\n"[..],
                None
            )
            .is_ok()
        );
        // Ephemeral bind derives concrete local_addr() instead of comparing against port 0.
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let actual = listener.local_addr().unwrap();
        let host_hdr = format!("GET /health HTTP/1.1\r\nHost: {actual}\r\n\r\n");
        assert_eq!(
            request(host_hdr.as_bytes(), Some(actual)).unwrap().0,
            "GET /health"
        );
        assert!(request(host_hdr.as_bytes(), Some("127.0.0.1:0".parse().unwrap())).is_err());
    }
    #[test]
    fn binds() {
        let a = "0.0.0.0:11439".parse().unwrap();
        assert!(check_bind(a, false).is_err());
        assert!(check_bind(a, true).is_ok());
        assert!(check_bind("[::1]:11439".parse().unwrap(), false).is_ok())
    }
}
