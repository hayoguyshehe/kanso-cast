use std::collections::HashMap;

use gpui::{
    App, ClipboardItem, Context, Div, ElementId, FontWeight, KeyDownEvent, Stateful, Window, div,
    prelude::*, px,
};

use crate::app::KansoCastApp;
use crate::theme::{ThemeTokens, with_alpha};

/// Native GPUI text input buffer & focus manager (Zero egui dependency).
#[derive(Debug, Default, Clone)]
pub struct InputStore {
    pub focused_key: Option<String>,
    pub values: HashMap<String, String>,
}

impl InputStore {
    pub fn focus(&mut self, key: &str, seed_value: &str) {
        self.focused_key = Some(key.to_string());
        self.values
            .entry(key.to_string())
            .or_insert_with(|| seed_value.to_string());
    }

    pub fn blur(&mut self) {
        self.focused_key = None;
    }

    pub fn is_focused(&self, key: &str) -> bool {
        self.focused_key.as_deref() == Some(key)
    }

    pub fn value(&self, key: &str, fallback: &str) -> String {
        self.values
            .get(key)
            .cloned()
            .unwrap_or_else(|| fallback.to_string())
    }

    pub fn set(&mut self, key: &str, val: impl Into<String>) {
        self.values.insert(key.to_string(), val.into());
    }

    pub fn clear_key(&mut self, key: &str) {
        self.values.remove(key);
    }

    pub fn focused_value(&self) -> Option<String> {
        let k = self.focused_key.as_deref()?;
        Some(self.values.get(k).cloned().unwrap_or_default())
    }

    pub fn insert_str(&mut self, text: &str) {
        let Some(k) = self.focused_key.clone() else {
            return;
        };
        let entry = self.values.entry(k).or_default();
        for ch in text.chars() {
            if !ch.is_control() {
                entry.push(ch);
            }
        }
    }

    pub fn backspace(&mut self) {
        let Some(k) = self.focused_key.as_deref() else {
            return;
        };
        if let Some(val) = self.values.get_mut(k) {
            val.pop();
        }
    }

    pub fn clear_focused(&mut self) {
        let Some(k) = self.focused_key.as_deref() else {
            return;
        };
        if let Some(val) = self.values.get_mut(k) {
            val.clear();
        }
    }

    /// Processes keyboard & clipboard events for whichever text input currently holds focus.
    /// Returns `true` if an active text input consumed the event.
    pub fn handle_key_down(&mut self, ev: &KeyDownEvent, cx: &mut App) -> bool {
        if self.focused_key.is_none() {
            return false;
        }
        let ks = &ev.keystroke;
        let ctrl = ks.modifiers.control || ks.modifiers.platform;
        let key_lower = ks.key.to_ascii_lowercase();

        if ctrl {
            match key_lower.as_str() {
                "v" => {
                    if let Some(clip) = cx.read_from_clipboard().and_then(|c| c.text()) {
                        let single_line = clip.replace(['\r', '\n'], " ");
                        self.insert_str(&single_line);
                    }
                    return true;
                }
                "c" => {
                    if let Some(val) = self.focused_value() {
                        cx.write_to_clipboard(ClipboardItem::new_string(val));
                    }
                    return true;
                }
                "x" => {
                    if let Some(val) = self.focused_value() {
                        cx.write_to_clipboard(ClipboardItem::new_string(val));
                        self.clear_focused();
                    }
                    return true;
                }
                "u" | "backspace" => {
                    self.clear_focused();
                    return true;
                }
                _ => return false,
            }
        }

        match key_lower.as_str() {
            "escape" | "enter" => {
                self.blur();
                true
            }
            "backspace" => {
                self.backspace();
                true
            }
            "tab" => {
                self.blur();
                false
            }
            _ => {
                if !ks.modifiers.alt {
                    if let Some(ch) = ks.key_char.as_deref() {
                        self.insert_str(ch);
                        return true;
                    }
                    if key_lower == "space" {
                        self.insert_str(" ");
                        return true;
                    }
                    if ks.key.chars().count() == 1 {
                        self.insert_str(&ks.key);
                        return true;
                    }
                }
                false
            }
        }
    }
}

pub fn mask_secret(val: &str) -> String {
    let count = val.chars().count().min(28);
    "•".repeat(count)
}

#[allow(clippy::too_many_arguments)]
pub fn render_generic_text_input<V: 'static>(
    elem_id: impl Into<ElementId>,
    key: &str,
    placeholder: &str,
    fallback: &str,
    masked: bool,
    inputs: &InputStore,
    t: &ThemeTokens,
    cx: &mut Context<V>,
    on_focus: impl Fn(&mut V, &str, &str, &mut Window, &mut Context<V>) + 'static,
) -> Stateful<Div> {
    let focused = inputs.is_focused(key);
    let raw_val = inputs.value(key, fallback);
    let display_text = if raw_val.is_empty() && !focused {
        placeholder.to_string()
    } else {
        let shown = if masked {
            mask_secret(&raw_val)
        } else {
            raw_val.clone()
        };
        if focused {
            format!("{shown}|")
        } else {
            shown
        }
    };

    let is_placeholder = raw_val.is_empty() && !focused;
    let key_owned = key.to_string();
    let seed_owned = raw_val;

    div()
        .id(elem_id)
        .w_full()
        .min_w_0()
        .px_2()
        .py_1()
        .cursor_text()
        .bg(t.bg_panel)
        .border(if focused { px(2.0) } else { t.border_w })
        .border_color(if focused { t.accent } else { t.border })
        .rounded(px(t.radius_btn))
        .font_family(if masked {
            t.mono_family.clone()
        } else {
            t.font_family.clone()
        })
        .text_size(px(11.0))
        .font_weight(if focused {
            FontWeight::SEMIBOLD
        } else {
            FontWeight::NORMAL
        })
        .text_color(if is_placeholder {
            with_alpha(t.muted, 0.85)
        } else {
            t.text
        })
        .truncate()
        .child(display_text)
        .on_click(cx.listener(move |this, _, window: &mut Window, cx| {
            on_focus(this, &key_owned, &seed_owned, window, cx);
            cx.stop_propagation();
            cx.notify();
        }))
}

/// Renders a theme-native GPUI interactive single-line text input field with focus border,
/// clipboard paste (`Ctrl+V`), masking for stream/API keys, and live caret indicator.
#[allow(clippy::too_many_arguments)]
pub fn render_text_input(
    elem_id: impl Into<ElementId>,
    key: &str,
    placeholder: &str,
    fallback: &str,
    masked: bool,
    app: &KansoCastApp,
    t: &ThemeTokens,
    cx: &mut Context<KansoCastApp>,
) -> Stateful<Div> {
    render_generic_text_input(
        elem_id,
        key,
        placeholder,
        fallback,
        masked,
        &app.inputs,
        t,
        cx,
        |this, key, seed, window, cx| {
            this.inputs.focus(key, seed);
            window.focus(&this.focus_handle, cx);
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn input_store_typing_backspace_and_mask() {
        let mut store = InputStore::default();
        assert!(!store.is_focused("stream-key"));

        store.focus("stream-key", "live_");
        assert!(store.is_focused("stream-key"));
        assert_eq!(store.value("stream-key", ""), "live_");

        store.insert_str("abc12\n");
        assert_eq!(store.value("stream-key", ""), "live_abc12");
        assert_eq!(mask_secret(&store.value("stream-key", "")), "••••••••••");

        store.backspace();
        assert_eq!(store.value("stream-key", ""), "live_abc1");

        store.clear_focused();
        assert_eq!(store.value("stream-key", "fallback"), "");

        store.blur();
        assert!(!store.is_focused("stream-key"));
    }
}
