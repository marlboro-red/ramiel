use chrono::Utc;
use ratatui::{
    layout::{Alignment, Rect},
    style::Modifier,
    text::{Line, Span},
    widgets::{Block, BorderType, Borders, Paragraph},
    Frame,
};

use crate::app::{App, SortField};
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

    // Task counts: shown (tree rows) / visible (after filters) / raw (before filters)
    let raw_total = app.raw_task_count();
    let visible = app.current_tasks().len();
    let shown = app.tree_items().len();
    let count_str = if visible < raw_total {
        format!("  [{}/{}/{}]", shown, visible, raw_total)
    } else {
        format!("  [{}/{}]", shown, raw_total)
    };

    let left = Span::styled(
        " ◈ TASK VIEWER",
        title_style().add_modifier(Modifier::BOLD),
    );

    let mut mid_parts = vec![
        Span::styled("  PATTERN:", dim_style()),
        Span::styled("BLUE", default_style().fg(NERV_PURPLE).add_modifier(Modifier::BOLD)),
        Span::styled("  AT:", dim_style()),
        Span::styled("ACTIVE", default_style().fg(NERV_GREEN)),
        Span::styled(format!("  {}", sync_str), dim_style()),
        Span::styled(count_str, dim_style()),
    ];

    if let Some(ref preset_name) = app.active_preset {
        // Show preset name instead of individual filter pills
        mid_parts.push(Span::styled(
            format!("  [{}]", preset_name),
            default_style().fg(NERV_ORANGE).add_modifier(Modifier::BOLD),
        ));
    } else {
        // Show individual filter badges when no preset is active
        if let Some(pf) = app.priority_filter {
            mid_parts.push(Span::styled(
                format!("  PRI:{}", pf.label()),
                default_style().fg(NERV_AMBER),
            ));
        }
        if let Some(ref tf) = app.type_filter {
            mid_parts.push(Span::styled(
                format!("  TYPE:{}", tf.to_uppercase()),
                default_style().fg(NERV_AMBER),
            ));
        }
        if app.my_tasks {
            mid_parts.push(Span::styled("  @:ME", default_style().fg(NERV_GREEN)));
        }
        if app.overdue_only {
            mid_parts.push(Span::styled("  !DUE", default_style().fg(NERV_RED)));
        }
    }

    // Sort indicator (dim if default, amber if changed)
    let sort_dir = if app.sort_ascending { "▲" } else { "▼" };
    let sort_label = format!("  SORT:{}{}", app.sort_field.label(), sort_dir);
    let sort_color = if app.has_active_filters() || app.sort_field != SortField::Priority || !app.sort_ascending {
        NERV_AMBER
    } else {
        NERV_DIM_GREEN
    };
    mid_parts.push(Span::styled(sort_label, default_style().fg(sort_color)));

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
