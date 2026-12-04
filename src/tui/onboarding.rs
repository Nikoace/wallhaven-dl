use crate::blocklist;
use crate::config::{self, AppConfig};
use crate::i18n::I18n;
use crate::tui::tags;
use crate::wallpaper;

pub const PRESET_NEGATIVE_TAGS: &[&str] = &[
    "text",
    "watermark",
    "ai art",
    "furry",
    "cars",
    "portrait",
    "cosplay",
    "3d",
    "weapons",
    "gore",
    "anime girls",
    "logo",
    "meme",
];

pub const RESOLUTION_CHOICES: &[&str] = &[
    "1920x1080",
    "2560x1440",
    "2560x1600",
    "3840x2160",
    "3440x1440",
];
pub const RATIO_CHOICES: &[&str] = &["16x9", "21x9", "16x10", "landscape"];
pub const PURITY_CHOICES: &[(&str, &str)] = &[
    ("100", "SFW (100)"),
    ("110", "Sketchy (110)"),
    ("011", "NSFW + Sketchy (011)"),
    ("001", "NSFW Only (001)"),
    ("111", "All SFW+Sketchy+NSFW (111)"),
];
pub const BACKEND_CHOICES: &[&str] = &["auto", "awww", "swww", "hyprpaper"];
pub const PREF_ROW_API_KEY: usize = 5;
pub const PREF_ROW_SAVE: usize = 6;
const PREF_ROW_COUNT: usize = 7;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WizardStep {
    PositiveTags,
    NegativeTags,
    Preferences,
}

#[derive(Debug, Clone)]
pub struct TagOption {
    pub tag: String,
    pub selected: bool,
}

#[derive(Debug, Clone)]
pub struct OnboardingState {
    pub step: WizardStep,
    pub positive_options: Vec<TagOption>,
    pub negative_options: Vec<TagOption>,
    pub cursor: usize,
    pub filter_query: String,
    pub filter_editing: bool,
    pub custom_input: Option<String>,
    pub editing_api_key: Option<String>,
    pub res_choices: Vec<String>,
    pub res_idx: usize,
    pub ratio_choices: Vec<String>,
    pub ratio_idx: usize,
    pub purity_idx: usize,
    pub include_ai: bool,
    pub backend_idx: usize,
    pub has_saved_api_key: bool,
    pub installed_backends: Vec<&'static str>,
}

#[derive(Debug, Clone)]
pub struct OnboardingOutcome {
    pub positive_tags: Vec<String>,
    pub negative_tags: Vec<String>,
    pub res: String,
    pub ratio: String,
    pub purity: String,
    pub include_ai: bool,
    pub backend: String,
    pub new_api_key: Option<String>,
}

impl OnboardingState {
    pub fn from_existing(
        cfg: &AppConfig,
        current_blocked_tags: &[String],
        has_api_key: bool,
    ) -> Self {
        let mut positive_options: Vec<TagOption> = tags::WALLHAVEN_TAG_CATALOG
            .iter()
            .map(|entry| TagOption {
                tag: entry.tag.to_string(),
                selected: cfg
                    .positive_tags
                    .iter()
                    .any(|x| x.eq_ignore_ascii_case(entry.tag)),
            })
            .collect();
        for existing in &cfg.positive_tags {
            if !positive_options
                .iter()
                .any(|opt| opt.tag.eq_ignore_ascii_case(existing))
            {
                positive_options.push(TagOption {
                    tag: existing.clone(),
                    selected: true,
                });
            }
        }

        let mut negative_options: Vec<TagOption> = PRESET_NEGATIVE_TAGS
            .iter()
            .map(|&t| TagOption {
                tag: t.to_string(),
                selected: current_blocked_tags
                    .iter()
                    .any(|x| x.eq_ignore_ascii_case(t)),
            })
            .collect();
        for existing in current_blocked_tags {
            if !negative_options
                .iter()
                .any(|opt| opt.tag.eq_ignore_ascii_case(existing))
            {
                negative_options.push(TagOption {
                    tag: existing.clone(),
                    selected: true,
                });
            }
        }

        // Preserve any custom resolution / ratio from config.toml instead of resetting it.
        let mut res_choices: Vec<String> = RESOLUTION_CHOICES
            .iter()
            .map(|s| (*s).to_string())
            .collect();
        let res_idx = if let Some(ref custom_res) = cfg.res {
            if let Some(pos) = res_choices.iter().position(|c| c == custom_res) {
                pos
            } else {
                res_choices.push(custom_res.clone());
                res_choices.len() - 1
            }
        } else {
            0
        };

        let mut ratio_choices: Vec<String> =
            RATIO_CHOICES.iter().map(|s| (*s).to_string()).collect();
        let ratio_idx = if let Some(ref custom_ratio) = cfg.ratio {
            if let Some(pos) = ratio_choices.iter().position(|c| c == custom_ratio) {
                pos
            } else {
                ratio_choices.push(custom_ratio.clone());
                ratio_choices.len() - 1
            }
        } else {
            0
        };

        let purity_idx = cfg
            .purity
            .as_deref()
            .and_then(|p| PURITY_CHOICES.iter().position(|(code, _)| *code == p))
            .unwrap_or(0);
        let include_ai = cfg.ai_art.unwrap_or(false);
        let backend_idx = cfg
            .backend
            .as_deref()
            .and_then(|b| {
                BACKEND_CHOICES
                    .iter()
                    .position(|&c| c.eq_ignore_ascii_case(b))
            })
            .unwrap_or(0);

        let mut installed_backends = Vec::new();
        for bin in ["awww", "swww", "hyprpaper"] {
            if wallpaper::find_in_path(bin).is_some() {
                installed_backends.push(bin);
            }
        }

        Self {
            step: WizardStep::PositiveTags,
            positive_options,
            negative_options,
            cursor: 0,
            filter_query: String::new(),
            filter_editing: false,
            custom_input: None,
            editing_api_key: None,
            res_choices,
            res_idx,
            ratio_choices,
            ratio_idx,
            purity_idx,
            include_ai,
            backend_idx,
            has_saved_api_key: has_api_key,
            installed_backends,
        }
    }

    pub fn filtered_indices(&self, tr: &I18n) -> Vec<usize> {
        let list = match self.step {
            WizardStep::PositiveTags => &self.positive_options,
            WizardStep::NegativeTags => &self.negative_options,
            WizardStep::Preferences => return (0..PREF_ROW_COUNT).collect(),
        };
        list.iter()
            .enumerate()
            .filter(|(_, opt)| {
                tags::matches_tag_filter(
                    &opt.tag,
                    tags::category_for_tag(&opt.tag),
                    &self.filter_query,
                    tr,
                )
            })
            .map(|(idx, _)| idx)
            .collect()
    }

    pub fn selected_count(&self) -> usize {
        match self.step {
            WizardStep::PositiveTags => self.positive_options.iter().filter(|o| o.selected).count(),
            WizardStep::NegativeTags => self.negative_options.iter().filter(|o| o.selected).count(),
            WizardStep::Preferences => 0,
        }
    }

    pub fn total_count(&self) -> usize {
        match self.step {
            WizardStep::PositiveTags => self.positive_options.len(),
            WizardStep::NegativeTags => self.negative_options.len(),
            WizardStep::Preferences => PREF_ROW_COUNT,
        }
    }

    pub fn clear_filter(&mut self) {
        self.filter_query.clear();
        self.filter_editing = false;
        self.cursor = 0;
    }

    pub fn move_up_filtered(&mut self, tr: &I18n) {
        let len = self.filtered_indices(tr).len();
        if len == 0 {
            self.cursor = 0;
            return;
        }
        if self.cursor == 0 || self.cursor >= len {
            self.cursor = len - 1;
        } else {
            self.cursor -= 1;
        }
    }

    pub fn move_down_filtered(&mut self, tr: &I18n) {
        let len = self.filtered_indices(tr).len();
        if len == 0 {
            self.cursor = 0;
            return;
        }
        if self.cursor >= len {
            self.cursor = 0;
        } else {
            self.cursor = (self.cursor + 1) % len;
        }
    }

    pub fn page_move_filtered(&mut self, delta: isize, tr: &I18n) {
        let len = self.filtered_indices(tr).len();
        if len == 0 {
            self.cursor = 0;
            return;
        }
        let max_idx = (len - 1) as isize;
        let current = (self.cursor.min(len - 1)) as isize;
        self.cursor = (current + delta).clamp(0, max_idx) as usize;
    }

    pub fn toggle_or_cycle_filtered(&mut self, forward: bool, tr: &I18n) {
        let indices = self.filtered_indices(tr);
        let Some(&real_idx) = indices.get(self.cursor) else {
            return;
        };
        match self.step {
            WizardStep::PositiveTags => {
                if let Some(opt) = self.positive_options.get_mut(real_idx) {
                    opt.selected = !opt.selected;
                }
            }
            WizardStep::NegativeTags => {
                if let Some(opt) = self.negative_options.get_mut(real_idx) {
                    opt.selected = !opt.selected;
                }
            }
            WizardStep::Preferences => match real_idx {
                0 => {
                    self.res_idx = cycle_idx(self.res_idx, self.res_choices.len(), forward);
                }
                1 => {
                    self.ratio_idx = cycle_idx(self.ratio_idx, self.ratio_choices.len(), forward);
                }
                2 => {
                    self.purity_idx = cycle_idx(self.purity_idx, PURITY_CHOICES.len(), forward);
                }
                3 => {
                    self.include_ai = !self.include_ai;
                }
                4 => {
                    self.backend_idx = cycle_idx(self.backend_idx, BACKEND_CHOICES.len(), forward);
                }
                PREF_ROW_API_KEY => {
                    self.editing_api_key = Some(String::new());
                }
                _ => {}
            },
        }
    }

    pub fn add_custom_tag(&mut self, raw: &str) {
        let Some(tag) = blocklist::normalize_tag(raw) else {
            return;
        };
        self.filter_query.clear();
        self.filter_editing = false;
        let list = match self.step {
            WizardStep::PositiveTags => &mut self.positive_options,
            WizardStep::NegativeTags => &mut self.negative_options,
            WizardStep::Preferences => return,
        };
        if let Some(pos) = list.iter().position(|o| o.tag.eq_ignore_ascii_case(&tag)) {
            list[pos].selected = true;
            self.cursor = pos;
        } else {
            list.push(TagOption {
                tag,
                selected: true,
            });
            self.cursor = list.len() - 1;
        }
    }

    pub fn jump_step(&mut self, forward: bool) {
        self.step = match (self.step, forward) {
            (WizardStep::PositiveTags, true) => WizardStep::NegativeTags,
            (WizardStep::NegativeTags, true) => WizardStep::Preferences,
            (WizardStep::Preferences, true) => WizardStep::PositiveTags,
            (WizardStep::PositiveTags, false) => WizardStep::Preferences,
            (WizardStep::NegativeTags, false) => WizardStep::PositiveTags,
            (WizardStep::Preferences, false) => WizardStep::NegativeTags,
        };
        self.clear_filter();
    }

    pub fn next_step(&mut self) -> bool {
        match self.step {
            WizardStep::PositiveTags => {
                self.step = WizardStep::NegativeTags;
                self.clear_filter();
                false
            }
            WizardStep::NegativeTags => {
                self.step = WizardStep::Preferences;
                self.clear_filter();
                false
            }
            WizardStep::Preferences => true,
        }
    }

    pub fn prev_step(&mut self) {
        match self.step {
            WizardStep::PositiveTags => {}
            WizardStep::NegativeTags => {
                self.step = WizardStep::PositiveTags;
                self.clear_filter();
            }
            WizardStep::Preferences => {
                self.step = WizardStep::NegativeTags;
                self.clear_filter();
            }
        }
    }

    pub fn finish(&self, pending_api_key: Option<String>) -> OnboardingOutcome {
        let positive_tags = self
            .positive_options
            .iter()
            .filter(|o| o.selected)
            .map(|o| o.tag.clone())
            .collect();
        let negative_tags = self
            .negative_options
            .iter()
            .filter(|o| o.selected)
            .map(|o| o.tag.clone())
            .collect();

        OnboardingOutcome {
            positive_tags,
            negative_tags,
            res: self.res_choices[self.res_idx].clone(),
            ratio: self.ratio_choices[self.ratio_idx].clone(),
            purity: PURITY_CHOICES[self.purity_idx].0.to_string(),
            include_ai: self.include_ai,
            backend: BACKEND_CHOICES[self.backend_idx].to_string(),
            new_api_key: pending_api_key.filter(|k| !k.trim().is_empty()),
        }
    }
}

pub fn persist_onboarding_to_paths(
    app_cfg: &mut AppConfig,
    outcome: &OnboardingOutcome,
    cfg_path: &std::path::Path,
    blocklist_path: &std::path::Path,
    api_key_path: Option<&std::path::Path>,
) -> Result<(), String> {
    app_cfg.tui_initialized = Some(true);
    app_cfg.positive_tags = outcome.positive_tags.clone();
    app_cfg.res = Some(outcome.res.clone());
    app_cfg.ratio = Some(outcome.ratio.clone());
    app_cfg.purity = Some(outcome.purity.clone());
    let has_people_tag = outcome
        .positive_tags
        .iter()
        .any(|t| tags::category_for_tag(t) == Some("people"));
    if (outcome.purity != "100" || has_people_tag) && app_cfg.categories.is_none() {
        app_cfg.categories = Some("111".to_string());
    }
    app_cfg.ai_art = Some(outcome.include_ai);
    app_cfg.backend = Some(outcome.backend.clone());

    // Keep wizard-managed blocked tags in blocklist.toml so CLI `--unblock-tag` stays in sync.
    // Also prune any unchecked tags from config.toml's [blocklist].tags if they were there.
    app_cfg.blocklist.tags.retain(|t| {
        outcome
            .negative_tags
            .iter()
            .any(|kept| kept.eq_ignore_ascii_case(t))
    });
    config::save_app_config_to_path(cfg_path, app_cfg).map_err(|e| e.to_string())?;

    let mut managed = blocklist::load_managed_blocklist_from_path(blocklist_path)?;
    let mut synced_tags = outcome.negative_tags.clone();
    synced_tags.sort();
    synced_tags.dedup();
    managed.tags = synced_tags;
    blocklist::save_managed_blocklist_to_path(blocklist_path, &managed)
        .map_err(|e| e.to_string())?;

    if let (Some(key), Some(key_path)) = (&outcome.new_api_key, api_key_path) {
        config::save_api_key_to_path(key_path, key).map_err(|e| format!("{:?}", e))?;
    }

    Ok(())
}

fn cycle_idx(cur: usize, len: usize, forward: bool) -> usize {
    if len == 0 {
        return 0;
    }
    if forward {
        (cur + 1) % len
    } else if cur == 0 {
        len - 1
    } else {
        cur - 1
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn onboarding_wizard_toggles_tags_adds_custom_and_cycles_prefs() {
        let tr = I18n::load(Some("en"));
        let cfg = AppConfig::default();
        let mut wiz = OnboardingState::from_existing(&cfg, &["furry".to_string()], false);
        assert_eq!(wiz.step, WizardStep::PositiveTags);
        wiz.toggle_or_cycle_filtered(true, &tr); // select first catalog tag ("women")
        wiz.add_custom_tag("Vaporwave"); // already in catalog, selects it
        wiz.add_custom_tag("My Custom Tag");
        assert!(!wiz.next_step());
        assert_eq!(wiz.step, WizardStep::NegativeTags);
        assert!(
            wiz.negative_options
                .iter()
                .any(|o| o.tag == "furry" && o.selected)
        );
        assert!(!wiz.next_step());
        assert_eq!(wiz.step, WizardStep::Preferences);
        wiz.toggle_or_cycle_filtered(true, &tr); // res 1920x1080 -> 2560x1440
        wiz.move_down_filtered(&tr); // ratio
        wiz.move_down_filtered(&tr); // purity
        wiz.toggle_or_cycle_filtered(true, &tr); // SFW -> Sketchy
        wiz.toggle_or_cycle_filtered(true, &tr); // Sketchy -> NSFW + Sketchy (011)
        assert!(wiz.next_step());

        let out = wiz.finish(None);
        assert!(out.positive_tags.contains(&"women".to_string()));
        assert!(out.positive_tags.contains(&"vaporwave".to_string()));
        assert!(out.positive_tags.contains(&"my custom tag".to_string()));
        assert!(out.negative_tags.contains(&"furry".to_string()));
        assert_eq!(out.res, "2560x1440");
        assert_eq!(out.purity, "011");
    }

    #[test]
    fn onboarding_filter_toggles_filtered_item_and_clears_on_step_switch() {
        let zh = I18n::load(Some("zh_CN"));
        let cfg = AppConfig::default();
        let mut wiz = OnboardingState::from_existing(&cfg, &[], false);

        // Filter using localized Chinese label for "asian"
        let zh_asian = zh.tui_tag_labels.get("asian").unwrap().clone();
        wiz.filter_query = zh_asian;
        wiz.filter_editing = true;
        let indices = wiz.filtered_indices(&zh);
        assert_eq!(indices.len(), 1);
        assert_eq!(wiz.positive_options[indices[0]].tag, "asian");

        wiz.cursor = 0;
        wiz.toggle_or_cycle_filtered(true, &zh);
        assert!(wiz.positive_options[indices[0]].selected);
        assert_eq!(wiz.selected_count(), 1);

        // Switching step clears filter
        wiz.jump_step(true);
        assert_eq!(wiz.step, WizardStep::NegativeTags);
        assert!(wiz.filter_query.is_empty());
        assert!(!wiz.filter_editing);
        assert_eq!(wiz.cursor, 0);
    }

    #[test]
    fn onboarding_preserves_custom_resolution_and_ratio() {
        let cfg = AppConfig {
            res: Some("3000x2000".to_string()),
            ratio: Some("3x2".to_string()),
            ..Default::default()
        };
        let wiz = OnboardingState::from_existing(&cfg, &[], false);
        let out = wiz.finish(None);
        assert_eq!(out.res, "3000x2000");
        assert_eq!(out.ratio, "3x2");
    }

    #[test]
    fn jump_step_cycles_forward_and_backward() {
        let mut wiz = OnboardingState::from_existing(&AppConfig::default(), &[], false);
        assert_eq!(wiz.step, WizardStep::PositiveTags);
        wiz.jump_step(true);
        assert_eq!(wiz.step, WizardStep::NegativeTags);
        wiz.jump_step(true);
        assert_eq!(wiz.step, WizardStep::Preferences);
        wiz.jump_step(true);
        assert_eq!(wiz.step, WizardStep::PositiveTags);
        wiz.jump_step(false);
        assert_eq!(wiz.step, WizardStep::Preferences);
    }

    #[test]
    fn persist_onboarding_syncs_blocklist_and_prunes_unchecked_config_tags() {
        use std::os::unix::fs::PermissionsExt;

        let dir =
            std::env::temp_dir().join(format!("wallhaven-dl-onboard-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();

        let cfg_path = dir.join("config.toml");
        let blocklist_path = dir.join("blocklist.toml");
        let key_path = dir.join("api_key");

        let mut app_cfg = AppConfig::default();
        app_cfg.blocklist.tags = vec!["old_cfg_tag".to_string(), "kept_tag".to_string()];

        let outcome = OnboardingOutcome {
            positive_tags: vec!["anime".to_string()],
            negative_tags: vec!["kept_tag".to_string(), "new_tag".to_string()],
            res: "2560x1440".to_string(),
            ratio: "16x9".to_string(),
            purity: "011".to_string(),
            include_ai: false,
            backend: "awww".to_string(),
            new_api_key: Some("secret-token".to_string()),
        };

        persist_onboarding_to_paths(
            &mut app_cfg,
            &outcome,
            &cfg_path,
            &blocklist_path,
            Some(&key_path),
        )
        .unwrap();

        let saved_cfg = config::load_app_config_from_path(&cfg_path).unwrap();
        assert_eq!(saved_cfg.tui_initialized, Some(true));
        assert_eq!(saved_cfg.purity.as_deref(), Some("011"));
        assert_eq!(saved_cfg.categories.as_deref(), Some("111"));
        assert_eq!(saved_cfg.blocklist.tags, vec!["kept_tag".to_string()]);

        let saved_bl = blocklist::load_managed_blocklist_from_path(&blocklist_path).unwrap();
        assert_eq!(
            saved_bl.tags,
            vec!["kept_tag".to_string(), "new_tag".to_string()]
        );

        let mode = std::fs::metadata(&key_path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600);
        assert_eq!(std::fs::read_to_string(&key_path).unwrap(), "secret-token");

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn persist_onboarding_enables_all_categories_for_people_tags_when_unset() {
        let dir = std::env::temp_dir().join(format!(
            "wallhaven-dl-onboard-people-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();

        let cfg_path = dir.join("config.toml");
        let blocklist_path = dir.join("blocklist.toml");

        // SFW + people tag ("women") with unset categories -> enables "111"
        let mut cfg_unset = AppConfig::default();
        let outcome_people = OnboardingOutcome {
            positive_tags: vec!["women".to_string()],
            negative_tags: vec![],
            res: "1920x1080".to_string(),
            ratio: "16x9".to_string(),
            purity: "100".to_string(),
            include_ai: false,
            backend: "auto".to_string(),
            new_api_key: None,
        };
        persist_onboarding_to_paths(
            &mut cfg_unset,
            &outcome_people,
            &cfg_path,
            &blocklist_path,
            None,
        )
        .unwrap();
        assert_eq!(cfg_unset.categories.as_deref(), Some("111"));

        // Explicit categories already set -> preserved even with people tag
        let mut cfg_explicit = AppConfig {
            categories: Some("010".to_string()),
            ..Default::default()
        };
        persist_onboarding_to_paths(
            &mut cfg_explicit,
            &outcome_people,
            &cfg_path,
            &blocklist_path,
            None,
        )
        .unwrap();
        assert_eq!(cfg_explicit.categories.as_deref(), Some("010"));

        // SFW + non-people tag with unset categories -> stays None
        let mut cfg_non_people = AppConfig::default();
        let outcome_anime = OnboardingOutcome {
            positive_tags: vec!["anime".to_string()],
            ..outcome_people
        };
        persist_onboarding_to_paths(
            &mut cfg_non_people,
            &outcome_anime,
            &cfg_path,
            &blocklist_path,
            None,
        )
        .unwrap();
        assert_eq!(cfg_non_people.categories, None);

        let _ = std::fs::remove_dir_all(&dir);
    }
}
