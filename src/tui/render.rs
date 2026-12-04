use crate::cli::Sorting;
use crate::i18n::I18n;
use crate::theme;
use crate::tui::app::{AppMode, TabKind, TuiApp, ViewMode};
use crate::tui::onboarding::{BACKEND_CHOICES, OnboardingState, PURITY_CHOICES, WizardStep};
use crate::tui::tags::{self, PickerEntryKind, TagPickerState};
use ratatui::Frame;
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{
    Block, BorderType, Borders, Cell, Clear, List, ListItem, ListState, Paragraph, Row, Table,
    TableState, Tabs, Wrap,
};
use ratatui_image::{FilterType, Resize, StatefulImage};

const ACCENT: Color = Color::Rgb(122, 162, 247);
const ACCENT_ALT: Color = Color::Rgb(187, 154, 247);
const SUCCESS: Color = Color::Rgb(158, 206, 106);
const WARN: Color = Color::Rgb(224, 175, 104);
const MUTED: Color = Color::Rgb(120, 128, 156);
const SURFACE: Color = Color::Rgb(36, 40, 59);

pub fn draw(frame: &mut Frame, app: &mut TuiApp, tr: &I18n) {
    let area = frame.area();
    app.update_grid_columns(area.width);

    let root = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(3), // Top header + tabs
            Constraint::Min(8),    // Main content
            Constraint::Length(2), // Status + footer hints
        ])
        .split(area);

    draw_header(frame, root[0], app, tr);

    match app.view_mode {
        ViewMode::Split => draw_split_body(frame, root[1], app, tr),
        ViewMode::Grid => draw_grid_body(frame, root[1], app, tr),
        ViewMode::Fullscreen => draw_preview_pane(frame, root[1], app, tr),
    }

    draw_footer(frame, root[2], app, tr);

    let help_clamped = match &app.mode {
        AppMode::Onboarding(wiz) => {
            draw_onboarding_modal(frame, area, wiz, tr);
            None
        }
        AppMode::SearchInput(buf) => {
            draw_search_modal(frame, area, buf, tr);
            None
        }
        AppMode::TagPicker(picker) => {
            draw_tag_picker_modal(frame, area, app, picker, tr);
            None
        }
        AppMode::ConfirmDelete(path) => {
            let name = path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            draw_confirm_delete_modal(frame, area, &name, tr);
            None
        }
        AppMode::Help(scroll) => Some(draw_help_modal(frame, area, *scroll, tr)),
        AppMode::Browse => None,
    };
    if let (Some(clamped), AppMode::Help(scroll)) = (help_clamped, &mut app.mode) {
        *scroll = clamped;
    }
}

fn tab_label(tab: &TabKind, local_count: usize, tr: &I18n) -> String {
    match tab {
        TabKind::Top => format!(" {} ", tr.tui_tab_top),
        TabKind::Hot => format!(" {} ", tr.tui_tab_hot),
        TabKind::Local => format!(" {} ({}) ", tr.tui_tab_local, local_count),
        TabKind::CustomSearch(q) => {
            format!(" {} ", I18n::fmt(&tr.tui_tab_search, &[("q", q)]))
        }
        TabKind::Tag(t) => format!(" {} ", tr.tag_label(t)),
    }
}

fn visible_tab_window(
    labels: &[String],
    active: usize,
    max_width: usize,
) -> (usize, usize, bool, bool) {
    if labels.is_empty() {
        return (0, 0, false, false);
    }
    let active = active.min(labels.len() - 1);
    // Each Tabs title renders with 1-cell padding on each side (+2) plus a 1-cell "|" divider (+1).
    let widths: Vec<usize> = labels
        .iter()
        .map(|s| Line::from(s.as_str()).width() + 3)
        .collect();
    let total: usize = widths.iter().sum::<usize>().saturating_sub(1);
    if total <= max_width {
        return (0, labels.len(), false, false);
    }

    // Reserve full width of both " << " and " >> " indicators with padding and dividers (7 + 7 = 14).
    let budget = max_width.saturating_sub(14);
    let mut start = active;
    let mut end = active + 1;
    let mut used = widths[active];

    loop {
        let mut grew = false;
        if end < labels.len() && used + widths[end] <= budget {
            used += widths[end];
            end += 1;
            grew = true;
        }
        if start > 0 && used + widths[start - 1] <= budget {
            start -= 1;
            used += widths[start];
            grew = true;
        }
        if !grew {
            break;
        }
    }

    (start, end, start > 0, end < labels.len())
}

fn draw_header(frame: &mut Frame, area: Rect, app: &TuiApp, tr: &I18n) {
    let all_labels: Vec<String> = app
        .tabs
        .iter()
        .map(|tab| tab_label(tab, app.local_items.len(), tr))
        .collect();

    let inner_width = usize::from(area.width.saturating_sub(2));
    let active_idx = app.active_tab.min(all_labels.len().saturating_sub(1));
    let (win_start, win_end, has_left, has_right) =
        visible_tab_window(&all_labels, active_idx, inner_width);

    let mut titles: Vec<Line> = Vec::new();
    let mut selected_in_window = active_idx.saturating_sub(win_start);
    if has_left {
        titles.push(Line::from(Span::styled(" << ", Style::default().fg(WARN))));
        selected_in_window += 1;
    }
    for label in &all_labels[win_start..win_end] {
        titles.push(Line::from(label.as_str()));
    }
    if has_right {
        titles.push(Line::from(Span::styled(" >> ", Style::default().fg(WARN))));
    }

    let mut badges: Vec<Span> = vec![
        Span::styled(
            format!(" {} ", tr.tui_title),
            Style::default()
                .fg(Color::Black)
                .bg(ACCENT)
                .add_modifier(Modifier::BOLD),
        ),
        Span::raw(" "),
        Span::styled(
            format!("[{}]", app.protocol_badge()),
            Style::default().fg(if app.is_hd_graphics() { SUCCESS } else { WARN }),
        ),
    ];

    if !app.is_local_tab() {
        let sort_badge = if app.sorting == Sorting::Toplist {
            format!("[{}:{}]", app.sorting.as_str(), app.top_range.as_str())
        } else {
            format!("[{}]", app.sorting.as_str())
        };
        badges.push(Span::raw(" "));
        badges.push(Span::styled(sort_badge, Style::default().fg(ACCENT)));
        badges.push(Span::raw(" "));
        badges.push(Span::styled(
            format!("[{}]", category_label(&app.categories)),
            Style::default().fg(ACCENT),
        ));
        badges.push(Span::raw(" "));
        badges.push(Span::styled(
            format!("[{}]", purity_label(&app.purity)),
            Style::default().fg(ACCENT_ALT),
        ));
        badges.push(Span::raw(" "));
        let ai_badge = match app.ai_art_filter {
            Some(false) => tr.tui_badge_ai_on.as_str(),
            _ => tr.tui_badge_ai_off.as_str(),
        };
        badges.push(Span::styled(
            format!("[{}]", ai_badge),
            Style::default().fg(MUTED),
        ));
        if let Some(ref hex) = app.theme_hex_badge {
            badges.push(Span::raw(" "));
            let label = I18n::fmt(&tr.tui_badge_theme, &[("hex", hex)]);
            badges.push(Span::styled(
                format!("[{}]", label),
                Style::default().fg(SUCCESS),
            ));
        }
    }

    let tabs_widget = Tabs::new(titles)
        .block(
            Block::default()
                .borders(Borders::ALL)
                .border_type(BorderType::Rounded)
                .border_style(Style::default().fg(MUTED))
                .title(Line::from(badges)),
        )
        .select(selected_in_window)
        .style(Style::default().fg(MUTED))
        .highlight_style(
            Style::default()
                .fg(Color::Black)
                .bg(ACCENT)
                .add_modifier(Modifier::BOLD),
        )
        .divider(Span::styled("|", Style::default().fg(MUTED)));

    frame.render_widget(tabs_widget, area);
}

fn draw_split_body(frame: &mut Frame, area: Rect, app: &mut TuiApp, tr: &I18n) {
    let cols = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(28), Constraint::Percentage(72)])
        .split(area);

    draw_item_list(frame, cols[0], app, tr);
    draw_preview_pane(frame, cols[1], app, tr);
}

fn draw_item_list(frame: &mut Frame, area: Rect, app: &TuiApp, tr: &I18n) {
    let title = if app.is_local_tab() {
        format!(" {} ({}) ", tr.tui_tab_local, app.local_items.len())
    } else {
        let p = app.page.to_string();
        let l = app.last_page.to_string();
        let t = app.total.to_string();
        format!(
            " {} ",
            I18n::fmt(
                &tr.tui_list_title,
                &[("page", &p), ("last", &l), ("total", &t)]
            )
        )
    };

    let block = Block::default()
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(ACCENT))
        .title(title);

    if app.loading_search && !app.is_local_tab() {
        let p = Paragraph::new(tr.tui_loading.as_str())
            .style(Style::default().fg(WARN))
            .block(block);
        frame.render_widget(p, area);
        return;
    }

    if app.is_local_tab() {
        if app.local_items.is_empty() {
            let p = Paragraph::new(tr.tui_no_items.as_str())
                .style(Style::default().fg(MUTED))
                .wrap(Wrap { trim: true })
                .block(block);
            frame.render_widget(p, area);
            return;
        }

        let rows: Vec<ListItem> = app
            .local_items
            .iter()
            .enumerate()
            .map(|(idx, item)| {
                let mb = format!("{:.1}M", item.size_bytes as f64 / (1024.0 * 1024.0));
                ListItem::new(Line::from(vec![
                    Span::styled(format!("{:>2}. ", idx + 1), Style::default().fg(MUTED)),
                    Span::raw(&item.name),
                    Span::styled(format!(" ({})", mb), Style::default().fg(MUTED)),
                ]))
            })
            .collect();

        let mut state = ListState::default().with_selected(Some(app.local_selected));
        let list = List::new(rows)
            .block(block)
            .highlight_style(
                Style::default()
                    .bg(SURFACE)
                    .fg(ACCENT)
                    .add_modifier(Modifier::BOLD),
            )
            .highlight_symbol("> ");
        frame.render_stateful_widget(list, area, &mut state);
        return;
    }

    if app.items.is_empty() {
        let p = Paragraph::new(tr.tui_no_items.as_str())
            .style(Style::default().fg(MUTED))
            .wrap(Wrap { trim: true })
            .block(block);
        frame.render_widget(p, area);
        return;
    }

    let rows: Vec<ListItem> = app
        .items
        .iter()
        .enumerate()
        .map(|(idx, item)| {
            let saved = app.out_dir.join(item.filename()).exists();
            let mut spans = vec![
                Span::styled(format!("{:>2}. ", idx + 1), Style::default().fg(MUTED)),
                Span::styled(
                    item.id.as_str(),
                    Style::default().add_modifier(Modifier::BOLD),
                ),
                Span::styled(
                    format!("  {}  *{}", item.resolution, item.favorites),
                    Style::default().fg(MUTED),
                ),
            ];
            if saved {
                spans.push(Span::raw(" "));
                spans.push(Span::styled(
                    tr.tui_saved_badge.as_str(),
                    Style::default().fg(SUCCESS),
                ));
            }
            ListItem::new(Line::from(spans))
        })
        .collect();

    let mut state = ListState::default().with_selected(Some(app.selected));
    let list = List::new(rows)
        .block(block)
        .highlight_style(
            Style::default()
                .bg(SURFACE)
                .fg(ACCENT)
                .add_modifier(Modifier::BOLD),
        )
        .highlight_symbol("> ");
    frame.render_stateful_widget(list, area, &mut state);
}

fn draw_preview_pane(frame: &mut Frame, area: Rect, app: &mut TuiApp, tr: &I18n) {
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Min(6), Constraint::Length(4)])
        .split(area);

    let title = if app.is_local_tab() {
        if let Some(local) = app.local_items.get(app.local_selected) {
            format!(
                " {} [{}/{}] {} ",
                tr.tui_preview_title,
                app.local_selected + 1,
                app.local_items.len(),
                local.name
            )
        } else {
            format!(" {} ", tr.tui_preview_title)
        }
    } else if let Some(item) = app.items.get(app.selected) {
        let key = format!("remote:{}", item.id);
        let hd_tag = if app.hd_loaded.contains(&key) || app.out_dir.join(item.filename()).exists() {
            " [HD]"
        } else if app.hd_pending.contains(&key) {
            " [HD...]"
        } else {
            ""
        };
        format!(
            " {} [{}/{}] {} ({}){} ",
            tr.tui_preview_title,
            app.selected + 1,
            app.items.len(),
            item.id,
            item.resolution,
            hd_tag
        )
    } else {
        format!(" {} ", tr.tui_preview_title)
    };

    let img_block = Block::default()
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(
            Style::default().fg(if app.view_mode == ViewMode::Fullscreen {
                ACCENT
            } else {
                MUTED
            }),
        )
        .title(title);
    let img_inner = img_block.inner(chunks[0]);
    frame.render_widget(img_block, chunks[0]);

    let key = if app.is_local_tab() {
        app.local_items
            .get(app.local_selected)
            .map(|l| format!("local:{}", l.path.display()))
    } else {
        app.items
            .get(app.selected)
            .map(|w| format!("remote:{}", w.id))
    };

    let render_images = matches!(app.mode, AppMode::Browse);
    if let Some(k) = key {
        if !render_images {
            // Skip terminal graphics widgets behind active modals so Kitty/Sixel/iTerm2
            // images cannot bleed through or corrupt overlay popups.
        } else if let Some(proto) = app.image_states.get_mut(&k) {
            frame.render_stateful_widget(
                StatefulImage::default().resize(Resize::Scale(Some(FilterType::CatmullRom))),
                img_inner,
                proto,
            );
        } else if app.image_failed.contains(&k) {
            let p = Paragraph::new(tr.tui_image_failed.as_str())
                .style(Style::default().fg(WARN))
                .wrap(Wrap { trim: true });
            frame.render_widget(p, img_inner);
        } else {
            let p = Paragraph::new(tr.tui_loading_image.as_str()).style(Style::default().fg(MUTED));
            frame.render_widget(p, img_inner);
        }
    }

    draw_metadata_card(frame, chunks[1], app, tr);
}

fn draw_metadata_card(frame: &mut Frame, area: Rect, app: &TuiApp, tr: &I18n) {
    let block = Block::default()
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(MUTED));

    let lines = if app.is_local_tab() {
        if let Some(local) = app.local_items.get(app.local_selected) {
            let mb = format!("{:.2} MB", local.size_bytes as f64 / (1024.0 * 1024.0));
            vec![
                Line::from(vec![
                    Span::styled(
                        format!("{}: ", tr.tui_meta_file),
                        Style::default().fg(MUTED),
                    ),
                    Span::styled(&local.name, Style::default().add_modifier(Modifier::BOLD)),
                    Span::raw("   "),
                    Span::styled(
                        format!("{}: ", tr.tui_meta_size),
                        Style::default().fg(MUTED),
                    ),
                    Span::raw(mb),
                ]),
                Line::from(Span::styled(
                    local.path.display().to_string(),
                    Style::default().fg(MUTED),
                )),
            ]
        } else {
            vec![Line::from(Span::styled(
                tr.tui_no_items.as_str(),
                Style::default().fg(MUTED),
            ))]
        }
    } else if let Some(item) = app.items.get(app.selected) {
        let mb = format!("{:.2} MB", item.file_size as f64 / (1024.0 * 1024.0));
        let mut line1: Vec<Span> = vec![
            Span::styled(format!("{}: ", tr.tui_meta_res), Style::default().fg(MUTED)),
            Span::styled(
                &item.resolution,
                Style::default().add_modifier(Modifier::BOLD),
            ),
            Span::raw("  "),
            Span::styled(format!("{}: ", tr.tui_meta_fav), Style::default().fg(MUTED)),
            Span::raw(item.favorites.to_string()),
            Span::raw("  "),
            Span::styled(
                format!("{}: ", tr.tui_meta_size),
                Style::default().fg(MUTED),
            ),
            Span::raw(mb),
            Span::raw("  "),
            Span::styled(
                format!("{}: ", tr.tui_meta_purity),
                Style::default().fg(MUTED),
            ),
            Span::raw(if item.purity.is_empty() {
                "-"
            } else {
                item.purity.as_str()
            }),
            Span::raw("  "),
            Span::styled(
                format!("{}: ", tr.tui_meta_colors),
                Style::default().fg(MUTED),
            ),
        ];
        for hex in &item.colors {
            if let Some(rgb) = theme::parse_hex_color(hex) {
                line1.push(Span::styled(
                    "  ",
                    Style::default().bg(Color::Rgb(rgb.r, rgb.g, rgb.b)),
                ));
                line1.push(Span::raw(" "));
            }
        }
        vec![
            Line::from(line1),
            Line::from(Span::styled(item.web_url(), Style::default().fg(ACCENT))),
        ]
    } else {
        vec![Line::from(Span::styled(
            tr.tui_no_items.as_str(),
            Style::default().fg(MUTED),
        ))]
    };

    let para = Paragraph::new(lines).block(block).wrap(Wrap { trim: true });
    frame.render_widget(para, area);
}

fn draw_grid_body(frame: &mut Frame, area: Rect, app: &mut TuiApp, tr: &I18n) {
    let title = if app.is_local_tab() {
        format!(" {} ({}) ", tr.tui_tab_local, app.local_items.len())
    } else {
        let p = app.page.to_string();
        let l = app.last_page.to_string();
        let t = app.total.to_string();
        format!(
            " {} ",
            I18n::fmt(
                &tr.tui_grid_title,
                &[("page", &p), ("last", &l), ("total", &t)]
            )
        )
    };

    let outer = Block::default()
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(MUTED))
        .title(title);
    let inner = outer.inner(area);
    frame.render_widget(outer, area);

    let (selected, total_len) = if app.is_local_tab() {
        (app.local_selected, app.local_items.len())
    } else {
        (app.selected, app.items.len())
    };

    if total_len == 0 {
        let msg = if app.loading_search && !app.is_local_tab() {
            tr.tui_loading.as_str()
        } else {
            tr.tui_no_items.as_str()
        };
        frame.render_widget(Paragraph::new(msg).style(Style::default().fg(MUTED)), inner);
        return;
    }

    let render_images = matches!(app.mode, AppMode::Browse);
    let cols = app.grid_cols.max(1);
    let per_page = app.grid_page_size().max(1);
    let start = (selected / per_page) * per_page;

    let row_areas = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Percentage(50), Constraint::Percentage(50)])
        .split(inner);

    for (r_idx, row_area) in row_areas.iter().enumerate() {
        let col_constraints: Vec<Constraint> = (0..cols)
            .map(|_| Constraint::Ratio(1, cols as u32))
            .collect();
        let col_areas = Layout::default()
            .direction(Direction::Horizontal)
            .constraints(col_constraints)
            .split(*row_area);

        for (c_idx, cell_area) in col_areas.iter().enumerate() {
            let item_idx = start + r_idx * cols + c_idx;
            if item_idx >= total_len {
                continue;
            }
            let is_sel = item_idx == selected;
            let (key, caption) = if app.is_local_tab() {
                let local = &app.local_items[item_idx];
                (
                    format!("local:{}", local.path.display()),
                    local.name.clone(),
                )
            } else {
                let item = &app.items[item_idx];
                (
                    format!("remote:{}", item.id),
                    format!("{} | {}", item.id, item.resolution),
                )
            };

            let card_block = Block::default()
                .borders(Borders::ALL)
                .border_type(if is_sel {
                    BorderType::Thick
                } else {
                    BorderType::Rounded
                })
                .border_style(Style::default().fg(if is_sel { ACCENT } else { MUTED }))
                .title(format!(" {} ", caption));
            let card_inner = card_block.inner(*cell_area);
            frame.render_widget(card_block, *cell_area);

            if !render_images {
                // Skip terminal graphics widgets behind active modals.
            } else if let Some(proto) = app.image_states.get_mut(&key) {
                frame.render_stateful_widget(
                    StatefulImage::default().resize(Resize::Scale(Some(FilterType::CatmullRom))),
                    card_inner,
                    proto,
                );
            } else if app.image_failed.contains(&key) {
                frame.render_widget(
                    Paragraph::new(tr.tui_image_failed.as_str()).style(Style::default().fg(WARN)),
                    card_inner,
                );
            } else {
                frame.render_widget(
                    Paragraph::new(tr.tui_loading_image.as_str()).style(Style::default().fg(MUTED)),
                    card_inner,
                );
            }
        }
    }
}

fn draw_footer(frame: &mut Frame, area: Rect, app: &TuiApp, tr: &I18n) {
    let rows = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Length(1), Constraint::Length(1)])
        .split(area);

    let status_line = if app.status_message.is_empty() {
        Line::from("")
    } else {
        Line::from(Span::styled(
            format!(" {} ", app.status_message),
            Style::default().fg(WARN),
        ))
    };
    frame.render_widget(Paragraph::new(status_line), rows[0]);

    let hint = if app.is_local_tab() {
        tr.tui_footer_local.as_str()
    } else {
        tr.tui_footer_browse.as_str()
    };
    frame.render_widget(
        Paragraph::new(Span::styled(
            format!(" {} ", hint),
            Style::default().fg(MUTED),
        )),
        rows[1],
    );
}

fn draw_onboarding_modal(frame: &mut Frame, area: Rect, wiz: &OnboardingState, tr: &I18n) {
    let modal = centered_rect(78, 84, area);
    frame.render_widget(Clear, modal);

    let outer = Block::default()
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(ACCENT))
        .title(format!(" {} ", tr.wizard_title));
    let inner = outer.inner(modal);
    frame.render_widget(outer, modal);

    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(3), // step header + desc
            Constraint::Min(8),    // interactive options
            Constraint::Length(2), // footer hint
        ])
        .split(inner);

    let (step_title, step_desc, footer) = match wiz.step {
        WizardStep::PositiveTags => (
            tr.wizard_step_positive_title.as_str(),
            tr.wizard_step_positive_desc.as_str(),
            tr.wizard_footer_tags.as_str(),
        ),
        WizardStep::NegativeTags => (
            tr.wizard_step_negative_title.as_str(),
            tr.wizard_step_negative_desc.as_str(),
            tr.wizard_footer_tags.as_str(),
        ),
        WizardStep::Preferences => (
            tr.wizard_step_prefs_title.as_str(),
            tr.wizard_step_prefs_desc.as_str(),
            tr.wizard_footer_prefs.as_str(),
        ),
    };

    let header = Paragraph::new(vec![
        Line::from(Span::styled(
            step_title,
            Style::default().fg(ACCENT).add_modifier(Modifier::BOLD),
        )),
        Line::from(Span::styled(step_desc, Style::default().fg(MUTED))),
    ])
    .wrap(Wrap { trim: true });
    frame.render_widget(header, chunks[0]);

    match wiz.step {
        WizardStep::PositiveTags | WizardStep::NegativeTags => {
            let (options, checked_color) = match wiz.step {
                WizardStep::PositiveTags => (&wiz.positive_options, SUCCESS),
                _ => (&wiz.negative_options, WARN),
            };
            let indices = wiz.filtered_indices(tr);
            let sub_chunks = Layout::default()
                .direction(Direction::Vertical)
                .constraints([Constraint::Length(3), Constraint::Min(6)])
                .split(chunks[1]);

            let stats = I18n::fmt(
                &tr.wizard_filter_stats,
                &[
                    ("selected", &wiz.selected_count().to_string()),
                    ("shown", &indices.len().to_string()),
                    ("total", &wiz.total_count().to_string()),
                ],
            );
            let filter_border = if wiz.filter_editing { ACCENT } else { MUTED };
            let filter_line = if wiz.filter_editing {
                Line::from(Span::styled(
                    format!("/ {}_", wiz.filter_query),
                    Style::default().fg(ACCENT).add_modifier(Modifier::BOLD),
                ))
            } else if !wiz.filter_query.is_empty() {
                Line::from(Span::styled(
                    format!("/ {}", wiz.filter_query),
                    Style::default().fg(ACCENT),
                ))
            } else {
                Line::from(Span::styled(
                    tr.wizard_filter_placeholder.as_str(),
                    Style::default().fg(MUTED),
                ))
            };
            let filter_bar = Paragraph::new(filter_line).block(
                Block::default()
                    .borders(Borders::ALL)
                    .border_type(BorderType::Rounded)
                    .border_style(Style::default().fg(filter_border))
                    .title(format!(" {} ", stats)),
            );
            frame.render_widget(filter_bar, sub_chunks[0]);

            if indices.is_empty() {
                let empty_msg = Paragraph::new(Span::styled(
                    tr.wizard_filter_empty.as_str(),
                    Style::default().fg(MUTED),
                ))
                .block(
                    Block::default()
                        .borders(Borders::ALL)
                        .border_style(Style::default().fg(MUTED)),
                )
                .wrap(Wrap { trim: true });
                frame.render_widget(empty_msg, sub_chunks[1]);
            } else {
                let items: Vec<ListItem> = indices
                    .iter()
                    .map(|&real_idx| {
                        let opt = &options[real_idx];
                        let mark = if opt.selected { "[x]" } else { "[ ]" };
                        let style = if opt.selected {
                            Style::default().fg(checked_color)
                        } else {
                            Style::default()
                        };
                        let mut spans = vec![
                            Span::styled(format!(" {} ", mark), style),
                            Span::raw(tr.tag_label(&opt.tag)),
                        ];
                        if let Some(cat) = tags::category_for_tag(&opt.tag) {
                            spans.push(Span::styled(
                                format!(" [{}]", tr.tag_category_label(cat)),
                                Style::default().fg(MUTED),
                            ));
                        }
                        ListItem::new(Line::from(spans))
                    })
                    .collect();

                let sel = wiz.cursor.min(indices.len() - 1);
                let mut state = ListState::default().with_selected(Some(sel));
                let list = List::new(items)
                    .block(
                        Block::default()
                            .borders(Borders::ALL)
                            .border_style(Style::default().fg(MUTED)),
                    )
                    .highlight_style(
                        Style::default()
                            .bg(SURFACE)
                            .fg(ACCENT)
                            .add_modifier(Modifier::BOLD),
                    )
                    .highlight_symbol("> ");
                frame.render_stateful_widget(list, sub_chunks[1], &mut state);
            }
        }
        WizardStep::Preferences => {
            // Use Ratatui Table so CJK & ASCII labels align cleanly in two columns.
            let (purity_code, purity_name) = PURITY_CHOICES[wiz.purity_idx];
            let purity_disp = if purity_code.ends_with('1') && !wiz.has_saved_api_key {
                format!("{} [{}]", purity_name, tr.wizard_needs_apikey_tag)
            } else {
                purity_name.to_string()
            };
            let backend = BACKEND_CHOICES[wiz.backend_idx];
            let backend_disp = if wiz.installed_backends.contains(&backend) {
                format!("{} ({})", backend, tr.wizard_installed_tag)
            } else {
                backend.to_string()
            };
            let key_disp = if wiz.has_saved_api_key {
                tr.wizard_apikey_set.as_str()
            } else {
                tr.wizard_apikey_none.as_str()
            };

            let rows = vec![
                pref_table_row(&tr.wizard_pref_res, &wiz.res_choices[wiz.res_idx]),
                pref_table_row(&tr.wizard_pref_ratio, &wiz.ratio_choices[wiz.ratio_idx]),
                pref_table_row(&tr.wizard_pref_purity, &purity_disp),
                pref_table_row(
                    &tr.wizard_pref_ai,
                    if wiz.include_ai {
                        &tr.wizard_on
                    } else {
                        &tr.wizard_off
                    },
                ),
                pref_table_row(&tr.wizard_pref_backend, &backend_disp),
                pref_table_row(&tr.wizard_pref_apikey, key_disp),
                Row::new(vec![
                    Cell::from(Span::styled(
                        tr.wizard_save_button.clone(),
                        Style::default().fg(ACCENT).add_modifier(Modifier::BOLD),
                    )),
                    Cell::from(""),
                ]),
            ];

            let mut table_state = TableState::default().with_selected(Some(wiz.cursor));
            let table = Table::new(
                rows,
                [Constraint::Percentage(52), Constraint::Percentage(48)],
            )
            .block(
                Block::default()
                    .borders(Borders::ALL)
                    .border_style(Style::default().fg(MUTED)),
            )
            .row_highlight_style(
                Style::default()
                    .bg(SURFACE)
                    .fg(ACCENT)
                    .add_modifier(Modifier::BOLD),
            )
            .highlight_symbol("> ");
            frame.render_stateful_widget(table, chunks[1], &mut table_state);
        }
    }

    frame.render_widget(
        Paragraph::new(Span::styled(footer, Style::default().fg(MUTED))).wrap(Wrap { trim: true }),
        chunks[2],
    );

    if let Some(ref buf) = wiz.custom_input {
        draw_input_popup(
            frame,
            area,
            &tr.wizard_custom_input_title,
            &tr.wizard_custom_input_hint,
            buf,
            false,
        );
    } else if let Some(ref key_buf) = wiz.editing_api_key {
        draw_input_popup(
            frame,
            area,
            &tr.wizard_pref_apikey,
            &tr.wizard_apikey_prompt,
            key_buf,
            true,
        );
    }
}

fn pref_table_row(label: &str, value: &str) -> Row<'static> {
    Row::new(vec![
        Cell::from(Span::styled(label.to_string(), Style::default().fg(MUTED))),
        Cell::from(Span::styled(
            format!("< {} >", value),
            Style::default().fg(SUCCESS).add_modifier(Modifier::BOLD),
        )),
    ])
}

fn draw_tag_picker_modal(
    frame: &mut Frame,
    area: Rect,
    app: &TuiApp,
    picker: &TagPickerState,
    tr: &I18n,
) {
    let modal = centered_rect(72, 78, area);
    frame.render_widget(Clear, modal);

    let outer = Block::default()
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(ACCENT))
        .title(format!(" {} ", tr.tui_tag_picker_title));
    let inner = outer.inner(modal);
    frame.render_widget(outer, modal);

    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(3), // search input
            Constraint::Min(6),    // filtered entries
            Constraint::Length(2), // footer
        ])
        .split(inner);

    let input_line = if picker.query.is_empty() {
        Line::from(vec![
            Span::styled(
                "> ",
                Style::default().fg(ACCENT).add_modifier(Modifier::BOLD),
            ),
            Span::styled(tr.tui_tag_picker_hint.as_str(), Style::default().fg(MUTED)),
        ])
    } else {
        Line::from(Span::styled(
            format!("> {}_", picker.query),
            Style::default().fg(ACCENT).add_modifier(Modifier::BOLD),
        ))
    };
    let input_box = Paragraph::new(input_line).block(
        Block::default()
            .borders(Borders::ALL)
            .border_type(BorderType::Rounded)
            .border_style(Style::default().fg(ACCENT)),
    );
    frame.render_widget(input_box, chunks[0]);

    let entries = tags::build_picker_entries(&picker.query, &app.app_cfg.positive_tags, tr);
    if entries.is_empty() {
        let fallback_text = if picker.query.trim().is_empty() {
            tr.wizard_filter_empty.clone()
        } else {
            I18n::fmt(
                &tr.tui_tag_picker_search_fallback,
                &[("q", picker.query.trim())],
            )
        };
        let fallback = Paragraph::new(Span::styled(fallback_text, Style::default().fg(ACCENT)))
            .block(
                Block::default()
                    .borders(Borders::ALL)
                    .border_style(Style::default().fg(MUTED)),
            )
            .wrap(Wrap { trim: true });
        frame.render_widget(fallback, chunks[1]);
    } else {
        let builtin_badge = format!(" {} ", tr.tui_tag_picker_builtin_badge);
        let items: Vec<ListItem> = entries
            .iter()
            .map(|entry| match entry {
                PickerEntryKind::BuiltInTop => ListItem::new(Line::from(vec![
                    Span::styled(builtin_badge.clone(), Style::default().fg(MUTED)),
                    Span::raw(tr.tui_tab_top.as_str()),
                ])),
                PickerEntryKind::BuiltInHot => ListItem::new(Line::from(vec![
                    Span::styled(builtin_badge.clone(), Style::default().fg(MUTED)),
                    Span::raw(tr.tui_tab_hot.as_str()),
                ])),
                PickerEntryKind::BuiltInLocal => ListItem::new(Line::from(vec![
                    Span::styled(builtin_badge.clone(), Style::default().fg(MUTED)),
                    Span::raw(format!("{} ({})", tr.tui_tab_local, app.local_items.len())),
                ])),
                PickerEntryKind::Tag {
                    tag,
                    category,
                    pinned,
                } => {
                    let badge = if *pinned {
                        Span::styled(" [*] ", Style::default().fg(SUCCESS))
                    } else {
                        Span::styled(" [ ] ", Style::default().fg(MUTED))
                    };
                    let mut spans = vec![badge, Span::raw(tr.tag_label(tag))];
                    if let Some(cat) = category {
                        spans.push(Span::styled(
                            format!(" [{}]", tr.tag_category_label(cat)),
                            Style::default().fg(MUTED),
                        ));
                    }
                    ListItem::new(Line::from(spans))
                }
            })
            .collect();

        let sel = picker.cursor.min(entries.len() - 1);
        let mut state = ListState::default().with_selected(Some(sel));
        let list = List::new(items)
            .block(
                Block::default()
                    .borders(Borders::ALL)
                    .border_style(Style::default().fg(MUTED)),
            )
            .highlight_style(
                Style::default()
                    .bg(SURFACE)
                    .fg(ACCENT)
                    .add_modifier(Modifier::BOLD),
            )
            .highlight_symbol("> ");
        frame.render_stateful_widget(list, chunks[1], &mut state);
    }

    frame.render_widget(
        Paragraph::new(Span::styled(
            tr.tui_tag_picker_footer.as_str(),
            Style::default().fg(MUTED),
        ))
        .wrap(Wrap { trim: true }),
        chunks[2],
    );
}

fn draw_search_modal(frame: &mut Frame, area: Rect, buf: &str, tr: &I18n) {
    draw_input_popup(
        frame,
        area,
        &tr.tui_search_title,
        &tr.tui_search_hint,
        buf,
        false,
    );
}

fn draw_input_popup(
    frame: &mut Frame,
    area: Rect,
    title: &str,
    hint: &str,
    buf: &str,
    masked: bool,
) {
    let width = (area.width.saturating_mul(58) / 100).max(60);
    let popup = centered_fixed_rect(width, 7, area);
    frame.render_widget(Clear, popup);

    let shown = if masked {
        "*".repeat(buf.chars().count())
    } else {
        buf.to_string()
    };

    let para = Paragraph::new(vec![
        Line::from(Span::styled(hint, Style::default().fg(MUTED))),
        Line::from(""),
        Line::from(Span::styled(
            format!("> {}_", shown),
            Style::default().fg(ACCENT).add_modifier(Modifier::BOLD),
        )),
    ])
    .block(
        Block::default()
            .borders(Borders::ALL)
            .border_type(BorderType::Rounded)
            .border_style(Style::default().fg(ACCENT))
            .title(format!(" {} ", title)),
    )
    .wrap(Wrap { trim: true });
    frame.render_widget(para, popup);
}

fn draw_confirm_delete_modal(frame: &mut Frame, area: Rect, name: &str, tr: &I18n) {
    let width = (area.width.saturating_mul(56) / 100).max(60);
    let popup = centered_fixed_rect(width, 7, area);
    frame.render_widget(Clear, popup);
    let body = I18n::fmt(&tr.tui_confirm_delete_body, &[("name", name)]);
    let para = Paragraph::new(body)
        .style(Style::default().fg(WARN))
        .block(
            Block::default()
                .borders(Borders::ALL)
                .border_type(BorderType::Rounded)
                .border_style(Style::default().fg(WARN))
                .title(format!(" {} ", tr.tui_confirm_delete_title)),
        )
        .wrap(Wrap { trim: true });
    frame.render_widget(para, popup);
}

fn draw_help_modal(frame: &mut Frame, area: Rect, scroll: u16, tr: &I18n) -> u16 {
    let width = (area.width.saturating_mul(74) / 100).max(76);
    let height = (area.height.saturating_mul(84) / 100).max(24);
    let popup = centered_fixed_rect(width, height, area);
    frame.render_widget(Clear, popup);

    let inner_height = popup.height.saturating_sub(2);
    let inner_width = popup.width.saturating_sub(2).max(1) as usize;
    let wrapped_lines: u16 = tr
        .tui_help_body
        .lines()
        .map(|line| {
            let w = Line::from(line).width();
            if w == 0 {
                1u16
            } else {
                w.div_ceil(inner_width) as u16
            }
        })
        .sum();
    let max_scroll = wrapped_lines.saturating_sub(inner_height);
    let effective_scroll = scroll.min(max_scroll);

    let para = Paragraph::new(tr.tui_help_body.as_str())
        .block(
            Block::default()
                .borders(Borders::ALL)
                .border_type(BorderType::Rounded)
                .border_style(Style::default().fg(ACCENT))
                .title(format!(" {} ", tr.tui_help_title)),
        )
        .wrap(Wrap { trim: false })
        .scroll((effective_scroll, 0));
    frame.render_widget(para, popup);
    effective_scroll
}

fn purity_label(bits: &str) -> &'static str {
    match bits {
        "100" => "SFW",
        "110" | "010" => "Sketchy",
        "011" => "NSFW+",
        "001" => "NSFW",
        "111" => "All:NSFW",
        _ => "Custom",
    }
}

fn category_label(bits: &str) -> &'static str {
    match bits {
        "110" => "Gen+Anime",
        "111" => "AllCat",
        "010" => "Anime",
        "100" => "General",
        "001" => "People",
        _ => "Cat",
    }
}

fn centered_fixed_rect(width: u16, height: u16, area: Rect) -> Rect {
    let w = width.min(area.width);
    let h = height.min(area.height);
    let x = area.x + (area.width.saturating_sub(w)) / 2;
    let y = area.y + (area.height.saturating_sub(h)) / 2;
    Rect::new(x, y, w, h)
}

fn centered_rect(percent_x: u16, percent_y: u16, area: Rect) -> Rect {
    let vert = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Percentage((100 - percent_y) / 2),
            Constraint::Percentage(percent_y),
            Constraint::Percentage((100 - percent_y) / 2),
        ])
        .split(area);
    Layout::default()
        .direction(Direction::Horizontal)
        .constraints([
            Constraint::Percentage((100 - percent_x) / 2),
            Constraint::Percentage(percent_x),
            Constraint::Percentage((100 - percent_x) / 2),
        ])
        .split(vert[1])[1]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn visible_tab_window_fits_all_when_within_budget() {
        let labels = vec![
            " All ".to_string(),
            " Top ".to_string(),
            " Hot ".to_string(),
            " Local (2) ".to_string(),
        ];
        assert_eq!(visible_tab_window(&labels, 1, 100), (0, 4, false, false));
        assert_eq!(visible_tab_window(&[], 0, 50), (0, 0, false, false));
    }

    #[test]
    fn visible_tab_window_slides_around_active_tab_on_narrow_width() {
        let labels: Vec<String> = (0..8).map(|i| format!(" Tag-{} ", i)).collect();

        let (s0, e0, left0, right0) = visible_tab_window(&labels, 0, 35);
        assert!((s0..e0).contains(&0));
        assert!(!left0);
        assert!(right0);

        let (s_end, e_end, left_end, right_end) = visible_tab_window(&labels, 7, 35);
        assert!((s_end..e_end).contains(&7));
        assert!(left_end);
        assert!(!right_end);

        let (s_mid, e_mid, left_mid, right_mid) = visible_tab_window(&labels, 4, 35);
        assert!((s_mid..e_mid).contains(&4));
        assert!(left_mid);
        assert!(right_mid);
    }

    fn rendered_tabs_width(
        labels: &[String],
        start: usize,
        end: usize,
        has_left: bool,
        has_right: bool,
    ) -> usize {
        let mut count = 0usize;
        let mut width = 0usize;
        if has_left {
            width += Line::from(" << ").width() + 2;
            count += 1;
        }
        for label in &labels[start..end] {
            width += Line::from(label.as_str()).width() + 2;
            count += 1;
        }
        if has_right {
            width += Line::from(" >> ").width() + 2;
            count += 1;
        }
        width + count.saturating_sub(1)
    }

    #[test]
    fn visible_tab_window_cjk_80col_fits_within_max_width_and_clamps_active() {
        let zh = I18n::load(Some("zh_CN"));
        let tabs = [
            TabKind::Top,
            TabKind::Hot,
            TabKind::Local,
            TabKind::Tag("anime".to_string()),
            TabKind::Tag("cyberpunk".to_string()),
            TabKind::Tag("landscape".to_string()),
            TabKind::Tag("pixel art".to_string()),
            TabKind::Tag("studio ghibli".to_string()),
        ];
        let labels: Vec<String> = tabs.iter().map(|t| tab_label(t, 12, &zh)).collect();
        let max_width = 78; // 80-col terminal minus 2 border cells

        for active in 0..labels.len() {
            let (s, e, has_left, has_right) = visible_tab_window(&labels, active, max_width);
            assert!((s..e).contains(&active));
            let total_w = rendered_tabs_width(&labels, s, e, has_left, has_right);
            assert!(
                total_w <= max_width,
                "active={active}, window={s}..{e}, rendered_width={total_w} > {max_width}"
            );
        }

        // Out-of-bounds active index clamps safely to the last tab without panicking
        let (s, e, has_left, has_right) = visible_tab_window(&labels, 999, max_width);
        assert!((s..e).contains(&(labels.len() - 1)));
        assert!(has_left);
        assert!(!has_right);
        assert!(rendered_tabs_width(&labels, s, e, has_left, has_right) <= max_width);
    }

    #[test]
    fn centered_fixed_rect_preserves_usable_size_on_80x24_and_clamps_tiny_areas() {
        let term = Rect::new(0, 0, 80, 24);
        let input_popup = centered_fixed_rect(60, 7, term);
        assert_eq!(input_popup.width, 60);
        assert_eq!(input_popup.height, 7);
        assert_eq!(input_popup.x, 10);
        assert_eq!(input_popup.y, 8);

        let help_popup = centered_fixed_rect(76, 24, term);
        assert_eq!(help_popup.width, 76);
        assert_eq!(help_popup.height, 24);

        let tiny = Rect::new(2, 3, 40, 5);
        let clamped = centered_fixed_rect(60, 7, tiny);
        assert_eq!(clamped, tiny);
    }
}
