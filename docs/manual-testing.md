# Windows 11 and Galaxy manual checks

The user confirmed the Windows loopback connection on 2026-12-21 after the empty-response fix in `v0.1.0-rust.2`. This covers page access only. Repeat the checklist for each candidate build. Record each result separately, including the date, executable version and SHA-256, Windows build, target app, phone model, Chrome and Gboard versions. Never record the pairing code or text. Mock results, cross-compilation and CI clipboard checks are separate from physical device testing.

## Setup

- Save your work and back up any clipboard content you need. Test in blank documents using disposable text. In a shell, use harmless text and clear it without executing it.
- Start the Windows amd64 executable as a standard user. Check that the console shows the windows mode.
- Follow the [README](../README.md) to pair the phone over home Wi-Fi or a dedicated Tailscale Serve route. Open the URL in a private tab and verify that the app name is hidden and input is unavailable.

## Checklist

| Result | Area | Steps and expected behavior |
| --- | --- | --- |
| Pending | Stable update | When two stable releases are available, stop Typeport and run the older release from a writable folder with spaces. Run `--update` alone, compare the resulting file hash and `--version` with the latest release, then repeat and confirm no replacement. Restart with the same LAN URL and confirm the original pairing and fingerprint. |
| Pending | Update failures | Try `serve --lan --update`, an offline update and a non-writable folder. Verify nonzero exits, no listener and unchanged executable and pairing. Check recovery instructions if an old exe remains locked. |
| Pending | Windows HTTPS loopback | Run `serve --lan --qr`. Open `https://127.0.0.1:3847/` in Chrome on the PC, verify the local fingerprint and reload. Confirm that the page and its JS and CSS load without an empty response. |
| Pending | Home Wi-Fi | Connect the PC and phone to the same subnet. Start with `serve --lan` without Tailscale Serve. Confirm `0.0.0.0` with `Get-NetTCPConnection -LocalPort 3847 -State Listen`. Choose the LAN URL on the phone's subnet. Compare the certificate SHA-256 fingerprint in Chrome with the PC display. Stop if you cannot verify it. Test pairing, sending and restarting with the same URL. |
| Pending | Android Chrome polling | On the verified LAN URL, leave the connected editor visible for 30 seconds. Check that foreground updates continue and that 0x80090327 appears at most once per address per run. Switch apps on the PC and verify the target changes. |
| Pending | QR codes | Start with `serve --lan --qr` and then test `serve --origin` with `--qr` separately. Scan with the Galaxy camera in both light and dark Windows Terminal themes. Confirm that each decoded URL matches the printed HTTPS address, includes no credentials and still requires normal pairing on a new device. |
| Pending | LAN boundary | Verify that a device on another subnet cannot connect and that the default startup prevents LAN access. |
| Pending | English UI and pairing | Set the phone language to Japanese. Check that all typeport messages on the PC and phone are in English. Enter an incomplete code and check the English error. Pair using all six digits, including any leading zeros. |
| Pending | Notepad | Send a single line containing Japanese text, English and emoji. Verify one insertion at the caret without a trailing Enter or any manual paste action. |
| Pending | Unicode and line breaks | Send several lines of Japanese and English, combining marks, emoji, Markdown and tab-indented code to Notepad. Check for corruption, extra lines and truncation. The previous clipboard contents should remain replaced. |
| Pending | Size limit | Send 16,384 ASCII characters or 4,096 copies of one four-byte emoji. Check the last character. Adding one more should disable both actions. |
| Pending | VS Code | Send a single line to an empty editor. For multiple lines, check that Send is disabled and Copy only works. Repeat in the integrated terminal. |
| Pending | Windows Terminal | Send a harmless line. With Ctrl+V bound to paste, text should appear without executing. A trailing newline or multiple lines should disable Send and keep Copy only available, leaving the prompt unchanged. |
| Pending | Chrome | Send a line to a blank text field. Verify the multiline restriction. Changes between tabs or controls in one window can go undetected. |
| Pending | Focus change | Begin a draft with Notepad active. Switch to a different window and verify that Send requires confirmation. Try sending just as focus changes. Check for rejection and draft retention. Record which window received input if there was a race. |
| Pending | Privilege difference | Focus a blank test editor at a higher integrity level. Typeport should never claim confirmed delivery or request elevation. |
| Pending | Clipboard contention | Hold the clipboard open with a separate test tool. Verify a busy error, no stale paste and draft retention. Release it and retry. Check rejection while holding a modifier key. |
| Pending | History and sync | If Windows history is enabled, check Win+V for unintended retention. Record third-party clipboard manager behavior separately. |
| Pending | Direct and Gboard | Select Direct with a blank terminal prompt. Dictate harmless Japanese fragments with a one-second pause, then pause for three seconds. Check for a single paste and zero pending characters. Continue without tapping the Gboard microphone again. Verify only the appended text arrives, with no added separators or Enter. Check the caret, retained text and 2.5-second countdown in both themes. Edit sent text and check that Direct stops without resending. |
| Pending | Direct interruption | Change foreground window, paste on the phone, switch tabs, lock the phone and interrupt Wi-Fi during separate countdowns. Verify Manual, retained drafts and no automatic resend. Check the PC after any in-flight request. |
| Pending | Galaxy and Gboard | In Manual, dictate in portrait mode, edit the result and finish composition. Verify that composition and the return key never send text. Check button visibility with the keyboard open, focus after sending, repeated taps and both color schemes. |
| Pending | Connection loss | Disconnect while drafting. Check that the draft survives and reconnection does not trigger a send. Inspect the PC before retrying an uncertain request. |
| Pending | Authentication and shutdown | Stop with Ctrl+C and restart. Verify the saved pairing. Pair a different browser and check that the first loses access. Stop and run `typeport.exe revoke`, then verify that pairing is required on the next start. |

## Linux desktop (X11 and Wayland) manual checks

Mock results, cross-compilation and CI `xvfb-run` tests are separate from physical Linux desktop verification. Record the date, executable version and SHA-256, Linux distribution, desktop environment, display server (X11 or Wayland compositor), target app, phone model, Chrome and Gboard versions. Never record pairing codes or text.

| Result | Area | Steps and expected behavior |
| --- | --- | --- |
| Pending | Linux X11 startup & pairing | Run `./typeport serve --lan --qr` in an interactive terminal on an X11 desktop. Confirm mode `linux`, scan QR from phone, verify TLS 1.3 SHA-256 fingerprint, and pair. Verify redirecting stdout (`./typeport serve --pair > /tmp/out`) still prints the 6-digit code only to `/dev/tty` and not to the redirected file. |
| Pending | Linux X11 editor & multiline | Focus a blank `gedit`, `gnome-text-editor`, `kwrite` or `mousepad` window. Send single-line and multiline Japanese/English/emoji text with Manual and verify insertion without trailing Enter. Test Direct 2.5s auto-send with Gboard. |
| Pending | Linux X11 terminals, VS Code & browsers | Focus a Linux terminal (`gnome-terminal`, `kitty`, `alacritty`, `konsole`), VS Code, Kate and Firefox/Chrome. Confirm multiline **Send** is disabled while **Copy only** works. Confirm single-line **Send** dispatches `Ctrl+V` (and **Copy only** + manual `Ctrl+Shift+V` works in terminals). |
| Pending | Linux X11 safety guards | Hold Shift/Ctrl/Alt/Super on the PC while tapping Send and verify `modifiers` rejection. Switch focus while drafting and verify target confirmation is required. Copy something else on the PC during a race and verify clipboard change handling. Verify `Copy only` text stays pasteable while Typeport runs and clears on `Ctrl+C`. |
| Pending | Wayland Copy-only (KDE / Sway / Hyprland) | Start `./typeport serve --lan` in a Wayland session with `ext-data-control-v1` or `zwlr-data-control-manager-v1` (even when `DISPLAY` is also set for XWayland). Confirm console prints `Wayland session: Copy only mode (paste disabled).`, mobile UI shows `Copy only mode` with Send/Direct disabled, and **Copy only** pastes cleanly into native Wayland apps. |
| Pending | GNOME Wayland rejection | Start `./typeport serve` in a GNOME Wayland session. Confirm Typeport exits nonzero immediately with the clear data-control error and never silently falls back to XWayland. |
| Pending | Linux `--update` & `revoke` | On a writable path with spaces, run `./typeport --update` between two stable releases, verify SHA-256, executable bit (`+x`), `--version`, and preserved `~/.config/typeport/linux.device` and LAN PEM. Run `./typeport revoke` and confirm pairing is required on restart. |

Clear the test clipboard contents and remove any dedicated test Serve route. Verify the resulting configuration.
