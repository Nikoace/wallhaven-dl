use serde::Deserialize;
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
    pub warn_nsfw_no_key: String,
    pub requesting_api: String,
    pub no_results: String,
    pub loading_previews: String,
    pub preview_not_kitty: String,
    pub preview_item_header: String,
    pub preview_prompt: String,
    pub cancelled: String,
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
}

impl I18n {
    pub fn load(lang_override: Option<&str>) -> Self {
        let lang = lang_override
            .map(|s| s.to_string())
            .or_else(|| env::var("WALLHAVEN_LANG").ok())
            .or_else(|| env::var("LC_ALL").ok())
            .or_else(|| env::var("LC_MESSAGES").ok())
            .or_else(|| env::var("LANG").ok())
            .unwrap_or_else(|| "en".to_string())
            .to_lowercase();

        let raw = if lang.starts_with("zh") {
            ZH_CN_JSON
        } else {
            EN_JSON
        };

        serde_json::from_str(raw).expect("Failed to parse embedded locale JSON")
    }

    pub fn fmt(template: &str, vars: &[(&str, &str)]) -> String {
        let mut out = template.to_string();
        for (k, v) in vars {
            let token = format!("{{{}}}", k);
            out = out.replace(&token, v);
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedded_locales_are_valid_and_in_sync() {
        let _: I18n = serde_json::from_str(EN_JSON).expect("invalid en.json");
        let _: I18n = serde_json::from_str(ZH_CN_JSON).expect("invalid zh_CN.json");

        let en: serde_json::Value = serde_json::from_str(EN_JSON).unwrap();
        let zh: serde_json::Value = serde_json::from_str(ZH_CN_JSON).unwrap();
        let mut ek: Vec<&String> = en.as_object().unwrap().keys().collect();
        let mut zk: Vec<&String> = zh.as_object().unwrap().keys().collect();
        ek.sort();
        zk.sort();
        assert_eq!(ek, zk, "locale key sets differ between en and zh_CN");
    }
}
