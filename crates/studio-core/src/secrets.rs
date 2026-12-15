use base64::Engine;
use base64::engine::general_purpose::STANDARD as B64;
use core_types::StudioProfile;
use tracing::warn;

pub const DPAPI_PREFIX: &str = "dpapi:v1:";
pub const KEYCHAIN_PREFIX: &str = "keychain:v1:";
#[cfg(target_os = "macos")]
const KEYCHAIN_SERVICE: &str = "dev.kansocast.studio";

/// Encrypts a secret string at rest using Windows DPAPI (`CryptProtectData`) or macOS Keychain.
/// Returns plaintext unchanged if empty, already protected, or on Linux Phase 4 fallback.
pub fn protect_secret(plaintext: &str) -> String {
    if plaintext.is_empty()
        || plaintext.starts_with(DPAPI_PREFIX)
        || plaintext.starts_with(KEYCHAIN_PREFIX)
    {
        return plaintext.to_string();
    }
    #[cfg(target_os = "windows")]
    {
        match dpapi_protect(plaintext.as_bytes()) {
            Ok(cipher) => format!("{DPAPI_PREFIX}{}", B64.encode(cipher)),
            Err(err) => {
                warn!("DPAPI CryptProtectData unavailable ({err}); storing secret unencrypted");
                plaintext.to_string()
            }
        }
    }
    #[cfg(target_os = "macos")]
    {
        match keychain_protect(plaintext) {
            Ok(account) => format!("{KEYCHAIN_PREFIX}{account}"),
            Err(err) => {
                warn!("macOS Keychain unavailable ({err}); storing secret unencrypted");
                plaintext.to_string()
            }
        }
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        plaintext.to_string()
    }
}

/// Decrypts a DPAPI- or Keychain-protected secret string. Plaintext values without a protected
/// prefix are returned verbatim to preserve backward compatibility with existing profiles.
pub fn unprotect_secret(stored: &str) -> String {
    if let Some(account) = stored.strip_prefix(KEYCHAIN_PREFIX) {
        #[cfg(target_os = "macos")]
        {
            return match keychain_unprotect(account.trim()) {
                Ok(plain) => plain,
                Err(err) => {
                    warn!("Failed to read secret from macOS Keychain: {err}");
                    String::new()
                }
            };
        }
        #[cfg(not(target_os = "macos"))]
        {
            let _ = account;
            warn!("Cannot read macOS Keychain secret on non-macOS host");
            return String::new();
        }
    }
    let Some(b64_payload) = stored.strip_prefix(DPAPI_PREFIX) else {
        return stored.to_string();
    };
    let Ok(cipher) = B64.decode(b64_payload.trim()) else {
        warn!("Corrupt base64 payload for DPAPI secret");
        return String::new();
    };
    #[cfg(target_os = "windows")]
    {
        match dpapi_unprotect(&cipher) {
            Ok(plain) => String::from_utf8(plain).unwrap_or_default(),
            Err(err) => {
                warn!("Failed to unprotect DPAPI secret: {err}");
                String::new()
            }
        }
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = cipher;
        warn!("Cannot decrypt Windows DPAPI secret on non-Windows host");
        String::new()
    }
}

/// Encrypts all secret credentials inside a profile before writing JSON to disk.
pub fn protect_profile_secrets(profile: &mut StudioProfile) {
    for target in &mut profile.stream.targets {
        target.stream_key = protect_secret(&target.stream_key);
    }
}

/// Decrypts all secret credentials inside a profile after loading JSON from disk.
pub fn unprotect_profile_secrets(profile: &mut StudioProfile) {
    for target in &mut profile.stream.targets {
        target.stream_key = unprotect_secret(&target.stream_key);
    }
}

/// Strips stream keys and sensitive URL parameters before exporting backups or diagnostics.
pub fn redact_profile_secrets(profile: &mut StudioProfile) {
    for target in &mut profile.stream.targets {
        target.stream_key.clear();
        target.ingest_url = redact_url_secrets(&target.ingest_url);
    }
}

/// Parses raw profile JSON, scrubs secrets/tokens, and returns redacted pretty JSON bytes.
pub fn redact_profile_json_bytes(raw: &[u8]) -> Vec<u8> {
    if let Ok(mut profile) = serde_json::from_slice::<StudioProfile>(raw) {
        redact_profile_secrets(&mut profile);
        if let Ok(clean) = serde_json::to_vec_pretty(&profile) {
            return clean;
        }
    }
    b"{\n  \"redacted\": true\n}\n".to_vec()
}

/// Masks sensitive query parameters and trailing RTMP stream-key path segments in a URL.
pub fn redact_url_secrets(raw_url: &str) -> String {
    let trimmed = raw_url.trim();
    if trimmed.is_empty() {
        return String::new();
    }

    let (base_and_path, query_opt) = match trimmed.split_once('?') {
        Some((l, r)) => (l, Some(r)),
        None => (trimmed, None),
    };

    let clean_path = redact_rtmp_path_key(base_and_path);
    let Some(query) = query_opt else {
        return clean_path;
    };

    let sanitized_params: Vec<String> = query
        .split('&')
        .map(|pair| {
            if let Some((k, v)) = pair.split_once('=') {
                let k_low = k.trim().to_ascii_lowercase();
                if !v.is_empty()
                    && matches!(
                        k_low.as_str(),
                        "key" | "api_key" | "token" | "passphrase" | "secret" | "streamid" | "auth"
                    )
                {
                    format!("{k}=[REDACTED]")
                } else {
                    pair.to_string()
                }
            } else {
                pair.to_string()
            }
        })
        .collect();

    format!("{clean_path}?{}", sanitized_params.join("&"))
}

fn redact_rtmp_path_key(base_and_path: &str) -> String {
    let lower = base_and_path.to_ascii_lowercase();
    let Some(scheme_pos) = lower
        .strip_prefix("rtmp://")
        .or_else(|| lower.strip_prefix("rtmps://"))
        .map(|_| lower.find("://").unwrap() + 3)
    else {
        return base_and_path.to_string();
    };

    let rest = &base_and_path[scheme_pos..];
    let Some(first_slash) = rest.find('/') else {
        return base_and_path.to_string();
    };
    let path_after_host = &rest[first_slash + 1..];
    let Some(second_slash) = path_after_host.find('/') else {
        return base_and_path.to_string();
    };
    let tail = &path_after_host[second_slash + 1..];
    if tail.is_empty() {
        return base_and_path.to_string();
    }
    let prefix = &base_and_path[..scheme_pos + first_slash + 1 + second_slash + 1];
    format!("{prefix}[REDACTED]")
}

#[cfg(target_os = "windows")]
fn dpapi_protect(plain: &[u8]) -> Result<Vec<u8>, String> {
    use windows::Win32::Foundation::{HLOCAL, LocalFree};
    use windows::Win32::Security::Cryptography::{
        CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptProtectData,
    };

    let in_blob = CRYPT_INTEGER_BLOB {
        cbData: u32::try_from(plain.len()).map_err(|e| e.to_string())?,
        pbData: plain.as_ptr() as *mut u8,
    };
    let mut out_blob = CRYPT_INTEGER_BLOB::default();
    unsafe {
        CryptProtectData(
            &in_blob,
            windows::core::PCWSTR::null(),
            None,
            None,
            None,
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut out_blob,
        )
        .map_err(|e| e.to_string())?;
        let slice = std::slice::from_raw_parts(out_blob.pbData, out_blob.cbData as usize);
        let vec = slice.to_vec();
        let _ = LocalFree(HLOCAL(out_blob.pbData.cast()));
        Ok(vec)
    }
}

#[cfg(target_os = "windows")]
fn dpapi_unprotect(cipher: &[u8]) -> Result<Vec<u8>, String> {
    use windows::Win32::Foundation::{HLOCAL, LocalFree};
    use windows::Win32::Security::Cryptography::{
        CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptUnprotectData,
    };

    let in_blob = CRYPT_INTEGER_BLOB {
        cbData: u32::try_from(cipher.len()).map_err(|e| e.to_string())?,
        pbData: cipher.as_ptr() as *mut u8,
    };
    let mut out_blob = CRYPT_INTEGER_BLOB::default();
    unsafe {
        CryptUnprotectData(
            &in_blob,
            None,
            None,
            None,
            None,
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut out_blob,
        )
        .map_err(|e| e.to_string())?;
        let slice = std::slice::from_raw_parts(out_blob.pbData, out_blob.cbData as usize);
        let vec = slice.to_vec();
        let _ = LocalFree(HLOCAL(out_blob.pbData.cast()));
        Ok(vec)
    }
}

#[cfg(target_os = "macos")]
fn keychain_account_for(plaintext: &str) -> String {
    use sha2::{Digest, Sha256};

    let digest = Sha256::digest(plaintext.as_bytes());
    let mut hex = String::with_capacity(19);
    hex.push_str("kc-");
    for byte in &digest[..8] {
        use std::fmt::Write as _;
        let _ = write!(&mut hex, "{byte:02x}");
    }
    hex
}

#[cfg(target_os = "macos")]
fn keychain_protect(plaintext: &str) -> Result<String, String> {
    let account = keychain_account_for(plaintext);
    security_framework::passwords::set_generic_password(
        KEYCHAIN_SERVICE,
        &account,
        plaintext.as_bytes(),
    )
    .map_err(|e| e.to_string())?;
    Ok(account)
}

#[cfg(target_os = "macos")]
fn keychain_unprotect(account: &str) -> Result<String, String> {
    if account.is_empty() {
        return Err("empty Keychain account reference".to_string());
    }
    let bytes = security_framework::passwords::get_generic_password(KEYCHAIN_SERVICE, account)
        .map_err(|e| e.to_string())?;
    String::from_utf8(bytes).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dpapi_round_trip_and_legacy_plaintext_passthrough() {
        let secret = "live_987654321_secretStreamKey";
        let encrypted = protect_secret(secret);
        #[cfg(target_os = "windows")]
        {
            assert!(encrypted.starts_with(DPAPI_PREFIX));
            assert!(!encrypted.contains(secret));
        }
        #[cfg(target_os = "macos")]
        {
            if let Some(account) = encrypted.strip_prefix(KEYCHAIN_PREFIX) {
                assert!(!encrypted.contains(secret));
                assert_eq!(unprotect_secret(&encrypted), secret);
                let _ = security_framework::passwords::delete_generic_password(
                    KEYCHAIN_SERVICE,
                    account,
                );
                return;
            }
        }
        assert_eq!(unprotect_secret(&encrypted), secret);

        #[cfg(not(target_os = "macos"))]
        assert_eq!(unprotect_secret("keychain:v1:kc-deadbeef"), "");

        // Legacy plaintext profiles load seamlessly
        assert_eq!(unprotect_secret("legacy-plain-key"), "legacy-plain-key");
        assert_eq!(protect_secret(""), "");
    }

    #[test]
    fn redact_profile_json_strips_stream_keys_and_query_params() {
        let mut prof = core_types::StudioProfile {
            version: 3,
            scenes: core_types::default_scenes(),
            active_scene_id: "gaming-main".into(),
            transition: core_types::TransitionConfig::default(),
            config: core_types::RecordingConfig::default(),
            stream: core_types::StreamConfig::default(),
            replay: core_types::ReplayBufferConfig::default(),
            channel_dsp: Default::default(),
            hotkeys: core_types::HotkeyConfig::default(),
            theme_name: "Obsidian Craft (Craft)".into(),
            onboarding_completed: true,
            installed_modules: vec![],
            master_bus: core_types::MasterBusConfig::default(),
        };
        prof.stream.targets[0].stream_key = "SUPER_SECRET_STREAM_KEY".into();
        prof.stream.targets[0].ingest_url =
            "rtmp://a.rtmp.youtube.com/live2/EMBEDDED_KEY?token=TOPSECRET".into();

        let raw = serde_json::to_vec(&prof).unwrap();
        let clean = redact_profile_json_bytes(&raw);
        let clean_str = String::from_utf8(clean).unwrap();

        assert!(!clean_str.contains("SUPER_SECRET_STREAM_KEY"));
        assert!(!clean_str.contains("EMBEDDED_KEY"));
        assert!(!clean_str.contains("TOPSECRET"));
        assert!(clean_str.contains("rtmp://a.rtmp.youtube.com/live2/[REDACTED]?token=[REDACTED]"));
    }
}
