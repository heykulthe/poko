//! The chat shortcut: "alt+space", "super+space", "ctrl+grave", "f12"… parsed
//! once, mapped to X11 keysyms or macOS virtual key codes.

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Shortcut {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    /// Super / Meta / Windows / ⌘
    pub sup: bool,
    /// lowercase key name: "space", "a", "grave", "f12", "return"…
    pub key: String,
}

impl Shortcut {
    pub fn parse(s: &str) -> Option<Shortcut> {
        let mut k = Shortcut::default();
        for part in s.to_lowercase().split(['+', '-', ' ']).map(str::trim).filter(|p| !p.is_empty()) {
            match part {
                "ctrl" | "control" | "ctl" | "⌃" => k.ctrl = true,
                "alt" | "option" | "opt" | "⌥" => k.alt = true,
                "shift" | "⇧" => k.shift = true,
                "super" | "meta" | "win" | "windows" | "cmd" | "command" | "⌘" => k.sup = true,
                "`" | "~" | "backtick" => k.key = "grave".into(),
                "enter" => k.key = "return".into(),
                "spacebar" => k.key = "space".into(),
                other => k.key = other.to_string(),
            }
        }
        // a bare letter would eat normal typing: require a modifier (F-keys may stand alone)
        let fkey = k.key.starts_with('f') && k.key[1..].parse::<u8>().map(|n| (1..=24).contains(&n)).unwrap_or(false);
        (!k.key.is_empty() && (k.ctrl || k.alt || k.shift || k.sup || fkey) && k.x11_keysym().is_some()).then_some(k)
    }

    /// "Alt+Space", for display.
    pub fn label(&self) -> String {
        let mut v: Vec<String> = Vec::new();
        let mac = cfg!(target_os = "macos");
        if self.ctrl {
            v.push(if mac { "⌃" } else { "Ctrl" }.into());
        }
        if self.alt {
            v.push(if mac { "⌥" } else { "Alt" }.into());
        }
        if self.shift {
            v.push(if mac { "⇧" } else { "Shift" }.into());
        }
        if self.sup {
            v.push(if mac { "⌘" } else { "Super" }.into());
        }
        let key = match self.key.as_str() {
            "grave" => "`".to_string(),
            k if k.len() == 1 => k.to_uppercase(),
            k => {
                let mut c = k.chars();
                c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
            }
        };
        v.push(key);
        v.join(if mac { "" } else { "+" })
    }

    pub fn x11_keysym(&self) -> Option<u32> {
        let k = self.key.as_str();
        Some(match k {
            "space" => 0x20,
            "grave" => 0x60,
            "return" => 0xff0d,
            "tab" => 0xff09,
            "slash" | "/" => 0x2f,
            "period" | "." => 0x2e,
            "comma" | "," => 0x2c,
            "semicolon" | ";" => 0x3b,
            _ if k.len() == 1 && k.chars().all(|c| c.is_ascii_alphanumeric()) => k.chars().next()? as u32,
            _ if k.starts_with('f') => 0xffbe + k[1..].parse::<u32>().ok().filter(|n| (1..=24).contains(n))? - 1,
            _ => return None,
        })
    }

    /// macOS virtual key code (kVK_*).
    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    pub fn mac_keycode(&self) -> Option<u32> {
        const LETTERS: &[(char, u32)] = &[
            ('a', 0), ('s', 1), ('d', 2), ('f', 3), ('h', 4), ('g', 5), ('z', 6), ('x', 7), ('c', 8), ('v', 9), ('b', 11), ('q', 12), ('w', 13), ('e', 14),
            ('r', 15), ('y', 16), ('t', 17), ('1', 18), ('2', 19), ('3', 20), ('4', 21), ('6', 22), ('5', 23), ('9', 25), ('7', 26), ('8', 28), ('0', 29),
            ('o', 31), ('u', 32), ('i', 34), ('p', 35), ('l', 37), ('j', 38), ('k', 40), ('n', 45), ('m', 46),
        ];
        const F: [u32; 12] = [122, 120, 99, 118, 96, 97, 98, 100, 101, 109, 103, 111];
        let k = self.key.as_str();
        Some(match k {
            "space" => 49,
            "grave" => 50,
            "return" => 36,
            "tab" => 48,
            "slash" | "/" => 44,
            "period" | "." => 47,
            "comma" | "," => 43,
            "semicolon" | ";" => 41,
            _ if k.len() == 1 => LETTERS.iter().find(|(c, _)| k.starts_with(*c))?.1,
            _ if k.starts_with('f') => *F.get(k[1..].parse::<usize>().ok()?.checked_sub(1)?)?,
            _ => return None,
        })
    }

    /// Carbon modifier mask.
    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    pub fn mac_mods(&self) -> u32 {
        (self.sup as u32) << 8 | (self.shift as u32) << 9 | (self.alt as u32) << 11 | (self.ctrl as u32) << 12
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn parsing() {
        let k = Shortcut::parse("Alt+Space").unwrap();
        assert!(k.alt && !k.ctrl && k.key == "space");
        assert_eq!(k.x11_keysym(), Some(0x20));
        assert_eq!(k.mac_keycode(), Some(49));
        assert_eq!(Shortcut::parse("super + `").unwrap().key, "grave");
        assert_eq!(Shortcut::parse("f12").unwrap().x11_keysym(), Some(0xffc9));
        assert!(Shortcut::parse("a").is_none(), "a bare letter would eat typing");
        assert!(Shortcut::parse("ctrl+nope").is_none());
        assert_eq!(Shortcut::parse("ctrl+alt+space").unwrap().mac_mods(), 0x1000 | 0x800);
        if !cfg!(target_os = "macos") {
            assert_eq!(Shortcut::parse("super+space").unwrap().label(), "Super+Space");
        }
    }
}
