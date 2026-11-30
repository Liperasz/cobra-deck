// settings of the redragon m711 cobra and how they sit in its config memory.
// the layout comes from reverse engineering the official windows configurator
// (see docs/protocol.md); everything here is plain data, no i/o.

use crate::keys;

pub const PROFILES: usize = 5;
pub const DPI_LEVELS: usize = 5;
pub const BUTTONS: usize = 8;
pub const MACROS: usize = 15;

// bytes read from the mouse: everything up to the end of the last macro
pub const MEMORY_SIZE: usize = 0x10a0;

const SCROLL_SPEED: usize = 0x0020;
const ACTIVE_PROFILE: usize = 0x002c;
const POLLING_RATE: usize = 0x0032;
const PROFILE_BASE: [usize; PROFILES] = [0x0040, 0x0100, 0x01b0, 0x0260, 0x0310];
const LIGHTING: usize = 0x0449;
const MACRO_BASE: usize = 0x0478;
pub const MACRO_BYTES: usize = 200;

// "reload" flags sent after writing (f1 command)
pub const RELOAD_ALL: [u8; 5] = [0x04, 0x01, 0x02, 0x08, 0x10];

// ---------- dpi ----------

// the official app stores a dpi as a step: 1..=50 is 100..5000 by 100,
// 51..=75 is 5200..10000 by 200. each step has a sensor code; steps above 50
// use the code table again with a "double" flag.
pub const DPI_STEPS: u8 = 75;

const DPI_CODES: [u8; 51] = [
    0x00, 0x02, 0x04, 0x06, 0x08, 0x0b, 0x0d, 0x0f, 0x12, 0x14, 0x16, 0x19, 0x1b, 0x1d, 0x20, 0x22,
    0x24, 0x27, 0x29, 0x2b, 0x2e, 0x30, 0x32, 0x34, 0x37, 0x39, 0x3b, 0x3e, 0x40, 0x42, 0x45, 0x47,
    0x49, 0x4c, 0x4e, 0x50, 0x53, 0x55, 0x57, 0x5a, 0x5c, 0x5e, 0x61, 0x63, 0x65, 0x68, 0x6a, 0x6c,
    0x6f, 0x71, 0x73,
];

pub fn step_to_dpi(step: u8) -> u32 {
    let step = step.clamp(1, DPI_STEPS) as u32;
    if step <= 50 {
        step * 100
    } else {
        5000 + (step - 50) * 200
    }
}

// nearest step for a dpi value typed by the user
pub fn dpi_to_step(dpi: u32) -> u8 {
    let dpi = dpi.clamp(100, 10000);
    if dpi <= 5000 {
        ((dpi + 50) / 100) as u8
    } else {
        (50 + (dpi - 5000 + 100) / 200) as u8
    }
}

fn step_to_code(step: u8) -> (u8, bool) {
    let step = step.clamp(1, DPI_STEPS);
    if step <= 50 {
        (DPI_CODES[step as usize], false)
    } else {
        // 5200 dpi uses the code of 2600 with the flag, and so on
        (DPI_CODES[(step as usize - 50) + 25], true)
    }
}

// a dpi as stored on the mouse; codes that are not one of the official steps
// (the factory default has one) are kept as they are until the user changes them
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dpi {
    Step(u8),
    Raw { code: u8, double: bool },
}

impl Dpi {
    fn decode(code: u8, flag: u8) -> Dpi {
        let double = flag & 0x01 != 0;
        let range = if double { 26..=50 } else { 1..=50 };
        for i in range {
            if DPI_CODES[i] == code {
                let step = if double { i as u8 + 25 } else { i as u8 };
                return Dpi::Step(step);
            }
        }
        Dpi::Raw { code, double }
    }

    fn encode(self) -> (u8, u8) {
        match self {
            Dpi::Step(step) => {
                let (code, double) = step_to_code(step);
                (code, double as u8)
            }
            Dpi::Raw { code, double } => (code, double as u8),
        }
    }

    // approximate for raw codes: the steps are about 43.5 dpi per code unit
    pub fn value(self) -> u32 {
        match self {
            Dpi::Step(step) => step_to_dpi(step),
            Dpi::Raw { code, double } => {
                let base = (code as f32 / 0.023).round() as u32;
                let dpi = if double { base * 2 } else { base };
                (dpi + 50) / 100 * 100
            }
        }
    }

    pub fn is_exact(self) -> bool {
        matches!(self, Dpi::Step(_))
    }

    pub fn step(self) -> u8 {
        match self {
            Dpi::Step(step) => step,
            Dpi::Raw { .. } => dpi_to_step(self.value()),
        }
    }

    // moves by whole steps (100 dpi below 5000, 200 above)
    pub fn nudge(self, delta: i32) -> Dpi {
        let step = (self.step() as i32 + delta).clamp(1, DPI_STEPS as i32);
        Dpi::Step(step as u8)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DpiLevel {
    pub enabled: bool,
    pub x: Dpi,
    pub y: Dpi,
    // y follows x; the factory default stores y as 0, which means the same
    pub linked: bool,
}

impl DpiLevel {
    fn decode(bytes: &[u8]) -> DpiLevel {
        let x = Dpi::decode(bytes[1], bytes[2]);
        let (y, linked) = if bytes[3] == 0 && bytes[4] == 0 {
            (x, true)
        } else {
            let y = Dpi::decode(bytes[3], bytes[4]);
            (y, y == x)
        };
        DpiLevel {
            enabled: bytes[0] != 0,
            x,
            y,
            linked,
        }
    }

    fn encode(&self) -> [u8; 5] {
        let (xc, xf) = self.x.encode();
        let (yc, yf) = if self.linked {
            (xc, xf)
        } else {
            self.y.encode()
        };
        [self.enabled as u8, xc, xf, yc, yf]
    }
}

// ---------- polling rate ----------

pub const POLLING_RATES: [u16; 4] = [125, 250, 500, 1000];

fn polling_code(hz: u16) -> u8 {
    match hz {
        125 => 8,
        250 => 4,
        500 => 2,
        _ => 1,
    }
}

fn polling_hz(code: u8) -> u16 {
    match code {
        8 => 125,
        4 => 250,
        2 => 500,
        1 => 1000,
        // unknown values show as the safest rate
        _ => 125,
    }
}

// ---------- lighting ----------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LightMode {
    Static,
    Breathing,
    ColorfulBreathing,
    Wave,
    Alternating,
    Reactive,
    Flashing,
    Off,
    Raw(u8, u8),
}

pub const LIGHT_MODES: [LightMode; 8] = [
    LightMode::Static,
    LightMode::Breathing,
    LightMode::ColorfulBreathing,
    LightMode::Wave,
    LightMode::Alternating,
    LightMode::Reactive,
    LightMode::Flashing,
    LightMode::Off,
];

impl LightMode {
    // (mode byte, sub mode byte) as the official app writes them for this mouse
    fn bytes(self) -> (u8, u8) {
        match self {
            LightMode::Breathing => (1, 0x04),
            LightMode::ColorfulBreathing => (1, 0x08),
            LightMode::Static => (1, 0x02),
            LightMode::Wave => (2, 0x00),
            LightMode::Alternating => (6, 0x00),
            LightMode::Reactive => (7, 0x00),
            LightMode::Flashing => (1, 0x10),
            LightMode::Off => (0, 0x00),
            LightMode::Raw(m, s) => (m, s),
        }
    }

    fn from_bytes(mode: u8, sub: u8) -> LightMode {
        LIGHT_MODES
            .iter()
            .copied()
            .find(|m| m.bytes() == (mode, sub))
            .unwrap_or(LightMode::Raw(mode, sub))
    }

    pub fn name(self) -> String {
        match self {
            LightMode::Static => "Static".into(),
            LightMode::Breathing => "Breathing".into(),
            LightMode::ColorfulBreathing => "Colorful breathing".into(),
            LightMode::Wave => "Wave".into(),
            LightMode::Alternating => "Alternating".into(),
            LightMode::Reactive => "Reactive".into(),
            LightMode::Flashing => "Flashing".into(),
            LightMode::Off => "Off".into(),
            LightMode::Raw(m, s) => format!("Unknown ({m:02x} {s:02x})"),
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            LightMode::Static => "always on in the chosen color",
            LightMode::Breathing => "fades in and out in the chosen color",
            LightMode::ColorfulBreathing => "fades in and out cycling through colors",
            LightMode::Wave => "colors flow along the light strip",
            LightMode::Alternating => "switches between colors",
            LightMode::Reactive => "lights up when a button is pressed",
            LightMode::Flashing => "blinks in the chosen color",
            LightMode::Off => "lights off",
            LightMode::Raw(..) => "set by another program; pick a mode to replace it",
        }
    }

    pub fn uses_color(self) -> bool {
        matches!(
            self,
            LightMode::Static
                | LightMode::Breathing
                | LightMode::Flashing
                | LightMode::Reactive
                | LightMode::Raw(..)
        )
    }

    pub fn uses_speed(self) -> bool {
        !matches!(self, LightMode::Static | LightMode::Off)
    }

    pub fn uses_brightness(self) -> bool {
        !matches!(self, LightMode::Off)
    }
}

pub const SPEED_MAX: u8 = 8;
pub const BRIGHTNESS_MAX: u8 = 3;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Lighting {
    pub mode: LightMode,
    pub color: [u8; 3],
    // 1 (slow) ..= 8 (fast); stored on the mouse as 9 - speed
    pub speed: u8,
    pub brightness: u8,
}

impl Lighting {
    fn decode(bytes: &[u8]) -> Lighting {
        Lighting {
            color: [bytes[0], bytes[1], bytes[2]],
            mode: LightMode::from_bytes(bytes[3], bytes[5]),
            speed: 9u8.saturating_sub(bytes[4]).clamp(1, SPEED_MAX),
            brightness: bytes[6],
        }
    }

    fn encode(&self) -> [u8; 7] {
        let (mode, sub) = self.mode.bytes();
        [
            self.color[0],
            self.color[1],
            self.color[2],
            mode,
            9 - self.speed.clamp(1, SPEED_MAX),
            sub,
            self.brightness,
        ]
    }
}

// ---------- buttons ----------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MacroRepeat {
    Times(u16),
    WhileHeld,
    UntilPressedAgain,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    LeftClick,
    RightClick,
    MiddleClick,
    Forward,
    Back,
    DpiUp,
    DpiDown,
    DpiCycle,
    ScrollUp,
    ScrollDown,
    ProfileCycle,
    ProfileUp,
    ProfileDown,
    PollingUp,
    PollingDown,
    LightingSwitch,
    // hid consumer usage (media keys) or the app's shortcut codes (ff xx)
    Media(u8, u8),
    Combo {
        mods: u8,
        key: u8,
    },
    Key(u8),
    Macro {
        slot: u8,
        repeat: MacroRepeat,
    },
    Fire {
        key: u8,
        times: u8,
        interval_ms: u16,
    },
    Sniper(u8),
    Disabled,
    Raw([u8; 4]),
}

pub struct Preset {
    pub group: &'static str,
    pub name: &'static str,
    pub action: Action,
}

const fn preset(group: &'static str, name: &'static str, action: Action) -> Preset {
    Preset {
        group,
        name,
        action,
    }
}

// every simple action the official app offers for this mouse; actions that
// need a value (key, combo, macro, fire, sniper) are added by the picker
pub const PRESETS: &[Preset] = &[
    preset("Mouse", "Left click", Action::LeftClick),
    preset("Mouse", "Right click", Action::RightClick),
    preset("Mouse", "Middle click", Action::MiddleClick),
    preset("Mouse", "Forward", Action::Forward),
    preset("Mouse", "Back", Action::Back),
    preset("Mouse", "Scroll up", Action::ScrollUp),
    preset("Mouse", "Scroll down", Action::ScrollDown),
    preset("DPI", "DPI +", Action::DpiUp),
    preset("DPI", "DPI -", Action::DpiDown),
    preset("DPI", "DPI cycle", Action::DpiCycle),
    preset("Profile", "Next profile (cycle)", Action::ProfileCycle),
    preset("Profile", "Profile +", Action::ProfileUp),
    preset("Profile", "Profile -", Action::ProfileDown),
    preset("Polling", "Polling rate +", Action::PollingUp),
    preset("Polling", "Polling rate -", Action::PollingDown),
    preset("Lighting", "Lighting mode switch", Action::LightingSwitch),
    preset("Media", "Play / pause", Action::Media(0xcd, 0x00)),
    preset("Media", "Stop", Action::Media(0xb7, 0x00)),
    preset("Media", "Previous track", Action::Media(0xb6, 0x00)),
    preset("Media", "Next track", Action::Media(0xb5, 0x00)),
    preset("Media", "Volume up", Action::Media(0xe9, 0x00)),
    preset("Media", "Volume down", Action::Media(0xea, 0x00)),
    preset("Media", "Mute", Action::Media(0xe2, 0x00)),
    preset("Media", "Media player", Action::Media(0x83, 0x01)),
    preset("Media", "Mail", Action::Media(0x8a, 0x01)),
    preset("Browser", "Home", Action::Media(0xff, 0x1f)),
    preset("Browser", "Back", Action::Media(0xff, 0x20)),
    preset("Browser", "Forward", Action::Media(0xff, 0x21)),
    preset("Browser", "Stop", Action::Media(0xff, 0x22)),
    preset("Browser", "Refresh", Action::Media(0xff, 0x23)),
    preset("Browser", "Search", Action::Media(0xff, 0x24)),
    preset("Browser", "Favorites", Action::Media(0xff, 0x25)),
    preset(
        "Shortcut",
        "Cut (Ctrl+X)",
        Action::Combo {
            mods: keys::MOD_CTRL,
            key: 0x1b,
        },
    ),
    preset(
        "Shortcut",
        "Copy (Ctrl+C)",
        Action::Combo {
            mods: keys::MOD_CTRL,
            key: 0x06,
        },
    ),
    preset(
        "Shortcut",
        "Paste (Ctrl+V)",
        Action::Combo {
            mods: keys::MOD_CTRL,
            key: 0x19,
        },
    ),
    preset(
        "Shortcut",
        "Select all (Ctrl+A)",
        Action::Combo {
            mods: keys::MOD_CTRL,
            key: 0x04,
        },
    ),
    preset(
        "Shortcut",
        "Find (Ctrl+F)",
        Action::Combo {
            mods: keys::MOD_CTRL,
            key: 0x09,
        },
    ),
    preset(
        "Shortcut",
        "New (Ctrl+N)",
        Action::Combo {
            mods: keys::MOD_CTRL,
            key: 0x11,
        },
    ),
    preset(
        "Shortcut",
        "Print (Ctrl+P)",
        Action::Combo {
            mods: keys::MOD_CTRL,
            key: 0x13,
        },
    ),
    preset(
        "Shortcut",
        "Save (Ctrl+S)",
        Action::Combo {
            mods: keys::MOD_CTRL,
            key: 0x16,
        },
    ),
    preset(
        "Shortcut",
        "Switch window (Alt+Tab)",
        Action::Combo {
            mods: keys::MOD_ALT,
            key: 0x2b,
        },
    ),
    preset(
        "Shortcut",
        "Close window (Alt+F4)",
        Action::Combo {
            mods: keys::MOD_ALT,
            key: 0x3d,
        },
    ),
    preset("Other", "Disabled", Action::Disabled),
];

impl Action {
    fn decode(b: [u8; 4]) -> Action {
        match b {
            [0x81, 0, 0, 0] => Action::LeftClick,
            [0x82, 0, 0, 0] => Action::RightClick,
            [0x83, 0, 0, 0] => Action::MiddleClick,
            [0x85, 0, 0, 0] => Action::Forward,
            [0x84, 0, 0, 0] => Action::Back,
            [0x8a, 0, 0, 0] => Action::DpiUp,
            [0x89, 0, 0, 0] => Action::DpiDown,
            [0x88, 0, 0, 0] => Action::DpiCycle,
            [0x8b, 0, 0, 0] => Action::ScrollUp,
            [0x8c, 0, 0, 0] => Action::ScrollDown,
            [0x8d, 0, 0, 0] => Action::ProfileCycle,
            [0x94, 0, 0, 0] => Action::ProfileUp,
            [0x95, 0, 0, 0] => Action::ProfileDown,
            [0x97, 0, 0, 0] => Action::PollingUp,
            [0x98, 0, 0, 0] => Action::PollingDown,
            [0x9b, 0x04, 0, 0] => Action::LightingSwitch,
            [0x8e, 0x01, lo, hi] => Action::Media(lo, hi),
            [0x8f, mods, key, 0] => Action::Combo { mods, key },
            [0x90, 0, key, 0] => Action::Key(key),
            [0x91, slot, lo, hi] => {
                let index = slot & 0x3f;
                if index as usize >= MACROS {
                    return Action::Raw(b);
                }
                let repeat = match slot & 0xc0 {
                    0x80 => MacroRepeat::WhileHeld,
                    0x40 => MacroRepeat::UntilPressedAgain,
                    _ => MacroRepeat::Times(u16::from_le_bytes([lo, hi])),
                };
                Action::Macro {
                    slot: index,
                    repeat,
                }
            }
            [0x99, key, times, interval] => Action::Fire {
                key,
                times,
                interval_ms: interval as u16 * 10,
            },
            [0x9a, 0x01, x, _] => match Dpi::decode(x, 0) {
                Dpi::Step(step) => Action::Sniper(step),
                Dpi::Raw { .. } => Action::Raw(b),
            },
            [0, 0, 0, 0] => Action::Disabled,
            _ => Action::Raw(b),
        }
    }

    fn encode(self) -> [u8; 4] {
        match self {
            Action::LeftClick => [0x81, 0, 0, 0],
            Action::RightClick => [0x82, 0, 0, 0],
            Action::MiddleClick => [0x83, 0, 0, 0],
            Action::Forward => [0x85, 0, 0, 0],
            Action::Back => [0x84, 0, 0, 0],
            Action::DpiUp => [0x8a, 0, 0, 0],
            Action::DpiDown => [0x89, 0, 0, 0],
            Action::DpiCycle => [0x88, 0, 0, 0],
            Action::ScrollUp => [0x8b, 0, 0, 0],
            Action::ScrollDown => [0x8c, 0, 0, 0],
            Action::ProfileCycle => [0x8d, 0, 0, 0],
            Action::ProfileUp => [0x94, 0, 0, 0],
            Action::ProfileDown => [0x95, 0, 0, 0],
            Action::PollingUp => [0x97, 0, 0, 0],
            Action::PollingDown => [0x98, 0, 0, 0],
            Action::LightingSwitch => [0x9b, 0x04, 0, 0],
            Action::Media(lo, hi) => [0x8e, 0x01, lo, hi],
            Action::Combo { mods, key } => [0x8f, mods, key, 0],
            Action::Key(key) => [0x90, 0, key, 0],
            Action::Macro { slot, repeat } => {
                let slot = slot.min(MACROS as u8 - 1);
                match repeat {
                    MacroRepeat::Times(n) => {
                        let [lo, hi] = n.max(1).to_le_bytes();
                        [0x91, slot, lo, hi]
                    }
                    MacroRepeat::WhileHeld => [0x91, slot | 0x80, 0xff, 0xff],
                    MacroRepeat::UntilPressedAgain => [0x91, slot | 0x40, 0xff, 0xff],
                }
            }
            Action::Fire {
                key,
                times,
                interval_ms,
            } => [0x99, key, times.max(1), (interval_ms / 10).min(255) as u8],
            Action::Sniper(step) => {
                // sniper only takes the plain code table (up to 5000 dpi)
                let (code, _) = step_to_code(step.min(50));
                [0x9a, 0x01, code, code]
            }
            Action::Disabled => [0, 0, 0, 0],
            Action::Raw(b) => b,
        }
    }

    pub fn label(self) -> String {
        if let Some(p) = PRESETS.iter().find(|p| p.action == self) {
            return match p.group {
                "Mouse" | "DPI" | "Profile" | "Polling" | "Lighting" | "Other" => p.name.into(),
                group => format!("{group}: {}", p.name),
            };
        }
        match self {
            Action::Key(key) => format!("Key {}", keys::name(key)),
            Action::Combo { mods, key } => {
                format!("Combo {}+{}", keys::modifiers_label(mods), keys::name(key))
            }
            Action::Macro { slot, repeat } => {
                let how = match repeat {
                    MacroRepeat::Times(1) => "once".to_string(),
                    MacroRepeat::Times(n) => format!("{n} times"),
                    MacroRepeat::WhileHeld => "while held".into(),
                    MacroRepeat::UntilPressedAgain => "until pressed again".into(),
                };
                format!("Macro {} ({how})", slot + 1)
            }
            Action::Fire {
                key,
                times,
                interval_ms,
            } => {
                let target = if key == 0x81 {
                    "left click".to_string()
                } else {
                    keys::name(key)
                };
                format!("Fire {target} ×{times} every {interval_ms} ms")
            }
            Action::Sniper(step) => format!("Sniper {} DPI while held", step_to_dpi(step)),
            Action::Media(lo, hi) => format!("Media 0x{hi:02x}{lo:02x}"),
            Action::Raw(b) => format!(
                "Unknown ({:02x} {:02x} {:02x} {:02x})",
                b[0], b[1], b[2], b[3]
            ),
            _ => format!("{self:?}"),
        }
    }
}

pub const BUTTON_NAMES: [&str; BUTTONS] = [
    "Left button",
    "Right button",
    "Wheel click",
    "Forward (side, front)",
    "Back (side, rear)",
    "DPI + (behind wheel)",
    "DPI - (behind wheel)",
    "Lighting (top)",
];

// ---------- macros ----------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MouseButton {
    Left,
    Right,
    Middle,
    Back,
    Forward,
}

impl MouseButton {
    pub const ALL: [MouseButton; 5] = [
        MouseButton::Left,
        MouseButton::Right,
        MouseButton::Middle,
        MouseButton::Back,
        MouseButton::Forward,
    ];

    fn bit(self) -> u8 {
        match self {
            MouseButton::Left => 0x01,
            MouseButton::Right => 0x02,
            MouseButton::Middle => 0x04,
            MouseButton::Back => 0x08,
            MouseButton::Forward => 0x10,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            MouseButton::Left => "left button",
            MouseButton::Right => "right button",
            MouseButton::Middle => "middle button",
            MouseButton::Back => "back button",
            MouseButton::Forward => "forward button",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MacroEvent {
    KeyDown(u8),
    KeyUp(u8),
    MouseDown(MouseButton),
    MouseUp(MouseButton),
    Delay(u16),
    Move { x: i8, y: i8 },
    Raw([u8; 3]),
}

// 3 bytes per event, so a slot holds 66 of them
pub const MACRO_EVENTS_MAX: usize = MACRO_BYTES / 3;

impl MacroEvent {
    fn decode(b: [u8; 3]) -> MacroEvent {
        let button = |bit: u8| MouseButton::ALL.into_iter().find(|m| m.bit() == bit);
        match b {
            [0x84, key, _] => MacroEvent::KeyDown(key),
            [0x04, key, _] => MacroEvent::KeyUp(key),
            [0x81, bit, _] if button(bit).is_some() => MacroEvent::MouseDown(button(bit).unwrap()),
            [0x01, bit, _] if button(bit).is_some() => MacroEvent::MouseUp(button(bit).unwrap()),
            // waits are stored in 10 ms units
            [0x06, lo, hi] => MacroEvent::Delay(u16::from_le_bytes([lo, hi]).saturating_mul(10)),
            [0x02, x, y] => MacroEvent::Move {
                x: x as i8,
                y: y as i8,
            },
            _ => MacroEvent::Raw(b),
        }
    }

    fn encode(self) -> [u8; 3] {
        match self {
            MacroEvent::KeyDown(key) => [0x84, key, 0],
            MacroEvent::KeyUp(key) => [0x04, key, 0],
            MacroEvent::MouseDown(b) => [0x81, b.bit(), 0],
            MacroEvent::MouseUp(b) => [0x01, b.bit(), 0],
            MacroEvent::Delay(ms) => {
                let [lo, hi] = (ms / 10).max(1).to_le_bytes();
                [0x06, lo, hi]
            }
            MacroEvent::Move { x, y } => [0x02, x as u8, y as u8],
            MacroEvent::Raw(b) => b,
        }
    }

    pub fn label(self) -> String {
        match self {
            MacroEvent::KeyDown(k) => format!("press   {}", keys::name(k)),
            MacroEvent::KeyUp(k) => format!("release {}", keys::name(k)),
            MacroEvent::MouseDown(b) => format!("press   {}", b.name()),
            MacroEvent::MouseUp(b) => format!("release {}", b.name()),
            MacroEvent::Delay(ms) => format!("wait    {ms} ms"),
            MacroEvent::Move { x, y } => format!("move    x {x:+} y {y:+}"),
            MacroEvent::Raw(b) => format!("unknown {:02x} {:02x} {:02x}", b[0], b[1], b[2]),
        }
    }
}

fn decode_macro(bytes: &[u8]) -> Vec<MacroEvent> {
    let mut events = Vec::new();
    for chunk in bytes.as_chunks::<3>().0 {
        // zero padding ends the macro; the factory leaves 0xff filler in some slots
        if *chunk == [0, 0, 0] || chunk[0] == 0xff {
            break;
        }
        events.push(MacroEvent::decode(*chunk));
    }
    events
}

fn encode_macro(events: &[MacroEvent]) -> [u8; MACRO_BYTES] {
    let mut out = [0u8; MACRO_BYTES];
    for (i, event) in events.iter().take(MACRO_EVENTS_MAX).enumerate() {
        out[i * 3..i * 3 + 3].copy_from_slice(&event.encode());
    }
    out
}

// ---------- whole configuration ----------

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Profile {
    pub polling_hz: u16,
    pub scroll_speed: u8,
    // dpi level the mouse is on (it also changes with the dpi buttons)
    pub current_level: u8,
    pub levels: [DpiLevel; DPI_LEVELS],
    pub buttons: [Action; BUTTONS],
    pub lighting: Lighting,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Settings {
    pub active_profile: u8,
    pub profiles: [Profile; PROFILES],
    pub macros: [Vec<MacroEvent>; MACROS],
}

pub const SCROLL_MAX: u8 = 10;

// one write to the config memory
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Write {
    pub address: u16,
    pub data: Vec<u8>,
}

fn level_address(profile: usize, level: usize) -> usize {
    PROFILE_BASE[profile] + 4 + level * 6
}

fn button_address(profile: usize, button: usize) -> usize {
    PROFILE_BASE[profile] + 0x42 + button * 4
}

fn macro_address(slot: usize) -> usize {
    MACRO_BASE + slot * MACRO_BYTES
}

impl Settings {
    pub fn decode(mem: &[u8]) -> Settings {
        assert!(mem.len() >= MEMORY_SIZE, "memory image too short");

        let profiles = std::array::from_fn(|p| {
            let base = PROFILE_BASE[p];
            Profile {
                polling_hz: polling_hz(mem[POLLING_RATE + p * 2]),
                scroll_speed: mem[SCROLL_SPEED + p * 2].clamp(1, SCROLL_MAX),
                current_level: mem[base + 2].min(DPI_LEVELS as u8 - 1),
                levels: std::array::from_fn(|l| {
                    let a = level_address(p, l);
                    DpiLevel::decode(&mem[a..a + 5])
                }),
                buttons: std::array::from_fn(|b| {
                    let a = button_address(p, b);
                    Action::decode([mem[a], mem[a + 1], mem[a + 2], mem[a + 3]])
                }),
                lighting: {
                    let a = LIGHTING + p * 8;
                    Lighting::decode(&mem[a..a + 7])
                },
            }
        });

        Settings {
            active_profile: mem[ACTIVE_PROFILE].min(PROFILES as u8 - 1),
            profiles,
            macros: std::array::from_fn(|m| {
                let a = macro_address(m);
                decode_macro(&mem[a..a + MACRO_BYTES])
            }),
        }
    }

    // the writes that turn `old` (what the mouse has) into `self`, one per
    // changed field, in the same units the official app writes them
    pub fn diff(&self, old: &Settings) -> Vec<Write> {
        let mut out = Vec::new();
        let mut push = |address: usize, data: &[u8]| {
            out.push(Write {
                address: address as u16,
                data: data.to_vec(),
            })
        };

        for p in 0..PROFILES {
            let (new, prev) = (&self.profiles[p], &old.profiles[p]);

            for l in 0..DPI_LEVELS {
                if new.levels[l].encode() != prev.levels[l].encode() {
                    push(level_address(p, l), &new.levels[l].encode());
                }
            }
            if new.current_level != prev.current_level {
                push(PROFILE_BASE[p] + 2, &[new.current_level]);
            }
            for b in 0..BUTTONS {
                if new.buttons[b] != prev.buttons[b] {
                    push(button_address(p, b), &new.buttons[b].encode());
                }
            }
            if new.lighting.encode() != prev.lighting.encode() {
                push(LIGHTING + p * 8, &new.lighting.encode());
            }
            if new.polling_hz != prev.polling_hz {
                push(POLLING_RATE + p * 2, &[polling_code(new.polling_hz), 0]);
            }
            if new.scroll_speed != prev.scroll_speed {
                push(SCROLL_SPEED + p * 2, &[new.scroll_speed, 0]);
            }
        }

        for m in 0..MACROS {
            if self.macros[m] != old.macros[m] {
                push(macro_address(m), &encode_macro(&self.macros[m]));
            }
        }

        // switching profile last, so the mouse lands on a profile already written
        if self.active_profile != old.active_profile {
            push(ACTIVE_PROFILE, &[self.active_profile, 0]);
        }

        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dpi_steps_match_official_table() {
        assert_eq!(step_to_dpi(1), 100);
        assert_eq!(step_to_dpi(50), 5000);
        assert_eq!(step_to_dpi(51), 5200);
        assert_eq!(step_to_dpi(75), 10000);
        assert_eq!(step_to_code(8), (0x12, false));
        assert_eq!(step_to_code(16), (0x24, false));
        // 5200 is the 2600 code doubled, 10000 is the 5000 code doubled
        assert_eq!(step_to_code(51), (0x3b, true));
        assert_eq!(step_to_code(75), (0x73, true));
    }

    #[test]
    fn dpi_round_trips() {
        for step in 1..=DPI_STEPS {
            let (code, double) = step_to_code(step);
            assert_eq!(
                Dpi::decode(code, double as u8),
                Dpi::Step(step),
                "step {step}"
            );
            assert_eq!(dpi_to_step(step_to_dpi(step)), step);
        }
        assert_eq!(dpi_to_step(1650), 17);
        assert_eq!(dpi_to_step(7300), 62);
    }

    #[test]
    fn unknown_dpi_code_is_kept() {
        let dpi = Dpi::decode(0x8c, 0);
        assert!(!dpi.is_exact());
        assert_eq!(dpi.encode(), (0x8c, 0));
        assert_eq!(dpi.value(), 6100);
    }

    #[test]
    fn factory_level_has_linked_y() {
        let level = DpiLevel::decode(&[0x01, 0x0b, 0x00, 0x00, 0x00]);
        assert!(level.enabled && level.linked);
        assert_eq!(level.x, Dpi::Step(5));
        assert_eq!(level.encode(), [0x01, 0x0b, 0x00, 0x0b, 0x00]);
    }

    #[test]
    fn actions_round_trip() {
        let actions = [
            Action::LeftClick,
            Action::LightingSwitch,
            Action::Media(0xcd, 0x00),
            Action::Combo { mods: 1, key: 0x06 },
            Action::Key(0x2c),
            Action::Macro {
                slot: 3,
                repeat: MacroRepeat::Times(2),
            },
            Action::Macro {
                slot: 14,
                repeat: MacroRepeat::WhileHeld,
            },
            Action::Macro {
                slot: 0,
                repeat: MacroRepeat::UntilPressedAgain,
            },
            Action::Fire {
                key: 0x81,
                times: 3,
                interval_ms: 50,
            },
            Action::Sniper(8),
            Action::Disabled,
        ];
        for a in actions {
            assert_eq!(Action::decode(a.encode()), a, "{a:?}");
        }
        assert_eq!(Action::Sniper(8).encode(), [0x9a, 0x01, 0x12, 0x12]);
        assert_eq!(
            Action::decode([0x30, 0, 0, 0]),
            Action::Raw([0x30, 0, 0, 0])
        );
    }

    #[test]
    fn lighting_round_trips() {
        // what the factory default looks like on the mouse
        let light = Lighting::decode(&[0xff, 0x00, 0x00, 0x02, 0x08, 0x00, 0x03]);
        assert_eq!(light.mode, LightMode::Wave);
        assert_eq!(light.speed, 1);
        assert_eq!(light.encode(), [0xff, 0x00, 0x00, 0x02, 0x08, 0x00, 0x03]);
        for mode in LIGHT_MODES {
            let (m, s) = mode.bytes();
            assert_eq!(LightMode::from_bytes(m, s), mode);
        }
    }

    #[test]
    fn macros_round_trip() {
        let events = vec![
            MacroEvent::KeyDown(0x04),
            MacroEvent::Delay(300),
            MacroEvent::KeyUp(0x04),
            MacroEvent::MouseDown(MouseButton::Left),
            MacroEvent::MouseUp(MouseButton::Left),
            MacroEvent::Move { x: -5, y: 10 },
        ];
        let bytes = encode_macro(&events);
        assert_eq!(&bytes[..6], &[0x84, 0x04, 0x00, 0x06, 0x1e, 0x00]);
        assert_eq!(decode_macro(&bytes), events);
    }

    fn sample_memory() -> Vec<u8> {
        let mut mem = vec![0u8; MEMORY_SIZE];
        for p in 0..PROFILES {
            mem[SCROLL_SPEED + p * 2] = 1;
            mem[POLLING_RATE + p * 2] = 2;
            for l in 0..DPI_LEVELS {
                let a = level_address(p, l);
                mem[a..a + 5].copy_from_slice(&[1, DPI_CODES[(l + 1) * 5], 0, 0, 0]);
            }
            let a = button_address(p, 0);
            mem[a] = 0x81;
            let a = LIGHTING + p * 8;
            mem[a..a + 7].copy_from_slice(&[0xff, 0, 0, 2, 8, 0, 3]);
        }
        mem
    }

    #[test]
    fn unchanged_settings_write_nothing() {
        let s = Settings::decode(&sample_memory());
        assert_eq!(s.profiles[0].polling_hz, 500);
        assert_eq!(s.profiles[2].levels[1].x.value(), 1000);
        assert!(s.diff(&s).is_empty());
    }

    #[test]
    fn diff_writes_changed_fields_only() {
        let old = Settings::decode(&sample_memory());
        let mut new = old.clone();
        new.profiles[1].levels[2].x = Dpi::Step(16);
        new.profiles[1].polling_hz = 1000;
        new.macros[2] = vec![MacroEvent::KeyDown(0x04), MacroEvent::KeyUp(0x04)];
        new.active_profile = 1;

        let writes = new.diff(&old);
        assert_eq!(
            writes[0],
            Write {
                address: 0x0110,
                data: vec![1, 0x24, 0, 0x24, 0]
            }
        );
        assert_eq!(
            writes[1],
            Write {
                address: 0x0034,
                data: vec![1, 0]
            }
        );
        assert_eq!(writes[2].address as usize, 0x0478 + 2 * 200);
        assert_eq!(writes[2].data.len(), MACRO_BYTES);
        assert_eq!(
            writes[3],
            Write {
                address: 0x002c,
                data: vec![1, 0]
            }
        );
        assert_eq!(writes.len(), 4);
    }
}
