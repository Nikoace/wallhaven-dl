pub mod app;
pub mod onboarding;
pub mod render;
pub mod tags;
pub mod worker;

use crate::i18n::I18n;
use app::{AppMode, TuiApp, TuiInit, ViewMode};
use crossterm::event::{self, Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use crossterm::execute;
use crossterm::terminal::{
    EnterAlternateScreen, LeaveAlternateScreen, disable_raw_mode, enable_raw_mode,
};
use onboarding::{PREF_ROW_API_KEY, PREF_ROW_SAVE, WizardStep};
use ratatui::Terminal;
use ratatui::backend::CrosstermBackend;
use ratatui_image::picker::Picker;
use std::io::{self, Stdout};
use std::time::Duration;

struct TerminalGuard;

impl TerminalGuard {
    fn enter() -> io::Result<Self> {
        enable_raw_mode()?;
        execute!(io::stdout(), EnterAlternateScreen)?;
        Ok(Self)
    }
}

impl Drop for TerminalGuard {
    fn drop(&mut self) {
        let _ = disable_raw_mode();
        let _ = execute!(io::stdout(), LeaveAlternateScreen);
    }
}

pub fn run_tui(mut init: TuiInit, tr: &I18n) -> Result<(), String> {
    let _guard = TerminalGuard::enter().map_err(|e| e.to_string())?;

    // Query terminal graphics capabilities (Kitty/Sixel/iTerm2) while in raw mode;
    // gracefully fall back to Unicode truecolor halfblocks on unsupported terminals.
    init.picker = Picker::from_query_stdio().unwrap_or_else(|_| Picker::from_fontsize((8, 16)));

    let backend = CrosstermBackend::new(io::stdout());
    let mut terminal: Terminal<CrosstermBackend<Stdout>> =
        Terminal::new(backend).map_err(|e| e.to_string())?;
    terminal.clear().map_err(|e| e.to_string())?;

    let mut app = TuiApp::new(init, tr);
    let mut pending_wizard_key: Option<String> = None;

    while !app.should_quit {
        app.drain_worker_events(tr);
        app.tick(tr);

        terminal
            .draw(|f| render::draw(f, &mut app, tr))
            .map_err(|e| e.to_string())?;

        if event::poll(Duration::from_millis(50)).map_err(|e| e.to_string())? {
            match event::read().map_err(|e| e.to_string())? {
                Event::Key(key)
                    if matches!(key.kind, KeyEventKind::Press | KeyEventKind::Repeat) =>
                {
                    handle_key(&mut app, key, &mut pending_wizard_key, tr);
                }
                Event::Resize(_, _) => {
                    app.request_visible_images();
                }
                _ => {}
            }
        }
    }

    Ok(())
}

fn handle_key(app: &mut TuiApp, key: KeyEvent, pending_wizard_key: &mut Option<String>, tr: &I18n) {
    if key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char('c') {
        app.should_quit = true;
        return;
    }

    match &mut app.mode {
        AppMode::Onboarding(_) => {
            handle_onboarding_key(app, key, pending_wizard_key, tr);
        }
        AppMode::SearchInput(_) => {
            handle_search_key(app, key, tr);
        }
        AppMode::TagPicker(_) => {
            handle_tag_picker_key(app, key, tr);
        }
        AppMode::ConfirmDelete(path) => {
            if key.kind != KeyEventKind::Press {
                return;
            }
            let p = path.clone();
            if matches!(key.code, KeyCode::Char('y') | KeyCode::Char('Y')) {
                app.confirm_delete_local(&p, tr);
            } else {
                app.mode = AppMode::Browse;
            }
        }
        AppMode::Help(offset) => match key.code {
            KeyCode::Esc | KeyCode::Char('?') | KeyCode::Char('q') | KeyCode::Enter
                if key.kind == KeyEventKind::Press =>
            {
                app.mode = AppMode::Browse;
            }
            KeyCode::Down | KeyCode::Char('j') => {
                *offset = offset.saturating_add(1);
            }
            KeyCode::Up | KeyCode::Char('k') => {
                *offset = offset.saturating_sub(1);
            }
            KeyCode::PageDown => {
                *offset = offset.saturating_add(5);
            }
            KeyCode::PageUp => {
                *offset = offset.saturating_sub(5);
            }
            KeyCode::Home | KeyCode::Char('g') => {
                *offset = 0;
            }
            _ => {}
        },
        AppMode::Browse => {
            handle_browse_key(app, key, tr);
        }
    }
}

fn handle_onboarding_key(
    app: &mut TuiApp,
    key: KeyEvent,
    pending_wizard_key: &mut Option<String>,
    tr: &I18n,
) {
    let AppMode::Onboarding(ref mut wiz) = app.mode else {
        return;
    };

    // Handle active custom-tag input popup (allow Repeat for Backspace / typing)
    if let Some(ref mut buf) = wiz.custom_input {
        match key.code {
            KeyCode::Esc if key.kind == KeyEventKind::Press => {
                wiz.custom_input = None;
            }
            KeyCode::Enter if key.kind == KeyEventKind::Press => {
                let text = std::mem::take(buf);
                wiz.custom_input = None;
                wiz.add_custom_tag(&text);
            }
            KeyCode::Backspace => {
                buf.pop();
            }
            KeyCode::Char(c)
                if !key.modifiers.contains(KeyModifiers::CONTROL)
                    && !key.modifiers.contains(KeyModifiers::ALT) =>
            {
                buf.push(c);
            }
            _ => {}
        }
        return;
    }

    // Handle active API key input popup
    let mut submitted_key: Option<String> = None;
    if let Some(ref mut key_buf) = wiz.editing_api_key {
        match key.code {
            KeyCode::Esc if key.kind == KeyEventKind::Press => {
                wiz.editing_api_key = None;
            }
            KeyCode::Enter if key.kind == KeyEventKind::Press => {
                let entered = std::mem::take(key_buf);
                wiz.editing_api_key = None;
                let trimmed = entered.trim();
                if !trimmed.is_empty() {
                    submitted_key = Some(trimmed.to_string());
                }
            }
            KeyCode::Backspace => {
                key_buf.pop();
            }
            KeyCode::Char(c)
                if !key.modifiers.contains(KeyModifiers::CONTROL)
                    && !key.modifiers.contains(KeyModifiers::ALT) =>
            {
                key_buf.push(c);
            }
            _ => {}
        }
        if let Some(k) = submitted_key
            && app.save_inline_api_key(&k, tr)
        {
            *pending_wizard_key = None;
            if let AppMode::Onboarding(ref mut wiz) = app.mode {
                wiz.has_saved_api_key = true;
                wiz.cursor = PREF_ROW_SAVE;
            }
        }
        return;
    }

    let is_press = key.kind == KeyEventKind::Press;

    if is_press && key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char('s') {
        let outcome = wiz.finish(pending_wizard_key.take());
        app.apply_onboarding_outcome(outcome, tr);
        return;
    }

    if wiz.filter_editing
        && matches!(
            wiz.step,
            WizardStep::PositiveTags | WizardStep::NegativeTags
        )
    {
        match key.code {
            KeyCode::Esc if is_press => wiz.clear_filter(),
            KeyCode::Enter if is_press => {
                wiz.filter_editing = false;
            }
            KeyCode::Up => wiz.move_up_filtered(tr),
            KeyCode::Down => wiz.move_down_filtered(tr),
            KeyCode::PageUp => wiz.page_move_filtered(-10, tr),
            KeyCode::PageDown => wiz.page_move_filtered(10, tr),
            KeyCode::Backspace => {
                wiz.filter_query.pop();
                wiz.cursor = 0;
            }
            KeyCode::Char(c)
                if !key.modifiers.contains(KeyModifiers::CONTROL)
                    && !key.modifiers.contains(KeyModifiers::ALT) =>
            {
                wiz.filter_query.push(c);
                wiz.cursor = 0;
            }
            _ => {}
        }
        return;
    }

    match key.code {
        KeyCode::Up | KeyCode::Char('k') => wiz.move_up_filtered(tr),
        KeyCode::Down | KeyCode::Char('j') => wiz.move_down_filtered(tr),
        KeyCode::PageUp => wiz.page_move_filtered(-10, tr),
        KeyCode::PageDown => wiz.page_move_filtered(10, tr),
        KeyCode::Char('/')
            if is_press
                && matches!(
                    wiz.step,
                    WizardStep::PositiveTags | WizardStep::NegativeTags
                ) =>
        {
            wiz.filter_editing = true;
        }
        KeyCode::Esc if is_press => {
            if !wiz.filter_query.is_empty() {
                wiz.clear_filter();
            } else {
                app.mode = AppMode::Browse;
                if app.items.is_empty() && !app.loading_search {
                    app.trigger_search(tr);
                }
            }
        }
        KeyCode::Tab if is_press => wiz.jump_step(true),
        KeyCode::BackTab if is_press => wiz.jump_step(false),
        KeyCode::Char(' ') if is_press => {
            if wiz.step == WizardStep::Preferences && wiz.cursor == PREF_ROW_SAVE {
                let outcome = wiz.finish(pending_wizard_key.take());
                app.apply_onboarding_outcome(outcome, tr);
            } else {
                wiz.toggle_or_cycle_filtered(true, tr);
            }
        }
        KeyCode::Char('+') | KeyCode::Char('i')
            if is_press
                && matches!(
                    wiz.step,
                    WizardStep::PositiveTags | WizardStep::NegativeTags
                ) =>
        {
            wiz.custom_input = Some(String::new());
        }
        KeyCode::Left if is_press => {
            if wiz.step == WizardStep::Preferences {
                wiz.toggle_or_cycle_filtered(false, tr);
            } else {
                wiz.prev_step();
            }
        }
        KeyCode::Right if is_press => {
            if wiz.step == WizardStep::Preferences {
                wiz.toggle_or_cycle_filtered(true, tr);
            } else {
                let _ = wiz.next_step();
            }
        }
        KeyCode::Backspace if is_press => wiz.prev_step(),
        KeyCode::Enter if is_press => {
            if wiz.step == WizardStep::Preferences && wiz.cursor == PREF_ROW_API_KEY {
                wiz.editing_api_key = Some(String::new());
            } else if wiz.next_step() {
                let outcome = wiz.finish(pending_wizard_key.take());
                app.apply_onboarding_outcome(outcome, tr);
            }
        }
        _ => {}
    }
}

fn step_cursor_wrap(cursor: &mut usize, len: usize, forward: bool) {
    if len == 0 {
        *cursor = 0;
    } else if forward {
        *cursor = if *cursor >= len {
            0
        } else {
            (*cursor + 1) % len
        };
    } else if *cursor == 0 || *cursor >= len {
        *cursor = len - 1;
    } else {
        *cursor -= 1;
    }
}

fn step_cursor_clamped(cursor: &mut usize, len: usize, delta: isize) {
    if len == 0 {
        *cursor = 0;
    } else {
        let cur = (*cursor).min(len - 1) as isize;
        *cursor = (cur + delta).clamp(0, (len - 1) as isize) as usize;
    }
}

fn handle_tag_picker_key(app: &mut TuiApp, key: KeyEvent, tr: &I18n) {
    let is_press = key.kind == KeyEventKind::Press;
    let len = match &app.mode {
        AppMode::TagPicker(picker) => {
            tags::build_picker_entries(&picker.query, &app.app_cfg.positive_tags, tr).len()
        }
        _ => return,
    };

    match key.code {
        KeyCode::Esc if is_press => {
            app.mode = AppMode::Browse;
        }
        KeyCode::Enter if is_press => {
            app.confirm_tag_picker(tr);
        }
        KeyCode::Tab if is_press => {
            app.toggle_pin_in_tag_picker(tr);
        }
        KeyCode::Up => {
            if let AppMode::TagPicker(ref mut picker) = app.mode {
                step_cursor_wrap(&mut picker.cursor, len, false);
            }
        }
        KeyCode::Down => {
            if let AppMode::TagPicker(ref mut picker) = app.mode {
                step_cursor_wrap(&mut picker.cursor, len, true);
            }
        }
        KeyCode::PageUp => {
            if let AppMode::TagPicker(ref mut picker) = app.mode {
                step_cursor_clamped(&mut picker.cursor, len, -10);
            }
        }
        KeyCode::PageDown => {
            if let AppMode::TagPicker(ref mut picker) = app.mode {
                step_cursor_clamped(&mut picker.cursor, len, 10);
            }
        }
        KeyCode::Char('p' | 'k') if key.modifiers.contains(KeyModifiers::CONTROL) => {
            if let AppMode::TagPicker(ref mut picker) = app.mode {
                step_cursor_wrap(&mut picker.cursor, len, false);
            }
        }
        KeyCode::Char('n' | 'j') if key.modifiers.contains(KeyModifiers::CONTROL) => {
            if let AppMode::TagPicker(ref mut picker) = app.mode {
                step_cursor_wrap(&mut picker.cursor, len, true);
            }
        }
        KeyCode::Backspace => {
            if let AppMode::TagPicker(ref mut picker) = app.mode {
                picker.query.pop();
                picker.cursor = 0;
            }
        }
        KeyCode::Char(c)
            if !key.modifiers.contains(KeyModifiers::CONTROL)
                && !key.modifiers.contains(KeyModifiers::ALT) =>
        {
            if let AppMode::TagPicker(ref mut picker) = app.mode {
                picker.query.push(c);
                picker.cursor = 0;
            }
        }
        _ => {}
    }
}

fn handle_search_key(app: &mut TuiApp, key: KeyEvent, tr: &I18n) {
    let AppMode::SearchInput(ref mut buf) = app.mode else {
        return;
    };
    match key.code {
        KeyCode::Esc if key.kind == KeyEventKind::Press => {
            app.mode = AppMode::Browse;
        }
        KeyCode::Enter if key.kind == KeyEventKind::Press => {
            let query = std::mem::take(buf);
            app.submit_custom_search(query, tr);
        }
        KeyCode::Backspace => {
            buf.pop();
        }
        KeyCode::Char(c)
            if !key.modifiers.contains(KeyModifiers::CONTROL)
                && !key.modifiers.contains(KeyModifiers::ALT) =>
        {
            buf.push(c);
        }
        _ => {}
    }
}

fn handle_browse_key(app: &mut TuiApp, key: KeyEvent, tr: &I18n) {
    let grid_cols = app.grid_cols as isize;
    let is_press = key.kind == KeyEventKind::Press;

    // Navigation keys support key repeat (holding j/k/arrows in Kitty scrolls smoothly).
    match key.code {
        KeyCode::Down | KeyCode::Char('j') => {
            let delta = if app.view_mode == ViewMode::Grid {
                grid_cols
            } else {
                1
            };
            app.move_selection(delta);
            return;
        }
        KeyCode::Up | KeyCode::Char('k') => {
            let delta = if app.view_mode == ViewMode::Grid {
                -grid_cols
            } else {
                -1
            };
            app.move_selection(delta);
            return;
        }
        KeyCode::PageDown => {
            app.move_selection(5);
            return;
        }
        KeyCode::PageUp => {
            app.move_selection(-5);
            return;
        }
        KeyCode::Right | KeyCode::Char('l') => {
            if app.view_mode == ViewMode::Grid {
                app.move_selection(1);
            } else if is_press {
                app.switch_tab(true, tr);
            }
            return;
        }
        KeyCode::Left | KeyCode::Char('h') => {
            if app.view_mode == ViewMode::Grid {
                app.move_selection(-1);
            } else if is_press {
                app.switch_tab(false, tr);
            }
            return;
        }
        _ => {}
    }

    if !is_press {
        return;
    }

    match key.code {
        KeyCode::Esc if app.view_mode == ViewMode::Fullscreen => app.toggle_fullscreen(),
        KeyCode::Char('q') => app.should_quit = true,
        KeyCode::Char('?') => app.mode = AppMode::Help(0),
        KeyCode::Char('s') => app.open_settings_wizard(),
        KeyCode::Char('t') => app.open_tag_picker(),
        KeyCode::Char('/') => app.mode = AppMode::SearchInput(String::new()),
        KeyCode::Tab => app.switch_tab(true, tr),
        KeyCode::BackTab => app.switch_tab(false, tr),
        KeyCode::Char(c) if ('1'..='9').contains(&c) => {
            let idx = (c as u8 - b'1') as usize;
            app.jump_to_tab(idx, tr);
        }
        KeyCode::Home | KeyCode::Char('g') => app.jump_first(),
        KeyCode::End | KeyCode::Char('G') => app.jump_last(),
        KeyCode::Char('f') | KeyCode::Char(' ') => app.toggle_fullscreen(),
        KeyCode::Char('H') => app.request_hd_preview(tr),
        KeyCode::Char('v') => app.toggle_view_mode(tr),
        KeyCode::Char('n') => app.next_page(tr),
        KeyCode::Char('p') => app.prev_page(tr),
        KeyCode::Char('r') => app.refresh_random(tr),
        KeyCode::Char('S') => app.cycle_sorting(tr),
        KeyCode::Char('R') => app.cycle_top_range(tr),
        KeyCode::Char('C') => app.cycle_categories(tr),
        KeyCode::Char('P') => app.cycle_purity(tr),
        KeyCode::Char('T') => app.toggle_theme_match(tr),
        KeyCode::Char('A') => app.toggle_ai_filter(tr),
        KeyCode::Enter | KeyCode::Char('a') => app.download_or_apply_selected(true, tr),
        KeyCode::Char('d') => app.download_or_apply_selected(false, tr),
        KeyCode::Char('b') => app.block_selected_remote(tr),
        KeyCode::Char('o') => app.open_selected_externally(tr),
        KeyCode::Char('x') => app.prompt_delete_local(),
        KeyCode::Char('u') => app.rollback_previous_wallpaper(tr),
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::WallpaperInfo;

    fn key_evt(code: KeyCode, kind: KeyEventKind) -> KeyEvent {
        let mut ev = KeyEvent::new(code, KeyModifiers::NONE);
        ev.kind = kind;
        ev
    }

    #[test]
    fn browse_key_allows_repeat_for_navigation_but_blocks_repeat_for_actions() {
        let tr = I18n::load(Some("en"));
        let dir = std::env::temp_dir().join(format!("wallhaven-dl-mod-nav-{}", std::process::id()));
        let (mut app, rx) =
            TuiApp::new_for_test(Picker::from_fontsize((8, 16)), false, vec![], vec![], dir);
        app.items = (0..5)
            .map(|i| WallpaperInfo {
                id: format!("id{}", i),
                ..Default::default()
            })
            .collect();
        let mut pending_key = None;

        // Repeat on 'j' must advance selection
        handle_key(
            &mut app,
            key_evt(KeyCode::Char('j'), KeyEventKind::Repeat),
            &mut pending_key,
            &tr,
        );
        assert_eq!(app.selected, 1);

        // Repeat on destructive/action keys must be ignored
        for code in [
            KeyCode::Char('q'),
            KeyCode::Char('b'),
            KeyCode::Char('d'),
            KeyCode::Char('S'),
            KeyCode::Char('P'),
        ] {
            handle_key(
                &mut app,
                key_evt(code, KeyEventKind::Repeat),
                &mut pending_key,
                &tr,
            );
        }
        assert!(!app.should_quit);
        assert_eq!(app.items.len(), 5);
        assert!(rx.try_iter().count() == 0);

        // Press 'f' toggles fullscreen, Esc exits fullscreen
        handle_key(
            &mut app,
            key_evt(KeyCode::Char('f'), KeyEventKind::Press),
            &mut pending_key,
            &tr,
        );
        assert_eq!(app.view_mode, ViewMode::Fullscreen);
        handle_key(
            &mut app,
            key_evt(KeyCode::Esc, KeyEventKind::Press),
            &mut pending_key,
            &tr,
        );
        assert_eq!(app.view_mode, ViewMode::Split);
    }

    #[test]
    fn onboarding_key_tab_jumps_steps_and_allows_backspace_repeat() {
        let tr = I18n::load(Some("en"));
        let dir = std::env::temp_dir().join(format!("wallhaven-dl-mod-wiz-{}", std::process::id()));
        let (mut app, _rx) =
            TuiApp::new_for_test(Picker::from_fontsize((8, 16)), false, vec![], vec![], dir);
        app.open_settings_wizard();
        let mut pending_key = None;

        handle_key(
            &mut app,
            key_evt(KeyCode::Tab, KeyEventKind::Press),
            &mut pending_key,
            &tr,
        );
        assert!(matches!(
            &app.mode,
            AppMode::Onboarding(w) if w.step == WizardStep::NegativeTags
        ));

        handle_key(
            &mut app,
            key_evt(KeyCode::Tab, KeyEventKind::Press),
            &mut pending_key,
            &tr,
        );
        assert!(matches!(
            &app.mode,
            AppMode::Onboarding(w) if w.step == WizardStep::Preferences
        ));

        handle_key(
            &mut app,
            key_evt(KeyCode::Tab, KeyEventKind::Press),
            &mut pending_key,
            &tr,
        );
        assert!(matches!(
            &app.mode,
            AppMode::Onboarding(w) if w.step == WizardStep::PositiveTags
        ));

        // Open custom tag input, type "ab", hold Backspace (Repeat) -> "a"
        handle_key(
            &mut app,
            key_evt(KeyCode::Char('+'), KeyEventKind::Press),
            &mut pending_key,
            &tr,
        );
        handle_key(
            &mut app,
            key_evt(KeyCode::Char('a'), KeyEventKind::Press),
            &mut pending_key,
            &tr,
        );
        handle_key(
            &mut app,
            key_evt(KeyCode::Char('b'), KeyEventKind::Press),
            &mut pending_key,
            &tr,
        );
        handle_key(
            &mut app,
            key_evt(KeyCode::Backspace, KeyEventKind::Repeat),
            &mut pending_key,
            &tr,
        );
        assert!(matches!(
            &app.mode,
            AppMode::Onboarding(w) if w.custom_input.as_deref() == Some("a")
        ));
    }

    #[test]
    fn browse_t_opens_tag_picker_and_filters_and_closes() {
        let tr = I18n::load(Some("en"));
        let dir =
            std::env::temp_dir().join(format!("wallhaven-dl-mod-pick-{}", std::process::id()));
        let (mut app, _rx) =
            TuiApp::new_for_test(Picker::from_fontsize((8, 16)), false, vec![], vec![], dir);
        let mut pending_key = None;

        // Open tag picker with 't'
        handle_key(
            &mut app,
            key_evt(KeyCode::Char('t'), KeyEventKind::Press),
            &mut pending_key,
            &tr,
        );
        assert!(matches!(app.mode, AppMode::TagPicker(_)));

        // Type "women" -> query updates and cursor resets
        for c in ['w', 'o', 'm', 'e', 'n'] {
            handle_key(
                &mut app,
                key_evt(KeyCode::Char(c), KeyEventKind::Press),
                &mut pending_key,
                &tr,
            );
        }
        assert!(matches!(
            &app.mode,
            AppMode::TagPicker(p) if p.query == "women" && p.cursor == 0
        ));

        // Esc closes back to Browse without searching
        handle_key(
            &mut app,
            key_evt(KeyCode::Esc, KeyEventKind::Press),
            &mut pending_key,
            &tr,
        );
        assert!(matches!(app.mode, AppMode::Browse));

        // Re-open, type "women", press Enter -> opens CustomSearch("women")
        handle_key(
            &mut app,
            key_evt(KeyCode::Char('t'), KeyEventKind::Press),
            &mut pending_key,
            &tr,
        );
        for c in ['w', 'o', 'm', 'e', 'n'] {
            handle_key(
                &mut app,
                key_evt(KeyCode::Char(c), KeyEventKind::Press),
                &mut pending_key,
                &tr,
            );
        }
        handle_key(
            &mut app,
            key_evt(KeyCode::Enter, KeyEventKind::Press),
            &mut pending_key,
            &tr,
        );
        assert!(matches!(app.mode, AppMode::Browse));
        assert_eq!(
            app.tabs[app.active_tab],
            crate::tui::app::TabKind::CustomSearch("women".to_string())
        );
    }

    #[test]
    fn onboarding_slash_filter_edits_locks_toggles_and_double_esc_exits() {
        let tr = I18n::load(Some("en"));
        let dir =
            std::env::temp_dir().join(format!("wallhaven-dl-mod-wizflt-{}", std::process::id()));
        let (mut app, _rx) =
            TuiApp::new_for_test(Picker::from_fontsize((8, 16)), false, vec![], vec![], dir);
        app.open_settings_wizard();
        let mut pending_key = None;

        // '/' enters filter_editing
        handle_key(
            &mut app,
            key_evt(KeyCode::Char('/'), KeyEventKind::Press),
            &mut pending_key,
            &tr,
        );
        assert!(matches!(
            &app.mode,
            AppMode::Onboarding(w) if w.filter_editing
        ));

        // Typing 'j', 'k', 's', 'a' goes to filter_query, not navigation
        for c in ['j', 'd', 'm'] {
            handle_key(
                &mut app,
                key_evt(KeyCode::Char(c), KeyEventKind::Press),
                &mut pending_key,
                &tr,
            );
        }
        assert!(matches!(
            &app.mode,
            AppMode::Onboarding(w) if w.filter_query == "jdm" && w.filter_editing
        ));

        // Enter locks filter so Space toggles the filtered item ("jdm")
        handle_key(
            &mut app,
            key_evt(KeyCode::Enter, KeyEventKind::Press),
            &mut pending_key,
            &tr,
        );
        assert!(matches!(
            &app.mode,
            AppMode::Onboarding(w) if !w.filter_editing && w.filter_query == "jdm"
        ));
        handle_key(
            &mut app,
            key_evt(KeyCode::Char(' '), KeyEventKind::Press),
            &mut pending_key,
            &tr,
        );
        assert!(matches!(
            &app.mode,
            AppMode::Onboarding(w) if w.positive_options.iter().any(|o| o.tag == "jdm" && o.selected)
        ));

        // First Esc clears active filter while remaining in wizard
        handle_key(
            &mut app,
            key_evt(KeyCode::Esc, KeyEventKind::Press),
            &mut pending_key,
            &tr,
        );
        assert!(matches!(
            &app.mode,
            AppMode::Onboarding(w) if w.filter_query.is_empty() && !w.filter_editing
        ));

        // Second Esc exits wizard back to Browse
        handle_key(
            &mut app,
            key_evt(KeyCode::Esc, KeyEventKind::Press),
            &mut pending_key,
            &tr,
        );
        assert!(matches!(app.mode, AppMode::Browse));
    }

    #[test]
    fn step_cursor_wrap_and_clamped_handle_empty_and_nonempty_lists() {
        // Empty list always resets to 0
        let mut cursor = 5;
        step_cursor_wrap(&mut cursor, 0, true);
        assert_eq!(cursor, 0);
        cursor = 3;
        step_cursor_wrap(&mut cursor, 0, false);
        assert_eq!(cursor, 0);
        cursor = 4;
        step_cursor_clamped(&mut cursor, 0, 10);
        assert_eq!(cursor, 0);
        cursor = 4;
        step_cursor_clamped(&mut cursor, 0, -10);
        assert_eq!(cursor, 0);

        // Non-empty wrap forward & backward (including out-of-bounds recovery)
        cursor = 0;
        step_cursor_wrap(&mut cursor, 3, false);
        assert_eq!(cursor, 2);
        step_cursor_wrap(&mut cursor, 3, true);
        assert_eq!(cursor, 0);
        step_cursor_wrap(&mut cursor, 3, true);
        assert_eq!(cursor, 1);
        cursor = 99;
        step_cursor_wrap(&mut cursor, 3, true);
        assert_eq!(cursor, 0);
        cursor = 99;
        step_cursor_wrap(&mut cursor, 3, false);
        assert_eq!(cursor, 2);

        // Non-empty clamped delta (including out-of-bounds start)
        cursor = 1;
        step_cursor_clamped(&mut cursor, 5, 10);
        assert_eq!(cursor, 4);
        step_cursor_clamped(&mut cursor, 5, -10);
        assert_eq!(cursor, 0);
        cursor = 99;
        step_cursor_clamped(&mut cursor, 5, -2);
        assert_eq!(cursor, 2);
    }

    #[test]
    fn help_modal_scrolls_and_closes() {
        let tr = I18n::load(Some("en"));
        let dir =
            std::env::temp_dir().join(format!("wallhaven-dl-mod-help-{}", std::process::id()));
        let (mut app, _rx) =
            TuiApp::new_for_test(Picker::from_fontsize((8, 16)), false, vec![], vec![], dir);
        let mut pending_key = None;

        handle_key(
            &mut app,
            key_evt(KeyCode::Char('?'), KeyEventKind::Press),
            &mut pending_key,
            &tr,
        );
        assert!(matches!(app.mode, AppMode::Help(0)));

        handle_key(
            &mut app,
            key_evt(KeyCode::Char('j'), KeyEventKind::Press),
            &mut pending_key,
            &tr,
        );
        assert!(matches!(app.mode, AppMode::Help(1)));

        handle_key(
            &mut app,
            key_evt(KeyCode::PageDown, KeyEventKind::Press),
            &mut pending_key,
            &tr,
        );
        assert!(matches!(app.mode, AppMode::Help(6)));

        handle_key(
            &mut app,
            key_evt(KeyCode::Char('k'), KeyEventKind::Repeat),
            &mut pending_key,
            &tr,
        );
        assert!(matches!(app.mode, AppMode::Help(5)));

        handle_key(
            &mut app,
            key_evt(KeyCode::PageUp, KeyEventKind::Press),
            &mut pending_key,
            &tr,
        );
        assert!(matches!(app.mode, AppMode::Help(0)));

        handle_key(
            &mut app,
            key_evt(KeyCode::Esc, KeyEventKind::Press),
            &mut pending_key,
            &tr,
        );
        assert!(matches!(app.mode, AppMode::Browse));
    }

    #[test]
    fn text_inputs_ignore_ctrl_and_alt_modified_chars() {
        let tr = I18n::load(Some("en"));
        let dir =
            std::env::temp_dir().join(format!("wallhaven-dl-mod-mods-{}", std::process::id()));
        let (mut app, _rx) =
            TuiApp::new_for_test(Picker::from_fontsize((8, 16)), false, vec![], vec![], dir);
        let mut pending_key = None;

        // SearchInput ignores Ctrl/Alt chars
        app.mode = AppMode::SearchInput(String::new());
        handle_key(
            &mut app,
            KeyEvent::new(KeyCode::Char('a'), KeyModifiers::CONTROL),
            &mut pending_key,
            &tr,
        );
        handle_key(
            &mut app,
            KeyEvent::new(KeyCode::Char('b'), KeyModifiers::ALT),
            &mut pending_key,
            &tr,
        );
        handle_key(
            &mut app,
            key_evt(KeyCode::Char('x'), KeyEventKind::Press),
            &mut pending_key,
            &tr,
        );
        assert!(matches!(&app.mode, AppMode::SearchInput(s) if s == "x"));

        // Onboarding custom_input & editing_api_key ignore Ctrl/Alt chars
        app.open_settings_wizard();
        if let AppMode::Onboarding(ref mut wiz) = app.mode {
            wiz.custom_input = Some(String::new());
        }
        handle_key(
            &mut app,
            KeyEvent::new(KeyCode::Char('u'), KeyModifiers::CONTROL),
            &mut pending_key,
            &tr,
        );
        handle_key(
            &mut app,
            KeyEvent::new(KeyCode::Char('v'), KeyModifiers::ALT),
            &mut pending_key,
            &tr,
        );
        assert!(matches!(
            &app.mode,
            AppMode::Onboarding(w) if w.custom_input.as_deref() == Some("")
        ));

        if let AppMode::Onboarding(ref mut wiz) = app.mode {
            wiz.custom_input = None;
            wiz.editing_api_key = Some(String::new());
        }
        handle_key(
            &mut app,
            KeyEvent::new(KeyCode::Char('v'), KeyModifiers::CONTROL),
            &mut pending_key,
            &tr,
        );
        handle_key(
            &mut app,
            KeyEvent::new(KeyCode::Char('x'), KeyModifiers::ALT),
            &mut pending_key,
            &tr,
        );
        assert!(matches!(
            &app.mode,
            AppMode::Onboarding(w) if w.editing_api_key.as_deref() == Some("")
        ));
    }
}
