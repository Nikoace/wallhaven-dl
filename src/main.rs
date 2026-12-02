mod i18n;

use clap::Parser;
use i18n::I18n;
use serde::Deserialize;
use std::env;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::os::unix::io::AsRawFd;
use std::path::{Path, PathBuf};
use std::process::{self, Command};
use std::time::Duration;

/// Fast Wallhaven wallpaper downloader and Hyprland dynamic wallpaper switcher
#[derive(Parser, Debug)]
#[command(name = "wallhaven-dl", version, about)]
struct Args {
    /// Preview high-res thumbnails inside Kitty terminal and select interactively
    #[arg(short = 'p', long)]
    preview: bool,

    /// Immediately apply the downloaded wallpaper to Hyprland desktop
    #[arg(short = 'a', long)]
    apply: bool,

    /// Search query keyword (e.g. "anime", "cyberpunk", "landscape")
    #[arg(short = 'q', long)]
    query: Option<String>,

    /// Maximum number of wallpapers to fetch or preview
    #[arg(short = 'n', long, default_value_t = 5)]
    limit: usize,

    /// Random mode shortcut (equivalent to --sorting random)
    #[arg(short = 'R', long)]
    random: bool,

    /// Tokyo Night dark/night-city aesthetic preset filter
    #[arg(short = 'T', long, visible_alias = "tn")]
    tokyo_night: bool,

    /// Save Wallhaven API key persistently to ~/.config/wallhaven-dl/api_key and exit
    #[arg(short = 'k', long = "set-key", visible_alias = "save-key")]
    save_key: Option<String>,

    /// Output directory (default: ~/Pictures/Wallpapers)
    #[arg(short = 'o', long)]
    output: Option<PathBuf>,

    /// Enable Sketchy wallpapers without API key (equivalent to --purity 110)
    #[arg(long)]
    sketchy: bool,

    /// Enable NSFW R-18 wallpapers (requires saved API key for 001, defaults to 011)
    #[arg(long)]
    nsfw: bool,

    /// Sorting mode: toplist, hot, views, favorites, random, date_added
    #[arg(long, default_value = "toplist")]
    sorting: String,

    /// Time range when sorting=toplist: 1d, 3d, 1w, 1M, 3M, 6M, 1y
    #[arg(long = "range", visible_alias = "top-range", default_value = "1M")]
    top_range: String,

    /// Categories bitmask (General/Anime/People: 110, 100, 010, 111)
    #[arg(long, default_value = "110")]
    categories: String,

    /// Purity bitmask (SFW/Sketchy/NSFW: 100, 110, 011, 001, 111)
    #[arg(long, default_value = "100")]
    purity: String,

    /// Minimum screen resolution requirement
    #[arg(long = "res", visible_alias = "atleast", default_value = "1920x1080")]
    atleast: String,

    /// Aspect ratio filter
    #[arg(long = "ratio", visible_alias = "ratios", default_value = "16x9")]
    ratios: String,

    /// Filter by primary hex color (e.g. 1a1b26 or 003366)
    #[arg(long)]
    color: Option<String>,

    /// Page number
    #[arg(long, default_value_t = 1)]
    page: u32,

    /// One-time Wallhaven API key override (or via WALLHAVEN_API_KEY env var)
    #[arg(long, env = "WALLHAVEN_API_KEY")]
    api_key: Option<String>,

    /// Language override for CLI messages (en or zh)
    #[arg(long)]
    lang: Option<String>,
}

#[derive(Deserialize, Debug)]
struct SearchResponse {
    data: Vec<WallpaperInfo>,
}

#[derive(Deserialize, Debug, Default)]
struct ThumbsInfo {
    #[serde(default)]
    large: String,
    #[serde(default)]
    original: String,
}

#[derive(Deserialize, Debug, Default)]
struct WallpaperInfo {
    #[serde(default)]
    id: String,
    #[serde(default)]
    resolution: String,
    #[serde(default)]
    file_size: u64,
    #[serde(default)]
    file_type: String,
    #[serde(default)]
    favorites: u32,
    #[serde(default)]
    path: String,
    #[serde(default)]
    thumbs: ThumbsInfo,
}

/// Allow only safe ASCII characters inside a generated file name component.
/// Guards against path traversal if an API response ever contains unexpected data.
fn safe_component(s: &str) -> String {
    s.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == '.' {
                c
            } else {
                '_'
            }
        })
        .collect()
}

impl WallpaperInfo {
    fn ext(&self) -> &'static str {
        if self.file_type.contains("png") {
            "png"
        } else if self.file_type.contains("webp") {
            "webp"
        } else {
            "jpg"
        }
    }

    fn filename(&self) -> String {
        format!(
            "wallhaven-{}-{}.{}",
            safe_component(&self.id),
            safe_component(&self.resolution),
            self.ext()
        )
    }
}

/// Single-instance guard backed by an advisory `flock` on a per-user lock file.
/// The kernel releases the lock automatically when the process exits (even on
/// SIGKILL), so there are no stale PID files, PID-reuse deadlocks, or races
/// where one process deletes another process's lock.
struct InstanceLock {
    // Keep the descriptor open for the whole process lifetime; closing it
    // releases the lock. O_CLOEXEC prevents child processes (notably the
    // awww-daemon we spawn in the background) from inheriting the descriptor
    // and holding the lock after the main process has already exited.
    _file: File,
}

impl InstanceLock {
    fn acquire() -> Option<Self> {
        let runtime_dir = env::var("XDG_RUNTIME_DIR")
            .unwrap_or_else(|_| env::temp_dir().to_string_lossy().into_owned());
        // Include the uid so different users on the same machine never block
        // each other, and never fight over a lock file they cannot write.
        let uid = unsafe { libc::getuid() };
        let lock_path = PathBuf::from(runtime_dir).join(format!("wallhaven-dl-{}.lock", uid));

        let file = OpenOptions::new()
            .write(true)
            .create(true)
            .mode(0o600)
            .custom_flags(libc::O_CLOEXEC)
            .open(&lock_path)
            .ok()?;

        let rc = unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) };
        if rc != 0 {
            return None;
        }
        Some(Self { _file: file })
    }
}

fn default_wallpaper_dir() -> PathBuf {
    let home = env::var("HOME").unwrap_or_else(|_| ".".to_string());
    PathBuf::from(home).join("Pictures").join("Wallpapers")
}

/// Download a single wallpaper using an atomic temporary file before renaming
fn download_wallpaper(
    agent: &ureq::Agent,
    item: &WallpaperInfo,
    out_dir: &Path,
) -> Result<PathBuf, Box<dyn std::error::Error>> {
    let filename = item.filename();
    let dest_path = out_dir.join(&filename);
    let tmp_path = out_dir.join(format!(".{}.{}.part", filename, process::id()));

    let result: Result<PathBuf, Box<dyn std::error::Error>> = (|| {
        let img_resp = agent.get(&item.path).call()?;
        let mut reader = img_resp.into_reader();
        let mut out_file = File::create(&tmp_path)?;
        io::copy(&mut reader, &mut out_file)?;
        out_file.flush()?;
        drop(out_file);
        fs::rename(&tmp_path, &dest_path)?;
        Ok(dest_path.clone())
    })();

    // Clean up the temporary file on ANY failure path (network, io, or rename).
    if result.is_err() {
        let _ = fs::remove_file(&tmp_path);
    }
    result
}

fn apply_wallpaper(img_path: &Path, tr: &I18n) {
    let img_str = img_path.to_string_lossy();
    println!(
        ">> {}",
        I18n::fmt(&tr.applying_wallpaper, &[("path", &img_str)])
    );

    for (bin, daemon) in [("awww", "awww-daemon"), ("swww", "swww-daemon")] {
        if Command::new("sh")
            .arg("-c")
            .arg(format!("command -v {} >/dev/null 2>&1", bin))
            .status()
            .map(|s| s.success())
            .unwrap_or(false)
        {
            let _ = Command::new("sh")
                .arg("-c")
                .arg(format!(
                    "pgrep -x {} >/dev/null || ({} --format xrgb & sleep 0.3)",
                    daemon, daemon
                ))
                .status();

            let status = Command::new(bin)
                .args([
                    "img",
                    &img_str,
                    "--transition-type",
                    "grow",
                    "--transition-pos",
                    "0.85,0.85",
                    "--transition-step",
                    "90",
                    "--transition-fps",
                    "60",
                ])
                .status();

            if let Ok(s) = status
                && s.success()
            {
                let name = img_path
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .to_string();
                let body = I18n::fmt(&tr.notify_updated_body, &[("name", &name)]);
                send_notification(&tr.notify_updated_title, &body, Some(img_path));
                return;
            }
        }
    }

    let home = env::var("HOME").unwrap_or_default();
    let script = PathBuf::from(home).join(".config/hypr/scripts/wallpaper.sh");
    if script.exists() {
        let _ = Command::new(script).arg("next").status();
    }
}

fn send_notification(title: &str, body: &str, icon: Option<&Path>) {
    let mut cmd = Command::new("notify-send");
    cmd.args(["-a", "Wallhaven", "-t", "3000"]);
    if let Some(ic) = icon {
        cmd.arg("-i").arg(ic);
    }
    let _ = cmd.arg(title).arg(body).status();
}

fn api_key_file() -> PathBuf {
    let home = env::var("HOME").unwrap_or_else(|_| ".".to_string());
    PathBuf::from(home)
        .join(".config")
        .join("wallhaven-dl")
        .join("api_key")
}

fn save_api_key_securely(key: &str) -> io::Result<PathBuf> {
    let key_path = api_key_file();
    if let Some(parent) = key_path.parent() {
        fs::create_dir_all(parent)?;
    }
    let mut file = OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o600)
        .open(&key_path)?;
    file.write_all(key.trim().as_bytes())?;
    Ok(key_path)
}

fn load_saved_api_key() -> Option<String> {
    fs::read_to_string(api_key_file())
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args = Args::parse();
    let tr = I18n::load(args.lang.as_deref());

    if let Some(ref key_to_save) = args.save_key {
        let key_path = save_api_key_securely(key_to_save)?;
        let path_str = key_path.display().to_string();
        println!(
            "[OK] {}",
            I18n::fmt(&tr.key_saved, &[("path", &path_str)])
        );
        return Ok(());
    }

    let _lock = match InstanceLock::acquire() {
        Some(lock) => lock,
        None => {
            println!("[BUSY] {}", tr.instance_locked);
            send_notification(
                &tr.notify_downloading_title,
                &tr.notify_downloading_body,
                None,
            );
            return Ok(());
        }
    };

    if args.apply && !args.preview {
        send_notification(&tr.notify_fetching_title, &tr.notify_fetching_body, None);
    }

    let out_dir = args.output.unwrap_or_else(default_wallpaper_dir);
    fs::create_dir_all(&out_dir)?;

    let effective_api_key = args
        .api_key
        .clone()
        .or_else(load_saved_api_key);

    let effective_sorting = if args.random {
        "random".to_string()
    } else {
        args.sorting.clone()
    };

    let effective_purity = if args.nsfw {
        if effective_api_key.is_none() {
            println!("{}", tr.warn_nsfw_no_key);
            "010".to_string()
        } else if args.purity != "100" {
            args.purity.clone()
        } else {
            "011".to_string()
        }
    } else if args.sketchy {
        "110".to_string()
    } else {
        args.purity.clone()
    };

    let effective_categories = if (args.nsfw || args.sketchy) && args.categories == "110" {
        "111".to_string()
    } else {
        args.categories.clone()
    };

    let agent = ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(10))
        .timeout_read(Duration::from_secs(60))
        .user_agent("wallhaven-dl-hyprland/0.1.0")
        .build();

    let mut req = agent
        .get("https://wallhaven.cc/api/v1/search")
        .query("categories", &effective_categories)
        .query("purity", &effective_purity)
        .query("sorting", &effective_sorting)
        .query("topRange", &args.top_range)
        .query("atleast", &args.atleast)
        .query("ratios", &args.ratios)
        .query("page", &args.page.to_string());

    if let Some(ref q) = args.query {
        req = req.query("q", q);
    } else if args.tokyo_night {
        req = req.query("q", "night city");
    }

    if let Some(ref c) = args.color {
        req = req.query("colors", c.trim_start_matches('#'));
    }

    if let Some(ref key) = effective_api_key {
        req = req.query("apikey", key);
    }

    println!(
        ">> {}",
        I18n::fmt(
            &tr.requesting_api,
            &[
                ("sorting", &effective_sorting),
                ("purity", &effective_purity),
                ("categories", &effective_categories),
                ("atleast", &args.atleast),
            ]
        )
    );

    let mut resp: SearchResponse = serde_json::from_reader(req.call()?.into_reader())?;
    // Drop malformed entries rather than letting an empty id/path poison the whole batch.
    resp.data.retain(|w| !w.id.is_empty() && !w.path.is_empty());

    if resp.data.is_empty() {
        println!("[WARN] {}", tr.no_results);
        return Ok(());
    }

    if args.preview {
        // Kitty sets KITTY_WINDOW_ID; TERM is a secondary hint. Other terminals
        // do not understand the kitty graphics protocol, so skip images there
        // instead of dumping escape sequences into the interactive prompt.
        let kitty_graphics = env::var("KITTY_WINDOW_ID")
            .map(|v| !v.is_empty())
            .unwrap_or(false)
            || env::var("TERM")
                .map(|t| t.to_lowercase().contains("kitty"))
                .unwrap_or(false);

        if !kitty_graphics {
            eprintln!("[WARN] {}", tr.preview_not_kitty);
        }

        let preview_count = args.limit.min(resp.data.len());
        let items = &resp.data[..preview_count];
        let tmp_dir = env::temp_dir().join("wallhaven-previews");
        fs::create_dir_all(&tmp_dir)?;

        let count_str = preview_count.to_string();
        println!(
            "\n>> {}\n",
            I18n::fmt(&tr.loading_previews, &[("count", &count_str)])
        );

        let sep = "-".repeat(64);
        for (idx, item) in items.iter().enumerate() {
            let size_mb = format!("{:.2}", item.file_size as f64 / (1024.0 * 1024.0));
            let idx_str = (idx + 1).to_string();
            let fav_str = item.favorites.to_string();
            println!("{}", sep);
            println!(
                "{}",
                I18n::fmt(
                    &tr.preview_item_header,
                    &[
                        ("idx", &idx_str),
                        ("id", &item.id),
                        ("res", &item.resolution),
                        ("fav", &fav_str),
                        ("size", &size_mb),
                    ]
                )
            );

            // Download into a temporary file first, then atomically rename it.
            // This prevents a truncated/empty thumbnail from being cached forever
            // when the connection drops mid-transfer.
            let thumb_name = format!("thumb-{}.jpg", safe_component(&item.id));
            let thumb_path = tmp_dir.join(&thumb_name);
            if !thumb_path.exists() && kitty_graphics {
                let tmp = tmp_dir.join(format!(".{}.{}.part", thumb_name, process::id()));
                let url = if item.thumbs.large.is_empty() {
                    &item.thumbs.original
                } else {
                    &item.thumbs.large
                };
                let fetched: Result<(), Box<dyn std::error::Error>> = (|| {
                    let t_resp = agent.get(url).call()?;
                    let mut f = File::create(&tmp)?;
                    io::copy(&mut t_resp.into_reader(), &mut f)?;
                    f.flush()?;
                    drop(f);
                    fs::rename(&tmp, &thumb_path)?;
                    Ok(())
                })();
                if fetched.is_err() {
                    let _ = fs::remove_file(&tmp);
                }
            }

            if thumb_path.exists() && kitty_graphics {
                let _ = Command::new("kitten")
                    .args([
                        "icat",
                        "--align",
                        "left",
                        thumb_path.to_str().unwrap_or_default(),
                    ])
                    .status();
            }
        }
        println!("{}", sep);
        print!("\n>> {}", tr.preview_prompt);
        io::stdout().flush()?;

        let mut input = String::new();
        io::stdin().read_line(&mut input)?;
        let input = input.trim();
        if input.is_empty() || input.eq_ignore_ascii_case("q") {
            println!("{}", tr.cancelled);
            return Ok(());
        }

        let mut apply_idx: Option<usize> = None;
        let mut selected_indices: Vec<usize> = Vec::new();

        if input.eq_ignore_ascii_case("all") {
            selected_indices.extend(0..preview_count);
        } else {
            for token in input.split_whitespace() {
                if let Some(num_str) = token.strip_prefix('a').or_else(|| token.strip_prefix('A')) {
                    if let Ok(n) = num_str.parse::<usize>()
                        && (1..=preview_count).contains(&n)
                    {
                        if !selected_indices.contains(&(n - 1)) {
                            selected_indices.push(n - 1);
                        }
                        apply_idx = Some(n - 1);
                    }
                } else if let Ok(n) = token.parse::<usize>()
                    && (1..=preview_count).contains(&n)
                    && !selected_indices.contains(&(n - 1))
                {
                    selected_indices.push(n - 1);
                }
            }
        }

        let mut selected_paths: Vec<PathBuf> = Vec::new();

        for &i in &selected_indices {
            let item = &items[i];
            let dest_path = out_dir.join(item.filename());
            if !dest_path.exists() {
                println!(
                    ">> {}",
                    I18n::fmt(
                        &tr.downloading_original,
                        &[("id", &item.id), ("res", &item.resolution)]
                    )
                );
                match download_wallpaper(&agent, item, &out_dir) {
                    Ok(p) => {
                        let p_str = p.display().to_string();
                        println!("[OK] {}", I18n::fmt(&tr.saved_to, &[("path", &p_str)]));
                    }
                    Err(e) => {
                        let err_str = e.to_string();
                        eprintln!(
                            "[ERR] {}",
                            I18n::fmt(
                                &tr.download_failed,
                                &[("id", &item.id), ("err", &err_str)]
                            )
                        );
                    }
                }
            } else {
                let p_str = dest_path.display().to_string();
                println!(
                    "[INFO] {}",
                    I18n::fmt(&tr.already_exists, &[("path", &p_str)])
                );
            }
            selected_paths.push(dest_path);
        }

        // Apply exactly ONE wallpaper, even when several were selected.
        // Applying on every iteration used to trigger repeated animations/notifications.
        let apply_target = if let Some(i) = apply_idx {
            Some(out_dir.join(items[i].filename()))
        } else if args.apply {
            selected_paths.last().cloned()
        } else {
            None
        };

        if let Some(p) = apply_target
            && p.exists()
        {
            apply_wallpaper(&p, &tr);
        }
        return Ok(());
    }

    let mut downloaded_files: Vec<PathBuf> = Vec::new();

    for item in resp.data {
        if downloaded_files.len() >= args.limit {
            break;
        }

        let filename = item.filename();
        let dest_path = out_dir.join(&filename);

        if dest_path.exists() {
            println!("{}", I18n::fmt(&tr.skip_existing, &[("name", &filename)]));
            continue;
        }

        let size_mb = format!("{:.2}", item.file_size as f64 / (1024.0 * 1024.0));
        let fav_str = item.favorites.to_string();
        println!(
            ">> {}",
            I18n::fmt(
                &tr.downloading_item,
                &[
                    ("id", &item.id),
                    ("res", &item.resolution),
                    ("fav", &fav_str),
                    ("size", &size_mb),
                ]
            )
        );

        match download_wallpaper(&agent, &item, &out_dir) {
            Ok(path) => {
                let p_str = path.display().to_string();
                println!("[OK] {}", I18n::fmt(&tr.saved_to, &[("path", &p_str)]));
                downloaded_files.push(path);
            }
            Err(e) => {
                let err_str = e.to_string();
                eprintln!(
                    "[ERR] {}",
                    I18n::fmt(
                        &tr.download_failed,
                        &[("id", &item.id), ("err", &err_str)]
                    )
                );
            }
        }
    }

    if downloaded_files.is_empty() {
        println!("[INFO] {}", tr.all_exist_on_page);
        if args.apply && effective_sorting != "random" {
            println!(">> {}", tr.fallback_random);
            let mut rand_req = agent
                .get("https://wallhaven.cc/api/v1/search")
                .query("categories", &effective_categories)
                .query("purity", &effective_purity)
                .query("sorting", "random")
                .query("atleast", &args.atleast)
                .query("ratios", &args.ratios);

            if let Some(ref q) = args.query {
                rand_req = rand_req.query("q", q);
            } else if args.tokyo_night {
                rand_req = rand_req.query("q", "night city");
            }
            if let Some(ref c) = args.color {
                rand_req = rand_req.query("colors", c.trim_start_matches('#'));
            }
            if let Some(ref key) = effective_api_key {
                rand_req = rand_req.query("apikey", key);
            }

            let mut rand_resp: SearchResponse =
                serde_json::from_reader(rand_req.call()?.into_reader())?;
            rand_resp
                .data
                .retain(|w| !w.id.is_empty() && !w.path.is_empty());
            for item in rand_resp.data {
                let dest_path = out_dir.join(item.filename());
                if dest_path.exists() {
                    continue;
                }
                if let Ok(path) = download_wallpaper(&agent, &item, &out_dir) {
                    apply_wallpaper(&path, &tr);
                    return Ok(());
                }
            }
            println!("[WARN] {}", tr.fallback_no_new);
        }
    } else {
        let count = downloaded_files.len();
        let count_str = count.to_string();
        let dir_str = out_dir.display().to_string();
        println!(
            "[OK] {}",
            I18n::fmt(
                &tr.download_summary,
                &[("count", &count_str), ("path", &dir_str)]
            )
        );
        if !args.apply {
            let body = I18n::fmt(&tr.notify_done_body, &[("count", &count_str)]);
            send_notification(
                &tr.notify_done_title,
                &body,
                downloaded_files.first().map(|p| p.as_path()),
            );
        }
        if args.apply
            && let Some(first) = downloaded_files.first()
        {
            apply_wallpaper(first, &tr);
        }
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn instance_lock_is_exclusive_and_released_on_drop() {
        let first = InstanceLock::acquire().expect("first acquire should succeed");
        assert!(
            InstanceLock::acquire().is_none(),
            "a second concurrent lock must be refused"
        );
        drop(first);
        assert!(
            InstanceLock::acquire().is_some(),
            "the lock must be released when the guard is dropped"
        );
    }

    #[test]
    fn safe_component_strips_path_traversal() {
        assert_eq!(safe_component("../../etc/passwd"), ".._.._etc_passwd");
        assert_eq!(safe_component("1920x1080"), "1920x1080");
    }
}
