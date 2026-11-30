use ratatui::Frame;
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Clear, Paragraph, Wrap};

use super::{bar, centered, panel};
use crate::app::{App, EVENT_CHOICES, KeyTarget, Popup};
use crate::keys;
use crate::protocol::{self, MouseButton};
use crate::theme::Theme;

fn show(frame: &mut Frame, title: &str, lines: Vec<Line<'static>>, width: u16, theme: &Theme) {
    let height = lines.len() as u16 + 2;
    let area = centered(frame.area(), width, height);
    frame.render_widget(Clear, area);
    frame.render_widget(
        Paragraph::new(lines)
            .wrap(Wrap { trim: false })
            .style(Style::new().fg(theme.text).bg(theme.popup))
            .block(panel(format!(" {title} "), theme).style(Style::new().bg(theme.popup))),
        area,
    );
}

fn keys_line(keys: &[(&str, &str)], theme: &Theme) -> Line<'static> {
    let mut spans = vec![Span::raw(" ")];
    for (k, a) in keys {
        spans.push(Span::styled(k.to_string(), Style::new().fg(theme.primary)));
        spans.push(Span::styled(
            format!(" {a}   "),
            Style::new().fg(theme.muted),
        ));
    }
    Line::from(spans)
}

fn field(selected: bool, name: &str, value: String, theme: &Theme) -> Line<'static> {
    field_wide(selected, name, 14, value, theme)
}

fn field_wide(
    selected: bool,
    name: &str,
    width: usize,
    value: String,
    theme: &Theme,
) -> Line<'static> {
    let (mark, style) = if selected {
        (
            " › ",
            Style::new().fg(theme.primary).add_modifier(Modifier::BOLD),
        )
    } else {
        ("   ", Style::new().fg(theme.text))
    };
    Line::from(vec![
        Span::styled(mark, Style::new().fg(theme.primary)),
        Span::styled(format!("{name:<width$}"), style),
        Span::styled(value, style),
    ])
}

pub fn draw(frame: &mut Frame, popup: &Popup, app: &App) {
    let theme = &app.theme.theme;
    match popup {
        Popup::Help => help(frame, theme),
        Popup::Quit => {
            let lines = vec![
                Line::raw(""),
                Line::raw(format!(
                    " {} change(s) are not on the mouse yet.",
                    app.pending()
                )),
                Line::raw(""),
                keys_line(
                    &[
                        ("a", "apply and quit"),
                        ("d", "discard and quit"),
                        ("esc", "stay"),
                    ],
                    theme,
                ),
            ];
            show(frame, "Quit", lines, 62, theme);
        }
        Popup::Text {
            title, hint, value, ..
        } => {
            let lines = vec![
                Line::raw(""),
                Line::from(vec![
                    Span::raw(" "),
                    Span::styled(
                        value.clone(),
                        Style::new().fg(theme.primary).add_modifier(Modifier::BOLD),
                    ),
                    Span::styled("▏", Style::new().fg(theme.primary)),
                ]),
                Line::raw(""),
                Line::from(Span::styled(format!(" {hint}"), Style::new().fg(theme.dim))),
                keys_line(&[("enter", "ok"), ("esc", "cancel")], theme),
            ];
            show(frame, title, lines, 60, theme);
        }
        Popup::Picker { items, selected } => {
            let area = frame.area();
            let rows = (area.height.saturating_sub(6) as usize).clamp(5, 30);
            let first = selected
                .saturating_sub(rows / 2)
                .min(items.len().saturating_sub(rows));
            let mut lines = Vec::new();
            for (i, item) in items.iter().enumerate().skip(first).take(rows) {
                let chosen = i == *selected;
                let style = if chosen {
                    Style::new()
                        .fg(theme.on_primary)
                        .bg(theme.primary)
                        .add_modifier(Modifier::BOLD)
                } else {
                    Style::new().fg(theme.text)
                };
                lines.push(Line::from(vec![
                    Span::styled(format!(" {:<10}", item.group), Style::new().fg(theme.dim)),
                    Span::styled(format!(" {:<34}", item.label), style),
                ]));
            }
            lines.push(keys_line(
                &[("↑↓", "move"), ("enter", "choose"), ("esc", "cancel")],
                theme,
            ));
            let title = format!("Action for {}", protocol::BUTTON_NAMES[app.button_row]);
            show(frame, &title, lines, 52, theme);
        }
        Popup::Capture(target) => {
            let what = match target {
                KeyTarget::ButtonKey => "the key this button should press",
                KeyTarget::ComboKey => "the main key of the combo",
                KeyTarget::FireKey => "the key to repeat",
                KeyTarget::MacroTap => "the key to add to the macro",
            };
            let lines = vec![
                Line::raw(""),
                Line::from(Span::styled(
                    format!(" Press {what}…"),
                    Style::new().fg(theme.primary).add_modifier(Modifier::BOLD),
                )),
                Line::raw(""),
                Line::from(Span::styled(
                    " Modifiers (Ctrl, Shift, Alt, Super) are set in the combo window.",
                    Style::new().fg(theme.dim),
                )),
                keys_line(&[("esc", "cancel")], theme),
            ];
            show(frame, "Press a key", lines, 70, theme);
        }
        Popup::Combo(c) => {
            let check = |bit: u8| if c.mods & bit != 0 { "[x]" } else { "[ ]" }.to_string();
            let lines = vec![
                Line::raw(""),
                field(c.row == 0, "Ctrl", check(keys::MOD_CTRL), theme),
                field(c.row == 1, "Shift", check(keys::MOD_SHIFT), theme),
                field(c.row == 2, "Alt", check(keys::MOD_ALT), theme),
                field(c.row == 3, "Super", check(keys::MOD_SUPER), theme),
                field(
                    c.row == 4,
                    "Key",
                    format!("{}  (enter to change)", keys::name(c.key)),
                    theme,
                ),
                Line::raw(""),
                field(
                    c.row == 5,
                    "Save",
                    format!("{}+{}", keys::modifiers_label(c.mods), keys::name(c.key)),
                    theme,
                ),
                Line::raw(""),
                keys_line(
                    &[
                        ("↑↓", "row"),
                        ("enter/space", "toggle / pick"),
                        ("esc", "cancel"),
                    ],
                    theme,
                ),
            ];
            show(frame, "Key combo", lines, 64, theme);
        }
        Popup::Macro(m) => {
            let modes = ["once", "N times", "while held", "until pressed again"];
            let lines = vec![
                Line::raw(""),
                field(
                    m.row == 0,
                    "Macro",
                    format!("◀ {}: {} ▶", m.slot + 1, app.macro_name(m.slot as usize)),
                    theme,
                ),
                field(m.row == 1, "Play", format!("◀ {} ▶", modes[m.mode]), theme),
                field(
                    m.row == 2,
                    "Times",
                    if m.mode == 1 {
                        format!("◀ {} ▶", m.times)
                    } else {
                        "only for N times".into()
                    },
                    theme,
                ),
                Line::raw(""),
                keys_line(
                    &[
                        ("↑↓", "row"),
                        ("←→", "change"),
                        ("enter", "save"),
                        ("esc", "cancel"),
                    ],
                    theme,
                ),
            ];
            show(frame, "Macro button", lines, 64, theme);
        }
        Popup::Fire(f) => {
            let target = if f.key == 0x81 {
                "left click".to_string()
            } else {
                keys::name(f.key)
            };
            let lines = vec![
                Line::raw(""),
                field(
                    f.row == 0,
                    "Repeat",
                    format!("{target}  (enter: key, m: left click)"),
                    theme,
                ),
                field(f.row == 1, "Times", format!("◀ {} ▶", f.times), theme),
                field(
                    f.row == 2,
                    "Every",
                    format!("◀ {} ms ▶", f.interval_ms),
                    theme,
                ),
                field(f.row == 3, "Save", String::new(), theme),
                Line::raw(""),
                keys_line(
                    &[
                        ("↑↓", "row"),
                        ("←→", "change"),
                        ("⇧", "×10"),
                        ("esc", "cancel"),
                    ],
                    theme,
                ),
            ];
            show(frame, "Fire button", lines, 64, theme);
        }
        Popup::Sniper(step) => {
            let mut meter = vec![Span::raw("  ")];
            meter.extend(bar(*step as u32, 1, 50, 30, theme, true));
            meter.push(Span::styled(
                format!("  {} DPI", protocol::step_to_dpi(*step)),
                Style::new().fg(theme.primary).add_modifier(Modifier::BOLD),
            ));
            let lines = vec![
                Line::raw(""),
                Line::raw(" While the button is held, the mouse uses this DPI:"),
                Line::raw(""),
                Line::from(meter),
                Line::raw(""),
                keys_line(
                    &[("←→", "change"), ("enter", "save"), ("esc", "cancel")],
                    theme,
                ),
            ];
            show(frame, "Sniper button", lines, 62, theme);
        }
        Popup::AddEvent(e) => {
            let button = MouseButton::ALL[e.button].name();
            let mut lines = vec![Line::raw("")];
            for (i, choice) in EVENT_CHOICES.iter().enumerate() {
                let extra = match i {
                    1 | 3 | 4 => format!("  ◀ {button} ▶"),
                    2 => format!("  ◀ {} ms ▶", e.delay),
                    _ => String::new(),
                };
                lines.push(field_wide(e.row == i, choice, 28, extra, theme));
            }
            lines.push(Line::raw(""));
            lines.push(keys_line(
                &[
                    ("↑↓", "kind"),
                    ("←→", "value"),
                    ("enter", "add"),
                    ("esc", "cancel"),
                ],
                theme,
            ));
            show(frame, "Add a step", lines, 66, theme);
        }
    }
}

pub fn recording(frame: &mut Frame, app: &App) {
    let theme = &app.theme.theme;
    let Some(rec) = &app.recording else {
        return;
    };
    let mut lines = vec![
        Line::raw(""),
        Line::from(Span::styled(
            format!(
                " ● Recording · {:.1} s",
                rec.started.elapsed().as_secs_f32()
            ),
            Style::new().fg(theme.error).add_modifier(Modifier::BOLD),
        )),
        Line::raw(""),
        Line::raw(" Type what the macro should type; pauses are recorded too."),
    ];
    if !rec.releases {
        lines.push(Line::from(Span::styled(
            " This terminal does not report key releases: each key becomes a tap.",
            Style::new().fg(theme.dim),
        )));
    }
    lines.push(Line::raw(""));
    for e in rec.events.iter().rev().take(6).rev() {
        lines.push(Line::from(Span::styled(
            format!("   {}", e.label()),
            Style::new().fg(theme.muted),
        )));
    }
    lines.push(Line::raw(""));
    lines.push(keys_line(&[("esc", "stop")], theme));
    show(frame, "Record macro", lines, 72, theme);
}

fn help(frame: &mut Frame, theme: &Theme) {
    let rows: &[(&str, &str)] = &[
        ("1-5  tab / shift+tab", "switch section"),
        ("[  ]", "previous / next profile"),
        ("↑↓  ←→  (hjkl)", "move / change the value"),
        ("shift + ←→", "bigger (DPI) or finer (colors) steps"),
        ("enter", "type a value or open a choice"),
        ("a", "apply the changes to the mouse"),
        ("u", "undo every change not applied"),
        ("F5", "read the settings from the mouse again"),
        ("q  esc", "quit (asks if something is not applied)"),
        ("", ""),
        ("CLI", "cobra-deck show · dpi 2 1600 · profile 3"),
        ("", "backup · restore FILE · light static ff0000"),
        ("", ""),
        ("Backups", "~/.local/state/cobra-deck (first one each day)"),
    ];
    let mut lines = vec![Line::raw("")];
    for (k, a) in rows {
        lines.push(Line::from(vec![
            Span::styled(format!(" {k:<22}"), Style::new().fg(theme.primary)),
            Span::styled(a.to_string(), Style::new().fg(theme.text)),
        ]));
    }
    lines.push(Line::raw(""));
    lines.push(keys_line(&[("any key", "close")], theme));
    show(frame, "Keys", lines, 72, theme);
}
