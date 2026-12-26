# Security Policy — KansoCast

## Protections Built Into KansoCast (v2.3+)

1. **Secrets Encrypted at Rest (Windows DPAPI & macOS Keychain)**
   - On Windows, streaming keys stored inside `%APPDATA%\KansoCast\profile.json` and named profiles are encrypted with Windows DPAPI (`CryptProtectData` with `CRYPTPROTECT_UI_FORBIDDEN`) under prefix `dpapi:v1:`.
   - On macOS, streaming keys are stored in the native **macOS Keychain** (`security-framework`) rather than plaintext profile files.
   - Exporting `.kansobackup` preset archives or diagnostic `.zip` bundles automatically strips all stream keys, scrubs sensitive URL query parameters (`key`, `api_key`, `token`, `passphrase`, `streamid`), and skips `.key`/`.pem`/`.pfx`/`.p12`/`secrets.json`/`credentials.json`.

2. **Authenticated Companion Endpoints, Stealth & Audio Isolation**
   - **Extended Stream Deck** (`stream_deck`) and **Mobile Webcam & Cast Device** (`cast_device`) generate per-session 16-character random pairing tokens (`?token=...` or `X-Kanso-Token` / `Bearer` headers), automatically embedded into QR and USB pairing URLs. Unauthenticated HTTP/WebSocket requests receive `401 Unauthorized`. Enabling Wireless Wi-Fi Mobile Webcam or Stream Deck binds a local LAN HTTP/WS listener (triggering a standard Windows Defender Firewall prompt on first enable), whereas Wired USB `adb reverse` (`127.0.0.1`) remains strictly loopback-only.
   - **Multi-Guest Collab** (`guest_collab`) validates a 12-character room token (`room=...`) on both HTTP invite pages and WebSocket uploads.
   - **Zero-Driver MJPEG Virtual Camera** (`virtual_camera`) binds strictly to loopback (`127.0.0.1`) so LAN peers cannot read desktop capture frames.
   - **Kanso Island Stream-Safe Stealth & Local Mic Loopback Isolation:** When stealth mode is enabled, the floating Kanso Island window sets OS display-capture exclusion (`SetWindowDisplayAffinity(WDA_EXCLUDEFROMCAPTURE)` on Windows, `NSWindowSharingNone` on macOS) so overlays stay hidden from viewers; the beginner **4-second Mic Loopback Test** plays strictly to the local monitor output and never leaks into broadcast/recording tracks (`tracks[0..6]`).

3. **Process & Log Redaction**
   - `encoder-output` (`redact_sensitive_urls`) sanitizes FFmpeg stderr output before logging or surfacing error banners so RTMP/RTMPS keys and SRT passphrases do not leak into support screenshots or logs.

4. **Plugin Isolation & Supply-Chain Hardening**
   - WebAssembly (`.wat`/`.wasm`) plugins execute inside a fuel-metered `wasmi` sandbox (`MAX_WASM_FUEL`), preventing infinite loops from freezing broadcasts.
   - Plugin HTTP/WebSocket access denies requests by default unless explicitly approved per domain/pattern by the creator.
   - `.kansoplugin` and `.kansobackup` archives verify paths against Zip-Slip traversal before writing to disk; plugin packages support SHA-256 verification.
   - Release update checks require `https://` URLs for both the update feed and download target (`127.0.0.1`/`localhost` allowed only during local tests).

## Code Signing & Privacy Policy

- **Free Open-Source Code Signing:** Provided via [SignPath Foundation](https://signpath.org/) / [SignPath.io](https://about.signpath.io/) for official GitHub Actions release builds — see [CODE_SIGNING_POLICY.md](CODE_SIGNING_POLICY.md) for signing scope, provenance guarantees, and KansoCast's zero-telemetry privacy commitment.

## Reporting a Vulnerability

Please open a private security advisory on the official KansoCast repository instead of posting unredacted keys, crash dumps, or exploit payloads publicly.
