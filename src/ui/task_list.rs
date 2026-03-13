use ratatui::{
    layout::Rect,
    style::Modifier,
    text::{Line, Span},
    widgets::{Block, BorderType, Borders, List, ListItem, ListState},
    Frame,
};

use crate::app::{App, Focus};
use super::theme::*;

pub fn render(frame: &mut Frame, area: Rect, app: &App) {
    let tree = app.tree_items();
    let tasks = app.current_tasks();

    let total = tasks.len();
    let shown = tree.len();

    let title = format!(" [{}] ISSUES {}/{} ", app.filter.label(), shown, total);

    let focused = matches!(app.focus, Focus::List);
    let border_st = if focused {
        border_focused_style()
    } else {
        border_style()
    };

    let block = Block::default()
        .title(Span::styled(title, title_style()))
        .borders(Borders::ALL)
        .border_type(BorderType::Thick)
        .border_style(border_st)
        .style(default_style());

    let items: Vec<ListItem> = tree
        .iter()
        .map(|item| {
            let task = &tasks[item.task_idx];
            let display_st = app.display_status(task);
            let icon = status_icon(display_st);
            let color = status_color(display_st);
            let label = status_label(display_st);

            let prio = task
                .priority
                .map(|p| format!("P{}", p))
                .unwrap_or_else(|| "  ".to_string());

            // Tree indent + expand indicator
            let indent = "  ".repeat(item.depth);
            let tree_sym = if item.has_children {
                if item.is_expanded { "▼ " } else { "▶ " }
            } else if item.depth > 0 {
                "· "
            } else {
                "  "
            };

            // Available width for title
            let prefix_fixed = indent.len() + tree_sym.len() + 2 + 1; // borders + icon
            let id_part = task.id.clone();
            let tag_part = format!(" {} [{}]", prio, label);
            let avail = area.width.saturating_sub(
                2 + prefix_fixed as u16 + id_part.len() as u16 + tag_part.len() as u16 + 1,
            ) as usize;
            let title_trunc = if task.title.len() > avail {
                format!("{}…", &task.title[..avail.saturating_sub(1)])
            } else {
                task.title.clone()
            };

            let line = Line::from(vec![
                Span::raw(indent),
                Span::styled(tree_sym, dim_style()),
                Span::styled(format!("{} ", icon), default_style().fg(color)),
                Span::styled(id_part, default_style().add_modifier(Modifier::BOLD)),
                Span::raw(" "),
                Span::styled(title_trunc, default_style()),
                Span::styled(tag_part, default_style().fg(color)),
            ]);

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
        .highlight_symbol("▶ ");

    frame.render_stateful_widget(list, area, &mut state);
}
