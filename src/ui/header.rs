use chrono::Utc;
use ratatui::{
    layout::{Alignment, Rect},
    style::Modifier,
    text::{Line, Span},
    widgets::{Block, BorderType, Borders, Paragraph},
    Frame,
};

use crate::app::App;
use super::theme::*;

pub fn render(frame: &mut Frame, area: Rect, app: &App) {
    let now = Utc::now();
    let time_str = now.format("%H:%M:%S").to_string();

    // Sync ratio: fraction of caches loaded
    let loads = app.loads_done.min(4);
    let sync_pct = loads * 25;
    let sync_str = if app.loading {
        format!("SYNC:{:>3}%", sync_pct)
    } else {
        "SYNC:100%".to_string()
    };

    // Task counts for current filter
    let total = app.current_tasks().len();
    let shown = app.tree_items().len();

    let left = Span::styled(
        " ◈ TASK VIEWER",
        title_style().add_modifier(Modifier::BOLD),
    );
    let mid_parts = vec![
        Span::styled("  PATTERN:", dim_style()),
        Span::styled("BLUE", default_style().fg(NERV_PURPLE).add_modifier(Modifier::BOLD)),
        Span::styled("  AT:", dim_style()),
        Span::styled("ACTIVE", default_style().fg(NERV_GREEN)),
        Span::styled(format!("  {}", sync_str), dim_style()),
        Span::styled(format!("  [{}/{}]", shown, total), dim_style()),
    ];

    // Compute used width for mid parts
    let left_len = " ◈ TASK VIEWER".len();
    let mid_len: usize = mid_parts.iter().map(|s| s.content.len()).sum();
    let right_len = time_str.len() + 1; // +1 for trailing space

    let padding_len = area
        .width
        .saturating_sub((left_len + mid_len + right_len + 2) as u16) as usize;

    let mut spans: Vec<Span<'static>> = Vec::new();
    spans.push(left);
    spans.extend(mid_parts);
    spans.push(Span::raw(" ".repeat(padding_len)));
    spans.push(Span::styled(time_str, default_style()));
    spans.push(Span::raw(" "));

    let line = Line::from(spans);

    let block = Block::default()
        .borders(Borders::ALL)
        .border_type(BorderType::Thick)
        .border_style(border_style())
        .style(default_style());

    let para = Paragraph::new(line)
        .block(block)
        .alignment(Alignment::Left);

    frame.render_widget(para, area);
}
