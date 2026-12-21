# Architecture

Typeport retains the MIT attribution for [Markport](https://github.com/yomon8/markport). The Rust 2024 package embeds Vite output with include_dir. Clap parses commands. Tokio drives Hyper HTTP/1 connections with Axum bodies and responses. Serde checks request fields. A dedicated input thread owns the initialized platform backend, foreground state and replay records, and skips canceled requests. Windows calls use windows-sys with scoped handle ownership. Linux calls use pure-Rust protocol crates (`x11rb` for X11 and `wayland-client` with `ext-data-control-v1` / `zwlr-data-control-manager-v1` for Wayland) with no C or assembly builds.

Schannel provides Windows TLS and WinHTTP handles Windows explicit updates. Linux native and mock builds use `rustls-pure` for TLS 1.3; Linux `--update` uses Hyper HTTP/1 client over `tokio-rustls` + `rustls-pure` + `rustls-native-certs`. RustCrypto generates IP-specific P-256 certificates and reads existing PEM identities. The qrcode crate renders phone URLs locally without image codecs. The URL never contains credentials. Build-time notices are embedded in licenses.txt.

## Building

`make setup` fetches the locked Rust and npm dependencies and prepares `web/dist` for include_dir. Make regenerates the Vite assets and adds the appropriate license notices before building any executable. Linux builds the static native binary for `x86_64-unknown-linux-musl`, cross-compiles Windows for `x86_64-pc-windows-gnu`, and uses `--features mock` for development without a desktop session. Windows builds natively for `x86_64-pc-windows-msvc`. Make passes the requested version and Git revision to build.rs. Without Make these default to `dev` and `local`.

## Request path

The CLI initializes `platform::Backend` before binding the TCP listener so unsupported or headless sessions fail cleanly. By default it serves loopback HTTP, optionally behind a proxy. With `serve --lan`, one wildcard IPv4 socket accepts connections unless `--host` selects a single private interface. Schannel uses nonblocking Tokio sockets on Windows; `tokio-rustls` drives TLS 1.3 on Unix/Linux. Both warn once per address when a client rejects the self-signed certificate. The TCP destination selects the local subnet filter, certificate and exact browser origin. All endpoints share a pairing code, attempt limit, device store and input service. Both paths share the same Host, Origin and pairing checks. Vite only participates during development or build. The browser pairs once, polls the target while visible and defaults to manual submission. The user can enable Direct for a specific target with an empty draft. A 2.5-second idle timer sends committed input while visible and connected. A pending request blocks further sends. Acknowledgement advances an in-memory prefix without changing the textarea, caret or focus. Only the suffix is counted and submitted. Returning to Manual removes the acknowledged prefix outside IME composition. A revision to the prefix stops Direct for manual review. No speech API, push connection or background send queue is involved.

| Method and path | Contract |
| --- | --- |
| POST /api/pair | JSON `code` string of six decimal digits, including any leading zeros. Sets the device cookie. |
| GET /api/status | Authenticated PC name, build mode and `paste` capability boolean |
| GET /api/target | Authenticated app name, opaque target_id and multiline capability |
| POST /api/input | JSON request_id (UUID v4), text, target_id and optional boolean direct (default false). Direct accepts a single line without tabs. |
| POST /api/clipboard | JSON request_id and text, no destination or key events |

All writes require application/json, exact Origin and X-Typeport: 1. Errors use a stable JSON error string. Invalid input is 400, missing authentication 401, rejected origin or pairing 403, target changes or ID conflicts 409, oversized data 413, wrong media type 415, policy rejection 422, capacity 429 and platform failures 503. No automatic retries.

The input service serializes snapshots and writes. A random ID tracks the observed foreground window, PID and executable. Only the basename reaches the browser. The adapter checks again before changing the clipboard and immediately before dispatch. Same-ID retries within the replay window reuse the first result. A successful input means key events were submitted. Neither Windows nor X11 provides paste acknowledgement from the receiving control.

Native adapters are built for Windows amd64 (`MODE = "windows"`) and Linux amd64 (`MODE = "linux"`):
- **Linux X11** uses two `x11rb` connections: the input thread inspects `_NET_ACTIVE_WINDOW`, `_NET_WM_PID`, `/proc/<pid>/exe`, and `QueryPointer` modifiers and dispatches `Ctrl+V` via `XTEST`, while a dedicated clipboard owner thread services `SelectionRequest` (`TARGETS`, `UTF8_STRING`, `text/plain;charset=utf-8`, `x-kde-passwordManagerHint`) and detects `SelectionClear` theft, woken via `ClientMessage`.
- **Linux Wayland** is selected whenever `WAYLAND_DISPLAY` is set or `XDG_SESSION_TYPE=wayland` (never falling back to XWayland). It binds `ext_data_control_manager_v1` or `zwlr_data_control_manager_v1`, sets `paste = false`, always returns an empty foreground window, rejects `POST /api/input`, and serves clipboard writes via a dedicated Wayland dispatch thread.
- **Mock** (`--features mock`, `MODE = "mock"`) returns a synthetic target and discards text. All modes share the same real HTTP, policy, pairing and UI code.

## Release and update path

[Release](../.github/workflows/release.yml) validates the tag and calls the same Linux and Windows verification jobs as pull requests. Linux builds both the Windows amd64 exe and the static Linux amd64 binary with the embedded web UI. Separate Windows and Linux smoke jobs verify each packaged binary's checksum, version, help, and TLS 1.3 responses (using `xvfb-run` on Linux). Only the final publish job gets write access. The four published assets are `typeport_<tag>_windows_amd64.exe`, `checksums_<tag>.txt`, `typeport_<tag>_linux_amd64`, and `checksums_<tag>_linux_amd64.txt`. Keeping `checksums_<tag>.txt` single-line preserves `--update` compatibility for already-installed Windows releases. Tags with a prerelease suffix are published as prereleases.

The CLI dispatches `--update` before initializing any display backend, opening a listener or reading the device store. Native Windows amd64 and Linux amd64 builds use `src/update` to compare stable versions, verify GitHub asset digests and the platform checksum manifest, stage the verified executable beside the original (preserving execute permissions on Unix) and replace it atomically. The transaction and lock handling are adapted from Markport. Update tests use local release fixtures and simulated version probes. There is no configurable source or HTTP update endpoint.
