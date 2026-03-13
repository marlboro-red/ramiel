use ratatui::style::{Color, Modifier, Style};

// Primary accents — used sparingly for focus/emphasis only
pub const NERV_GREEN: Color = Color::Rgb(57, 255, 20);     // primary accent (focus states only)
pub const NERV_ORANGE: Color = Color::Rgb(255, 107, 0);    // selection, emphasis
pub const NERV_PURPLE: Color = Color::Rgb(200, 0, 255);    // epics/closed
pub const NERV_BLACK: Color = Color::Black;

// Muted variants — body content, less harsh for daily use
pub const NERV_SOFT_GREEN: Color = Color::Rgb(45, 184, 14);  // body text
pub const NERV_SOFT_AMBER: Color = Color::Rgb(204, 149, 0);  // in_progress
pub const NERV_SOFT_RED: Color = Color::Rgb(204, 48, 48);    // blocked
pub const NERV_STEEL: Color = Color::Rgb(143, 168, 143);     // secondary text, borders
pub const NERV_GHOST: Color = Color::Rgb(48, 64, 48);        // ultra-dim, disabled

// Legacy aliases
pub const NERV_AMBER: Color = NERV_SOFT_AMBER;
pub const NERV_RED: Color = NERV_SOFT_RED;
pub const NERV_WHITE: Color = Color::Rgb(212, 229, 212);     // slightly softer than #E8FFE8

pub fn status_color(status: &str) -> Color {
    match status {
        "open" => NERV_SOFT_GREEN,
        "in_progress" => NERV_SOFT_AMBER,
        "blocked" => NERV_SOFT_RED,
        "closed" => NERV_PURPLE,
        _ => NERV_WHITE,
    }
}

pub fn status_label(status: &str) -> &'static str {
    match status {
        "open" => "READY",
        "in_progress" => "PROG",
        "blocked" => "BLOK",
        "closed" => "DONE",
        _ => "????",
    }
}

pub fn status_icon(status: &str) -> &'static str {
    match status {
        "open" => "◇",
        "in_progress" => "◆",
        "blocked" => "▬",
        "closed" => "■",
        _ => "?",
    }
}

pub fn default_style() -> Style {
    Style::default().fg(NERV_SOFT_GREEN).bg(NERV_BLACK)
}

pub fn selected_style() -> Style {
    Style::default()
        .fg(NERV_BLACK)
        .bg(NERV_ORANGE)
        .add_modifier(Modifier::BOLD)
}

pub fn title_style() -> Style {
    Style::default()
        .fg(NERV_ORANGE)
        .add_modifier(Modifier::BOLD)
}

/// Dim: ultra-faint UI chrome (borders, separators)
pub fn dim_style() -> Style {
    Style::default().fg(NERV_GHOST).bg(NERV_BLACK)
}

/// Steel: secondary labels, field keys
pub fn steel_style() -> Style {
    Style::default().fg(NERV_STEEL).bg(NERV_BLACK)
}

/// Content: primary readable text
pub fn content_style() -> Style {
    Style::default().fg(NERV_WHITE).bg(NERV_BLACK)
}

pub fn border_style() -> Style {
    Style::default().fg(NERV_GHOST)
}

pub fn border_focused_style() -> Style {
    Style::default().fg(NERV_ORANGE)
}
