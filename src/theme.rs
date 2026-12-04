use crate::api::WallpaperInfo;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};

/// Official Wallhaven API v1 29-color palette.
pub const WALLHAVEN_PALETTE: [&str; 29] = [
    "660000", "990000", "cc0000", "cc3333", "ea4c88", "993399", "663399", "333399", "0066cc",
    "0099cc", "66cccc", "77cc33", "669900", "336600", "666600", "999900", "cccc33", "ffff00",
    "ffcc33", "ff9900", "ff6600", "cc6633", "996633", "663300", "000000", "999999", "cccccc",
    "ffffff", "424153",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rgb {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

impl Rgb {
    pub fn to_hex(self) -> String {
        format!("{:02x}{:02x}{:02x}", self.r, self.g, self.b)
    }

    /// Perceptual redmean color distance squared.
    pub fn distance_sq(self, other: Self) -> f64 {
        let r_mean = (f64::from(self.r) + f64::from(other.r)) * 0.5;
        let dr = f64::from(self.r) - f64::from(other.r);
        let dg = f64::from(self.g) - f64::from(other.g);
        let db = f64::from(self.b) - f64::from(other.b);
        (2.0 + r_mean / 256.0) * dr * dr
            + 4.0 * dg * dg
            + (2.0 + (255.0 - r_mean) / 256.0) * db * db
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DetectedTheme {
    pub source: String,
    /// Primary color used for Wallhaven API `colors` query (accent preferred over neutral bg).
    pub primary: Rgb,
    /// Full extracted palette (background + accent colors) used to rank candidate wallpapers.
    pub palette: Vec<Rgb>,
}

/// Parse a 6-digit hex color (optional leading `#`, or 8-digit RRGGBBAA taking the RGB prefix).
pub fn parse_hex_color(raw: &str) -> Option<Rgb> {
    let cleaned = raw
        .trim()
        .trim_matches(|c| c == '"' || c == '\'' || c == ';' || c == ',')
        .trim_start_matches('#');

    let hex = if cleaned.len() == 6 {
        cleaned
    } else if cleaned.len() == 8 {
        &cleaned[..6]
    } else {
        return None;
    };

    if !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }

    let r = u8::from_str_radix(&hex[0..2], 16).ok()?;
    let g = u8::from_str_radix(&hex[2..4], 16).ok()?;
    let b = u8::from_str_radix(&hex[4..6], 16).ok()?;
    Some(Rgb { r, g, b })
}

/// Find the closest color in Wallhaven's official 29-color palette.
pub fn nearest_wallhaven_color(rgb: Rgb) -> &'static str {
    let mut best = WALLHAVEN_PALETTE[0];
    let mut best_dist = f64::INFINITY;
    for &candidate in &WALLHAVEN_PALETTE {
        if let Some(c_rgb) = parse_hex_color(candidate) {
            let d = rgb.distance_sq(c_rgb);
            if d < best_dist {
                best_dist = d;
                best = candidate;
            }
        }
    }
    best
}

pub fn detect_system_theme() -> Option<DetectedTheme> {
    if let Ok(env_hex) = env::var("WALLHAVEN_THEME_COLOR")
        && let Some(rgb) = parse_hex_color(&env_hex)
    {
        return Some(DetectedTheme {
            source: "WALLHAVEN_THEME_COLOR".to_string(),
            primary: rgb,
            palette: vec![rgb],
        });
    }

    let home = PathBuf::from(env::var("HOME").unwrap_or_else(|_| ".".to_string()));
    let config_root = env::var("XDG_CONFIG_HOME")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| home.join(".config"));
    let cache_root = env::var("XDG_CACHE_HOME")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| home.join(".cache"));

    detect_theme_in_dirs(&config_root, &cache_root)
}

pub fn detect_theme_in_dirs(config_root: &Path, cache_root: &Path) -> Option<DetectedTheme> {
    // 1. Omarchy current theme (colors.toml -> kitty.conf -> hyprland.conf)
    let omarchy_dir = config_root.join("omarchy/current/theme");
    if let Some(theme) = parse_toml_theme(&omarchy_dir.join("colors.toml")) {
        return Some(theme);
    }
    if let Some(theme) = parse_kitty_conf(&omarchy_dir.join("kitty.conf")) {
        return Some(theme);
    }
    if let Some(theme) = parse_hyprland_conf(&omarchy_dir.join("hyprland.conf")) {
        return Some(theme);
    }

    // 2. Kitty terminal configs
    for rel in [
        "kitty/current-theme.conf",
        "kitty/theme.conf",
        "kitty/kitty.conf",
    ] {
        if let Some(theme) = parse_kitty_conf(&config_root.join(rel)) {
            return Some(theme);
        }
    }

    // 3. Hyprland configs
    for rel in [
        "hypr/colors.conf",
        "hypr/looknfeel.conf",
        "hypr/hyprland.conf",
    ] {
        if let Some(theme) = parse_hyprland_conf(&config_root.join(rel)) {
            return Some(theme);
        }
    }

    // 4. Pywal / Wallust cache
    if let Some(theme) = parse_pywal_json(&cache_root.join("wal/colors.json")) {
        return Some(theme);
    }

    // 5. Waybar CSS
    if let Some(theme) = parse_waybar_css(&config_root.join("waybar/style.css")) {
        return Some(theme);
    }

    None
}

fn build_theme(
    source: &Path,
    accent: Option<Rgb>,
    background: Option<Rgb>,
    extras: Vec<Rgb>,
) -> Option<DetectedTheme> {
    let primary = accent.or(background).or_else(|| extras.first().copied())?;
    let mut palette = Vec::new();
    for c in background.into_iter().chain(accent).chain(extras) {
        if !palette.contains(&c) {
            palette.push(c);
        }
    }
    Some(DetectedTheme {
        source: source.display().to_string(),
        primary,
        palette,
    })
}

fn parse_toml_theme(path: &Path) -> Option<DetectedTheme> {
    let content = fs::read_to_string(path).ok()?;
    let mut accent: Option<Rgb> = None;
    let mut background: Option<Rgb> = None;
    let mut extras = Vec::new();

    // Parse lines carefully without stripping `#` inside quoted hex strings.
    for raw in content.lines() {
        let trimmed = raw.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let Some((k, v)) = trimmed.split_once('=') else {
            continue;
        };
        let key = k.trim().to_ascii_lowercase();
        let val = v.trim();
        let Some(rgb) = extract_quoted_or_bare_hex(val) else {
            continue;
        };
        match key.as_str() {
            "accent" | "primary" | "active_border_color" => {
                if accent.is_none() {
                    accent = Some(rgb);
                }
            }
            "background" | "bg" => {
                if background.is_none() {
                    background = Some(rgb);
                }
            }
            "color4" | "color5" | "color6" | "color1" | "color2" => extras.push(rgb),
            _ => {}
        }
    }

    if accent.is_none() {
        accent = extras.first().copied();
    }
    build_theme(path, accent, background, extras)
}

fn extract_quoted_or_bare_hex(val: &str) -> Option<Rgb> {
    if let Some(start) = val.find('"')
        && let Some(end) = val[start + 1..].find('"')
    {
        return parse_hex_color(&val[start + 1..start + 1 + end]);
    }
    if let Some(start) = val.find('\'')
        && let Some(end) = val[start + 1..].find('\'')
    {
        return parse_hex_color(&val[start + 1..start + 1 + end]);
    }
    let token = val.split_whitespace().next()?;
    parse_hex_color(token)
}

fn parse_kitty_conf(path: &Path) -> Option<DetectedTheme> {
    let content = fs::read_to_string(path).ok()?;
    let mut accent: Option<Rgb> = None;
    let mut background: Option<Rgb> = None;
    let mut extras = Vec::new();

    for raw in content.lines() {
        let trimmed = raw.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let mut parts = trimmed.split_whitespace();
        let Some(key) = parts.next() else { continue };
        let Some(val) = parts.next() else { continue };
        let Some(rgb) = parse_hex_color(val) else {
            continue;
        };
        match key {
            "active_border_color" | "active_tab_background" | "url_color" => {
                if accent.is_none() {
                    accent = Some(rgb);
                }
            }
            "background" => {
                if background.is_none() {
                    background = Some(rgb);
                }
            }
            "color4" | "color5" | "color6" => extras.push(rgb),
            _ => {}
        }
    }

    if accent.is_none() {
        accent = extras.first().copied();
    }
    build_theme(path, accent, background, extras)
}

fn extract_hypr_rgb(text: &str) -> Option<Rgb> {
    for prefix in ["rgba(", "rgb("] {
        if let Some(pos) = text.find(prefix) {
            let after = &text[pos + prefix.len()..];
            if let Some(end) = after.find(')') {
                let inner = after[..end].trim();
                if let Some(rgb) = parse_hex_color(inner) {
                    return Some(rgb);
                }
            }
        }
    }
    for token in text.split_whitespace() {
        if token.starts_with('#')
            && let Some(rgb) = parse_hex_color(token)
        {
            return Some(rgb);
        }
    }
    None
}

fn parse_hyprland_conf(path: &Path) -> Option<DetectedTheme> {
    let content = fs::read_to_string(path).ok()?;
    let mut accent: Option<Rgb> = None;
    let mut background: Option<Rgb> = None;
    let mut extras = Vec::new();

    for raw in content.lines() {
        let trimmed = raw.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let Some((lhs, rhs)) = trimmed.split_once('=') else {
            continue;
        };
        let key = lhs.trim().to_ascii_lowercase();
        let Some(rgb) = extract_hypr_rgb(rhs) else {
            continue;
        };
        if key.contains("active_border") || key.contains("accent") || key.contains("primary") {
            if accent.is_none() {
                accent = Some(rgb);
            }
        } else if key.contains("background") || key == "$bg" || key == "$base" {
            if background.is_none() {
                background = Some(rgb);
            }
        } else if key.contains("border") {
            extras.push(rgb);
        }
    }

    build_theme(path, accent, background, extras)
}

fn parse_pywal_json(path: &Path) -> Option<DetectedTheme> {
    let content = fs::read_to_string(path).ok()?;
    let val: serde_json::Value = serde_json::from_str(&content).ok()?;
    let background = val
        .get("special")
        .and_then(|s| s.get("background"))
        .and_then(|v| v.as_str())
        .and_then(parse_hex_color);

    let mut extras = Vec::new();
    if let Some(colors) = val.get("colors").and_then(|c| c.as_object()) {
        for key in ["color4", "color5", "color6", "color1", "color2"] {
            if let Some(rgb) = colors
                .get(key)
                .and_then(|v| v.as_str())
                .and_then(parse_hex_color)
            {
                extras.push(rgb);
            }
        }
    }
    let accent = extras.first().copied();
    build_theme(path, accent, background, extras)
}

fn parse_waybar_css(path: &Path) -> Option<DetectedTheme> {
    let content = fs::read_to_string(path).ok()?;
    let mut accent: Option<Rgb> = None;
    let mut background: Option<Rgb> = None;
    let mut extras = Vec::new();

    for raw in content.lines() {
        let trimmed = raw.trim();
        let Some(rest) = trimmed.strip_prefix("@define-color ") else {
            continue;
        };
        let mut parts = rest.split_whitespace();
        let Some(name) = parts.next() else { continue };
        let Some(val) = parts.next() else { continue };
        let Some(rgb) = parse_hex_color(val) else {
            continue;
        };
        let name_lower = name.to_ascii_lowercase();
        if name_lower.contains("accent") || name_lower.contains("primary") {
            if accent.is_none() {
                accent = Some(rgb);
            }
        } else if name_lower.contains("background") || name_lower == "bg" || name_lower == "base" {
            if background.is_none() {
                background = Some(rgb);
            }
        } else {
            extras.push(rgb);
        }
    }

    build_theme(path, accent, background, extras)
}

/// Rank candidate wallpapers by how closely their Wallhaven `colors` palette matches
/// the target theme palette (lower average minimum distance = better match).
pub fn rank_by_theme_similarity(items: &mut [WallpaperInfo], theme_palette: &[Rgb]) {
    if theme_palette.is_empty() || items.len() <= 1 {
        return;
    }

    items.sort_by(|a, b| {
        let sa = wallpaper_palette_score(a, theme_palette);
        let sb = wallpaper_palette_score(b, theme_palette);
        sa.total_cmp(&sb)
    });
}

fn wallpaper_palette_score(item: &WallpaperInfo, theme_palette: &[Rgb]) -> f64 {
    let item_rgbs: Vec<Rgb> = item
        .colors
        .iter()
        .filter_map(|c| parse_hex_color(c))
        .collect();
    if item_rgbs.is_empty() {
        return f64::INFINITY;
    }

    // For each target theme color, find the closest color in the wallpaper's palette,
    // then average across the theme palette so dark bg + accent both matter.
    let sum: f64 = theme_palette
        .iter()
        .map(|target| {
            item_rgbs
                .iter()
                .map(|c| target.distance_sq(*c))
                .fold(f64::INFINITY, f64::min)
        })
        .sum();
    sum / (theme_palette.len() as f64)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process;

    fn temp_dir(tag: &str) -> PathBuf {
        let dir =
            env::temp_dir().join(format!("wallhaven-dl-theme-test-{}-{}", tag, process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn parse_hex_handles_6_and_8_digit_variants() {
        assert_eq!(
            parse_hex_color("#1a1b26"),
            Some(Rgb {
                r: 0x1a,
                g: 0x1b,
                b: 0x26
            })
        );
        assert_eq!(
            parse_hex_color("7aa2f7ee"),
            Some(Rgb {
                r: 0x7a,
                g: 0xa2,
                b: 0xf7
            })
        );
        assert_eq!(parse_hex_color("xyz123"), None);
        assert_eq!(parse_hex_color("12345"), None);
    }

    #[test]
    fn nearest_wallhaven_color_snaps_arbitrary_hex() {
        assert_eq!(
            nearest_wallhaven_color(parse_hex_color("000000").unwrap()),
            "000000"
        );
        assert_eq!(
            nearest_wallhaven_color(parse_hex_color("424153").unwrap()),
            "424153"
        );
        // Tokyo Night accent blue snaps to a blue palette entry
        let mapped = nearest_wallhaven_color(parse_hex_color("7aa2f7").unwrap());
        assert!(
            matches!(mapped, "0066cc" | "0099cc" | "66cccc" | "333399"),
            "unexpected mapping for #7aa2f7: {}",
            mapped
        );
    }

    #[test]
    fn detects_kitty_theme_accent_and_background() {
        let root = temp_dir("kitty");
        let kitty_dir = root.join("kitty");
        fs::create_dir_all(&kitty_dir).unwrap();
        fs::write(
            kitty_dir.join("current-theme.conf"),
            "# Tokyo Night\nbackground #1a1b26\nactive_border_color #7aa2f7\ncolor5 #bb9af7\n",
        )
        .unwrap();

        let detected = detect_theme_in_dirs(&root, &root).expect("should detect kitty theme");
        assert_eq!(detected.primary, parse_hex_color("7aa2f7").unwrap());
        assert!(
            detected
                .palette
                .contains(&parse_hex_color("1a1b26").unwrap())
        );
        assert!(
            detected
                .palette
                .contains(&parse_hex_color("7aa2f7").unwrap())
        );
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn detects_hyprland_rgba_border_color() {
        let root = temp_dir("hypr");
        let hypr_dir = root.join("hypr");
        fs::create_dir_all(&hypr_dir).unwrap();
        fs::write(
            hypr_dir.join("hyprland.conf"),
            "general {\n  col.active_border = rgba(33ccffee) rgba(00ff99ee) 45deg\n}\n",
        )
        .unwrap();

        let detected = detect_theme_in_dirs(&root, &root).expect("should detect hyprland theme");
        assert_eq!(detected.primary, parse_hex_color("33ccff").unwrap());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn detects_omarchy_toml_over_kitty() {
        let root = temp_dir("omarchy");
        let omarchy = root.join("omarchy/current/theme");
        let kitty = root.join("kitty");
        fs::create_dir_all(&omarchy).unwrap();
        fs::create_dir_all(&kitty).unwrap();
        fs::write(
            omarchy.join("colors.toml"),
            "accent = \"#a7c080\"\nbackground = \"#2d353b\"\n",
        )
        .unwrap();
        fs::write(kitty.join("current-theme.conf"), "background #000000\n").unwrap();

        let detected = detect_theme_in_dirs(&root, &root).expect("should detect omarchy theme");
        assert_eq!(detected.primary, parse_hex_color("a7c080").unwrap());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn ranks_wallpapers_closest_to_theme_palette_first() {
        let theme_palette = vec![
            parse_hex_color("1a1b26").unwrap(),
            parse_hex_color("7aa2f7").unwrap(),
        ];
        let mut items = vec![
            WallpaperInfo {
                id: "warm".to_string(),
                colors: vec!["#ff9900".to_string(), "#ffff00".to_string()],
                ..Default::default()
            },
            WallpaperInfo {
                id: "tokyonight".to_string(),
                colors: vec!["#1f2335".to_string(), "#7aa2f7".to_string()],
                ..Default::default()
            },
        ];

        rank_by_theme_similarity(&mut items, &theme_palette);
        assert_eq!(items[0].id, "tokyonight");
    }

    #[test]
    fn detects_pywal_json_and_waybar_css_and_returns_none_when_empty() {
        let root = temp_dir("pywal_waybar");
        let cfg = root.join("cfg");
        let cache = root.join("cache");
        fs::create_dir_all(&cfg).unwrap();
        fs::create_dir_all(&cache).unwrap();

        assert!(detect_theme_in_dirs(&cfg, &cache).is_none());

        // Waybar fallback
        let waybar = cfg.join("waybar");
        fs::create_dir_all(&waybar).unwrap();
        fs::write(
            waybar.join("style.css"),
            "@define-color background #11111b;\n@define-color accent #cba6f7;\n",
        )
        .unwrap();
        let wb = detect_theme_in_dirs(&cfg, &cache).expect("waybar should detect");
        assert_eq!(wb.primary, parse_hex_color("cba6f7").unwrap());
        assert!(wb.palette.contains(&parse_hex_color("11111b").unwrap()));

        // Pywal takes precedence over waybar
        let wal = cache.join("wal");
        fs::create_dir_all(&wal).unwrap();
        fs::write(
            wal.join("colors.json"),
            r##"{"special":{"background":"#24283b"},"colors":{"color4":"#7aa2f7"}}"##,
        )
        .unwrap();
        let pywal = detect_theme_in_dirs(&cfg, &cache).expect("pywal should detect");
        assert_eq!(pywal.primary, parse_hex_color("7aa2f7").unwrap());
        assert!(pywal.palette.contains(&parse_hex_color("24283b").unwrap()));

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn rank_by_theme_similarity_handles_empty_wallpaper_colors() {
        let theme_palette = vec![parse_hex_color("0066cc").unwrap()];
        let mut items = vec![
            WallpaperInfo {
                id: "empty_colors".to_string(),
                colors: vec![],
                ..Default::default()
            },
            WallpaperInfo {
                id: "blue".to_string(),
                colors: vec!["#0066cc".to_string()],
                ..Default::default()
            },
        ];

        rank_by_theme_similarity(&mut items, &theme_palette);
        assert_eq!(items[0].id, "blue");
        assert_eq!(items[1].id, "empty_colors");
    }
}
