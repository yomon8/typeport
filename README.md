# typeport

[日本語](README.ja.md) · [Architecture](docs/architecture.md) · [Security](docs/security.md) · [Manual checks](docs/manual-testing.md)

Dictate on your phone and send text straight to the active window on **Windows 11** or **Linux (X11)**—ideal for writing prompts and messages in Claude Code, Codex, VS Code, ChatGPT, or any editor. Review your text and tap **Send**, or switch to **Direct** to send automatically after a 2.5-second pause.

- **Use your own phone keyboard**: Runs in a standard mobile browser textarea, so Gboard or your preferred IME handles speech recognition. Typeport only receives text when you send it.
- **One portable executable**: Built for **Windows 11 amd64** and **Linux amd64** (static `musl` ELF). No installer, administrator/root privileges, Rust, Node.js, external CDN, or cloud account required for local use.
- **Local-first and private**: Connect directly over home Wi-Fi or through your private Tailscale Serve route. No text logs, draft persistence, or telemetry.
- **Multilingual text input**: The CLI and mobile UI use English, while text input supports any language (English, Japanese, emoji, and more).

| Pair | Manual (Light) | Direct 2.5s (Dark) |
| :---: | :---: | :---: |
| <img src="docs/images/pair.png" width="240" alt="Pairing screen for entering the 6-digit code"> | <img src="docs/images/manual.png" width="240" alt="Manual mode showing target app, text draft, Copy only, and Send buttons"> | <img src="docs/images/direct-dark.png" width="240" alt="Direct mode in dark theme showing the 2.5-second auto-send countdown and Send now button"> |

## Quick start

### 1. Download and verify

Download the release binary and its checksum manifest from [Releases](https://github.com/yomon8/typeport/releases) (or build from source under [Development](#development)):

- **Windows amd64**: `typeport_<version>_windows_amd64.exe` and `checksums_<version>.txt`
- **Linux amd64 (static)**: `typeport_<version>_linux_amd64` and `checksums_<version>_linux_amd64.txt`

On Windows (standard PowerShell), compare the SHA-256 hash against `checksums_<version>.txt`, then rename the executable to `typeport.exe` in a user-writable folder:

```powershell
Get-FileHash .\typeport_*_windows_amd64.exe
```

On Linux, verify the SHA-256 hash against `checksums_<version>_linux_amd64.txt`, mark it executable, and move it to a user-writable folder (for example `~/.local/bin/typeport`):

```sh
sha256sum --check checksums_*_linux_amd64.txt
chmod +x typeport_*_linux_amd64
mv typeport_*_linux_amd64 ./typeport
```

> [!NOTE]
> **Linux display server support**:
> - **X11**: Full support (**Manual**, **Direct**, and **Copy only**). Uses pure-Rust X11 EWMH, clipboard ownership, and `XTEST` (`Ctrl+V`). Many Linux terminal emulators bind paste to `Ctrl+Shift+V` by default—either use **Copy only** or bind `Ctrl+V` to paste in your terminal.
> - **Wayland (KDE Plasma, Sway, Hyprland, wlroots)**: Runs in **Copy only** mode via `ext-data-control-v1` or `zwlr-data-control-manager-v1`. **Send** and **Direct** are disabled because Wayland intentionally blocks unprivileged foreground-window inspection and key injection.
> - **GNOME Wayland (Mutter)**: Unsupported at startup because Mutter does not expose `ext-data-control-v1` or `zwlr-data-control-manager-v1`. Typeport never falls back to XWayland; use an X11 session for full support.

### 2. Choose how to connect

| Connection method | Best for | Extra tools | Browser certificate warning |
| --- | --- | --- | --- |
| **Home Wi-Fi (`serve --lan`)** | Fastest setup on a trusted home network | None | Yes (self-signed; verify SHA-256 fingerprint) |
| **Tailscale Serve (`serve --origin`)** | Trusted HTTPS with no certificate prompt | Tailscale on PC and phone | No |

#### Option A: Home Wi-Fi (no Tailscale)

Connect your phone and PC to the same trusted home IPv4 network (a wired PC works too), then start Typeport from a normal PowerShell window:

```powershell
.\typeport.exe serve --lan --qr
```

*(Omit `--qr` if you prefer typing the URL manually.)*

1. **Open the LAN URL on your phone**: `serve --lan` listens on all IPv4 interfaces (`0.0.0.0`) and prints one or more **LAN** HTTPS URLs (for example, `https://192.168.1.20:3847/`). Scan the QR code—or open the URL in Chrome—for the **LAN** address on your phone’s subnet.
   - Ignore `0.0.0.0` (listening address only) and **This PC only** (`127.0.0.1`, which is only for checking the page on the PC itself using its own fingerprint).
   - Each QR code contains only the HTTPS URL, never credentials.
2. **Verify the certificate fingerprint**: Because LAN mode uses a self-signed certificate, Chrome may show a warning. Compare the browser’s certificate SHA-256 fingerprint with the one printed on your PC. If they differ or you cannot verify it, keep the code and text private and use [Tailscale Serve](#option-b-tailscale-serve) instead.
3. **Pair your phone**: Enter the 6-digit code shown on your PC and tap **Connect**.

Pairing persists across restarts for the same URL. If your PC’s IP changes or you switch URLs, restart with `--pair` (for example, `.\typeport.exe serve --lan --pair`); successful pairing revokes the previous registration.

> [!NOTE]
> Private VPNs and virtual networks with private IPs may also be reachable; restart Typeport after adding or changing network addresses. If [Windows Firewall](https://support.microsoft.com/en-us/windows/security/firewall/risks-of-allowing-apps-through-windows-firewall) prompts, allow `typeport.exe` only on trusted private networks. Never forward a router port. Press `Ctrl+C` to stop.

#### Option B: Tailscale Serve

Connect both devices to the same tailnet and restrict access to the intended devices.

1. In a normal PowerShell window, check existing Serve routes so you do not overwrite another service, then route port `3847`:

   ```powershell
   tailscale serve status
   tailscale serve --bg 3847
   ```

   Follow any HTTPS setup prompt. Keep the root dedicated to Typeport and **do not enable Funnel**.

2. Start Typeport using the exact HTTPS origin printed by [Tailscale Serve](https://tailscale.com/docs/reference/tailscale-cli/serve):

   ```powershell
   .\typeport.exe serve --origin https://my-pc.example.ts.net --qr
   ```

3. Scan the QR code or open the URL in Android Chrome, enter the 6-digit code shown on your PC, and tap **Connect**.

The pairing code works once, within 5 minutes and 5 guesses. The browser keeps a device cookie for up to a year—reuse the same `--origin` on future starts.

Press `Ctrl+C` to stop Typeport. Background Serve persists independently; when finished, remove the dedicated route and confirm:

```powershell
tailscale serve --bg 3847 off
tailscale serve status
```

### 3. Send your first message

1. Open a blank **Notepad** window on your PC and click inside it.
2. On your phone, check the PC name and active app name displayed at the top.
3. Tap the text field, use Gboard’s microphone (or keyboard), finish IME composition, and review your text.
4. Tap **Send**, then check your PC before sending again.

## Input modes and app behavior

| Mode / Action | Behavior | Best for |
| --- | --- | --- |
| **Manual** *(default)* | Sends text only when you tap **Send** (overwrites clipboard and requests `Ctrl+V`, never `Enter`) | Prompts, shell commands, anything you want to review first |
| **Direct** | Automatically sends newly added single-line text after **2.5 seconds** without edits or active IME composition | Hands-free continuous dictation |
| **Copy only** | Writes text to the PC clipboard without pasting | Multiline text in terminals/editors, or pasting yourself |
| **Clear** | Clears the draft on your phone | Discarding a draft quickly |

### Using Direct mode

1. Confirm the active window on your PC, start with an empty phone draft, and select **Direct**.
2. Speak naturally: after 2.5 seconds of no edits and no active IME composition, Typeport sends the newly added single-line text to that window.
3. Tap **Send now** to skip the countdown, **Clear** to discard the draft, or **Manual** to stop auto-sending while keeping unsent text.

Keep these behaviors in mind:

- Each send replaces the PC clipboard and requests `Ctrl+V` without `Enter`. Sent text stays visible in the phone editor so your keyboard session stays uninterrupted, while only newly appended text is counted and sent (switching back to **Manual** removes the already-sent prefix; tap **Clear** before handing your phone to someone else). Typeport adds no spaces or punctuation—correct earlier text on the PC.
- A pause in dictation can send a partial sentence if your keyboard has already committed it. Use **Manual** for commands or anything requiring review, and never send secrets.
- If your keyboard revises already-sent text—or you edit a fragment while it is in flight—Direct stops and keeps the draft for manual review.
- Direct automatically switches back to **Manual** (and never resumes automatically or recalls an already-sent request) on: a detected paste or drop, a tab or line break, oversized input, **Copy only**, a target window change, leaving the page, a disconnect, or a failed send. Check your PC before retrying after an uncertain result. Reloading the page loses unsent text.

### Text size and multiline limits

Maximum size is **16 KiB UTF-8** per request.

| Target app | Single-line **Send** | Multiline **Send** (Manual) | **Direct** | **Copy only** |
| --- | --- | --- | --- | --- |
| **Notepad**, **Notepad++** (Windows) | Yes | Yes | Single line, no tabs | Yes |
| **gedit**, **gnome-text-editor**, **kwrite**, **mousepad**, **leafpad**, **xed**, **pluma**, **featherpad** (Linux X11) | Yes | Yes | Single line, no tabs | Yes |
| **Windows Terminal**, Linux terminals (`alacritty`, `kitty`, `konsole`, etc.), **VS Code**, **Kate**, browsers, unknown apps | Yes *(use care in shells; Linux terminals often need `Ctrl+Shift+V`)* | No *(use **Copy only**)* | Single line, no tabs | Yes |
| **Wayland sessions** (KDE/Sway/Hyprland/wlroots) | No | No | No | Yes |

## Commands and device management

*(On Linux, replace `.\typeport.exe` with `./typeport`.)*

| Task | Command |
| --- | --- |
| Home Wi-Fi with QR code | `.\typeport.exe serve --lan --qr` |
| Restrict LAN to one private IP | `.\typeport.exe serve --lan --host 192.168.1.20` |
| Tailscale Serve or trusted HTTPS proxy | `.\typeport.exe serve --origin https://my-pc.example.ts.net --qr` |
| Local PC only (`http://127.0.0.1:3847/`) | `.\typeport.exe` *(or `.\typeport.exe serve --host 127.0.0.1 --port 3847`)* |
| Replace device, change URL/IP, or clear lockout | Add `--pair` to your usual `serve` command *(e.g. `.\typeport.exe serve --lan --pair`)* |
| Revoke paired phone (e.g. lost phone) | `.\typeport.exe revoke` |
| Update to latest stable release | `.\typeport.exe --update` |
| Check version or CLI help | `.\typeport.exe --version` / `.\typeport.exe --help` |

- **Access scope**: With no arguments, only the PC itself can open `http://127.0.0.1:3847/`. Use `serve --lan` on each home LAN start or `serve --origin` for a loopback reverse proxy that preserves `Host`. `--lan` and `--origin` are mutually exclusive, and a wildcard host (`0.0.0.0`) requires `serve --lan`.
- **One paired device at a time**: Stop Typeport before changing access options. Adding `--pair` keeps the previous device active until the new pairing succeeds.
- **Lost phone**: Stop Typeport and run `revoke` first. It removes the device digest (`%APPDATA%\typeport\windows.device` on Windows, `~/.config/typeport/linux.device` on Linux) and exits; the next start offers pairing.
- **Always stop with `Ctrl+C`**: Windows 11 uses Schannel for TLS 1.3 and creates a temporary user CNG key container per address. A forced exit can leave a container behind. On Linux, clipboard ownership also lasts only while Typeport is running.

<details>
<summary>Upgrading from pre-Rust builds</summary>

- Server options moved under the `serve` subcommand, and device removal moved to `typeport.exe revoke`.
- The old mode flag was removed; the build selects its mode (mock is a separate development binary).
- A wildcard host now requires explicit `serve --lan`.
- Existing device digests and valid LAN PEM files are reused automatically.

</details>

## Updating

Stop Typeport with `Ctrl+C`. From a user-writable folder, run `--update` on its own, verify the version, and restart with your usual options:

```powershell
.\typeport.exe --update
.\typeport.exe --version
```

- **Explicit only**: Only `--update` contacts GitHub.
- **Verified replacement**: Installs a newer stable release for your platform (`windows_amd64` or `linux_amd64`) at the same path after verifying SHA-256, GitHub asset digests, and the embedded version. Pairing and LAN certificates stay in place.
- **Locked executable**: If Windows keeps the old exe open, Typeport prints its backup path. Delete it after all old instances exit and the new version works. On Linux, `--update` requires system CA certificates (for example `/etc/ssl/certs/ca-certificates.crt`) and preserves executable permissions.
- **Manual updates**: Older builds without `--update`, development builds, and prereleases must install a stable release manually via [Quick start](#quick-start). See [update trust and recovery](docs/security.md#explicit-software-updates).

## Privacy, safety, and limits

> [!WARNING]
> **Manual sends, Direct sends, and Copy only overwrite the PC clipboard without restoring its previous contents.** Never send passwords, tokens, or other secrets.

- **Clipboard privacy**: On Windows, Typeport asks the OS to exclude sent text from clipboard history and cloud sync. On Linux, Typeport offers the `x-kde-passwordManagerHint` (`secret`) hint for compatible clipboard managers, though other software on the PC can still read the clipboard. Keep Typeport running on Linux until you have pasted from **Copy only**.
- **No text retention**: Typeport never stores input history or logs text. Your phone IME may still send speech audio or text to its provider.
- **No guaranteed paste or Enter**: **Send** sets Unicode clipboard data and dispatches `Ctrl+V` (never `Enter`). An acknowledgement does not prove the destination pasted anything—elevated (admin) apps or custom key bindings can block or ignore `Ctrl+V`.
- **Focus changes**: If the active window changes while drafting, verify the destination on the PC before confirming it. Switches between tabs, panes, or fields inside the same window—or right after the last check—may go undetected.
- **Uncertain failures**: A failed request may already have changed the clipboard. Always inspect the PC before retrying.

See [docs/security.md](docs/security.md) for the full threat model and [docs/manual-testing.md](docs/manual-testing.md) for the Windows and Galaxy verification checklist.

## Troubleshooting

- **Phone cannot connect over home Wi-Fi**: Check that guest Wi-Fi and client/AP isolation are off, that you opened the **LAN** URL on the phone’s subnet (not **This PC only** or `0.0.0.0`), and that Windows Firewall allows `typeport.exe` on your private network. Restart Typeport if the PC’s IP address changed.
- **Browser certificate warning or `0x80090327` in the terminal (LAN mode)**: In LAN mode, the browser can reuse its HTTPS connection for foreground checks. Windows reports a client certificate rejection (`0x80090327`) once per listening address per run; this warning applies to one handshake and other connections can still work. Always compare the SHA-256 fingerprint for the exact LAN URL in the browser with the PC output before pairing or sending, or use Tailscale Serve if you cannot verify it.
- **`403` error on the page**: Usually indicates a `Host`, port, or `--origin` mismatch (ensure any reverse proxy preserves `Host`).
- **QR code looks wrapped or distorted**: Widen your terminal window and restart Typeport, or open the printed HTTPS URL manually. Localhost-only mode has no phone QR code.
- **Cannot tap Send for multiline text**: Multiline **Send** is intentionally limited to Notepad and Notepad++. Use **Copy only** and paste manually in other apps.

## Development

The Linux Dev Container runs `make setup` and forwards ports `3847` and `5173`. On Debian or Ubuntu, install `rustup`, Node.js 24 with npm, Git, Make, `build-essential`, `binutils`, `gcc-mingw-w64-x86-64`, and `xvfb`. Run commands from the repository root; `rustup` reads [rust-toolchain.toml](rust-toolchain.toml) to install the pinned compiler, `rustfmt`, Clippy, the Windows GNU target, and the Linux static `musl` target.

For native Windows x64 builds, use Git Bash with GNU Make, Node.js 24, npm, `rustup` (MSVC host), MSVC Build Tools, and the Windows SDK. Linux builds both the Windows release exe (with MinGW-w64) and the static Linux amd64 binary (with `x86_64-unknown-linux-musl`). Windows uses Schannel and WinHTTP; Linux uses `rustls-pure`, `x11rb`, and `wayland-client`.

```sh
make setup                     # fetch dependencies and generate web/dist
make dev                       # mock API + Vite at http://127.0.0.1:5173
make build                     # local native binary (dist/typeport or dist/typeport.exe)
make build-mock                # dist/typeport-mock
make build-windows             # dist/typeport.exe
make build-linux               # dist/typeport (static musl)
make test
TYPEPORT_X11_TEST=1 xvfb-run -a make test
make lint
(cd web && npx playwright install --with-deps chromium --only-shell)
make test-e2e
make dist VERSION=v0.1.0-local.1  # local example, never publishes
```

Stop the dev servers with `Ctrl+C` before rebuilding. Make builds the embedded UI and collects license notices for each executable. Development tests run both the `mock` feature and native Linux unit tests (`TYPEPORT_X11_TEST=1 xvfb-run -a` enables Xvfb X11 integration tests). Use a distinct local version for each package because `make dist` replaces same-named files in `dist/`. To exercise embedded assets without a desktop session, run `dist/typeport-mock serve --pair` (mock discards text). PR checks run on Linux and Windows; version tags such as `v0.3.0` run verification and smoke tests before publishing Windows amd64, static Linux amd64, and their checksum manifests.

For maintainers, the [Typeport release skill](.agents/skills/typeport-release-head/SKILL.md) selects a version for committed `main`, checks the build, and verifies publication. Before publishing, the workflow verifies the packaged exe on Windows (version, help, and TLS 1.3 responses). Tags such as `v0.2.0-rc.1` produce prereleases outside the stable update channel.

## License

[MIT](LICENSE). The development structure follows [Markport](https://github.com/yomon8/markport). The embedded `/licenses.txt` combines [project and Vite notices](web/public/licenses.txt) with the selected Rust dependencies’ licenses.
