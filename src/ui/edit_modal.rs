use ratatui::{
    layout::{Constraint, Direction, Layout, Rect},
    style::{Modifier, Style},
    text::{Line, Span},
    widgets::{Block, BorderType, Borders, Clear, Paragraph, Wrap},
    Frame,
};

use crate::app::{App, AppMode, EditField, EditForm, ISSUE_TYPES, PRIORITIES, STATUS_VALUES};
use super::theme::*;

pub fn render(frame: &mut Frame, app: &App) {
    if app.mode != AppMode::Editing {
        return;
    }
    let form = match &app.edit_form {
        Some(f) => f,
        None => return,
    };

    let area = centered_rect(62, 82, frame.area());
    frame.render_widget(Clear, area);

    let title = format!(" ◆ EDIT BEAD — {} ", form.task_id);
    let block = Block::default()
        .title(Span::styled(title, title_style()))
        .borders(Borders::ALL)
        .border_type(BorderType::Double)
        .border_style(border_focused_style())
        .style(default_style());

    let inner = block.inner(area);
    frame.render_widget(block, area);

    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Min(0),    // fields
            Constraint::Length(1), // footer
        ])
        .split(inner);

    render_fields(frame, chunks[0], form);
    render_footer(frame, chunks[1], form);
}

fn render_fields(frame: &mut Frame, area: Rect, form: &EditForm) {
    let rows = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(1), // Title
            Constraint::Length(1), // Type
            Constraint::Length(1), // Priority
            Constraint::Length(1), // Status
            Constraint::Length(1), // Parent
            Constraint::Length(1), // Labels
            Constraint::Length(1), // Assignee
            Constraint::Length(1), // blank separator
            Constraint::Min(3),    // Description
        ])
        .split(area);

    render_text_field(
        frame, rows[0], "TITLE    ", &form.title, form.title_cursor,
        form.focused_field == EditField::Title, true,
    );
    render_cycle_field(
        frame, rows[1], "TYPE     ", ISSUE_TYPES, form.issue_type_idx,
        form.focused_field == EditField::IssueType,
    );
    render_cycle_field(
        frame, rows[2], "PRIORITY ", PRIORITIES, form.priority_idx,
        form.focused_field == EditField::Priority,
    );
    render_cycle_field(
        frame, rows[3], "STATUS   ", STATUS_VALUES, form.status_idx,
        form.focused_field == EditField::Status,
    );
    render_text_field(
        frame, rows[4], "PARENT   ", &form.parent, form.parent_cursor,
        form.focused_field == EditField::Parent, false,
    );
    render_text_field(
        frame, rows[5], "LABELS   ", &form.labels, form.labels_cursor,
        form.focused_field == EditField::Labels, false,
    );
    render_text_field(
        frame, rows[6], "ASSIGNEE ", &form.assignee, form.assignee_cursor,
        form.focused_field == EditField::Assignee, false,
    );
    // rows[7] is a blank separator
    render_desc_field(
        frame, rows[8], &form.description, form.desc_cursor,
        form.focused_field == EditField::Description,
    );
}

fn render_text_field(
    frame: &mut Frame,
    area: Rect,
    label: &str,
    value: &str,
    cursor: usize,
    focused: bool,
    required: bool,
) {
    let label_style = if focused { title_style() } else { dim_style() };

    let mut spans: Vec<Span> = vec![Span::styled(format!(" {}", label), label_style)];
    if required {
        spans.push(Span::styled("*", Style::default().fg(NERV_RED)));
        spans.push(Span::styled(" ", default_style()));
    } else {
        spans.push(Span::styled(" ", default_style()));
    }

    if focused {
        let chars: Vec<char> = value.chars().collect();
        let clamped = cursor.min(chars.len());
        let before: String = chars[..clamped].iter().collect();
        let after: String = chars[clamped..].iter().collect();
        spans.push(Span::styled(before, default_style().fg(NERV_WHITE)));
        spans.push(Span::styled(
            "█",
            Style::default().fg(NERV_GREEN).add_modifier(Modifier::SLOW_BLINK),
        ));
        spans.push(Span::styled(after, default_style().fg(NERV_WHITE)));
    } else if value.is_empty() {
        spans.push(Span::styled("─", dim_style()));
    } else {
        spans.push(Span::styled(value.to_string(), default_style().fg(NERV_WHITE)));
    }

    frame.render_widget(Paragraph::new(Line::from(spans)).style(default_style()), area);
}

fn render_cycle_field(
    frame: &mut Frame,
    area: Rect,
    label: &str,
    options: &[&str],
    idx: usize,
    focused: bool,
) {
    let label_style = if focused { title_style() } else { dim_style() };
    let value = options.get(idx).copied().unwrap_or("?");

    let spans = if focused {
        vec![
            Span::styled(format!(" {} ", label), label_style),
            Span::styled("◄ ", dim_style()),
            Span::styled(
                value.to_string(),
                default_style().fg(NERV_WHITE).add_modifier(Modifier::BOLD),
            ),
            Span::styled(" ►", dim_style()),
            Span::styled("  ←/→ or h/l", dim_style()),
        ]
    } else {
        vec![
            Span::styled(format!(" {} ", label), label_style),
            Span::styled(value.to_string(), default_style().fg(NERV_WHITE)),
        ]
    };

    frame.render_widget(
        Paragraph::new(Line::from(spans)).style(default_style()),
        area,
    );
}

fn render_desc_field(
    frame: &mut Frame,
    area: Rect,
    value: &str,
    cursor: usize,
    focused: bool,
) {
    let label_style = if focused { title_style() } else { dim_style() };
    let border_style = if focused { border_focused_style() } else { dim_style() };

    let block = Block::default()
        .title(Span::styled(" DESC ", label_style))
        .borders(Borders::TOP)
        .border_style(border_style)
        .style(default_style());

    let inner = block.inner(area);
    frame.render_widget(block, area);

    if focused {
        let chars: Vec<char> = value.chars().collect();
        let clamped = cursor.min(chars.len());
        let before: String = chars[..clamped].iter().collect();
        let after: String = chars[clamped..].iter().collect();
        let text = format!("{}█{}", before, after);
        frame.render_widget(
            Paragraph::new(text)
                .style(default_style().fg(NERV_WHITE))
                .wrap(Wrap { trim: false }),
            inner,
        );
    } else {
        let display = if value.is_empty() {
            "─".to_string()
        } else {
            value.to_string()
        };
        frame.render_widget(
            Paragraph::new(display)
                .style(if value.is_empty() { dim_style() } else { default_style().fg(NERV_WHITE) })
                .wrap(Wrap { trim: false }),
            inner,
        );
    }
}

fn render_footer(frame: &mut Frame, area: Rect, form: &EditForm) {
    let content = if let Some(ref err) = form.error {
        Line::from(vec![
            Span::styled(" ✖ ", Style::default().fg(NERV_RED)),
            Span::styled(err.clone(), Style::default().fg(NERV_RED)),
        ])
    } else if form.submitting {
        Line::from(Span::styled(
            " [ UPDATING... ]",
            default_style().fg(NERV_AMBER),
        ))
    } else {
        Line::from(Span::styled(
            " Tab:next  Shift+Tab:prev  ←/→:cycle  Ctrl+S:submit  Esc:cancel",
            dim_style(),
        ))
    };

    frame.render_widget(Paragraph::new(content).style(default_style()), area);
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
