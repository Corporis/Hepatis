//! The keys a pinned item can be given, and the order pins are shown in.

use crate::keys::Key;
use crate::settings::Settings;

/// a, q, v, w and z stay with select all, quit, paste, close and undo.
const SUPPORTED: &str = "bcdefghijklmnoprstuxy[];'./-=\\";

/// The keys an item may be pinned to: the supported ones, less whatever the
/// delete, pin, preview and keep shortcuts sit on.
pub fn supported(settings: &Settings) -> Vec<String> {
    let taken = [
        settings.delete_shortcut,
        settings.pin_shortcut,
        settings.preview_shortcut,
        settings.keep_item_shortcut,
    ];
    let taken: Vec<char> = taken
        .iter()
        .filter_map(|s| match s.key {
            Key::Char(c) => Some(c),
            _ => None,
        })
        .collect();
    SUPPORTED.chars().filter(|c| !taken.contains(c)).map(String::from).collect()
}

/// The supported keys no item has yet, letters first, then symbols.
pub fn available(settings: &Settings, assigned: &[&str]) -> Vec<String> {
    let mut free: Vec<String> =
        supported(settings).into_iter().filter(|p| !assigned.contains(&p.as_str())).collect();
    free.sort_by(|a, b| {
        let letter = |s: &String| s.chars().next().is_some_and(char::is_alphabetic);
        letter(b).cmp(&letter(a)).then_with(|| a.cmp(b))
    });
    free
}

/// Brings the remembered order in line with the pins that exist: pins that
/// are gone leave it, new ones join at the end.
pub fn reconcile(order: &mut Vec<String>, assigned: &[String]) {
    let mut seen: Vec<String> = Vec::new();
    for pin in order.iter().chain(assigned) {
        if !pin.is_empty() && assigned.contains(pin) && !seen.contains(pin) {
            seen.push(pin.clone());
        }
    }
    *order = seen;
}

/// Moves the pins at `from` so that they sit before what was at `to`,
/// the way a drag in a list does.
pub fn moved(order: &[String], from: &[usize], to: usize) -> Vec<String> {
    let taken: Vec<String> = from.iter().filter_map(|i| order.get(*i)).cloned().collect();
    let before = from.iter().filter(|i| **i < to).count();
    let mut rest: Vec<String> = order
        .iter()
        .enumerate()
        .filter(|(i, _)| !from.contains(i))
        .map(|(_, p)| p.clone())
        .collect();
    let at = (to.min(order.len()) - before).min(rest.len());
    rest.splice(at..at, taken);
    rest
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::keys::{Mods, Shortcut};

    fn strings(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn reserved_letters_and_the_shortcut_keys_are_not_offered() {
        let keys = supported(&Settings::default());
        // ⌘S keeps (HEP-KEEP-003), so s is not offered either.
        for reserved in ["a", "q", "v", "w", "z", "p", "s"] {
            assert!(!keys.contains(&reserved.to_string()), "{reserved}");
        }
        assert!(keys.contains(&"b".to_string()));
        assert!(keys.contains(&"\\".to_string()));
        assert_eq!(keys.len(), 28);
    }

    #[test]
    fn moving_a_shortcut_frees_its_old_key_and_takes_the_new() {
        let settings = Settings {
            pin_shortcut: Shortcut::new(Key::Char('b'), Mods::OPTION),
            ..Settings::default()
        };
        let keys = supported(&settings);
        assert!(keys.contains(&"p".to_string()));
        assert!(!keys.contains(&"b".to_string()));
    }

    #[test]
    fn available_keys_list_letters_before_symbols() {
        let free = available(&Settings::default(), &["b", "["]);
        assert_eq!(free.first().unwrap(), "c");
        assert!(!free.contains(&"b".to_string()) && !free.contains(&"[".to_string()));
        let first_symbol = free.iter().position(|p| !p.chars().all(char::is_alphabetic)).unwrap();
        assert!(free[first_symbol..].iter().all(|p| !p.chars().all(char::is_alphabetic)));
    }

    #[test]
    fn the_order_follows_the_pins_that_exist() {
        let mut order = strings(&["b", "x", "c", "b"]);
        reconcile(&mut order, &strings(&["c", "b", "d"]));
        assert_eq!(order, strings(&["b", "c", "d"]));
    }

    #[test]
    fn dragging_a_pin() {
        let order = strings(&["b", "c", "d", "e"]);
        assert_eq!(moved(&order, &[0], 3), strings(&["c", "d", "b", "e"]));
        assert_eq!(moved(&order, &[3], 0), strings(&["e", "b", "c", "d"]));
        assert_eq!(moved(&order, &[1], 4), strings(&["b", "d", "e", "c"]));
        assert_eq!(moved(&order, &[1], 1), order);
    }
}
