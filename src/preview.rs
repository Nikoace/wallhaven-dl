use crate::api::{SearchParams, SearchResponse, WallhavenClient, WallpaperInfo};
use crate::blocklist::{self, EffectiveBlocklist};
use crate::cli::{ApplyOptions, Sorting};
use crate::config;
use crate::download;
use crate::i18n::I18n;
use crate::theme::{self, Rgb};
use crate::wallpaper;
use std::env;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::Command;

#[derive(Debug, PartialEq, Eq)]
pub struct Selection {
    pub indices: Vec<usize>,
    pub apply_idx: Option<usize>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum SelectionParse {
    Quit,
    NextPage,
    PrevPage,
    RefreshRandom,
    Block(Vec<usize>),
    Valid(Selection),
    Invalid,
}

/// Parse interactive user selection tokens.
/// Supports space/comma separated numbers (`1 3`, `1,3`), ranges (`1-3`),
/// apply prefix (`a1` / `A1`), block prefix (`b1`, `b1-3`), `all`,
/// pagination (`n` / `p` / `r`), and `q` / empty input to quit.
pub fn parse_selection(raw: &str, max_count: usize) -> SelectionParse {
    let input = raw.trim();
    if input.is_empty() || input.eq_ignore_ascii_case("q") {
        return SelectionParse::Quit;
    }
    if input.eq_ignore_ascii_case("n") {
        return SelectionParse::NextPage;
    }
    if input.eq_ignore_ascii_case("p") {
        return SelectionParse::PrevPage;
    }
    if input.eq_ignore_ascii_case("r") {
        return SelectionParse::RefreshRandom;
    }

    if max_count == 0 {
        return SelectionParse::Invalid;
    }

    if input.eq_ignore_ascii_case("all") {
        return SelectionParse::Valid(Selection {
            indices: (0..max_count).collect(),
            apply_idx: None,
        });
    }

    let tokens: Vec<&str> = input
        .split(|c: char| c.is_whitespace() || c == ',')
        .filter(|t| !t.is_empty())
        .collect();

    if tokens.is_empty() {
        return SelectionParse::Invalid;
    }

    // Check if this is a block command (all tokens start with `b`/`B`).
    if tokens
        .iter()
        .all(|t| t.starts_with('b') || t.starts_with('B'))
    {
        let mut block_indices = Vec::new();
        for tok in tokens {
            let rest = &tok[1..];
            if !parse_number_or_range(rest, max_count, &mut block_indices) {
                return SelectionParse::Invalid;
            }
        }
        return if block_indices.is_empty() {
            SelectionParse::Invalid
        } else {
            SelectionParse::Block(block_indices)
        };
    }

    let mut indices = Vec::new();
    let mut apply_idx = None;

    for token in tokens {
        if let Some(num_str) = token.strip_prefix('a').or_else(|| token.strip_prefix('A')) {
            let Ok(n) = num_str.parse::<usize>() else {
                return SelectionParse::Invalid;
            };
            if !(1..=max_count).contains(&n) {
                return SelectionParse::Invalid;
            }
            if !indices.contains(&(n - 1)) {
                indices.push(n - 1);
            }
            apply_idx = Some(n - 1);
        } else if !parse_number_or_range(token, max_count, &mut indices) {
            return SelectionParse::Invalid;
        }
    }

    if indices.is_empty() {
        SelectionParse::Invalid
    } else {
        SelectionParse::Valid(Selection { indices, apply_idx })
    }
}

fn parse_number_or_range(token: &str, max_count: usize, out: &mut Vec<usize>) -> bool {
    if let Some((start_s, end_s)) = token.split_once('-') {
        let (Ok(start), Ok(end)) = (start_s.parse::<usize>(), end_s.parse::<usize>()) else {
            return false;
        };
        if start == 0 || end == 0 || start > end || end > max_count {
            return false;
        }
        for n in start..=end {
            if !out.contains(&(n - 1)) {
                out.push(n - 1);
            }
        }
        true
    } else {
        let Ok(n) = token.parse::<usize>() else {
            return false;
        };
        if !(1..=max_count).contains(&n) {
            return false;
        }
        if !out.contains(&(n - 1)) {
            out.push(n - 1);
        }
        true
    }
}

enum IcatRunner {
    Kitten(PathBuf),
    KittySubcommand(PathBuf),
}

impl IcatRunner {
    fn detect() -> Option<Self> {
        if let Some(bin) = wallpaper::find_in_path("kitten") {
            return Some(Self::Kitten(bin));
        }
        if let Some(bin) = wallpaper::find_in_path("kitty") {
            return Some(Self::KittySubcommand(bin));
        }
        None
    }

    fn show(&self, thumb_path: &Path) {
        match self {
            Self::Kitten(bin) => {
                let _ = Command::new(bin)
                    .args(["icat", "--align", "left"])
                    .arg(thumb_path)
                    .status();
            }
            Self::KittySubcommand(bin) => {
                let _ = Command::new(bin)
                    .args(["+kitten", "icat", "--align", "left"])
                    .arg(thumb_path)
                    .status();
            }
        }
    }
}

fn is_kitty_terminal() -> bool {
    env::var("KITTY_WINDOW_ID")
        .map(|v| !v.is_empty())
        .unwrap_or(false)
        || env::var("TERM")
            .map(|t| t.to_lowercase().contains("kitty"))
            .unwrap_or(false)
}

fn format_osc8_link(url: &str, label: &str) -> String {
    format!("\x1b]8;;{}\x1b\\{}\x1b]8;;\x1b\\", url, label)
}

pub struct PreviewContext<'a> {
    pub client: &'a WallhavenClient,
    pub params: SearchParams,
    pub initial_response: SearchResponse,
    pub blocklist: &'a mut EffectiveBlocklist,
    pub theme_palette: &'a [Rgb],
    pub limit: usize,
    pub out_dir: &'a Path,
    pub apply_flag: bool,
    pub apply_opts: &'a ApplyOptions,
    pub tr: &'a I18n,
}

pub fn run_preview_session(ctx: PreviewContext<'_>) -> Result<(), String> {
    let kitty_term = is_kitty_terminal();
    let icat = if kitty_term {
        let runner = IcatRunner::detect();
        if runner.is_none() {
            eprintln!("[WARN] {}", ctx.tr.warn_kitten_missing);
        }
        runner
    } else {
        eprintln!("[WARN] {}", ctx.tr.preview_not_kitty);
        None
    };

    let cache_dir = if icat.is_some() {
        Some(config::preview_cache_dir().map_err(|e| e.to_string())?)
    } else {
        None
    };

    let mut params = ctx.params;
    let mut resp = ctx.initial_response;
    let sep = "-".repeat(64);

    loop {
        if let Some(ref seed) = resp.meta.seed
            && params.sorting == Sorting::Random
            && params.seed.is_none()
        {
            params.seed = Some(seed.clone());
        }

        let preview_count = ctx.limit.min(resp.data.len());
        let items = &resp.data[..preview_count];

        let count_str = preview_count.to_string();
        let cur_page = if resp.meta.current_page > 0 {
            resp.meta.current_page
        } else {
            params.page
        };
        let last_page = resp.meta.last_page.max(cur_page);
        let cur_str = cur_page.to_string();
        let last_str = last_page.to_string();
        let total_str = resp.meta.total.to_string();

        println!(
            "\n>> {} ({})\n",
            I18n::fmt(&ctx.tr.loading_previews, &[("count", &count_str)]),
            I18n::fmt(
                &ctx.tr.preview_page_info,
                &[
                    ("page", &cur_str),
                    ("last", &last_str),
                    ("total", &total_str)
                ]
            )
        );

        if let Some(ref dir) = cache_dir {
            download::prefetch_thumbnails(ctx.client.agent(), items, dir);
        }

        for (idx, item) in items.iter().enumerate() {
            let size_mb = format!("{:.2}", item.file_size as f64 / (1024.0 * 1024.0));
            let idx_str = (idx + 1).to_string();
            let fav_str = item.favorites.to_string();
            let id_display = if kitty_term {
                format_osc8_link(&item.web_url(), &item.id)
            } else {
                item.id.clone()
            };
            let saved_tag = if ctx.out_dir.join(item.filename()).exists() {
                ctx.tr.preview_saved_tag.as_str()
            } else {
                ""
            };

            println!("{}", sep);
            println!(
                "{}{}",
                I18n::fmt(
                    &ctx.tr.preview_item_header,
                    &[
                        ("idx", &idx_str),
                        ("id", &id_display),
                        ("res", &item.resolution),
                        ("fav", &fav_str),
                        ("size", &size_mb),
                    ]
                ),
                saved_tag
            );

            if let (Some(runner), Some(dir)) = (&icat, &cache_dir) {
                let thumb_path = download::thumb_cache_path(dir, item);
                if thumb_path.exists() {
                    runner.show(&thumb_path);
                }
            }
        }
        println!("{}", sep);

        enum PromptAction {
            Quit,
            ReplaceResp(SearchResponse),
            Select(Selection),
        }

        let action = loop {
            print!("\n>> {}", ctx.tr.preview_prompt);
            io::stdout().flush().map_err(|e| e.to_string())?;

            let mut input = String::new();
            let bytes = io::stdin()
                .read_line(&mut input)
                .map_err(|e| e.to_string())?;
            if bytes == 0 {
                println!("{}", ctx.tr.cancelled);
                break PromptAction::Quit;
            }

            match parse_selection(&input, items.len()) {
                SelectionParse::Quit => {
                    println!("{}", ctx.tr.cancelled);
                    break PromptAction::Quit;
                }
                SelectionParse::NextPage => {
                    if cur_page >= last_page {
                        eprintln!("[INFO] {}", ctx.tr.preview_last_page);
                        continue;
                    }
                    params.page = cur_page + 1;
                    match fetch_preview_page(ctx.client, &params, ctx.blocklist, ctx.theme_palette)
                    {
                        Ok(next_resp) if !next_resp.data.is_empty() => {
                            break PromptAction::ReplaceResp(next_resp);
                        }
                        Ok(_) => {
                            eprintln!("[WARN] {}", ctx.tr.no_results);
                        }
                        Err(e) => {
                            eprintln!("[ERR] {}", e.localized_message(ctx.tr));
                        }
                    }
                }
                SelectionParse::PrevPage => {
                    if cur_page <= 1 {
                        eprintln!("[INFO] {}", ctx.tr.preview_first_page);
                        continue;
                    }
                    params.page = cur_page - 1;
                    match fetch_preview_page(ctx.client, &params, ctx.blocklist, ctx.theme_palette)
                    {
                        Ok(prev_resp) if !prev_resp.data.is_empty() => {
                            break PromptAction::ReplaceResp(prev_resp);
                        }
                        Ok(_) => {
                            eprintln!("[WARN] {}", ctx.tr.no_results);
                        }
                        Err(e) => {
                            eprintln!("[ERR] {}", e.localized_message(ctx.tr));
                        }
                    }
                }
                SelectionParse::RefreshRandom => {
                    params.sorting = Sorting::Random;
                    params.page = 1;
                    params.seed = None;
                    match fetch_preview_page(ctx.client, &params, ctx.blocklist, ctx.theme_palette)
                    {
                        Ok(rand_resp) if !rand_resp.data.is_empty() => {
                            break PromptAction::ReplaceResp(rand_resp);
                        }
                        Ok(_) => {
                            eprintln!("[WARN] {}", ctx.tr.no_results);
                        }
                        Err(e) => {
                            eprintln!("[ERR] {}", e.localized_message(ctx.tr));
                        }
                    }
                }
                SelectionParse::Block(block_indices) => {
                    let ids_to_block: Vec<String> =
                        block_indices.iter().map(|&i| items[i].id.clone()).collect();
                    match blocklist::add_blocked_ids(&config::blocklist_file(), &ids_to_block) {
                        Ok(added) => {
                            for id in &added {
                                ctx.blocklist.ids.insert(id.clone());
                            }
                            let joined = ids_to_block.join(", ");
                            println!(
                                "[OK] {}",
                                I18n::fmt(&ctx.tr.block_ids_added, &[("items", &joined)])
                            );
                        }
                        Err(e) => eprintln!("[ERR] {}", e),
                    }
                }
                SelectionParse::Valid(sel) => break PromptAction::Select(sel),
                SelectionParse::Invalid => {
                    eprintln!("[WARN] {}", ctx.tr.preview_invalid_input);
                }
            }
        };

        match action {
            PromptAction::Quit => return Ok(()),
            PromptAction::ReplaceResp(new_resp) => {
                resp = new_resp;
            }
            PromptAction::Select(selection) => {
                download_and_apply_selection(
                    ctx.client.agent(),
                    &resp.data[..preview_count],
                    &selection,
                    ctx.out_dir,
                    ctx.apply_flag,
                    ctx.apply_opts,
                    ctx.tr,
                );
                return Ok(());
            }
        }
    }
}

fn fetch_preview_page(
    client: &WallhavenClient,
    params: &SearchParams,
    blocklist: &EffectiveBlocklist,
    theme_palette: &[Rgb],
) -> Result<SearchResponse, crate::api::ApiError> {
    let mut resp = client.search(params)?;
    blocklist::filter_blocked_wallpapers(&mut resp.data, &blocklist.ids);
    if !theme_palette.is_empty() && params.sorting != Sorting::Random {
        theme::rank_by_theme_similarity(&mut resp.data, theme_palette);
    }
    Ok(resp)
}

fn download_and_apply_selection(
    agent: &ureq::Agent,
    items: &[WallpaperInfo],
    selection: &Selection,
    out_dir: &Path,
    apply_flag: bool,
    apply_opts: &ApplyOptions,
    tr: &I18n,
) {
    let mut available_paths: Vec<(usize, PathBuf)> = Vec::new();
    let mut to_download: Vec<(usize, WallpaperInfo)> = Vec::new();

    for &i in &selection.indices {
        let item = &items[i];
        let dest_path = out_dir.join(item.filename());
        if dest_path.exists() {
            let p_str = dest_path.display().to_string();
            println!(
                "[INFO] {}",
                I18n::fmt(&tr.already_exists, &[("path", &p_str)])
            );
            available_paths.push((i, dest_path));
        } else {
            println!(
                ">> {}",
                I18n::fmt(
                    &tr.downloading_original,
                    &[("id", &item.id), ("res", &item.resolution)]
                )
            );
            to_download.push((i, item.clone()));
        }
    }

    if !to_download.is_empty() {
        let dl_items: Vec<WallpaperInfo> = to_download.iter().map(|(_, w)| w.clone()).collect();
        let results = download::download_wallpapers_parallel(agent, &dl_items, out_dir);
        for (pos, outcome) in results {
            let (orig_idx, ref item) = to_download[pos];
            match outcome {
                Ok(p) => {
                    let p_str = p.display().to_string();
                    println!("[OK] {}", I18n::fmt(&tr.saved_to, &[("path", &p_str)]));
                    available_paths.push((orig_idx, p));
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

    // Apply exactly ONE successfully downloaded/existing wallpaper.
    let apply_target = if let Some(target_idx) = selection.apply_idx {
        available_paths
            .iter()
            .find(|(idx, _)| *idx == target_idx)
            .map(|(_, p)| p.clone())
    } else if apply_flag {
        available_paths.last().map(|(_, p)| p.clone())
    } else {
        None
    };

    if let Some(p) = apply_target {
        wallpaper::apply_wallpaper(&p, apply_opts, tr, false, true);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_selection_handles_lists_commas_ranges_apply_block_and_nav() {
        assert_eq!(parse_selection("", 5), SelectionParse::Quit);
        assert_eq!(parse_selection("q", 5), SelectionParse::Quit);
        assert_eq!(parse_selection("n", 5), SelectionParse::NextPage);
        assert_eq!(parse_selection("p", 5), SelectionParse::PrevPage);
        assert_eq!(parse_selection("r", 5), SelectionParse::RefreshRandom);
        assert_eq!(
            parse_selection("b2 b4-5", 5),
            SelectionParse::Block(vec![1, 3, 4])
        );
        assert_eq!(
            parse_selection("all", 3),
            SelectionParse::Valid(Selection {
                indices: vec![0, 1, 2],
                apply_idx: None,
            })
        );
        assert_eq!(
            parse_selection("1,3 5", 5),
            SelectionParse::Valid(Selection {
                indices: vec![0, 2, 4],
                apply_idx: None,
            })
        );
        assert_eq!(
            parse_selection("1-3 a2", 5),
            SelectionParse::Valid(Selection {
                indices: vec![0, 1, 2],
                apply_idx: Some(1),
            })
        );
    }

    #[test]
    fn parse_selection_rejects_out_of_range_and_garbage() {
        assert_eq!(parse_selection("0", 5), SelectionParse::Invalid);
        assert_eq!(parse_selection("6", 5), SelectionParse::Invalid);
        assert_eq!(parse_selection("abc", 5), SelectionParse::Invalid);
        assert_eq!(parse_selection("3-1", 5), SelectionParse::Invalid);
        assert_eq!(parse_selection("a9", 5), SelectionParse::Invalid);
        assert_eq!(parse_selection("b0", 5), SelectionParse::Invalid);
    }
}
