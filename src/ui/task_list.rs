use ratatui::{
    layout::Rect,
    style::Modifier,
    text::{Line, Span},
    widgets::{Block, Borders, List, ListItem, ListState},
    Frame,
};

use crate::app::{App, Focus, SortField};
use crate::models::StaleSeverity;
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

    // Show impact column when impact sort is active or there's meaningful data
    let show_impact = app.sort_field == SortField::Impact || !app.impact_scores.is_empty();
    let impact_col_w = if show_impact { 5usize } else { 0 }; // "99.0" + space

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

            // Owner: username before '@', truncated
            let owner_str = task.owner.as_deref().unwrap_or("")
                .split('@').next().unwrap_or("")
                .chars().take(owner_col_w).collect::<String>();

            // Critical path / impact indicators
            let on_cp = app.is_on_critical_path(&task.id);
            let impact = app.impact_score(&task.id);
            let stale_info = app.stale_info(&task.id);

            let cp_marker = if on_cp { "*" } else { " " };

            // Impact score column: compact display
            let impact_str = if show_impact {
                if impact > 0.0 {
                    format!("{:>4.0} ", impact)
                } else {
                    "   - ".to_string()
                }
            } else {
                String::new()
            };

            // Available width for title: subtract fixed columns
            // Format: <indent><tree> <cp> <icon> <prio>  <impact>  <short_id>  <title...>  <owner>
            let fixed = 2 // border
                + indent_str.len()
                + tree_sym.len()
                + 1  // cp marker
                + 1  // space
                + 2  // icon + space
                + prio_str.len()
                + 2  // spacing
                + impact_col_w
                + short.len()
                + 2  // spacing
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
                Span::styled(
                    cp_marker.to_string(),
                    if on_cp {
                        default_style().fg(NERV_ORANGE).add_modifier(Modifier::BOLD)
                    } else {
                        dim_style()
                    },
                ),
                Span::styled(format!("{} ", icon), default_style().fg(color)),
                Span::styled(prio_str, steel_style()),
                Span::raw("  "),
            ];

            if show_impact {
                spans.push(Span::styled(
                    impact_str,
                    if impact > 0.0 {
                        steel_style().add_modifier(Modifier::BOLD)
                    } else {
                        dim_style()
                    },
                ));
            }

            // Staleness badge: dim clock for warning, yellow for stale, red for abandoned
            let stale_badge: Option<(String, ratatui::style::Style)> = stale_info.map(|s| {
                match s.severity {
                    StaleSeverity::Warning => (
                        format!("{}d", s.staleness_days),
                        dim_style(),
                    ),
                    StaleSeverity::Stale => (
                        format!("{}d", s.staleness_days),
                        default_style().fg(NERV_SOFT_AMBER),
                    ),
                    StaleSeverity::Abandoned => (
                        format!("{}d", s.staleness_days),
                        default_style().fg(NERV_SOFT_RED).add_modifier(Modifier::BOLD),
                    ),
                }
            });

            spans.extend([
                Span::styled(short.to_string(), default_style().add_modifier(Modifier::BOLD)),
                Span::raw("  "),
                Span::styled(title_padded, content_style()),
                Span::styled(
                    format!("{:>width$} ", owner_str, width = owner_col_w),
                    dim_style(),
                ),
            ]);

            if let Some((badge_text, badge_style)) = stale_badge {
                spans.push(Span::styled(format!("{} ", badge_text), badge_style));
            }

            ListItem::new(Line::from(spans))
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
