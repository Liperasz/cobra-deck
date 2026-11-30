use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Padding, Paragraph, Wrap};

use super::{bar, panel};
use crate::app::{
    App, COLOR_PRESETS, LIGHT_BLUE, LIGHT_BRIGHTNESS, LIGHT_GREEN, LIGHT_MODE, LIGHT_PRESET,
    LIGHT_RED, LIGHT_SPEED, PERF_ACTIVE, PERF_COPY, PERF_POLLING, PERF_SCROLL,
};
use crate::protocol::{self, BUTTON_NAMES, DPI_STEPS, MACRO_EVENTS_MAX, MACROS, POLLING_RATES};
use crate::theme::Theme;

fn marker(selected: bool, theme: &Theme) -> Span<'static> {
    if selected {
        Span::styled(
            " › ",
            Style::new().fg(theme.primary).add_modifier(Modifier::BOLD),
        )
    } else {
        Span::raw("   ")
    }
}

fn label(text: &str, width: usize, selected: bool, enabled: bool, theme: &Theme) -> Span<'static> {
    let style = if !enabled {
        Style::new().fg(theme.dim)
    } else if selected {
        Style::new().fg(theme.text).add_modifier(Modifier::BOLD)
    } else {
        Style::new().fg(theme.text)
    };
    Span::styled(format!("{text:<width$}"), style)
}

fn hint(text: impl Into<String>, theme: &Theme) -> Span<'static> {
    Span::styled(text.into(), Style::new().fg(theme.dim))
}

fn split(area: Rect, right: u16) -> [Rect; 2] {
    Layout::horizontal([Constraint::Min(40), Constraint::Length(right)]).areas(area)
}

// ---------- dpi ----------

pub fn dpi(frame: &mut Frame, area: Rect, app: &App) {
    let theme = &app.theme.theme;
    let profile = app.profile();
    let [left, right] = split(area, 40);
    let bar_width = (left.width as usize).saturating_sub(56).clamp(10, 50);

    let mut lines = vec![Line::raw("")];
    for (i, level) in profile.levels.iter().enumerate() {
        let selected = i == app.dpi_row;
        let current = i == profile.current_level as usize;
        let on = level.enabled;

        let value = |dpi: protocol::Dpi, editing: bool| {
            let approx = if dpi.is_exact() { " " } else { "≈" };
            let style = if !on {
                Style::new().fg(theme.dim)
            } else if editing {
                Style::new().fg(theme.primary).add_modifier(Modifier::BOLD)
            } else {
                Style::new().fg(theme.text).add_modifier(Modifier::BOLD)
            };
            Span::styled(format!("{approx}{:>5}", dpi.value()), style)
        };

        let mut spans = vec![
            marker(selected, theme),
            Span::styled(
                format!("Level {}  ", i + 1),
                if on {
                    Style::new().fg(theme.text)
                } else {
                    Style::new().fg(theme.dim)
                },
            ),
        ];
        spans.extend(bar(
            level.x.step() as u32,
            1,
            DPI_STEPS as u32,
            bar_width,
            theme,
            on,
        ));
        spans.push(Span::raw("  "));
        if level.linked {
            spans.push(value(level.x, selected));
            spans.push(hint(" DPI          ", theme));
        } else {
            spans.push(Span::styled("X", Style::new().fg(theme.muted)));
            spans.push(value(level.x, selected && !app.dpi_axis_y));
            spans.push(Span::styled("  Y", Style::new().fg(theme.muted)));
            spans.push(value(level.y, selected && app.dpi_axis_y));
        }
        spans.push(Span::raw("  "));
        spans.push(if on {
            Span::styled("● on ", Style::new().fg(theme.accent))
        } else {
            Span::styled("○ off", Style::new().fg(theme.dim))
        });
        if current {
            spans.push(Span::styled(
                "  ◀ in use",
                Style::new().fg(theme.primary).add_modifier(Modifier::BOLD),
            ));
        }
        lines.push(Line::from(spans));
        lines.push(Line::raw(""));
    }

    let title = format!(" DPI levels · profile {} ", app.profile + 1);
    frame.render_widget(Paragraph::new(lines).block(panel(title, theme)), left);

    let mut help = vec![
        Line::raw(""),
        Line::from(hint("The DPI buttons behind the wheel", theme)),
        Line::from(hint("move between the levels that are on.", theme)),
        Line::raw(""),
        Line::from(hint("◀ in use is the level the mouse", theme)),
        Line::from(hint("starts on; press c to change it.", theme)),
        Line::raw(""),
        Line::from(hint("100-5000 DPI in steps of 100,", theme)),
        Line::from(hint("5200-10000 in steps of 200.", theme)),
        Line::raw(""),
        Line::from(hint("x splits a level into separate", theme)),
        Line::from(hint("horizontal (X) and vertical (Y)", theme)),
        Line::from(hint("values; y picks which one to edit.", theme)),
    ];
    if profile.levels.iter().any(|l| !l.x.is_exact()) {
        help.push(Line::raw(""));
        help.push(Line::from(Span::styled(
            "≈ factory value, changes to the",
            Style::new().fg(theme.muted),
        )));
        help.push(Line::from(Span::styled(
            "  nearest step when edited.",
            Style::new().fg(theme.muted),
        )));
    }
    frame.render_widget(
        Paragraph::new(help).block(panel(" How it works ", theme).padding(Padding::horizontal(1))),
        right,
    );
}

// ---------- lighting ----------

pub fn lighting(frame: &mut Frame, area: Rect, app: &App) {
    let theme = &app.theme.theme;
    let light = app.profile().lighting;
    let [left, right] = split(area, 40);
    let bar_width = (left.width as usize).saturating_sub(34).clamp(10, 40);

    let row = |i: usize, name: &str, mut rest: Vec<Span<'static>>| {
        let enabled = app.light_row_enabled(i);
        let selected = i == app.light_row;
        let mut spans = vec![
            marker(selected, theme),
            label(name, 13, selected, enabled, theme),
        ];
        if !enabled {
            rest = vec![hint("not used by this mode", theme)];
        }
        spans.extend(rest);
        Line::from(spans)
    };

    let color = Color::Rgb(light.color[0], light.color[1], light.color[2]);
    let preset_name = COLOR_PRESETS
        .iter()
        .find(|(_, c)| *c == light.color)
        .map(|(n, _)| n.to_string())
        .unwrap_or_else(|| "custom".into());

    let channel = |i: usize, value: u8| {
        let mut spans = bar(
            value as u32,
            0,
            255,
            bar_width,
            theme,
            app.light_row_enabled(i),
        );
        spans.push(Span::styled(
            format!("  {value:>3}"),
            Style::new().fg(theme.text),
        ));
        spans
    };

    let mut lines = vec![
        Line::raw(""),
        row(
            LIGHT_MODE,
            "Mode",
            vec![
                Span::styled("◀ ", Style::new().fg(theme.dim)),
                Span::styled(
                    light.mode.name(),
                    Style::new().fg(theme.primary).add_modifier(Modifier::BOLD),
                ),
                Span::styled(" ▶  ", Style::new().fg(theme.dim)),
                hint(light.mode.description(), theme),
            ],
        ),
        Line::raw(""),
        row(
            LIGHT_PRESET,
            "Color",
            vec![
                Span::styled("████", Style::new().fg(color)),
                Span::styled(
                    format!(
                        "  #{:02x}{:02x}{:02x}  ",
                        light.color[0], light.color[1], light.color[2]
                    ),
                    Style::new().fg(theme.text),
                ),
                hint(format!("◀ {preset_name} ▶"), theme),
            ],
        ),
        row(LIGHT_RED, "  Red", channel(LIGHT_RED, light.color[0])),
        row(LIGHT_GREEN, "  Green", channel(LIGHT_GREEN, light.color[1])),
        row(LIGHT_BLUE, "  Blue", channel(LIGHT_BLUE, light.color[2])),
        Line::raw(""),
    ];
    let mut speed = bar(
        light.speed as u32,
        0,
        protocol::SPEED_MAX as u32,
        bar_width,
        theme,
        app.light_row_enabled(LIGHT_SPEED),
    );
    speed.push(Span::styled(
        format!("  {} / {}", light.speed, protocol::SPEED_MAX),
        Style::new().fg(theme.text),
    ));
    lines.push(row(LIGHT_SPEED, "Speed", speed));
    let mut bright = bar(
        light.brightness as u32,
        0,
        protocol::BRIGHTNESS_MAX as u32,
        bar_width,
        theme,
        app.light_row_enabled(LIGHT_BRIGHTNESS),
    );
    bright.push(Span::styled(
        format!("  {} / {}", light.brightness, protocol::BRIGHTNESS_MAX),
        Style::new().fg(theme.text),
    ));
    lines.push(row(LIGHT_BRIGHTNESS, "Brightness", bright));

    let title = format!(" Lighting · profile {} ", app.profile + 1);
    frame.render_widget(Paragraph::new(lines).block(panel(title, theme)), left);

    // preview of the chosen color
    let mut preview = vec![Line::raw("")];
    if light.mode.uses_color() {
        for _ in 0..4 {
            preview.push(Line::from(Span::styled(
                "██████████████████████████████",
                Style::new().fg(color),
            )));
        }
    } else {
        preview.push(Line::from(hint("this mode picks its own colors", theme)));
    }
    preview.extend([
        Line::raw(""),
        Line::from(hint("The lighting button on top of the", theme)),
        Line::from(hint("mouse switches modes for a while;", theme)),
        Line::from(hint("what you set here comes back when", theme)),
        Line::from(hint("the mouse is plugged in again.", theme)),
        Line::raw(""),
        Line::from(hint("The right side of this mouse always", theme)),
        Line::from(hint("leans to red; the official app", theme)),
        Line::from(hint("shows the same.", theme)),
    ]);
    frame.render_widget(
        Paragraph::new(preview)
            .wrap(Wrap { trim: false })
            .block(panel(" Preview ", theme).padding(Padding::horizontal(1))),
        right,
    );
}

// ---------- buttons ----------

const MOUSE_ART: [&str; 15] = [
    "    ╭─────────┬─────────╮    ",
    "    │         │         │    ",
    "    │    1    │    2    │    ",
    "    │        [3]        │    ",
    "    │        (6)        │    ",
    "    │        (7)        │    ",
    "    │         │         │    ",
    "  4 ┤         ╰─────────┤    ",
    "    │                   │    ",
    "  5 ┤        [8]        │    ",
    "    │                   │    ",
    "    │      REDRAGON     │    ",
    "    │                   │    ",
    "    ╰───────────────────╯    ",
    "                             ",
];

pub fn buttons(frame: &mut Frame, area: Rect, app: &App) {
    let theme = &app.theme.theme;
    let [art_area, list_area] =
        Layout::horizontal([Constraint::Length(33), Constraint::Min(40)]).areas(area);

    // the selected button's number lights up in the drawing
    let wanted = char::from_digit(app.button_row as u32 + 1, 10).unwrap_or('1');
    let art: Vec<Line> = MOUSE_ART
        .iter()
        .map(|row| {
            let spans = row
                .chars()
                .map(|c| {
                    let style = if c == wanted {
                        Style::new()
                            .fg(theme.on_primary)
                            .bg(theme.primary)
                            .add_modifier(Modifier::BOLD)
                    } else if c.is_ascii_digit() {
                        Style::new().fg(theme.accent)
                    } else {
                        Style::new().fg(theme.border)
                    };
                    Span::styled(c.to_string(), style)
                })
                .collect::<Vec<_>>();
            Line::from(spans)
        })
        .collect();
    frame.render_widget(Paragraph::new(art).block(panel(" Mouse ", theme)), art_area);

    let profile = app.profile();
    let mut lines = vec![Line::raw("")];
    for (i, action) in profile.buttons.iter().enumerate() {
        let selected = i == app.button_row;
        lines.push(Line::from(vec![
            marker(selected, theme),
            Span::styled(format!("{} ", i + 1), Style::new().fg(theme.accent)),
            label(BUTTON_NAMES[i], 24, selected, true, theme),
            Span::styled(
                action.label(),
                if selected {
                    Style::new().fg(theme.primary).add_modifier(Modifier::BOLD)
                } else {
                    Style::new().fg(theme.text)
                },
            ),
        ]));
        lines.push(Line::raw(""));
    }
    lines.push(Line::from(hint(
        "   The wheel always scrolls. Left click must stay on some button.",
        theme,
    )));
    let title = format!(" Buttons · profile {} ", app.profile + 1);
    frame.render_widget(
        Paragraph::new(lines)
            .wrap(Wrap { trim: false })
            .block(panel(title, theme)),
        list_area,
    );
}

// ---------- macros ----------

pub fn macros(frame: &mut Frame, area: Rect, app: &App) {
    let theme = &app.theme.theme;
    let [list_area, steps_area] =
        Layout::horizontal([Constraint::Length(34), Constraint::Min(40)]).areas(area);

    let mut lines = Vec::new();
    for slot in 0..MACROS {
        let selected = slot == app.macro_slot;
        let count = app.draft.macros[slot].len();
        let info = if count == 0 {
            "empty".to_string()
        } else {
            format!("{count} steps")
        };
        let focused = selected && !app.macro_focus_events;
        lines.push(Line::from(vec![
            if focused {
                marker(true, theme)
            } else if selected {
                Span::styled(" ▸ ", Style::new().fg(theme.muted))
            } else {
                Span::raw("   ")
            },
            Span::styled(format!("{:>2} ", slot + 1), Style::new().fg(theme.accent)),
            label(&app.macro_name(slot), 18, selected, true, theme),
            hint(info, theme),
        ]));
    }
    frame.render_widget(
        Paragraph::new(lines).block(panel(" Macros ", theme)),
        list_area,
    );

    let events = app.macro_events();
    let visible = steps_area.height.saturating_sub(4) as usize;
    let first = if app.macro_row >= visible {
        app.macro_row + 1 - visible
    } else {
        0
    };

    let mut steps = Vec::new();
    if events.is_empty() {
        steps.extend([
            Line::raw(""),
            Line::from(hint("   No steps yet.", theme)),
            Line::raw(""),
            Line::from(hint("   r  record keys you press (Esc stops)", theme)),
            Line::from(hint("   n  add a key tap, click or wait", theme)),
            Line::raw(""),
            Line::from(hint(
                "   Then give it to a button: Buttons tab → Macro…",
                theme,
            )),
        ]);
    } else {
        for (i, e) in events.iter().enumerate().skip(first).take(visible) {
            let selected = app.macro_focus_events && i == app.macro_row;
            let style = if selected {
                Style::new().fg(theme.primary).add_modifier(Modifier::BOLD)
            } else {
                Style::new().fg(theme.text)
            };
            steps.push(Line::from(vec![
                marker(selected, theme),
                Span::styled(format!("{:>2}  ", i + 1), Style::new().fg(theme.dim)),
                Span::styled(e.label(), style),
            ]));
        }
    }
    let title = format!(
        " {} · {}/{} steps ",
        app.macro_name(app.macro_slot),
        events.len(),
        MACRO_EVENTS_MAX
    );
    frame.render_widget(Paragraph::new(steps).block(panel(title, theme)), steps_area);
}

// ---------- performance ----------

pub fn performance(frame: &mut Frame, area: Rect, app: &App) {
    let theme = &app.theme.theme;
    let profile = app.profile();

    let chips = |options: Vec<String>, chosen: usize| {
        let mut spans = Vec::new();
        for (i, o) in options.into_iter().enumerate() {
            let style = if i == chosen {
                Style::new()
                    .fg(theme.on_primary)
                    .bg(theme.primary)
                    .add_modifier(Modifier::BOLD)
            } else {
                Style::new().fg(theme.muted)
            };
            spans.push(Span::styled(format!(" {o} "), style));
            spans.push(Span::raw(" "));
        }
        spans
    };

    let row = |i: usize, name: &str, rest: Vec<Span<'static>>| {
        let selected = i == app.perf_row;
        let mut spans = vec![
            marker(selected, theme),
            label(name, 21, selected, true, theme),
        ];
        spans.extend(rest);
        Line::from(spans)
    };

    let polling = POLLING_RATES
        .iter()
        .position(|r| *r == profile.polling_hz)
        .unwrap_or(0);
    let mut polling_row = chips(
        POLLING_RATES.iter().map(|r| format!("{r} Hz")).collect(),
        polling,
    );
    polling_row.push(hint("  how often the mouse reports its position", theme));

    let mut scroll = bar(
        profile.scroll_speed as u32,
        0,
        protocol::SCROLL_MAX as u32,
        20,
        theme,
        true,
    );
    scroll.push(Span::styled(
        format!("  {}", profile.scroll_speed),
        Style::new().fg(theme.text),
    ));
    scroll.push(hint(
        "  lines per wheel notch (as the mouse sends them)",
        theme,
    ));

    let active = app.draft.active_profile as usize == app.profile;
    let active_row = if active {
        vec![Span::styled(
            "★ this profile is in use",
            Style::new().fg(theme.accent),
        )]
    } else {
        vec![
            Span::styled(
                "press enter to use this profile",
                Style::new().fg(theme.text),
            ),
            hint(
                format!("  (now: profile {})", app.draft.active_profile + 1),
                theme,
            ),
        ]
    };

    let copy_row = vec![
        Span::styled(
            format!("◀ profile {} ▶", app.copy_from + 1),
            Style::new().fg(theme.text).add_modifier(Modifier::BOLD),
        ),
        hint(
            format!("  enter replaces profile {} with it", app.profile + 1),
            theme,
        ),
    ];

    let lines = vec![
        Line::raw(""),
        row(PERF_POLLING, "Polling rate", polling_row),
        Line::raw(""),
        row(PERF_SCROLL, "Scroll speed", scroll),
        Line::raw(""),
        row(PERF_ACTIVE, "Active profile", active_row),
        Line::raw(""),
        row(PERF_COPY, "Copy settings from", copy_row),
        Line::raw(""),
        Line::raw(""),
        Line::from(hint(
            "   Pointer speed, acceleration and double-click speed are system settings, not mouse",
            theme,
        )),
        Line::from(hint(
            "   settings: on sway they live in the input section of the sway config.",
            theme,
        )),
    ];
    let title = format!(" Performance · profile {} ", app.profile + 1);
    frame.render_widget(Paragraph::new(lines).block(panel(title, theme)), area);
}
