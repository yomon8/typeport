# Architecture

Typeport retains the MIT attribution for [Markport](https://github.com/yomon8/markport). The Rust 2024 package embeds Vite output with include_dir. Clap parses commands. Tokio drives Hyper HTTP/1 connections with Axum bodies and responses. Serde checks request fields. A dedicated input thread owns foreground state and replay records, and skips canceled requests. Windows calls use windows-sys with scoped handle ownership.

Schannel provides Windows TLS and WinHTTP handles explicit updates. Linux mock uses rustls-pure for TLS 1.3. RustCrypto generates IP-specific P-256 certificates and reads existing PEM identities. The qrcode crate renders phone URLs locally without image codecs. The URL never contains credentials. Build-time notices are embedded in licenses.txt.

## Building

`make setup` fetches the locked Rust and npm dependencies and prepares `web/dist` for include_dir. Make regenerates the Vite assets and adds the appropriate license notices before building either executable. Linux uses the mock feature for development and targets `x86_64-pc-windows-gnu` for packaging. Windows builds natively for `x86_64-pc-windows-msvc`. Make passes the requested version and Git revision to build.rs. Without Make these default to `dev` and `local`.

## Request path

The CLI starts one TCP listener. By default it serves loopback HTTP, optionally behind a proxy. With `serve --lan`, one wildcard IPv4 socket accepts connections unless `--host` selects a single private interface. Schannel uses nonblocking Tokio sockets. An extra HTTP read must yield while the client waits for a response. The TCP destination selects the local subnet filter, certificate and exact browser origin. All endpoints share a pairing code, attempt limit, device store and input service. Both paths share the same Host, Origin and pairing checks. Vite only participates during development or build. The browser pairs once, polls the target while visible and defaults to manual submission. The user can enable Direct for a specific target with an empty draft. A 2.5-second idle timer sends committed input while visible and connected. A pending request blocks further sends. Acknowledgement advances an in-memory prefix without changing the textarea, caret or focus. Only the suffix is counted and submitted. Returning to Manual removes the acknowledged prefix outside IME composition. A revision to the prefix stops Direct for manual review. No speech API, push connection or background send queue is involved.

| Method and path | Contract |
| --- | --- |
| POST /api/pair | JSON `code` string of six decimal digits, including any leading zeros. Sets the device cookie. |
| GET /api/status | Authenticated PC name and build mode |
| GET /api/target | Authenticated app name, opaque target_id and multiline capability |
| POST /api/input | JSON request_id (UUID v4), text, target_id and optional boolean direct (default false). Direct accepts a single line without tabs. |
| POST /api/clipboard | JSON request_id and text, no destination or key events |

All writes require application/json, exact Origin and X-Typeport: 1. Errors use a stable JSON error string. Invalid input is 400, missing authentication 401, rejected origin or pairing 403, target changes or ID conflicts 409, oversized data 413, wrong media type 415, policy rejection 422, capacity 429 and platform failures 503. No automatic retries.

The input service serializes snapshots and writes. A random ID tracks the observed foreground window, PID and executable. Only the basename reaches the browser. The adapter checks again before changing the clipboard and immediately before dispatch. Same-ID retries within the replay window reuse the first result. A successful input means key events were submitted. Windows provides no acknowledgement from the receiving control.

The native adapter is built only on Windows amd64. A separate mock build returns a synthetic target and discards text. Both use the same real HTTP, policy, pairing and UI code.

## Release and update path

[Release](../.github/workflows/release.yml) validates the tag and calls the same Linux and Windows verification jobs as pull requests. Linux cross-compiles the tagged executable with the embedded web UI. Windows checks the packaged executable's version and help, then exercises HTTPS on loopback with an isolated configuration. The smoke test checks the fingerprint, browser-style keep-alive requests, authentication, embedded notices and TLS 1.2 rejection. Only the final publish job gets write access. The two assets are `typeport_<tag>_windows_amd64.exe` and `checksums_<tag>.txt`. Tags with a prerelease suffix are published as prereleases.

The CLI dispatches `--update` before opening a listener or reading the device store. The native Windows amd64 build uses src/update to compare stable versions, stage the verified exe beside the original and replace it. The transaction and lock handling are adapted from Markport. Update tests use local release fixtures and simulated version probes. There is no configurable source or HTTP update endpoint.
