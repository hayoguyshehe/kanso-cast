use std::time::Duration;

use serde::Deserialize;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UpdateStatus {
    Idle,
    Checking,
    UpToDate(String),
    UpdateAvailable {
        version: String,
        download_url: String,
        sha256: Option<String>,
        notes: String,
    },
    Error(String),
}

#[derive(Debug, Deserialize)]
struct ReleaseManifestPayload {
    version: Option<String>,
    tag_name: Option<String>,
    download_url: Option<String>,
    html_url: Option<String>,
    sha256: Option<String>,
    notes: Option<String>,
    body: Option<String>,
}

pub fn parse_semver_tuple(raw: &str) -> Option<(u32, u32, u32)> {
    let trimmed = raw.trim().trim_start_matches(['v', 'V']);
    let main_part = trimmed.split(['-', '+']).next()?;
    let mut parts = main_part.split('.');
    let major: u32 = parts.next()?.parse().ok()?;
    let minor: u32 = parts.next().unwrap_or("0").parse().ok()?;
    let patch: u32 = parts.next().unwrap_or("0").parse().ok()?;
    Some((major, minor, patch))
}

/// Ensures update feeds and installer downloads use HTTPS (loopback HTTP allowed only for local tests).
pub fn is_allowed_update_url(url: &str) -> bool {
    let u = url.trim();
    let low = u.to_ascii_lowercase();
    low.starts_with("https://")
        || low.starts_with("http://127.0.0.1:")
        || low.starts_with("http://127.0.0.1/")
        || low.starts_with("http://localhost:")
        || low.starts_with("http://localhost/")
}

/// Constant-time comparison of expected vs actual lowercase SHA-256 hex digests.
pub fn verify_sha256_hex(expected: &str, actual: &str) -> bool {
    let e = expected.trim().to_ascii_lowercase();
    let a = actual.trim().to_ascii_lowercase();
    if e.len() != 64 || a.len() != 64 {
        return false;
    }
    let mut diff = 0u8;
    for (&eb, &ab) in e.as_bytes().iter().zip(a.as_bytes().iter()) {
        diff |= eb ^ ab;
    }
    diff == 0
}

/// Checks either a GitHub Releases JSON endpoint or custom KansoCast release JSON feed over HTTPS.
pub fn check_for_updates(feed_url: &str, current_version: &str) -> UpdateStatus {
    if !is_allowed_update_url(feed_url) {
        return UpdateStatus::Error(
            "Blocked insecure update feed URL (HTTPS required)".to_string(),
        );
    }
    let config = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(5)))
        .build();
    let agent: ureq::Agent = config.into();

    let body = match agent
        .get(feed_url)
        .header("User-Agent", "KansoCast-Updater/1.0")
        .call()
    {
        Ok(mut resp) => match resp.body_mut().read_to_string() {
            Ok(s) => s,
            Err(e) => return UpdateStatus::Error(format!("Failed reading update manifest: {e}")),
        },
        Err(e) => return UpdateStatus::Error(format!("Update check unreachable: {e}")),
    };

    evaluate_manifest_json(&body, current_version)
}

pub fn evaluate_manifest_json(json_str: &str, current_version: &str) -> UpdateStatus {
    let payload: ReleaseManifestPayload = match serde_json::from_str(json_str) {
        Ok(p) => p,
        Err(e) => return UpdateStatus::Error(format!("Invalid release manifest JSON: {e}")),
    };

    let raw_ver = payload
        .version
        .or(payload.tag_name)
        .unwrap_or_else(|| current_version.to_string());

    let Some(remote_tuple) = parse_semver_tuple(&raw_ver) else {
        return UpdateStatus::Error(format!("Unparseable remote version: {raw_ver}"));
    };
    let local_tuple = parse_semver_tuple(current_version).unwrap_or((1, 0, 0));

    if remote_tuple > local_tuple {
        let dl_url = payload
            .download_url
            .or(payload.html_url)
            .unwrap_or_default();
        if !dl_url.is_empty() && !is_allowed_update_url(&dl_url) {
            return UpdateStatus::Error(
                "Blocked insecure update download URL (HTTPS required)".to_string(),
            );
        }
        UpdateStatus::UpdateAvailable {
            version: raw_ver,
            download_url: dl_url,
            sha256: payload.sha256,
            notes: payload.notes.or(payload.body).unwrap_or_default(),
        }
    } else {
        UpdateStatus::UpToDate(current_version.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::thread;

    #[test]
    fn checks_local_update_feed_for_uptodate_and_available() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();

        thread::spawn(move || {
            let responses = [
                r#"{"version":"1.0.0","download_url":"https://example.com/v1.zip","notes":"Initial"}"#,
                r#"{"tag_name":"v1.2.0","html_url":"https://example.com/v1.2.zip","sha256":"abc123","body":"Zero-copy boost"}"#,
            ];
            for body in responses {
                if let Ok((mut stream, _)) = listener.accept() {
                    let mut buf = [0u8; 512];
                    let _ = stream.read(&mut buf);
                    let resp = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                        body.len(),
                        body
                    );
                    let _ = stream.write_all(resp.as_bytes());
                }
            }
        });

        let url = format!("http://127.0.0.1:{port}/latest.json");
        let st1 = check_for_updates(&url, "1.0.0");
        assert_eq!(st1, UpdateStatus::UpToDate("1.0.0".to_string()));

        let st2 = check_for_updates(&url, "1.0.0");
        assert!(matches!(
            st2,
            UpdateStatus::UpdateAvailable {
                ref version,
                sha256: Some(_),
                ..
            } if version == "v1.2.0"
        ));

        // Remote plain HTTP feeds and download URLs must be rejected
        let insecure_feed = check_for_updates("http://evil.example.com/latest.json", "1.0.0");
        assert!(matches!(insecure_feed, UpdateStatus::Error(ref msg) if msg.contains("HTTPS required")));
        let insecure_dl = evaluate_manifest_json(
            r#"{"version":"2.3.0","download_url":"http://evil.example.com/setup.exe"}"#,
            "1.0.0",
        );
        assert!(matches!(insecure_dl, UpdateStatus::Error(ref msg) if msg.contains("HTTPS required")));

        let h = "a".repeat(64);
        assert!(verify_sha256_hex(&h.to_uppercase(), &h));
        assert!(!verify_sha256_hex(&h, &"b".repeat(64)));
        assert!(!verify_sha256_hex("short", "short"));
    }
}
