mod popup;
mod tabs;

use std::time::Duration;

use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType, Paragraph};

use crate::app::{App, Severity, TABS, Tab};
use crate::protocol::PROFILES;
use crate::theme::Theme;

pub fn draw(frame: &mut Frame, app: &App) {
    let [header, tabs_row, body, status, keys] = Layout::vertical([
        Constraint::Length(3),
        Constraint::Length(1),
        Constraint::Min(8),
        Constraint::Length(1),
        Constraint::Length(1),
    ])
    .areas(frame.area());

    draw_header(frame, header, app);
    draw_tabs(frame, tabs_row, app);
    match app.tab {
        Tab::Dpi => tabs::dpi(frame, body, app),
        Tab::Lighting => tabs::lighting(frame, body, app),
        Tab::Buttons => tabs::buttons(frame, body, app),
        Tab::Macros => tabs::macros(frame, body, app),
        Tab::Performance => tabs::performance(frame, body, app),
    }
    draw_status(frame, status, app);
    draw_keys(frame, keys, app);

    if app.recording.is_some() {
        popup::recording(frame, app);
    } else if let Some(p) = &app.popup {
        popup::draw(frame, p, app);
    }
}

pub fn panel<'a>(title: impl Into<Line<'a>>, theme: &Theme) -> Block<'a> {
    Block::bordered()
        .border_type(BorderType::Rounded)
        .border_style(Style::new().fg(theme.border))
        .title(
            title
                .into()
                .style(Style::new().fg(theme.primary).add_modifier(Modifier::BOLD)),
        )
}

// a horizontal meter, filled up to value/max
pub fn bar(
    value: u32,
    min: u32,
    max: u32,
    width: usize,
    theme: &Theme,
    active: bool,
) -> Vec<Span<'static>> {
    let span = (max - min).max(1);
    let filled =
        (((value.clamp(min, max) - min) as usize * width) + span as usize / 2) / span as usize;
    let filled = filled.clamp(if value > min { 1 } else { 0 }, width);
    let fill = if active { theme.primary } else { theme.muted };
    vec![
        Span::styled("━".repeat(filled), Style::new().fg(fill)),
        Span::styled("─".repeat(width - filled), Style::new().fg(theme.dim)),
    ]
}

fn draw_header(frame: &mut Frame, area: Rect, app: &App) {
    let theme = &app.theme.theme;
    let mut spans = vec![Span::styled("Profile  ", Style::new().fg(theme.muted))];

    for p in 0..PROFILES {
        let active = app.draft.active_profile as usize == p;
        let label = if active {
            format!(" {} ★ ", p + 1)
        } else {
            format!(" {} ", p + 1)
        };
        let style = if p == app.profile {
            Style::new()
                .fg(theme.on_primary)
                .bg(theme.primary)
                .add_modifier(Modifier::BOLD)
        } else if active {
            Style::new().fg(theme.accent).add_modifier(Modifier::BOLD)
        } else {
            Style::new().fg(theme.text)
        };
        spans.push(Span::styled(label, style));
        spans.push(Span::raw(" "));
    }
    spans.push(Span::styled(
        "   [ ] switch profile · ★ in use on the mouse",
        Style::new().fg(theme.dim),
    ));

    let title = Line::from(vec![
        Span::raw(" cobra-deck "),
        Span::styled("· Redragon M711 Cobra ", Style::new().fg(theme.muted)),
    ]);
    let connected = Line::from(Span::styled(
        format!(" ● {} ", app.mouse.path.display()),
        Style::new().fg(theme.accent),
    ))
    .right_aligned();

    frame.render_widget(
        Paragraph::new(Line::from(spans)).block(panel(title, theme).title(connected)),
        area,
    );
}

fn draw_tabs(frame: &mut Frame, area: Rect, app: &App) {
    let theme = &app.theme.theme;
    let mut spans = vec![Span::raw(" ")];
    for (i, (tab, name)) in TABS.iter().enumerate() {
        let style = if *tab == app.tab {
            Style::new()
                .fg(theme.primary)
                .add_modifier(Modifier::BOLD | Modifier::UNDERLINED)
        } else {
            Style::new().fg(theme.muted)
        };
        spans.push(Span::styled(
            format!("{}", i + 1),
            Style::new().fg(theme.dim),
        ));
        spans.push(Span::styled(format!(" {name}"), style));
        spans.push(Span::raw("    "));
    }
    frame.render_widget(Paragraph::new(Line::from(spans)), area);
}

fn draw_status(frame: &mut Frame, area: Rect, app: &App) {
    let theme = &app.theme.theme;
    let pending = app.pending();

    let mut spans = Vec::new();
    if pending > 0 {
        spans.push(Span::styled(
            format!(" ● {pending} change(s) not on the mouse yet "),
            Style::new()
                .fg(theme.on_primary)
                .bg(theme.accent)
                .add_modifier(Modifier::BOLD),
        ));
        spans.push(Span::styled(
            "  a apply  u undo ",
            Style::new().fg(theme.accent),
        ));
    } else {
        spans.push(Span::styled(
            " ✓ the mouse has these settings ",
            Style::new().fg(theme.muted),
        ));
    }

    if let Some((text, severity, at)) = &app.status {
        // messages fade away after a while, errors stay longer
        let keep = match severity {
            Severity::Error => Duration::from_secs(12),
            _ => Duration::from_secs(6),
        };
        if at.elapsed() < keep {
            let color = match severity {
                Severity::Info => theme.text,
                Severity::Success => theme.primary,
                Severity::Error => theme.error,
            };
            spans.push(Span::styled(format!("  {text}"), Style::new().fg(color)));
        }
    }
    frame.render_widget(Paragraph::new(Line::from(spans)), area);
}

fn draw_keys(frame: &mut Frame, area: Rect, app: &App) {
    let theme = &app.theme.theme;
    let keys: &[(&str, &str)] = match app.tab {
        Tab::Dpi => &[
            ("↑↓", "level"),
            ("←→", "change"),
            ("⇧←→", "±10 steps"),
            ("enter", "type"),
            ("space", "on/off"),
            ("c", "current"),
            ("x", "split X/Y"),
        ],
        Tab::Lighting => &[
            ("↑↓", "row"),
            ("←→", "change"),
            ("⇧←→", "fine"),
            ("enter", "hex color"),
        ],
        Tab::Buttons => &[
            ("↑↓", "button"),
            ("enter", "choose action"),
            ("d", "default"),
        ],
        Tab::Macros => &[
            ("←→", "list/steps"),
            ("r", "record"),
            ("n", "add step"),
            ("d", "delete"),
            ("J/K", "move"),
            ("R", "rename"),
            ("C", "clear"),
        ],
        Tab::Performance => &[("↑↓", "row"), ("←→", "change"), ("enter", "do it")],
    };

    let mut spans = vec![Span::raw(" ")];
    for (key, action) in keys.iter().chain(&[("?", "help"), ("q", "quit")]) {
        spans.push(Span::styled(*key, Style::new().fg(theme.primary)));
        spans.push(Span::styled(
            format!(" {action}   "),
            Style::new().fg(theme.muted),
        ));
    }
    frame.render_widget(Paragraph::new(Line::from(spans)), area);
}

pub fn centered(area: Rect, width: u16, height: u16) -> Rect {
    let width = width.min(area.width);
    let height = height.min(area.height);
    Rect {
        x: area.x + (area.width - width) / 2,
        y: area.y + (area.height - height) / 2,
        width,
        height,
    }
}
