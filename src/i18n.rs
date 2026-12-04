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
    pub err_key_save_io: String,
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
    pub tui_tab_top: String,
    pub tui_tab_hot: String,
    pub tui_tab_local: String,
    pub tui_tab_search: String,
    pub tui_tag_picker_title: String,
    pub tui_tag_picker_hint: String,
    pub tui_tag_picker_footer: String,
    pub tui_tag_picker_builtin_badge: String,
    pub tui_tag_picker_search_fallback: String,
    pub tui_tag_pinned: String,
    pub tui_tag_unpinned: String,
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
    pub wizard_filter_placeholder: String,
    pub wizard_filter_empty: String,
    pub wizard_filter_stats: String,
    pub wizard_saved: String,
    pub tui_tag_categories: HashMap<String, String>,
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

    fn normalize_tag_words(s: &str) -> Vec<String> {
        let mut words = Vec::new();
        let mut current = String::new();

        for ch in s.chars() {
            if ch == '&' {
                if !current.is_empty() {
                    words.push(std::mem::take(&mut current));
                }
                words.push("and".to_string());
            } else if ch.is_alphanumeric() {
                for lc in ch.to_lowercase() {
                    current.push(lc);
                }
            } else if !current.is_empty() {
                words.push(std::mem::take(&mut current));
            }
        }
        if !current.is_empty() {
            words.push(current);
        }
        words
    }

    fn label_matches_tag(label: &str, tag: &str) -> bool {
        if label.eq_ignore_ascii_case(tag) {
            return true;
        }
        if !label.is_ascii() {
            return false;
        }
        let norm_label = Self::normalize_tag_words(label);
        let norm_tag = Self::normalize_tag_words(tag);
        !norm_label.is_empty() && norm_label == norm_tag
    }

    pub fn tag_label(&self, tag: &str) -> String {
        let key = tag.to_lowercase();
        if let Some(label) = self.tui_tag_labels.get(&key) {
            if Self::label_matches_tag(label, tag) {
                label.clone()
            } else {
                format!("{} ({})", label, tag)
            }
        } else {
            tag.to_string()
        }
    }

    pub fn tag_category_label<'a>(&'a self, cat: &'a str) -> &'a str {
        self.tui_tag_categories
            .get(cat)
            .map(String::as_str)
            .unwrap_or(cat)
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
    use std::collections::BTreeSet;

    fn extract_placeholders(template: &str) -> BTreeSet<String> {
        let mut set = BTreeSet::new();
        let mut rest = template;
        while let Some(open) = rest.find('{') {
            let after = &rest[open + 1..];
            if let Some(close) = after.find('}') {
                let key = &after[..close];
                if !key.is_empty() && key.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_') {
                    set.insert(key.to_string());
                }
                rest = &after[close + 1..];
            } else {
                break;
            }
        }
        set
    }

    #[test]
    fn embedded_locales_are_valid_and_in_sync() {
        let en_tr: I18n = serde_json::from_str(EN_JSON).expect("invalid en.json");
        let zh_tr: I18n = serde_json::from_str(ZH_CN_JSON).expect("invalid zh_CN.json");

        let en: serde_json::Value = serde_json::from_str(EN_JSON).unwrap();
        let zh: serde_json::Value = serde_json::from_str(ZH_CN_JSON).unwrap();
        let en_obj = en.as_object().unwrap();
        let zh_obj = zh.as_object().unwrap();

        let mut ek: Vec<&String> = en_obj.keys().collect();
        let mut zk: Vec<&String> = zh_obj.keys().collect();
        ek.sort();
        zk.sort();
        assert_eq!(ek, zk, "locale key sets differ between en and zh_CN");

        for (k, en_val) in en_obj {
            if let (Some(en_s), Some(zh_s)) =
                (en_val.as_str(), zh_obj.get(k).and_then(|v| v.as_str()))
            {
                assert_eq!(
                    extract_placeholders(en_s),
                    extract_placeholders(zh_s),
                    "placeholder mismatch for key '{}'",
                    k
                );
            }
        }

        let mut et: Vec<&String> = en_tr.tui_tag_labels.keys().collect();
        let mut zt: Vec<&String> = zh_tr.tui_tag_labels.keys().collect();
        et.sort();
        zt.sort();
        assert_eq!(
            et, zt,
            "tui_tag_labels key sets differ between en and zh_CN"
        );

        let mut ec: Vec<&String> = en_tr.tui_tag_categories.keys().collect();
        let mut zc: Vec<&String> = zh_tr.tui_tag_categories.keys().collect();
        ec.sort();
        zc.sort();
        assert_eq!(
            ec, zc,
            "tui_tag_categories key sets differ between en and zh_CN"
        );
    }

    #[test]
    fn tag_label_formats_known_and_unknown_tags() {
        let en = I18n::from_code("en");
        assert_eq!(en.tag_label("anime"), "Anime");
        assert_eq!(en.tag_label("custom-tag"), "custom-tag");

        let zh = I18n::from_code("zh_cn");
        let zh_anime = zh.tui_tag_labels.get("anime").unwrap();
        assert_eq!(zh.tag_label("anime"), format!("{} (anime)", zh_anime));
        assert_eq!(zh.tag_label("custom-tag"), "custom-tag");
    }

    #[test]
    fn tag_label_lookup_is_case_insensitive_for_mixed_case_tags() {
        let en = I18n::from_code("en");
        assert_eq!(en.tag_label("Anime"), "Anime");
        assert_eq!(en.tag_label("WOMEN"), "Women");
        assert_eq!(en.tag_label("Honkai Star Rail"), "Honkai: Star Rail");
        assert_eq!(en.tag_label("3D"), "3D Render (3D)");

        let zh = I18n::from_code("zh_cn");
        let zh_anime = zh.tui_tag_labels.get("anime").unwrap();
        let zh_women = zh.tui_tag_labels.get("women").unwrap();
        assert_eq!(zh.tag_label("Anime"), format!("{} (Anime)", zh_anime));
        assert_eq!(zh.tag_label("Women"), format!("{} (Women)", zh_women));
    }

    #[test]
    fn tag_label_skips_redundant_suffix_for_punctuation_and_ampersand() {
        let en = I18n::from_code("en");
        assert_eq!(en.tag_label("honkai star rail"), "Honkai: Star Rail");
        assert_eq!(en.tag_label("nier automata"), "NieR: Automata");
        assert_eq!(en.tag_label("black and white"), "Black & White");
        assert_eq!(en.tag_label("3d"), "3D Render (3d)");

        let zh = I18n::from_code("zh_cn");
        let zh_hsr = zh.tui_tag_labels.get("honkai star rail").unwrap();
        let zh_bw = zh.tui_tag_labels.get("black and white").unwrap();
        let zh_3d = zh.tui_tag_labels.get("3d").unwrap();
        assert_eq!(
            zh.tag_label("honkai star rail"),
            format!("{} (honkai star rail)", zh_hsr)
        );
        assert_eq!(
            zh.tag_label("black and white"),
            format!("{} (black and white)", zh_bw)
        );
        assert_eq!(zh.tag_label("3d"), format!("{} (3d)", zh_3d));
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
