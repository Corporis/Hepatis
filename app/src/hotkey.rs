//! The popup shortcut as the system-wide hotkey, and GPUI's keys as the
//! core's.

use global_hotkey::hotkey::{Code, HotKey, Modifiers};
use hepatis_core::keys::{Key, Mods, Shortcut};

pub fn mods_of(m: gpui::Modifiers) -> Mods {
    let mut mods = Mods::NONE;
    for (held, bit) in [
        (m.control, Mods::CONTROL),
        (m.alt, Mods::OPTION),
        (m.shift, Mods::SHIFT),
        (m.platform, Mods::COMMAND),
    ] {
        if held {
            mods |= bit;
        }
    }
    mods
}

/// GPUI names keys by what is printed on them.
pub fn key_of(keystroke: &gpui::Keystroke) -> Option<Key> {
    Some(match keystroke.key.as_str() {
        "backspace" => Key::Delete,
        "delete" => Key::ForwardDelete,
        "home" => Key::Home,
        "end" => Key::End,
        "enter" => Key::Return,
        "escape" => Key::Escape,
        "space" => Key::Space,
        "tab" => Key::Tab,
        "up" => Key::Up,
        "down" => Key::Down,
        "left" => Key::Left,
        "right" => Key::Right,
        "pageup" => Key::PageUp,
        "pagedown" => Key::PageDown,
        other => {
            let mut chars = other.chars();
            match (chars.next(), chars.next()) {
                (Some(c), None) => Key::char(c),
                _ => return None,
            }
        }
    })
}

/// `None` for a shortcut the system cannot register, such as one on ⏎.
pub fn global(shortcut: Shortcut) -> Option<HotKey> {
    let code = match shortcut.key {
        Key::Char(c) => match c.to_ascii_lowercase() {
            'a' => Code::KeyA,
            'b' => Code::KeyB,
            'c' => Code::KeyC,
            'd' => Code::KeyD,
            'e' => Code::KeyE,
            'f' => Code::KeyF,
            'g' => Code::KeyG,
            'h' => Code::KeyH,
            'i' => Code::KeyI,
            'j' => Code::KeyJ,
            'k' => Code::KeyK,
            'l' => Code::KeyL,
            'm' => Code::KeyM,
            'n' => Code::KeyN,
            'o' => Code::KeyO,
            'p' => Code::KeyP,
            'q' => Code::KeyQ,
            'r' => Code::KeyR,
            's' => Code::KeyS,
            't' => Code::KeyT,
            'u' => Code::KeyU,
            'v' => Code::KeyV,
            'w' => Code::KeyW,
            'x' => Code::KeyX,
            'y' => Code::KeyY,
            'z' => Code::KeyZ,
            '0' => Code::Digit0,
            '1' => Code::Digit1,
            '2' => Code::Digit2,
            '3' => Code::Digit3,
            '4' => Code::Digit4,
            '5' => Code::Digit5,
            '6' => Code::Digit6,
            '7' => Code::Digit7,
            '8' => Code::Digit8,
            '9' => Code::Digit9,
            ',' => Code::Comma,
            '.' => Code::Period,
            '/' => Code::Slash,
            ';' => Code::Semicolon,
            '\'' => Code::Quote,
            '[' => Code::BracketLeft,
            ']' => Code::BracketRight,
            '\\' => Code::Backslash,
            '-' => Code::Minus,
            '=' => Code::Equal,
            '`' => Code::Backquote,
            _ => return None,
        },
        Key::Space => Code::Space,
        Key::Tab => Code::Tab,
        Key::Delete => Code::Backspace,
        Key::ForwardDelete => Code::Delete,
        Key::Home => Code::Home,
        Key::End => Code::End,
        Key::Up => Code::ArrowUp,
        Key::Down => Code::ArrowDown,
        Key::Left => Code::ArrowLeft,
        Key::Right => Code::ArrowRight,
        Key::PageUp => Code::PageUp,
        Key::PageDown => Code::PageDown,
        Key::Return | Key::KeypadEnter | Key::Escape => return None,
    };
    let mut mods = Modifiers::empty();
    for (bit, modifier) in [
        (Mods::CONTROL, Modifiers::CONTROL),
        (Mods::OPTION, Modifiers::ALT),
        (Mods::SHIFT, Modifiers::SHIFT),
        (Mods::COMMAND, Modifiers::META),
    ] {
        if shortcut.mods.contains(bit) {
            mods |= modifier;
        }
    }
    Some(HotKey::new(Some(mods), code))
}
