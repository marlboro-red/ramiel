use chrono::Utc;
use ratatui::{
    layout::{Alignment, Rect},
    style::Modifier,
    text::{Line, Span},
    widgets::{Block, Borders, Paragraph},
    Frame,
};

use crate::app::App;
use super::theme::*;

pub fn render(frame: &mut Frame, area: Rect, app: &App) {
    let now = Utc::now();
    // Time without seconds — less visual noise
    let time_str = now.format("%H:%M UTC").to_string();

    // Task counts
    let raw_total = app.raw_task_count();
    let visible = app.current_tasks().len();
    let count_str = if visible < raw_total {
        format!("{}/{}", visible, raw_total)
    } else {
        format!("{}", raw_total)
    };

    let ready_str = if app.loading { "SYNCING" } else { "READY" };

    // Left: clean title
    let left = Span::styled(" RAMIEL", title_style().add_modifier(Modifier::BOLD));
    let left_len = " RAMIEL".len();

    // Stale count for status area
    let stale_count = app.stale_count();
    let stale_str = if stale_count > 0 {
        format!(" ─ {} stale", stale_count)
    } else {
        String::new()
    };

    // Right: status — tasks — stale — time
    let right_str = format!("{} ─ {} tasks{} ─ {} ", ready_str, count_str, stale_str, time_str);
    let right_len = right_str.len();

    // Filter badges (middle)
    let mut filter_parts: Vec<Span<'static>> = Vec::new();

    if let Some(ref preset_name) = app.active_preset {
        // Show preset name instead of individual filter pills
        filter_parts.push(Span::styled(
            format!(" [{}]", preset_name),
            default_style().fg(NERV_ORANGE).add_modifier(Modifier::BOLD),
        ));
    } else {
        if let Some(pf) = app.priority_filter {
            filter_parts.push(Span::styled(
                format!(" pri:{}", pf.label()),
                steel_style(),
            ));
        }
        if let Some(ref tf) = app.type_filter {
            filter_parts.push(Span::styled(
                format!(" type:{}", tf.to_lowercase()),
                steel_style(),
            ));
        }
        if app.my_tasks {
            filter_parts.push(Span::styled(" @me", steel_style()));
        }
        if app.overdue_only {
            filter_parts.push(Span::styled(" !due", default_style().fg(NERV_SOFT_RED)));
        }
        if !app.label_filter.is_empty() {
            filter_parts.push(Span::styled(
                format!(" #{}", app.label_filter.join(",")),
                steel_style(),
            ));
        }
        // Sort indicator (only if non-default)
        if app.sort_field != crate::app::SortField::Priority || !app.sort_ascending {
            let sort_dir = if app.sort_ascending { "▲" } else { "▼" };
            let sort_style = if app.sort_field == crate::app::SortField::Impact {
                default_style().fg(NERV_ORANGE).add_modifier(Modifier::BOLD)
            } else {
                steel_style()
            };
            filter_parts.push(Span::styled(
                format!(" sort:{}{}", app.sort_field.label().to_lowercase(), sort_dir),
                sort_style,
            ));
        }
    }

    let filter_len: usize = filter_parts.iter().map(|s| s.content.len()).sum();

    // Separator: fills remaining space
    let total_used = left_len + filter_len + right_len + 2; // +2 for block borders
    let sep_len = (area.width as usize).saturating_sub(total_used + 1);
    let separator = "─".repeat(sep_len);

    let mut spans: Vec<Span<'static>> = Vec::new();
    spans.push(left);
    spans.extend(filter_parts);
    spans.push(Span::styled(format!(" {}", separator), dim_style()));
    spans.push(Span::styled(
        format!(" {} ", right_str),
        steel_style(),
    ));

    let line = Line::from(spans);

    let block = Block::default()
        .borders(Borders::BOTTOM)
        .border_style(border_style())
        .style(default_style());

    let para = Paragraph::new(line)
        .block(block)
        .alignment(Alignment::Left);

    frame.render_widget(para, area);
}
