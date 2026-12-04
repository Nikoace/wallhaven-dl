use crate::config::{self, AppConfig};
use crate::theme::{self, Rgb};
use clap::{Parser, ValueEnum};
use std::path::PathBuf;

#[derive(ValueEnum, Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sorting {
    Toplist,
    Hot,
    Views,
    Favorites,
    Random,
    #[value(name = "date_added")]
    DateAdded,
}

impl Sorting {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Toplist => "toplist",
            Self::Hot => "hot",
            Self::Views => "views",
            Self::Favorites => "favorites",
            Self::Random => "random",
            Self::DateAdded => "date_added",
        }
    }

    pub fn from_config_str(s: &str) -> Result<Self, String> {
        match s.trim() {
            "toplist" => Ok(Self::Toplist),
            "hot" => Ok(Self::Hot),
            "views" => Ok(Self::Views),
            "favorites" => Ok(Self::Favorites),
            "random" => Ok(Self::Random),
            "date_added" => Ok(Self::DateAdded),
            other => Err(format!("invalid sorting in config: '{}'", other)),
        }
    }
}

#[derive(ValueEnum, Debug, Clone, Copy, PartialEq, Eq)]
pub enum TopRange {
    #[value(name = "1d")]
    D1,
    #[value(name = "3d")]
    D3,
    #[value(name = "1w")]
    W1,
    #[value(name = "1M")]
    M1,
    #[value(name = "3M")]
    M3,
    #[value(name = "6M")]
    M6,
    #[value(name = "1y")]
    Y1,
}

impl TopRange {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::D1 => "1d",
            Self::D3 => "3d",
            Self::W1 => "1w",
            Self::M1 => "1M",
            Self::M3 => "3M",
            Self::M6 => "6M",
            Self::Y1 => "1y",
        }
    }

    pub fn from_config_str(s: &str) -> Result<Self, String> {
        match s.trim() {
            "1d" => Ok(Self::D1),
            "3d" => Ok(Self::D3),
            "1w" => Ok(Self::W1),
            "1M" => Ok(Self::M1),
            "3M" => Ok(Self::M3),
            "6M" => Ok(Self::M6),
            "1y" => Ok(Self::Y1),
            other => Err(format!("invalid range in config: '{}'", other)),
        }
    }
}

#[derive(ValueEnum, Debug, Clone, Copy, PartialEq, Eq)]
pub enum Order {
    Desc,
    Asc,
}

impl Order {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Desc => "desc",
            Self::Asc => "asc",
        }
    }

    pub fn from_config_str(s: &str) -> Result<Self, String> {
        match s.trim().to_ascii_lowercase().as_str() {
            "desc" => Ok(Self::Desc),
            "asc" => Ok(Self::Asc),
            other => Err(format!("invalid order in config: '{}'", other)),
        }
    }
}

#[derive(ValueEnum, Debug, Clone, Copy, PartialEq, Eq)]
pub enum WallpaperBackend {
    Auto,
    Awww,
    Swww,
    Hyprpaper,
    Cmd,
}

impl WallpaperBackend {
    pub fn from_config_str(s: &str) -> Result<Self, String> {
        match s.trim().to_ascii_lowercase().as_str() {
            "auto" => Ok(Self::Auto),
            "awww" => Ok(Self::Awww),
            "swww" => Ok(Self::Swww),
            "hyprpaper" => Ok(Self::Hyprpaper),
            "cmd" => Ok(Self::Cmd),
            other => Err(format!("invalid backend in config: '{}'", other)),
        }
    }
}

/// Fast Wallhaven wallpaper downloader and Hyprland dynamic wallpaper switcher
#[derive(Parser, Debug)]
#[command(name = "wallhaven-dl", version, about)]
pub struct Args {
    /// Launch interactive full-screen TUI preview (Kitty/Sixel/iTerm2/Halfblocks)
    #[arg(short = 'p', long)]
    pub preview: bool,

    /// Immediately apply the downloaded wallpaper to Hyprland desktop
    #[arg(short = 'a', long)]
    pub apply: bool,

    /// Search query keyword (e.g. "anime", "cyberpunk", "landscape")
    #[arg(short = 'q', long)]
    pub query: Option<String>,

    /// Maximum number of wallpapers to fetch or preview (default: 5)
    #[arg(short = 'n', long)]
    pub limit: Option<usize>,

    /// Random mode shortcut (equivalent to --sorting random)
    #[arg(short = 'R', long)]
    pub random: bool,

    /// Auto-detect current desktop/terminal theme color and match wallpapers
    #[arg(short = 'T', long = "match-theme")]
    pub match_theme: bool,

    /// Save Wallhaven API key persistently (pass '-' to read from stdin) and exit
    #[arg(short = 'k', long = "set-key", visible_alias = "save-key")]
    pub save_key: Option<String>,

    /// Output directory (default: ~/Pictures/Wallpapers)
    #[arg(short = 'o', long)]
    pub output: Option<PathBuf>,

    /// Download a specific wallpaper by Wallhaven ID or URL
    #[arg(long)]
    pub id: Option<String>,

    /// Enable Sketchy wallpapers without API key (purity 110)
    #[arg(long)]
    pub sketchy: bool,

    /// Enable NSFW R-18 wallpapers (requires saved API key for 001, defaults to 011)
    #[arg(long)]
    pub nsfw: bool,

    /// Sorting mode (default: toplist)
    #[arg(long, value_enum)]
    pub sorting: Option<Sorting>,

    /// Sort order (desc or asc)
    #[arg(long, value_enum)]
    pub order: Option<Order>,

    /// Time range when sorting=toplist (default: 1M)
    #[arg(long = "range", visible_alias = "top-range", value_enum)]
    pub top_range: Option<TopRange>,

    /// Categories bitmask (General/Anime/People: e.g. 110, 100, 010, 111)
    #[arg(long)]
    pub categories: Option<String>,

    /// Purity bitmask (SFW/Sketchy/NSFW: e.g. 100, 110, 011, 001, 111)
    #[arg(long)]
    pub purity: Option<String>,

    /// Minimum screen resolution requirement (default: 1920x1080)
    #[arg(long = "res", visible_alias = "atleast")]
    pub atleast: Option<String>,

    /// Exact resolution filter (comma-separated, e.g. 2560x1440,3840x2160)
    #[arg(long)]
    pub resolutions: Option<String>,

    /// Aspect ratio filter (default: 16x9)
    #[arg(long = "ratio", visible_alias = "ratios")]
    pub ratios: Option<String>,

    /// Filter by primary hex color (any hex is snapped to nearest Wallhaven palette color)
    #[arg(long)]
    pub color: Option<String>,

    /// Page number (>= 1)
    #[arg(long, default_value_t = 1)]
    pub page: u32,

    /// Random sorting seed for consistent pagination
    #[arg(long)]
    pub seed: Option<String>,

    /// Include AI-generated artwork in search results (ai_art_filter=0)
    #[arg(long, conflicts_with = "no_ai_art")]
    pub ai_art: bool,

    /// Explicitly hide AI-generated artwork (ai_art_filter=1)
    #[arg(long)]
    pub no_ai_art: bool,

    /// One-time tag/keyword exclusion for this search (repeatable)
    #[arg(long = "exclude", value_name = "TAG")]
    pub exclude: Vec<String>,

    /// Add wallpaper ID(s) or URL(s) to persistent blocklist and exit
    #[arg(long = "block-id", value_name = "ID_OR_URL")]
    pub block_id: Vec<String>,

    /// Remove wallpaper ID(s) or URL(s) from persistent blocklist and exit
    #[arg(long = "unblock-id", value_name = "ID_OR_URL")]
    pub unblock_id: Vec<String>,

    /// Add tag/keyword(s) to persistent blocklist and exit
    #[arg(long = "block-tag", value_name = "TAG")]
    pub block_tag: Vec<String>,

    /// Remove tag/keyword(s) from persistent blocklist and exit
    #[arg(long = "unblock-tag", value_name = "TAG")]
    pub unblock_tag: Vec<String>,

    /// List all active blocked wallpaper IDs and tags, then exit
    #[arg(long)]
    pub list_blocked: bool,

    /// Wallpaper backend override (default: auto)
    #[arg(long, value_enum)]
    pub backend: Option<WallpaperBackend>,

    /// Custom command template to apply wallpaper (use {path} placeholder)
    #[arg(long = "apply-cmd", value_name = "CMD")]
    pub apply_cmd: Option<String>,

    /// Target monitor output name (e.g. DP-1, eDP-1)
    #[arg(long)]
    pub monitor: Option<String>,

    /// Pick and apply a random already-downloaded local wallpaper (offline mode)
    #[arg(long)]
    pub local: bool,

    /// Roll back to the previously applied wallpaper from history
    #[arg(long)]
    pub prev: bool,

    /// Clear cached preview thumbnails and exit
    #[arg(long)]
    pub clear_cache: bool,

    /// List matching wallpapers without downloading or applying
    #[arg(long)]
    pub dry_run: bool,

    /// Print matching wallpapers as JSON to stdout (for scripting with rofi/fuzzel/waybar)
    #[arg(long)]
    pub json: bool,

    /// Suppress informational stdout messages
    #[arg(short = 'Q', long)]
    pub quiet: bool,

    /// One-time Wallhaven API key override (or via WALLHAVEN_API_KEY env var)
    #[arg(long, env = "WALLHAVEN_API_KEY")]
    pub api_key: Option<String>,

    /// Language override for CLI messages (en or zh)
    #[arg(long)]
    pub lang: Option<String>,

    /// Disable desktop notifications (notify-send)
    #[arg(long)]
    pub no_notify: bool,
}

#[derive(Debug, Clone)]
pub struct TransitionConfig {
    pub transition_type: String,
    pub transition_pos: String,
    pub transition_step: u32,
    pub transition_fps: u32,
}

impl Default for TransitionConfig {
    fn default() -> Self {
        Self {
            transition_type: "grow".to_string(),
            transition_pos: "0.85,0.85".to_string(),
            transition_step: 90,
            transition_fps: 60,
        }
    }
}

#[derive(Debug, Clone)]
pub struct ApplyOptions {
    pub backend: WallpaperBackend,
    pub apply_cmd: Option<String>,
    pub monitor: Option<String>,
    pub transition: TransitionConfig,
    pub no_notify: bool,
}

#[derive(Debug, Clone)]
pub struct ResolvedSettings {
    pub limit: usize,
    pub output_dir: PathBuf,
    pub sorting: Sorting,
    pub order: Option<Order>,
    pub top_range: TopRange,
    pub purity: String,
    pub categories: String,
    pub atleast: String,
    pub resolutions: Option<String>,
    pub ratios: String,
    pub ai_art_filter: Option<bool>,
    pub warn_nsfw_no_key: bool,
    pub explicit_color: Option<Rgb>,
    pub apply_opts: ApplyOptions,
    pub quiet: bool,
}

fn validate_bitmask(name: &str, value: &str) -> Result<(), String> {
    if value.len() != 3 || !value.bytes().all(|b| b == b'0' || b == b'1') || value == "000" {
        return Err(format!(
            "--{} must be a 3-bit mask of 0/1 with at least one 1 (got '{}')",
            name, value
        ));
    }
    Ok(())
}

pub fn resolve_settings(
    args: &Args,
    cfg: &AppConfig,
    has_api_key: bool,
) -> Result<ResolvedSettings, String> {
    let limit = args.limit.or(cfg.limit).unwrap_or(5);
    if limit == 0 {
        return Err("--limit must be at least 1".to_string());
    }
    if args.page == 0 {
        return Err("--page must be at least 1".to_string());
    }

    let output_dir = args
        .output
        .clone()
        .or_else(|| cfg.output.as_deref().map(config::expand_tilde))
        .unwrap_or_else(config::default_wallpaper_dir);

    let cfg_sorting = match cfg.sorting {
        Some(ref s) => Some(Sorting::from_config_str(s)?),
        None => None,
    };
    let sorting = if args.random {
        Sorting::Random
    } else {
        args.sorting.or(cfg_sorting).unwrap_or(Sorting::Toplist)
    };

    let cfg_order = match cfg.order {
        Some(ref s) => Some(Order::from_config_str(s)?),
        None => None,
    };
    let order = args.order.or(cfg_order);

    let cfg_range = match cfg.range {
        Some(ref s) => Some(TopRange::from_config_str(s)?),
        None => None,
    };
    let top_range = args.top_range.or(cfg_range).unwrap_or(TopRange::M1);

    if let Some(ref p) = args.purity {
        validate_bitmask("purity", p)?;
    }
    if let Some(ref p) = cfg.purity {
        validate_bitmask("purity", p)?;
    }
    if let Some(ref c) = args.categories {
        validate_bitmask("categories", c)?;
    }
    if let Some(ref c) = cfg.categories {
        validate_bitmask("categories", c)?;
    }

    let explicit_color = match args.color {
        Some(ref raw) => {
            let rgb = theme::parse_hex_color(raw).ok_or_else(|| {
                format!(
                    "--color must be a 6-digit hex color like 7aa2f7 or #1a1b26 (got '{}')",
                    raw
                )
            })?;
            Some(rgb)
        }
        None => None,
    };

    let mut warn_nsfw_no_key = false;
    let purity = if let Some(ref explicit) = args.purity {
        if explicit.ends_with('1') && !has_api_key {
            warn_nsfw_no_key = true;
        }
        explicit.clone()
    } else if args.nsfw {
        if !has_api_key {
            warn_nsfw_no_key = true;
            "010".to_string()
        } else {
            "011".to_string()
        }
    } else if args.sketchy {
        "110".to_string()
    } else if let Some(ref cfg_p) = cfg.purity {
        if cfg_p.ends_with('1') && !has_api_key {
            warn_nsfw_no_key = true;
        }
        cfg_p.clone()
    } else {
        "100".to_string()
    };

    let categories = if let Some(ref explicit) = args.categories {
        explicit.clone()
    } else if args.nsfw || args.sketchy {
        "111".to_string()
    } else if let Some(ref cfg_c) = cfg.categories {
        cfg_c.clone()
    } else {
        "110".to_string()
    };

    let atleast = args
        .atleast
        .clone()
        .or_else(|| cfg.res.clone())
        .unwrap_or_else(|| "1920x1080".to_string());

    let resolutions = args
        .resolutions
        .clone()
        .or_else(|| cfg.resolutions.clone())
        .filter(|s| !s.trim().is_empty());

    let ratios = args
        .ratios
        .clone()
        .or_else(|| cfg.ratio.clone())
        .unwrap_or_else(|| "16x9".to_string());

    // Wallhaven API: ai_art_filter=1 hides AI art, ai_art_filter=0 includes AI art.
    let ai_art_filter = if args.ai_art {
        Some(false)
    } else if args.no_ai_art {
        Some(true)
    } else {
        cfg.ai_art.map(|include_ai| !include_ai)
    };

    let cfg_backend = match cfg.backend {
        Some(ref s) => Some(WallpaperBackend::from_config_str(s)?),
        None => None,
    };
    let apply_cmd = args
        .apply_cmd
        .clone()
        .or_else(|| cfg.apply_cmd.clone())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());

    let backend = if let Some(b) = args.backend {
        b
    } else if args.apply_cmd.is_some() {
        WallpaperBackend::Cmd
    } else if let Some(b) = cfg_backend {
        b
    } else {
        WallpaperBackend::Auto
    };

    if backend == WallpaperBackend::Cmd && apply_cmd.is_none() {
        return Err("--backend cmd requires --apply-cmd or apply_cmd in config.toml".to_string());
    }

    let monitor = args
        .monitor
        .clone()
        .or_else(|| cfg.monitor.clone())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());

    let default_tr = TransitionConfig::default();
    let transition = TransitionConfig {
        transition_type: cfg
            .transition_type
            .clone()
            .unwrap_or(default_tr.transition_type),
        transition_pos: cfg
            .transition_pos
            .clone()
            .unwrap_or(default_tr.transition_pos),
        transition_step: cfg.transition_step.unwrap_or(default_tr.transition_step),
        transition_fps: cfg.transition_fps.unwrap_or(default_tr.transition_fps),
    };

    let no_notify = args.no_notify || cfg.no_notify.unwrap_or(false) || args.json;
    let quiet = args.quiet || args.json;

    Ok(ResolvedSettings {
        limit,
        output_dir,
        sorting,
        order,
        top_range,
        purity,
        categories,
        atleast,
        resolutions,
        ratios,
        ai_art_filter,
        warn_nsfw_no_key,
        explicit_color,
        apply_opts: ApplyOptions {
            backend,
            apply_cmd,
            monitor,
            transition,
            no_notify,
        },
        quiet,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(argv: &[&str]) -> Args {
        Args::try_parse_from(argv).expect("args should parse")
    }

    #[test]
    fn explicit_purity_overrides_sketchy_flag() {
        let args = parse(&["wallhaven-dl", "--sketchy", "--purity", "010"]);
        let resolved = resolve_settings(&args, &AppConfig::default(), false).unwrap();
        assert_eq!(resolved.purity, "010");
        assert_eq!(resolved.categories, "111");
    }

    #[test]
    fn explicit_categories_is_preserved_even_with_nsfw() {
        let args = parse(&["wallhaven-dl", "--nsfw", "--categories", "110"]);
        let resolved = resolve_settings(&args, &AppConfig::default(), true).unwrap();
        assert_eq!(resolved.purity, "011");
        assert_eq!(resolved.categories, "110");
        assert!(!resolved.warn_nsfw_no_key);
    }

    #[test]
    fn nsfw_without_key_falls_back_to_sketchy_and_warns() {
        let args = parse(&["wallhaven-dl", "--nsfw"]);
        let resolved = resolve_settings(&args, &AppConfig::default(), false).unwrap();
        assert_eq!(resolved.purity, "010");
        assert!(resolved.warn_nsfw_no_key);
    }

    #[test]
    fn cli_overrides_config_defaults() {
        let cfg = AppConfig {
            limit: Some(12),
            sorting: Some("random".to_string()),
            res: Some("2560x1440".to_string()),
            ai_art: Some(false),
            no_notify: Some(true),
            ..Default::default()
        };
        let args = parse(&["wallhaven-dl", "-n", "3", "--ai-art"]);
        let resolved = resolve_settings(&args, &cfg, false).unwrap();
        assert_eq!(resolved.limit, 3);
        assert_eq!(resolved.sorting, Sorting::Random);
        assert_eq!(resolved.atleast, "2560x1440");
        assert_eq!(resolved.ai_art_filter, Some(false)); // include AI art -> ai_art_filter=0
        assert!(resolved.apply_opts.no_notify);
    }

    #[test]
    fn rejects_zero_limit_zero_page_invalid_bitmasks_and_missing_cmd() {
        let cfg = AppConfig::default();
        assert!(resolve_settings(&parse(&["wallhaven-dl", "-n", "0"]), &cfg, false).is_err());
        assert!(resolve_settings(&parse(&["wallhaven-dl", "--page", "0"]), &cfg, false).is_err());
        assert!(
            resolve_settings(&parse(&["wallhaven-dl", "--purity", "000"]), &cfg, false).is_err()
        );
        assert!(
            resolve_settings(
                &parse(&["wallhaven-dl", "--categories", "12a"]),
                &cfg,
                false
            )
            .is_err()
        );
        assert!(
            resolve_settings(&parse(&["wallhaven-dl", "--color", "nothex"]), &cfg, false).is_err()
        );
        assert!(
            resolve_settings(&parse(&["wallhaven-dl", "--backend", "cmd"]), &cfg, false).is_err()
        );
    }

    #[test]
    fn match_theme_and_query_coexist() {
        let args = parse(&["wallhaven-dl", "-T", "-q", "anime"]);
        assert!(args.match_theme);
        assert_eq!(args.query.as_deref(), Some("anime"));
        let resolved = resolve_settings(&args, &AppConfig::default(), false).unwrap();
        assert_eq!(resolved.sorting, Sorting::Toplist);
        assert_eq!(resolved.purity, "100");
        assert_eq!(resolved.categories, "110");
    }

    #[test]
    fn backend_cmd_auto_selected_when_apply_cmd_passed_and_config_parsers_validate() {
        let args = parse(&["wallhaven-dl", "--apply-cmd", "swaybg -i {path}"]);
        let resolved = resolve_settings(&args, &AppConfig::default(), false).unwrap();
        assert_eq!(resolved.apply_opts.backend, WallpaperBackend::Cmd);
        assert_eq!(
            resolved.apply_opts.apply_cmd.as_deref(),
            Some("swaybg -i {path}")
        );

        assert!(Sorting::from_config_str("bogus").is_err());
        assert!(TopRange::from_config_str("99y").is_err());
        assert!(Order::from_config_str("sideways").is_err());
        assert!(WallpaperBackend::from_config_str("unknown").is_err());
    }
}
