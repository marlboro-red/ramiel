pub mod comments;
pub mod create_modal;
pub mod detail;
pub mod edit_modal;
pub mod graph;
pub mod header;
pub mod label_popup;
pub mod preset_picker;
pub mod status_bar;
pub mod task_list;
pub mod theme;
pub mod timeline;
pub mod velocity;

use ratatui::{
    layout::{Constraint, Direction, Layout},
    Frame,
};

use crate::app::{App, AppMode, ViewMode};

pub fn render(frame: &mut Frame, app: &App) {
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(2), // header (content + bottom border)
            Constraint::Min(0),    // main panels
            Constraint::Length(2), // status bar (top border + content)
        ])
        .split(frame.area());

    let panels = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([
            Constraint::Percentage(35), // task list
            Constraint::Percentage(65), // detail / graph
        ])
        .split(chunks[1]);

    header::render(frame, chunks[0], app);
    task_list::render(frame, panels[0], app);

    match app.view_mode {
        ViewMode::Detail => detail::render(frame, panels[1], app),
        ViewMode::Graph => graph::render(frame, panels[1], app),
        ViewMode::Comments => comments::render(frame, panels[1], app),
        ViewMode::Timeline => timeline::render(frame, panels[1], app),
        ViewMode::Velocity => velocity::render(frame, panels[1], app),
    }

    status_bar::render(frame, chunks[2], app);

    // Render create modal on top of everything when in Creating mode
    if app.mode == AppMode::Creating {
        create_modal::render(frame, app);
    }

    // Render label popup (autocomplete / selector) when label input is active
    if app.label_input.is_some() {
        label_popup::render(frame, app);
    }

    // Render preset picker overlay
    if app.show_preset_picker {
        preset_picker::render(frame, app);
    }

    // Render edit modal on top of everything when in Editing mode
    if app.mode == AppMode::Editing {
        edit_modal::render(frame, app);
    }
}
