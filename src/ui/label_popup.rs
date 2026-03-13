use ratatui::{
    layout::Rect,
    text::{Line, Span},
    widgets::{Block, BorderType, Borders, Clear, Paragraph},
    Frame,
};

use crate::app::{App, LabelInputMode};
use super::theme::*;

const MAX_SUGGESTIONS: usize = 6;
const STATUS_BAR_HEIGHT: u16 = 3;

pub fn render(frame: &mut Frame, app: &App) {
    let input = match &app.label_input {
        Some(i) => i,
        None => return,
    };

    if input.suggestions.is_empty() {
        return;
    }

    let area = frame.area();

    match input.mode {
        LabelInputMode::Add | LabelInputMode::Filter => {
            // Render a small suggestion dropdown above the status bar
            let visible = input.suggestions.len().min(MAX_SUGGESTIONS);
            let popup_h = visible as u16 + 2; // +2 for borders
            let popup_w = input.suggestions.iter()
                .take(MAX_SUGGESTIONS)
                .map(|s| s.len() + 6)
                .max()
                .unwrap_or(20)
                .min(50) as u16;

            let popup_y = area.height.saturating_sub(STATUS_BAR_HEIGHT + popup_h);
            let popup_x = 2;
            let popup_w = popup_w.min(area.width.saturating_sub(popup_x + 2));

            let popup_area = Rect::new(popup_x, popup_y, popup_w, popup_h);

            frame.render_widget(Clear, popup_area);

            let items: Vec<Line> = input.suggestions.iter()
                .take(MAX_SUGGESTIONS)
                .enumerate()
                .map(|(i, s)| {
                    if i == input.suggestion_idx {
                        Line::from(Span::styled(
                            format!(" ▶ {} ", s),
                            selected_style(),
                        ))
                    } else {
                        Line::from(Span::styled(
                            format!("   {} ", s),
                            default_style(),
                        ))
                    }
                })
                .collect();

            let block = Block::default()
                .borders(Borders::ALL)
                .border_type(BorderType::Rounded)
                .border_style(border_focused_style())
                .style(default_style());

            let para = Paragraph::new(items).block(block);
            frame.render_widget(para, popup_area);
        }
        LabelInputMode::RemoveSelect => {
            // Render a centered removal selector popup
            let visible = input.suggestions.len().min(MAX_SUGGESTIONS);
            let popup_h = visible as u16 + 4; // +2 borders +1 blank +1 hint
            let popup_w = input.suggestions.iter()
                .take(MAX_SUGGESTIONS)
                .map(|s| s.len() + 8)
                .max()
                .unwrap_or(30)
                .max(40)
                .min(60) as u16;

            let popup_w = popup_w.min(area.width.saturating_sub(4));
            let popup_x = (area.width.saturating_sub(popup_w)) / 2;
            let popup_y = area.height.saturating_sub(STATUS_BAR_HEIGHT + popup_h + 1);

            let popup_area = Rect::new(popup_x, popup_y, popup_w, popup_h);

            frame.render_widget(Clear, popup_area);

            let mut items: Vec<Line> = Vec::new();
            items.push(Line::raw(""));

            for (i, s) in input.suggestions.iter().take(MAX_SUGGESTIONS).enumerate() {
                if i == input.suggestion_idx {
                    items.push(Line::from(Span::styled(
                        format!(" ▶ {} ", s),
                        selected_style(),
                    )));
                } else {
                    items.push(Line::from(Span::styled(
                        format!("   {} ", s),
                        default_style(),
                    )));
                }
            }

            items.push(Line::from(vec![
                Span::styled("  [Enter]", default_style().fg(NERV_RED)),
                Span::styled(":remove  ", dim_style()),
                Span::styled("[Esc]", default_style().fg(NERV_GREEN)),
                Span::styled(":cancel", dim_style()),
            ]));

            let block = Block::default()
                .title(Span::styled(" ─ REMOVE LABEL ─ ", title_style()))
                .borders(Borders::ALL)
                .border_type(BorderType::Thick)
                .border_style(border_focused_style())
                .style(default_style());

            let para = Paragraph::new(items).block(block);
            frame.render_widget(para, popup_area);
        }
    }
}
