use crate::i18n::I18n;
use std::collections::HashSet;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CatalogTag {
    pub tag: &'static str,
    pub category: &'static str,
}

pub const WALLHAVEN_TAG_CATALOG: &[CatalogTag] = &[
    // People & Beauty (18)
    CatalogTag {
        tag: "women",
        category: "people",
    },
    CatalogTag {
        tag: "asian",
        category: "people",
    },
    CatalogTag {
        tag: "portrait",
        category: "people",
    },
    CatalogTag {
        tag: "model",
        category: "people",
    },
    CatalogTag {
        tag: "cosplay",
        category: "people",
    },
    CatalogTag {
        tag: "brunette",
        category: "people",
    },
    CatalogTag {
        tag: "blonde",
        category: "people",
    },
    CatalogTag {
        tag: "long hair",
        category: "people",
    },
    CatalogTag {
        tag: "bikini",
        category: "people",
    },
    CatalogTag {
        tag: "lingerie",
        category: "people",
    },
    CatalogTag {
        tag: "legs",
        category: "people",
    },
    CatalogTag {
        tag: "eyes",
        category: "people",
    },
    CatalogTag {
        tag: "fashion",
        category: "people",
    },
    CatalogTag {
        tag: "actress",
        category: "people",
    },
    CatalogTag {
        tag: "k-pop",
        category: "people",
    },
    CatalogTag {
        tag: "japanese",
        category: "people",
    },
    CatalogTag {
        tag: "korean",
        category: "people",
    },
    CatalogTag {
        tag: "chinese",
        category: "people",
    },
    // Anime (14)
    CatalogTag {
        tag: "anime",
        category: "anime",
    },
    CatalogTag {
        tag: "anime girls",
        category: "anime",
    },
    CatalogTag {
        tag: "anime boys",
        category: "anime",
    },
    CatalogTag {
        tag: "manga",
        category: "anime",
    },
    CatalogTag {
        tag: "vtuber",
        category: "anime",
    },
    CatalogTag {
        tag: "studio ghibli",
        category: "anime",
    },
    CatalogTag {
        tag: "mecha",
        category: "anime",
    },
    CatalogTag {
        tag: "chibi",
        category: "anime",
    },
    CatalogTag {
        tag: "kawaii",
        category: "anime",
    },
    CatalogTag {
        tag: "katana",
        category: "anime",
    },
    CatalogTag {
        tag: "samurai",
        category: "anime",
    },
    CatalogTag {
        tag: "fox girl",
        category: "anime",
    },
    CatalogTag {
        tag: "cat girl",
        category: "anime",
    },
    CatalogTag {
        tag: "schoolgirl",
        category: "anime",
    },
    // Games (13)
    CatalogTag {
        tag: "video games",
        category: "games",
    },
    CatalogTag {
        tag: "genshin impact",
        category: "games",
    },
    CatalogTag {
        tag: "cyberpunk 2077",
        category: "games",
    },
    CatalogTag {
        tag: "elden ring",
        category: "games",
    },
    CatalogTag {
        tag: "final fantasy",
        category: "games",
    },
    CatalogTag {
        tag: "league of legends",
        category: "games",
    },
    CatalogTag {
        tag: "valorant",
        category: "games",
    },
    CatalogTag {
        tag: "pokemon",
        category: "games",
    },
    CatalogTag {
        tag: "zelda",
        category: "games",
    },
    CatalogTag {
        tag: "halo",
        category: "games",
    },
    CatalogTag {
        tag: "witcher",
        category: "games",
    },
    CatalogTag {
        tag: "honkai star rail",
        category: "games",
    },
    CatalogTag {
        tag: "nier automata",
        category: "games",
    },
    // Nature (20)
    CatalogTag {
        tag: "landscape",
        category: "nature",
    },
    CatalogTag {
        tag: "nature",
        category: "nature",
    },
    CatalogTag {
        tag: "scenery",
        category: "nature",
    },
    CatalogTag {
        tag: "forest",
        category: "nature",
    },
    CatalogTag {
        tag: "mountains",
        category: "nature",
    },
    CatalogTag {
        tag: "ocean",
        category: "nature",
    },
    CatalogTag {
        tag: "sunset",
        category: "nature",
    },
    CatalogTag {
        tag: "sunrise",
        category: "nature",
    },
    CatalogTag {
        tag: "rain",
        category: "nature",
    },
    CatalogTag {
        tag: "sakura",
        category: "nature",
    },
    CatalogTag {
        tag: "snow",
        category: "nature",
    },
    CatalogTag {
        tag: "winter",
        category: "nature",
    },
    CatalogTag {
        tag: "autumn",
        category: "nature",
    },
    CatalogTag {
        tag: "beach",
        category: "nature",
    },
    CatalogTag {
        tag: "waterfall",
        category: "nature",
    },
    CatalogTag {
        tag: "lake",
        category: "nature",
    },
    CatalogTag {
        tag: "sky",
        category: "nature",
    },
    CatalogTag {
        tag: "clouds",
        category: "nature",
    },
    CatalogTag {
        tag: "flowers",
        category: "nature",
    },
    CatalogTag {
        tag: "aurora",
        category: "nature",
    },
    // Sci-Fi & Fantasy (14)
    CatalogTag {
        tag: "cyberpunk",
        category: "scifi",
    },
    CatalogTag {
        tag: "sci-fi",
        category: "scifi",
    },
    CatalogTag {
        tag: "space",
        category: "scifi",
    },
    CatalogTag {
        tag: "fantasy",
        category: "scifi",
    },
    CatalogTag {
        tag: "astronaut",
        category: "scifi",
    },
    CatalogTag {
        tag: "galaxy",
        category: "scifi",
    },
    CatalogTag {
        tag: "nebula",
        category: "scifi",
    },
    CatalogTag {
        tag: "planet",
        category: "scifi",
    },
    CatalogTag {
        tag: "spaceship",
        category: "scifi",
    },
    CatalogTag {
        tag: "dragon",
        category: "scifi",
    },
    CatalogTag {
        tag: "knight",
        category: "scifi",
    },
    CatalogTag {
        tag: "magic",
        category: "scifi",
    },
    CatalogTag {
        tag: "futuristic",
        category: "scifi",
    },
    CatalogTag {
        tag: "steampunk",
        category: "scifi",
    },
    // City & Arch (10)
    CatalogTag {
        tag: "cityscape",
        category: "city",
    },
    CatalogTag {
        tag: "architecture",
        category: "city",
    },
    CatalogTag {
        tag: "tokyo",
        category: "city",
    },
    CatalogTag {
        tag: "japan",
        category: "city",
    },
    CatalogTag {
        tag: "street",
        category: "city",
    },
    CatalogTag {
        tag: "bridge",
        category: "city",
    },
    CatalogTag {
        tag: "castle",
        category: "city",
    },
    CatalogTag {
        tag: "temple",
        category: "city",
    },
    CatalogTag {
        tag: "ruins",
        category: "city",
    },
    CatalogTag {
        tag: "interior",
        category: "city",
    },
    // Art & Design (14)
    CatalogTag {
        tag: "artwork",
        category: "art",
    },
    CatalogTag {
        tag: "digital art",
        category: "art",
    },
    CatalogTag {
        tag: "illustration",
        category: "art",
    },
    CatalogTag {
        tag: "minimalism",
        category: "art",
    },
    CatalogTag {
        tag: "abstract",
        category: "art",
    },
    CatalogTag {
        tag: "pixel art",
        category: "art",
    },
    CatalogTag {
        tag: "3d",
        category: "art",
    },
    CatalogTag {
        tag: "concept art",
        category: "art",
    },
    CatalogTag {
        tag: "vector",
        category: "art",
    },
    CatalogTag {
        tag: "low poly",
        category: "art",
    },
    CatalogTag {
        tag: "isometric",
        category: "art",
    },
    CatalogTag {
        tag: "oil painting",
        category: "art",
    },
    CatalogTag {
        tag: "watercolor",
        category: "art",
    },
    CatalogTag {
        tag: "surreal",
        category: "art",
    },
    // Vehicles (7)
    CatalogTag {
        tag: "cars",
        category: "vehicles",
    },
    CatalogTag {
        tag: "supercars",
        category: "vehicles",
    },
    CatalogTag {
        tag: "jdm",
        category: "vehicles",
    },
    CatalogTag {
        tag: "motorcycle",
        category: "vehicles",
    },
    CatalogTag {
        tag: "aircraft",
        category: "vehicles",
    },
    CatalogTag {
        tag: "trains",
        category: "vehicles",
    },
    CatalogTag {
        tag: "tank",
        category: "vehicles",
    },
    // Animals (8)
    CatalogTag {
        tag: "animals",
        category: "animals",
    },
    CatalogTag {
        tag: "cat",
        category: "animals",
    },
    CatalogTag {
        tag: "dog",
        category: "animals",
    },
    CatalogTag {
        tag: "wolf",
        category: "animals",
    },
    CatalogTag {
        tag: "fox",
        category: "animals",
    },
    CatalogTag {
        tag: "bird",
        category: "animals",
    },
    CatalogTag {
        tag: "tiger",
        category: "animals",
    },
    CatalogTag {
        tag: "wildlife",
        category: "animals",
    },
    // Mood & Photo (16)
    CatalogTag {
        tag: "dark",
        category: "mood",
    },
    CatalogTag {
        tag: "night",
        category: "mood",
    },
    CatalogTag {
        tag: "moon",
        category: "mood",
    },
    CatalogTag {
        tag: "stars",
        category: "mood",
    },
    CatalogTag {
        tag: "milky way",
        category: "mood",
    },
    CatalogTag {
        tag: "neon",
        category: "mood",
    },
    CatalogTag {
        tag: "synthwave",
        category: "mood",
    },
    CatalogTag {
        tag: "vaporwave",
        category: "mood",
    },
    CatalogTag {
        tag: "retro",
        category: "mood",
    },
    CatalogTag {
        tag: "photography",
        category: "mood",
    },
    CatalogTag {
        tag: "black and white",
        category: "mood",
    },
    CatalogTag {
        tag: "amoled",
        category: "mood",
    },
    CatalogTag {
        tag: "fog",
        category: "mood",
    },
    CatalogTag {
        tag: "lightning",
        category: "mood",
    },
    CatalogTag {
        tag: "cozy",
        category: "mood",
    },
    CatalogTag {
        tag: "lofi",
        category: "mood",
    },
];

/// Look up the catalog category key for a tag (case-insensitive).
pub fn category_for_tag(tag: &str) -> Option<&'static str> {
    WALLHAVEN_TAG_CATALOG
        .iter()
        .find(|entry| entry.tag.eq_ignore_ascii_case(tag))
        .map(|entry| entry.category)
}

/// Match a tag against a whitespace-separated query across tag name, localized label,
/// category key, and localized category label.
pub fn matches_tag_filter(tag: &str, category_key: Option<&str>, query: &str, tr: &I18n) -> bool {
    let trimmed = query.trim();
    if trimmed.is_empty() {
        return true;
    }

    let tag_lower = tag.to_lowercase();
    let label_lower = tr
        .tui_tag_labels
        .get(&tag_lower)
        .map(|s| s.to_lowercase())
        .unwrap_or_default();
    let cat_key_lower = category_key.map(str::to_lowercase).unwrap_or_default();
    let cat_label_lower = category_key
        .and_then(|c| tr.tui_tag_categories.get(c))
        .map(|s| s.to_lowercase())
        .unwrap_or_default();

    trimmed.split_whitespace().all(|tok| {
        let tok_lower = tok.to_lowercase();
        tag_lower.contains(&tok_lower)
            || label_lower.contains(&tok_lower)
            || cat_key_lower.contains(&tok_lower)
            || cat_label_lower.contains(&tok_lower)
    })
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PickerEntryKind {
    BuiltInTop,
    BuiltInHot,
    BuiltInLocal,
    Tag {
        tag: String,
        category: Option<&'static str>,
        pinned: bool,
    },
}

#[derive(Debug, Clone, Default)]
pub struct TagPickerState {
    pub query: String,
    pub cursor: usize,
}

fn matches_builtin(en_key: &str, localized: &str, query: &str) -> bool {
    let trimmed = query.trim();
    if trimmed.is_empty() {
        return true;
    }
    let en_lower = en_key.to_lowercase();
    let loc_lower = localized.to_lowercase();
    trimmed.split_whitespace().all(|tok| {
        let tok_lower = tok.to_lowercase();
        en_lower.contains(&tok_lower) || loc_lower.contains(&tok_lower)
    })
}

/// Build the ordered list of entries for the Browse-mode Quick Tag/Tab Picker:
/// built-in tabs first, then pinned positive tags, then remaining catalog tags.
pub fn build_picker_entries(
    query: &str,
    positive_tags: &[String],
    tr: &I18n,
) -> Vec<PickerEntryKind> {
    let mut entries = Vec::new();

    if matches_builtin("top", &tr.tui_tab_top, query) {
        entries.push(PickerEntryKind::BuiltInTop);
    }
    if matches_builtin("hot", &tr.tui_tab_hot, query) {
        entries.push(PickerEntryKind::BuiltInHot);
    }
    if matches_builtin("local", &tr.tui_tab_local, query) {
        entries.push(PickerEntryKind::BuiltInLocal);
    }

    let mut seen_lower: HashSet<String> = HashSet::new();
    for tag in positive_tags {
        let cat = category_for_tag(tag);
        if seen_lower.insert(tag.to_lowercase()) && matches_tag_filter(tag, cat, query, tr) {
            entries.push(PickerEntryKind::Tag {
                tag: tag.clone(),
                category: cat,
                pinned: true,
            });
        }
    }

    for entry in WALLHAVEN_TAG_CATALOG {
        let lower = entry.tag.to_lowercase();
        if !seen_lower.contains(&lower)
            && matches_tag_filter(entry.tag, Some(entry.category), query, tr)
        {
            seen_lower.insert(lower);
            entries.push(PickerEntryKind::Tag {
                tag: entry.tag.to_string(),
                category: Some(entry.category),
                pinned: false,
            });
        }
    }

    entries
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tui::onboarding::PRESET_NEGATIVE_TAGS;
    use std::collections::HashSet;

    #[test]
    fn catalog_has_no_duplicate_tags_and_expected_size() {
        let mut seen = HashSet::new();
        for entry in WALLHAVEN_TAG_CATALOG {
            let lower = entry.tag.to_ascii_lowercase();
            assert!(seen.insert(lower), "duplicate catalog tag: '{}'", entry.tag);
        }
        assert_eq!(WALLHAVEN_TAG_CATALOG.len(), 134);
    }

    #[test]
    fn all_catalog_and_negative_tags_have_locale_labels_and_categories() {
        let en = I18n::load(Some("en"));
        let zh = I18n::load(Some("zh_CN"));

        for entry in WALLHAVEN_TAG_CATALOG {
            assert!(
                en.tui_tag_labels.contains_key(entry.tag),
                "missing en label for '{}'",
                entry.tag
            );
            assert!(
                zh.tui_tag_labels.contains_key(entry.tag),
                "missing zh label for '{}'",
                entry.tag
            );
            assert!(
                en.tui_tag_categories.contains_key(entry.category),
                "missing en category '{}'",
                entry.category
            );
            assert!(
                zh.tui_tag_categories.contains_key(entry.category),
                "missing zh category '{}'",
                entry.category
            );
        }

        for neg in PRESET_NEGATIVE_TAGS {
            assert!(
                en.tui_tag_labels.contains_key(*neg),
                "missing en negative tag label for '{}'",
                neg
            );
            assert!(
                zh.tui_tag_labels.contains_key(*neg),
                "missing zh negative tag label for '{}'",
                neg
            );
        }
    }

    #[test]
    fn matches_tag_filter_supports_english_chinese_category_and_multi_token() {
        let en = I18n::load(Some("en"));
        let zh = I18n::load(Some("zh_CN"));

        // Empty query matches everything
        assert!(matches_tag_filter("women", Some("people"), "  ", &zh));

        // English tag substring
        assert!(matches_tag_filter("women", Some("people"), "wom", &en));
        assert!(!matches_tag_filter("women", Some("people"), "cyber", &en));

        // Chinese localized label lookup without CJK literals in source
        let zh_women = zh.tui_tag_labels.get("women").unwrap();
        assert!(matches_tag_filter("women", Some("people"), zh_women, &zh));

        // Category label match
        let zh_people_cat = zh.tui_tag_categories.get("people").unwrap();
        assert!(matches_tag_filter(
            "asian",
            Some("people"),
            zh_people_cat,
            &zh
        ));

        // Multi-token AND match across category + tag
        let query = format!("{} asia", zh_people_cat);
        assert!(matches_tag_filter("asian", Some("people"), &query, &zh));
        assert!(!matches_tag_filter("women", Some("people"), &query, &zh));
    }

    #[test]
    fn build_picker_entries_orders_builtins_then_pinned_then_catalog() {
        let en = I18n::load(Some("en"));
        let pinned = vec!["women".to_string(), "my-custom".to_string()];
        let all = build_picker_entries("", &pinned, &en);

        assert_eq!(all[0], PickerEntryKind::BuiltInTop);
        assert_eq!(all[1], PickerEntryKind::BuiltInHot);
        assert_eq!(all[2], PickerEntryKind::BuiltInLocal);
        assert_eq!(
            all[3],
            PickerEntryKind::Tag {
                tag: "women".to_string(),
                category: Some("people"),
                pinned: true,
            }
        );
        assert_eq!(
            all[4],
            PickerEntryKind::Tag {
                tag: "my-custom".to_string(),
                category: None,
                pinned: true,
            }
        );

        // "women" must not appear twice as unpinned later
        let women_count = all
            .iter()
            .filter(|e| matches!(e, PickerEntryKind::Tag { tag, .. } if tag == "women"))
            .count();
        assert_eq!(women_count, 1);

        // Filtered search
        let filtered = build_picker_entries("women", &pinned, &en);
        assert_eq!(
            filtered,
            vec![PickerEntryKind::Tag {
                tag: "women".to_string(),
                category: Some("people"),
                pinned: true,
            }]
        );
    }

    #[test]
    fn mixed_case_positive_tags_match_localized_labels() {
        let zh = I18n::load(Some("zh_CN"));
        let zh_anime = zh.tui_tag_labels.get("anime").unwrap();
        let zh_women = zh.tui_tag_labels.get("women").unwrap();

        assert!(matches_tag_filter("Anime", Some("anime"), zh_anime, &zh));
        assert!(matches_tag_filter("Women", Some("people"), zh_women, &zh));

        let pinned = vec!["Anime".to_string(), "Women".to_string()];
        let anime_entries = build_picker_entries(zh_anime, &pinned, &zh);
        assert!(anime_entries.contains(&PickerEntryKind::Tag {
            tag: "Anime".to_string(),
            category: Some("anime"),
            pinned: true,
        }));

        let women_entries = build_picker_entries(zh_women, &pinned, &zh);
        assert!(women_entries.contains(&PickerEntryKind::Tag {
            tag: "Women".to_string(),
            category: Some("people"),
            pinned: true,
        }));
    }
}
