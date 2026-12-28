use std::collections::BTreeMap;
use std::path::Path;

use anyhow::Result;
use gpui::SharedString;
use kanso_modules::{
    LocalePackDescriptor, LocalePackManager, builtin_en_pack, builtin_id_pack,
};

#[derive(Clone, Debug)]
pub struct I18nState {
    pub active_code: String,
    active_strings: BTreeMap<String, String>,
    manager: LocalePackManager,
    pub downloading_code: Option<String>,
}

impl I18nState {
    pub fn new(saved_code: &str) -> Self {
        Self::with_manager(LocalePackManager::open_default(), saved_code)
    }

    pub fn with_manager(manager: LocalePackManager, saved_code: &str) -> Self {
        let code = saved_code.trim();
        if manager.is_ready_to_use(code) {
            if let Ok(strings) = manager.load_strings(code) {
                return Self {
                    active_code: code.to_string(),
                    active_strings: strings,
                    manager,
                    downloading_code: None,
                };
            }
        }
        let fallback_strings = manager
            .load_strings("id")
            .unwrap_or_else(|_| builtin_id_pack().strings.clone());
        Self {
            active_code: "id".to_string(),
            active_strings: fallback_strings,
            manager,
            downloading_code: None,
        }
    }

    pub fn tr(&self, key: &str) -> String {
        if let Some(val) = self.active_strings.get(key) {
            return val.clone();
        }
        if let Some(val) = builtin_en_pack().strings.get(key) {
            return val.clone();
        }
        if let Some(val) = builtin_id_pack().strings.get(key) {
            return val.clone();
        }
        key.to_string()
    }

    pub fn tr_fmt(&self, key: &str, vars: &[(&str, &str)]) -> String {
        let mut out = self.tr(key);
        for (name, val) in vars {
            let needle = format!("{{{name}}}");
            out = out.replace(&needle, val);
        }
        out
    }

    pub fn short_badge(&self) -> String {
        match self.active_code.as_str() {
            "id" => "ID".to_string(),
            "en" => "EN".to_string(),
            "ja" => "JA".to_string(),
            "es" => "ES".to_string(),
            "pt-BR" => "PT".to_string(),
            "ko" => "KO".to_string(),
            "zh-Hans" => "ZH".to_string(),
            "fr" => "FR".to_string(),
            other => {
                let tag: String = other
                    .chars()
                    .take_while(|c| c.is_ascii_alphanumeric())
                    .take(2)
                    .collect();
                if tag.is_empty() {
                    "ID".to_string()
                } else {
                    tag.to_ascii_uppercase()
                }
            }
        }
    }

    pub fn list_packs(&self) -> Vec<LocalePackDescriptor> {
        self.manager.list_packs()
    }

    pub fn root_dir(&self) -> &Path {
        self.manager.root_dir()
    }

    pub fn activate(&mut self, code: &str) -> Result<()> {
        let strings = self.manager.load_strings(code)?;
        self.active_code = code.to_string();
        self.active_strings = strings;
        Ok(())
    }

    pub fn delete_pack(&mut self, code: &str) -> Result<bool> {
        self.manager.delete_pack(code)?;
        if self.active_code == code {
            let fallback = self
                .manager
                .load_strings("id")
                .unwrap_or_else(|_| builtin_id_pack().strings.clone());
            self.active_code = "id".to_string();
            self.active_strings = fallback;
            Ok(true)
        } else {
            Ok(false)
        }
    }

    pub fn ui_font(&self, base_font: &SharedString) -> SharedString {
        font_family_for_locale(&self.active_code, base_font)
    }
}

/// Routes CJK scripts (`ja`, `ko`, `zh-Hans`) to native OS sans-serif CJK fonts so glyphs
/// never degrade into missing-glyph tofu boxes (`□□□`).
pub fn font_family_for_locale(code: &str, base_font: &SharedString) -> SharedString {
    #[cfg(windows)]
    {
        match code {
            "ja" => SharedString::from("Yu Gothic UI"),
            "ko" => SharedString::from("Malgun Gothic"),
            "zh-Hans" | "zh-Hant" => SharedString::from("Microsoft YaHei UI"),
            _ => base_font.clone(),
        }
    }
    #[cfg(target_os = "macos")]
    {
        match code {
            "ja" => SharedString::from("Hiragino Sans"),
            "ko" => SharedString::from("Apple SD Gothic Neo"),
            "zh-Hans" | "zh-Hant" => SharedString::from("PingFang SC"),
            _ => base_font.clone(),
        }
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        let _ = code;
        base_font.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn enforces_download_before_use_and_fallback_chain() {
        let dir = std::env::temp_dir().join("kanso_gpui_i18n_test");
        let _ = fs::remove_dir_all(&dir);
        let mgr = LocalePackManager::open_at(dir.clone());

        // Attempting to boot with an undownloaded language falls back safely to 'id'
        let mut st = I18nState::with_manager(mgr.clone(), "ja");
        assert_eq!(st.active_code, "id");
        assert_eq!(st.tr("deck.scenes"), "Adegan");

        // Activating 'ja' fails before download
        assert!(st.activate("ja").is_err());

        // Activating built-in 'en' succeeds offline
        st.activate("en").unwrap();
        assert_eq!(st.active_code, "en");
        assert_eq!(st.tr("deck.scenes"), "Scenes");
        assert_eq!(st.short_badge(), "EN");

        // Missing key returns the key itself instead of blank text
        assert_eq!(st.tr("nonexistent.key"), "nonexistent.key");

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn cjk_font_routing_covers_ja_ko_zh() {
        let base = SharedString::from("Segoe UI");
        let ja = font_family_for_locale("ja", &base);
        let ko = font_family_for_locale("ko", &base);
        let zh = font_family_for_locale("zh-Hans", &base);
        let es = font_family_for_locale("es", &base);
        assert_eq!(es.as_ref(), "Segoe UI");
        #[cfg(any(windows, target_os = "macos"))]
        {
            assert_ne!(ja.as_ref(), "Segoe UI");
            assert_ne!(ko.as_ref(), "Segoe UI");
            assert_ne!(zh.as_ref(), "Segoe UI");
        }
        #[cfg(not(any(windows, target_os = "macos")))]
        {
            let _ = (ja, ko, zh);
        }
    }
}
