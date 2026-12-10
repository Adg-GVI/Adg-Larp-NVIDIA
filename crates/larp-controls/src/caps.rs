//! The keys with a cap in the icon library, and the text on each. Their order is that of the caps'
//! numbers (`larp_formats::keyglyphs::KEYCAPS` + the place here).

use crate::config::{WHEEL_DOWN, WHEEL_UP};

/// Keys whose text isn't the character itself.
const NAMED: &[(u16, &str)] = &[
    (0x01, "LMB"),
    (0x02, "RMB"),
    (0x04, "MMB"),
    (0x05, "MB4"),
    (0x06, "MB5"),
    (WHEEL_UP, "WHEEL UP"),
    (WHEEL_DOWN, "WHEEL DOWN"),
    (0x08, "BACKSPACE"),
    (0x09, "TAB"),
    (0x0D, "ENTER"),
    (0x13, "PAUSE"),
    (0x14, "CAPS"),
    (0x1B, "ESC"),
    (0x20, "SPACE"),
    (0x21, "PG UP"),
    (0x22, "PG DN"),
    (0x23, "END"),
    (0x24, "HOME"),
    (0x25, "LEFT"),
    (0x26, "UP"),
    (0x27, "RIGHT"),
    (0x28, "DOWN"),
    (0x2D, "INS"),
    (0x2E, "DEL"),
    (0x60, "NUM0"),
    (0x61, "NUM1"),
    (0x62, "NUM2"),
    (0x63, "NUM3"),
    (0x64, "NUM4"),
    (0x65, "NUM5"),
    (0x66, "NUM6"),
    (0x67, "NUM7"),
    (0x68, "NUM8"),
    (0x69, "NUM9"),
    (0x6A, "NUM*"),
    (0x6B, "NUM+"),
    (0x6D, "NUM-"),
    (0x6E, "NUM."),
    (0x6F, "NUM/"),
    (0x71, "F2"),
    (0x74, "F5"),
    (0x77, "F8"),
    (0x78, "F9"),
    (0x7A, "F11"),
    (0x7B, "F12"),
    (0xA0, "SHIFT"),
    (0xA1, "SHIFT"),
    (0xA2, "CTRL"),
    (0xA3, "CTRL"),
    (0xA4, "ALT"),
    (0xA5, "ALT"),
    (0xBA, ";"),
    (0xBB, "="),
    (0xBC, ","),
    (0xBD, "-"),
    (0xBE, "."),
    (0xBF, "/"),
    (0xC0, "`"),
    (0xDB, "["),
    (0xDC, "\\"),
    (0xDD, "]"),
    (0xDE, "'"),
];

/// (key, the text on its cap), in the caps' order.
pub fn all() -> Vec<(u16, String)> {
    let plain = (0x30..=0x39u8).chain(0x41..=0x5A).map(|c| (u16::from(c), String::from(char::from(c))));
    plain.chain(NAMED.iter().map(|&(k, t)| (k, String::from(t)))).collect()
}

/// The text on `key`'s cap.
pub fn text(key: u16) -> Option<String> {
    all().into_iter().find(|(k, _)| *k == key).map(|(_, t)| t)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_default_key_has_a_cap_that_draws() {
        let caps = all();
        for (i, a) in caps.iter().enumerate() {
            assert!(!caps[..i].iter().any(|b| b.0 == a.0), "{a:?} twice");
        }
        let cfg = crate::config::Config::layered(&[crate::bindings::DEFAULT]).0;
        for (_, key, name) in &cfg.labels {
            assert!(text(*key).is_some(), "{name}: {}", crate::config::key_name(*key));
        }
        let font = larp_formats::keyglyphs::Font::builtin();
        for (key, text) in &caps {
            assert!(larp_formats::keyglyphs::key_picture(&font, text, 64).is_some(), "{key:#x} {text}");
        }
    }
}
