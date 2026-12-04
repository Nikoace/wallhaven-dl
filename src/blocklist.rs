use crate::api::WallpaperInfo;
use crate::config::{self, BlocklistConfig};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::Path;
use std::process;

#[derive(Serialize, Deserialize, Debug, Default, Clone, PartialEq, Eq)]
pub struct BlocklistFile {
    #[serde(default)]
    pub ids: Vec<String>,
    #[serde(default)]
    pub tags: Vec<String>,
}

#[derive(Debug, Default, Clone)]
pub struct EffectiveBlocklist {
    pub ids: HashSet<String>,
    pub tags: Vec<String>,
}

/// Normalize a Wallhaven wallpaper ID from a bare ID, URL (`https://wallhaven.cc/w/<id>`),
/// short URL (`https://whvn.cc/<id>`), or local filename (`wallhaven-<id>-1920x1080.png`).
pub fn normalize_wallpaper_id(raw: &str) -> Option<String> {
    let trimmed = raw.trim().trim_end_matches('/');
    if trimmed.is_empty() {
        return None;
    }

    let candidate = if let Some(rest) = trimmed.rsplit('/').next() {
        rest
    } else {
        trimmed
    };

    // Strip query string or fragment if URL contained any.
    let candidate = candidate.split(['?', '#']).next().unwrap_or(candidate);

    // Strip `wallhaven-<id>-<res>.<ext>` or `wallhaven-<id>.<ext>` pattern.
    let candidate = if let Some(after) = candidate.strip_prefix("wallhaven-") {
        after.split(['-', '.']).next().unwrap_or(after)
    } else {
        candidate.split('.').next().unwrap_or(candidate)
    };

    let normalized = candidate.trim().to_ascii_lowercase();
    if normalized.is_empty()
        || normalized.len() > 32
        || !normalized.bytes().all(|b| b.is_ascii_alphanumeric())
    {
        return None;
    }
    Some(normalized)
}

/// Normalize a blocked tag or keyword (strip leading `-` / `#`, collapse whitespace, lowercase).
pub fn normalize_tag(raw: &str) -> Option<String> {
    let cleaned = raw
        .trim()
        .trim_start_matches(['-', '#'])
        .trim()
        .to_ascii_lowercase();
    if cleaned.is_empty() {
        return None;
    }
    Some(cleaned)
}

pub fn load_managed_blocklist() -> Result<BlocklistFile, String> {
    load_managed_blocklist_from_path(&config::blocklist_file())
}

pub fn load_managed_blocklist_from_path(path: &Path) -> Result<BlocklistFile, String> {
    if !path.exists() {
        return Ok(BlocklistFile::default());
    }
    let content = fs::read_to_string(path).map_err(|e| format!("{}: {}", path.display(), e))?;
    toml::from_str(&content).map_err(|e| format!("{}: {}", path.display(), e))
}

pub fn save_managed_blocklist_to_path(path: &Path, data: &BlocklistFile) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        config::ensure_private_dir(parent)?;
    }
    let serialized = toml::to_string_pretty(data)
        .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e.to_string()))?;

    let parent = path.parent().unwrap_or_else(|| Path::new("."));
    let tmp = parent.join(format!(".blocklist.toml.{}.part", process::id()));

    let res = (|| -> io::Result<()> {
        let mut f = OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .mode(0o600)
            .open(&tmp)?;
        fs::set_permissions(&tmp, fs::Permissions::from_mode(0o600))?;
        f.write_all(serialized.as_bytes())?;
        f.flush()?;
        drop(f);
        fs::rename(&tmp, path)?;
        Ok(())
    })();

    if res.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    res
}

pub fn add_blocked_ids(path: &Path, raw_ids: &[String]) -> Result<Vec<String>, String> {
    let mut data = load_managed_blocklist_from_path(path)?;
    let mut added = Vec::new();
    for raw in raw_ids {
        let id = normalize_wallpaper_id(raw)
            .ok_or_else(|| format!("invalid wallpaper ID or URL: '{}'", raw))?;
        if !data
            .ids
            .iter()
            .any(|existing| existing.eq_ignore_ascii_case(&id))
        {
            data.ids.push(id.clone());
            added.push(id);
        }
    }
    data.ids.sort();
    save_managed_blocklist_to_path(path, &data).map_err(|e| e.to_string())?;
    Ok(added)
}

pub fn remove_blocked_ids(path: &Path, raw_ids: &[String]) -> Result<Vec<String>, String> {
    let mut data = load_managed_blocklist_from_path(path)?;
    let mut removed = Vec::new();
    for raw in raw_ids {
        let id = normalize_wallpaper_id(raw)
            .ok_or_else(|| format!("invalid wallpaper ID or URL: '{}'", raw))?;
        let before = data.ids.len();
        data.ids
            .retain(|existing| !existing.eq_ignore_ascii_case(&id));
        if data.ids.len() != before {
            removed.push(id);
        }
    }
    save_managed_blocklist_to_path(path, &data).map_err(|e| e.to_string())?;
    Ok(removed)
}

pub fn add_blocked_tags(path: &Path, raw_tags: &[String]) -> Result<Vec<String>, String> {
    let mut data = load_managed_blocklist_from_path(path)?;
    let mut added = Vec::new();
    for raw in raw_tags {
        let tag = normalize_tag(raw).ok_or_else(|| format!("invalid tag: '{}'", raw))?;
        if !data
            .tags
            .iter()
            .any(|existing| existing.eq_ignore_ascii_case(&tag))
        {
            data.tags.push(tag.clone());
            added.push(tag);
        }
    }
    data.tags.sort();
    save_managed_blocklist_to_path(path, &data).map_err(|e| e.to_string())?;
    Ok(added)
}

pub fn remove_blocked_tags(path: &Path, raw_tags: &[String]) -> Result<Vec<String>, String> {
    let mut data = load_managed_blocklist_from_path(path)?;
    let mut removed = Vec::new();
    for raw in raw_tags {
        let tag = normalize_tag(raw).ok_or_else(|| format!("invalid tag: '{}'", raw))?;
        let before = data.tags.len();
        data.tags
            .retain(|existing| !existing.eq_ignore_ascii_case(&tag));
        if data.tags.len() != before {
            removed.push(tag);
        }
    }
    save_managed_blocklist_to_path(path, &data).map_err(|e| e.to_string())?;
    Ok(removed)
}

pub fn build_effective_blocklist(
    cfg_section: &BlocklistConfig,
    managed: &BlocklistFile,
    cli_excludes: &[String],
) -> EffectiveBlocklist {
    let mut ids = HashSet::new();
    for raw in cfg_section.ids.iter().chain(managed.ids.iter()) {
        if let Some(id) = normalize_wallpaper_id(raw) {
            ids.insert(id);
        }
    }

    let mut tags = Vec::new();
    let mut seen_tags = HashSet::new();
    for raw in cfg_section
        .tags
        .iter()
        .chain(managed.tags.iter())
        .chain(cli_excludes.iter())
    {
        if let Some(tag) = normalize_tag(raw)
            && seen_tags.insert(tag.clone())
        {
            tags.push(tag);
        }
    }

    EffectiveBlocklist { ids, tags }
}

/// Append Wallhaven `-tag` exclusions to a search query without duplicating terms.
pub fn apply_tag_exclusions(query: Option<&str>, blocked_tags: &[String]) -> Option<String> {
    let mut parts: Vec<String> = Vec::new();
    let base = query.map(str::trim).filter(|s| !s.is_empty());
    let base_lower = base.map(|s| s.to_ascii_lowercase()).unwrap_or_default();

    if let Some(q) = base {
        parts.push(q.to_string());
    }

    for tag in blocked_tags {
        let term = if tag.contains(char::is_whitespace) {
            format!("-\"{}\"", tag)
        } else {
            format!("-{}", tag)
        };
        if !base_lower.contains(&term.to_ascii_lowercase()) {
            parts.push(term);
        }
    }

    if parts.is_empty() {
        None
    } else {
        Some(parts.join(" "))
    }
}

/// Filter out wallpapers whose IDs are in `blocked_ids`. Returns count removed.
pub fn filter_blocked_wallpapers(
    items: &mut Vec<WallpaperInfo>,
    blocked_ids: &HashSet<String>,
) -> usize {
    if blocked_ids.is_empty() {
        return 0;
    }
    let before = items.len();
    items.retain(|w| !blocked_ids.contains(&w.id.to_ascii_lowercase()));
    before - items.len()
}

pub fn extract_id_from_local_path(path: &Path) -> Option<String> {
    let name = path.file_name()?.to_str()?;
    if name.starts_with("wallhaven-") {
        normalize_wallpaper_id(name)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::env;

    fn temp_path(tag: &str) -> std::path::PathBuf {
        let dir =
            env::temp_dir().join(format!("wallhaven-dl-block-test-{}-{}", tag, process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir.join("blocklist.toml")
    }

    #[test]
    fn normalizes_ids_from_bare_url_and_filename() {
        assert_eq!(normalize_wallpaper_id("6oxgp6").as_deref(), Some("6oxgp6"));
        assert_eq!(
            normalize_wallpaper_id("https://wallhaven.cc/w/9Mjoy1").as_deref(),
            Some("9mjoy1")
        );
        assert_eq!(
            normalize_wallpaper_id("https://whvn.cc/ab12cd/").as_deref(),
            Some("ab12cd")
        );
        assert_eq!(
            normalize_wallpaper_id("wallhaven-xyz99-2560x1440.png").as_deref(),
            Some("xyz99")
        );
        assert_eq!(normalize_wallpaper_id("   "), None);
        assert_eq!(normalize_wallpaper_id("bad!id"), None);
    }

    #[test]
    fn applies_tag_exclusions_with_quoting_and_dedup() {
        let tags = vec!["furry".to_string(), "anime girls".to_string()];
        let q = apply_tag_exclusions(Some("cyberpunk -furry"), &tags);
        assert_eq!(q.as_deref(), Some("cyberpunk -furry -\"anime girls\""));

        let q_only = apply_tag_exclusions(None, &tags);
        assert_eq!(q_only.as_deref(), Some("-furry -\"anime girls\""));

        assert_eq!(apply_tag_exclusions(None, &[]), None);
    }

    #[test]
    fn add_and_remove_blocklist_persists_cleanly() {
        let path = temp_path("crud");
        let added = add_blocked_ids(
            &path,
            &[
                "https://wallhaven.cc/w/abc123".to_string(),
                "abc123".to_string(),
            ],
        )
        .unwrap();
        assert_eq!(added, vec!["abc123"]);

        let added_tags =
            add_blocked_tags(&path, &["-Text".to_string(), "#AI Art".to_string()]).unwrap();
        assert_eq!(added_tags, vec!["text", "ai art"]);

        let loaded = load_managed_blocklist_from_path(&path).unwrap();
        assert_eq!(loaded.ids, vec!["abc123"]);
        assert_eq!(loaded.tags, vec!["ai art", "text"]);

        let removed = remove_blocked_ids(&path, &["ABC123".to_string()]).unwrap();
        assert_eq!(removed, vec!["abc123"]);
        assert!(
            load_managed_blocklist_from_path(&path)
                .unwrap()
                .ids
                .is_empty()
        );

        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn filters_blocked_ids_case_insensitively() {
        let mut items = vec![
            WallpaperInfo {
                id: "AbC123".to_string(),
                ..Default::default()
            },
            WallpaperInfo {
                id: "KeepMe".to_string(),
                ..Default::default()
            },
        ];
        let mut blocked = HashSet::new();
        blocked.insert("abc123".to_string());
        assert_eq!(filter_blocked_wallpapers(&mut items, &blocked), 1);
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].id, "KeepMe");
    }

    #[test]
    fn remove_blocked_tags_and_merge_effective_blocklist() {
        let path = temp_path("tags_merge");
        add_blocked_tags(&path, &["furry".to_string(), "text".to_string()]).unwrap();
        let removed = remove_blocked_tags(&path, &["-FURRY".to_string()]).unwrap();
        assert_eq!(removed, vec!["furry"]);

        let managed = load_managed_blocklist_from_path(&path).unwrap();
        assert_eq!(managed.tags, vec!["text"]);

        let cfg_section = BlocklistConfig {
            ids: vec!["https://wallhaven.cc/w/IdOne".to_string()],
            tags: vec!["Text".to_string(), "gore".to_string()],
        };
        let eff = build_effective_blocklist(&cfg_section, &managed, &["#AI Art".to_string()]);
        assert!(eff.ids.contains("idone"));
        assert_eq!(eff.tags, vec!["text", "gore", "ai art"]);

        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn extract_id_from_local_path_matches_wallhaven_prefix_only() {
        assert_eq!(
            extract_id_from_local_path(Path::new("/tmp/wallhaven-AbC123-1920x1080.png")).as_deref(),
            Some("abc123")
        );
        assert_eq!(
            extract_id_from_local_path(Path::new("/tmp/custom-wallpaper.png")),
            None
        );
    }
}
