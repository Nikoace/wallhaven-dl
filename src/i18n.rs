use serde::Deserialize;
use std::collections::HashMap;
use std::env;

const EN_JSON: &str = include_str!("../locales/en.json");
const ZH_CN_JSON: &str = include_str!("../locales/zh_CN.json");

#[derive(Deserialize, Debug)]
pub struct I18n {
    pub applying_wallpaper: String,
    pub notify_updated_title: String,
    pub notify_updated_body: String,
    pub key_saved: String,
    pub instance_locked: String,
    pub notify_downloading_title: String,
    pub notify_downloading_body: String,
    pub notify_fetching_title: String,
    pub notify_fetching_body: String,
    pub notify_error_title: String,
    pub notify_error_body: String,
    pub warn_nsfw_no_key: String,
    pub warn_unknown_lang: String,
    pub warn_no_wallpaper_backend: String,
    pub warn_wallpaper_apply_failed: String,
    pub err_empty_key: String,
    pub err_lock_io: String,
    pub err_invalid_arg: String,
    pub err_config_load: String,
    pub err_invalid_id: String,
    pub err_api_unauthorized: String,
    pub err_api_not_found: String,
    pub err_api_rate_limited: String,
    pub err_api_http: String,
    pub err_api_network: String,
    pub err_api_decode: String,
    pub theme_detected: String,
    pub theme_not_detected: String,
    pub color_mapped: String,
    pub requesting_api: String,
    pub no_results: String,
    pub downloading_original: String,
    pub saved_to: String,
    pub download_failed: String,
    pub already_exists: String,
    pub skip_existing: String,
    pub downloading_item: String,
    pub all_exist_on_page: String,
    pub fallback_random: String,
    pub fallback_no_new: String,
    pub download_summary: String,
    pub notify_done_title: String,
    pub notify_done_body: String,
    pub cache_cleared: String,
    pub block_ids_added: String,
    pub block_ids_removed: String,
    pub block_tags_added: String,
    pub block_tags_removed: String,
    pub block_none_changed: String,
    pub blocklist_header: String,
    pub blocklist_ids_label: String,
    pub blocklist_tags_label: String,
    pub blocklist_empty: String,
    pub blocklist_filtered: String,
    pub local_no_wallpapers: String,
    pub prev_no_history: String,
    pub dry_run_item: String,
    // TUI strings
    pub tui_title: String,
    pub tui_tab_all: String,
    pub tui_tab_top: String,
    pub tui_tab_hot: String,
    pub tui_tab_local: String,
    pub tui_tab_search: String,
    pub tui_list_title: String,
    pub tui_preview_title: String,
    pub tui_grid_title: String,
    pub tui_loading: String,
    pub tui_loading_image: String,
    pub tui_loading_hd: String,
    pub tui_hd_loaded: String,
    pub tui_image_failed: String,
    pub tui_no_items: String,
    pub tui_downloading_status: String,
    pub tui_applying_status: String,
    pub tui_applied_status: String,
    pub tui_apply_failed_status: String,
    pub tui_saved_status: String,
    pub tui_blocked_status: String,
    pub tui_deleted_status: String,
    pub tui_rolled_back_status: String,
    pub tui_opened_external: String,
    pub tui_open_failed: String,
    pub tui_grid_requires_hd: String,
    pub tui_nsfw_needs_key: String,
    pub tui_first_page: String,
    pub tui_last_page: String,
    pub tui_saved_badge: String,
    pub tui_meta_res: String,
    pub tui_meta_fav: String,
    pub tui_meta_size: String,
    pub tui_meta_purity: String,
    pub tui_meta_colors: String,
    pub tui_meta_file: String,
    pub tui_badge_ai_on: String,
    pub tui_badge_ai_off: String,
    pub tui_badge_theme: String,
    pub tui_footer_browse: String,
    pub tui_footer_local: String,
    pub tui_search_title: String,
    pub tui_search_hint: String,
    pub tui_confirm_delete_title: String,
    pub tui_confirm_delete_body: String,
    pub tui_help_title: String,
    pub tui_help_body: String,
    pub wizard_title: String,
    pub wizard_step_positive_title: String,
    pub wizard_step_positive_desc: String,
    pub wizard_step_negative_title: String,
    pub wizard_step_negative_desc: String,
    pub wizard_step_prefs_title: String,
    pub wizard_step_prefs_desc: String,
    pub wizard_custom_input_title: String,
    pub wizard_custom_input_hint: String,
    pub wizard_pref_res: String,
    pub wizard_pref_ratio: String,
    pub wizard_pref_purity: String,
    pub wizard_pref_ai: String,
    pub wizard_pref_backend: String,
    pub wizard_pref_apikey: String,
    pub wizard_save_button: String,
    pub wizard_needs_apikey_tag: String,
    pub wizard_apikey_set: String,
    pub wizard_apikey_none: String,
    pub wizard_apikey_prompt: String,
    pub wizard_on: String,
    pub wizard_off: String,
    pub wizard_installed_tag: String,
    pub wizard_footer_tags: String,
    pub wizard_footer_prefs: String,
    pub wizard_saved: String,
    pub tui_tag_labels: HashMap<String, String>,
}

fn non_empty_env(name: &str) -> Option<String> {
    env::var(name).ok().filter(|s| !s.trim().is_empty())
}

impl I18n {
    pub fn load(lang_override: Option<&str>) -> Self {
        let mut unknown_override: Option<&str> = None;

        let resolved = if let Some(ov) = lang_override.map(str::trim).filter(|s| !s.is_empty()) {
            let lower = ov.to_lowercase();
            if lower.starts_with("zh") || lower.starts_with("en") {
                lower
            } else {
                unknown_override = Some(ov);
                "en".to_string()
            }
        } else {
            Self::detect_lang_from_values(
                non_empty_env("WALLHAVEN_LANG").as_deref(),
                non_empty_env("LC_ALL").as_deref(),
                non_empty_env("LC_MESSAGES").as_deref(),
                non_empty_env("LANG").as_deref(),
            )
        };

        let tr = Self::from_code(&resolved);
        if let Some(bad) = unknown_override {
            eprintln!(
                "[WARN] {}",
                Self::fmt(&tr.warn_unknown_lang, &[("lang", bad)])
            );
        }
        tr
    }

    pub fn tag_label(&self, tag: &str) -> String {
        if let Some(label) = self.tui_tag_labels.get(tag) {
            if label.eq_ignore_ascii_case(tag) {
                label.clone()
            } else {
                format!("{} ({})", label, tag)
            }
        } else {
            tag.to_string()
        }
    }

    fn detect_lang_from_values(
        wallhaven_lang: Option<&str>,
        lc_all: Option<&str>,
        lc_messages: Option<&str>,
        lang: Option<&str>,
    ) -> String {
        [wallhaven_lang, lc_all, lc_messages, lang]
            .into_iter()
            .flatten()
            .map(str::trim)
            .find(|s| !s.is_empty())
            .unwrap_or("en")
            .to_lowercase()
    }

    fn from_code(lang: &str) -> Self {
        let raw = if lang.starts_with("zh") {
            ZH_CN_JSON
        } else {
            EN_JSON
        };
        serde_json::from_str(raw).expect("Failed to parse embedded locale JSON")
    }

    /// Single-pass `{key}` template substitution.
    /// Avoids re-expanding placeholders that happen to appear inside substituted values.
    pub fn fmt(template: &str, vars: &[(&str, &str)]) -> String {
        let mut out = String::with_capacity(template.len());
        let mut rest = template;

        while let Some(open) = rest.find('{') {
            out.push_str(&rest[..open]);
            let after_open = &rest[open + 1..];
            if let Some(close) = after_open.find('}') {
                let key = &after_open[..close];
                if let Some((_, val)) = vars.iter().find(|(k, _)| *k == key) {
                    out.push_str(val);
                    rest = &after_open[close + 1..];
                    continue;
                }
            }
            out.push('{');
            rest = after_open;
        }
        out.push_str(rest);
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedded_locales_are_valid_and_in_sync() {
        let en_tr: I18n = serde_json::from_str(EN_JSON).expect("invalid en.json");
        let zh_tr: I18n = serde_json::from_str(ZH_CN_JSON).expect("invalid zh_CN.json");

        let en: serde_json::Value = serde_json::from_str(EN_JSON).unwrap();
        let zh: serde_json::Value = serde_json::from_str(ZH_CN_JSON).unwrap();
        let mut ek: Vec<&String> = en.as_object().unwrap().keys().collect();
        let mut zk: Vec<&String> = zh.as_object().unwrap().keys().collect();
        ek.sort();
        zk.sort();
        assert_eq!(ek, zk, "locale key sets differ between en and zh_CN");

        let mut et: Vec<&String> = en_tr.tui_tag_labels.keys().collect();
        let mut zt: Vec<&String> = zh_tr.tui_tag_labels.keys().collect();
        et.sort();
        zt.sort();
        assert_eq!(
            et, zt,
            "tui_tag_labels key sets differ between en and zh_CN"
        );
    }

    #[test]
    fn detect_lang_skips_empty_lc_all() {
        let lang = I18n::detect_lang_from_values(None, Some(""), Some("  "), Some("zh_CN.UTF-8"));
        assert_eq!(lang, "zh_cn.utf-8");
    }

    #[test]
    fn fmt_is_single_pass_without_reexpansion() {
        let rendered = I18n::fmt(
            "Saved {path} (err={err})",
            &[("path", "/tmp/{err}.jpg"), ("err", "boom")],
        );
        assert_eq!(rendered, "Saved /tmp/{err}.jpg (err=boom)");
    }

    #[test]
    fn fmt_preserves_unknown_or_unclosed_braces() {
        assert_eq!(
            I18n::fmt("Hello {unknown} and {open", &[("a", "b")]),
            "Hello {unknown} and {open"
        );
    }
}
