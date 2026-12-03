use crate::api::WallpaperInfo;
use std::error::Error;
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::process;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::thread;

static TMP_SEQ: AtomicU64 = AtomicU64::new(0);
const THUMB_CONCURRENCY: usize = 4;
const WALLPAPER_CONCURRENCY: usize = 3;

/// Allow only safe ASCII characters inside a generated file name component.
/// Strips path separators and dots so traversal (`..`) and hidden files are impossible.
pub fn safe_component(s: &str) -> String {
    s.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect()
}

impl WallpaperInfo {
    pub fn ext(&self) -> &'static str {
        if self.file_type.contains("png") {
            "png"
        } else if self.file_type.contains("webp") {
            "webp"
        } else {
            "jpg"
        }
    }

    pub fn filename(&self) -> String {
        format!(
            "wallhaven-{}-{}.{}",
            safe_component(&self.id),
            safe_component(&self.resolution),
            self.ext()
        )
    }

    pub fn thumb_url(&self) -> Option<&str> {
        if !self.thumbs.large.is_empty() {
            Some(&self.thumbs.large)
        } else if !self.thumbs.original.is_empty() {
            Some(&self.thumbs.original)
        } else {
            None
        }
    }
}

/// Download any URL to `dest_path` using an atomic same-directory `.part` file.
pub fn download_to_file(
    agent: &ureq::Agent,
    url: &str,
    dest_path: &Path,
    mode: Option<u32>,
) -> Result<PathBuf, Box<dyn Error + Send + Sync>> {
    if url.is_empty() {
        return Err("empty download URL".into());
    }

    let parent = dest_path.parent().unwrap_or_else(|| Path::new("."));
    let base_name = dest_path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "download".to_string());
    let seq = TMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let tmp_path = parent.join(format!(".{}.{}.{}.part", base_name, process::id(), seq));

    let result: Result<PathBuf, Box<dyn Error + Send + Sync>> = (|| {
        let resp = agent.get(url).call()?;
        let mut reader = resp.into_reader();
        let mut opts = OpenOptions::new();
        opts.write(true).create(true).truncate(true);
        if let Some(m) = mode {
            opts.mode(m);
        }
        let mut out_file = opts.open(&tmp_path)?;
        if let Some(m) = mode {
            fs::set_permissions(&tmp_path, fs::Permissions::from_mode(m))?;
        }
        io::copy(&mut reader, &mut out_file)?;
        out_file.flush()?;
        drop(out_file);
        fs::rename(&tmp_path, dest_path)?;
        Ok(dest_path.to_path_buf())
    })();

    if result.is_err() {
        let _ = fs::remove_file(&tmp_path);
    }
    result
}

pub fn download_wallpaper(
    agent: &ureq::Agent,
    item: &WallpaperInfo,
    out_dir: &Path,
) -> Result<PathBuf, Box<dyn Error + Send + Sync>> {
    let dest_path = out_dir.join(item.filename());
    download_to_file(agent, &item.path, &dest_path, None)
}

/// Download multiple wallpapers concurrently (bounded to 3 workers) while preserving order.
pub fn download_wallpapers_parallel(
    agent: &ureq::Agent,
    items: &[WallpaperInfo],
    out_dir: &Path,
) -> Vec<(usize, Result<PathBuf, String>)> {
    if items.is_empty() {
        return Vec::new();
    }
    if items.len() == 1 {
        let res = download_wallpaper(agent, &items[0], out_dir).map_err(|e| e.to_string());
        return vec![(0, res)];
    }

    let next_idx = AtomicUsize::new(0);
    let results: Mutex<Vec<(usize, Result<PathBuf, String>)>> =
        Mutex::new(Vec::with_capacity(items.len()));
    let workers = WALLPAPER_CONCURRENCY.min(items.len());

    thread::scope(|s| {
        for _ in 0..workers {
            let idx_ref = &next_idx;
            let res_ref = &results;
            s.spawn(move || {
                loop {
                    let i = idx_ref.fetch_add(1, Ordering::Relaxed);
                    if i >= items.len() {
                        break;
                    }
                    let outcome =
                        download_wallpaper(agent, &items[i], out_dir).map_err(|e| e.to_string());
                    if let Ok(mut guard) = res_ref.lock() {
                        guard.push((i, outcome));
                    }
                }
            });
        }
    });

    let mut out = results.into_inner().unwrap_or_default();
    out.sort_by_key(|(i, _)| *i);
    out
}

pub fn thumb_cache_path(cache_dir: &Path, item: &WallpaperInfo) -> PathBuf {
    cache_dir.join(format!("thumb-{}.jpg", safe_component(&item.id)))
}

/// Prefetch missing thumbnails into `cache_dir` using bounded concurrency (up to 4 threads).
pub fn prefetch_thumbnails(agent: &ureq::Agent, items: &[WallpaperInfo], cache_dir: &Path) {
    let jobs: Vec<(&str, PathBuf)> = items
        .iter()
        .filter_map(|item| {
            let dest = thumb_cache_path(cache_dir, item);
            if dest.exists() {
                return None;
            }
            let url = item.thumb_url()?;
            Some((url, dest))
        })
        .collect();

    if jobs.is_empty() {
        return;
    }

    let next_idx = AtomicUsize::new(0);
    let worker_count = THUMB_CONCURRENCY.min(jobs.len());

    thread::scope(|s| {
        for _ in 0..worker_count {
            let jobs_ref = &jobs;
            let idx_ref = &next_idx;
            s.spawn(move || {
                loop {
                    let i = idx_ref.fetch_add(1, Ordering::Relaxed);
                    if i >= jobs_ref.len() {
                        break;
                    }
                    let (url, ref dest) = jobs_ref[i];
                    let _ = download_to_file(agent, url, dest, Some(0o600));
                }
            });
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn safe_component_strips_path_traversal_and_dots() {
        assert_eq!(safe_component("../../etc/passwd"), "______etc_passwd");
        assert_eq!(safe_component("1920x1080"), "1920x1080");
        assert_eq!(safe_component("ab-12_cd"), "ab-12_cd");
    }

    #[test]
    fn wallpaper_filename_respects_file_type() {
        let png = WallpaperInfo {
            id: "xyz99".to_string(),
            resolution: "2560x1440".to_string(),
            file_type: "image/png".to_string(),
            ..Default::default()
        };
        assert_eq!(png.filename(), "wallhaven-xyz99-2560x1440.png");

        let jpg = WallpaperInfo {
            id: "xyz99".to_string(),
            resolution: "1920x1080".to_string(),
            file_type: "image/jpeg".to_string(),
            ..Default::default()
        };
        assert_eq!(jpg.filename(), "wallhaven-xyz99-1920x1080.jpg");
    }
}
