use ratatui::{
    layout::{Constraint, Direction, Layout, Rect},
    style::Modifier,
    text::{Line, Span},
    widgets::{Block, BorderType, Borders, Clear, Paragraph, Wrap},
    Frame,
};

use crate::app::{App, Focus};
use super::theme::*;

pub fn render(frame: &mut Frame, area: Rect, app: &App) {
    render_comments_panel(frame, area, app);
    if app.adding_comment {
        render_add_comment_modal(frame, app);
    }
}

fn render_comments_panel(frame: &mut Frame, area: Rect, app: &App) {
    let focused = app.focus == Focus::Right;
    let border_st = if focused {
        border_focused_style()
    } else {
        border_style()
    };

    let selected_id = app.selected_task().map(|t| t.id.clone()).unwrap_or_default();
    let comments = app.comments_cache.get(&selected_id);
    let count = comments.map_or(0, |c| c.len());

    let title = format!(" ◈ COMMENTS: {} ({}) ", selected_id, count);

    let block = Block::default()
        .title(Span::styled(title, title_style()))
        .borders(Borders::ALL)
        .border_type(BorderType::Thick)
        .border_style(border_st)
        .style(default_style());

    match comments {
        None => {
            let para = Paragraph::new(Line::from(Span::styled(
                "  [ loading comments... ]",
                dim_style().add_modifier(Modifier::ITALIC),
            )))
            .block(block);
            frame.render_widget(para, area);
        }
        Some(comments) if comments.is_empty() => {
            let lines = vec![
                Line::raw(""),
                Line::from(Span::styled(
                    "  No comments yet. Press [a] to add one.",
                    dim_style().add_modifier(Modifier::ITALIC),
                )),
            ];
            let para = Paragraph::new(lines).block(block);
            frame.render_widget(para, area);
        }
        Some(comments) => {
            let mut lines: Vec<Line> = Vec::new();

            for comment in comments {
                lines.push(Line::raw(""));

                let author = comment.author.as_deref().unwrap_or("unknown");
                let ts = comment.created_at.as_deref().unwrap_or("");
                lines.push(Line::from(vec![
                    Span::styled(" ┌ ", dim_style()),
                    Span::styled(author.to_string(), default_style().fg(NERV_GREEN)),
                    Span::styled(" · ", dim_style()),
                    Span::styled(ts.to_string(), dim_style()),
                ]));

                if comment.body.is_empty() {
                    lines.push(Line::from(Span::styled(" │ ", dim_style())));
                } else {
                    for body_line in comment.body.lines() {
                        lines.push(Line::from(vec![
                            Span::styled(" │ ", dim_style()),
                            Span::styled(body_line.to_string(), default_style().fg(NERV_WHITE)),
                        ]));
                    }
                }

                lines.push(Line::from(Span::styled(
                    " └────────────────────────────────────",
                    dim_style(),
                )));
            }

            lines.push(Line::raw(""));
            lines.push(Line::from(Span::styled(" [a] Add comment", dim_style())));

            let para = Paragraph::new(lines)
                .block(block)
                .wrap(Wrap { trim: false })
                .scroll((app.detail_scroll, 0));
            frame.render_widget(para, area);
        }
    }
}

fn render_add_comment_modal(frame: &mut Frame, app: &App) {
    let area = centered_rect(55, 40, frame.area());
    frame.render_widget(Clear, area);

    let task_id = app.selected_task().map(|t| t.id.clone()).unwrap_or_default();
    let title = format!(" ADD COMMENT ── {} ", task_id);

    let block = Block::default()
        .title(Span::styled(title, title_style()))
        .borders(Borders::ALL)
        .border_type(BorderType::Thick)
        .border_style(border_focused_style())
        .style(default_style());

    let inner = block.inner(area);
    frame.render_widget(block, area);

    let mut lines: Vec<Line> = Vec::new();
    lines.push(Line::raw(""));

    let input_lines: Vec<&str> = if app.comment_input.is_empty() {
        vec![""]
    } else {
        app.comment_input.lines().collect()
    };

    for (i, line) in input_lines.iter().enumerate() {
        if i == input_lines.len() - 1 {
            lines.push(Line::from(vec![
                Span::styled(format!(" {}", line), default_style().fg(NERV_WHITE)),
                Span::styled("█", default_style().fg(NERV_ORANGE)),
            ]));
        } else {
            lines.push(Line::from(Span::styled(
                format!(" {}", line),
                default_style().fg(NERV_WHITE),
            )));
        }
    }

    lines.push(Line::raw(""));

    if let Some(ref err) = app.comment_error {
        lines.push(Line::from(Span::styled(
            format!(" ✖ {}", err),
            default_style().fg(NERV_RED),
        )));
        lines.push(Line::raw(""));
    }

    lines.push(Line::from(vec![
        Span::styled(" Ctrl+Enter: submit  ", dim_style()),
        Span::styled("Esc: cancel", dim_style()),
    ]));

    let para = Paragraph::new(lines)
        .style(default_style())
        .wrap(Wrap { trim: false });

    frame.render_widget(para, inner);
}

fn centered_rect(percent_x: u16, percent_y: u16, r: Rect) -> Rect {
    let popup_layout = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Percentage((100 - percent_y) / 2),
            Constraint::Percentage(percent_y),
            Constraint::Percentage((100 - percent_y) / 2),
        ])
        .split(r);

    Layout::default()
        .direction(Direction::Horizontal)
        .constraints([
            Constraint::Percentage((100 - percent_x) / 2),
            Constraint::Percentage(percent_x),
            Constraint::Percentage((100 - percent_x) / 2),
        ])
        .split(popup_layout[1])[1]
}
