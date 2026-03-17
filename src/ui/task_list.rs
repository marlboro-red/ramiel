use ratatui::{
    layout::Rect,
    style::Modifier,
    text::{Line, Span},
    widgets::{Block, Borders, List, ListItem, ListState},
    Frame,
};

use crate::app::{App, Focus};
use super::theme::*;

/// Strip the common project prefix from an ID (e.g. "ramiel-ckk" → "ckk").
/// Finds the last '-' and returns everything after it; falls back to full id.
fn short_id(id: &str) -> &str {
    id.rfind('-').map(|i| &id[i + 1..]).unwrap_or(id)
}

pub fn render(frame: &mut Frame, area: Rect, app: &App) {
    let tree = app.tree_items();
    let tasks = app.current_tasks();

    let total = tasks.len();
    let shown = tree.len();

    let title = format!(" {} — {}/{} ", app.filter.label().to_lowercase(), shown, total);

    let focused = matches!(app.focus, Focus::List);
    let border_st = if focused {
        border_focused_style()
    } else {
        border_style()
    };

    let block = Block::default()
        .title(Span::styled(title, steel_style()))
        .borders(Borders::ALL)
        .border_style(border_st)
        .style(default_style());

    // Owner column width — trim email to username portion
    let owner_col_w = 12usize;

    let items: Vec<ListItem> = tree
        .iter()
        .map(|item| {
            let task = &tasks[item.task_idx];
            let display_st = app.display_status(task);
            let icon = status_icon(display_st);
            let color = status_color(display_st);

            let prio_str = task
                .priority
                .map(|p| format!("P{}", p))
                .unwrap_or_else(|| "  ".to_string());

            // Tree indent: subtle vertical bar for children
            let indent_str: String = if item.depth > 0 {
                format!("{}  ", "│ ".repeat(item.depth - 1))
            } else {
                String::new()
            };
            let tree_sym = if item.has_children {
                if item.is_expanded { "▾ " } else { "▸ " }
            } else if item.depth > 0 {
                "  "
            } else {
                "  "
            };

            // Short ID (strip project prefix)
            let short = short_id(&task.id);

            // Stale badge: dim clock for warning, amber for stale, red for abandoned
            let stale_badge = app.stale_info(&task.id).map(|s| {
                let (icon, color) = match s.severity.as_str() {
                    "abandoned" => ("⏰", NERV_SOFT_RED),
                    "stale"     => ("⏰", NERV_SOFT_AMBER),
                    _           => ("⏱", NERV_STEEL),
                };
                (icon, color, s.staleness_days)
            });
            let stale_str = stale_badge.as_ref()
                .map(|(icon, _, days)| format!("{}{:>2}d ", icon, days))
                .unwrap_or_default();

            // Owner: username before '@', truncated
            let owner_str = task.owner.as_deref().unwrap_or("")
                .split('@').next().unwrap_or("")
                .chars().take(owner_col_w).collect::<String>();

            // Available width for title: subtract fixed columns
            // Format: <indent><tree> <icon> <prio>  <short_id>  <stale?>  <title...>  <owner>
            let stale_col_w = if stale_badge.is_some() { stale_str.chars().count() } else { 0 };
            let fixed = 2 // border
                + indent_str.len()
                + tree_sym.len()
                + 2  // icon + space
                + prio_str.len()
                + 2  // spacing
                + short.len()
                + 2  // spacing
                + stale_col_w
                + owner_col_w
                + 1; // trailing space
            let avail = (area.width as usize).saturating_sub(fixed);
            let title_trunc = if task.title.len() > avail {
                format!("{}…", &task.title[..avail.saturating_sub(1)])
            } else {
                task.title.clone()
            };
            // Pad title to fill column
            let title_padded = format!("{:<width$}", title_trunc, width = avail);

            let mut spans = vec![
                Span::raw(indent_str),
                Span::styled(tree_sym, dim_style()),
                Span::styled(format!("{} ", icon), default_style().fg(color)),
                Span::styled(prio_str, steel_style()),
                Span::raw("  "),
                Span::styled(short.to_string(), default_style().add_modifier(Modifier::BOLD)),
                Span::raw("  "),
            ];
            if let Some((_, badge_color, _)) = stale_badge {
                spans.push(Span::styled(stale_str, default_style().fg(badge_color)));
            }
            spans.push(Span::styled(title_padded, content_style()));
            spans.push(Span::styled(
                format!("{:>width$} ", owner_str, width = owner_col_w),
                dim_style(),
            ));

            let line = Line::from(spans);

            ListItem::new(line)
        })
        .collect();

    let mut state = ListState::default();
    if !tree.is_empty() {
        state.select(Some(app.selected_idx));
    }

    let list = List::new(items)
        .block(block)
        .highlight_style(selected_style())
        .highlight_symbol("  "); // blank symbol — full row highlight does the work

    frame.render_stateful_widget(list, area, &mut state);
}
