use crate::cli::Sorting;
use crate::i18n::I18n;
use crate::theme;
use crate::tui::app::{AppMode, TabKind, TuiApp, ViewMode};
use crate::tui::onboarding::{BACKEND_CHOICES, OnboardingState, PURITY_CHOICES, WizardStep};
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

    match &app.mode {
        AppMode::Onboarding(wiz) => draw_onboarding_modal(frame, area, wiz, tr),
        AppMode::SearchInput(buf) => draw_search_modal(frame, area, buf, tr),
        AppMode::ConfirmDelete(path) => {
            let name = path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            draw_confirm_delete_modal(frame, area, &name, tr);
        }
        AppMode::Help => draw_help_modal(frame, area, tr),
        AppMode::Browse => {}
    }
}

fn tab_label(tab: &TabKind, local_count: usize, tr: &I18n) -> String {
    match tab {
        TabKind::AllPreferred => format!(" {} ", tr.tui_tab_all),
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
    let widths: Vec<usize> = labels
        .iter()
        .map(|s| Line::from(s.as_str()).width() + 2)
        .collect();
    let total: usize = widths.iter().sum();
    if total <= max_width {
        return (0, labels.len(), false, false);
    }

    let budget = max_width.saturating_sub(8).max(16);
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
    let (win_start, win_end, has_left, has_right) =
        visible_tab_window(&all_labels, app.active_tab, inner_width);

    let mut titles: Vec<Line> = Vec::new();
    let mut selected_in_window = app.active_tab.saturating_sub(win_start);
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

    if let Some(k) = key {
        if let Some(proto) = app.image_states.get_mut(&k) {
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

            if let Some(proto) = app.image_states.get_mut(&key) {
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
            let items: Vec<ListItem> = options
                .iter()
                .map(|opt| {
                    let mark = if opt.selected { "[x]" } else { "[ ]" };
                    let style = if opt.selected {
                        Style::default().fg(checked_color)
                    } else {
                        Style::default()
                    };
                    ListItem::new(Line::from(vec![
                        Span::styled(format!(" {} ", mark), style),
                        Span::raw(tr.tag_label(&opt.tag)),
                    ]))
                })
                .collect();

            let mut state = ListState::default().with_selected(Some(wiz.cursor));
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
            modal,
            &tr.wizard_custom_input_title,
            &tr.wizard_custom_input_hint,
            buf,
            false,
        );
    } else if let Some(ref key_buf) = wiz.editing_api_key {
        draw_input_popup(
            frame,
            modal,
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
    let popup = centered_rect(58, 22, area);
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
    let popup = centered_rect(56, 22, area);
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

fn draw_help_modal(frame: &mut Frame, area: Rect, tr: &I18n) {
    let popup = centered_rect(74, 78, area);
    frame.render_widget(Clear, popup);
    let para = Paragraph::new(tr.tui_help_body.as_str())
        .block(
            Block::default()
                .borders(Borders::ALL)
                .border_type(BorderType::Rounded)
                .border_style(Style::default().fg(ACCENT))
                .title(format!(" {} ", tr.tui_help_title)),
        )
        .wrap(Wrap { trim: false });
    frame.render_widget(para, popup);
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
