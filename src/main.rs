mod api;
mod blocklist;
mod cli;
mod config;
mod download;
mod i18n;
mod lock;
mod theme;
mod tui;
mod wallpaper;

use api::{SearchParams, WallhavenClient, WallpaperInfo};
use blocklist::EffectiveBlocklist;
use clap::Parser;
use cli::{Args, ResolvedSettings, Sorting};
use config::{AppConfig, KeySaveError};
use i18n::I18n;
use lock::InstanceLock;
use ratatui_image::picker::Picker;
use std::collections::HashSet;
use std::fs;
use std::io::IsTerminal;
use std::path::PathBuf;
use std::process::ExitCode;

const MAX_AUTO_PAGES: u32 = 5;

fn main() -> ExitCode {
    let args = Args::parse();
    let initial_tr = I18n::load(args.lang.as_deref());

    let app_cfg = match config::load_app_config() {
        Ok(cfg) => cfg,
        Err(e) => {
            eprintln!(
                "[ERR] {}",
                I18n::fmt(&initial_tr.err_config_load, &[("err", &e)])
            );
            return ExitCode::FAILURE;
        }
    };

    let tr = if args.lang.is_none() && app_cfg.lang.is_some() {
        I18n::load(app_cfg.lang.as_deref())
    } else {
        initial_tr
    };

    match run(args, app_cfg, &tr) {
        Ok(()) => ExitCode::SUCCESS,
        Err(msg) => {
            eprintln!("[ERR] {}", msg);
            ExitCode::FAILURE
        }
    }
}

fn should_launch_tui(args: &Args, is_tty: bool) -> bool {
    if !is_tty {
        return false;
    }
    if args.preview {
        return true;
    }
    let has_headless_flag = args.apply
        || args.json
        || args.dry_run
        || args.id.is_some()
        || args.local
        || args.prev
        || args.limit.is_some()
        || args.query.is_some()
        || args.random
        || args.match_theme
        || args.color.is_some()
        || args.sketchy
        || args.nsfw
        || args.sorting.is_some()
        || args.resolutions.is_some();
    !has_headless_flag
}

fn handle_blocklist_commands(args: &Args, app_cfg: &AppConfig, tr: &I18n) -> Result<bool, String> {
    let has_mutations = !args.block_id.is_empty()
        || !args.unblock_id.is_empty()
        || !args.block_tag.is_empty()
        || !args.unblock_tag.is_empty();

    if !has_mutations && !args.list_blocked {
        return Ok(false);
    }

    let path = config::blocklist_file();
    let mut changed = false;

    if !args.block_id.is_empty() {
        let added = blocklist::add_blocked_ids(&path, &args.block_id)?;
        if !added.is_empty() {
            let joined = added.join(", ");
            println!(
                "[OK] {}",
                I18n::fmt(&tr.block_ids_added, &[("items", &joined)])
            );
            changed = true;
        }
    }
    if !args.unblock_id.is_empty() {
        let removed = blocklist::remove_blocked_ids(&path, &args.unblock_id)?;
        if !removed.is_empty() {
            let joined = removed.join(", ");
            println!(
                "[OK] {}",
                I18n::fmt(&tr.block_ids_removed, &[("items", &joined)])
            );
            changed = true;
        }
    }
    if !args.block_tag.is_empty() {
        let added = blocklist::add_blocked_tags(&path, &args.block_tag)?;
        if !added.is_empty() {
            let joined = added.join(", ");
            println!(
                "[OK] {}",
                I18n::fmt(&tr.block_tags_added, &[("items", &joined)])
            );
            changed = true;
        }
    }
    if !args.unblock_tag.is_empty() {
        let removed = blocklist::remove_blocked_tags(&path, &args.unblock_tag)?;
        if !removed.is_empty() {
            let joined = removed.join(", ");
            println!(
                "[OK] {}",
                I18n::fmt(&tr.block_tags_removed, &[("items", &joined)])
            );
            changed = true;
        }
    }

    if has_mutations && !changed && !args.list_blocked {
        println!("[INFO] {}", tr.block_none_changed);
    }

    if args.list_blocked {
        let managed = blocklist::load_managed_blocklist()?;
        let eff = blocklist::build_effective_blocklist(&app_cfg.blocklist, &managed, &[]);
        if eff.ids.is_empty() && eff.tags.is_empty() {
            println!("[INFO] {}", tr.blocklist_empty);
        } else {
            let path_str = path.display().to_string();
            println!(
                "{}",
                I18n::fmt(&tr.blocklist_header, &[("path", &path_str)])
            );
            let mut sorted_ids: Vec<String> = eff.ids.into_iter().collect();
            sorted_ids.sort();
            let ids_str = if sorted_ids.is_empty() {
                "-".to_string()
            } else {
                sorted_ids.join(", ")
            };
            let tags_str = if eff.tags.is_empty() {
                "-".to_string()
            } else {
                eff.tags.join(", ")
            };
            println!(
                "{}",
                I18n::fmt(&tr.blocklist_ids_label, &[("items", &ids_str)])
            );
            println!(
                "{}",
                I18n::fmt(&tr.blocklist_tags_label, &[("items", &tags_str)])
            );
        }
    }

    Ok(true)
}

fn run(args: Args, app_cfg: AppConfig, tr: &I18n) -> Result<(), String> {
    if let Some(ref raw_key_arg) = args.save_key {
        let key_input = config::read_key_input(raw_key_arg).map_err(|e| e.to_string())?;
        match config::save_api_key_securely(&key_input) {
            Ok(key_path) => {
                let path_str = key_path.display().to_string();
                println!("[OK] {}", I18n::fmt(&tr.key_saved, &[("path", &path_str)]));
                return Ok(());
            }
            Err(KeySaveError::Empty) => return Err(tr.err_empty_key.clone()),
            Err(KeySaveError::Io(e)) => return Err(e),
        }
    }

    if args.clear_cache {
        let removed = config::clear_preview_cache().map_err(|e| e.to_string())?;
        let count_str = removed.to_string();
        println!(
            "[OK] {}",
            I18n::fmt(&tr.cache_cleared, &[("count", &count_str)])
        );
        return Ok(());
    }

    if handle_blocklist_commands(&args, &app_cfg, tr)? {
        return Ok(());
    }

    let effective_api_key = args.api_key.clone().or_else(config::load_saved_api_key);
    let settings = cli::resolve_settings(&args, &app_cfg, effective_api_key.is_some())
        .map_err(|e| I18n::fmt(&tr.err_invalid_arg, &[("err", &e)]))?;

    let managed_blocklist = blocklist::load_managed_blocklist()?;
    let effective_blocklist =
        blocklist::build_effective_blocklist(&app_cfg.blocklist, &managed_blocklist, &args.exclude);

    if args.prev {
        return run_prev_rollback(&settings, tr);
    }

    if args.local {
        return run_local_random(&settings, &effective_blocklist, tr);
    }

    let is_tty = std::io::stdin().is_terminal() && std::io::stdout().is_terminal();
    if should_launch_tui(&args, is_tty) {
        let open_onboarding = config::needs_onboarding(&app_cfg);
        let lang_opt = args.lang.clone().or_else(|| app_cfg.lang.clone());
        let init = tui::app::TuiInit {
            picker: Picker::from_fontsize((8, 16)),
            app_cfg,
            settings,
            blocklist: effective_blocklist,
            initial_query: args.query,
            initial_page: args.page,
            initial_seed: args.seed,
            match_theme: args.match_theme,
            api_key: effective_api_key,
            lang: lang_opt,
            open_onboarding,
        };
        return tui::run_tui(init, tr);
    }

    let _lock = match InstanceLock::acquire() {
        Ok(Some(lock)) => lock,
        Ok(None) => {
            if !settings.quiet {
                println!("[BUSY] {}", tr.instance_locked);
            }
            wallpaper::send_notification(
                &tr.notify_downloading_title,
                &tr.notify_downloading_body,
                None,
                settings.apply_opts.no_notify,
            );
            return Ok(());
        }
        Err(e) => {
            let err_str = e.to_string();
            return Err(I18n::fmt(&tr.err_lock_io, &[("err", &err_str)]));
        }
    };

    let client = WallhavenClient::new(effective_api_key);

    if let Some(ref raw_id) = args.id {
        return run_direct_id(raw_id, &args, &settings, &client, tr);
    }

    if settings.warn_nsfw_no_key && !settings.quiet {
        println!("{}", tr.warn_nsfw_no_key);
    }

    let (api_color, theme_palette) = resolve_color_and_theme(&args, &settings, tr);

    if args.apply && !args.dry_run && !args.json {
        wallpaper::send_notification(
            &tr.notify_fetching_title,
            &tr.notify_fetching_body,
            None,
            settings.apply_opts.no_notify,
        );
    }

    if !args.dry_run && !args.json {
        fs::create_dir_all(&settings.output_dir).map_err(|e| e.to_string())?;
    }

    let effective_query =
        blocklist::apply_tag_exclusions(args.query.as_deref(), &effective_blocklist.tags);

    let search_params = SearchParams {
        categories: settings.categories.clone(),
        purity: settings.purity.clone(),
        sorting: settings.sorting,
        order: settings.order,
        top_range: settings.top_range,
        atleast: settings.atleast.clone(),
        resolutions: settings.resolutions.clone(),
        ratios: settings.ratios.clone(),
        page: args.page,
        seed: args.seed.clone(),
        query: effective_query,
        color: api_color,
        ai_art_filter: settings.ai_art_filter,
    };

    if !settings.quiet {
        println!(
            ">> {}",
            I18n::fmt(
                &tr.requesting_api,
                &[
                    ("sorting", search_params.sorting.as_str()),
                    ("purity", &search_params.purity),
                    ("categories", &search_params.categories),
                    ("atleast", &search_params.atleast),
                ]
            )
        );
    }

    let mut first_resp = match client.search(&search_params) {
        Ok(r) => r,
        Err(api_err) => {
            let msg = api_err.localized_message(tr);
            if args.apply && !args.dry_run && !args.json {
                let body = I18n::fmt(&tr.notify_error_body, &[("err", &msg)]);
                wallpaper::send_notification(
                    &tr.notify_error_title,
                    &body,
                    None,
                    settings.apply_opts.no_notify,
                );
            }
            return Err(msg);
        }
    };

    let filtered_first =
        blocklist::filter_blocked_wallpapers(&mut first_resp.data, &effective_blocklist.ids);
    if filtered_first > 0 && !settings.quiet {
        let c = filtered_first.to_string();
        println!(
            "[INFO] {}",
            I18n::fmt(&tr.blocklist_filtered, &[("count", &c)])
        );
    }

    if first_resp.data.is_empty() {
        if args.json {
            println!("[]");
        } else if !settings.quiet {
            println!("[WARN] {}", tr.no_results);
        }
        return Ok(());
    }

    if !theme_palette.is_empty() && search_params.sorting != Sorting::Random {
        theme::rank_by_theme_similarity(&mut first_resp.data, &theme_palette);
    }

    if args.json || args.dry_run {
        let items = collect_candidates_across_pages(
            &client,
            &search_params,
            first_resp,
            &effective_blocklist.ids,
            &theme_palette,
            settings.limit,
            false,
            &settings.output_dir,
            tr,
            settings.quiet,
        )?;
        if args.json {
            let out = serde_json::to_string_pretty(&items).map_err(|e| e.to_string())?;
            println!("{}", out);
        } else {
            for item in &items {
                let path = settings.output_dir.join(item.filename());
                let path_str = path.display().to_string();
                let url = item.web_url();
                println!(
                    "{}",
                    I18n::fmt(
                        &tr.dry_run_item,
                        &[
                            ("id", &item.id),
                            ("res", &item.resolution),
                            ("url", &url),
                            ("path", &path_str),
                        ]
                    )
                );
            }
        }
        return Ok(());
    }

    let to_download = collect_candidates_across_pages(
        &client,
        &search_params,
        first_resp,
        &effective_blocklist.ids,
        &theme_palette,
        settings.limit,
        true,
        &settings.output_dir,
        tr,
        settings.quiet,
    )?;

    let mut downloaded_files: Vec<PathBuf> = Vec::new();
    if !to_download.is_empty() {
        if !settings.quiet {
            for item in &to_download {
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
            }
        }

        let outcomes = download::download_wallpapers_parallel(
            client.agent(),
            &to_download,
            &settings.output_dir,
        );
        for (idx, outcome) in outcomes {
            let item = &to_download[idx];
            match outcome {
                Ok(path) => {
                    if !settings.quiet {
                        let p_str = path.display().to_string();
                        println!("[OK] {}", I18n::fmt(&tr.saved_to, &[("path", &p_str)]));
                    }
                    downloaded_files.push(path);
                }
                Err(err_str) => {
                    eprintln!(
                        "[ERR] {}",
                        I18n::fmt(&tr.download_failed, &[("id", &item.id), ("err", &err_str)])
                    );
                }
            }
        }
    }

    if downloaded_files.is_empty() {
        if !settings.quiet {
            println!("[INFO] {}", tr.all_exist_on_page);
        }
        if args.apply && search_params.sorting != Sorting::Random {
            if !settings.quiet {
                println!(">> {}", tr.fallback_random);
            }
            let mut rand_params = search_params;
            rand_params.sorting = Sorting::Random;
            rand_params.page = 1;
            rand_params.seed = None;

            let mut rand_resp = match client.search(&rand_params) {
                Ok(r) => r,
                Err(api_err) => {
                    let msg = api_err.localized_message(tr);
                    let body = I18n::fmt(&tr.notify_error_body, &[("err", &msg)]);
                    wallpaper::send_notification(
                        &tr.notify_error_title,
                        &body,
                        None,
                        settings.apply_opts.no_notify,
                    );
                    return Err(msg);
                }
            };
            blocklist::filter_blocked_wallpapers(&mut rand_resp.data, &effective_blocklist.ids);

            for item in rand_resp.data {
                let dest_path = settings.output_dir.join(item.filename());
                if dest_path.exists() {
                    continue;
                }
                if let Ok(path) =
                    download::download_wallpaper(client.agent(), &item, &settings.output_dir)
                {
                    wallpaper::apply_wallpaper(
                        &path,
                        &settings.apply_opts,
                        tr,
                        settings.quiet,
                        true,
                    );
                    return Ok(());
                }
            }
            if !settings.quiet {
                println!("[WARN] {}", tr.fallback_no_new);
            }
        }
    } else {
        let count_str = downloaded_files.len().to_string();
        if !settings.quiet {
            let dir_str = settings.output_dir.display().to_string();
            println!(
                "[OK] {}",
                I18n::fmt(
                    &tr.download_summary,
                    &[("count", &count_str), ("path", &dir_str)]
                )
            );
        }
        if args.apply {
            if let Some(first) = downloaded_files.first() {
                wallpaper::apply_wallpaper(first, &settings.apply_opts, tr, settings.quiet, true);
            }
        } else {
            let body = I18n::fmt(&tr.notify_done_body, &[("count", &count_str)]);
            wallpaper::send_notification(
                &tr.notify_done_title,
                &body,
                downloaded_files.first().map(|p| p.as_path()),
                settings.apply_opts.no_notify,
            );
        }
    }

    Ok(())
}

fn resolve_color_and_theme(
    args: &Args,
    settings: &ResolvedSettings,
    tr: &I18n,
) -> (Option<String>, Vec<theme::Rgb>) {
    let mut theme_palette = Vec::new();
    let api_color = if let Some(rgb) = settings.explicit_color {
        let mapped = theme::nearest_wallhaven_color(rgb);
        let input_hex = rgb.to_hex();
        if input_hex != mapped && !settings.quiet {
            println!(
                "[INFO] {}",
                I18n::fmt(
                    &tr.color_mapped,
                    &[("input", &input_hex), ("mapped", mapped)]
                )
            );
        }
        theme_palette.push(rgb);
        Some(mapped.to_string())
    } else if args.match_theme {
        if let Some(detected) = theme::detect_system_theme() {
            let mapped = theme::nearest_wallhaven_color(detected.primary);
            let hex = detected.primary.to_hex();
            if !settings.quiet {
                println!(
                    ">> {}",
                    I18n::fmt(
                        &tr.theme_detected,
                        &[
                            ("source", &detected.source),
                            ("hex", &hex),
                            ("mapped", mapped)
                        ]
                    )
                );
            }
            theme_palette = detected.palette;
            Some(mapped.to_string())
        } else {
            if !settings.quiet {
                eprintln!("[WARN] {}", tr.theme_not_detected);
            }
            None
        }
    } else {
        None
    };

    (api_color, theme_palette)
}

#[allow(clippy::too_many_arguments)]
fn collect_candidates_across_pages(
    client: &WallhavenClient,
    base_params: &SearchParams,
    first_resp: api::SearchResponse,
    blocked_ids: &HashSet<String>,
    theme_palette: &[theme::Rgb],
    limit: usize,
    skip_existing_on_disk: bool,
    out_dir: &std::path::Path,
    tr: &I18n,
    quiet: bool,
) -> Result<Vec<WallpaperInfo>, String> {
    let mut collected = Vec::new();
    let mut seen_ids = HashSet::new();
    let mut current_resp = first_resp;
    let mut params = base_params.clone();
    let mut pages_fetched = 1u32;

    loop {
        if let Some(ref seed) = current_resp.meta.seed
            && params.sorting == Sorting::Random
            && params.seed.is_none()
        {
            params.seed = Some(seed.clone());
        }

        for item in current_resp.data {
            if collected.len() >= limit {
                return Ok(collected);
            }
            if !seen_ids.insert(item.id.to_ascii_lowercase()) {
                continue;
            }
            if skip_existing_on_disk {
                let filename = item.filename();
                if out_dir.join(&filename).exists() {
                    if !quiet {
                        println!("{}", I18n::fmt(&tr.skip_existing, &[("name", &filename)]));
                    }
                    continue;
                }
            }
            collected.push(item);
        }

        if collected.len() >= limit || pages_fetched >= MAX_AUTO_PAGES {
            break;
        }
        let cur = current_resp.meta.current_page.max(params.page);
        let last = current_resp.meta.last_page;
        if last == 0 || cur >= last {
            break;
        }

        params.page = cur + 1;
        pages_fetched += 1;
        let Ok(mut next_resp) = client.search(&params) else {
            break;
        };
        blocklist::filter_blocked_wallpapers(&mut next_resp.data, blocked_ids);
        if !theme_palette.is_empty() && params.sorting != Sorting::Random {
            theme::rank_by_theme_similarity(&mut next_resp.data, theme_palette);
        }
        if next_resp.data.is_empty() {
            break;
        }
        current_resp = next_resp;
    }

    Ok(collected)
}

fn run_direct_id(
    raw_id: &str,
    args: &Args,
    settings: &ResolvedSettings,
    client: &WallhavenClient,
    tr: &I18n,
) -> Result<(), String> {
    let id = blocklist::normalize_wallpaper_id(raw_id)
        .ok_or_else(|| I18n::fmt(&tr.err_invalid_id, &[("id", raw_id)]))?;

    let item = client
        .get_wallpaper(&id)
        .map_err(|e| e.localized_message(tr))?;

    if args.json {
        let out = serde_json::to_string_pretty(&item).map_err(|e| e.to_string())?;
        println!("{}", out);
        return Ok(());
    }

    let dest_path = settings.output_dir.join(item.filename());
    if args.dry_run {
        let p_str = dest_path.display().to_string();
        let url = item.web_url();
        println!(
            "{}",
            I18n::fmt(
                &tr.dry_run_item,
                &[
                    ("id", &item.id),
                    ("res", &item.resolution),
                    ("url", &url),
                    ("path", &p_str),
                ]
            )
        );
        return Ok(());
    }

    fs::create_dir_all(&settings.output_dir).map_err(|e| e.to_string())?;
    let final_path = if dest_path.exists() {
        if !settings.quiet {
            let p_str = dest_path.display().to_string();
            println!(
                "[INFO] {}",
                I18n::fmt(&tr.already_exists, &[("path", &p_str)])
            );
        }
        dest_path
    } else {
        if !settings.quiet {
            println!(
                ">> {}",
                I18n::fmt(
                    &tr.downloading_original,
                    &[("id", &item.id), ("res", &item.resolution)]
                )
            );
        }
        let saved = download::download_wallpaper(client.agent(), &item, &settings.output_dir)
            .map_err(|e| e.to_string())?;
        if !settings.quiet {
            let p_str = saved.display().to_string();
            println!("[OK] {}", I18n::fmt(&tr.saved_to, &[("path", &p_str)]));
        }
        saved
    };

    if args.apply {
        wallpaper::apply_wallpaper(&final_path, &settings.apply_opts, tr, settings.quiet, true);
    }
    Ok(())
}

fn run_prev_rollback(settings: &ResolvedSettings, tr: &I18n) -> Result<(), String> {
    match config::pop_previous_wallpaper().map_err(|e| e.to_string())? {
        Some(prev_path) => {
            wallpaper::apply_wallpaper(&prev_path, &settings.apply_opts, tr, settings.quiet, false);
            Ok(())
        }
        None => {
            if !settings.quiet {
                println!("[WARN] {}", tr.prev_no_history);
            }
            Ok(())
        }
    }
}

fn run_local_random(
    settings: &ResolvedSettings,
    blocklist: &EffectiveBlocklist,
    tr: &I18n,
) -> Result<(), String> {
    let current = config::current_applied_wallpaper();
    match wallpaper::pick_random_local_wallpaper(
        &settings.output_dir,
        &blocklist.ids,
        current.as_deref(),
    )
    .map_err(|e| e.to_string())?
    {
        Some(picked) => {
            wallpaper::apply_wallpaper(&picked, &settings.apply_opts, tr, settings.quiet, true);
            Ok(())
        }
        None => {
            let dir_str = settings.output_dir.display().to_string();
            if !settings.quiet {
                println!(
                    "[WARN] {}",
                    I18n::fmt(&tr.local_no_wallpapers, &[("dir", &dir_str)])
                );
            }
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tui_launch_detection_respects_tty_and_cli_flags() {
        let bare = Args::try_parse_from(["wallhaven-dl"]).unwrap();
        assert!(should_launch_tui(&bare, true));
        assert!(!should_launch_tui(&bare, false));

        let preview = Args::try_parse_from(["wallhaven-dl", "-Tp"]).unwrap();
        assert!(should_launch_tui(&preview, true));
        assert!(!should_launch_tui(&preview, false));

        let headless_apply = Args::try_parse_from(["wallhaven-dl", "-TRa", "-n", "1"]).unwrap();
        assert!(!should_launch_tui(&headless_apply, true));

        let json_mode = Args::try_parse_from(["wallhaven-dl", "--json"]).unwrap();
        assert!(!should_launch_tui(&json_mode, true));
    }

    #[test]
    fn collect_candidates_across_pages_paginates_dedups_and_skips_existing() {
        use std::io::{self, Read, Write};
        use std::net::TcpListener;
        use std::process;
        use std::thread;
        use std::time::{Duration, Instant};

        let dir = std::env::temp_dir().join(format!("wallhaven-dl-page-test-{}", process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();

        // Create an existing wallpaper on disk that must be skipped.
        let existing_file = dir.join("wallhaven-exist1-1920x1080.jpg");
        fs::write(&existing_file, b"already-here").unwrap();

        let page2_body = r#"{
            "data": [
                {"id":"new1","resolution":"1920x1080","file_type":"image/jpeg","path":"https://ex/new1.jpg"},
                {"id":"new2","resolution":"1920x1080","file_type":"image/jpeg","path":"https://ex/new2.jpg"},
                {"id":"new3","resolution":"1920x1080","file_type":"image/jpeg","path":"https://ex/new3.jpg"}
            ],
            "meta": {"current_page": 2, "last_page": 2, "total": 6, "seed": "rnd1"}
        }"#.to_string();

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let base_url = format!("http://{}", listener.local_addr().unwrap());
        let handle = thread::spawn(move || {
            let timeout = Duration::from_secs(3);
            let accept_deadline = Instant::now() + timeout;
            let mut stream = loop {
                match listener.accept() {
                    Ok((s, _)) => break s,
                    Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                        if Instant::now() >= accept_deadline {
                            return String::new();
                        }
                        thread::sleep(Duration::from_millis(5));
                    }
                    Err(_) => return String::new(),
                }
            };
            let _ = stream.set_nonblocking(false);
            let _ = stream.set_read_timeout(Some(timeout));
            let _ = stream.set_write_timeout(Some(timeout));
            let mut data = Vec::new();
            let mut chunk = [0u8; 1024];
            let read_deadline = Instant::now() + timeout;
            while Instant::now() < read_deadline {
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
            let req = String::from_utf8_lossy(&data).into_owned();
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                page2_body.len(),
                page2_body
            );
            let _ = stream.write_all(resp.as_bytes());
            let _ = stream.flush();
            req
        });

        let client = WallhavenClient::with_base_url(None, base_url);
        let base_params = SearchParams {
            categories: "110".to_string(),
            purity: "100".to_string(),
            sorting: Sorting::Random,
            order: None,
            top_range: cli::TopRange::M1,
            atleast: "1920x1080".to_string(),
            resolutions: None,
            ratios: "16x9".to_string(),
            page: 1,
            seed: None,
            query: None,
            color: None,
            ai_art_filter: None,
        };

        let first_resp = api::SearchResponse {
            data: vec![
                WallpaperInfo {
                    id: "exist1".to_string(),
                    resolution: "1920x1080".to_string(),
                    file_type: "image/jpeg".to_string(),
                    path: "https://ex/exist1.jpg".to_string(),
                    ..Default::default()
                },
                WallpaperInfo {
                    id: "new1".to_string(),
                    resolution: "1920x1080".to_string(),
                    file_type: "image/jpeg".to_string(),
                    path: "https://ex/new1.jpg".to_string(),
                    ..Default::default()
                },
            ],
            meta: api::SearchMeta {
                current_page: 1,
                last_page: 2,
                total: 6,
                seed: Some("rnd1".to_string()),
            },
        };

        let blocked = HashSet::new();
        let tr = I18n::load(Some("en"));
        let collected = collect_candidates_across_pages(
            &client,
            &base_params,
            first_resp,
            &blocked,
            &[],
            3,
            true,
            &dir,
            &tr,
            true,
        )
        .unwrap();

        let page2_req = handle.join().unwrap();
        let req_line = page2_req.lines().next().unwrap_or("");
        assert!(req_line.contains("page=2"));
        assert!(req_line.contains("seed=rnd1"));

        let ids: Vec<&str> = collected.iter().map(|w| w.id.as_str()).collect();
        assert_eq!(ids, vec!["new1", "new2", "new3"]);

        let _ = fs::remove_dir_all(&dir);
    }
}
