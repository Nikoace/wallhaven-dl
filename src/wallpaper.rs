use crate::blocklist;
use crate::cli::{ApplyOptions, WallpaperBackend};
use crate::config;
use crate::i18n::I18n;
use std::collections::HashSet;
use std::collections::hash_map::RandomState;
use std::env;
use std::ffi::OsString;
use std::fs;
use std::hash::{BuildHasher, Hasher};
use std::io;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// Locate an executable binary on `$PATH` without invoking a shell.
pub fn find_in_path(bin: &str) -> Option<PathBuf> {
    let candidate_direct = Path::new(bin);
    if bin.contains('/')
        && let Ok(meta) = fs::metadata(candidate_direct)
        && meta.is_file()
        && (meta.permissions().mode() & 0o111 != 0)
    {
        return Some(candidate_direct.to_path_buf());
    }

    let path_var = env::var_os("PATH")?;
    for dir in env::split_paths(&path_var) {
        let candidate = dir.join(bin);
        if let Ok(meta) = fs::metadata(&candidate)
            && meta.is_file()
            && (meta.permissions().mode() & 0o111 != 0)
        {
            return Some(candidate);
        }
    }
    None
}

/// Shell-free quote-aware tokenizer for custom `--apply-cmd` templates.
pub fn split_command_tokens(cmd: &str) -> Result<Vec<String>, String> {
    let mut tokens = Vec::new();
    let mut current = String::new();
    let mut in_single = false;
    let mut in_double = false;
    let mut escaped = false;

    for ch in cmd.chars() {
        if escaped {
            current.push(ch);
            escaped = false;
            continue;
        }
        match ch {
            '\\' if !in_single => escaped = true,
            '\'' if !in_double => in_single = !in_single,
            '"' if !in_single => in_double = !in_double,
            c if c.is_whitespace() && !in_single && !in_double => {
                if !current.is_empty() {
                    tokens.push(std::mem::take(&mut current));
                }
            }
            c => current.push(c),
        }
    }

    if escaped || in_single || in_double {
        return Err("unterminated quote or escape in --apply-cmd".to_string());
    }
    if !current.is_empty() {
        tokens.push(current);
    }
    if tokens.is_empty() {
        return Err("empty --apply-cmd".to_string());
    }
    Ok(tokens)
}

fn substitute_path_in_token(token: &str, img_path: &Path) -> (OsString, bool) {
    if let Some((prefix, suffix)) = token.split_once("{path}") {
        let mut out = OsString::from(prefix);
        out.push(img_path.as_os_str());
        out.push(suffix);
        (out, true)
    } else {
        (OsString::from(token), false)
    }
}

fn daemon_is_ready(client_bin: &Path) -> bool {
    Command::new(client_bin)
        .arg("query")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

fn ensure_daemon_running(client_bin: &Path, daemon_name: &str) -> bool {
    if daemon_is_ready(client_bin) {
        return true;
    }
    let Some(daemon_bin) = find_in_path(daemon_name) else {
        return false;
    };
    if Command::new(daemon_bin)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .is_err()
    {
        return false;
    }

    for _ in 0..20 {
        thread::sleep(Duration::from_millis(100));
        if daemon_is_ready(client_bin) {
            return true;
        }
    }
    false
}

fn apply_via_swww_like(
    bin_name: &str,
    daemon_name: &str,
    img_path: &Path,
    opts: &ApplyOptions,
    quiet: bool,
) -> Option<bool> {
    let client_bin = find_in_path(bin_name)?;
    let _ = ensure_daemon_running(&client_bin, daemon_name);

    let mut cmd = Command::new(&client_bin);
    cmd.arg("img").arg(img_path);
    if let Some(ref monitor) = opts.monitor {
        cmd.arg("-o").arg(monitor);
    }
    cmd.args([
        "--transition-type",
        &opts.transition.transition_type,
        "--transition-pos",
        &opts.transition.transition_pos,
        "--transition-step",
        &opts.transition.transition_step.to_string(),
        "--transition-fps",
        &opts.transition.transition_fps.to_string(),
    ]);
    if quiet {
        cmd.stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
    }

    let ok = cmd.status().map(|s| s.success()).unwrap_or(false);
    Some(ok)
}

fn apply_via_hyprpaper(img_path: &Path, opts: &ApplyOptions) -> Option<bool> {
    let hyprctl = find_in_path("hyprctl")?;
    find_in_path("hyprpaper")?;

    let preloaded = Command::new(&hyprctl)
        .args(["hyprpaper", "preload"])
        .arg(img_path)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false);
    if !preloaded {
        return Some(false);
    }

    let mut target = OsString::new();
    if let Some(ref monitor) = opts.monitor {
        target.push(monitor);
    }
    target.push(",");
    target.push(img_path.as_os_str());

    let applied = Command::new(&hyprctl)
        .args(["hyprpaper", "wallpaper"])
        .arg(&target)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false);

    Some(applied)
}

fn apply_via_custom_cmd(img_path: &Path, template: &str, quiet: bool) -> Option<bool> {
    let tokens = split_command_tokens(template).ok()?;
    let program = find_in_path(&tokens[0])?;
    let mut cmd = Command::new(program);
    let mut replaced = false;
    for tok in &tokens[1..] {
        let (arg, did_replace) = substitute_path_in_token(tok, img_path);
        replaced |= did_replace;
        cmd.arg(arg);
    }
    if !replaced {
        cmd.arg(img_path);
    }
    if quiet {
        cmd.stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
    }
    let ok = cmd.status().map(|s| s.success()).unwrap_or(false);
    Some(ok)
}

pub fn apply_wallpaper(
    img_path: &Path,
    opts: &ApplyOptions,
    tr: &I18n,
    quiet: bool,
    record_history: bool,
) -> bool {
    if !quiet {
        let img_display = img_path.display().to_string();
        println!(
            ">> {}",
            I18n::fmt(&tr.applying_wallpaper, &[("path", &img_display)])
        );
    }

    let mut last_failed_backend: Option<&str> = None;

    let try_awww = || apply_via_swww_like("awww", "awww-daemon", img_path, opts, quiet);
    let try_swww = || apply_via_swww_like("swww", "swww-daemon", img_path, opts, quiet);
    let try_hypr = || apply_via_hyprpaper(img_path, opts);
    let try_cmd = || {
        opts.apply_cmd
            .as_deref()
            .and_then(|t| apply_via_custom_cmd(img_path, t, quiet))
    };

    let succeeded = match opts.backend {
        WallpaperBackend::Awww => match try_awww() {
            Some(true) => true,
            Some(false) => {
                last_failed_backend = Some("awww");
                false
            }
            None => false,
        },
        WallpaperBackend::Swww => match try_swww() {
            Some(true) => true,
            Some(false) => {
                last_failed_backend = Some("swww");
                false
            }
            None => false,
        },
        WallpaperBackend::Hyprpaper => match try_hypr() {
            Some(true) => true,
            Some(false) => {
                last_failed_backend = Some("hyprpaper");
                false
            }
            None => false,
        },
        WallpaperBackend::Cmd => match try_cmd() {
            Some(true) => true,
            Some(false) => {
                last_failed_backend = Some("cmd");
                false
            }
            None => {
                last_failed_backend = Some("cmd");
                false
            }
        },
        WallpaperBackend::Auto => {
            let mut ok = false;
            for (name, res) in [
                ("awww", try_awww()),
                ("swww", try_swww()),
                ("hyprpaper", try_hypr()),
                ("cmd", try_cmd()),
            ] {
                if let Some(success) = res {
                    if success {
                        ok = true;
                        break;
                    }
                    last_failed_backend = Some(name);
                }
            }
            ok
        }
    };

    if succeeded {
        if record_history {
            config::record_applied_wallpaper(img_path);
        }
        notify_applied(img_path, tr, opts.no_notify);
        return true;
    }

    if !quiet {
        if let Some(backend) = last_failed_backend {
            eprintln!(
                "[WARN] {}",
                I18n::fmt(&tr.warn_wallpaper_apply_failed, &[("backend", backend)])
            );
        } else {
            eprintln!("[WARN] {}", tr.warn_no_wallpaper_backend);
        }
    }
    false
}

fn notify_applied(img_path: &Path, tr: &I18n, no_notify: bool) {
    let name = img_path
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .to_string();
    let body = I18n::fmt(&tr.notify_updated_body, &[("name", &name)]);
    send_notification(&tr.notify_updated_title, &body, Some(img_path), no_notify);
}

pub fn send_notification(title: &str, body: &str, icon: Option<&Path>, no_notify: bool) {
    if no_notify {
        return;
    }
    let Some(notify_bin) = find_in_path("notify-send") else {
        return;
    };
    let mut cmd = Command::new(notify_bin);
    cmd.args(["-a", "Wallhaven", "-t", "3000"]);
    if let Some(ic) = icon {
        cmd.arg("-i").arg(ic);
    }
    let _ = cmd.arg(title).arg(body).status();
}

fn is_image_file(path: &Path) -> bool {
    let Some(ext) = path.extension().and_then(|e| e.to_str()) else {
        return false;
    };
    matches!(
        ext.to_ascii_lowercase().as_str(),
        "jpg" | "jpeg" | "png" | "webp"
    )
}

/// Pick a random non-blocked local wallpaper from `out_dir`, avoiding `exclude_current` when possible.
pub fn pick_random_local_wallpaper(
    out_dir: &Path,
    blocked_ids: &HashSet<String>,
    exclude_current: Option<&Path>,
) -> io::Result<Option<PathBuf>> {
    if !out_dir.exists() {
        return Ok(None);
    }

    let exclude_canon = exclude_current.and_then(|p| fs::canonicalize(p).ok());
    let mut all_valid = Vec::new();
    let mut non_current = Vec::new();

    for entry in fs::read_dir(out_dir)? {
        let entry = entry?;
        let path = entry.path();
        if !path.is_file() || !is_image_file(&path) {
            continue;
        }
        if let Some(id) = blocklist::extract_id_from_local_path(&path)
            && blocked_ids.contains(&id)
        {
            continue;
        }

        let canon = fs::canonicalize(&path).unwrap_or_else(|_| path.clone());
        let is_current = exclude_canon.as_ref().is_some_and(|c| c == &canon);
        if !is_current {
            non_current.push(path.clone());
        }
        all_valid.push(path);
    }

    let pool = if !non_current.is_empty() {
        non_current
    } else {
        all_valid
    };

    if pool.is_empty() {
        return Ok(None);
    }

    let mut hasher = RandomState::new().build_hasher();
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    hasher.write_u128(nanos);
    let idx = (hasher.finish() as usize) % pool.len();
    Ok(Some(pool[idx].clone()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process;

    #[test]
    fn split_command_tokens_handles_quotes_and_path_substitution() {
        let tokens = split_command_tokens("swaybg -i \"{path}\" -m 'fill mode'").unwrap();
        assert_eq!(tokens, vec!["swaybg", "-i", "{path}", "-m", "fill mode"]);
        let (sub, replaced) = substitute_path_in_token(&tokens[2], Path::new("/tmp/a b.png"));
        assert!(replaced);
        assert_eq!(sub, OsString::from("/tmp/a b.png"));
    }

    #[test]
    fn split_command_tokens_rejects_unclosed_quote() {
        assert!(split_command_tokens("swaybg -i \"unclosed").is_err());
    }

    #[test]
    fn pick_random_local_wallpaper_skips_blocked_and_current() {
        let dir = env::temp_dir().join(format!("wallhaven-dl-local-test-{}", process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();

        let blocked_file = dir.join("wallhaven-bad123-1920x1080.jpg");
        let current_file = dir.join("wallhaven-cur456-1920x1080.jpg");
        let good_file = dir.join("wallhaven-good78-1920x1080.png");
        fs::write(&blocked_file, b"1").unwrap();
        fs::write(&current_file, b"2").unwrap();
        fs::write(&good_file, b"3").unwrap();

        let mut blocked = HashSet::new();
        blocked.insert("bad123".to_string());

        let picked = pick_random_local_wallpaper(&dir, &blocked, Some(&current_file))
            .unwrap()
            .unwrap();
        assert_eq!(picked, good_file);
        let _ = fs::remove_dir_all(&dir);
    }
}
