# typeport

[Japanese README](README.ja.md) · [Architecture](docs/architecture.md) · [Security](docs/security.md) · [Manual checks](docs/manual-testing.md)

Dictate on your phone, edit the result, then tap once to paste into the foreground Windows app. The mobile UI uses an ordinary textarea, so Gboard or your usual keyboard handles speech. Typeport only receives the text you submit.

One portable executable for **Windows 11 amd64**. No installer, administrator privileges, Rust, Node.js, external CDN or cloud account required for local use. Connect directly over home Wi-Fi or through Tailscale Serve.

## Quick start

Download the Windows executable and its checksums from [Releases](https://github.com/yomon8/typeport/releases) when available, or build from source below. Compare the SHA-256 with PowerShell's `Get-FileHash .\typeport_*_windows_amd64.exe`. Rename the executable to `typeport.exe`.

### Home Wi-Fi without Tailscale

Connect the phone and PC to the same trusted home IPv4 subnet. A wired PC works too. Start from a normal PowerShell window.

```powershell
.\typeport.exe serve --lan
```

1. `serve --lan` listens on all IPv4 interfaces. Choose a printed LAN URL on the phone’s subnet. The wildcard address is only for listening. To check the page on the PC, open the HTTPS URL labeled **This PC only**. Its fingerprint is specific to 127.0.0.1. Pair on the phone using its LAN URL.
2. Open the printed HTTPS URL (e.g. `https://192.168.1.20:3847/`) in Chrome on the phone. The self-signed certificate may trigger a warning. Compare the browser's certificate SHA-256 fingerprint with the one on the PC. If you cannot verify it or it differs, keep the code and text private and use Tailscale Serve below.
3. Enter the six-digit PC code and tap **Connect**. The same URL retains pairing across restarts. Add `--pair` if you have already registered another URL or the PC IP changed. Successful pairing revokes the previous registration.

Private VPN and virtual networks can also be reachable. Restart after adding or changing addresses. The CLI and mobile UI use English. You can enter text in any language.

Check guest Wi-Fi and client isolation if the phone cannot connect. If [Windows Firewall](https://support.microsoft.com/en-us/windows/security/firewall/risks-of-allowing-apps-through-windows-firewall) requires an exception, allow typeport.exe only on trusted private networks. Do not forward a router port. Stop with Ctrl+C.

Add `--qr` to display a QR code for each LAN URL in the terminal.

```powershell
.\typeport.exe serve --lan --qr
```

Scan the code for the address on your phone’s subnet. Each QR code contains only the HTTPS URL. Verify the certificate fingerprint and enter the separate six-digit pairing code as usual. If the blocks wrap or look distorted, widen the terminal and restart, or open the printed URL manually. Localhost-only mode has no phone QR code.

In LAN mode the browser can reuse its HTTPS connection for foreground checks. Windows reports a client certificate rejection (`0x80090327`) once per listening address per run. This warning applies to one handshake. Other connections can still work. If you see it, compare the fingerprint for the exact LAN URL with the one in the browser before pairing or sending. Use Tailscale Serve if you cannot verify it.

### Tailscale Serve

1. In a normal PowerShell window on the PC, check existing Serve routes before assigning the HTTPS root. Both devices must be on the same tailnet. Limit access to the intended devices.

   ```powershell
   tailscale serve status
   tailscale serve --bg 3847
   ```

2. Follow any HTTPS setup prompt. Substitute the exact HTTPS origin printed by [Tailscale Serve](https://tailscale.com/docs/reference/tailscale-cli/serve) below. Keep the root dedicated to Typeport. Do not enable Funnel.

   ```powershell
   .\typeport.exe serve --origin https://my-pc.example.ts.net --qr
   ```

3. Scan the QR code or open the URL in Android Chrome. Enter the PC's six-digit code and tap **Connect**. The code works once, within five minutes and five guesses. The browser keeps a device cookie for up to a year. Use the same origin on subsequent starts.

### Send text

Focus a blank Notepad window on the PC. Check the PC and app shown on the phone. Tap the text field, use Gboard's microphone, finish composition and review your text. Tap **Send**. Check the PC before sending again. **Copy only** writes the PC clipboard without pasting. **Clear** clears the phone draft.

Ctrl+C stops Typeport. Background Serve persists independently. When finished, remove this route with `tailscale serve --bg 3847 off` if it is the dedicated default HTTPS route you created. Check `tailscale serve status` again.

## CLI and device access

The Rust release moves server options under `serve`. Use `typeport.exe revoke` to forget a device. Remove the old mode flag. A wildcard host requires explicit LAN mode. Existing device digests and valid LAN PEM files are reused. Windows 11 uses Schannel for TLS 1.3 and a temporary user CNG key container per address. A forced exit can leave a container behind. Stop with Ctrl+C.

```powershell
.\typeport.exe
.\typeport.exe serve --host 127.0.0.1 --port 3847
.\typeport.exe serve --origin https://my-pc.example.ts.net --pair
.\typeport.exe revoke
.\typeport.exe --help
.\typeport.exe --version
```

- With no arguments, only the PC can open http://127.0.0.1:3847/. Use `serve --lan` on each home LAN start or `serve --origin` for a loopback proxy preserving Host. These options are mutually exclusive. To restrict LAN access to one private IP, use e.g. `.\typeport.exe serve --lan --host 192.168.1.20`.
- Stop before changing access. Add `--pair` to your usual command (e.g. `.\typeport.exe serve --lan --pair`) to replace a device, switch origins, recover from an expired code or clear a lockout. The previous device works until successful replacement. Run `.\typeport.exe revoke` first for a lost phone. That command removes the digest at `%APPDATA%\typeport\windows.device` and exits. Next start offers pairing.
- The build selects its mode. Mock is a separate development binary. A 403 on the page usually indicates a Host or origin mismatch.

## Updating

Stop Typeport with Ctrl+C. From a user-writable folder, run the update command on its own, then check the version and restart with your usual options.

```powershell
.\typeport.exe --update
.\typeport.exe --version
```

Only this command checks GitHub. It installs a newer stable Windows amd64 release at the same path after checking SHA-256 and the embedded version. Pairing and LAN certificates stay in place. If Windows keeps the old exe open, the CLI prints its backup path. Remove it after all old instances exit and the new version works.

For an older build without this option, a development build or a prerelease, install a stable release manually using [Quick start](#quick-start). See [update trust and recovery](docs/security.md#explicit-software-updates).

## Safety and limits

**Both buttons overwrite the PC clipboard without restoration.** Typeport asks Windows to exclude this content from history and sync. Other software can still read it. Typeport never stores input history or logs text. Your IME may send speech to its provider.

Send requests Unicode clipboard data and Ctrl+V, never Enter. A dispatch acknowledgement cannot prove the destination pasted anything. Paste can fail in elevated apps or with different shortcut bindings. Focus can change within the same window, or after the last check. If the app changes while drafting, verify the destination before confirming it. A failed request may already have changed the clipboard. Inspect the PC before retrying.

Text is limited to 16 KiB UTF-8. Only Notepad and Notepad++ allow automatic multiline paste. Use clipboard only for multiline content in Windows Terminal, VS Code, Chrome and unknown apps. Single-line paste still needs care in a shell. See [security assumptions and limitations](docs/security.md). See the [Windows and Galaxy test checklist](docs/manual-testing.md) for device verification.

## Development

The Linux Dev Container runs `make setup` and forwards ports 3847 and 5173. On Debian or Ubuntu, install rustup, Node.js 24 with npm, Git, Make, `build-essential`, `binutils` and `gcc-mingw-w64-x86-64`. Run commands from the repository root. Rustup reads [rust-toolchain.toml](rust-toolchain.toml) to install the pinned compiler, rustfmt, Clippy and the Windows GNU target.

For native Windows x64 builds, use Git Bash with GNU Make, Node.js 24, npm, rustup (MSVC host), MSVC Build Tools and the Windows SDK. Linux builds the release exe with MinGW-w64. Both targets use Schannel on Windows.

```sh
make setup                     # fetch dependencies and generate web/dist
make dev                       # mock API + Vite at http://127.0.0.1:5173
make build                     # Linux mock or Windows native
make build-windows             # dist/typeport.exe
make test
make lint
(cd web && npx playwright install --with-deps chromium --only-shell)
make test-e2e
make dist VERSION=v0.1.0-local.1  # local example, never publishes
```

Stop the dev servers with Ctrl+C before rebuilding. Make builds the embedded UI and collects notices for each executable. Linux development uses the `mock` Cargo feature (e.g. `cargo test --features mock` after setup). Use a distinct local version for each package because `make dist` replaces same-named files in `dist/`. To exercise embedded assets on Linux, use `dist/typeport-mock serve --pair`. Mock discards text. PR checks run on Linux and Windows. Version tags such as `v0.1.0` run verification before publishing only Windows amd64 and its checksums.

For maintainers, the [Typeport release skill](.agents/skills/typeport-release-head/SKILL.md) selects a version for committed main, checks the build and verifies publication. Before publishing, the workflow checks the packaged exe on Windows, including its version, help and TLS 1.3 responses. Tags such as `v0.2.0-rc.1` produce prereleases outside the stable update channel.

## License

[MIT](LICENSE). The development structure follows [Markport](https://github.com/yomon8/markport). The embedded `/licenses.txt` combines [project and Vite notices](web/public/licenses.txt) with the selected Rust dependencies’ licenses.
