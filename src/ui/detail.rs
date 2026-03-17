use ratatui::{
    layout::Rect,
    style::{Color, Modifier},
    text::{Line, Span},
    widgets::{Block, Borders, Paragraph, Wrap},
    Frame,
};

use crate::app::{App, Focus};
use crate::models::StaleSeverity;
use super::theme::*;

fn label_color(label: &str) -> Color {
    // Muted palette for labels
    let palette = [NERV_SOFT_GREEN, NERV_ORANGE, NERV_SOFT_AMBER, NERV_PURPLE, NERV_SOFT_RED];
    let hash = label.bytes().fold(0u32, |acc, b| acc.wrapping_mul(31).wrapping_add(b as u32));
    palette[(hash as usize) % palette.len()]
}

/// Section header: simple underlined separator
fn section_header(title: &'static str) -> Line<'static> {
    Line::from(Span::styled(
        format!("  {}", title),
        steel_style().add_modifier(Modifier::UNDERLINED),
    ))
}

pub fn render(frame: &mut Frame, area: Rect, app: &App) {
    let focused = app.focus == Focus::Right;
    let border_st = if focused {
        border_focused_style()
    } else {
        border_style()
    };

    let block = Block::default()
        .title(Span::styled(" detail ", steel_style()))
        .borders(Borders::ALL)
        .border_style(border_st)
        .style(default_style());

    if app.loading && app.current_tasks().is_empty() {
        let para = Paragraph::new(Line::from(Span::styled(
            "  loading…",
            dim_style().add_modifier(Modifier::SLOW_BLINK),
        )))
        .block(block);
        frame.render_widget(para, area);
        return;
    }

    let task = match app.selected_task() {
        Some(t) => t,
        None => {
            let para = Paragraph::new(Line::from(Span::styled(
                "  no tasks",
                dim_style(),
            )))
            .block(block);
            frame.render_widget(para, area);
            return;
        }
    };

    let mut lines: Vec<Line> = Vec::new();
    lines.push(Line::raw(""));

    // Title — prominent
    lines.push(Line::from(Span::styled(
        format!("  {}", task.title),
        content_style().add_modifier(Modifier::BOLD),
    )));
    lines.push(Line::raw(""));

    // Field rows: steel label, white value
    // ID
    lines.push(Line::from(vec![
        Span::styled("  id       ", steel_style()),
        Span::styled(task.id.clone(), default_style()),
    ]));

    // TYPE (only if present)
    if let Some(ref t) = task.issue_type {
        lines.push(Line::from(vec![
            Span::styled("  type     ", steel_style()),
            Span::styled(t.clone(), content_style()),
        ]));
    }

    // STATUS
    let display_st = app.display_status(&task);
    let st_color = status_color(display_st);
    let st_label = status_label(display_st);
    lines.push(Line::from(vec![
        Span::styled("  status   ", steel_style()),
        Span::styled(st_label, content_style().fg(st_color).add_modifier(Modifier::BOLD)),
    ]));

    // PRIORITY
    if let Some(p) = task.priority {
        let prio_color = match p {
            1 => NERV_SOFT_RED,
            2 => NERV_ORANGE,
            3 => NERV_SOFT_AMBER,
            _ => NERV_STEEL,
        };
        lines.push(Line::from(vec![
            Span::styled("  priority ", steel_style()),
            Span::styled(format!("P{}", p), content_style().fg(prio_color)),
        ]));
    }

    // OWNER (only if in_progress or has owner)
    if let Some(ref owner) = task.owner {
        if task.status == "in_progress" || !owner.is_empty() {
            let display_owner = owner.split('@').next().unwrap_or(owner);
            lines.push(Line::from(vec![
                Span::styled("  owner    ", steel_style()),
                Span::styled(display_owner.to_string(), content_style()),
            ]));
        }
    }

    // PARENT (only if present)
    if let Some(ref par) = task.parent {
        lines.push(Line::from(vec![
            Span::styled("  parent   ", steel_style()),
            Span::styled(par.clone(), content_style().fg(NERV_PURPLE)),
        ]));
    }

    // LABELS
    if let Some(ref labels) = task.labels {
        if !labels.is_empty() {
            let mut pill_spans = vec![Span::styled("  labels   ", steel_style())];
            for label in labels {
                let color = label_color(label);
                pill_spans.push(Span::styled(
                    format!("[{}]", label),
                    default_style().fg(color),
                ));
                pill_spans.push(Span::raw(" "));
            }
            lines.push(Line::from(pill_spans));
        }
    }

    // Triage nudge bar for stale tasks (ramiel-pjd.2)
    if app.show_triage_nudge {
        if let Some(stale) = app.stale_info(&task.id) {
            let severity_color = match stale.severity {
                StaleSeverity::Warning => NERV_STEEL,
                StaleSeverity::Stale => NERV_SOFT_AMBER,
                StaleSeverity::Abandoned => NERV_SOFT_RED,
            };
            lines.push(Line::raw(""));
            lines.push(Line::from(vec![
                Span::styled("  ", default_style()),
                Span::styled(
                    format!("Stale {}d", stale.staleness_days),
                    default_style().fg(severity_color).add_modifier(Modifier::BOLD),
                ),
                Span::styled(" — ", steel_style()),
                Span::styled("[c]", content_style().add_modifier(Modifier::BOLD)),
                Span::styled("lose ", steel_style()),
                Span::styled("[d]", content_style().add_modifier(Modifier::BOLD)),
                Span::styled("efer ", steel_style()),
                Span::styled("[r]", content_style().add_modifier(Modifier::BOLD)),
                Span::styled("eassign ", steel_style()),
                Span::styled("[esc]", dim_style()),
                Span::styled("dismiss", dim_style()),
            ]));
        }
    }

    lines.push(Line::raw(""));

    // Detail section (if loaded)
    if let Some(ref detail) = app.detail {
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
            lines.push(section_header("blocked by"));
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
                let st_color = status_color(effective_status);
                let title = dep.title.as_deref().unwrap_or("");
                // Dim closed/done deps
                let title_style = if effective_status == "closed" { dim_style() } else { steel_style() };
                lines.push(Line::from(vec![
                    Span::styled("  ◁ ", content_style().fg(NERV_SOFT_RED)),
                    Span::styled(dep.id.clone(), content_style().fg(st_color)),
                    Span::styled(format!("  {}", title), title_style),
                ]));
            }
            lines.push(Line::raw(""));
        }

        if !parents.is_empty() {
            lines.push(section_header("parent"));
            for dep in &parents {
                let title = dep.title.as_deref().unwrap_or("");
                lines.push(Line::from(vec![
                    Span::styled("  ▲ ", content_style().fg(NERV_PURPLE)),
                    Span::styled(dep.id.clone(), content_style().fg(NERV_PURPLE)),
                    Span::styled(format!("  {}", title), steel_style()),
                ]));
            }
            lines.push(Line::raw(""));
        }

        if !other_deps.is_empty() {
            lines.push(section_header("dependencies"));
            for dep in &other_deps {
                let title = dep.title.as_deref().unwrap_or("");
                let st = dep.status.as_deref().unwrap_or("open");
                let dep_style = if st == "closed" { dim_style() } else { steel_style() };
                lines.push(Line::from(vec![
                    Span::styled("  ► ", content_style().fg(NERV_SOFT_AMBER)),
                    Span::styled(dep.id.clone(), default_style()),
                    Span::styled(format!("  {}", title), dep_style),
                ]));
            }
            lines.push(Line::raw(""));
        }

        // DESCRIPTION
        if let Some(ref desc) = detail.description {
            if !desc.is_empty() {
                lines.push(section_header("description"));
                lines.push(Line::raw(""));
                for text_line in desc.lines() {
                    lines.push(Line::from(Span::styled(
                        format!("  {}", text_line),
                        content_style(),
                    )));
                }
                lines.push(Line::raw(""));
            }
        }

        // ACCEPTANCE CRITERIA
        if let Some(ref ac) = detail.acceptance_criteria {
            if !ac.is_empty() {
                lines.push(section_header("acceptance criteria"));
                lines.push(Line::raw(""));
                for text_line in ac.lines() {
                    lines.push(Line::from(Span::styled(
                        format!("  {}", text_line),
                        content_style(),
                    )));
                }
                lines.push(Line::raw(""));
            }
        }

        // NOTES
        if let Some(ref notes) = detail.notes {
            if !notes.is_empty() {
                lines.push(section_header("notes"));
                lines.push(Line::raw(""));
                for text_line in notes.lines() {
                    lines.push(Line::from(Span::styled(
                        format!("  {}", text_line),
                        content_style(),
                    )));
                }
                lines.push(Line::raw(""));
            }
        }
    } else if !app.loading {
        lines.push(Line::from(Span::styled(
            "  fetching…",
            dim_style().add_modifier(Modifier::ITALIC),
        )));
    }

    let para = Paragraph::new(lines)
        .block(block)
        .wrap(Wrap { trim: false })
        .scroll((app.detail_scroll, 0));

    frame.render_widget(para, area);
}
