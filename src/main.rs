mod app;
mod beads;
mod config;
mod critical_path;
mod impact;
mod models;
mod ui;
mod velocity;

use std::io;
use std::time::Duration;

use anyhow::Result;
use crossterm::{
    event::{self, Event, KeyCode, KeyEventKind, KeyModifiers},
    execute,
    terminal::{disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen},
};
use ratatui::{backend::CrosstermBackend, Terminal};
use tokio::sync::mpsc;
use tokio::time;

use app::{App, AppEvent, AppMode, CreateField, EditField, Focus, PendingAction, ViewMode};

struct TerminalGuard;

impl TerminalGuard {
    fn setup() -> Result<Terminal<CrosstermBackend<io::Stdout>>> {
        enable_raw_mode()?;
        let mut stdout = io::stdout();
        execute!(stdout, EnterAlternateScreen)?;
        let backend = CrosstermBackend::new(io::stdout());
        let terminal = Terminal::new(backend)?;
        Ok(terminal)
    }
}

impl Drop for TerminalGuard {
    fn drop(&mut self) {
        let _ = disable_raw_mode();
        let _ = execute!(io::stdout(), LeaveAlternateScreen);
    }
}

#[tokio::main]
async fn main() -> Result<()> {
    let (tx, rx) = mpsc::channel::<AppEvent>(64);

    let mut app = App::new(tx.clone(), rx);

    // Initial data fetch
    app.trigger_refresh();

    // Fetch all labels for autocomplete
    app.fetch_all_labels();

    // Fetch current user for my-tasks filter
    {
        let tx = app.tx.clone();
        tokio::spawn(async move {
            if let Ok(user) = crate::beads::get_current_user().await {
                let _ = tx.send(AppEvent::UserLoaded(user)).await;
            }
        });
    }

    // Load saved presets from config file
    {
        let tx = app.tx.clone();
        tokio::spawn(async move {
            let presets = crate::config::load_presets().await;
            if !presets.is_empty() {
                let _ = tx.send(AppEvent::PresetsLoaded(presets)).await;
            }
        });
    }

    let _guard = TerminalGuard;
    let mut terminal = TerminalGuard::setup()?;

    let tick_rate = Duration::from_millis(100);

    loop {
        terminal.draw(|frame| ui::render(frame, &app))?;

        // Process any pending async events (non-blocking drain)
        while let Ok(event) = app.rx.try_recv() {
            app.handle_event(event);
        }

        // Auto-clear stale action messages
        app.tick_action_message();

        // Handle crossterm input with a short poll timeout
        if event::poll(tick_rate)? {
            if let Event::Key(key) = event::read()? {
                if key.kind != KeyEventKind::Press {
                    continue;
                }

                let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);

                if app.adding_comment {
                    match key.code {
                        KeyCode::Esc => {
                            app.adding_comment = false;
                            app.comment_input.clear();
                            app.comment_error = None;
                        }
                        KeyCode::Enter if ctrl => {
                            let body = app.comment_input.trim().to_string();
                            if body.is_empty() {
                                app.comment_error = Some("Comment cannot be empty".to_string());
                            } else if let Some(task) = app.selected_task() {
                                let id = task.id.clone();
                                let tx = app.tx.clone();
                                tokio::spawn(async move {
                                    match crate::beads::add_comment(&id, &body).await {
                                        Ok(()) => {
                                            let _ = tx.send(AppEvent::CommentAdded(id)).await;
                                        }
                                        Err(e) => {
                                            let _ = tx.send(AppEvent::CommentFailed(e.to_string())).await;
                                        }
                                    }
                                });
                            }
                        }
                        KeyCode::Enter => {
                            app.comment_input.push('\n');
                        }
                        KeyCode::Backspace => {
                            app.comment_input.pop();
                            app.comment_error = None;
                        }
                        KeyCode::Char(c) => {
                            app.comment_input.push(c);
                            app.comment_error = None;
                        }
                        _ => {}
                    }
                } else if app.label_input.is_some() {
                    // Label input mode (add / remove-select / filter)
                    match key.code {
                        KeyCode::Esc => {
                            app.label_input_cancel();
                        }
                        KeyCode::Enter => {
                            app.label_input_submit();
                        }
                        KeyCode::Up | KeyCode::Char('k') => {
                            app.label_input_move_up();
                        }
                        KeyCode::Down | KeyCode::Char('j') => {
                            app.label_input_move_down();
                        }
                        KeyCode::Tab => {
                            app.label_input_tab_complete();
                        }
                        KeyCode::Backspace => {
                            app.label_input_backspace();
                        }
                        KeyCode::Char(c) if !ctrl => {
                            app.label_input_type(c);
                        }
                        _ => {}
                    }
                } else if app.mode == AppMode::Creating {
                    match key.code {
                        KeyCode::Esc => {
                            app.close_create_modal();
                        }
                        KeyCode::Tab => {
                            if let Some(ref mut form) = app.create_form {
                                let next = form.focused_field.next();
                                form.focused_field = next;
                            }
                        }
                        KeyCode::BackTab => {
                            if let Some(ref mut form) = app.create_form {
                                let prev = form.focused_field.prev();
                                form.focused_field = prev;
                            }
                        }
                        KeyCode::Enter if ctrl => {
                            app.submit_create_form();
                        }
                        KeyCode::Char('s') if ctrl => {
                            app.submit_create_form();
                        }
                        KeyCode::Enter => {
                            let is_desc = app
                                .create_form
                                .as_ref()
                                .map_or(false, |f| f.focused_field == CreateField::Description);
                            if is_desc {
                                if let Some(ref mut form) = app.create_form {
                                    form.insert_char_at_focused('\n');
                                }
                            } else {
                                app.submit_create_form();
                            }
                        }
                        KeyCode::Left => {
                            if let Some(ref mut form) = app.create_form {
                                match form.focused_field {
                                    CreateField::IssueType => form.cycle_type_prev(),
                                    CreateField::Priority => form.cycle_priority_prev(),
                                    _ => form.move_cursor_left_focused(),
                                }
                            }
                        }
                        KeyCode::Right => {
                            if let Some(ref mut form) = app.create_form {
                                match form.focused_field {
                                    CreateField::IssueType => form.cycle_type_next(),
                                    CreateField::Priority => form.cycle_priority_next(),
                                    _ => form.move_cursor_right_focused(),
                                }
                            }
                        }
                        KeyCode::Char('h') if !ctrl => {
                            if let Some(ref mut form) = app.create_form {
                                match form.focused_field {
                                    CreateField::IssueType => form.cycle_type_prev(),
                                    CreateField::Priority => form.cycle_priority_prev(),
                                    _ => form.insert_char_at_focused('h'),
                                }
                            }
                        }
                        KeyCode::Char('l') if !ctrl => {
                            if let Some(ref mut form) = app.create_form {
                                match form.focused_field {
                                    CreateField::IssueType => form.cycle_type_next(),
                                    CreateField::Priority => form.cycle_priority_next(),
                                    _ => form.insert_char_at_focused('l'),
                                }
                            }
                        }
                        KeyCode::Home => {
                            if let Some(ref mut form) = app.create_form {
                                form.move_cursor_home_focused();
                            }
                        }
                        KeyCode::End => {
                            if let Some(ref mut form) = app.create_form {
                                form.move_cursor_end_focused();
                            }
                        }
                        KeyCode::Backspace => {
                            if let Some(ref mut form) = app.create_form {
                                form.delete_char_before_focused();
                            }
                        }
                        KeyCode::Char(c) if !ctrl => {
                            if let Some(ref mut form) = app.create_form {
                                form.insert_char_at_focused(c);
                            }
                        }
                        _ => {}
                    }
                } else if app.mode == AppMode::Editing {
                    match key.code {
                        KeyCode::Esc => {
                            app.close_edit_modal();
                        }
                        KeyCode::Tab => {
                            if let Some(ref mut form) = app.edit_form {
                                let next = form.focused_field.next();
                                form.focused_field = next;
                            }
                        }
                        KeyCode::BackTab => {
                            if let Some(ref mut form) = app.edit_form {
                                let prev = form.focused_field.prev();
                                form.focused_field = prev;
                            }
                        }
                        KeyCode::Enter if ctrl => {
                            app.submit_edit_form();
                        }
                        KeyCode::Char('s') if ctrl => {
                            app.submit_edit_form();
                        }
                        KeyCode::Enter => {
                            let is_desc = app
                                .edit_form
                                .as_ref()
                                .map_or(false, |f| f.focused_field == EditField::Description);
                            if is_desc {
                                if let Some(ref mut form) = app.edit_form {
                                    form.insert_char_at_focused('\n');
                                }
                            } else {
                                app.submit_edit_form();
                            }
                        }
                        KeyCode::Left => {
                            if let Some(ref mut form) = app.edit_form {
                                match form.focused_field {
                                    EditField::IssueType => form.cycle_type_prev(),
                                    EditField::Priority => form.cycle_priority_prev(),
                                    EditField::Status => form.cycle_status_prev(),
                                    _ => form.move_cursor_left_focused(),
                                }
                            }
                        }
                        KeyCode::Right => {
                            if let Some(ref mut form) = app.edit_form {
                                match form.focused_field {
                                    EditField::IssueType => form.cycle_type_next(),
                                    EditField::Priority => form.cycle_priority_next(),
                                    EditField::Status => form.cycle_status_next(),
                                    _ => form.move_cursor_right_focused(),
                                }
                            }
                        }
                        KeyCode::Char('h') if !ctrl => {
                            if let Some(ref mut form) = app.edit_form {
                                match form.focused_field {
                                    EditField::IssueType => form.cycle_type_prev(),
                                    EditField::Priority => form.cycle_priority_prev(),
                                    EditField::Status => form.cycle_status_prev(),
                                    _ => form.insert_char_at_focused('h'),
                                }
                            }
                        }
                        KeyCode::Char('l') if !ctrl => {
                            if let Some(ref mut form) = app.edit_form {
                                match form.focused_field {
                                    EditField::IssueType => form.cycle_type_next(),
                                    EditField::Priority => form.cycle_priority_next(),
                                    EditField::Status => form.cycle_status_next(),
                                    _ => form.insert_char_at_focused('l'),
                                }
                            }
                        }
                        KeyCode::Home => {
                            if let Some(ref mut form) = app.edit_form {
                                form.move_cursor_home_focused();
                            }
                        }
                        KeyCode::End => {
                            if let Some(ref mut form) = app.edit_form {
                                form.move_cursor_end_focused();
                            }
                        }
                        KeyCode::Backspace => {
                            if let Some(ref mut form) = app.edit_form {
                                form.delete_char_before_focused();
                            }
                        }
                        KeyCode::Char(c) if !ctrl => {
                            if let Some(ref mut form) = app.edit_form {
                                form.insert_char_at_focused(c);
                            }
                        }
                        _ => {}
                    }
                } else if app.pending_action.is_some() {
                    // Confirmation / reason-input mode
                    match &app.pending_action {
                        Some(PendingAction::CloseWithReason(_, _)) => match key.code {
                            KeyCode::Enter => app.confirm_action(),
                            KeyCode::Esc => app.cancel_action(),
                            KeyCode::Backspace => app.reason_backspace(),
                            KeyCode::Char(c) => app.reason_push(c),
                            _ => {}
                        },
                        Some(_) => match key.code {
                            KeyCode::Char('y') => app.confirm_action(),
                            KeyCode::Char('n') | KeyCode::Esc => app.cancel_action(),
                            KeyCode::Char('r') => {
                                if matches!(app.pending_action, Some(PendingAction::Close(_))) {
                                    app.start_reason_input();
                                }
                            }
                            _ => {}
                        },
                        None => {}
                    }
                } else if app.search_mode {
                    match key.code {
                        KeyCode::Esc => {
                            app.search_mode = false;
                            app.search.clear();
                            app.selected_idx = 0;
                            app.detail = None;
                        }
                        KeyCode::Enter => {
                            app.search_mode = false;
                        }
                        KeyCode::Backspace => {
                            app.search.pop();
                            app.selected_idx = 0;
                            app.detail = None;
                        }
                        KeyCode::Char(c) => {
                            app.search.push(c);
                            app.selected_idx = 0;
                            app.detail = None;
                        }
                        _ => {}
                    }
                } else if app.preset_input.is_some() {
                    // Preset name input / overwrite confirm
                    let overwrite = app.preset_input.as_ref().map_or(false, |pi| pi.overwrite_confirm);
                    if overwrite {
                        match key.code {
                            KeyCode::Char('y') => {
                                app.confirm_preset_overwrite();
                            }
                            KeyCode::Char('n') | KeyCode::Esc => {
                                app.preset_input = None;
                            }
                            _ => {}
                        }
                    } else {
                        match key.code {
                            KeyCode::Esc => {
                                app.preset_input = None;
                            }
                            KeyCode::Enter => {
                                app.try_save_preset_input();
                            }
                            KeyCode::Backspace => {
                                if let Some(ref mut pi) = app.preset_input {
                                    pi.name.pop();
                                }
                            }
                            KeyCode::Char(c) => {
                                if let Some(ref mut pi) = app.preset_input {
                                    pi.name.push(c);
                                }
                            }
                            _ => {}
                        }
                    }
                } else if app.show_preset_picker {
                    match key.code {
                        KeyCode::Esc => {
                            app.close_preset_picker();
                        }
                        KeyCode::Enter => {
                            let idx = app.preset_picker_idx;
                            app.apply_preset(idx);
                            app.close_preset_picker();
                        }
                        KeyCode::Char('j') | KeyCode::Down => {
                            if app.preset_picker_idx + 1 < app.presets.len() {
                                app.preset_picker_idx += 1;
                            }
                        }
                        KeyCode::Char('k') | KeyCode::Up => {
                            if app.preset_picker_idx > 0 {
                                app.preset_picker_idx -= 1;
                            }
                        }
                        KeyCode::Char('d') => {
                            let idx = app.preset_picker_idx;
                            app.delete_preset(idx);
                        }
                        _ => {}
                    }
                } else if app.show_triage_nudge {
                    // Triage nudge overlay keys (ramiel-pjd.2)
                    match key.code {
                        KeyCode::Char('c') => {
                            // Close the stale task
                            app.show_triage_nudge = false;
                            app.initiate_action(PendingAction::Close);
                        }
                        KeyCode::Char('d') => {
                            // Defer: update status to deferred
                            if let Some(task) = app.selected_task() {
                                let id = task.id.clone();
                                let tx = app.tx.clone();
                                app.show_triage_nudge = false;
                                tokio::spawn(async move {
                                    let params = crate::models::UpdateParams {
                                        status: Some("deferred".to_string()),
                                        ..Default::default()
                                    };
                                    match crate::beads::update_task(&id, &params).await {
                                        Ok(_) => {
                                            let _ = tx.send(AppEvent::ActionCompleted(
                                                format!("✓ Deferred {}", id), true,
                                            )).await;
                                        }
                                        Err(e) => {
                                            let _ = tx.send(AppEvent::ActionCompleted(
                                                format!("✗ {}", e), false,
                                            )).await;
                                        }
                                    }
                                });
                            }
                        }
                        KeyCode::Char('r') => {
                            // Reassign: open edit modal to change assignee
                            app.show_triage_nudge = false;
                            if app.detail.is_some() {
                                app.open_edit_modal();
                            }
                        }
                        KeyCode::Esc => {
                            app.dismiss_triage_nudge();
                        }
                        _ => {
                            // Any other key dismisses nudge and falls through
                            app.dismiss_triage_nudge();
                        }
                    }
                } else {
                    // Normal browsing mode
                    match key.code {
                        KeyCode::Char('q') | KeyCode::Char('Q') => {
                            break;
                        }
                        KeyCode::Char('j') | KeyCode::Down => {
                            if app.focus == Focus::Right {
                                app.scroll_detail_down();
                            } else {
                                let prev = app.selected_idx;
                                app.move_down();
                                if app.selected_idx != prev {
                                    if let Some(task) = app.selected_task() {
                                        let id = task.id.clone();
                                        app.fetch_detail(id.clone());
                                        match app.view_mode {
                                            ViewMode::Comments => app.fetch_comments(id),
                                            ViewMode::Timeline => app.fetch_timeline(id),
                                            _ => {}
                                        }
                                    }
                                }
                            }
                        }
                        KeyCode::Char('k') | KeyCode::Up => {
                            if app.focus == Focus::Right {
                                app.scroll_detail_up();
                            } else {
                                let prev = app.selected_idx;
                                app.move_up();
                                if app.selected_idx != prev {
                                    if let Some(task) = app.selected_task() {
                                        let id = task.id.clone();
                                        app.fetch_detail(id.clone());
                                        match app.view_mode {
                                            ViewMode::Comments => app.fetch_comments(id),
                                            ViewMode::Timeline => app.fetch_timeline(id),
                                            _ => {}
                                        }
                                    }
                                }
                            }
                        }
                        KeyCode::Char('g') => {
                            app.jump_top();
                            if let Some(task) = app.selected_task() {
                                let id = task.id.clone();
                                app.fetch_detail(id.clone());
                                match app.view_mode {
                                    ViewMode::Comments => app.fetch_comments(id),
                                    ViewMode::Timeline => app.fetch_timeline(id),
                                    _ => {}
                                }
                            }
                        }
                        KeyCode::Char('G') => {
                            app.jump_bottom();
                            if let Some(task) = app.selected_task() {
                                let id = task.id.clone();
                                app.fetch_detail(id.clone());
                                match app.view_mode {
                                    ViewMode::Comments => app.fetch_comments(id),
                                    ViewMode::Timeline => app.fetch_timeline(id),
                                    _ => {}
                                }
                            }
                        }
                        KeyCode::Tab => {
                            app.focus = match app.focus {
                                Focus::List => Focus::Right,
                                Focus::Right => Focus::List,
                            };
                        }
                        KeyCode::Char('v') => {
                            app.toggle_view();
                        }
                        KeyCode::Char('V') => {
                            app.toggle_velocity();
                        }
                        KeyCode::Char('C') => {
                            app.message = None;
                            app.toggle_comments();
                        }
                        KeyCode::Char('a') => {
                            if app.view_mode == ViewMode::Comments {
                                app.adding_comment = true;
                                app.comment_input.clear();
                                app.comment_error = None;
                            }
                        }
                        KeyCode::Char('R') => {
                            app.status_message = None;
                            app.trigger_refresh();
                        }
                        KeyCode::Char(' ') => {
                            if app.focus == Focus::List {
                                app.toggle_expand();
                            }
                        }
                        KeyCode::Char('f') => {
                            app.cycle_filter();
                        }
                        KeyCode::Char('/') => {
                            app.search_mode = true;
                            app.search.clear();
                        }
                        KeyCode::Esc => {
                            if !app.search.is_empty() {
                                app.search.clear();
                                app.selected_idx = 0;
                                app.detail = None;
                            } else {
                                app.reset_filters();
                            }
                            app.message = None;
                        }
                        KeyCode::Char('e') => {
                            if app.detail.is_some() {
                                app.open_edit_modal();
                            }
                        }
                        KeyCode::Char('n') => {
                            app.open_create_modal();
                        }
                        KeyCode::Char('N') => {
                            app.open_create_modal_with_parent();
                        }
                        // Lifecycle actions
                        KeyCode::Char('c') => {
                            app.initiate_action(PendingAction::Claim);
                        }
                        KeyCode::Char('x') => {
                            app.initiate_action(PendingAction::Close);
                        }
                        KeyCode::Char('o') => {
                            app.initiate_action(PendingAction::Reopen);
                        }
                        // Label management
                        KeyCode::Char('L') => {
                            app.open_label_add();
                        }
                        KeyCode::Char('l') if ctrl => {
                            app.open_label_remove();
                        }
                        KeyCode::Char('#') => {
                            app.open_label_filter();
                        }
                        // Filter/sort controls
                        KeyCode::Char('i') => {
                            app.sort_field = app::SortField::Impact;
                            app.sort_ascending = false;
                            app.recompute_visible();
                        }
                        KeyCode::Char('s') => {
                            app.cycle_sort();
                        }
                        KeyCode::Char('S') => {
                            app.reverse_sort();
                        }
                        KeyCode::Char('p') => {
                            app.cycle_priority_filter();
                        }
                        KeyCode::Char('t') => {
                            app.cycle_type_filter();
                        }
                        KeyCode::Char('@') => {
                            app.toggle_my_tasks();
                        }
                        KeyCode::Char('!') => {
                            app.toggle_overdue();
                        }
                        // Preset controls (bdview-cb9)
                        KeyCode::Char('W') => {
                            app.start_preset_input();
                        }
                        KeyCode::Char('P') => {
                            app.open_preset_picker();
                        }
                        KeyCode::Char('0') => {
                            app.reset_filters();
                        }
                        KeyCode::Char(c) if ('1'..='9').contains(&c) => {
                            let idx = (c as u8 - b'1') as usize;
                            app.apply_preset(idx);
                        }
                        _ => {}
                    }
                }
            }
        } else {
            time::sleep(Duration::from_millis(10)).await;
        }
    }

    Ok(())
}
