pub mod app;
pub mod onboarding;
pub mod render;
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
        AppMode::Help => {
            if key.kind != KeyEventKind::Press {
                return;
            }
            match key.code {
                KeyCode::Esc | KeyCode::Char('?') | KeyCode::Char('q') | KeyCode::Enter => {
                    app.mode = AppMode::Browse;
                }
                _ => {}
            }
        }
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
            KeyCode::Char(c) => {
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
                if !entered.trim().is_empty() {
                    submitted_key = Some(entered.trim().to_string());
                    wiz.has_saved_api_key = true;
                    wiz.cursor = PREF_ROW_SAVE;
                }
            }
            KeyCode::Backspace => {
                key_buf.pop();
            }
            KeyCode::Char(c) => {
                key_buf.push(c);
            }
            _ => {}
        }
        if let Some(k) = submitted_key
            && app.save_inline_api_key(&k, tr)
        {
            *pending_wizard_key = None;
        }
        return;
    }

    let is_press = key.kind == KeyEventKind::Press;

    if is_press && key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char('s') {
        let outcome = wiz.finish(pending_wizard_key.take());
        app.apply_onboarding_outcome(outcome, tr);
        return;
    }

    match key.code {
        KeyCode::Up | KeyCode::Char('k') => wiz.move_up(),
        KeyCode::Down | KeyCode::Char('j') => wiz.move_down(),
        KeyCode::Esc if is_press => {
            app.mode = AppMode::Browse;
            if app.items.is_empty() && !app.loading_search {
                app.trigger_search(tr);
            }
        }
        KeyCode::Tab if is_press => wiz.jump_step(true),
        KeyCode::BackTab if is_press => wiz.jump_step(false),
        KeyCode::Char(' ') if is_press => {
            if wiz.step == WizardStep::Preferences && wiz.cursor == PREF_ROW_SAVE {
                let outcome = wiz.finish(pending_wizard_key.take());
                app.apply_onboarding_outcome(outcome, tr);
            } else {
                wiz.toggle_or_cycle(true);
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
                wiz.toggle_or_cycle(false);
            } else {
                wiz.prev_step();
            }
        }
        KeyCode::Right if is_press => {
            if wiz.step == WizardStep::Preferences {
                wiz.toggle_or_cycle(true);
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
        KeyCode::Char(c) => {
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
        KeyCode::Char('?') => app.mode = AppMode::Help,
        KeyCode::Char('s') => app.open_settings_wizard(),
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
