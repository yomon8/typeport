# Repository guidelines

Typeport sends reviewed phone text to a foreground Windows input. Keep speech recognition in the phone IME. Preserve local operation, privacy, explicit user actions and one portable, unprivileged, Rust executable.

## Boundaries

- Keep src/main.rs thin. src/cli.rs owns configuration and lifetime. src/server.rs owns HTTP, src/auth.rs owns pairing, src/input.rs owns serialization and policy. src/platform is the only home for OS input. src/tls.rs and src/tls/windows.rs handle LAN TLS. src/web.rs embeds web/dist generated from web/src.
- Prefer Rust standard library and vanilla strict TypeScript. Use windows-sys in Windows-only modules. Require pure Rust dependencies with no C or assembly builds. Use Schannel on Windows and rustls-pure only for Linux mock TLS. Justify new dependencies and review their licenses. No CDNs, remote fonts, telemetry or background downloads. Only a standalone local `--update` may contact GitHub for releases. Keep update code in src/update.rs and src/update/ and out of the HTTP API.
- Keep mock input behind a Cargo feature with a distinct mode, storage and artifact. Never fall back to mock on native failure. Only package windows/amd64.
- Use English throughout the repository, CLI and mobile UI, including errors on localized devices. README.ja.md is the sole documentation exception. Preserve multilingual text input and Unicode tests.
- Keep origin, authentication, size, replay and target checks server-side. Never expose command execution, configurable key injection or automatic Enter. Never log text, codes or tokens, persist drafts or expose window titles. Show a one-time code only to the local operator. Report clipboard writes and key dispatch precisely. Read docs/security.md before changing any write path.

## Development

Use the pinned Rust toolchain, MinGW-w64 on Linux, Node 24 and npm. Run make setup, make dev for the mock, make build for a local build, make build-windows for the native exe and make dist VERSION=vX.Y.Z for checksummed artifacts. Install Chromium with cd web && npx playwright install --with-deps chromium --only-shell. Keep generated dist directories out of git. Use rustfmt and Clippy, two-space TypeScript, single quotes and semicolons. Use Conventional Commits.

## Releases

For a request to release committed main, follow [typeport-release-head](.agents/skills/typeport-release-head/SKILL.md). The tag, embedded version, asset names and updater checks must agree. Publish one Windows amd64 exe and its SHA-256 manifest. Preserve the explicit update gate, stable version checks, GitHub asset digests and rollback path.

## Definition of done

Add regression tests beside Rust code, in tests/, web/tests or web/e2e. Run make test, make lint, make test-e2e and make dist. Verify checksums and build flags. Check phone widths and both color schemes after UI changes. Document behavior and security changes in both READMEs. Report actual results and pending physical checks from docs/manual-testing.md separately. A mock success never proves delivery to Windows.
