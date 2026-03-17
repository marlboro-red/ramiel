use ratatui::{
    layout::{Constraint, Direction, Layout, Rect},
    style::Modifier,
    text::{Line, Span},
    widgets::{
        Block, BorderType, Borders, Gauge, Paragraph, Sparkline, Wrap,
    },
    Frame,
};

use crate::app::{App, Focus};
use super::theme::*;

pub fn render(frame: &mut Frame, area: Rect, app: &App) {
    let focused = app.focus == Focus::Right;
    let border_st = if focused {
        border_focused_style()
    } else {
        border_style()
    };

    let block = Block::default()
        .title(Span::styled(" VELOCITY ", title_style()))
        .borders(Borders::ALL)
        .border_type(BorderType::Thick)
        .border_style(border_st)
        .style(default_style());

    match &app.velocity_metrics {
        None => {
            let para = Paragraph::new(Line::from(Span::styled(
                "  [ loading velocity data... ]",
                dim_style().add_modifier(Modifier::ITALIC),
            )))
            .block(block);
            frame.render_widget(para, area);
        }
        Some(metrics) => {
            let inner = block.inner(area);
            frame.render_widget(block, area);

            // Split into sections: sparkline, stats, epic burndown
            let epic_count = metrics.epic_burndown.len().min(6) as u16;
            let epic_height = if epic_count > 0 { epic_count * 2 + 2 } else { 0 };

            let sections = Layout::default()
                .direction(Direction::Vertical)
                .constraints([
                    Constraint::Length(6),          // sparkline
                    Constraint::Length(7),          // summary stats
                    Constraint::Length(epic_height), // epic burndown
                    Constraint::Min(0),             // spacer
                ])
                .split(inner);

            render_sparkline(frame, sections[0], metrics);
            render_stats(frame, sections[1], metrics);
            if epic_count > 0 {
                render_burndown(frame, sections[2], metrics);
            }
        }
    }
}

fn render_sparkline(
    frame: &mut Frame,
    area: Rect,
    metrics: &crate::models::VelocityMetrics,
) {
    let data = &metrics.weekly_throughput;
    if data.is_empty() {
        return;
    }

    let label = format!(
        " Throughput (last {} wks, avg {:.1}/wk) ",
        data.len(),
        metrics.throughput_avg,
    );

    let sparkline = Sparkline::default()
        .block(
            Block::default()
                .title(Span::styled(label, steel_style()))
                .borders(Borders::NONE),
        )
        .data(data)
        .style(default_style().fg(NERV_SOFT_GREEN));

    frame.render_widget(sparkline, area);
}

fn render_stats(
    frame: &mut Frame,
    area: Rect,
    metrics: &crate::models::VelocityMetrics,
) {
    let mut lines: Vec<Line> = Vec::new();
    lines.push(Line::raw(""));

    // Backlog trend
    let (arrow, color) = if metrics.backlog_delta > 0 {
        ("^", NERV_SOFT_RED)
    } else if metrics.backlog_delta < 0 {
        ("v", NERV_SOFT_GREEN)
    } else {
        ("-", NERV_STEEL)
    };
    lines.push(Line::from(vec![
        Span::styled("  Backlog trend  ", steel_style()),
        Span::styled(
            format!("{} {:+}", arrow, metrics.backlog_delta),
            content_style().fg(color).add_modifier(Modifier::BOLD),
        ),
        Span::styled(
            if metrics.backlog_delta > 0 {
                "  (growing)"
            } else if metrics.backlog_delta < 0 {
                "  (shrinking)"
            } else {
                "  (stable)"
            },
            dim_style(),
        ),
    ]));

    // Lead time
    let lt_arrow = if metrics.avg_lead_time_hours < metrics.prev_avg_lead_time_hours * 0.9 {
        ("v", NERV_SOFT_GREEN) // improving
    } else if metrics.avg_lead_time_hours > metrics.prev_avg_lead_time_hours * 1.1 {
        ("^", NERV_SOFT_RED) // worsening
    } else {
        ("-", NERV_STEEL) // stable
    };
    let avg_display = format_duration(metrics.avg_lead_time_hours);
    let p90_display = format_duration(metrics.p90_lead_time_hours);
    lines.push(Line::from(vec![
        Span::styled("  Avg lead time  ", steel_style()),
        Span::styled(
            avg_display,
            content_style().add_modifier(Modifier::BOLD),
        ),
        Span::styled(format!("  {}", lt_arrow.0), content_style().fg(lt_arrow.1)),
    ]));
    lines.push(Line::from(vec![
        Span::styled("  P90 lead time  ", steel_style()),
        Span::styled(p90_display, content_style()),
    ]));

    lines.push(Line::raw(""));

    let para = Paragraph::new(lines).wrap(Wrap { trim: false });
    frame.render_widget(para, area);
}

fn render_burndown(
    frame: &mut Frame,
    area: Rect,
    metrics: &crate::models::VelocityMetrics,
) {
    let mut lines: Vec<Line> = Vec::new();
    lines.push(Line::from(Span::styled(
        "  Epic Burndown",
        steel_style().add_modifier(Modifier::BOLD),
    )));
    lines.push(Line::raw(""));

    // Render epic title lines first, then use gauge widgets
    let para = Paragraph::new(lines);
    frame.render_widget(para, Rect { height: 2, ..area });

    let epic_area = Rect {
        y: area.y + 2,
        height: area.height.saturating_sub(2),
        ..area
    };

    let epics: Vec<&(String, String, f64)> = metrics.epic_burndown.iter().take(6).collect();
    if epics.is_empty() {
        return;
    }

    let constraints: Vec<Constraint> = epics.iter().map(|_| Constraint::Length(2)).collect();
    let rows = Layout::default()
        .direction(Direction::Vertical)
        .constraints(constraints)
        .split(epic_area);

    for (i, (id, title, pct)) in epics.iter().enumerate() {
        if i >= rows.len() {
            break;
        }
        // Truncate title to fit
        let max_title = 30;
        let display_title = if title.len() > max_title {
            format!("{}...", &title[..max_title - 3])
        } else {
            title.clone()
        };
        let label = format!(" {} {} ({:.0}%) ", id, display_title, pct);

        let color = if *pct >= 100.0 {
            NERV_PURPLE
        } else if *pct >= 50.0 {
            NERV_SOFT_GREEN
        } else {
            NERV_SOFT_AMBER
        };

        let gauge = Gauge::default()
            .block(Block::default().borders(Borders::NONE))
            .gauge_style(default_style().fg(color))
            .label(Span::styled(label, content_style()))
            .ratio((*pct / 100.0).min(1.0));

        frame.render_widget(gauge, rows[i]);
    }
}

/// Format hours into a human-readable duration string.
fn format_duration(hours: f64) -> String {
    if hours < 1.0 {
        format!("{:.0}m", hours * 60.0)
    } else if hours < 24.0 {
        format!("{:.1}h", hours)
    } else {
        let days = hours / 24.0;
        format!("{:.1}d", days)
    }
}
