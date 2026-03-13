use ratatui::style::{Color, Modifier, Style};

pub const NERV_GREEN: Color = Color::Rgb(57, 255, 20);
pub const NERV_ORANGE: Color = Color::Rgb(255, 107, 0);
pub const NERV_AMBER: Color = Color::Rgb(255, 184, 0);
pub const NERV_RED: Color = Color::Rgb(255, 32, 32);
pub const NERV_PURPLE: Color = Color::Rgb(200, 0, 255);
pub const NERV_DIM_GREEN: Color = Color::Rgb(26, 92, 10);
pub const NERV_WHITE: Color = Color::Rgb(232, 255, 232);
pub const NERV_BLACK: Color = Color::Black;

pub fn status_color(status: &str) -> Color {
    match status {
        "open" => NERV_GREEN,
        "in_progress" => NERV_AMBER,
        "blocked" => NERV_RED,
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
    Style::default().fg(NERV_GREEN).bg(NERV_BLACK)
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

pub fn dim_style() -> Style {
    Style::default().fg(NERV_DIM_GREEN).bg(NERV_BLACK)
}

pub fn border_style() -> Style {
    Style::default().fg(NERV_GREEN)
}

pub fn border_focused_style() -> Style {
    Style::default().fg(NERV_ORANGE)
}
