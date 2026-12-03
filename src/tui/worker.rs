use crate::api::{SearchParams, SearchResponse, WallhavenClient, WallpaperInfo};
use crate::blocklist;
use crate::cli::{ApplyOptions, Sorting};
use crate::download;
use crate::i18n::I18n;
use crate::theme::{self, Rgb};
use crate::wallpaper;
use image::DynamicImage;
use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread;

const IMAGE_POOL_WORKERS: usize = 4;
const MAX_HD_CACHE_FILES: usize = 30;

pub enum WorkerCommand {
    UpdateApiKey(Option<String>),
    Search {
        req_id: u64,
        params: SearchParams,
        blocked_ids: HashSet<String>,
        theme_palette: Vec<Rgb>,
    },
    LoadThumb {
        key: String,
        url: String,
        cache_path: PathBuf,
        is_hd: bool,
    },
    LoadLocalImage {
        key: String,
        path: PathBuf,
    },
    DownloadWallpaper {
        item: WallpaperInfo,
        out_dir: PathBuf,
        hd_cache_path: PathBuf,
        apply: bool,
        apply_opts: ApplyOptions,
    },
    ApplyLocal {
        path: PathBuf,
        apply_opts: ApplyOptions,
        record_history: bool,
    },
}

pub enum WorkerEvent {
    SearchDone {
        req_id: u64,
        result: Result<SearchResponse, String>,
    },
    ImageLoaded {
        key: String,
        image: DynamicImage,
        is_hd: bool,
    },
    ImageFailed {
        key: String,
    },
    DownloadDone {
        id: String,
        result: Result<PathBuf, String>,
        applied: Option<bool>,
    },
    ApplyDone {
        path: PathBuf,
        ok: bool,
    },
}

enum ImageJob {
    Thumb {
        key: String,
        url: String,
        cache_path: PathBuf,
        agent: ureq::Agent,
        is_hd: bool,
    },
    Local {
        key: String,
        path: PathBuf,
    },
}

pub struct WorkerHandle {
    pub tx: Sender<WorkerCommand>,
    pub rx: Receiver<WorkerEvent>,
}

pub fn spawn_worker(initial_api_key: Option<String>, lang: Option<String>) -> WorkerHandle {
    let (cmd_tx, cmd_rx) = mpsc::channel::<WorkerCommand>();
    let (evt_tx, evt_rx) = mpsc::channel::<WorkerEvent>();

    // Bounded worker pool for thumbnail fetching and image decoding so rapid scrolling
    // never spawns unbounded OS threads or trips Wallhaven's 45 req/min rate limit.
    let (img_tx, img_rx) = mpsc::channel::<ImageJob>();
    let shared_img_rx = Arc::new(Mutex::new(img_rx));
    for _ in 0..IMAGE_POOL_WORKERS {
        let rx_clone = Arc::clone(&shared_img_rx);
        let evt_clone = evt_tx.clone();
        thread::spawn(move || {
            loop {
                let job = {
                    let Ok(guard) = rx_clone.lock() else {
                        break;
                    };
                    guard.recv()
                };
                let Ok(job) = job else {
                    break;
                };
                match job {
                    ImageJob::Thumb {
                        key,
                        url,
                        cache_path,
                        agent,
                        is_hd,
                    } => {
                        let ready = if cache_path.exists() {
                            true
                        } else {
                            let ok =
                                download::download_to_file(&agent, &url, &cache_path, Some(0o600))
                                    .is_ok();
                            if ok
                                && is_hd
                                && let Some(dir) = cache_path.parent()
                            {
                                prune_hd_cache(dir, MAX_HD_CACHE_FILES);
                            }
                            ok
                        };
                        if ready
                            && let Ok(reader) = image::ImageReader::open(&cache_path)
                            && let Ok(guessed) = reader.with_guessed_format()
                            && let Ok(img) = guessed.decode()
                        {
                            let resized = if img.width() > 1600 || img.height() > 900 {
                                img.thumbnail(1600, 900)
                            } else {
                                img
                            };
                            let _ = evt_clone.send(WorkerEvent::ImageLoaded {
                                key,
                                image: resized,
                                is_hd,
                            });
                        } else {
                            let _ = evt_clone.send(WorkerEvent::ImageFailed { key });
                        }
                    }
                    ImageJob::Local { key, path } => {
                        if let Ok(reader) = image::ImageReader::open(&path)
                            && let Ok(guessed) = reader.with_guessed_format()
                            && let Ok(img) = guessed.decode()
                        {
                            // Keep HD detail up to 1600x900 for crisp Kitty/Sixel preview.
                            let resized = if img.width() > 1600 || img.height() > 900 {
                                img.thumbnail(1600, 900)
                            } else {
                                img
                            };
                            let _ = evt_clone.send(WorkerEvent::ImageLoaded {
                                key,
                                image: resized,
                                is_hd: false,
                            });
                        } else {
                            let _ = evt_clone.send(WorkerEvent::ImageFailed { key });
                        }
                    }
                }
            }
        });
    }

    thread::spawn(move || {
        let tr = I18n::load(lang.as_deref());
        let mut client = WallhavenClient::new(initial_api_key);

        while let Ok(cmd) = cmd_rx.recv() {
            match cmd {
                WorkerCommand::UpdateApiKey(new_key) => {
                    client = WallhavenClient::new(new_key);
                }
                WorkerCommand::Search {
                    req_id,
                    params,
                    blocked_ids,
                    theme_palette,
                } => {
                    let result = match client.search(&params) {
                        Ok(mut resp) => {
                            blocklist::filter_blocked_wallpapers(&mut resp.data, &blocked_ids);
                            if !theme_palette.is_empty() && params.sorting != Sorting::Random {
                                theme::rank_by_theme_similarity(&mut resp.data, &theme_palette);
                            }
                            Ok(resp)
                        }
                        Err(err) => Err(err.localized_message(&tr)),
                    };
                    let _ = evt_tx.send(WorkerEvent::SearchDone { req_id, result });
                }
                WorkerCommand::LoadThumb {
                    key,
                    url,
                    cache_path,
                    is_hd,
                } => {
                    let _ = img_tx.send(ImageJob::Thumb {
                        key,
                        url,
                        cache_path,
                        agent: client.agent().clone(),
                        is_hd,
                    });
                }
                WorkerCommand::LoadLocalImage { key, path } => {
                    let _ = img_tx.send(ImageJob::Local { key, path });
                }
                WorkerCommand::DownloadWallpaper {
                    item,
                    out_dir,
                    hd_cache_path,
                    apply,
                    apply_opts,
                } => {
                    let agent = client.agent().clone();
                    let evt = evt_tx.clone();
                    let lang_copy = lang.clone();
                    thread::spawn(move || {
                        let tr_inner = I18n::load(lang_copy.as_deref());
                        let dest = out_dir.join(item.filename());
                        let dl_res = if dest.exists() {
                            Ok(dest)
                        } else if hd_cache_path.exists() {
                            copy_cached_atomic(&hd_cache_path, &dest).or_else(|_| {
                                download::download_wallpaper(&agent, &item, &out_dir)
                                    .map_err(|e| e.to_string())
                            })
                        } else {
                            download::download_wallpaper(&agent, &item, &out_dir)
                                .map_err(|e| e.to_string())
                        };
                        let applied = match (&dl_res, apply) {
                            (Ok(path), true) => Some(wallpaper::apply_wallpaper(
                                path,
                                &apply_opts,
                                &tr_inner,
                                true,
                                true,
                            )),
                            _ => None,
                        };
                        let _ = evt.send(WorkerEvent::DownloadDone {
                            id: item.id,
                            result: dl_res,
                            applied,
                        });
                    });
                }
                WorkerCommand::ApplyLocal {
                    path,
                    apply_opts,
                    record_history,
                } => {
                    let evt = evt_tx.clone();
                    let lang_copy = lang.clone();
                    thread::spawn(move || {
                        let tr_inner = I18n::load(lang_copy.as_deref());
                        let ok = wallpaper::apply_wallpaper(
                            &path,
                            &apply_opts,
                            &tr_inner,
                            true,
                            record_history,
                        );
                        let _ = evt.send(WorkerEvent::ApplyDone { path, ok });
                    });
                }
            }
        }
    });

    WorkerHandle {
        tx: cmd_tx,
        rx: evt_rx,
    }
}

fn copy_cached_atomic(src: &std::path::Path, dest: &std::path::Path) -> Result<PathBuf, String> {
    let parent = dest.parent().unwrap_or_else(|| std::path::Path::new("."));
    let name = dest
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "wallpaper".to_string());
    let tmp = parent.join(format!(".{}.{}.part", name, std::process::id()));
    let res = (|| -> Result<PathBuf, String> {
        std::fs::copy(src, &tmp).map_err(|e| e.to_string())?;
        std::fs::rename(&tmp, dest).map_err(|e| e.to_string())?;
        Ok(dest.to_path_buf())
    })();
    if res.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    res
}

fn prune_hd_cache(dir: &std::path::Path, max_keep: usize) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let mut hd_files: Vec<(std::time::SystemTime, PathBuf)> = entries
        .flatten()
        .filter_map(|e| {
            let path = e.path();
            let name = path.file_name()?.to_str()?;
            if !name.starts_with("hd-") || !path.is_file() {
                return None;
            }
            let mtime = e
                .metadata()
                .ok()
                .and_then(|m| m.modified().ok())
                .unwrap_or(std::time::SystemTime::UNIX_EPOCH);
            Some((mtime, path))
        })
        .collect();
    if hd_files.len() <= max_keep {
        return;
    }
    hd_files.sort_by_key(|(t, _)| std::cmp::Reverse(*t));
    for (_, old_path) in hd_files.into_iter().skip(max_keep) {
        let _ = std::fs::remove_file(old_path);
    }
}
