mod app;
mod beads;
mod models;
mod ui;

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

use app::{App, AppEvent, Focus, ViewMode};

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

    let _guard = TerminalGuard;
    let mut terminal = TerminalGuard::setup()?;

    let tick_rate = Duration::from_millis(100);

    loop {
        terminal.draw(|frame| ui::render(frame, &app))?;

        // Process any pending async events (non-blocking drain)
        while let Ok(event) = app.rx.try_recv() {
            app.handle_event(event);
        }

        // Handle crossterm input with a short poll timeout
        if event::poll(tick_rate)? {
            if let Event::Key(key) = event::read()? {
                if key.kind != KeyEventKind::Press {
                    continue;
                }

                if app.adding_comment {
                    match key.code {
                        KeyCode::Esc => {
                            app.adding_comment = false;
                            app.comment_input.clear();
                            app.comment_error = None;
                        }
                        KeyCode::Enter if key.modifiers.contains(KeyModifiers::CONTROL) => {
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
                } else {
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
                                        if app.view_mode == ViewMode::Comments {
                                            app.fetch_comments(id);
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
                                        if app.view_mode == ViewMode::Comments {
                                            app.fetch_comments(id);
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
                                if app.view_mode == ViewMode::Comments {
                                    app.fetch_comments(id);
                                }
                            }
                        }
                        KeyCode::Char('G') => {
                            app.jump_bottom();
                            if let Some(task) = app.selected_task() {
                                let id = task.id.clone();
                                app.fetch_detail(id.clone());
                                if app.view_mode == ViewMode::Comments {
                                    app.fetch_comments(id);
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
                            app.search.clear();
                            app.selected_idx = 0;
                            app.detail = None;
                            app.message = None;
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
