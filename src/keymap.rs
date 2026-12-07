//! NIRUTODAY's keys: one table for what a key does and for the help
//! overlay (`?`, `F1`), so the two cannot drift apart. The suite's standard
//! keys come first; the keys NIRUTODAY had before stay (upper case letters
//! as hidden aliases).
use nirukit::keys::{Keymap, Standard};
use nirukit::shell::KeyEv;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum K {
    Help,
    /// Esc: closes the help, else quits (NIRUTODAY has no other layer).
    Close,
    Quit,
    Refresh,
    Next,
    Prev,
    Open,
    NextTab,
    PrevTab,
    Listen,
    Tomorrow,
    PageDown,
    PageUp,
    Top,
    Bottom,
    Larger,
    Smaller,
    Normal,
    Fullscreen,
    /// 1 to 6: jump down the page (one column).
    Jump,
}

pub fn table() -> Keymap<K> {
    Keymap::new()
        .standard(Standard {
            help: K::Help,
            close: K::Close,
            quit: Some(K::Quit),
            close_window: None,
            find: None,
        })
        .bind("q, ~Q", K::Quit, "Quit")
        .section("Page")
        .bind(
            "r, F5, ~R, ~Ctrl+R, ~Alt+R",
            K::Refresh,
            "Refresh everything now",
        )
        .bind("Down, j, ~Ctrl+J, ~Alt+J", K::Next, "The next news story")
        .bind("Up, k, ~Ctrl+K, ~Alt+K", K::Prev, "The story before")
        .bind("Enter, ~KP_Enter", K::Open, "Open the story in the browser")
        .bind(
            "Tab",
            K::NextTab,
            "The next source: all, local, one program",
        )
        .bind("Shift+Tab", K::PrevTab, "The source before")
        .bind(
            "l, ~L, ~Ctrl+L, ~Alt+L",
            K::Listen,
            "Listen: live or the newest broadcast, in NIRUAMP",
        )
        .bind(
            "t, ~T, ~Ctrl+T, ~Alt+T",
            K::Tomorrow,
            "Electricity prices tomorrow and back",
        )
        .section("View")
        .bind("PgDn", K::PageDown, "Scroll down a page")
        .bind("PgUp", K::PageUp, "Scroll up a page")
        .bind("Home", K::Top, "To the top")
        .bind("End", K::Bottom, "To the bottom")
        .bind("+, ~=, ~Ctrl++, ~Ctrl+=", K::Larger, "Larger")
        .bind("-, ~Ctrl+-", K::Smaller, "Smaller")
        .bind("0, ~Ctrl+0", K::Normal, "Normal size")
        .bind(
            "1, ~2, ~3, ~4, ~5, ~6",
            K::Jump,
            "1 to 6: jump down the page (one column)",
        )
        .bind("f, F11, ~F, ~Ctrl+F, ~Alt+F", K::Fullscreen, "Full screen")
}

/// The action of a key: the table, then the keypad's + and - (they type
/// no character, so the table cannot name them).
pub fn lookup(map: &Keymap<K>, k: &KeyEv) -> Option<K> {
    map.lookup(k).or(match k.sym {
        0xffab if !k.ctrl && !k.alt => Some(K::Larger),
        0xffad if !k.ctrl && !k.alt => Some(K::Smaller),
        _ => None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ev(sym: u32, ch: Option<char>, shift: bool, ctrl: bool) -> KeyEv {
        KeyEv {
            sym,
            ctrl,
            shift,
            alt: false,
            logo: false,
            base: sym,
            ch,
        }
    }

    #[test]
    fn the_key_table_is_sound() {
        let t = table();
        assert!(t.problems().is_empty(), "{:?}", t.problems());
        assert_eq!(t.keys_for(K::Help), "?, F1");
        assert_eq!(t.keys_for(K::Quit), "Ctrl+Q, Ctrl+W, q");
    }

    #[test]
    fn the_old_keys_still_work() {
        let t = table();
        let cases = [
            (ev(0x71, Some('q'), false, false), K::Quit),
            (ev(0x51, Some('Q'), true, false), K::Quit),
            (ev(0xff1b, None, false, false), K::Close),
            (ev(0x72, Some('r'), false, false), K::Refresh),
            (ev(0x52, Some('R'), true, false), K::Refresh),
            (ev(0xffc2, None, false, false), K::Refresh),
            (ev(0x3f, Some('?'), true, false), K::Help),
            (ev(0xffbe, None, false, false), K::Help),
            (ev(0xff09, None, false, false), K::NextTab),
            (ev(0xfe20, None, true, false), K::PrevTab),
            (ev(0x6a, Some('j'), false, false), K::Next),
            (ev(0x6b, Some('k'), false, false), K::Prev),
            (ev(0xff8d, None, false, false), K::Open),
            (ev(0x4c, Some('L'), true, false), K::Listen),
            (ev(0x54, Some('T'), true, false), K::Tomorrow),
            (ev(0x3d, Some('='), false, false), K::Larger),
            (ev(0xffab, None, false, false), K::Larger),
            (ev(0xffad, None, false, false), K::Smaller),
            (ev(0x30, Some('0'), false, false), K::Normal),
            (ev(0x34, Some('4'), false, false), K::Jump),
            (ev(0xffc8, None, false, false), K::Fullscreen),
            (ev(0x46, Some('F'), true, false), K::Fullscreen),
            (ev(0x71, Some('q'), false, true), K::Quit),
            (ev(0x77, Some('w'), false, true), K::Quit),
            (ev(0x66, Some('f'), false, true), K::Fullscreen),
            (ev(0x72, Some('r'), false, true), K::Refresh),
            (ev(0x6a, Some('j'), false, true), K::Next),
            (ev(0x6b, Some('k'), false, true), K::Prev),
            (ev(0x6c, Some('l'), false, true), K::Listen),
            (ev(0x74, Some('t'), false, true), K::Tomorrow),
            (ev(0x2d, Some('-'), false, true), K::Smaller),
            (ev(0x30, Some('0'), false, true), K::Normal),
            (ev(0x3d, Some('='), false, true), K::Larger),
        ];
        for (k, want) in cases {
            assert_eq!(lookup(&t, &k), Some(want), "{k:?}");
        }
    }
}
