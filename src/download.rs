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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::ThumbsInfo;
    use std::env;
    use std::io::Read;
    use std::net::{TcpListener, TcpStream};
    use std::time::{Duration, Instant};

    const MOCK_IO_TIMEOUT: Duration = Duration::from_secs(3);

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = env::temp_dir().join(format!("wallhaven-dl-dl-test-{}-{}", tag, process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn accept_with_timeout(listener: &TcpListener, timeout: Duration) -> Option<TcpStream> {
        let deadline = Instant::now() + timeout;
        loop {
            match listener.accept() {
                Ok((stream, _)) => return Some(stream),
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                    if Instant::now() >= deadline {
                        return None;
                    }
                    thread::sleep(Duration::from_millis(5));
                }
                Err(_) => return None,
            }
        }
    }

    fn read_http_request(stream: &mut TcpStream, timeout: Duration) -> String {
        let _ = stream.set_nonblocking(false);
        let _ = stream.set_read_timeout(Some(timeout));
        let _ = stream.set_write_timeout(Some(timeout));
        let mut data = Vec::new();
        let mut chunk = [0u8; 1024];
        let deadline = Instant::now() + timeout;
        while Instant::now() < deadline {
            match stream.read(&mut chunk) {
                Ok(0) => break,
                Ok(n) => {
                    data.extend_from_slice(&chunk[..n]);
                    if data.windows(4).any(|w| w == b"\r\n\r\n") || data.len() >= 16384 {
                        break;
                    }
                }
                Err(e)
                    if matches!(
                        e.kind(),
                        io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut
                    ) =>
                {
                    break;
                }
                Err(_) => break,
            }
        }
        String::from_utf8_lossy(&data).into_owned()
    }

    fn spawn_file_server(
        routes: Vec<(&'static str, &'static str, Vec<u8>)>,
    ) -> (String, thread::JoinHandle<()>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let addr = listener.local_addr().unwrap();
        let base = format!("http://{}", addr);
        let expected_requests = routes.len();
        let handle = thread::spawn(move || {
            for _ in 0..expected_requests {
                let Some(mut stream) = accept_with_timeout(&listener, MOCK_IO_TIMEOUT) else {
                    break;
                };
                let req = read_http_request(&mut stream, MOCK_IO_TIMEOUT);
                let req_path = req
                    .lines()
                    .next()
                    .and_then(|l| l.split_whitespace().nth(1))
                    .unwrap_or("");
                let (status, body) = routes
                    .iter()
                    .find(|(path, _, _)| *path == req_path)
                    .map(|(_, status, body)| (*status, body.as_slice()))
                    .unwrap_or(("404 Not Found", b"not found".as_slice()));
                let header = format!(
                    "HTTP/1.1 {}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    status,
                    body.len()
                );
                let _ = stream.write_all(header.as_bytes());
                let _ = stream.write_all(body);
                let _ = stream.flush();
            }
        });
        (base, handle)
    }

    #[test]
    fn safe_component_strips_path_traversal_and_dots() {
        assert_eq!(safe_component("../../etc/passwd"), "______etc_passwd");
        assert_eq!(safe_component("1920x1080"), "1920x1080");
        assert_eq!(safe_component("ab-12_cd"), "ab-12_cd");
    }

    #[test]
    fn wallpaper_filename_and_thumb_url_cover_all_variants() {
        let png = WallpaperInfo {
            id: "xyz99".to_string(),
            resolution: "2560x1440".to_string(),
            file_type: "image/png".to_string(),
            thumbs: ThumbsInfo {
                large: "https://th/lg.jpg".to_string(),
                original: "https://th/orig.jpg".to_string(),
            },
            ..Default::default()
        };
        assert_eq!(png.filename(), "wallhaven-xyz99-2560x1440.png");
        assert_eq!(png.thumb_url(), Some("https://th/lg.jpg"));

        let webp = WallpaperInfo {
            id: "w1".to_string(),
            resolution: "1920x1080".to_string(),
            file_type: "image/webp".to_string(),
            thumbs: ThumbsInfo {
                large: String::new(),
                original: "https://th/orig.jpg".to_string(),
            },
            ..Default::default()
        };
        assert_eq!(webp.filename(), "wallhaven-w1-1920x1080.webp");
        assert_eq!(webp.thumb_url(), Some("https://th/orig.jpg"));

        let jpg = WallpaperInfo {
            id: "j1".to_string(),
            resolution: "1920x1080".to_string(),
            file_type: "image/jpeg".to_string(),
            ..Default::default()
        };
        assert_eq!(jpg.filename(), "wallhaven-j1-1920x1080.jpg");
        assert_eq!(jpg.thumb_url(), None);
    }

    #[test]
    fn download_to_file_atomic_mode_and_error_cleanup() {
        let dir = temp_dir("atomic");
        let agent = ureq::AgentBuilder::new().build();

        let empty_dest = dir.join("empty.jpg");
        assert!(download_to_file(&agent, "", &empty_dest, None).is_err());
        assert!(!empty_dest.exists());

        let (base, handle) = spawn_file_server(vec![
            ("/ok", "200 OK", b"fake-jpeg-bytes".to_vec()),
            ("/err", "500 Internal Server Error", b"fail".to_vec()),
            ("/rename-fail", "200 OK", b"part-cleanup-bytes".to_vec()),
        ]);

        let ok_dest = dir.join("thumb.jpg");
        download_to_file(&agent, &format!("{}/ok", base), &ok_dest, Some(0o600)).unwrap();
        assert_eq!(fs::read(&ok_dest).unwrap(), b"fake-jpeg-bytes");
        let mode = fs::metadata(&ok_dest).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600);

        let fail_dest = dir.join("broken.jpg");
        assert!(download_to_file(&agent, &format!("{}/err", base), &fail_dest, None).is_err());
        assert!(!fail_dest.exists());

        // Exercise failure AFTER `.part` creation: HTTP 200 writes the `.part` file,
        // then `fs::rename` fails because `dest_path` is an existing directory.
        let dir_dest = dir.join("existing-dir");
        fs::create_dir(&dir_dest).unwrap();
        assert!(
            download_to_file(&agent, &format!("{}/rename-fail", base), &dir_dest, None).is_err()
        );
        assert!(dir_dest.is_dir());

        let leftover_parts: Vec<_> = fs::read_dir(&dir)
            .unwrap()
            .flatten()
            .filter(|e| e.file_name().to_string_lossy().ends_with(".part"))
            .collect();
        assert!(leftover_parts.is_empty());

        handle.join().unwrap();
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn download_wallpapers_parallel_preserves_index_order() {
        let dir = temp_dir("parallel");
        let agent = ureq::AgentBuilder::new().build();
        let (base, handle) = spawn_file_server(vec![
            ("/1", "200 OK", b"img-a".to_vec()),
            ("/2", "200 OK", b"img-b".to_vec()),
            ("/3", "200 OK", b"img-c".to_vec()),
        ]);

        let items = vec![
            WallpaperInfo {
                id: "aaa".to_string(),
                resolution: "1920x1080".to_string(),
                file_type: "image/jpeg".to_string(),
                path: format!("{}/1", base),
                ..Default::default()
            },
            WallpaperInfo {
                id: "bbb".to_string(),
                resolution: "1920x1080".to_string(),
                file_type: "image/png".to_string(),
                path: format!("{}/2", base),
                ..Default::default()
            },
            WallpaperInfo {
                id: "ccc".to_string(),
                resolution: "1920x1080".to_string(),
                file_type: "image/webp".to_string(),
                path: format!("{}/3", base),
                ..Default::default()
            },
        ];

        let results = download_wallpapers_parallel(&agent, &items, &dir);
        assert_eq!(results.len(), 3);
        let expected = [
            (0usize, "wallhaven-aaa-1920x1080.jpg", b"img-a".as_slice()),
            (1usize, "wallhaven-bbb-1920x1080.png", b"img-b".as_slice()),
            (2usize, "wallhaven-ccc-1920x1080.webp", b"img-c".as_slice()),
        ];
        for ((idx, res), (exp_idx, exp_name, exp_bytes)) in results.iter().zip(expected.iter()) {
            assert_eq!(idx, exp_idx);
            let path = res.as_ref().expect("download should succeed");
            assert_eq!(path.file_name().and_then(|n| n.to_str()), Some(*exp_name));
            assert_eq!(fs::read(path).unwrap(), *exp_bytes);
        }

        handle.join().unwrap();
        let _ = fs::remove_dir_all(&dir);
    }
}
