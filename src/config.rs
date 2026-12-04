use serde::{Deserialize, Serialize};
use std::env;
use std::fs::{self, OpenOptions};
use std::io::{self, Read, Write};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::process;

const MAX_HISTORY_ENTRIES: usize = 50;

#[derive(Serialize, Deserialize, Debug, Default, Clone)]
pub struct BlocklistConfig {
    #[serde(default)]
    pub ids: Vec<String>,
    #[serde(default)]
    pub tags: Vec<String>,
}

#[derive(Serialize, Deserialize, Debug, Default, Clone)]
pub struct AppConfig {
    pub tui_initialized: Option<bool>,
    #[serde(default)]
    pub positive_tags: Vec<String>,
    pub output: Option<String>,
    pub limit: Option<usize>,
    pub sorting: Option<String>,
    pub range: Option<String>,
    pub categories: Option<String>,
    pub purity: Option<String>,
    pub res: Option<String>,
    pub ratio: Option<String>,
    pub resolutions: Option<String>,
    pub order: Option<String>,
    pub ai_art: Option<bool>,
    pub lang: Option<String>,
    pub no_notify: Option<bool>,
    pub backend: Option<String>,
    pub apply_cmd: Option<String>,
    pub monitor: Option<String>,
    pub transition_type: Option<String>,
    pub transition_pos: Option<String>,
    pub transition_step: Option<u32>,
    pub transition_fps: Option<u32>,
    #[serde(default)]
    pub blocklist: BlocklistConfig,
}

pub fn config_dir() -> PathBuf {
    if let Ok(xdg) = env::var("XDG_CONFIG_HOME")
        && !xdg.trim().is_empty()
    {
        return PathBuf::from(xdg).join("wallhaven-dl");
    }
    let home = env::var("HOME").unwrap_or_else(|_| ".".to_string());
    PathBuf::from(home).join(".config").join("wallhaven-dl")
}

pub fn cache_dir() -> PathBuf {
    if let Ok(xdg) = env::var("XDG_CACHE_HOME")
        && !xdg.trim().is_empty()
    {
        return PathBuf::from(xdg).join("wallhaven-dl");
    }
    let home = env::var("HOME").unwrap_or_else(|_| ".".to_string());
    PathBuf::from(home).join(".cache").join("wallhaven-dl")
}

pub fn state_dir() -> PathBuf {
    if let Ok(xdg) = env::var("XDG_STATE_HOME")
        && !xdg.trim().is_empty()
    {
        return PathBuf::from(xdg).join("wallhaven-dl");
    }
    let home = env::var("HOME").unwrap_or_else(|_| ".".to_string());
    PathBuf::from(home)
        .join(".local")
        .join("state")
        .join("wallhaven-dl")
}

pub fn default_wallpaper_dir() -> PathBuf {
    let home = env::var("HOME").unwrap_or_else(|_| ".".to_string());
    PathBuf::from(home).join("Pictures").join("Wallpapers")
}

pub fn expand_tilde(raw: &str) -> PathBuf {
    if raw == "~" {
        return PathBuf::from(env::var("HOME").unwrap_or_else(|_| ".".to_string()));
    }
    if let Some(rest) = raw.strip_prefix("~/") {
        let home = env::var("HOME").unwrap_or_else(|_| ".".to_string());
        return PathBuf::from(home).join(rest);
    }
    PathBuf::from(raw)
}

pub fn config_file() -> PathBuf {
    config_dir().join("config.toml")
}

pub fn blocklist_file() -> PathBuf {
    config_dir().join("blocklist.toml")
}

pub fn history_file() -> PathBuf {
    state_dir().join("history")
}

pub fn api_key_file() -> PathBuf {
    config_dir().join("api_key")
}

pub fn ensure_private_dir(path: &Path) -> io::Result<()> {
    if !path.exists() {
        fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(path)?;
    }
    fs::set_permissions(path, fs::Permissions::from_mode(0o700))?;
    Ok(())
}

pub fn preview_cache_dir() -> io::Result<PathBuf> {
    let dir = cache_dir().join("previews");
    ensure_private_dir(&dir)?;
    Ok(dir)
}

pub fn clear_preview_cache() -> io::Result<usize> {
    clear_cache_dir(&cache_dir().join("previews"))
}

pub fn clear_cache_dir(dir: &Path) -> io::Result<usize> {
    if !dir.exists() {
        return Ok(0);
    }
    let mut removed = 0usize;
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let path = entry.path();
        if path.is_file() && fs::remove_file(&path).is_ok() {
            removed += 1;
        }
    }
    Ok(removed)
}

pub fn load_app_config() -> Result<AppConfig, String> {
    load_app_config_from_path(&config_file())
}

pub fn load_app_config_from_path(path: &Path) -> Result<AppConfig, String> {
    if !path.exists() {
        return Ok(AppConfig::default());
    }
    let content = fs::read_to_string(path).map_err(|e| format!("{}: {}", path.display(), e))?;
    toml::from_str(&content).map_err(|e| format!("{}: {}", path.display(), e))
}

pub fn save_app_config_to_path(path: &Path, cfg: &AppConfig) -> io::Result<()> {
    let serialized = toml::to_string_pretty(cfg)
        .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e.to_string()))?;
    atomic_write_private(path, &serialized)
}

pub fn needs_onboarding(cfg: &AppConfig) -> bool {
    !config_file().exists() || cfg.tui_initialized != Some(true)
}

#[derive(Debug, PartialEq, Eq)]
pub enum KeySaveError {
    Empty,
    Io(String),
}

impl From<io::Error> for KeySaveError {
    fn from(err: io::Error) -> Self {
        Self::Io(err.to_string())
    }
}

/// Resolve the raw key argument: `-` reads the key from stdin to avoid shell history exposure.
pub fn read_key_input(raw_arg: &str) -> io::Result<String> {
    if raw_arg == "-" {
        let mut buf = String::new();
        io::stdin().read_to_string(&mut buf)?;
        Ok(buf)
    } else {
        Ok(raw_arg.to_string())
    }
}

pub fn save_api_key_securely(key: &str) -> Result<PathBuf, KeySaveError> {
    let key_path = api_key_file();
    save_api_key_to_path(&key_path, key)?;
    Ok(key_path)
}

pub fn save_api_key_to_path(key_path: &Path, key: &str) -> Result<(), KeySaveError> {
    let trimmed = key.trim();
    if trimmed.is_empty() {
        return Err(KeySaveError::Empty);
    }

    if let Some(parent) = key_path.parent() {
        ensure_private_dir(parent)?;
    }

    let mut file = OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o600)
        .open(key_path)?;
    // Always tighten permissions even when overwriting a pre-existing file.
    fs::set_permissions(key_path, fs::Permissions::from_mode(0o600))?;
    file.write_all(trimmed.as_bytes())?;
    file.flush()?;
    Ok(())
}

pub fn load_saved_api_key() -> Option<String> {
    load_api_key_from_path(&api_key_file())
}

fn load_api_key_from_path(path: &Path) -> Option<String> {
    fs::read_to_string(path)
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

fn atomic_write_private(path: &Path, content: &str) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        ensure_private_dir(parent)?;
    }
    let parent = path.parent().unwrap_or_else(|| Path::new("."));
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "file".to_string());
    let tmp = parent.join(format!(".{}.{}.part", name, process::id()));

    let res = (|| -> io::Result<()> {
        let mut f = OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .mode(0o600)
            .open(&tmp)?;
        fs::set_permissions(&tmp, fs::Permissions::from_mode(0o600))?;
        f.write_all(content.as_bytes())?;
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

pub fn record_applied_wallpaper(img_path: &Path) {
    let _ = record_applied_wallpaper_at(&history_file(), img_path);
}

pub fn record_applied_wallpaper_at(hist_path: &Path, img_path: &Path) -> io::Result<()> {
    let canonical = fs::canonicalize(img_path).unwrap_or_else(|_| img_path.to_path_buf());
    let entry = canonical.to_string_lossy().into_owned();
    let mut lines: Vec<String> = fs::read_to_string(hist_path)
        .ok()
        .map(|s| {
            s.lines()
                .map(str::trim)
                .filter(|l| !l.is_empty())
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default();

    if lines.last().map(String::as_str) != Some(entry.as_str()) {
        lines.push(entry);
    }
    if lines.len() > MAX_HISTORY_ENTRIES {
        let excess = lines.len() - MAX_HISTORY_ENTRIES;
        lines.drain(0..excess);
    }

    let mut payload = lines.join("\n");
    if !payload.is_empty() {
        payload.push('\n');
    }
    atomic_write_private(hist_path, &payload)
}

pub fn current_applied_wallpaper() -> Option<PathBuf> {
    current_applied_wallpaper_at(&history_file())
}

pub fn current_applied_wallpaper_at(hist_path: &Path) -> Option<PathBuf> {
    let content = fs::read_to_string(hist_path).ok()?;
    content
        .lines()
        .rev()
        .map(str::trim)
        .find(|l| !l.is_empty())
        .map(PathBuf::from)
}

pub fn pop_previous_wallpaper() -> io::Result<Option<PathBuf>> {
    pop_previous_wallpaper_at(&history_file())
}

pub fn pop_previous_wallpaper_at(hist_path: &Path) -> io::Result<Option<PathBuf>> {
    let Ok(content) = fs::read_to_string(hist_path) else {
        return Ok(None);
    };
    let mut lines: Vec<String> = content
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .map(str::to_string)
        .collect();

    if lines.len() < 2 {
        return Ok(None);
    }

    lines.pop();
    while let Some(candidate) = lines.last() {
        let path = PathBuf::from(candidate);
        if path.exists() {
            let mut payload = lines.join("\n");
            if !payload.is_empty() {
                payload.push('\n');
            }
            atomic_write_private(hist_path, &payload)?;
            return Ok(Some(path));
        }
        lines.pop();
    }

    atomic_write_private(hist_path, "")?;
    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_test_dir(tag: &str) -> PathBuf {
        let dir = env::temp_dir().join(format!("wallhaven-dl-cfg-test-{}-{}", tag, process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn save_api_key_rejects_empty_or_whitespace() {
        let dir = temp_test_dir("empty");
        let path = dir.join("api_key");
        assert_eq!(save_api_key_to_path(&path, ""), Err(KeySaveError::Empty));
        assert_eq!(
            save_api_key_to_path(&path, "   \n\t "),
            Err(KeySaveError::Empty)
        );
        assert!(!path.exists());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn save_api_key_tightens_existing_file_permissions() {
        let dir = temp_test_dir("perms");
        let path = dir.join("api_key");
        fs::write(&path, "old-key").unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o644)).unwrap();

        save_api_key_to_path(&path, "  new-secret-key \n").unwrap();

        let mode = fs::metadata(&path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600);
        assert_eq!(
            load_api_key_from_path(&path).as_deref(),
            Some("new-secret-key")
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn saves_and_loads_toml_config_with_positive_tags_and_blocklist() {
        let dir = temp_test_dir("toml");
        let cfg_path = dir.join("config.toml");
        let cfg = AppConfig {
            tui_initialized: Some(true),
            positive_tags: vec!["anime".to_string(), "cyberpunk".to_string()],
            limit: Some(10),
            sorting: Some("random".to_string()),
            res: Some("2560x1440".to_string()),
            ai_art: Some(false),
            no_notify: Some(true),
            backend: Some("hyprpaper".to_string()),
            transition_fps: Some(120),
            blocklist: BlocklistConfig {
                tags: vec!["furry".to_string(), "text".to_string()],
                ids: vec!["abc123".to_string()],
            },
            ..Default::default()
        };
        save_app_config_to_path(&cfg_path, &cfg).unwrap();

        let loaded = load_app_config_from_path(&cfg_path).unwrap();
        assert_eq!(loaded.tui_initialized, Some(true));
        assert_eq!(loaded.positive_tags, vec!["anime", "cyberpunk"]);
        assert_eq!(loaded.limit, Some(10));
        assert_eq!(loaded.sorting.as_deref(), Some("random"));
        assert_eq!(loaded.res.as_deref(), Some("2560x1440"));
        assert_eq!(loaded.ai_art, Some(false));
        assert_eq!(loaded.no_notify, Some(true));
        assert_eq!(loaded.backend.as_deref(), Some("hyprpaper"));
        assert_eq!(loaded.transition_fps, Some(120));
        assert_eq!(loaded.blocklist.tags, vec!["furry", "text"]);
        assert_eq!(loaded.blocklist.ids, vec!["abc123"]);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn history_records_and_rolls_back_to_previous_existing_wallpaper() {
        let dir = temp_test_dir("history");
        let hist = dir.join("history");
        let w1 = dir.join("w1.jpg");
        let w2 = dir.join("w2.jpg");
        let w3 = dir.join("w3.jpg");
        fs::write(&w1, b"1").unwrap();
        fs::write(&w2, b"2").unwrap();
        fs::write(&w3, b"3").unwrap();

        record_applied_wallpaper_at(&hist, &w1).unwrap();
        record_applied_wallpaper_at(&hist, &w2).unwrap();
        record_applied_wallpaper_at(&hist, &w3).unwrap();

        fs::remove_file(&w2).unwrap();
        let prev = pop_previous_wallpaper_at(&hist).unwrap();
        assert_eq!(prev, Some(fs::canonicalize(&w1).unwrap()));
        assert_eq!(pop_previous_wallpaper_at(&hist).unwrap(), None);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn clear_cache_dir_removes_files_only() {
        let dir = temp_test_dir("cache");
        fs::write(dir.join("thumb-a.jpg"), b"a").unwrap();
        fs::write(dir.join("thumb-b.jpg"), b"b").unwrap();
        assert_eq!(clear_cache_dir(&dir).unwrap(), 2);
        assert_eq!(clear_cache_dir(&dir).unwrap(), 0);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn expand_tilde_handles_bare_tilde_subpath_and_absolute() {
        let home = env::var("HOME").unwrap_or_else(|_| ".".to_string());
        assert_eq!(expand_tilde("~"), PathBuf::from(&home));
        assert_eq!(
            expand_tilde("~/Pictures/Walls"),
            PathBuf::from(&home).join("Pictures/Walls")
        );
        assert_eq!(
            expand_tilde("/var/tmp/walls"),
            PathBuf::from("/var/tmp/walls")
        );
    }

    #[test]
    fn history_deduplicates_consecutive_and_caps_at_50() {
        let dir = temp_test_dir("hist_cap");
        let hist = dir.join("history");

        for i in 0..55 {
            let p = dir.join(format!("wall-{}.jpg", i));
            fs::write(&p, b"img").unwrap();
            record_applied_wallpaper_at(&hist, &p).unwrap();
            // Recording the same wallpaper consecutively must be deduplicated.
            record_applied_wallpaper_at(&hist, &p).unwrap();
        }

        let content = fs::read_to_string(&hist).unwrap();
        let lines: Vec<&str> = content.lines().collect();
        assert_eq!(lines.len(), MAX_HISTORY_ENTRIES);
        assert!(lines[0].ends_with("wall-5.jpg"));
        assert!(lines.last().unwrap().ends_with("wall-54.jpg"));
        assert!(!lines.iter().any(|l| l.ends_with("wall-0.jpg")));
        assert!(lines.windows(2).all(|w| w[0] != w[1]));
        let _ = fs::remove_dir_all(&dir);
    }
}
