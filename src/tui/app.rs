use crate::api::{SearchParams, WallpaperInfo};
use crate::blocklist::{self, EffectiveBlocklist};
use crate::cli::{ApplyOptions, Order, ResolvedSettings, Sorting, TopRange, WallpaperBackend};
use crate::config::{self, AppConfig};
use crate::download;
use crate::i18n::I18n;
use crate::theme::{self, Rgb};
use crate::tui::onboarding::{self, OnboardingState};
use crate::tui::worker::{WorkerCommand, WorkerEvent, WorkerHandle};
use crate::wallpaper;
use ratatui_image::picker::{Picker, ProtocolType};
use ratatui_image::protocol::StatefulProtocol;
use std::collections::{HashMap, HashSet, VecDeque};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant, SystemTime};

const GRID_COLS_WIDE: usize = 3;
const GRID_COLS_COMPACT: usize = 2;
const GRID_ROWS: usize = 2;
const MAX_IMAGE_CACHE: usize = 48;
const AUTO_HD_DEBOUNCE: Duration = Duration::from_millis(180);

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TabKind {
    AllPreferred,
    Top,
    Hot,
    Local,
    CustomSearch(String),
    Tag(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ViewMode {
    Split,
    Grid,
    Fullscreen,
}

pub enum AppMode {
    Onboarding(Box<OnboardingState>),
    Browse,
    SearchInput(String),
    ConfirmDelete(PathBuf),
    Help,
}

#[derive(Debug, Clone)]
pub struct LocalItem {
    pub path: PathBuf,
    pub name: String,
    pub size_bytes: u64,
}

pub struct TuiApp {
    pub mode: AppMode,
    pub view_mode: ViewMode,
    pub protocol_type: ProtocolType,
    pub picker: Picker,
    pub app_cfg: AppConfig,
    pub blocklist: EffectiveBlocklist,
    pub tabs: Vec<TabKind>,
    pub active_tab: usize,
    // Remote browse state
    pub items: Vec<WallpaperInfo>,
    pub selected: usize,
    pub loading_search: bool,
    pub current_req_id: u64,
    pub page: u32,
    pub last_page: u32,
    pub total: u32,
    pub seed: Option<String>,
    // Local browse state
    pub local_items: Vec<LocalItem>,
    pub local_selected: usize,
    // Active search filters
    pub sorting: Sorting,
    pub order: Option<Order>,
    pub top_range: TopRange,
    pub categories: String,
    pub purity: String,
    pub atleast: String,
    pub resolutions: Option<String>,
    pub ratios: String,
    pub ai_art_filter: Option<bool>,
    pub match_theme: bool,
    pub explicit_color: Option<Rgb>,
    pub api_color: Option<String>,
    pub theme_palette: Vec<Rgb>,
    pub theme_hex_badge: Option<String>,
    pub has_api_key: bool,
    // Output & apply config
    pub out_dir: PathBuf,
    pub cache_dir: PathBuf,
    pub apply_opts: ApplyOptions,
    // Image protocol cache (bounded FIFO/LRU preserving currently visible keys)
    pub image_states: HashMap<String, StatefulProtocol>,
    pub image_order: VecDeque<String>,
    pub image_pending: HashSet<String>,
    pub image_failed: HashSet<String>,
    pub hd_loaded: HashSet<String>,
    pub hd_pending: HashSet<String>,
    pub last_selection_change: Instant,
    // Status & lifecycle
    pub status_message: String,
    pub should_quit: bool,
    pub worker: WorkerHandle,
    pub grid_cols: usize,
}

/// Build a Wallhaven OR query string from positive preference tags.
pub fn build_or_query(tags: &[String]) -> Option<String> {
    let parts: Vec<String> = tags
        .iter()
        .map(|t| t.trim())
        .filter(|t| !t.is_empty())
        .map(|t| {
            if t.contains(char::is_whitespace) {
                format!("\"{}\"", t)
            } else {
                t.to_string()
            }
        })
        .collect();
    if parts.is_empty() {
        None
    } else {
        Some(parts.join(" OR "))
    }
}

pub fn build_tabs(
    positive_tags: &[String],
    custom_search: Option<String>,
) -> (Vec<TabKind>, usize) {
    let mut tabs = Vec::new();
    if !positive_tags.is_empty() {
        tabs.push(TabKind::AllPreferred);
    }
    tabs.push(TabKind::Top);
    tabs.push(TabKind::Hot);
    tabs.push(TabKind::Local);

    let mut default_active = 0usize;
    if let Some(q) = custom_search.filter(|s| !s.trim().is_empty()) {
        tabs.push(TabKind::CustomSearch(q));
        default_active = tabs.len() - 1;
    }
    for tag in positive_tags {
        tabs.push(TabKind::Tag(tag.clone()));
    }
    (tabs, default_active)
}

pub fn scan_local_wallpapers(out_dir: &Path, blocked_ids: &HashSet<String>) -> Vec<LocalItem> {
    let Ok(entries) = fs::read_dir(out_dir) else {
        return Vec::new();
    };
    let mut found: Vec<(SystemTime, LocalItem)> = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let Some(ext) = path.extension().and_then(|e| e.to_str()) else {
            continue;
        };
        if !matches!(
            ext.to_ascii_lowercase().as_str(),
            "jpg" | "jpeg" | "png" | "webp"
        ) {
            continue;
        }
        if let Some(id) = blocklist::extract_id_from_local_path(&path)
            && blocked_ids.contains(&id)
        {
            continue;
        }
        let meta = fs::metadata(&path).ok();
        let mtime = meta
            .as_ref()
            .and_then(|m| m.modified().ok())
            .unwrap_or(SystemTime::UNIX_EPOCH);
        let size_bytes = meta.map(|m| m.len()).unwrap_or(0);
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        found.push((
            mtime,
            LocalItem {
                path,
                name,
                size_bytes,
            },
        ));
    }
    found.sort_by_key(|b| std::cmp::Reverse(b.0));
    found.into_iter().map(|(_, item)| item).collect()
}

pub struct TuiInit {
    pub picker: Picker,
    pub app_cfg: AppConfig,
    pub settings: ResolvedSettings,
    pub blocklist: EffectiveBlocklist,
    pub initial_query: Option<String>,
    pub initial_page: u32,
    pub initial_seed: Option<String>,
    pub match_theme: bool,
    pub api_key: Option<String>,
    pub lang: Option<String>,
    pub open_onboarding: bool,
}

impl TuiApp {
    pub fn new(init: TuiInit, tr: &I18n) -> Self {
        let protocol_type = init.picker.protocol_type();
        let cache_dir = config::preview_cache_dir().unwrap_or_else(|_| config::cache_dir());
        let has_api_key = init.api_key.is_some();
        let worker = crate::tui::worker::spawn_worker(init.api_key, init.lang);

        let (tabs, active_tab) = build_tabs(&init.app_cfg.positive_tags, init.initial_query);

        let mode = if init.open_onboarding {
            AppMode::Onboarding(Box::new(OnboardingState::from_existing(
                &init.app_cfg,
                &init.blocklist.tags,
                has_api_key,
            )))
        } else {
            AppMode::Browse
        };

        let warn_nsfw_no_key = init.settings.warn_nsfw_no_key;

        let mut app = Self {
            mode,
            view_mode: ViewMode::Split,
            protocol_type,
            picker: init.picker,
            app_cfg: init.app_cfg,
            blocklist: init.blocklist,
            tabs,
            active_tab,
            items: Vec::new(),
            selected: 0,
            loading_search: false,
            current_req_id: 0,
            page: init.initial_page,
            last_page: 1,
            total: 0,
            seed: init.initial_seed,
            local_items: Vec::new(),
            local_selected: 0,
            sorting: init.settings.sorting,
            order: init.settings.order,
            top_range: init.settings.top_range,
            categories: init.settings.categories,
            purity: init.settings.purity,
            atleast: init.settings.atleast,
            resolutions: init.settings.resolutions,
            ratios: init.settings.ratios,
            ai_art_filter: init.settings.ai_art_filter,
            match_theme: init.match_theme,
            explicit_color: init.settings.explicit_color,
            api_color: None,
            theme_palette: Vec::new(),
            theme_hex_badge: None,
            has_api_key,
            out_dir: init.settings.output_dir,
            cache_dir,
            apply_opts: init.settings.apply_opts,
            image_states: HashMap::new(),
            image_order: VecDeque::new(),
            image_pending: HashSet::new(),
            image_failed: HashSet::new(),
            hd_loaded: HashSet::new(),
            hd_pending: HashSet::new(),
            last_selection_change: Instant::now(),
            status_message: String::new(),
            should_quit: false,
            worker,
            grid_cols: GRID_COLS_WIDE,
        };

        app.recompute_theme_color(tr);
        app.refresh_local_list();

        if matches!(app.mode, AppMode::Browse) {
            app.sync_sorting_for_active_tab();
            app.trigger_search(tr);
            if warn_nsfw_no_key {
                app.status_message = tr.tui_nsfw_needs_key.clone();
            }
        }

        app
    }

    pub fn is_hd_graphics(&self) -> bool {
        self.protocol_type != ProtocolType::Halfblocks
    }

    pub fn protocol_badge(&self) -> &'static str {
        match self.protocol_type {
            ProtocolType::Kitty => "KITTY",
            ProtocolType::Sixel => "SIXEL",
            ProtocolType::Iterm2 => "ITERM2",
            ProtocolType::Halfblocks => "HALFBLOCKS",
        }
    }

    pub fn is_local_tab(&self) -> bool {
        matches!(self.tabs.get(self.active_tab), Some(TabKind::Local))
    }

    pub fn update_grid_columns(&mut self, term_width: u16) {
        self.grid_cols = if term_width >= 120 {
            GRID_COLS_WIDE
        } else {
            GRID_COLS_COMPACT
        };
    }

    pub fn grid_page_size(&self) -> usize {
        self.grid_cols * GRID_ROWS
    }

    fn sync_sorting_for_active_tab(&mut self) {
        match self.tabs.get(self.active_tab) {
            Some(TabKind::Top) => self.sorting = Sorting::Toplist,
            Some(TabKind::Hot) => self.sorting = Sorting::Hot,
            _ => {}
        }
    }

    pub fn recompute_theme_color(&mut self, tr: &I18n) {
        self.theme_palette.clear();
        self.api_color = None;
        self.theme_hex_badge = None;

        if let Some(rgb) = self.explicit_color {
            let mapped = theme::nearest_wallhaven_color(rgb);
            self.api_color = Some(mapped.to_string());
            self.theme_palette.push(rgb);
            self.theme_hex_badge = Some(rgb.to_hex());
        } else if self.match_theme {
            if let Some(detected) = theme::detect_system_theme() {
                let mapped = theme::nearest_wallhaven_color(detected.primary);
                self.api_color = Some(mapped.to_string());
                self.theme_hex_badge = Some(detected.primary.to_hex());
                self.theme_palette = detected.palette;
            } else {
                self.match_theme = false;
                self.status_message = tr.theme_not_detected.clone();
            }
        }
    }

    pub fn rebuild_tabs(&mut self, keep_search: Option<String>) {
        let (tabs, default_active) = build_tabs(&self.app_cfg.positive_tags, keep_search);
        self.tabs = tabs;
        self.active_tab = default_active.min(self.tabs.len().saturating_sub(1));
    }

    pub fn refresh_local_list(&mut self) {
        self.local_items = scan_local_wallpapers(&self.out_dir, &self.blocklist.ids);
        if self.local_selected >= self.local_items.len() {
            self.local_selected = self.local_items.len().saturating_sub(1);
        }
    }

    fn active_query(&self) -> Option<String> {
        let base = match self.tabs.get(self.active_tab) {
            Some(TabKind::AllPreferred) => build_or_query(&self.app_cfg.positive_tags),
            Some(TabKind::Top | TabKind::Hot) => None,
            Some(TabKind::Tag(tag)) => build_or_query(std::slice::from_ref(tag)),
            Some(TabKind::CustomSearch(q)) => Some(q.clone()),
            Some(TabKind::Local) | None => None,
        };
        blocklist::apply_tag_exclusions(base.as_deref(), &self.blocklist.tags)
    }

    pub fn trigger_search(&mut self, tr: &I18n) {
        if self.is_local_tab() {
            self.refresh_local_list();
            self.request_visible_images();
            return;
        }
        self.current_req_id = self.current_req_id.wrapping_add(1);
        self.loading_search = true;
        self.status_message = tr.tui_loading.clone();

        let params = SearchParams {
            categories: self.categories.clone(),
            purity: self.purity.clone(),
            sorting: self.sorting,
            order: self.order,
            top_range: self.top_range,
            atleast: self.atleast.clone(),
            resolutions: self.resolutions.clone(),
            ratios: self.ratios.clone(),
            page: self.page,
            seed: self.seed.clone(),
            query: self.active_query(),
            color: self.api_color.clone(),
            ai_art_filter: self.ai_art_filter,
        };

        let _ = self.worker.tx.send(WorkerCommand::Search {
            req_id: self.current_req_id,
            params,
            blocked_ids: self.blocklist.ids.clone(),
            theme_palette: self.theme_palette.clone(),
        });
    }

    fn visible_image_keys(&self) -> HashSet<String> {
        let mut keys = HashSet::new();
        if self.is_local_tab() {
            for idx in self.visible_indices(self.local_selected, self.local_items.len()) {
                if let Some(item) = self.local_items.get(idx) {
                    keys.insert(format!("local:{}", item.path.display()));
                }
            }
        } else {
            for idx in self.visible_indices(self.selected, self.items.len()) {
                if let Some(item) = self.items.get(idx) {
                    keys.insert(format!("remote:{}", item.id));
                }
            }
        }
        keys
    }

    pub fn request_visible_images(&mut self) {
        if self.is_local_tab() {
            let indices = self.visible_indices(self.local_selected, self.local_items.len());
            for idx in indices {
                if let Some(item) = self.local_items.get(idx) {
                    let key = format!("local:{}", item.path.display());
                    if !self.image_states.contains_key(&key)
                        && !self.image_pending.contains(&key)
                        && !self.image_failed.contains(&key)
                    {
                        self.image_pending.insert(key.clone());
                        let _ = self.worker.tx.send(WorkerCommand::LoadLocalImage {
                            key,
                            path: item.path.clone(),
                        });
                    }
                }
            }
            return;
        }

        let indices = self.visible_indices(self.selected, self.items.len());
        for idx in indices {
            if let Some(item) = self.items.get(idx) {
                let key = format!("remote:{}", item.id);
                if !self.image_states.contains_key(&key)
                    && !self.image_pending.contains(&key)
                    && !self.image_failed.contains(&key)
                {
                    // If already saved locally, decode the crisp HD local file directly.
                    let local_file = self.out_dir.join(item.filename());
                    if local_file.exists() {
                        self.image_pending.insert(key.clone());
                        let _ = self.worker.tx.send(WorkerCommand::LoadLocalImage {
                            key,
                            path: local_file,
                        });
                    } else if let Some(url) = item.thumb_url() {
                        let cache_path = download::thumb_cache_path(&self.cache_dir, item);
                        self.image_pending.insert(key.clone());
                        let _ = self.worker.tx.send(WorkerCommand::LoadThumb {
                            key,
                            url: url.to_string(),
                            cache_path,
                            is_hd: false,
                        });
                    }
                }
            }
        }
    }

    fn hd_cache_path(&self, item: &WallpaperInfo) -> PathBuf {
        self.cache_dir.join(format!(
            "hd-{}.{}",
            download::safe_component(&item.id),
            item.ext()
        ))
    }

    pub fn tick(&mut self, tr: &I18n) {
        if !matches!(self.mode, AppMode::Browse)
            || self.is_local_tab()
            || !self.is_hd_graphics()
            || !matches!(self.view_mode, ViewMode::Split | ViewMode::Fullscreen)
        {
            return;
        }
        if self.last_selection_change.elapsed() < AUTO_HD_DEBOUNCE {
            return;
        }
        let Some(item) = self.items.get(self.selected) else {
            return;
        };
        let key = format!("remote:{}", item.id);
        if self.hd_loaded.contains(&key)
            || self.hd_pending.contains(&key)
            || self.out_dir.join(item.filename()).exists()
        {
            return;
        }
        self.request_hd_preview_inner(false, tr);
    }

    pub fn request_hd_preview(&mut self, tr: &I18n) {
        self.request_hd_preview_inner(true, tr);
    }

    fn request_hd_preview_inner(&mut self, announce: bool, tr: &I18n) {
        if self.is_local_tab() {
            return;
        }
        let Some(item) = self.items.get(self.selected) else {
            return;
        };
        let key = format!("remote:{}", item.id);
        let local_file = self.out_dir.join(item.filename());
        if local_file.exists() {
            let _ = self.worker.tx.send(WorkerCommand::LoadLocalImage {
                key: key.clone(),
                path: local_file,
            });
            self.hd_loaded.insert(key);
            if announce {
                self.status_message = I18n::fmt(&tr.tui_hd_loaded, &[("id", &item.id)]);
            }
            return;
        }
        let hd_cache_path = self.hd_cache_path(item);
        self.hd_pending.insert(key.clone());
        if announce {
            self.status_message = I18n::fmt(&tr.tui_loading_hd, &[("id", &item.id)]);
        }
        let _ = self.worker.tx.send(WorkerCommand::LoadThumb {
            key,
            url: item.path.clone(),
            cache_path: hd_cache_path,
            is_hd: true,
        });
    }

    fn visible_indices(&self, selected: usize, len: usize) -> Vec<usize> {
        if len == 0 {
            return Vec::new();
        }
        match self.view_mode {
            ViewMode::Split | ViewMode::Fullscreen => {
                let mut out = vec![selected];
                if selected + 1 < len {
                    out.push(selected + 1);
                }
                if selected > 0 {
                    out.push(selected - 1);
                }
                out
            }
            ViewMode::Grid => {
                let per_page = self.grid_page_size().max(1);
                let start = (selected / per_page) * per_page;
                let end = (start + per_page).min(len);
                (start..end).collect()
            }
        }
    }

    fn insert_image_cached(&mut self, key: String, proto: StatefulProtocol) {
        if self.image_states.len() >= MAX_IMAGE_CACHE && !self.image_states.contains_key(&key) {
            let keep = self.visible_image_keys();
            let mut evicted = false;
            for _ in 0..self.image_order.len() {
                if let Some(oldest) = self.image_order.pop_front() {
                    if keep.contains(&oldest) {
                        self.image_order.push_back(oldest);
                    } else {
                        self.image_states.remove(&oldest);
                        evicted = true;
                        break;
                    }
                }
            }
            if !evicted && let Some(oldest) = self.image_order.pop_front() {
                self.image_states.remove(&oldest);
            }
        }
        self.image_order.retain(|k| k != &key);
        self.image_order.push_back(key.clone());
        self.image_states.insert(key, proto);
    }

    pub fn drain_worker_events(&mut self, tr: &I18n) {
        while let Ok(evt) = self.worker.rx.try_recv() {
            match evt {
                WorkerEvent::SearchDone { req_id, result } => {
                    if req_id != self.current_req_id {
                        continue;
                    }
                    self.loading_search = false;
                    match result {
                        Ok(resp) => {
                            if let Some(seed) = resp.meta.seed
                                && self.sorting == Sorting::Random
                                && self.seed.is_none()
                            {
                                self.seed = Some(seed);
                            }
                            self.page = resp.meta.current_page.max(self.page).max(1);
                            self.last_page = resp.meta.last_page.max(self.page);
                            self.total = resp.meta.total;
                            self.items = resp.data;
                            self.selected = 0;
                            self.last_selection_change = Instant::now();
                            if self.items.is_empty() {
                                self.status_message = tr.tui_no_items.clone();
                            } else {
                                if self.status_message == tr.tui_loading {
                                    self.status_message.clear();
                                }
                                self.request_visible_images();
                            }
                        }
                        Err(err) => {
                            self.items.clear();
                            self.selected = 0;
                            self.status_message = err;
                        }
                    }
                }
                WorkerEvent::ImageLoaded { key, image, is_hd } => {
                    self.image_pending.remove(&key);
                    self.image_failed.remove(&key);
                    if is_hd {
                        self.hd_pending.remove(&key);
                        self.hd_loaded.insert(key.clone());
                        if let Some(id) = key.strip_prefix("remote:")
                            && self.status_message.contains(id)
                        {
                            self.status_message = I18n::fmt(&tr.tui_hd_loaded, &[("id", id)]);
                        }
                    } else if self.hd_loaded.contains(&key) {
                        // Do not overwrite an already-loaded HD preview with a slower thumbnail.
                        continue;
                    }
                    let proto = self.picker.new_resize_protocol(image);
                    self.insert_image_cached(key, proto);
                }
                WorkerEvent::ImageFailed { key } => {
                    self.image_pending.remove(&key);
                    self.hd_pending.remove(&key);
                    if !self.image_states.contains_key(&key) {
                        self.image_failed.insert(key);
                    }
                }
                WorkerEvent::DownloadDone {
                    id,
                    result,
                    applied,
                } => match result {
                    Ok(path) => {
                        let name = path
                            .file_name()
                            .map(|n| n.to_string_lossy().into_owned())
                            .unwrap_or(id);
                        self.refresh_local_list();
                        self.status_message = match applied {
                            Some(true) => I18n::fmt(&tr.tui_applied_status, &[("name", &name)]),
                            Some(false) => tr.tui_apply_failed_status.clone(),
                            None => I18n::fmt(&tr.tui_saved_status, &[("name", &name)]),
                        };
                    }
                    Err(err) => {
                        self.status_message =
                            I18n::fmt(&tr.download_failed, &[("id", &id), ("err", &err)]);
                    }
                },
                WorkerEvent::ApplyDone { path, ok } => {
                    let name = path
                        .file_name()
                        .map(|n| n.to_string_lossy().into_owned())
                        .unwrap_or_default();
                    self.status_message = if ok {
                        I18n::fmt(&tr.tui_applied_status, &[("name", &name)])
                    } else {
                        tr.tui_apply_failed_status.clone()
                    };
                }
            }
        }
    }

    pub fn move_selection(&mut self, delta: isize) {
        if self.is_local_tab() {
            if self.local_items.is_empty() {
                return;
            }
            let len = self.local_items.len() as isize;
            self.local_selected = (self.local_selected as isize + delta).clamp(0, len - 1) as usize;
        } else {
            if self.items.is_empty() {
                return;
            }
            let len = self.items.len() as isize;
            self.selected = (self.selected as isize + delta).clamp(0, len - 1) as usize;
        }
        self.last_selection_change = Instant::now();
        self.request_visible_images();
    }

    pub fn jump_first(&mut self) {
        if self.is_local_tab() {
            self.local_selected = 0;
        } else {
            self.selected = 0;
        }
        self.last_selection_change = Instant::now();
        self.request_visible_images();
    }

    pub fn jump_last(&mut self) {
        if self.is_local_tab() {
            self.local_selected = self.local_items.len().saturating_sub(1);
        } else {
            self.selected = self.items.len().saturating_sub(1);
        }
        self.last_selection_change = Instant::now();
        self.request_visible_images();
    }

    pub fn switch_tab(&mut self, forward: bool, tr: &I18n) {
        if self.tabs.is_empty() {
            return;
        }
        let target = if forward {
            (self.active_tab + 1) % self.tabs.len()
        } else if self.active_tab == 0 {
            self.tabs.len() - 1
        } else {
            self.active_tab - 1
        };
        self.jump_to_tab(target, tr);
    }

    pub fn jump_to_tab(&mut self, idx: usize, tr: &I18n) {
        if idx >= self.tabs.len() || idx == self.active_tab {
            return;
        }
        self.active_tab = idx;
        self.page = 1;
        self.seed = None;
        self.sync_sorting_for_active_tab();
        self.trigger_search(tr);
    }

    pub fn toggle_view_mode(&mut self, tr: &I18n) {
        self.view_mode = match self.view_mode {
            ViewMode::Split => {
                if !self.is_hd_graphics() {
                    self.status_message = tr.tui_grid_requires_hd.clone();
                    ViewMode::Fullscreen
                } else {
                    ViewMode::Grid
                }
            }
            ViewMode::Grid => ViewMode::Fullscreen,
            ViewMode::Fullscreen => ViewMode::Split,
        };
        self.request_visible_images();
    }

    pub fn toggle_fullscreen(&mut self) {
        self.view_mode = if self.view_mode == ViewMode::Fullscreen {
            ViewMode::Split
        } else {
            ViewMode::Fullscreen
        };
        self.request_visible_images();
    }

    pub fn next_page(&mut self, tr: &I18n) {
        if self.is_local_tab() {
            return;
        }
        if self.page >= self.last_page {
            self.status_message = tr.tui_last_page.clone();
            return;
        }
        self.page += 1;
        self.trigger_search(tr);
    }

    pub fn prev_page(&mut self, tr: &I18n) {
        if self.is_local_tab() {
            return;
        }
        if self.page <= 1 {
            self.status_message = tr.tui_first_page.clone();
            return;
        }
        self.page -= 1;
        self.trigger_search(tr);
    }

    pub fn refresh_random(&mut self, tr: &I18n) {
        if self.is_local_tab() {
            self.refresh_local_list();
            self.request_visible_images();
            return;
        }
        self.sorting = Sorting::Random;
        self.page = 1;
        self.seed = None;
        self.trigger_search(tr);
    }

    pub fn cycle_sorting(&mut self, tr: &I18n) {
        if self.is_local_tab() {
            return;
        }
        self.sorting = match self.sorting {
            Sorting::Toplist => Sorting::Hot,
            Sorting::Hot => Sorting::Random,
            Sorting::Random => Sorting::Favorites,
            Sorting::Favorites => Sorting::Views,
            Sorting::Views => Sorting::DateAdded,
            Sorting::DateAdded => Sorting::Toplist,
        };
        self.page = 1;
        self.seed = None;
        self.trigger_search(tr);
    }

    pub fn cycle_top_range(&mut self, tr: &I18n) {
        if self.is_local_tab() {
            return;
        }
        self.sorting = Sorting::Toplist;
        self.top_range = match self.top_range {
            TopRange::D1 => TopRange::D3,
            TopRange::D3 => TopRange::W1,
            TopRange::W1 => TopRange::M1,
            TopRange::M1 => TopRange::M3,
            TopRange::M3 => TopRange::M6,
            TopRange::M6 => TopRange::Y1,
            TopRange::Y1 => TopRange::D1,
        };
        self.page = 1;
        self.seed = None;
        self.trigger_search(tr);
    }

    pub fn cycle_categories(&mut self, tr: &I18n) {
        if self.is_local_tab() {
            return;
        }
        self.categories = match self.categories.as_str() {
            "110" => "111".to_string(),
            "111" => "010".to_string(),
            "010" => "100".to_string(),
            "100" => "001".to_string(),
            _ => "110".to_string(),
        };
        self.page = 1;
        self.seed = None;
        self.trigger_search(tr);
    }

    pub fn cycle_purity(&mut self, tr: &I18n) {
        if self.is_local_tab() {
            return;
        }
        let mut warn_no_key = false;
        self.purity = if self.has_api_key {
            match self.purity.as_str() {
                "100" => "110".to_string(),
                "110" | "010" => "011".to_string(),
                "011" => "001".to_string(),
                "001" => "111".to_string(),
                _ => "100".to_string(),
            }
        } else {
            match self.purity.as_str() {
                "100" => "110".to_string(),
                _ => {
                    warn_no_key = true;
                    "100".to_string()
                }
            }
        };

        if self.purity != "100" && self.categories == "110" {
            self.categories = "111".to_string();
        }

        self.page = 1;
        self.seed = None;
        self.trigger_search(tr);
        if warn_no_key {
            self.status_message = tr.tui_nsfw_needs_key.clone();
        }
    }

    pub fn toggle_theme_match(&mut self, tr: &I18n) {
        if self.is_local_tab() {
            return;
        }
        self.explicit_color = None;
        self.match_theme = !self.match_theme;
        self.recompute_theme_color(tr);
        self.page = 1;
        self.seed = None;
        self.trigger_search(tr);
    }

    pub fn toggle_ai_filter(&mut self, tr: &I18n) {
        if self.is_local_tab() {
            return;
        }
        // Wallhaven: Some(true) hides AI (ai_art_filter=1), Some(false) includes AI (ai_art_filter=0).
        self.ai_art_filter = match self.ai_art_filter {
            Some(false) => Some(true),
            _ => Some(false),
        };
        self.page = 1;
        self.seed = None;
        self.trigger_search(tr);
    }

    pub fn download_or_apply_selected(&mut self, apply: bool, tr: &I18n) {
        if self.is_local_tab() {
            if let Some(local) = self.local_items.get(self.local_selected) {
                self.status_message = tr.tui_applying_status.clone();
                let _ = self.worker.tx.send(WorkerCommand::ApplyLocal {
                    path: local.path.clone(),
                    apply_opts: self.apply_opts.clone(),
                    record_history: true,
                });
            }
            return;
        }

        if let Some(item) = self.items.get(self.selected).cloned() {
            let _ = fs::create_dir_all(&self.out_dir);
            self.status_message = if apply {
                tr.tui_applying_status.clone()
            } else {
                I18n::fmt(&tr.tui_downloading_status, &[("id", &item.id)])
            };
            let hd_cache_path = self.hd_cache_path(&item);
            let _ = self.worker.tx.send(WorkerCommand::DownloadWallpaper {
                item,
                out_dir: self.out_dir.clone(),
                hd_cache_path,
                apply,
                apply_opts: self.apply_opts.clone(),
            });
        }
    }

    pub fn block_selected_remote(&mut self, tr: &I18n) {
        if self.is_local_tab() {
            return;
        }
        let Some(item) = self.items.get(self.selected) else {
            return;
        };
        let id = item.id.clone();
        match blocklist::add_blocked_ids(&config::blocklist_file(), std::slice::from_ref(&id)) {
            Ok(_) => {
                self.blocklist.ids.insert(id.to_ascii_lowercase());
                self.items.remove(self.selected);
                if self.selected >= self.items.len() {
                    self.selected = self.items.len().saturating_sub(1);
                }
                self.status_message = I18n::fmt(&tr.tui_blocked_status, &[("id", &id)]);
                self.request_visible_images();
            }
            Err(e) => {
                self.status_message = e;
            }
        }
    }

    pub fn prompt_delete_local(&mut self) {
        if !self.is_local_tab() {
            return;
        }
        if let Some(local) = self.local_items.get(self.local_selected) {
            self.mode = AppMode::ConfirmDelete(local.path.clone());
        }
    }

    pub fn confirm_delete_local(&mut self, path: &Path, tr: &I18n) {
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        match fs::remove_file(path) {
            Ok(()) => {
                let key = format!("local:{}", path.display());
                self.image_states.remove(&key);
                self.image_order.retain(|k| k != &key);
                self.refresh_local_list();
                self.status_message = I18n::fmt(&tr.tui_deleted_status, &[("name", &name)]);
                self.request_visible_images();
            }
            Err(e) => {
                self.status_message = e.to_string();
            }
        }
        self.mode = AppMode::Browse;
    }

    pub fn rollback_previous_wallpaper(&mut self, tr: &I18n) {
        match config::pop_previous_wallpaper() {
            Ok(Some(prev_path)) => {
                let name = prev_path
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default();
                self.status_message = I18n::fmt(&tr.tui_rolled_back_status, &[("name", &name)]);
                let _ = self.worker.tx.send(WorkerCommand::ApplyLocal {
                    path: prev_path,
                    apply_opts: self.apply_opts.clone(),
                    record_history: false,
                });
            }
            Ok(None) => {
                self.status_message = tr.prev_no_history.clone();
            }
            Err(e) => {
                self.status_message = e.to_string();
            }
        }
    }

    pub fn open_selected_externally(&mut self, tr: &I18n) {
        let target: Option<(String, bool)> = if self.is_local_tab() {
            self.local_items
                .get(self.local_selected)
                .map(|l| (l.path.display().to_string(), true))
        } else {
            self.items.get(self.selected).map(|item| {
                let local_path = self.out_dir.join(item.filename());
                if local_path.exists() {
                    (local_path.display().to_string(), true)
                } else {
                    (item.web_url(), false)
                }
            })
        };

        let Some((target_str, is_file)) = target else {
            return;
        };

        let candidates: &[&str] = if is_file {
            &["imv", "feh", "xdg-open"]
        } else {
            &["xdg-open"]
        };

        for bin in candidates {
            if let Some(prog) = wallpaper::find_in_path(bin)
                && Command::new(prog)
                    .arg(&target_str)
                    .stdin(Stdio::null())
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .spawn()
                    .is_ok()
            {
                self.status_message =
                    I18n::fmt(&tr.tui_opened_external, &[("target", &target_str)]);
                return;
            }
        }
        self.status_message = tr.tui_open_failed.clone();
    }

    pub fn submit_custom_search(&mut self, raw: String, tr: &I18n) {
        let query = raw.trim().to_string();
        self.mode = AppMode::Browse;
        if query.is_empty() {
            return;
        }
        self.rebuild_tabs(Some(query));
        self.page = 1;
        self.seed = None;
        self.trigger_search(tr);
    }

    pub fn open_settings_wizard(&mut self) {
        self.mode = AppMode::Onboarding(Box::new(OnboardingState::from_existing(
            &self.app_cfg,
            &self.blocklist.tags,
            self.has_api_key,
        )));
    }

    pub fn save_inline_api_key(&mut self, raw_key: &str, tr: &I18n) -> bool {
        match config::save_api_key_securely(raw_key) {
            Ok(_) => {
                self.has_api_key = true;
                let _ = self.worker.tx.send(WorkerCommand::UpdateApiKey(Some(
                    raw_key.trim().to_string(),
                )));
                true
            }
            Err(_) => {
                self.status_message = tr.err_empty_key.clone();
                false
            }
        }
    }

    pub fn apply_onboarding_outcome(&mut self, outcome: onboarding::OnboardingOutcome, tr: &I18n) {
        if let Err(err) = onboarding::persist_onboarding(&mut self.app_cfg, &outcome) {
            self.status_message = err;
            self.mode = AppMode::Browse;
            return;
        }

        if let Some(new_key) = outcome.new_api_key {
            self.has_api_key = true;
            let _ = self
                .worker
                .tx
                .send(WorkerCommand::UpdateApiKey(Some(new_key)));
        }

        self.atleast = outcome.res;
        self.ratios = outcome.ratio;
        let mut warn_nsfw = false;
        if outcome.purity.ends_with('1') && !self.has_api_key {
            self.purity = "110".to_string();
            warn_nsfw = true;
        } else {
            self.purity = outcome.purity;
        }
        if self.purity != "100" && self.categories == "110" {
            self.categories = "111".to_string();
        }
        self.ai_art_filter = Some(!outcome.include_ai);
        if let Ok(b) = WallpaperBackend::from_config_str(&outcome.backend) {
            self.apply_opts.backend = b;
        }

        self.blocklist.tags = outcome.negative_tags;
        self.rebuild_tabs(None);
        self.active_tab = 0;
        self.page = 1;
        self.seed = None;
        self.mode = AppMode::Browse;
        self.sync_sorting_for_active_tab();
        self.trigger_search(tr);
        self.status_message = if warn_nsfw {
            tr.tui_nsfw_needs_key.clone()
        } else {
            tr.wizard_saved.clone()
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn build_or_query_quotes_multiword_and_joins_with_or() {
        assert_eq!(build_or_query(&[]), None);
        assert_eq!(
            build_or_query(&["anime".to_string()]).as_deref(),
            Some("anime")
        );
        assert_eq!(
            build_or_query(&[
                "anime".to_string(),
                "pixel art".to_string(),
                "cyberpunk".to_string()
            ])
            .as_deref(),
            Some("anime OR \"pixel art\" OR cyberpunk")
        );
    }

    #[test]
    fn build_tabs_places_top_hot_local_up_front_and_selects_search() {
        let (tabs, active) = build_tabs(&[], None);
        assert_eq!(tabs, vec![TabKind::Top, TabKind::Hot, TabKind::Local]);
        assert_eq!(active, 0);

        let (tabs_with_tags, active_with_search) = build_tabs(
            &["anime".to_string(), "cyberpunk".to_string()],
            Some("space".to_string()),
        );
        assert_eq!(
            tabs_with_tags,
            vec![
                TabKind::AllPreferred,
                TabKind::Top,
                TabKind::Hot,
                TabKind::Local,
                TabKind::CustomSearch("space".to_string()),
                TabKind::Tag("anime".to_string()),
                TabKind::Tag("cyberpunk".to_string()),
            ]
        );
        assert_eq!(active_with_search, 4);
    }
}
