use ratatui::{
    layout::{Alignment, Rect},
    style::Style,
    text::{Line, Span},
    widgets::{Block, BorderType, Borders, Paragraph},
    Frame,
};

use crate::app::{App, AppMode, LabelInputMode, PendingAction};
use super::theme::*;

pub fn render(frame: &mut Frame, area: Rect, app: &App) {
    let (content, border_st) = if let Some(ref action) = app.pending_action {
        (confirm_bar_content(action), Style::default().fg(NERV_AMBER))
    } else if let Some(ref input) = app.label_input {
        (label_input_content(input), Style::default().fg(NERV_GREEN))
    } else if app.mode == AppMode::Creating {
        (
            Line::from(Span::styled(
                " [ CREATE MODE ] Tab:next  Shift+Tab:prev  Ctrl+S:submit  Esc:cancel",
                dim_style(),
            )),
            border_style(),
        )
    } else if let Some((ref msg, is_success, _)) = app.action_message {
        let color = if is_success { NERV_GREEN } else { NERV_RED };
        (
            Line::from(Span::styled(format!(" {}", msg), default_style().fg(color))),
            border_style(),
        )
    } else if app.search_mode {
        (
            Line::from(vec![
                Span::styled(" SEARCH: ", title_style()),
                Span::styled(app.search.clone(), default_style()),
                Span::styled("█", default_style()),
                Span::styled("  [Esc] cancel", dim_style()),
            ]),
            border_style(),
        )
    } else if let Some(ref msg) = app.status_message {
        (
            Line::from(vec![
                Span::styled(" ✓ ", Style::default().fg(NERV_GREEN)),
                Span::styled(msg.clone(), default_style().fg(NERV_WHITE)),
                Span::styled("  [R] refresh", dim_style()),
            ]),
            border_style(),
        )
    } else if let Some(ref msg) = app.message {
        (
            Line::from(Span::styled(
                format!(" {}", msg),
                default_style().fg(NERV_GREEN),
            )),
            border_style(),
        )
    } else if let Some(ref err) = app.error {
        (
            Line::from(vec![
                Span::styled(" ✖ ERROR: ", default_style().fg(NERV_RED)),
                Span::styled(err.clone(), default_style().fg(NERV_RED)),
                Span::styled("  [R] retry", dim_style()),
            ]),
            border_style(),
        )
    } else if app.loading {
        (
            Line::from(Span::styled(
                " [ SYNCING WITH MAGI... ]",
                default_style().fg(NERV_AMBER),
            )),
            border_style(),
        )
    } else if app.has_active_filters() {
        (
            Line::from(vec![
                Span::styled(" FILTERS ACTIVE — ", default_style().fg(NERV_AMBER)),
                Span::styled("s:sort  S:rev  p:pri  t:type  @:mine  !:due  #:label  ", dim_style()),
                Span::styled("Esc:RESET-FILTERS", default_style().fg(NERV_AMBER)),
            ]),
            border_style(),
        )
    } else {
        let hint = " j/k↕  SPC:expand  Tab⇄  f:FILTER  s:sort  p:pri  t:type  @:mine  !:due  v:GRAPH  C:comments  L:+label  ^L:-label  #:label-filter  R:REFRESH  /:SEARCH  c:CLAIM  x:CLOSE  o:REOPEN  n:NEW  q:ABORT";
        (Line::from(Span::styled(hint, dim_style())), border_style())
    };

    let block = Block::default()
        .borders(Borders::ALL)
        .border_type(BorderType::Thick)
        .border_style(border_st)
        .style(default_style());

    let para = Paragraph::new(content)
        .block(block)
        .alignment(Alignment::Left);

    frame.render_widget(para, area);
}

fn label_input_content(input: &crate::app::LabelInput) -> Line<'static> {
    match input.mode {
        LabelInputMode::Add => Line::from(vec![
            Span::styled(" ADD LABEL: ", title_style()),
            Span::styled(input.text.clone(), default_style().fg(NERV_WHITE)),
            Span::styled("█", default_style().fg(NERV_GREEN)),
            Span::styled("  Tab:complete  ↑↓:suggest  Enter:add  Esc:cancel", dim_style()),
        ]),
        LabelInputMode::RemoveSelect => Line::from(vec![
            Span::styled(" REMOVE LABEL — ", title_style()),
            Span::styled(
                if !input.suggestions.is_empty() {
                    input.suggestions.get(input.suggestion_idx)
                        .cloned()
                        .unwrap_or_default()
                } else {
                    String::new()
                },
                default_style().fg(NERV_ORANGE).add_modifier(ratatui::style::Modifier::BOLD),
            ),
            Span::styled("  ↑↓:select  Enter:remove  Esc:cancel", dim_style()),
        ]),
        LabelInputMode::Filter => Line::from(vec![
            Span::styled(" FILTER BY LABEL: ", title_style()),
            Span::styled(input.text.clone(), default_style().fg(NERV_WHITE)),
            Span::styled("█", default_style().fg(NERV_GREEN)),
            Span::styled("  Tab:complete  ↑↓:suggest  Enter:apply  Esc:cancel", dim_style()),
        ]),
    }
}

fn confirm_bar_content(action: &PendingAction) -> Line<'static> {
    match action {
        PendingAction::Claim(id, title) => {
            let truncated = truncate_title(title, 40);
            Line::from(vec![
                Span::styled(" ⚠ Claim ", default_style().fg(NERV_AMBER)),
                Span::styled(id.clone(), default_style().fg(NERV_ORANGE)),
                Span::styled(format!(" \"{}\"", truncated), default_style().fg(NERV_WHITE)),
                Span::styled("?  ", default_style().fg(NERV_AMBER)),
                Span::styled("[y]", default_style().fg(NERV_GREEN)),
                Span::styled("es  ", dim_style()),
                Span::styled("[n]", default_style().fg(NERV_RED)),
                Span::styled("o  ", dim_style()),
                Span::styled("[Esc] cancel", dim_style()),
            ])
        }
        PendingAction::Close(id, title) => {
            let truncated = truncate_title(title, 35);
            Line::from(vec![
                Span::styled(" ⚠ Close ", default_style().fg(NERV_AMBER)),
                Span::styled(id.clone(), default_style().fg(NERV_ORANGE)),
                Span::styled(format!(" \"{}\"", truncated), default_style().fg(NERV_WHITE)),
                Span::styled("?  ", default_style().fg(NERV_AMBER)),
                Span::styled("[y]", default_style().fg(NERV_GREEN)),
                Span::styled("es  ", dim_style()),
                Span::styled("[n]", default_style().fg(NERV_RED)),
                Span::styled("o  ", dim_style()),
                Span::styled("[r]", default_style().fg(NERV_AMBER)),
                Span::styled("eason  ", dim_style()),
                Span::styled("[Esc] cancel", dim_style()),
            ])
        }
        PendingAction::CloseWithReason(id, title, reason) => Line::from(vec![
            Span::styled(" ⚠ Close ", default_style().fg(NERV_AMBER)),
            Span::styled(
                format!("{} \"{}\"", id, truncate_title(title, 25)),
                default_style().fg(NERV_ORANGE),
            ),
            Span::styled(" — Reason: ", default_style().fg(NERV_AMBER)),
            Span::styled(reason.clone(), default_style().fg(NERV_WHITE)),
            Span::styled("█  ", default_style().fg(NERV_GREEN)),
            Span::styled("[Enter]", default_style().fg(NERV_GREEN)),
            Span::styled(" submit  ", dim_style()),
            Span::styled("[Esc] cancel", dim_style()),
        ]),
        PendingAction::Reopen(id, title) => {
            let truncated = truncate_title(title, 38);
            Line::from(vec![
                Span::styled(" ⚠ Reopen ", default_style().fg(NERV_AMBER)),
                Span::styled(id.clone(), default_style().fg(NERV_ORANGE)),
                Span::styled(format!(" \"{}\"", truncated), default_style().fg(NERV_WHITE)),
                Span::styled("?  ", default_style().fg(NERV_AMBER)),
                Span::styled("[y]", default_style().fg(NERV_GREEN)),
                Span::styled("es  ", dim_style()),
                Span::styled("[n]", default_style().fg(NERV_RED)),
                Span::styled("o  ", dim_style()),
                Span::styled("[Esc] cancel", dim_style()),
            ])
        }
    }
}

fn truncate_title(title: &str, max_len: usize) -> String {
    if title.len() <= max_len {
        title.to_string()
    } else {
        format!("{}…", &title[..max_len.saturating_sub(1)])
    }
}
