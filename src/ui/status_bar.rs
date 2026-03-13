use ratatui::{
    layout::{Alignment, Rect},
    text::{Line, Span},
    widgets::{Block, BorderType, Borders, Paragraph},
    Frame,
};

use crate::app::App;
use super::theme::*;

pub fn render(frame: &mut Frame, area: Rect, app: &App) {
    let content = if app.search_mode {
        Line::from(vec![
            Span::styled(" SEARCH: ", title_style()),
            Span::styled(app.search.clone(), default_style()),
            Span::styled("█", default_style()),
            Span::styled("  [Esc] cancel", dim_style()),
        ])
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
        let hint = " j/k↕  SPC:expand  Tab⇄  f:FILTER  v:GRAPH  R:REFRESH  /:SEARCH  g/G:TOP/BOT  q:ABORT";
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
