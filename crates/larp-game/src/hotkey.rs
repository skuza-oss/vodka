//! The same keyboard vocabulary is used by settings.ini, F10 and the launcher.
//! The low byte is a Windows virtual key. Both sides of a modifier are equivalent.

use super::{Choice, c};

const CTRL: u16 = 1 << 8;
const ALT: u16 = 1 << 9;
const SHIFT: u16 = 1 << 10;

pub fn modifier(vk: u8) -> u16 {
    match vk {
        0x11 | 0xA2 | 0xA3 => CTRL,
        0x12 | 0xA4 | 0xA5 => ALT,
        0x10 | 0xA0 | 0xA1 => SHIFT,
        _ => 0,
    }
}

pub fn chord(vk: u8, down: &[u8]) -> Option<u16> {
    if down.iter().any(|&key| matches!(key, 0x5B | 0x5C)) {
        return None;
    }
    Some(down.iter().fold(u16::from(vk), |bits, &key| bits | modifier(key)))
}

// Keep the settings engine's text/value round trip without a second parser.
// Omit menu navigation, F5..F11 and [ / ] even with modifiers: the existing
// handlers respond to the primary key alone. Esc cancels and Delete clears.
macro_rules! shortcuts {
    ($($name:literal => $vk:expr),+ $(,)?) => {
        &[
            c("F4", 0x73 as f64),
            c("Shift+F4", (SHIFT | 0x73) as f64),
            $(
                c($name, $vk as f64),
                c(concat!("Ctrl+", $name), (CTRL | $vk) as f64),
                c(concat!("Alt+", $name), (ALT | $vk) as f64),
                c(concat!("Shift+", $name), (SHIFT | $vk) as f64),
                c(concat!("Ctrl+Alt+", $name), (CTRL | ALT | $vk) as f64),
                c(concat!("Ctrl+Shift+", $name), (CTRL | SHIFT | $vk) as f64),
                c(concat!("Alt+Shift+", $name), (ALT | SHIFT | $vk) as f64),
                c(concat!("Ctrl+Alt+Shift+", $name), (CTRL | ALT | SHIFT | $vk) as f64),
            )+
        ]
    };
}

pub const CHOICES: &[Choice] = shortcuts! {
    "A" => 0x41, "B" => 0x42, "C" => 0x43, "D" => 0x44, "E" => 0x45, "F" => 0x46,
    "G" => 0x47, "H" => 0x48, "I" => 0x49, "J" => 0x4A, "K" => 0x4B, "L" => 0x4C,
    "M" => 0x4D, "N" => 0x4E, "O" => 0x4F, "P" => 0x50, "Q" => 0x51, "R" => 0x52,
    "S" => 0x53, "T" => 0x54, "U" => 0x55, "V" => 0x56, "W" => 0x57, "X" => 0x58,
    "Y" => 0x59, "Z" => 0x5A,
    "0" => 0x30, "1" => 0x31, "2" => 0x32, "3" => 0x33, "4" => 0x34,
    "5" => 0x35, "6" => 0x36, "7" => 0x37, "8" => 0x38, "9" => 0x39,
    "Num0" => 0x60, "Num1" => 0x61, "Num2" => 0x62, "Num3" => 0x63, "Num4" => 0x64,
    "Num5" => 0x65, "Num6" => 0x66, "Num7" => 0x67, "Num8" => 0x68, "Num9" => 0x69,
    "F1" => 0x70, "F2" => 0x71, "F3" => 0x72, "F12" => 0x7B,
    "CapsLock" => 0x14, "End" => 0x23, "Home" => 0x24, "Insert" => 0x2D,
    "Semicolon" => 0xBA, "Equals" => 0xBB, "Comma" => 0xBC, "Minus" => 0xBD,
    "Period" => 0xBE, "Slash" => 0xBF, "Grave" => 0xC0, "Backslash" => 0xDC, "Quote" => 0xDE,
};
