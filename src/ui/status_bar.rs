use ratatui::{
    layout::{Alignment, Rect},
    style::{Modifier, Style},
    text::{Line, Span},
    widgets::{Block, BorderType, Borders, Paragraph},
    Frame,
};

use crate::app::{App, AppMode, PendingAction, ViewMode};
use super::theme::*;

pub fn render(frame: &mut Frame, area: Rect, app: &App) {
    let content = if app.mode == AppMode::Creating {
        Line::from(Span::styled(
            " [ CREATE MODE ] Tab:next  Shift+Tab:prev  Ctrl+S:submit  Esc:cancel",
            dim_style(),
        ))
    } else if app.search_mode {
        Line::from(vec![
            Span::styled(" SEARCH: ", title_style()),
            Span::styled(app.search.clone(), default_style()),
            Span::styled("█", default_style()),
            Span::styled("  [Esc] cancel", dim_style()),
        ])
    } else if let Some(ref pi) = app.preset_input {
        if pi.overwrite_confirm {
            Line::from(vec![
                Span::styled(" Overwrite '", default_style().fg(NERV_AMBER)),
                Span::styled(
                    pi.name.clone(),
                    default_style().fg(NERV_ORANGE).add_modifier(Modifier::BOLD),
                ),
                Span::styled("'? ", default_style().fg(NERV_AMBER)),
                Span::styled("[y] yes  [n] cancel", dim_style()),
            ])
        } else {
            Line::from(vec![
                Span::styled(" Save preset as: ", title_style()),
                Span::styled(pi.name.clone(), default_style()),
                Span::styled("█", default_style()),
                Span::styled("  [Enter] save  [Esc] cancel", dim_style()),
            ])
        }
    } else if app.show_preset_picker {
        Line::from(Span::styled(
            " j/k:nav  Enter:load  d:delete  Esc:close",
            dim_style(),
        ))
    } else if let Some(ref action) = app.pending_action {
        match action {
            PendingAction::Claim(id) => Line::from(vec![
                Span::styled(" Claim ", default_style().fg(NERV_AMBER)),
                Span::styled(id.clone(), default_style().add_modifier(Modifier::BOLD)),
                Span::styled("?  ", default_style()),
                Span::styled("[y] confirm  [n] cancel", dim_style()),
            ]),
            PendingAction::Close(id) => Line::from(vec![
                Span::styled(" Close ", default_style().fg(NERV_AMBER)),
                Span::styled(id.clone(), default_style().add_modifier(Modifier::BOLD)),
                Span::styled("?  ", default_style()),
                Span::styled("[y] confirm  [r] add reason  [n] cancel", dim_style()),
            ]),
            PendingAction::CloseWithReason(id, input) => Line::from(vec![
                Span::styled(" Close ", default_style().fg(NERV_AMBER)),
                Span::styled(id.clone(), default_style().add_modifier(Modifier::BOLD)),
                Span::styled(" reason: ", default_style().fg(NERV_AMBER)),
                Span::styled(input.clone(), default_style()),
                Span::styled("█  [Enter] submit  [Esc] cancel", dim_style()),
            ]),
            PendingAction::Reopen(id) => Line::from(vec![
                Span::styled(" Reopen ", default_style().fg(NERV_AMBER)),
                Span::styled(id.clone(), default_style().add_modifier(Modifier::BOLD)),
                Span::styled("?  ", default_style()),
                Span::styled("[y] confirm  [n] cancel", dim_style()),
            ]),
        }
    } else if let Some(ref msg) = app.status_message {
        Line::from(vec![
            Span::styled(" ✓ ", Style::default().fg(NERV_GREEN)),
            Span::styled(msg.clone(), default_style().fg(NERV_WHITE)),
            Span::styled("  [R] refresh", dim_style()),
        ])
    } else if let Some(ref msg) = app.message {
        Line::from(Span::styled(
            format!(" {}", msg),
            default_style().fg(NERV_GREEN),
        ))
    } else if let Some(ref err) = app.error {
        Line::from(vec![
            Span::styled(" ✖ ERROR: ", default_style().fg(NERV_RED)),
            Span::styled(err.clone(), default_style().fg(NERV_RED)),
            Span::styled("  [R] retry", dim_style()),
        ])
    } else if app.loading {
        Line::from(Span::styled(
            " [ SYNCING WITH MAGI... ]",
            default_style().fg(NERV_AMBER),
        ))
    } else {
        let hint = match app.view_mode {
            ViewMode::Comments => {
                " j/k↕  Tab⇄  a:ADD  C:timeline  R:REFRESH  /:SEARCH  g/G:TOP/BOT  n:NEW  q:QUIT"
            }
            ViewMode::Timeline => {
                " j/k↕  Tab⇄  C:detail  R:REFRESH  /:SEARCH  g/G:TOP/BOT  n:NEW  q:QUIT"
            }
            _ => {
                " j/k↕  SPC:expand  f:status  s:sort  p:pri  t:type  W:save  P:presets  1-9:load  v:graph  q:QUIT"
            }
        };
        Line::from(Span::styled(hint, dim_style()))
    };

    let block = Block::default()
        .borders(Borders::ALL)
        .border_type(BorderType::Thick)
        .border_style(border_style())
        .style(default_style());

    let para = Paragraph::new(content)
        .block(block)
        .alignment(Alignment::Left);

    frame.render_widget(para, area);
}
