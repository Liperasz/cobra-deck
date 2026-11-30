// usb hid keyboard usages (the codes the mouse sends for key actions and macros)

pub const KEYS: &[(u8, &str)] = &[
    (0x04, "A"),
    (0x05, "B"),
    (0x06, "C"),
    (0x07, "D"),
    (0x08, "E"),
    (0x09, "F"),
    (0x0a, "G"),
    (0x0b, "H"),
    (0x0c, "I"),
    (0x0d, "J"),
    (0x0e, "K"),
    (0x0f, "L"),
    (0x10, "M"),
    (0x11, "N"),
    (0x12, "O"),
    (0x13, "P"),
    (0x14, "Q"),
    (0x15, "R"),
    (0x16, "S"),
    (0x17, "T"),
    (0x18, "U"),
    (0x19, "V"),
    (0x1a, "W"),
    (0x1b, "X"),
    (0x1c, "Y"),
    (0x1d, "Z"),
    (0x1e, "1"),
    (0x1f, "2"),
    (0x20, "3"),
    (0x21, "4"),
    (0x22, "5"),
    (0x23, "6"),
    (0x24, "7"),
    (0x25, "8"),
    (0x26, "9"),
    (0x27, "0"),
    (0x28, "Enter"),
    (0x29, "Esc"),
    (0x2a, "Backspace"),
    (0x2b, "Tab"),
    (0x2c, "Space"),
    (0x2d, "-"),
    (0x2e, "="),
    (0x2f, "["),
    (0x30, "]"),
    (0x31, "\\"),
    (0x33, ";"),
    (0x34, "'"),
    (0x35, "`"),
    (0x36, ","),
    (0x37, "."),
    (0x38, "/"),
    (0x39, "Caps Lock"),
    (0x3a, "F1"),
    (0x3b, "F2"),
    (0x3c, "F3"),
    (0x3d, "F4"),
    (0x3e, "F5"),
    (0x3f, "F6"),
    (0x40, "F7"),
    (0x41, "F8"),
    (0x42, "F9"),
    (0x43, "F10"),
    (0x44, "F11"),
    (0x45, "F12"),
    (0x46, "Print Screen"),
    (0x47, "Scroll Lock"),
    (0x48, "Pause"),
    (0x49, "Insert"),
    (0x4a, "Home"),
    (0x4b, "Page Up"),
    (0x4c, "Delete"),
    (0x4d, "End"),
    (0x4e, "Page Down"),
    (0x4f, "Right"),
    (0x50, "Left"),
    (0x51, "Down"),
    (0x52, "Up"),
    (0x53, "Num Lock"),
    (0x54, "Keypad /"),
    (0x55, "Keypad *"),
    (0x56, "Keypad -"),
    (0x57, "Keypad +"),
    (0x58, "Keypad Enter"),
    (0x59, "Keypad 1"),
    (0x5a, "Keypad 2"),
    (0x5b, "Keypad 3"),
    (0x5c, "Keypad 4"),
    (0x5d, "Keypad 5"),
    (0x5e, "Keypad 6"),
    (0x5f, "Keypad 7"),
    (0x60, "Keypad 8"),
    (0x61, "Keypad 9"),
    (0x62, "Keypad 0"),
    (0x63, "Keypad ."),
    (0x65, "Menu"),
    (0x68, "F13"),
    (0x69, "F14"),
    (0x6a, "F15"),
    (0x6b, "F16"),
    (0x6c, "F17"),
    (0x6d, "F18"),
    (0x6e, "F19"),
    (0x6f, "F20"),
    (0x70, "F21"),
    (0x71, "F22"),
    (0x72, "F23"),
    (0x73, "F24"),
    (0xe0, "Left Ctrl"),
    (0xe1, "Left Shift"),
    (0xe2, "Left Alt"),
    (0xe3, "Left Super"),
    (0xe4, "Right Ctrl"),
    (0xe5, "Right Shift"),
    (0xe6, "Right Alt"),
    (0xe7, "Right Super"),
];

pub fn name(code: u8) -> String {
    KEYS.iter()
        .find(|(c, _)| *c == code)
        .map(|(_, n)| n.to_string())
        .unwrap_or_else(|| format!("key 0x{code:02x}"))
}

// position in KEYS, used by the key list picker
pub fn index(code: u8) -> usize {
    KEYS.iter().position(|(c, _)| *c == code).unwrap_or(0)
}

// modifier bits used by key combos
pub const MOD_CTRL: u8 = 0x01;
pub const MOD_SHIFT: u8 = 0x02;
pub const MOD_ALT: u8 = 0x04;
pub const MOD_SUPER: u8 = 0x08;

pub fn modifiers_label(mods: u8) -> String {
    let mut parts = Vec::new();
    for (bit, label) in [
        (MOD_CTRL, "Ctrl"),
        (MOD_SHIFT, "Shift"),
        (MOD_ALT, "Alt"),
        (MOD_SUPER, "Super"),
    ] {
        if mods & bit != 0 {
            parts.push(label);
        }
    }
    parts.join("+")
}

// terminal key event -> hid usage; None for keys the terminal cannot report
pub fn from_terminal(code: ratatui::crossterm::event::KeyCode) -> Option<u8> {
    use ratatui::crossterm::event::{KeyCode, ModifierKeyCode};

    let usage = match code {
        KeyCode::Char(c) => {
            let c = c.to_ascii_lowercase();
            match c {
                'a'..='z' => 0x04 + (c as u8 - b'a'),
                '1'..='9' => 0x1e + (c as u8 - b'1'),
                '0' => 0x27,
                ' ' => 0x2c,
                '-' | '_' => 0x2d,
                '=' | '+' => 0x2e,
                '[' | '{' => 0x2f,
                ']' | '}' => 0x30,
                '\\' | '|' => 0x31,
                ';' | ':' => 0x33,
                '\'' | '"' => 0x34,
                '`' | '~' => 0x35,
                ',' | '<' => 0x36,
                '.' | '>' => 0x37,
                '/' | '?' => 0x38,
                // shifted digits
                '!' => 0x1e,
                '@' => 0x1f,
                '#' => 0x20,
                '$' => 0x21,
                '%' => 0x22,
                '^' => 0x23,
                '&' => 0x24,
                '*' => 0x25,
                '(' => 0x26,
                ')' => 0x27,
                _ => return None,
            }
        }
        KeyCode::Enter => 0x28,
        KeyCode::Esc => 0x29,
        KeyCode::Backspace => 0x2a,
        KeyCode::Tab | KeyCode::BackTab => 0x2b,
        KeyCode::CapsLock => 0x39,
        KeyCode::F(n @ 1..=12) => 0x3a + (n - 1),
        KeyCode::F(n @ 13..=24) => 0x68 + (n - 13),
        KeyCode::PrintScreen => 0x46,
        KeyCode::ScrollLock => 0x47,
        KeyCode::Pause => 0x48,
        KeyCode::Insert => 0x49,
        KeyCode::Home => 0x4a,
        KeyCode::PageUp => 0x4b,
        KeyCode::Delete => 0x4c,
        KeyCode::End => 0x4d,
        KeyCode::PageDown => 0x4e,
        KeyCode::Right => 0x4f,
        KeyCode::Left => 0x50,
        KeyCode::Down => 0x51,
        KeyCode::Up => 0x52,
        KeyCode::NumLock => 0x53,
        KeyCode::Menu => 0x65,
        KeyCode::Modifier(m) => match m {
            ModifierKeyCode::LeftControl => 0xe0,
            ModifierKeyCode::LeftShift => 0xe1,
            ModifierKeyCode::LeftAlt => 0xe2,
            ModifierKeyCode::LeftSuper | ModifierKeyCode::LeftMeta => 0xe3,
            ModifierKeyCode::RightControl => 0xe4,
            ModifierKeyCode::RightShift => 0xe5,
            ModifierKeyCode::RightAlt => 0xe6,
            ModifierKeyCode::RightSuper | ModifierKeyCode::RightMeta => 0xe7,
            _ => return None,
        },
        _ => return None,
    };
    Some(usage)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::crossterm::event::KeyCode;

    #[test]
    fn maps_terminal_keys() {
        assert_eq!(from_terminal(KeyCode::Char('a')), Some(0x04));
        assert_eq!(from_terminal(KeyCode::Char('Z')), Some(0x1d));
        assert_eq!(from_terminal(KeyCode::Char('0')), Some(0x27));
        assert_eq!(from_terminal(KeyCode::F(12)), Some(0x45));
        assert_eq!(from_terminal(KeyCode::Up), Some(0x52));
    }

    #[test]
    fn names_keys() {
        assert_eq!(name(0x04), "A");
        assert_eq!(name(0x2c), "Space");
        assert_eq!(name(0x99), "key 0x99");
        assert_eq!(modifiers_label(MOD_CTRL | MOD_ALT), "Ctrl+Alt");
    }
}
