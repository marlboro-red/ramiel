use ratatui::{
    layout::{Constraint, Direction, Layout, Rect},
    style::Modifier,
    text::{Line, Span},
    widgets::{Block, Borders, Gauge, Paragraph, Sparkline},
    Frame,
};

use crate::app::App;
use super::theme::*;

pub fn render(frame: &mut Frame, area: Rect, app: &App) {
    let block = Block::default()
        .title(Span::styled(
            " VELOCITY ",
            title_style().add_modifier(Modifier::BOLD),
        ))
        .borders(Borders::ALL)
        .border_style(border_focused_style());

    let inner = block.inner(area);
    frame.render_widget(block, area);

    if app.velocity_loading {
        let loading = Paragraph::new(Line::from(vec![Span::styled(
            "  Loading velocity data...",
            steel_style(),
        )]));
        frame.render_widget(loading, inner);
        return;
    }

    let metrics = match &app.velocity_metrics {
        Some(m) => m,
        None => {
            let msg = Paragraph::new(Line::from(vec![Span::styled(
                "  Press V to load velocity analytics",
                steel_style(),
            )]));
            frame.render_widget(msg, inner);
            return;
        }
    };

    // Layout: sparkline section, summary stats, epic burndown
    let sections = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(5), // throughput sparkline
            Constraint::Length(6), // summary stats
            Constraint::Min(3),   // epic burndown bars
        ])
        .split(inner);

    render_sparkline(frame, sections[0], metrics);
    render_summary(frame, sections[1], metrics);
    render_epic_burndown(frame, sections[2], app);
}

fn render_sparkline(frame: &mut Frame, area: Rect, metrics: &crate::models::VelocityMetrics) {
    let data: Vec<u64> = metrics.weekly_throughput.clone();

    let max_val = data.iter().copied().max().unwrap_or(1).max(1);
    let trend = if metrics.throughput_trending_up { "^" } else { "v" };
    let total_recent: u64 = data.iter().rev().take(4).sum();

    let title_line = format!(
        " Throughput (closed/week, last 8w) {} ~{}/wk ",
        trend,
        total_recent / 4.max(1)
    );

    let block = Block::default()
        .title(Span::styled(title_line, steel_style()))
        .borders(Borders::TOP)
        .border_style(border_style());

    let sparkline = Sparkline::default()
        .block(block)
        .data(&data)
        .max(max_val)
        .style(if metrics.throughput_trending_up {
            default_style().fg(NERV_SOFT_GREEN)
        } else {
            default_style().fg(NERV_SOFT_AMBER)
        });

    frame.render_widget(sparkline, area);
}

fn render_summary(frame: &mut Frame, area: Rect, metrics: &crate::models::VelocityMetrics) {
    let block = Block::default()
        .title(Span::styled(" Summary ", steel_style()))
        .borders(Borders::TOP)
        .border_style(border_style());

    let inner = block.inner(area);
    frame.render_widget(block, area);

    // Backlog trend
    let backlog_arrow = if metrics.backlog_growing { "^ growing" } else { "v shrinking" };
    let backlog_color = if metrics.backlog_growing { NERV_SOFT_RED } else { NERV_SOFT_GREEN };
    let recent_delta: i64 = metrics.weekly_backlog_delta.iter().rev().take(4).sum();

    // Lead time
    let avg_lt = format_duration(metrics.avg_lead_time_hours);
    let p90_lt = format_duration(metrics.p90_lead_time_hours);

    // Weekly throughput sparkline data as text
    let throughput_nums: String = metrics
        .weekly_throughput
        .iter()
        .map(|v| v.to_string())
        .collect::<Vec<_>>()
        .join(" ");

    let lines = vec![
        Line::from(vec![
            Span::styled("  Backlog trend: ", steel_style()),
            Span::styled(
                format!("{} (net {:+})", backlog_arrow, recent_delta),
                default_style().fg(backlog_color),
            ),
        ]),
        Line::from(vec![
            Span::styled("  Lead time avg: ", steel_style()),
            Span::styled(avg_lt, content_style()),
            Span::styled("  p90: ", steel_style()),
            Span::styled(p90_lt, content_style()),
        ]),
        Line::from(vec![
            Span::styled("  Weekly closed: ", steel_style()),
            Span::styled(throughput_nums, content_style()),
        ]),
    ];

    let para = Paragraph::new(lines);
    frame.render_widget(para, inner);
}

fn render_epic_burndown(frame: &mut Frame, area: Rect, app: &App) {
    let block = Block::default()
        .title(Span::styled(" Epic Burndown ", steel_style()))
        .borders(Borders::TOP)
        .border_style(border_style());

    let inner = block.inner(area);
    frame.render_widget(block, area);

    if app.velocity_epics.is_empty() {
        let msg = Paragraph::new(Line::from(vec![Span::styled(
            "  No active epics",
            dim_style(),
        )]));
        frame.render_widget(msg, inner);
        return;
    }

    // One gauge per epic, up to available space
    let max_epics = inner.height as usize;
    let epics: Vec<_> = app.velocity_epics.iter().take(max_epics).collect();

    let constraints: Vec<Constraint> = epics.iter().map(|_| Constraint::Length(1)).collect();
    let rows = Layout::default()
        .direction(Direction::Vertical)
        .constraints(constraints)
        .split(inner);

    for (i, epic) in epics.iter().enumerate() {
        if i >= rows.len() {
            break;
        }

        let pct = if epic.total_children > 0 {
            (epic.closed_children as f64 / epic.total_children as f64 * 100.0) as u16
        } else {
            0
        };

        // Truncate title to fit
        let max_label = 20;
        let title: String = if epic.title.len() > max_label {
            format!("{}...", &epic.title[..max_label - 3])
        } else {
            epic.title.clone()
        };

        let label = format!(
            "  {} {}/{} ({:>3}%)",
            title, epic.closed_children, epic.total_children, pct
        );

        let gauge_color = if pct >= 80 {
            NERV_SOFT_GREEN
        } else if pct >= 40 {
            NERV_SOFT_AMBER
        } else {
            NERV_STEEL
        };

        let gauge = Gauge::default()
            .gauge_style(default_style().fg(gauge_color))
            .label(Span::styled(label, content_style()))
            .percent(pct)
            .use_unicode(true);

        frame.render_widget(gauge, rows[i]);
    }
}

/// Format hours as a human-readable duration string.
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
