use ratatui::{
    layout::{Alignment, Rect},
    style::Style,
    text::{Line, Span},
    widgets::{Block, BorderType, Borders, Paragraph},
    Frame,
};

use crate::app::{App, AppMode, ViewMode};
use super::theme::*;

pub fn render(frame: &mut Frame, area: Rect, app: &App) {
    let content = if app.mode == AppMode::Creating {
        Line::from(Span::styled(
            " [ CREATE MODE ] Tab:next  Shift+Tab:prev  Ctrl+S:submit  Esc:cancel",
            dim_style(),
        ))
    } else if app.mode == AppMode::Editing {
        Line::from(Span::styled(
            " [ EDIT MODE ] Tab:next  Shift+Tab:prev  ←/→:cycle  Ctrl+S:submit  Esc:cancel",
            dim_style(),
        ))
    } else if app.search_mode {
        Line::from(vec![
            Span::styled(" SEARCH: ", title_style()),
            Span::styled(app.search.clone(), default_style()),
            Span::styled("█", default_style()),
            Span::styled("  [Esc] cancel", dim_style()),
        ])
    } else if let Some(ref msg) = app.status_message {
        Line::from(vec![
            Span::styled(" ✓ ", Style::default().fg(NERV_GREEN)),
            Span::styled(msg.clone(), default_style().fg(NERV_WHITE)),
            Span::styled("  [R] refresh", dim_style()),
        ])
    } else if let Some(ref msg) = app.message {
        Line::from(Span::styled(
            format!(" {}", msg),
            default_style().fg(NERV_GREEN),
        ))
    } else if let Some(ref err) = app.error {
        Line::from(vec![
            Span::styled(" ✖ ERROR: ", default_style().fg(NERV_RED)),
            Span::styled(err.clone(), default_style().fg(NERV_RED)),
            Span::styled("  [R] retry", dim_style()),
        ])
    } else if app.loading {
        Line::from(Span::styled(
            " [ SYNCING WITH MAGI... ]",
            default_style().fg(NERV_AMBER),
        ))
    } else {
        let hint = match app.view_mode {
            ViewMode::Comments => " j/k↕  Tab⇄  a:ADD  C:timeline  R:REFRESH  /:SEARCH  g/G:TOP/BOT  n:NEW  q:ABORT",
            ViewMode::Timeline => " j/k↕  Tab⇄  C:detail  R:REFRESH  /:SEARCH  g/G:TOP/BOT  n:NEW  q:ABORT",
            _ => " j/k↕  SPC:expand  Tab⇄  f:FILTER  v:GRAPH  C:comments  e:EDIT  R:REFRESH  /:SEARCH  g/G:TOP/BOT  n:NEW  q:ABORT",
        };
        Line::from(Span::styled(hint, dim_style()))
    };

    let block = Block::default()
        .borders(Borders::ALL)
        .border_type(BorderType::Thick)
        .border_style(border_style())
        .style(default_style());

    let para = Paragraph::new(content)
        .block(block)
        .alignment(Alignment::Left);

    frame.render_widget(para, area);
}
