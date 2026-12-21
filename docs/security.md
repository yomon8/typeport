# Security model

A paired browser can overwrite the interactive user's clipboard and request paste in the active app. Use one instance in a trusted desktop session. Treat the phone, its IME, browser, PC account, local processes, reverse proxy and every service sharing its hostname as trusted. Cookies are shared across ports. Do not expose Typeport publicly or through Funnel. Restrict tailnet access to the intended devices. Stop Typeport when idle.

## Controls

- Default to a literal IPv4 loopback address. A trusted reverse proxy can use a dedicated HTTPS origin. Direct LAN mode requires explicit opt-in. Match Host including nonstandard port, ignore forwarded identity headers and require exact Origin on writes. Reject cross-origin fetches, framing and foreign scripts. No CORS grants.
- Pair using a random six-digit code displayed on the PC, valid for five minutes and five guesses. One successful use closes pairing. One random 256-bit device cookie is HttpOnly, SameSite=Strict and Secure over HTTPS. Store only its origin-bound digest in the user config directory. Protect that directory with user-only permissions. Re-pairing replaces the old device. Stop the process and use revoke to remove access. Requests already dispatched cannot be recalled.
- Accept up to 16 KiB of UTF-8 text within 128 KiB of JSON. Reject empty text, malformed Unicode, unsafe control characters and unsupported fields. Permit tabs and line breaks for code. Treat Unicode line and paragraph separators as line breaks too.
- In Manual, only recognized standalone editors allow multiline paste. Shells, integrated terminals, browsers and unrecognized apps get single-line paste or clipboard only. An unavailable target disables paste. Names are heuristics, not proof of safety. Never send secrets or unreviewed commands. Even tabs, a single line, shortcuts or a paste handler can cause application-specific actions. No Enter, arbitrary keys or command endpoint.
- Serialize writes and keep a bounded in-memory replay cache of IDs, digests and outcomes for five minutes. No text history, request logging, telemetry or client draft storage. Replay protection ends on restart or expiry. After an ambiguous network failure check the PC before retrying.

## Direct text entry

The paired user explicitly enables automatic submission for one observed foreground window. The phone never persists this choice. Sent text remains visible in the active editor. The browser keeps the acknowledged prefix in memory to avoid sending it again. Clear the field before handing the phone to someone else. If the IME revises sent text, Direct stops and the draft may overlap with text already on the PC. Browser-reported composition holds the timer, but an IME can commit interim speech. Only detected clipboard transfers can be distinguished from typing. A pause may send text before the speaker reviews it. Keep Manual for commands and never send secrets.

The Direct flag requests additional server-side checks on paste. Tabs and line breaks are always rejected for those requests. The flag grants no privileges. All requests still require pairing, origin, validation, replay protection and the appropriate target checks. Stopping Direct cancels pending timers only. Verify the PC after a failed or ambiguous request.

## Direct LAN access

Use `serve --lan` only at home. It listens on `0.0.0.0` by default. Only active RFC 1918 addresses discovered at startup and local 127.0.0.1 are served. Each connection must come from the destination’s subnet. Loopback accepts only local peers. Other destinations and peers are dropped before TLS. To restrict listening to one private address, use `serve --lan --host IP`. Restart after network changes. The check cannot distinguish a home Wi-Fi network from a public hotspot, a VPN or a virtual interface. Do not forward ports or run an untrusted proxy. Never rely on the subnet alone for authentication.

All URLs share one pairing code and attempt budget. The device credential remains bound to the exact origin used for pairing. The listener requires TLS 1.3. A self-signed server certificate identifies the PC address. Verify the SHA-256 fingerprint in the browser’s certificate viewer against the local console before trusting the connection. A warning alone gives no assurance that this is your PC. If verification is unavailable, use the trusted HTTPS proxy route. No CA or firewall rules are installed.

The user config directory contains a private PEM file per mode and IP (for example `%APPDATA%\typeport\windows-192.168.1.20.pem`). Never share this file. The certificate is reused across restarts and renewed on startup after one year. Recheck the fingerprint after renewal or IP changes. Device revocation removes the pairing digest separately. If the key is compromised, stop Typeport, revoke pairing, remove the affected PEM file, and verify the new identity before pairing again.

## Residual risks

Window checks cannot protect against a focus change after the last check, a different control, tab or terminal pane in the same window, a switch away and back between observations or handle reuse. Clipboard writes and input injection are separate operations. Failure may leave the clipboard changed or empty. Another process can replace or read it. Rapid writes can race the destination's asynchronous paste. Typeport never restores prior clipboard contents. It sets the [Windows history and sync exclusion format](https://learn.microsoft.com/windows/win32/dataxchg/clipboard-formats#cloud-clipboard-and-clipboard-history-formats) before publishing Unicode text. Clipboard managers, OS history, sync, IME services and receiving apps have their own retention policies.

Run unelevated. Input isolation, keyboard state, security prompts and shortcut bindings can block or reinterpret Ctrl+V. A successful SendInput count cannot establish paste completion. See [SendInput](https://learn.microsoft.com/windows/win32/api/winuser/nf-winuser-sendinput) and [clipboard ownership](https://learn.microsoft.com/windows/win32/api/winuser/nf-winuser-setclipboarddata).

## Explicit software updates

Only the standalone `--update` command checks [the latest Typeport release](https://api.github.com/repos/yomon8/typeport/releases/latest). It contacts GitHub over HTTPS and discloses normal request information such as the PC's public IP. It does not read pairing data, send text or start the server. Run it as a standard user in a folder writable only by trusted users. Anyone able to modify executables or staging files there could run code as that user.

The updater accepts newer stable `vX.Y.Z` releases and constructs the two asset URLs under `github.com/yomon8/typeport`. Redirects are restricted to GitHub release asset hosts. Downloads are time and size limited. The updater checks both GitHub SHA-256 asset digests and the checksum file before running the staged exe with `--version`. These checks rely on GitHub, the repository and its release workflow. They cannot detect a compromised publisher replacing all three values. Typeport has no independent code signature.

A file lock serializes updates at the same path. An empty lock file may remain beside the executable. Windows replacement uses two renames. If installation fails, the updater tries to restore the old executable. A crash between renames or failed rollback can require manual recovery from `.typeport-update-*/previous.exe` in the installation directory. After closing Typeport, verify the backup against the previous release before restoring it to its original name. If in doubt, download and verify a fresh copy.

## Rust platform boundary

Windows 11 uses Schannel for TLS 1.3. Each LAN endpoint imports its private key into a randomly named current-user CNG container. Normal shutdown deletes these containers. Forced termination can leave a private key copy under the user profile. Treat any leftover Typeport key containers as sensitive when rotating a compromised key. No CA is installed. Linux mock TLS uses rustls-pure only for development.
