use ratatui::{
    layout::{Alignment, Rect},
    style::{Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Borders, Paragraph},
    Frame,
};

use crate::app::{App, AppMode, LabelInputMode, PendingAction, ViewMode};
use super::theme::*;

pub fn render(frame: &mut Frame, area: Rect, app: &App) {
    let (content, border_st) = if let Some(ref action) = app.pending_action {
        (confirm_bar_content(action), Style::default().fg(NERV_SOFT_AMBER))
    } else if let Some(ref input) = app.label_input {
        (label_input_content(input), Style::default().fg(NERV_SOFT_GREEN))
    } else if let Some(ref pi) = app.preset_input {
        let line = if pi.overwrite_confirm {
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
        };
        (line, Style::default().fg(NERV_SOFT_AMBER))
    } else if app.show_preset_picker {
        (
            Line::from(Span::styled(
                " j/k:nav  Enter:load  d:delete  Esc:close",
                dim_style(),
            )),
            border_style(),
        )
    } else if app.mode == AppMode::Creating {
        (
            Line::from(Span::styled(
                " create  tab next  shift+tab prev  ctrl+s submit  esc cancel",
                dim_style(),
            )),
            border_style(),
        )
    } else if app.mode == AppMode::Editing {
        (
            Line::from(Span::styled(
                " [ EDIT MODE ] Tab:next  Shift+Tab:prev  ←/→:cycle  Ctrl+S:submit  Esc:cancel",
                dim_style(),
            )),
            border_style(),
        )
    } else if let Some((ref msg, is_success, _)) = app.action_message {
        let color = if is_success { NERV_SOFT_GREEN } else { NERV_SOFT_RED };
        (
            Line::from(Span::styled(format!(" {}", msg), steel_style().fg(color))),
            border_style(),
        )
    } else if app.search_mode {
        (
            Line::from(vec![
                Span::styled(" / ", title_style()),
                Span::styled(app.search.clone(), content_style()),
                Span::styled("█", default_style()),
                Span::styled("  esc cancel", dim_style()),
            ]),
            border_style(),
        )
    } else if let Some(ref msg) = app.status_message {
        (
            Line::from(vec![
                Span::styled(" ✓ ", steel_style().fg(NERV_SOFT_GREEN)),
                Span::styled(msg.clone(), content_style()),
                Span::styled("  r refresh", dim_style()),
            ]),
            border_style(),
        )
    } else if let Some(ref msg) = app.message {
        (
            Line::from(Span::styled(format!(" {}", msg), default_style())),
            border_style(),
        )
    } else if let Some(ref err) = app.error {
        (
            Line::from(vec![
                Span::styled(" error  ", steel_style().fg(NERV_SOFT_RED)),
                Span::styled(err.clone(), content_style().fg(NERV_SOFT_RED)),
                Span::styled("  r retry", dim_style()),
            ]),
            border_style(),
        )
    } else if app.loading {
        (
            Line::from(Span::styled(
                " syncing…",
                default_style().fg(NERV_SOFT_AMBER),
            )),
            border_style(),
        )
    } else if app.has_active_filters() {
        (
            Line::from(vec![
                Span::styled(" filters active  ", steel_style().fg(NERV_SOFT_AMBER)),
                Span::styled("s sort  p priority  t type  @ mine  ! due  # label  ", dim_style()),
                Span::styled("esc reset", steel_style().fg(NERV_SOFT_AMBER)),
            ]),
            border_style(),
        )
    } else {
        let hint = match app.view_mode {
            ViewMode::Comments => " j/k↕  Tab⇄  a:ADD  C:timeline  R:refresh  /:search  g/G:top/bot  n:new  q:quit",
            ViewMode::Timeline => " j/k↕  Tab⇄  C:detail  R:refresh  /:search  g/G:top/bot  n:new  q:quit",
            _ => " ↑↓ navigate  space expand  tab focus  / search  f filter  s sort  v graph  r refresh  c claim  x close  e edit  n new  q quit",
        };
        (Line::from(Span::styled(hint, dim_style())), border_style())
    };

    let block = Block::default()
        .borders(Borders::TOP)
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
            Span::styled(" + label  ", steel_style()),
            Span::styled(input.text.clone(), content_style()),
            Span::styled("█", default_style()),
            Span::styled("  tab complete  ↑↓ suggest  enter add  esc cancel", dim_style()),
        ]),
        LabelInputMode::RemoveSelect => Line::from(vec![
            Span::styled(" - label  ", steel_style()),
            Span::styled(
                if !input.suggestions.is_empty() {
                    input.suggestions.get(input.suggestion_idx)
                        .cloned()
                        .unwrap_or_default()
                } else {
                    String::new()
                },
                content_style().fg(NERV_ORANGE).add_modifier(ratatui::style::Modifier::BOLD),
            ),
            Span::styled("  ↑↓ select  enter remove  esc cancel", dim_style()),
        ]),
        LabelInputMode::Filter => Line::from(vec![
            Span::styled(" # filter  ", steel_style()),
            Span::styled(input.text.clone(), content_style()),
            Span::styled("█", default_style()),
            Span::styled("  tab complete  ↑↓ suggest  enter apply  esc cancel", dim_style()),
        ]),
    }
}

fn confirm_bar_content(action: &PendingAction) -> Line<'static> {
    match action {
        PendingAction::Claim(id) => {
            Line::from(vec![
                Span::styled(" claim ", steel_style().fg(NERV_SOFT_AMBER)),
                Span::styled(id.clone(), content_style().fg(NERV_ORANGE)),
                Span::styled("  ", dim_style()),
                Span::styled("y", content_style().fg(NERV_SOFT_GREEN)),
                Span::styled(" yes  ", dim_style()),
                Span::styled("n", content_style().fg(NERV_SOFT_RED)),
                Span::styled(" no  ", dim_style()),
                Span::styled("esc cancel", dim_style()),
            ])
        }
        PendingAction::Close(id) => {
            Line::from(vec![
                Span::styled(" close ", steel_style().fg(NERV_SOFT_AMBER)),
                Span::styled(id.clone(), content_style().fg(NERV_ORANGE)),
                Span::styled("  ", dim_style()),
                Span::styled("y", content_style().fg(NERV_SOFT_GREEN)),
                Span::styled(" yes  ", dim_style()),
                Span::styled("n", content_style().fg(NERV_SOFT_RED)),
                Span::styled(" no  ", dim_style()),
                Span::styled("r", content_style().fg(NERV_SOFT_AMBER)),
                Span::styled(" reason  ", dim_style()),
                Span::styled("esc cancel", dim_style()),
            ])
        }
        PendingAction::CloseWithReason(id, reason) => Line::from(vec![
            Span::styled(" close ", steel_style().fg(NERV_SOFT_AMBER)),
            Span::styled(id.clone(), content_style().fg(NERV_ORANGE)),
            Span::styled("  reason: ", steel_style()),
            Span::styled(reason.clone(), content_style()),
            Span::styled("█  ", default_style()),
            Span::styled("enter", content_style().fg(NERV_SOFT_GREEN)),
            Span::styled(" submit  ", dim_style()),
            Span::styled("esc cancel", dim_style()),
        ]),
        PendingAction::Reopen(id) => {
            Line::from(vec![
                Span::styled(" reopen ", steel_style().fg(NERV_SOFT_AMBER)),
                Span::styled(id.clone(), content_style().fg(NERV_ORANGE)),
                Span::styled("  ", dim_style()),
                Span::styled("y", content_style().fg(NERV_SOFT_GREEN)),
                Span::styled(" yes  ", dim_style()),
                Span::styled("n", content_style().fg(NERV_SOFT_RED)),
                Span::styled(" no  ", dim_style()),
                Span::styled("esc cancel", dim_style()),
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
