# Architecture and MVP plan

## Reference and scope

Reviewed [Markport at de6239e](https://github.com/yomon8/markport/tree/de6239e853edd8a609b3844fd582ac81e1939fdd) under MIT. Retain its thin Go entry point, version via ldflags, Vite output in internal/web/dist, embed.FS, Make targets, Linux Dev Container, Vitest, Chromium acceptance tests, bilingual guides and tag-driven checksummed releases. Keep its copyright and license. Omit file browsing, discovery, background updates and broad LAN exposure. A write service requires its own trust boundary.

## Implementation sequence

1. Bootstrap reproducible tools and embedded assets. Exercise the browser to Go path against an isolated mock.
2. Gate all writes on the exact origin, one paired device, strict request parsing, a foreground snapshot and policy. Integrate Windows clipboard and fixed paste events.
3. Polish mobile composition, failure recovery and feedback. Test the API, browser and cross-build. Review native behavior against the manual matrix before release.

## Connection QR codes

The optional `--qr` flag renders each phone-facing HTTPS URL in the terminal using Unicode half blocks. The pure Go encoder `rsc.io/qr` adds no runtime tools or extra modules. It keeps QR encoding local and avoids implementing the format ourselves. Only the scheme, host, port and root path are encoded. The QR code does not change authentication, certificate checks or listener settings.

## Request path

The CLI starts one net/http listener. By default it serves loopback HTTP, optionally behind a proxy. With `--lan`, one wildcard IPv4 socket accepts connections. The TCP destination selects the local subnet filter, certificate and exact browser origin. All endpoints share a pairing code, attempt limit, device store and input service. Both paths share the same Host, Origin and pairing checks. Vite only participates during development or build. The browser pairs once, polls the target while visible and submits on an explicit tap. No speech API, push connection or background send queue is involved.

| Method and path | Contract |
| --- | --- |
| POST /api/pair | JSON `code` string of six decimal digits, including any leading zeros. Sets the device cookie. |
| GET /api/status | Authenticated PC name and build mode |
| GET /api/target | Authenticated app name, opaque target_id and multiline capability |
| POST /api/input | JSON request_id (UUID v4), text and target_id |
| POST /api/clipboard | JSON request_id and text, no destination or key events |

All writes require application/json, exact Origin and X-Typeport: 1. Errors use a stable JSON error string. Invalid input is 400, missing authentication 401, rejected origin or pairing 403, target changes or ID conflicts 409, oversized data 413, wrong media type 415, policy rejection 422, capacity 429 and platform failures 503. No automatic retries.

The input service serializes snapshots and writes. A random ID tracks the observed foreground window, PID and executable. Only the basename reaches the browser. The adapter checks again before changing the clipboard and immediately before dispatch. Same-ID retries within the replay window reuse the first result. A successful input means key events were submitted. Windows provides no acknowledgement from the receiving control.

The native adapter is built only on Windows amd64. A separate mock build returns a synthetic target and discards text. Both use the same real HTTP, policy, pairing and UI code.

## Release and update path

[Release](../.github/workflows/release.yml) validates the tag and calls the same Linux and Windows verification jobs as pull requests. Linux cross-compiles the tagged executable with the embedded web UI. Windows checks the packaged executable's version and help. Only the final publish job gets write access. The two assets are `typeport_<tag>_windows_amd64.exe` and `checksums_<tag>.txt`. Tags with a prerelease suffix are published as prereleases.

The CLI dispatches `--update` before opening a listener or reading the device store. The native Windows amd64 build uses internal/update to compare stable versions, stage the verified exe beside the original and replace it. The transaction and lock handling are adapted from Markport. Tests use a local fixture and separate helper executables. There is no configurable source or HTTP update endpoint.
