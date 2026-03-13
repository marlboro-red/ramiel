use ratatui::{
    style::Modifier,
    text::{Line, Span},
    widgets::{Block, BorderType, Borders, Paragraph, Wrap},
    Frame,
};
use ratatui::layout::Rect;

use crate::app::{App, Focus};
use super::theme::*;

pub fn render(frame: &mut Frame, area: Rect, app: &App) {
    let focused = app.focus == Focus::Right;
    let border_st = if focused {
        border_focused_style()
    } else {
        border_style()
    };

    let selected_id = app.selected_task().map(|t| t.id.clone()).unwrap_or_default();
    let entries = app.timeline_cache.get(&selected_id);
    let count = entries.map_or(0, |e| e.len());

    let title = format!(" ◈ TIMELINE: {} ({} events) ", selected_id, count);

    let block = Block::default()
        .title(Span::styled(title, title_style()))
        .borders(Borders::ALL)
        .border_type(BorderType::Thick)
        .border_style(border_st)
        .style(default_style());

    match entries {
        None => {
            let para = Paragraph::new(Line::from(Span::styled(
                "  [ loading timeline... ]",
                dim_style().add_modifier(Modifier::ITALIC),
            )))
            .block(block);
            frame.render_widget(para, area);
        }
        Some(entries) if entries.is_empty() => {
            let lines = vec![
                Line::raw(""),
                Line::from(Span::styled(
                    "  No history found.",
                    dim_style().add_modifier(Modifier::ITALIC),
                )),
            ];
            let para = Paragraph::new(lines).block(block);
            frame.render_widget(para, area);
        }
        Some(entries) => {
            let mut lines: Vec<Line> = Vec::new();
            lines.push(Line::raw(""));

            for entry in entries {
                let (icon, color) = entry_style(&entry.entry_type);

                // Timestamp + actor header
                let ts = shorten_ts(&entry.timestamp);
                let actor = entry.actor.as_deref().unwrap_or("?");
                lines.push(Line::from(vec![
                    Span::styled(format!(" {} ", icon), default_style().fg(color)),
                    Span::styled(ts, dim_style()),
                    Span::styled("  ", dim_style()),
                    Span::styled(actor.to_string(), default_style().fg(NERV_GREEN)),
                ]));

                // Summary
                lines.push(Line::from(vec![
                    Span::styled("   ", dim_style()),
                    Span::styled(entry.summary.clone(), default_style().fg(color)),
                ]));

                // Optional detail (e.g. "was: open")
                if let Some(ref detail) = entry.detail {
                    lines.push(Line::from(vec![
                        Span::styled("   ", dim_style()),
                        Span::styled(detail.clone(), dim_style()),
                    ]));
                }

                // Comment body
                if let Some(ref body) = entry.body {
                    for body_line in body.lines() {
                        lines.push(Line::from(vec![
                            Span::styled(" │ ", dim_style()),
                            Span::styled(body_line.to_string(), default_style().fg(NERV_WHITE)),
                        ]));
                    }
                }

                lines.push(Line::from(Span::styled(
                    "   ─────────────────────────────────",
                    dim_style(),
                )));
            }

            let para = Paragraph::new(lines)
                .block(block)
                .wrap(Wrap { trim: false })
                .scroll((app.detail_scroll, 0));
            frame.render_widget(para, area);
        }
    }
}

fn entry_style(entry_type: &str) -> (&'static str, ratatui::style::Color) {
    match entry_type {
        "created" => ("●", NERV_GREEN),
        "status_changed" => ("◆", NERV_AMBER),
        "priority_changed" => ("▲", NERV_ORANGE),
        "owner_changed" => ("◎", NERV_WHITE),
        "notes_updated" => ("✎", NERV_WHITE),
        "closed" => ("■", NERV_PURPLE),
        "comment" => ("▸", NERV_GREEN),
        _ => ("·", NERV_WHITE),
    }
}

/// Trim ISO timestamps to a readable short form: "2026-01-15 10:23"
fn shorten_ts(ts: &str) -> String {
    // Handle ISO 8601 like "2026-01-15T10:23:45Z" or "2026-01-15 10:23:45 +0000"
    let s = ts.replace('T', " ");
    // Take up to 16 chars: "2026-01-15 10:23"
    s.chars().take(16).collect()
}
