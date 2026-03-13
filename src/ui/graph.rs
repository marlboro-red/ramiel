use std::collections::HashSet;

use ratatui::{
    layout::Rect,
    style::Modifier,
    text::{Line, Span},
    widgets::{Block, Borders, Paragraph},
    Frame,
};

use crate::app::{App, Focus};
use crate::models::{DepTask, Task, TaskDetail};
use super::theme::*;

const H_GAP: usize = 3;

pub fn render(frame: &mut Frame, area: Rect, app: &App) {
    let focused = app.focus == Focus::Right;
    let border_st = if focused {
        border_focused_style()
    } else {
        border_style()
    };

    let block = Block::default()
        .title(Span::styled(" graph ", steel_style()))
        .borders(Borders::ALL)
        .border_style(border_st)
        .style(default_style());

    let task = match app.selected_task() {
        Some(t) => t,
        None => {
            frame.render_widget(
                Paragraph::new(Line::from(Span::styled("  no task selected", dim_style())))
                    .block(block),
                area,
            );
            return;
        }
    };

    let display_st = app.display_status(&task);
    let inner_w = area.width.saturating_sub(4) as usize;
    let blocked_ids = app.blocked_ids();

    let lines = match &app.detail {
        Some(detail) => build_graph(&task, display_st, detail, inner_w, &blocked_ids),
        None => vec![
            Line::raw(""),
            Line::from(Span::styled(
                "  [ fetching... ]",
                dim_style().add_modifier(Modifier::SLOW_BLINK),
            )),
        ],
    };

    let para = Paragraph::new(lines)
        .block(block)
        .scroll((app.detail_scroll, 0));

    frame.render_widget(para, area);
}

fn dep_status(dep: &DepTask, blocked_ids: &HashSet<String>) -> &'static str {
    let raw = dep.status.as_deref().unwrap_or("open");
    if raw == "open" && blocked_ids.contains(dep.id.as_str()) {
        "blocked"
    } else {
        match raw {
            "open" => "open",
            "in_progress" => "in_progress",
            "closed" => "closed",
            "blocked" => "blocked",
            _ => "open",
        }
    }
}

fn build_graph(
    task: &Task,
    display_st: &str,
    detail: &TaskDetail,
    inner_w: usize,
    blocked_ids: &HashSet<String>,
) -> Vec<Line<'static>> {
    let deps = detail.dependencies.as_deref().unwrap_or(&[]);

    let blocked_by: Vec<&DepTask> = deps
        .iter()
        .filter(|d| d.dependency_type == "blocks")
        .collect();
    let parents: Vec<&DepTask> = deps
        .iter()
        .filter(|d| d.dependency_type == "parent-child")
        .collect();

    let center = inner_w / 2;
    let mut lines: Vec<Line<'static>> = Vec::new();
    lines.push(Line::raw(""));

    // ── BLOCKED BY (fan-in above current task) ──────────────────────────
    if !blocked_by.is_empty() {
        let n = blocked_by.len();
        let dep_inner = calc_dep_inner(n, inner_w);
        let dep_w = dep_inner + 2;
        let group_w = n * dep_w + n.saturating_sub(1) * H_GAP;

        if n <= 4 && group_w <= inner_w {
            let group_indent = inner_w.saturating_sub(group_w) / 2;
            lines.extend(render_horiz_boxes(&blocked_by, dep_inner, group_indent, blocked_ids));
            lines.extend(render_fan_in(n, dep_w, group_indent, center, "BLOCKS"));
        } else {
            for dep in &blocked_by {
                lines.extend(render_centered_dep_box(dep, inner_w, center, NERV_SOFT_RED, blocked_ids));
            }
            lines.push(spanline(format!("{}│ blocks", spaces(center)), dim_style()));
            lines.push(spanline(format!("{}▼", spaces(center)), dim_style()));
        }
    }

    // ── CURRENT TASK (double border, highlighted) ────────────────────────
    lines.extend(render_current_box(task, display_st, inner_w, center));

    // ── PARENT (below current task) ──────────────────────────────────────
    if !parents.is_empty() {
        lines.push(spanline(format!("{}│", spaces(center)), dim_style()));
        lines.push(spanline(
            format!("{}│ child of", spaces(center)),
            dim_style(),
        ));
        lines.push(spanline(format!("{}▼", spaces(center)), dim_style()));
        for parent in &parents {
            lines.extend(render_centered_dep_box(parent, inner_w, center, NERV_SOFT_GREEN, blocked_ids));
        }
    }

    if blocked_by.is_empty() && parents.is_empty() {
        lines.push(Line::raw(""));
        lines.push(Line::from(Span::styled(
            "  (no dependencies)",
            dim_style(),
        )));
    }

    lines.push(Line::raw(""));
    lines.push(spanline(
        "  ─────────────────────────────────────".to_string(),
        dim_style(),
    ));
    lines.push(spanline("  v toggle detail".to_string(), dim_style()));
    lines
}

/// Calculate inner width for horizontally-laid-out dep boxes.
fn calc_dep_inner(n: usize, inner_w: usize) -> usize {
    let gaps = if n > 1 { (n - 1) * H_GAP } else { 0 };
    let avail = inner_w.saturating_sub(gaps + n * 2);
    (avail / n).min(44).max(16)
}

// ─── Horizontal boxes (fan-in layout), centered ─────────────────────────────

fn render_horiz_boxes(
    deps: &[&DepTask],
    dep_inner: usize,
    indent: usize,
    blocked_ids: &HashSet<String>,
) -> Vec<Line<'static>> {
    let mut row0: Vec<Span<'static>> = vec![Span::raw(spaces(indent))];
    let mut row1: Vec<Span<'static>> = vec![Span::raw(spaces(indent))];
    let mut row2: Vec<Span<'static>> = vec![Span::raw(spaces(indent))];
    let mut row3: Vec<Span<'static>> = vec![Span::raw(spaces(indent))];

    for (i, dep) in deps.iter().enumerate() {
        if i > 0 {
            let gap = spaces(H_GAP);
            row0.push(Span::raw(gap.clone()));
            row1.push(Span::raw(gap.clone()));
            row2.push(Span::raw(gap.clone()));
            row3.push(Span::raw(gap));
        }

        let st = dep_status(dep, blocked_ids);
        let st_lbl = format!("[{}]", status_label(st));
        let st_col = status_color(st);

        // Row 0: ╭────────────────╮
        let is_closed = dep_status(dep, blocked_ids) == "closed";
        let box_dim = if is_closed { dim_style() } else { steel_style() };
        row0.push(Span::styled(
            format!("╭{}╮", "─".repeat(dep_inner)),
            box_dim,
        ));

        // Row 1: │ id [STATUS]   │
        let id_tag = format!(" {} {}", dep.id, st_lbl);
        let pad = dep_inner.saturating_sub(dw(&id_tag));
        let id_style = if is_closed { dim_style() } else { default_style().add_modifier(Modifier::BOLD) };
        row1.push(Span::styled("│", box_dim));
        row1.push(Span::styled(
            format!(" {}", dep.id),
            id_style,
        ));
        row1.push(Span::styled(format!(" {}", st_lbl), if is_closed { dim_style() } else { default_style().fg(st_col) }));
        row1.push(Span::raw(spaces(pad)));
        row1.push(Span::styled("│", box_dim));

        // Row 2: │ title truncated │
        let title = dep.title.as_deref().unwrap_or("");
        let trunc = trunc_str(title, dep_inner.saturating_sub(2));
        let tpad = dep_inner.saturating_sub(dw(&trunc) + 1);
        let title_style = if is_closed { dim_style() } else { content_style() };
        row2.push(Span::styled("│", box_dim));
        row2.push(Span::styled(format!(" {}", trunc), title_style));
        row2.push(Span::raw(spaces(tpad)));
        row2.push(Span::styled("│", box_dim));

        // Row 3: ╰────────┬───────╯
        let left_dashes = (dep_inner - 1) / 2;
        let right_dashes = dep_inner - 1 - left_dashes;
        row3.push(Span::styled(
            format!(
                "╰{}┬{}╯",
                "─".repeat(left_dashes),
                "─".repeat(right_dashes)
            ),
            box_dim,
        ));
    }

    vec![
        Line::from(row0),
        Line::from(row1),
        Line::from(row2),
        Line::from(row3),
    ]
}

/// Render fan-in connector lines merging stems into `center`.
fn render_fan_in(
    n: usize,
    dep_w: usize,
    group_indent: usize,
    center: usize,
    label: &str,
) -> Vec<Line<'static>> {
    let stems: Vec<usize> = (0..n)
        .map(|i| group_indent + i * (dep_w + H_GAP) + dep_w / 2)
        .collect();

    let left = stems[0];
    let right = stems[n - 1];

    let mut lines: Vec<Line<'static>> = Vec::new();

    if n == 1 {
        // Single stem — just drop straight to center
        if left == center {
            lines.push(spanline(format!("{}│", spaces(center)), dim_style()));
        } else {
            // Stem then bend to center
            lines.push(spanline(format!("{}│", spaces(left)), dim_style()));
            let (l, r) = if left < center { (left, center) } else { (center, left) };
            let s: String = (0..=r)
                .map(|i| {
                    if i < l { ' ' }
                    else if i == l { if left < center { '└' } else { '┬' } }
                    else if i == r { if left < center { '┬' } else { '┘' } }
                    else { '─' }
                })
                .collect();
            lines.push(spanline(s, dim_style()));
        }
    } else {
        // Stem row: │ at each stem position
        let row_w = right + 1;
        let s: String = (0..row_w)
            .map(|i| if stems.contains(&i) { '│' } else { ' ' })
            .collect();
        lines.push(spanline(s, dim_style()));

        // Merge row: extend from leftmost stem to rightmost, through center
        let merge_left = left.min(center);
        let merge_right = right.max(center);
        let s: String = (0..=merge_right)
            .map(|i| {
                if i < merge_left {
                    ' '
                } else {
                    let is_stem = stems.contains(&i);
                    let is_center = i == center;
                    let is_left = i == merge_left;
                    let is_right = i == merge_right;
                    match (is_left, is_right, is_stem, is_center) {
                        (true, true, _, _) => '│',
                        (true, _, _, true) => '┬',
                        (true, _, _, _) => '└',
                        (_, true, _, true) => '┬',
                        (_, true, _, _) => '┘',
                        (_, _, true, true) => '┼',
                        (_, _, true, _) => '┴',
                        (_, _, _, true) => '┬',
                        _ => '─',
                    }
                }
            })
            .collect();
        lines.push(spanline(s, dim_style()));

        // Center stem + label
        lines.push(spanline(
            format!("{}│ {}", spaces(center), label),
            dim_style(),
        ));
    }

    // Arrow
    lines.push(spanline(format!("{}▼", spaces(center)), dim_style()));
    lines
}

// ─── Current task double-border box, centered ────────────────────────────────

fn render_current_box(
    task: &Task,
    display_st: &str,
    inner_w: usize,
    center: usize,
) -> Vec<Line<'static>> {
    let box_inner = inner_w.saturating_sub(4).min(52);
    let box_total = box_inner + 2;
    let box_indent = center.saturating_sub(box_total / 2);
    let bi = spaces(box_indent);

    let st_col = status_color(display_st);
    let st_lbl = status_label(display_st);
    let prio = task
        .priority
        .map(|p| format!(" P{}", p))
        .unwrap_or_default();

    let id_line = format!(" {} {} [{}]{}", status_icon(display_st), task.id, st_lbl, prio);
    let id_pad = box_inner.saturating_sub(dw(&id_line));
    let title_inner = trunc_str(&task.title, box_inner - 2);
    let title_pad = box_inner.saturating_sub(dw(&title_inner) + 1);

    let orange = title_style();

    vec![
        // ╔══════════════════╗
        Line::from(vec![
            Span::raw(bi.clone()),
            Span::styled(format!("╔{}╗", "═".repeat(box_inner)), orange),
        ]),
        // ║ ● id [STATUS] Px ║
        Line::from(vec![
            Span::raw(bi.clone()),
            Span::styled("║", orange),
            Span::styled(
                format!(" {} ", status_icon(display_st)),
                default_style().fg(st_col),
            ),
            Span::styled(
                task.id.clone(),
                default_style()
                    .add_modifier(Modifier::BOLD)
                    .fg(NERV_ORANGE),
            ),
            Span::styled(
                format!(" [{}]{}", st_lbl, prio),
                default_style().fg(st_col),
            ),
            Span::raw(spaces(id_pad)),
            Span::styled("║", orange),
        ]),
        // ║ title            ║
        Line::from(vec![
            Span::raw(bi.clone()),
            Span::styled("║", orange),
            Span::styled(
                format!(" {}", title_inner),
                default_style().fg(NERV_WHITE),
            ),
            Span::raw(spaces(title_pad)),
            Span::styled("║", orange),
        ]),
        // ╚══════════════════╝
        Line::from(vec![
            Span::raw(bi),
            Span::styled(format!("╚{}╝", "═".repeat(box_inner)), orange),
        ]),
    ]
}

// ─── Centered dep box (for parents / overflow list) ──────────────────────────

fn render_centered_dep_box(
    dep: &DepTask,
    inner_w: usize,
    center: usize,
    accent: ratatui::style::Color,
    blocked_ids: &HashSet<String>,
) -> Vec<Line<'static>> {
    let box_inner = inner_w.saturating_sub(4).min(44);
    let box_total = box_inner + 2;
    let box_indent = center.saturating_sub(box_total / 2);
    let bi = spaces(box_indent);

    let st = dep_status(dep, blocked_ids);
    let st_lbl = format!("[{}]", status_label(st));
    let st_col = status_color(st);

    let id_tag = format!(" {} {}", dep.id, st_lbl);
    let id_pad = box_inner.saturating_sub(dw(&id_tag));
    let title = dep.title.as_deref().unwrap_or("");
    let title_trunc = trunc_str(title, box_inner - 2);
    let title_pad = box_inner.saturating_sub(dw(&title_trunc) + 1);

    let is_closed = st == "closed";
    let bst = if is_closed { dim_style() } else { default_style().fg(accent) };
    let id_style = if is_closed { dim_style() } else { default_style().add_modifier(Modifier::BOLD) };
    let title_style = if is_closed { dim_style() } else { content_style() };
    let st_style = if is_closed { dim_style() } else { default_style().fg(st_col) };

    vec![
        Line::from(vec![
            Span::raw(bi.clone()),
            Span::styled(format!("╭{}╮", "─".repeat(box_inner)), bst),
        ]),
        Line::from(vec![
            Span::raw(bi.clone()),
            Span::styled("│", bst),
            Span::styled(format!(" {}", dep.id), id_style),
            Span::styled(format!(" {}", st_lbl), st_style),
            Span::raw(spaces(id_pad)),
            Span::styled("│", bst),
        ]),
        Line::from(vec![
            Span::raw(bi.clone()),
            Span::styled("│", bst),
            Span::styled(format!(" {}", title_trunc), title_style),
            Span::raw(spaces(title_pad)),
            Span::styled("│", bst),
        ]),
        Line::from(vec![
            Span::raw(bi),
            Span::styled(format!("╰{}╯", "─".repeat(box_inner)), bst),
        ]),
    ]
}

// ─── Helpers ─────────────────────────────────────────────────────────────────

fn spaces(n: usize) -> String {
    " ".repeat(n)
}

fn dw(s: &str) -> usize {
    s.chars().count()
}

fn trunc_str(s: &str, max: usize) -> String {
    let chars: Vec<char> = s.chars().collect();
    if chars.len() <= max {
        s.to_string()
    } else if max == 0 {
        String::new()
    } else {
        let mut result: String = chars[..max.saturating_sub(1)].iter().collect();
        result.push('…');
        result
    }
}

fn spanline(s: String, style: ratatui::style::Style) -> Line<'static> {
    Line::from(Span::styled(s, style))
}
