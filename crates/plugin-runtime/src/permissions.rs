use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

use core_types::PendingPermissionPrompt;
use serde::{Deserialize, Serialize};

const PERMS_FILE_NAME: &str = "permissions.json";

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct PersistedPermissions {
    granted: HashMap<String, Vec<String>>,
    denied: HashMap<String, Vec<String>>,
}

/// Persisted permission ledger enforcing explicit creator consent before a plugin opens HTTP/WebSocket sockets.
pub struct PermissionStore {
    file_path: PathBuf,
    granted: HashMap<String, HashSet<String>>,
    denied: HashMap<String, HashSet<String>>,
    pending: Vec<PendingPermissionPrompt>,
}

impl PermissionStore {
    pub fn load(plugins_dir: &Path) -> Self {
        let file_path = plugins_dir.join(PERMS_FILE_NAME);
        let raw: PersistedPermissions = fs::read_to_string(&file_path)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default();

        let granted = raw
            .granted
            .into_iter()
            .map(|(k, v)| (k, v.into_iter().collect()))
            .collect();
        let denied = raw
            .denied
            .into_iter()
            .map(|(k, v)| (k, v.into_iter().collect()))
            .collect();

        Self {
            file_path,
            granted,
            denied,
            pending: Vec::new(),
        }
    }

    pub fn reload_dir(&mut self, plugins_dir: &Path) {
        *self = Self::load(plugins_dir);
    }

    /// Checks whether `url` is allowed for `plugin_id` given its declared `manifest_perms`.
    /// Returns `Ok(())` if approved, or `Err(reason)` (`"PERMISSION_PENDING"` when waiting on user prompt).
    pub fn check_or_request(
        &mut self,
        plugin_id: &str,
        plugin_name: &str,
        manifest_perms: &[String],
        url: &str,
    ) -> Result<(), String> {
        let Some(matched_perm) = manifest_perms
            .iter()
            .find(|p| permission_matches(p, url))
            .cloned()
        else {
            return Err(format!("PERMISSION_UNDECLARED:{url}"));
        };

        if self
            .denied
            .get(plugin_id)
            .is_some_and(|set| set.contains(&matched_perm))
        {
            return Err(format!("PERMISSION_DENIED:{matched_perm}"));
        }

        if self
            .granted
            .get(plugin_id)
            .is_some_and(|set| set.contains(&matched_perm))
        {
            return Ok(());
        }

        if !self
            .pending
            .iter()
            .any(|p| p.plugin_id == plugin_id && p.permission == matched_perm)
        {
            self.pending.push(PendingPermissionPrompt {
                plugin_id: plugin_id.to_string(),
                plugin_name: plugin_name.to_string(),
                permission: matched_perm,
            });
        }
        Err("PERMISSION_PENDING".to_string())
    }

    pub fn pending_prompts(&self) -> Vec<PendingPermissionPrompt> {
        self.pending.clone()
    }

    pub fn respond(&mut self, plugin_id: &str, permission: &str, allow: bool) {
        self.pending
            .retain(|p| !(p.plugin_id == plugin_id && p.permission == permission));

        if allow {
            self.denied
                .entry(plugin_id.to_string())
                .or_default()
                .remove(permission);
            self.granted
                .entry(plugin_id.to_string())
                .or_default()
                .insert(permission.to_string());
        } else {
            self.granted
                .entry(plugin_id.to_string())
                .or_default()
                .remove(permission);
            self.denied
                .entry(plugin_id.to_string())
                .or_default()
                .insert(permission.to_string());
        }

        self.save();
    }

    fn save(&self) {
        if let Some(parent) = self.file_path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let persisted = PersistedPermissions {
            granted: self
                .granted
                .iter()
                .map(|(k, v)| (k.clone(), v.iter().cloned().collect()))
                .collect(),
            denied: self
                .denied
                .iter()
                .map(|(k, v)| (k.clone(), v.iter().cloned().collect()))
                .collect(),
        };
        if let Ok(json) = serde_json::to_string_pretty(&persisted) {
            let _ = fs::write(&self.file_path, json);
        }
    }
}

/// Validates wildcard/prefix matches like `net:https://www.googleapis.com/*` or `net:http://127.0.0.1:*`.
pub fn permission_matches(pattern: &str, requested_url: &str) -> bool {
    let Some(scope) = pattern.strip_prefix("net:") else {
        return false;
    };
    let clean_url = requested_url.trim();
    if scope == "*" {
        return clean_url.starts_with("http://")
            || clean_url.starts_with("https://")
            || clean_url.starts_with("ws://")
            || clean_url.starts_with("wss://");
    }
    if let Some(prefix) = scope.strip_suffix('*') {
        clean_url.starts_with(prefix)
    } else {
        clean_url == scope || clean_url.starts_with(&format!("{scope}/"))
    }
}
