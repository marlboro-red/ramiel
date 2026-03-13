use ratatui::{
    layout::Rect,
    style::{Color, Modifier},
    text::{Line, Span},
    widgets::{Block, BorderType, Borders, Paragraph, Wrap},
    Frame,
};

use crate::app::{App, Focus};
use super::theme::*;

fn label_color(label: &str) -> Color {
    let palette = [NERV_GREEN, NERV_ORANGE, NERV_AMBER, NERV_PURPLE, NERV_RED];
    let hash = label.bytes().fold(0u32, |acc, b| acc.wrapping_mul(31).wrapping_add(b as u32));
    palette[(hash as usize) % palette.len()]
}

pub fn render(frame: &mut Frame, area: Rect, app: &App) {
    let focused = app.focus == Focus::Right;
    let border_st = if focused {
        border_focused_style()
    } else {
        border_style()
    };

    let block = Block::default()
        .title(Span::styled(" ◈ ISSUE DETAIL ", title_style()))
        .borders(Borders::ALL)
        .border_type(BorderType::Thick)
        .border_style(border_st)
        .style(default_style());

    if app.loading && app.current_tasks().is_empty() {
        let para = Paragraph::new(Line::from(Span::styled(
            "  [ LOADING... ]",
            default_style().add_modifier(Modifier::SLOW_BLINK),
        )))
        .block(block);
        frame.render_widget(para, area);
        return;
    }

    let task = match app.selected_task() {
        Some(t) => t,
        None => {
            let para = Paragraph::new(Line::from(Span::styled(
                "  No tasks available",
                dim_style(),
            )))
            .block(block);
            frame.render_widget(para, area);
            return;
        }
    };

    let mut lines: Vec<Line> = Vec::new();
    lines.push(Line::raw(""));

    // ID
    lines.push(Line::from(vec![
        Span::styled("  ID:     ", dim_style()),
        Span::styled(task.id.clone(), default_style().add_modifier(Modifier::BOLD)),
    ]));

    // TITLE
    lines.push(Line::from(vec![
        Span::styled("  TITLE:  ", dim_style()),
        Span::styled(task.title.clone(), default_style()),
    ]));

    // TYPE
    if let Some(ref t) = task.issue_type {
        lines.push(Line::from(vec![
            Span::styled("  TYPE:   ", dim_style()),
            Span::styled(t.clone(), default_style()),
        ]));
    }

    // STATUS
    let display_st = app.display_status(task);
    let st_color = status_color(display_st);
    let st_label = status_label(display_st);
    lines.push(Line::from(vec![
        Span::styled("  STATUS: ", dim_style()),
        Span::styled(
            format!("▌{}▐", st_label),
            default_style().fg(st_color).add_modifier(Modifier::BOLD),
        ),
    ]));

    // PRIORITY
    if let Some(p) = task.priority {
        let filled = (4_i64.saturating_sub(p)).max(0) as usize * 2;
        let empty = 10_usize.saturating_sub(filled);
        let bar = format!("{}{} P{}", "█".repeat(filled), "░".repeat(empty), p);
        lines.push(Line::from(vec![
            Span::styled("  PRIO:   ", dim_style()),
            Span::styled(bar, default_style().fg(NERV_AMBER)),
        ]));
    }

    // CLAIMED
    let claimed = if task.status == "in_progress" {
        task.owner.as_deref().unwrap_or("—")
    } else {
        "—"
    };
    lines.push(Line::from(vec![
        Span::styled("  CLAIM:  ", dim_style()),
        Span::styled(claimed.to_string(), default_style()),
    ]));

    // PARENT
    if let Some(ref par) = task.parent {
        lines.push(Line::from(vec![
            Span::styled("  PARENT: ", dim_style()),
            Span::styled(par.clone(), default_style().fg(NERV_PURPLE)),
        ]));
    }

    // LABELS — rendered as colored pills
    if let Some(ref labels) = task.labels {
        if !labels.is_empty() {
            let mut pill_spans = vec![Span::styled("  LABELS: ", dim_style())];
            for label in labels {
                let color = label_color(label);
                pill_spans.push(Span::styled(
                    format!("[{}]", label),
                    default_style().fg(color).add_modifier(Modifier::BOLD),
                ));
                pill_spans.push(Span::raw(" "));
            }
            lines.push(Line::from(pill_spans));
        }
    }

    lines.push(Line::raw(""));

    // Detail section (if loaded)
    if let Some(ref detail) = app.detail {
        // Split dependencies by type
        let blocked_by: Vec<_> = detail
            .dependencies
            .as_deref()
            .unwrap_or(&[])
            .iter()
            .filter(|d| d.dependency_type == "blocks")
            .collect();

        let parents: Vec<_> = detail
            .dependencies
            .as_deref()
            .unwrap_or(&[])
            .iter()
            .filter(|d| d.dependency_type == "parent-child")
            .collect();

        let other_deps: Vec<_> = detail
            .dependencies
            .as_deref()
            .unwrap_or(&[])
            .iter()
            .filter(|d| d.dependency_type != "blocks" && d.dependency_type != "parent-child")
            .collect();

        if !blocked_by.is_empty() {
            lines.push(Line::from(Span::styled(
                "  ─── BLOCKED BY ───────────────────",
                dim_style(),
            )));
            let blocked_ids = app.blocked_ids();
            for dep in &blocked_by {
                let raw_status = dep.status.as_deref().unwrap_or("open");
                let effective_status = if raw_status == "open"
                    && blocked_ids.contains(dep.id.as_str())
                {
                    "blocked"
                } else {
                    raw_status
                };
                let status_tag = format!(" [{}]", status_label(effective_status));
                let st_color = status_color(effective_status);
                let title = dep.title.as_deref().unwrap_or("").to_string();
                lines.push(Line::from(vec![
                    Span::styled("  └─◁ ", default_style().fg(NERV_RED)),
                    Span::styled(dep.id.clone(), default_style().add_modifier(Modifier::BOLD)),
                    Span::styled(status_tag, default_style().fg(st_color)),
                    Span::styled(format!("  {}", title), dim_style()),
                ]));
            }
            lines.push(Line::raw(""));
        }

        if !parents.is_empty() {
            lines.push(Line::from(Span::styled(
                "  ─── PARENT ───────────────────────",
                dim_style(),
            )));
            for dep in &parents {
                let title = dep.title.as_deref().unwrap_or("").to_string();
                lines.push(Line::from(vec![
                    Span::styled("  └─▲ ", default_style().fg(NERV_PURPLE)),
                    Span::styled(dep.id.clone(), default_style().fg(NERV_PURPLE)),
                    Span::styled(format!("  {}", title), dim_style()),
                ]));
            }
            lines.push(Line::raw(""));
        }

        if !other_deps.is_empty() {
            lines.push(Line::from(Span::styled(
                "  ─── DEPENDENCIES ─────────────────",
                dim_style(),
            )));
            for dep in &other_deps {
                let title = dep.title.as_deref().unwrap_or("").to_string();
                lines.push(Line::from(vec![
                    Span::styled("  └─► ", default_style().fg(NERV_AMBER)),
                    Span::styled(dep.id.clone(), default_style()),
                    Span::styled(format!("  {}", title), dim_style()),
                ]));
            }
            lines.push(Line::raw(""));
        }

        // DESCRIPTION
        if let Some(ref desc) = detail.description {
            if !desc.is_empty() {
                lines.push(Line::from(Span::styled(
                    "  ─── DESCRIPTION ──────────────────",
                    dim_style(),
                )));
                for text_line in desc.lines() {
                    lines.push(Line::from(Span::styled(
                        format!("  {}", text_line),
                        default_style().fg(NERV_WHITE),
                    )));
                }
                lines.push(Line::raw(""));
            }
        }

        // ACCEPTANCE CRITERIA
        if let Some(ref ac) = detail.acceptance_criteria {
            if !ac.is_empty() {
                lines.push(Line::from(Span::styled(
                    "  ─── ACCEPTANCE CRITERIA ──────────",
                    dim_style(),
                )));
                for text_line in ac.lines() {
                    lines.push(Line::from(Span::styled(
                        format!("  {}", text_line),
                        default_style().fg(NERV_WHITE),
                    )));
                }
                lines.push(Line::raw(""));
            }
        }

        // NOTES
        if let Some(ref notes) = detail.notes {
            if !notes.is_empty() {
                lines.push(Line::from(Span::styled(
                    "  ─── NOTES ────────────────────────",
                    dim_style(),
                )));
                for text_line in notes.lines() {
                    lines.push(Line::from(Span::styled(
                        format!("  {}", text_line),
                        default_style().fg(NERV_WHITE),
                    )));
                }
                lines.push(Line::raw(""));
            }
        }
    } else if !app.loading {
        lines.push(Line::from(Span::styled(
            "  [ fetching detail... ]",
            dim_style().add_modifier(Modifier::ITALIC),
        )));
    }

    let para = Paragraph::new(lines)
        .block(block)
        .wrap(Wrap { trim: false })
        .scroll((app.detail_scroll, 0));

    frame.render_widget(para, area);
}
