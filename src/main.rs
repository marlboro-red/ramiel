mod app;
mod beads;
mod models;
mod ui;

use std::io;
use std::time::Duration;

use anyhow::Result;
use crossterm::{
    event::{self, Event, KeyCode, KeyEventKind},
    execute,
    terminal::{disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen},
};
use ratatui::{backend::CrosstermBackend, Terminal};
use tokio::sync::mpsc;
use tokio::time;

use app::{App, AppEvent, Focus};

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

                if app.search_mode {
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
                                        app.fetch_detail(id);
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
                                        app.fetch_detail(id);
                                    }
                                }
                            }
                        }
                        KeyCode::Char('g') => {
                            app.jump_top();
                            if let Some(task) = app.selected_task() {
                                let id = task.id.clone();
                                app.fetch_detail(id);
                            }
                        }
                        KeyCode::Char('G') => {
                            app.jump_bottom();
                            if let Some(task) = app.selected_task() {
                                let id = task.id.clone();
                                app.fetch_detail(id);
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
