use ratatui::{
    layout::{Constraint, Direction, Layout, Rect},
    style::Modifier,
    text::{Line, Span},
    widgets::{Block, BorderType, Borders, Clear, List, ListItem, ListState, Paragraph},
    Frame,
};

use crate::app::App;
use super::theme::*;

pub fn render(frame: &mut Frame, app: &App) {
    let area = centered_rect(55, 70, frame.area());

    // Clear the area behind the popup
    frame.render_widget(Clear, area);

    let block = Block::default()
        .title(Span::styled(
            " FILTER PRESETS ",
            title_style().add_modifier(Modifier::BOLD),
        ))
        .borders(Borders::ALL)
        .border_type(BorderType::Thick)
        .border_style(border_focused_style())
        .style(default_style());

    let inner = block.inner(area);
    frame.render_widget(block, area);

    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Min(1),
            Constraint::Length(1),
        ])
        .split(inner);

    if app.presets.is_empty() {
        let msg = Paragraph::new(Line::from(vec![
            Span::styled(
                " No presets saved. Press ",
                dim_style(),
            ),
            Span::styled("W", default_style().fg(NERV_AMBER).add_modifier(Modifier::BOLD)),
            Span::styled(" to save current filters as a preset.", dim_style()),
        ]));
        frame.render_widget(msg, chunks[0]);
    } else {
        let items: Vec<ListItem> = app
            .presets
            .iter()
            .enumerate()
            .map(|(i, preset)| {
                let summary = app.preset_summary(preset);
                let number = i + 1;
                let num_str = if number <= 9 {
                    format!("{}", number)
                } else {
                    " ".to_string()
                };
                let active_marker = if app.active_preset.as_deref() == Some(&preset.name) {
                    "●"
                } else {
                    " "
                };
                let line = Line::from(vec![
                    Span::styled(
                        format!(" {} {} ", num_str, active_marker),
                        default_style().fg(NERV_AMBER),
                    ),
                    Span::styled(
                        format!("{:<20}", preset.name),
                        default_style().add_modifier(Modifier::BOLD),
                    ),
                    Span::styled(summary, dim_style()),
                ]);
                ListItem::new(line)
            })
            .collect();

        let mut state = ListState::default();
        if !items.is_empty() {
            state.select(Some(app.preset_picker_idx));
        }

        let list = List::new(items)
            .highlight_style(selected_style())
            .highlight_symbol("▶ ");

        frame.render_stateful_widget(list, chunks[0], &mut state);
    }

    // Hint line at the bottom of the popup
    let hint = Paragraph::new(Line::from(Span::styled(
        " [d] delete  [Enter] load  [Esc] close",
        dim_style(),
    )));
    frame.render_widget(hint, chunks[1]);
}

fn centered_rect(percent_x: u16, percent_y: u16, r: Rect) -> Rect {
    let popup_layout = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Percentage((100 - percent_y) / 2),
            Constraint::Percentage(percent_y),
            Constraint::Percentage((100 - percent_y) / 2),
        ])
        .split(r);

    Layout::default()
        .direction(Direction::Horizontal)
        .constraints([
            Constraint::Percentage((100 - percent_x) / 2),
            Constraint::Percentage(percent_x),
            Constraint::Percentage((100 - percent_x) / 2),
        ])
        .split(popup_layout[1])[1]
}
