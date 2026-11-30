use std::time::{Duration, Instant};

use ratatui::DefaultTerminal;
use ratatui::crossterm::event::{
    self, Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers, KeyboardEnhancementFlags,
    PopKeyboardEnhancementFlags, PushKeyboardEnhancementFlags,
};
use ratatui::crossterm::execute;
use ratatui::crossterm::terminal::supports_keyboard_enhancement;

use crate::Result;
use crate::device::Mouse;
use crate::keys;
use crate::persist;
use crate::protocol::{
    self, Action, BUTTONS, DPI_LEVELS, Dpi, LIGHT_MODES, MACRO_EVENTS_MAX, MACROS, MacroEvent,
    MacroRepeat, MouseButton, POLLING_RATES, PRESETS, PROFILES, Settings,
};
use crate::theme::ThemeWatcher;
use crate::ui;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tab {
    Dpi,
    Lighting,
    Buttons,
    Macros,
    Performance,
}

pub const TABS: [(Tab, &str); 5] = [
    (Tab::Dpi, "DPI"),
    (Tab::Lighting, "Lighting"),
    (Tab::Buttons, "Buttons"),
    (Tab::Macros, "Macros"),
    (Tab::Performance, "Performance"),
];

// rows of the lighting tab
pub const LIGHT_ROWS: usize = 7;
pub const LIGHT_MODE: usize = 0;
pub const LIGHT_PRESET: usize = 1;
pub const LIGHT_RED: usize = 2;
pub const LIGHT_GREEN: usize = 3;
pub const LIGHT_BLUE: usize = 4;
pub const LIGHT_SPEED: usize = 5;
pub const LIGHT_BRIGHTNESS: usize = 6;

pub const COLOR_PRESETS: [(&str, [u8; 3]); 10] = [
    ("Red", [0xff, 0x00, 0x00]),
    ("Orange", [0xff, 0x60, 0x00]),
    ("Yellow", [0xff, 0xd0, 0x00]),
    ("Green", [0x00, 0xff, 0x00]),
    ("Cyan", [0x00, 0xff, 0xff]),
    ("Blue", [0x00, 0x00, 0xff]),
    ("Purple", [0x80, 0x00, 0xff]),
    ("Pink", [0xff, 0x00, 0x80]),
    ("White", [0xff, 0xff, 0xff]),
    ("Black", [0x00, 0x00, 0x00]),
];

// rows of the performance tab
pub const PERF_ROWS: usize = 4;
pub const PERF_POLLING: usize = 0;
pub const PERF_SCROLL: usize = 1;
pub const PERF_ACTIVE: usize = 2;
pub const PERF_COPY: usize = 3;

// default button layout of the mouse (factory and official app)
pub const DEFAULT_BUTTONS: [Action; BUTTONS] = [
    Action::LeftClick,
    Action::RightClick,
    Action::MiddleClick,
    Action::Forward,
    Action::Back,
    Action::DpiUp,
    Action::DpiDown,
    Action::LightingSwitch,
];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Severity {
    Info,
    Success,
    Error,
}

// what a captured key is for
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum KeyTarget {
    ButtonKey,
    ComboKey,
    FireKey,
    MacroTap,
}

#[derive(Clone, Debug)]
pub enum PickKind {
    Preset(Action),
    Key,
    Combo,
    Macro,
    Fire,
    Sniper,
}

pub struct PickItem {
    pub group: &'static str,
    pub label: String,
    pub kind: PickKind,
}

pub struct Combo {
    pub mods: u8,
    pub key: u8,
    pub row: usize,
}

pub struct MacroChoice {
    pub slot: u8,
    // 0 once, 1 n times, 2 while held, 3 until pressed again
    pub mode: usize,
    pub times: u16,
    pub row: usize,
}

pub struct Fire {
    pub key: u8,
    pub times: u8,
    pub interval_ms: u16,
    pub row: usize,
}

pub struct EventChoice {
    pub row: usize,
    pub delay: u16,
    pub button: usize,
}

pub const EVENT_CHOICES: [&str; 5] = [
    "Key tap (press + release)",
    "Mouse click",
    "Wait",
    "Mouse button press",
    "Mouse button release",
];

pub enum Popup {
    Help,
    Quit,
    Text {
        title: String,
        hint: String,
        value: String,
        purpose: TextPurpose,
    },
    Picker {
        items: Vec<PickItem>,
        selected: usize,
    },
    Capture(KeyTarget),
    Combo(Combo),
    Macro(MacroChoice),
    Fire(Fire),
    Sniper(u8),
    AddEvent(EventChoice),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum TextPurpose {
    DpiX(usize),
    DpiY(usize),
    Color,
    Delay(usize),
    RenameMacro(usize),
}

pub struct Recording {
    pub started: Instant,
    pub last: Instant,
    pub events: Vec<MacroEvent>,
    // terminal sends key releases (kitty keyboard protocol)
    pub releases: bool,
}

pub struct App {
    pub mouse: Mouse,
    pub saved: Settings,
    pub draft: Settings,
    pub tab: Tab,
    pub profile: usize,
    pub dpi_row: usize,
    // editing y instead of x on an unlinked level
    pub dpi_axis_y: bool,
    pub light_row: usize,
    pub preset_index: usize,
    pub button_row: usize,
    pub macro_slot: usize,
    pub macro_row: usize,
    pub macro_focus_events: bool,
    pub perf_row: usize,
    pub copy_from: usize,
    pub macro_names: Vec<String>,
    pub popup: Option<Popup>,
    pub recording: Option<Recording>,
    pub status: Option<(String, Severity, Instant)>,
    pub theme: ThemeWatcher,
    // values kept while a key is being captured for a combo or fire button
    pending_combo: Option<(u8, u8)>,
    pending_fire: Option<(u8, u16)>,
    quit: bool,
}

fn clamp_add(value: usize, delta: i32, len: usize) -> usize {
    (value as i32 + delta).clamp(0, len as i32 - 1) as usize
}

impl App {
    pub fn new() -> Result<App> {
        let mouse = Mouse::open()?;
        let mem = mouse.read_memory()?;
        let backup = persist::auto_backup(&mem)?;
        let saved = Settings::decode(&mem);

        let mut names = persist::load_macro_names();
        names.resize(MACROS, String::new());

        let mut app = App {
            mouse,
            draft: saved.clone(),
            profile: saved.active_profile as usize,
            saved,
            tab: Tab::Dpi,
            dpi_row: 0,
            dpi_axis_y: false,
            light_row: 0,
            preset_index: 0,
            button_row: 0,
            macro_slot: 0,
            macro_row: 0,
            macro_focus_events: false,
            perf_row: 0,
            copy_from: 0,
            macro_names: names,
            popup: None,
            recording: None,
            status: None,
            theme: ThemeWatcher::new(),
            pending_combo: None,
            pending_fire: None,
            quit: false,
        };
        app.dpi_row = app.draft.profiles[app.profile].current_level as usize;
        if let Some(path) = backup {
            app.notify(
                format!("backup of the mouse saved to {}", path.display()),
                Severity::Info,
            );
        }
        Ok(app)
    }

    pub fn run(&mut self, terminal: &mut DefaultTerminal) -> Result<()> {
        while !self.quit {
            self.theme.reload();
            terminal.draw(|frame| ui::draw(frame, self))?;

            if event::poll(Duration::from_millis(250))? {
                match event::read()? {
                    Event::Key(key) => self.on_key(key),
                    Event::Resize(..) => {}
                    _ => {}
                }
            }
        }
        if self.recording.is_some() {
            self.stop_recording();
        }
        Ok(())
    }

    pub fn notify(&mut self, text: impl Into<String>, severity: Severity) {
        self.status = Some((text.into(), severity, Instant::now()));
    }

    pub fn profile(&self) -> &protocol::Profile {
        &self.draft.profiles[self.profile]
    }

    fn profile_mut(&mut self) -> &mut protocol::Profile {
        &mut self.draft.profiles[self.profile]
    }

    pub fn pending(&self) -> usize {
        self.draft.diff(&self.saved).len()
    }

    pub fn macro_name(&self, slot: usize) -> String {
        let name = self.macro_names.get(slot).map(String::as_str).unwrap_or("");
        if name.is_empty() {
            format!("Macro {}", slot + 1)
        } else {
            name.to_string()
        }
    }

    // ---------- device ----------

    fn apply(&mut self) {
        let writes = self.draft.diff(&self.saved);
        if writes.is_empty() {
            self.notify(
                "nothing to apply, the mouse already has these settings",
                Severity::Info,
            );
            return;
        }

        let result = self
            .mouse
            .apply(&writes)
            .and_then(|_| self.mouse.read_memory());
        match result {
            Ok(mem) => {
                let now = Settings::decode(&mem);
                let left = self.draft.diff(&now).len();
                self.saved = now;
                if left == 0 {
                    self.notify(
                        format!("applied {} change(s) to the mouse", writes.len()),
                        Severity::Success,
                    );
                } else {
                    self.notify(
                        format!("the mouse did not keep {left} change(s), try again"),
                        Severity::Error,
                    );
                }
            }
            Err(e) => self.notify(format!("could not apply: {e}"), Severity::Error),
        }
    }

    fn reload(&mut self) {
        match self.mouse.read_memory() {
            Ok(mem) => {
                self.saved = Settings::decode(&mem);
                self.draft = self.saved.clone();
                self.notify("read the settings again from the mouse", Severity::Info);
            }
            Err(e) => self.notify(format!("could not read the mouse: {e}"), Severity::Error),
        }
    }

    // ---------- keys ----------

    fn on_key(&mut self, key: KeyEvent) {
        if self.recording.is_some() {
            self.on_record_key(key);
            return;
        }
        if key.kind == KeyEventKind::Release {
            return;
        }
        if key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char('c') {
            self.quit = true;
            return;
        }
        if self.popup.is_some() {
            self.on_popup_key(key);
            return;
        }

        let shift = key.modifiers.contains(KeyModifiers::SHIFT);
        match key.code {
            KeyCode::Char('q') | KeyCode::Esc => {
                if self.pending() > 0 {
                    self.popup = Some(Popup::Quit);
                } else {
                    self.quit = true;
                }
            }
            KeyCode::Char('?') => self.popup = Some(Popup::Help),
            KeyCode::Char(c @ '1'..='5')
                if !(self.tab == Tab::Macros && self.macro_focus_events) =>
            {
                self.tab = TABS[c as usize - '1' as usize].0;
            }
            KeyCode::Tab => self.switch_tab(1),
            KeyCode::BackTab => self.switch_tab(-1),
            KeyCode::Char(']') => self.switch_profile(1),
            KeyCode::Char('[') => self.switch_profile(-1),
            KeyCode::Char('a') => self.apply(),
            KeyCode::Char('u') => {
                self.draft = self.saved.clone();
                self.notify("changes discarded", Severity::Info);
            }
            KeyCode::F(5) => self.reload(),
            _ => match self.tab {
                Tab::Dpi => self.on_dpi_key(key.code, shift),
                Tab::Lighting => self.on_light_key(key.code, shift),
                Tab::Buttons => self.on_button_key(key.code),
                Tab::Macros => self.on_macro_key(key.code, shift),
                Tab::Performance => self.on_perf_key(key.code),
            },
        }
    }

    fn switch_tab(&mut self, delta: i32) {
        let i = TABS.iter().position(|(t, _)| *t == self.tab).unwrap_or(0);
        let n = TABS.len() as i32;
        self.tab = TABS[((i as i32 + delta).rem_euclid(n)) as usize].0;
    }

    fn switch_profile(&mut self, delta: i32) {
        self.profile = (self.profile as i32 + delta).rem_euclid(PROFILES as i32) as usize;
        self.dpi_axis_y = false;
    }

    // ---------- dpi ----------

    fn on_dpi_key(&mut self, code: KeyCode, shift: bool) {
        let row = self.dpi_row;
        let steps = if shift { 10 } else { 1 };
        match code {
            KeyCode::Up | KeyCode::Char('k') => {
                self.dpi_row = clamp_add(row, -1, DPI_LEVELS);
                self.dpi_axis_y = false;
            }
            KeyCode::Down | KeyCode::Char('j') => {
                self.dpi_row = clamp_add(row, 1, DPI_LEVELS);
                self.dpi_axis_y = false;
            }
            KeyCode::Left | KeyCode::Char('h') => self.nudge_dpi(-steps),
            KeyCode::Right | KeyCode::Char('l') => self.nudge_dpi(steps),
            KeyCode::PageDown => self.nudge_dpi(-10),
            KeyCode::PageUp => self.nudge_dpi(10),
            KeyCode::Char(' ') => {
                let enabled = self.profile().levels.iter().filter(|l| l.enabled).count();
                let level = &mut self.profile_mut().levels[row];
                if level.enabled && enabled == 1 {
                    self.notify("at least one DPI level must stay on", Severity::Error);
                } else {
                    level.enabled = !level.enabled;
                }
            }
            KeyCode::Char('x') => {
                let level = &mut self.profile_mut().levels[row];
                level.linked = !level.linked;
                if level.linked {
                    level.y = level.x;
                    self.dpi_axis_y = false;
                }
            }
            KeyCode::Char('y') => {
                if self.profile().levels[row].linked {
                    self.notify("press x first to set X and Y separately", Severity::Info);
                } else {
                    self.dpi_axis_y = !self.dpi_axis_y;
                }
            }
            KeyCode::Char('c') => {
                if self.profile().levels[row].enabled {
                    self.profile_mut().current_level = row as u8;
                } else {
                    self.notify(
                        "turn the level on before making it current",
                        Severity::Error,
                    );
                }
            }
            KeyCode::Enter => {
                let level = self.profile().levels[row];
                let (purpose, value) = if self.dpi_axis_y {
                    (TextPurpose::DpiY(row), level.y.value())
                } else {
                    (TextPurpose::DpiX(row), level.x.value())
                };
                self.popup = Some(Popup::Text {
                    title: format!("DPI level {}", row + 1),
                    hint: "100-5000 in steps of 100, 5200-10000 in steps of 200".into(),
                    value: value.to_string(),
                    purpose,
                });
            }
            _ => {}
        }
    }

    fn nudge_dpi(&mut self, steps: i32) {
        let row = self.dpi_row;
        let axis_y = self.dpi_axis_y;
        let level = &mut self.profile_mut().levels[row];
        if axis_y {
            level.y = level.y.nudge(steps);
        } else {
            level.x = level.x.nudge(steps);
            if level.linked {
                level.y = level.x;
            }
        }
    }

    // ---------- lighting ----------

    pub fn light_row_enabled(&self, row: usize) -> bool {
        let mode = self.profile().lighting.mode;
        match row {
            LIGHT_PRESET | LIGHT_RED | LIGHT_GREEN | LIGHT_BLUE => mode.uses_color(),
            LIGHT_SPEED => mode.uses_speed(),
            LIGHT_BRIGHTNESS => mode.uses_brightness(),
            _ => true,
        }
    }

    fn move_light_row(&mut self, delta: i32) {
        let mut row = self.light_row as i32;
        loop {
            row += delta;
            if !(0..LIGHT_ROWS as i32).contains(&row) {
                return;
            }
            if self.light_row_enabled(row as usize) {
                self.light_row = row as usize;
                return;
            }
        }
    }

    fn on_light_key(&mut self, code: KeyCode, shift: bool) {
        let delta = match code {
            KeyCode::Left | KeyCode::Char('h') => -1,
            KeyCode::Right | KeyCode::Char('l') => 1,
            KeyCode::Up | KeyCode::Char('k') => return self.move_light_row(-1),
            KeyCode::Down | KeyCode::Char('j') => return self.move_light_row(1),
            KeyCode::Enter if self.light_row != LIGHT_MODE => {
                let c = self.profile().lighting.color;
                self.popup = Some(Popup::Text {
                    title: "Color".into(),
                    hint: "hex color, like ff8800".into(),
                    value: format!("{:02x}{:02x}{:02x}", c[0], c[1], c[2]),
                    purpose: TextPurpose::Color,
                });
                return;
            }
            _ => return,
        };

        let row = self.light_row;
        let preset = &mut self.preset_index;
        let light = &mut self.draft.profiles[self.profile].lighting;
        match row {
            LIGHT_MODE => {
                let i = LIGHT_MODES
                    .iter()
                    .position(|m| *m == light.mode)
                    .unwrap_or(0) as i32;
                let n = LIGHT_MODES.len() as i32;
                light.mode = LIGHT_MODES[(i + delta).rem_euclid(n) as usize];
            }
            LIGHT_PRESET => {
                let n = COLOR_PRESETS.len() as i32;
                *preset = (*preset as i32 + delta).rem_euclid(n) as usize;
                light.color = COLOR_PRESETS[*preset].1;
            }
            LIGHT_RED | LIGHT_GREEN | LIGHT_BLUE => {
                let channel = &mut light.color[row - LIGHT_RED];
                let step = if shift { 1 } else { 15 };
                *channel = (*channel as i32 + delta * step).clamp(0, 255) as u8;
            }
            LIGHT_SPEED => {
                light.speed =
                    (light.speed as i32 + delta).clamp(1, protocol::SPEED_MAX as i32) as u8;
            }
            LIGHT_BRIGHTNESS => {
                light.brightness = (light.brightness as i32 + delta)
                    .clamp(1, protocol::BRIGHTNESS_MAX as i32)
                    as u8;
            }
            _ => {}
        }
        // a mode change can hide the selected row
        if !self.light_row_enabled(self.light_row) {
            self.light_row = LIGHT_MODE;
        }
    }

    // ---------- buttons ----------

    fn on_button_key(&mut self, code: KeyCode) {
        match code {
            KeyCode::Up | KeyCode::Char('k') => {
                self.button_row = clamp_add(self.button_row, -1, BUTTONS)
            }
            KeyCode::Down | KeyCode::Char('j') => {
                self.button_row = clamp_add(self.button_row, 1, BUTTONS)
            }
            KeyCode::Enter | KeyCode::Char(' ') => self.open_picker(),
            KeyCode::Char('d') => {
                let row = self.button_row;
                self.set_button(DEFAULT_BUTTONS[row]);
            }
            _ => {}
        }
    }

    // the left button must keep a click, or the mouse becomes hard to use
    fn set_button(&mut self, action: Action) {
        let row = self.button_row;
        let mut buttons = self.profile().buttons;
        buttons[row] = action;
        if !buttons.contains(&Action::LeftClick) {
            self.notify(
                "keep left click on at least one button, or the mouse cannot click",
                Severity::Error,
            );
            return;
        }
        self.profile_mut().buttons[row] = action;
    }

    fn open_picker(&mut self) {
        let current = self.profile().buttons[self.button_row];
        let mut items: Vec<PickItem> = PRESETS
            .iter()
            .map(|p| PickItem {
                group: p.group,
                label: p.name.to_string(),
                kind: PickKind::Preset(p.action),
            })
            .collect();
        let custom = [
            ("Keyboard key…", PickKind::Key),
            ("Key combo…", PickKind::Combo),
            ("Macro…", PickKind::Macro),
            ("Fire (repeat a click or key)…", PickKind::Fire),
            ("Sniper (lower DPI while held)…", PickKind::Sniper),
        ];
        for (label, kind) in custom {
            items.push(PickItem {
                group: "Custom",
                label: label.to_string(),
                kind,
            });
        }

        let selected = items
            .iter()
            .position(|i| matches!(i.kind, PickKind::Preset(a) if a == current))
            .or_else(|| {
                let kind = match current {
                    Action::Key(_) => 0,
                    Action::Combo { .. } => 1,
                    Action::Macro { .. } => 2,
                    Action::Fire { .. } => 3,
                    Action::Sniper(_) => 4,
                    _ => return None,
                };
                Some(PRESETS.len() + kind)
            })
            .unwrap_or(0);
        self.popup = Some(Popup::Picker { items, selected });
    }

    fn pick(&mut self, kind: PickKind) {
        let current = self.profile().buttons[self.button_row];
        self.popup = match kind {
            PickKind::Preset(action) => {
                self.set_button(action);
                None
            }
            PickKind::Key => Some(Popup::Capture(KeyTarget::ButtonKey)),
            PickKind::Combo => {
                let (mods, key) = match current {
                    Action::Combo { mods, key } => (mods, key),
                    _ => (keys::MOD_CTRL, 0x06),
                };
                Some(Popup::Combo(Combo { mods, key, row: 0 }))
            }
            PickKind::Macro => {
                let (slot, mode, times) = match current {
                    Action::Macro { slot, repeat } => match repeat {
                        MacroRepeat::Times(1) => (slot, 0, 2),
                        MacroRepeat::Times(n) => (slot, 1, n),
                        MacroRepeat::WhileHeld => (slot, 2, 2),
                        MacroRepeat::UntilPressedAgain => (slot, 3, 2),
                    },
                    _ => (self.macro_slot as u8, 0, 2),
                };
                Some(Popup::Macro(MacroChoice {
                    slot,
                    mode,
                    times,
                    row: 0,
                }))
            }
            PickKind::Fire => {
                let (key, times, interval_ms) = match current {
                    Action::Fire {
                        key,
                        times,
                        interval_ms,
                    } => (key, times, interval_ms),
                    _ => (0x81, 3, 50),
                };
                Some(Popup::Fire(Fire {
                    key,
                    times,
                    interval_ms,
                    row: 0,
                }))
            }
            PickKind::Sniper => {
                let step = match current {
                    Action::Sniper(step) => step,
                    _ => protocol::dpi_to_step(400),
                };
                Some(Popup::Sniper(step))
            }
        };
    }

    // ---------- macros ----------

    pub fn macro_events(&self) -> &Vec<MacroEvent> {
        &self.draft.macros[self.macro_slot]
    }

    fn on_macro_key(&mut self, code: KeyCode, shift: bool) {
        let slot = self.macro_slot;
        let len = self.macro_events().len();

        match code {
            KeyCode::Left | KeyCode::Char('h') => self.macro_focus_events = false,
            KeyCode::Right | KeyCode::Char('l') | KeyCode::Enter if !self.macro_focus_events => {
                self.macro_focus_events = true;
                self.macro_row = self.macro_row.min(len.saturating_sub(1));
            }
            KeyCode::Up | KeyCode::Char('k') | KeyCode::Char('K') => {
                if self.macro_focus_events {
                    if shift || code == KeyCode::Char('K') {
                        self.move_event(-1);
                    } else {
                        self.macro_row = self.macro_row.saturating_sub(1);
                    }
                } else {
                    self.macro_slot = clamp_add(slot, -1, MACROS);
                    self.macro_row = 0;
                }
            }
            KeyCode::Down | KeyCode::Char('j') | KeyCode::Char('J') => {
                if self.macro_focus_events {
                    if shift || code == KeyCode::Char('J') {
                        self.move_event(1);
                    } else if len > 0 {
                        self.macro_row = (self.macro_row + 1).min(len - 1);
                    }
                } else {
                    self.macro_slot = clamp_add(slot, 1, MACROS);
                    self.macro_row = 0;
                }
            }
            KeyCode::Char('r') => self.start_recording(),
            KeyCode::Char('n') => {
                if len >= MACRO_EVENTS_MAX {
                    self.notify("this macro is full (66 steps)", Severity::Error);
                } else {
                    self.popup = Some(Popup::AddEvent(EventChoice {
                        row: 0,
                        delay: 50,
                        button: 0,
                    }));
                }
            }
            KeyCode::Char('d') | KeyCode::Delete if self.macro_focus_events && len > 0 => {
                let row = self.macro_row.min(len - 1);
                self.draft.macros[slot].remove(row);
                self.macro_row = row.min(len.saturating_sub(2));
            }
            KeyCode::Char('e') | KeyCode::Enter if self.macro_focus_events && len > 0 => {
                let row = self.macro_row.min(len - 1);
                match self.draft.macros[slot][row] {
                    MacroEvent::Delay(ms) => {
                        self.popup = Some(Popup::Text {
                            title: "Wait".into(),
                            hint: "milliseconds, 10-65530 (the mouse counts in steps of 10)".into(),
                            value: ms.to_string(),
                            purpose: TextPurpose::Delay(row),
                        });
                    }
                    _ => self.notify(
                        "only waits can be edited; delete the step and add it again",
                        Severity::Info,
                    ),
                }
            }
            KeyCode::Char('R') => {
                self.popup = Some(Popup::Text {
                    title: format!("Name of macro {}", slot + 1),
                    hint: "only stored on this computer".into(),
                    value: self.macro_names[slot].clone(),
                    purpose: TextPurpose::RenameMacro(slot),
                });
            }
            KeyCode::Char('C') => {
                self.draft.macros[slot].clear();
                self.macro_row = 0;
            }
            _ => {}
        }
    }

    fn move_event(&mut self, delta: i32) {
        let events = &mut self.draft.macros[self.macro_slot];
        let row = self.macro_row;
        let to = row as i32 + delta;
        if events.is_empty() || to < 0 || to as usize >= events.len() {
            return;
        }
        events.swap(row, to as usize);
        self.macro_row = to as usize;
    }

    fn insert_events(&mut self, new: &[MacroEvent]) {
        let events = &mut self.draft.macros[self.macro_slot];
        let room = MACRO_EVENTS_MAX - events.len();
        if new.len() > room {
            self.notify(
                "not enough room in this macro (66 steps max)",
                Severity::Error,
            );
            return;
        }
        let at = if events.is_empty() {
            0
        } else {
            (self.macro_row + 1).min(events.len())
        };
        for (i, e) in new.iter().enumerate() {
            events.insert(at + i, *e);
        }
        self.macro_row = at + new.len() - 1;
        self.macro_focus_events = true;
    }

    fn start_recording(&mut self) {
        let releases = supports_keyboard_enhancement().unwrap_or(false);
        if releases {
            // key releases and modifier keys only arrive with the kitty protocol
            let _ = execute!(
                std::io::stdout(),
                PushKeyboardEnhancementFlags(
                    KeyboardEnhancementFlags::DISAMBIGUATE_ESCAPE_CODES
                        | KeyboardEnhancementFlags::REPORT_EVENT_TYPES
                        | KeyboardEnhancementFlags::REPORT_ALL_KEYS_AS_ESCAPE_CODES
                )
            );
        }
        let now = Instant::now();
        self.recording = Some(Recording {
            started: now,
            last: now,
            events: Vec::new(),
            releases,
        });
    }

    fn stop_recording(&mut self) {
        let Some(rec) = self.recording.take() else {
            return;
        };
        if rec.releases {
            let _ = execute!(std::io::stdout(), PopKeyboardEnhancementFlags);
        }
        if rec.events.is_empty() {
            self.notify("recording cancelled, nothing was pressed", Severity::Info);
            return;
        }
        let count = rec.events.len();
        self.insert_events(&rec.events);
        self.notify(format!("recorded {count} step(s)"), Severity::Success);
    }

    fn on_record_key(&mut self, key: KeyEvent) {
        if key.code == KeyCode::Esc {
            if key.kind != KeyEventKind::Release {
                self.stop_recording();
            }
            return;
        }
        if key.kind == KeyEventKind::Repeat {
            return;
        }
        let Some(usage) = keys::from_terminal(key.code) else {
            return;
        };
        let Some(rec) = self.recording.as_mut() else {
            return;
        };
        let room = MACRO_EVENTS_MAX - self.draft.macros[self.macro_slot].len();

        let now = Instant::now();
        let gap = now
            .duration_since(rec.last)
            .as_millis()
            .min(u16::MAX as u128) as u16;
        let mut new = Vec::new();
        if !rec.events.is_empty() && gap >= 10 {
            new.push(MacroEvent::Delay(gap / 10 * 10));
        }
        if rec.releases {
            match key.kind {
                KeyEventKind::Release => new.push(MacroEvent::KeyUp(usage)),
                _ => new.push(MacroEvent::KeyDown(usage)),
            }
        } else {
            // without releases each press becomes a short tap
            new.extend([
                MacroEvent::KeyDown(usage),
                MacroEvent::Delay(20),
                MacroEvent::KeyUp(usage),
            ]);
        }
        if rec.events.len() + new.len() > room {
            self.stop_recording();
            self.notify("macro is full, recording stopped", Severity::Error);
            return;
        }
        rec.events.extend(new);
        rec.last = now;
    }

    // ---------- performance ----------

    fn on_perf_key(&mut self, code: KeyCode) {
        let delta = match code {
            KeyCode::Up | KeyCode::Char('k') => {
                self.perf_row = clamp_add(self.perf_row, -1, PERF_ROWS);
                return;
            }
            KeyCode::Down | KeyCode::Char('j') => {
                self.perf_row = clamp_add(self.perf_row, 1, PERF_ROWS);
                return;
            }
            KeyCode::Left | KeyCode::Char('h') => -1,
            KeyCode::Right | KeyCode::Char('l') => 1,
            KeyCode::Enter | KeyCode::Char(' ') => 0,
            _ => return,
        };

        match self.perf_row {
            PERF_POLLING => {
                let p = self.profile_mut();
                let i = POLLING_RATES
                    .iter()
                    .position(|r| *r == p.polling_hz)
                    .unwrap_or(0);
                p.polling_hz = POLLING_RATES[clamp_add(i, delta, POLLING_RATES.len())];
            }
            PERF_SCROLL => {
                let p = self.profile_mut();
                p.scroll_speed =
                    (p.scroll_speed as i32 + delta).clamp(1, protocol::SCROLL_MAX as i32) as u8;
            }
            PERF_ACTIVE if delta == 0 => {
                self.draft.active_profile = self.profile as u8;
                self.notify(
                    format!(
                        "profile {} will be active after applying (a)",
                        self.profile + 1
                    ),
                    Severity::Info,
                );
            }
            PERF_COPY => {
                if delta != 0 {
                    self.copy_from =
                        (self.copy_from as i32 + delta).rem_euclid(PROFILES as i32) as usize;
                } else if self.copy_from == self.profile {
                    self.notify("pick another profile to copy from", Severity::Info);
                } else {
                    self.draft.profiles[self.profile] = self.draft.profiles[self.copy_from].clone();
                    self.notify(
                        format!(
                            "copied profile {} into profile {}",
                            self.copy_from + 1,
                            self.profile + 1
                        ),
                        Severity::Success,
                    );
                }
            }
            _ => {}
        }
    }

    // ---------- popups ----------

    fn on_popup_key(&mut self, key: KeyEvent) {
        let Some(popup) = self.popup.take() else {
            return;
        };
        let code = key.code;
        let shift = key.modifiers.contains(KeyModifiers::SHIFT);

        // popups put themselves back unless they are done
        self.popup = match popup {
            Popup::Help => None,
            Popup::Quit => match code {
                KeyCode::Char('a') => {
                    self.apply();
                    self.quit = self.pending() == 0;
                    None
                }
                KeyCode::Char('d') => {
                    self.quit = true;
                    None
                }
                KeyCode::Esc | KeyCode::Char('c') => None,
                _ => Some(Popup::Quit),
            },
            Popup::Text {
                title,
                hint,
                mut value,
                purpose,
            } => match code {
                KeyCode::Esc => None,
                KeyCode::Enter => {
                    if self.finish_text(purpose, value.trim()) {
                        None
                    } else {
                        Some(Popup::Text {
                            title,
                            hint,
                            value,
                            purpose,
                        })
                    }
                }
                KeyCode::Backspace => {
                    value.pop();
                    Some(Popup::Text {
                        title,
                        hint,
                        value,
                        purpose,
                    })
                }
                KeyCode::Char(c) => {
                    if value.chars().count() < 40 {
                        value.push(c);
                    }
                    Some(Popup::Text {
                        title,
                        hint,
                        value,
                        purpose,
                    })
                }
                _ => Some(Popup::Text {
                    title,
                    hint,
                    value,
                    purpose,
                }),
            },
            Popup::Picker {
                items,
                mut selected,
            } => match code {
                KeyCode::Esc => None,
                KeyCode::Up | KeyCode::Char('k') => {
                    selected = selected.saturating_sub(1);
                    Some(Popup::Picker { items, selected })
                }
                KeyCode::Down | KeyCode::Char('j') => {
                    selected = (selected + 1).min(items.len() - 1);
                    Some(Popup::Picker { items, selected })
                }
                KeyCode::PageUp => {
                    selected = selected.saturating_sub(8);
                    Some(Popup::Picker { items, selected })
                }
                KeyCode::PageDown => {
                    selected = (selected + 8).min(items.len() - 1);
                    Some(Popup::Picker { items, selected })
                }
                KeyCode::Enter | KeyCode::Char(' ') => {
                    let kind = items[selected].kind.clone();
                    self.pick(kind);
                    self.popup.take()
                }
                _ => Some(Popup::Picker { items, selected }),
            },
            Popup::Capture(target) => match code {
                KeyCode::Esc => None,
                _ => self.finish_capture(target, key),
            },
            Popup::Combo(mut c) => match code {
                KeyCode::Esc => None,
                KeyCode::Up | KeyCode::Char('k') => {
                    c.row = c.row.saturating_sub(1);
                    Some(Popup::Combo(c))
                }
                KeyCode::Down | KeyCode::Char('j') => {
                    c.row = (c.row + 1).min(5);
                    Some(Popup::Combo(c))
                }
                KeyCode::Enter | KeyCode::Char(' ') => match c.row {
                    0..=3 => {
                        c.mods ^= 1 << c.row;
                        Some(Popup::Combo(c))
                    }
                    4 => {
                        self.pending_combo = Some((c.mods, c.key));
                        Some(Popup::Capture(KeyTarget::ComboKey))
                    }
                    _ => {
                        if c.mods == 0 {
                            self.notify(
                                "pick at least one modifier, or use Keyboard key",
                                Severity::Error,
                            );
                            Some(Popup::Combo(c))
                        } else {
                            self.set_button(Action::Combo {
                                mods: c.mods,
                                key: c.key,
                            });
                            None
                        }
                    }
                },
                _ => Some(Popup::Combo(c)),
            },
            Popup::Macro(mut m) => {
                let delta = match code {
                    KeyCode::Left | KeyCode::Char('h') => -1,
                    KeyCode::Right | KeyCode::Char('l') => 1,
                    _ => 0,
                };
                match code {
                    KeyCode::Esc => None,
                    KeyCode::Up | KeyCode::Char('k') => {
                        m.row = m.row.saturating_sub(1);
                        Some(Popup::Macro(m))
                    }
                    KeyCode::Down | KeyCode::Char('j') => {
                        m.row = (m.row + 1).min(3);
                        Some(Popup::Macro(m))
                    }
                    KeyCode::Enter => {
                        let repeat = match m.mode {
                            0 => MacroRepeat::Times(1),
                            1 => MacroRepeat::Times(m.times.max(1)),
                            2 => MacroRepeat::WhileHeld,
                            _ => MacroRepeat::UntilPressedAgain,
                        };
                        if self.draft.macros[m.slot as usize].is_empty() {
                            self.notify(
                                format!(
                                    "{} is empty: record it in the Macros tab",
                                    self.macro_name(m.slot as usize)
                                ),
                                Severity::Info,
                            );
                        }
                        self.set_button(Action::Macro {
                            slot: m.slot,
                            repeat,
                        });
                        None
                    }
                    _ if delta != 0 => {
                        match m.row {
                            0 => m.slot = (m.slot as i32 + delta).rem_euclid(MACROS as i32) as u8,
                            1 => m.mode = (m.mode as i32 + delta).rem_euclid(4) as usize,
                            _ => {
                                let step = if shift { 10 } else { 1 };
                                m.times = (m.times as i32 + delta * step).clamp(1, 9999) as u16;
                            }
                        }
                        Some(Popup::Macro(m))
                    }
                    _ => Some(Popup::Macro(m)),
                }
            }
            Popup::Fire(mut f) => {
                let delta = match code {
                    KeyCode::Left | KeyCode::Char('h') => -1,
                    KeyCode::Right | KeyCode::Char('l') => 1,
                    _ => 0,
                };
                match code {
                    KeyCode::Esc => None,
                    KeyCode::Up | KeyCode::Char('k') => {
                        f.row = f.row.saturating_sub(1);
                        Some(Popup::Fire(f))
                    }
                    KeyCode::Down | KeyCode::Char('j') => {
                        f.row = (f.row + 1).min(3);
                        Some(Popup::Fire(f))
                    }
                    KeyCode::Enter if f.row == 0 => {
                        self.pending_fire = Some((f.times, f.interval_ms));
                        Some(Popup::Capture(KeyTarget::FireKey))
                    }
                    KeyCode::Enter => {
                        self.set_button(Action::Fire {
                            key: f.key,
                            times: f.times,
                            interval_ms: f.interval_ms,
                        });
                        None
                    }
                    KeyCode::Char('m') if f.row == 0 => {
                        f.key = 0x81;
                        Some(Popup::Fire(f))
                    }
                    _ if delta != 0 => {
                        let step = if shift { 10 } else { 1 };
                        match f.row {
                            1 => f.times = (f.times as i32 + delta * step).clamp(1, 255) as u8,
                            2 => {
                                f.interval_ms = (f.interval_ms as i32 + delta * step * 10)
                                    .clamp(10, 2550)
                                    as u16
                            }
                            _ => {}
                        }
                        Some(Popup::Fire(f))
                    }
                    _ => Some(Popup::Fire(f)),
                }
            }
            Popup::Sniper(step) => match code {
                KeyCode::Esc => None,
                KeyCode::Left | KeyCode::Char('h') => Some(Popup::Sniper(
                    step.saturating_sub(if shift { 10 } else { 1 }).max(1),
                )),
                KeyCode::Right | KeyCode::Char('l') => {
                    Some(Popup::Sniper((step + if shift { 10 } else { 1 }).min(50)))
                }
                KeyCode::Enter => {
                    self.set_button(Action::Sniper(step));
                    None
                }
                _ => Some(Popup::Sniper(step)),
            },
            Popup::AddEvent(mut e) => {
                let delta = match code {
                    KeyCode::Left | KeyCode::Char('h') => -1,
                    KeyCode::Right | KeyCode::Char('l') => 1,
                    _ => 0,
                };
                match code {
                    KeyCode::Esc => None,
                    KeyCode::Up | KeyCode::Char('k') => {
                        e.row = e.row.saturating_sub(1);
                        Some(Popup::AddEvent(e))
                    }
                    KeyCode::Down | KeyCode::Char('j') => {
                        e.row = (e.row + 1).min(EVENT_CHOICES.len() - 1);
                        Some(Popup::AddEvent(e))
                    }
                    KeyCode::Enter => {
                        let button = MouseButton::ALL[e.button];
                        match e.row {
                            0 => {
                                self.popup = Some(Popup::Capture(KeyTarget::MacroTap));
                                return;
                            }
                            1 => self.insert_events(&[
                                MacroEvent::MouseDown(button),
                                MacroEvent::Delay(20),
                                MacroEvent::MouseUp(button),
                            ]),
                            2 => self.insert_events(&[MacroEvent::Delay(e.delay)]),
                            3 => self.insert_events(&[MacroEvent::MouseDown(button)]),
                            _ => self.insert_events(&[MacroEvent::MouseUp(button)]),
                        }
                        None
                    }
                    _ if delta != 0 => {
                        if e.row == 2 {
                            let step = if shift { 100 } else { 10 };
                            e.delay = (e.delay as i32 + delta * step).clamp(10, 60_000) as u16;
                        } else if e.row != 0 {
                            e.button = (e.button as i32 + delta)
                                .rem_euclid(MouseButton::ALL.len() as i32)
                                as usize;
                        }
                        Some(Popup::AddEvent(e))
                    }
                    _ => Some(Popup::AddEvent(e)),
                }
            }
        };
    }

    fn finish_capture(&mut self, target: KeyTarget, key: KeyEvent) -> Option<Popup> {
        let Some(usage) = keys::from_terminal(key.code) else {
            self.notify(
                "this key cannot be read from the terminal, pick another",
                Severity::Error,
            );
            return Some(Popup::Capture(target));
        };
        match target {
            KeyTarget::ButtonKey => {
                self.set_button(Action::Key(usage));
                None
            }
            KeyTarget::ComboKey => {
                let (mods, _) = self.pending_combo.take().unwrap_or((keys::MOD_CTRL, 0));
                Some(Popup::Combo(Combo {
                    mods,
                    key: usage,
                    row: 5,
                }))
            }
            KeyTarget::FireKey => {
                let (times, interval_ms) = self.pending_fire.take().unwrap_or((3, 50));
                Some(Popup::Fire(Fire {
                    key: usage,
                    times,
                    interval_ms,
                    row: 3,
                }))
            }
            KeyTarget::MacroTap => {
                self.insert_events(&[
                    MacroEvent::KeyDown(usage),
                    MacroEvent::Delay(20),
                    MacroEvent::KeyUp(usage),
                ]);
                None
            }
        }
    }

    // returns false to keep the popup open (invalid value)
    fn finish_text(&mut self, purpose: TextPurpose, value: &str) -> bool {
        match purpose {
            TextPurpose::DpiX(row) | TextPurpose::DpiY(row) => {
                let Ok(dpi) = value
                    .trim_end_matches(|c: char| c.is_alphabetic())
                    .trim()
                    .parse::<u32>()
                else {
                    self.notify("type a number, like 1600", Severity::Error);
                    return false;
                };
                let step = Dpi::Step(protocol::dpi_to_step(dpi));
                let level = &mut self.draft.profiles[self.profile].levels[row];
                if matches!(purpose, TextPurpose::DpiY(_)) {
                    level.y = step;
                } else {
                    level.x = step;
                    if level.linked {
                        level.y = step;
                    }
                }
                if step.value() != dpi {
                    self.notify(format!("rounded to {} DPI", step.value()), Severity::Info);
                }
                true
            }
            TextPurpose::Color => {
                let hex = value.trim_start_matches('#');
                let parsed = (hex.len() == 6)
                    .then(|| {
                        let ch = |i: usize| u8::from_str_radix(&hex[i..i + 2], 16).ok();
                        Some([ch(0)?, ch(2)?, ch(4)?])
                    })
                    .flatten();
                match parsed {
                    Some(color) => {
                        self.profile_mut().lighting.color = color;
                        true
                    }
                    None => {
                        self.notify("use 6 hex digits, like ff8800", Severity::Error);
                        false
                    }
                }
            }
            TextPurpose::Delay(row) => match value.parse::<u16>() {
                Ok(ms) if ms >= 10 => {
                    self.draft.macros[self.macro_slot][row] = MacroEvent::Delay(ms / 10 * 10);
                    true
                }
                _ => {
                    self.notify("type milliseconds, 10-65530", Severity::Error);
                    false
                }
            },
            TextPurpose::RenameMacro(slot) => {
                self.macro_names[slot] = value.to_string();
                if let Err(e) = persist::save_macro_names(&self.macro_names) {
                    self.notify(format!("could not save the name: {e}"), Severity::Error);
                }
                true
            }
        }
    }
}
