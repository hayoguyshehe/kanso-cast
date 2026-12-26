# Code Signing & Privacy Policy — KansoCast

## Free Open-Source Code Signing Acknowledgment

Free code signing provided by [SignPath.io](https://about.signpath.io/), certificate by [SignPath Foundation](https://signpath.org/).

## Signing Scope (Own Binaries Only)

- Only **KansoCast** first-party executables and installers built directly by GitHub Actions workflows in the public repository [`hayoguyshehe/kanso-cast`](https://github.com/hayoguyshehe/kanso-cast) are eligible for signing:
  - `kansocast.exe`
  - `KansoCast-v*-win64-setup.exe`
- Third-party tools bundled at packaging time (such as the unmodified upstream `ffmpeg.exe` runtime) and local developer builds are **excluded** and will never be submitted to or signed with the SignPath Foundation certificate.
- Every release build produces `SHA256SUMS.txt` alongside the portable archive and Windows installer so users can independently verify artifact integrity.

## Build Provenance & Team Governance

- **Repository Ownership & Maintainership:** Maintained publicly at [`hayoguyshehe/kanso-cast`](https://github.com/hayoguyshehe/kanso-cast).
- **Roles:**
  - **Maintainer / Committer / Reviewer / Approver:** `@hayoguyshehe` (two-factor authentication / MFA enabled on both GitHub and SignPath).
- **CI/CD Provenance:** Official signed release builds are produced exclusively inside GitHub-hosted Windows runners (`windows-latest`) via [`.github/workflows/release.yml`](.github/workflows/release.yml) from release tags (`v*`) after running `cargo test --workspace`.
- **External Contributions:** All external Pull Requests require maintainer code review and passing GitHub Actions CI checks before merging into `main` or release tags.

## Privacy Policy

- **Zero Telemetry & Zero Analytics:** KansoCast collects **no telemetry, no usage tracking, no ads, and no automatic background crash uploads**.
- **Local-First Secrets & Configuration:** Stream keys and service tokens are stored exclusively on the user's machine and encrypted at rest using Windows DPAPI (`CryptProtectData`) on Windows and **macOS Keychain** (`security-framework`) on macOS. Diagnostic exports and `.kansobackup` preset backups automatically redact sensitive credentials.
- **Explicit Network Activity Only:** Network connections are made only when explicitly configured or triggered by the user (live streaming RTMP/RTMPS/SRT ingest, user-enabled companion modules such as Live Chat / Cast / Stream Deck on local LAN with per-session tokens, BYOK AI requests, or user-initiated HTTPS release update checks).

## Open-Source & Malware-Free Compliance

- KansoCast is **100% Pure Rust** under the OSI-approved **MIT License** ([`LICENSE`](LICENSE)), without commercial dual-licensing, proprietary blobs, adware, or potentially unwanted programs (PUPs).
