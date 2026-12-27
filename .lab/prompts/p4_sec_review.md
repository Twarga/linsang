Read-only security audit of ONLY `apps/studio/src-tauri/src/lib.rs` and `apps/studio/src/lib/api.ts`. Do NOT edit any files.
Check for:
1. Non-loopback SSRF bypass or address parsing bugs in `parse_loopback_addr`.
2. HTTP request smuggling / CRLF injection / missing size bounds in `validate_request` / `send_loopback_request` / `parse_http_response`.
3. Anti-CSRF preservation (`Origin` / `Sec-Fetch-Site` never forwarded).
4. Any XSS or unsafe URL issues in `api.ts`.
Return concise bullet findings ranked by severity (or `PASS` if zero critical/high issues).
