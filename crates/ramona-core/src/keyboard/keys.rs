//! The keys of the Amiga 500 keyboard: raw key codes, and the mapping from
//! the physical keys of the host.
//!
//! # Sources
//!
//! - **HRM G**: Commodore-Amiga, "Amiga Hardware Reference Manual", 3rd
//!   edition, Appendix G, "Keyboard Interface", "Matrix Table". Every code in
//!   [`RawKey`] is taken from this table.
//! - **HRM 8**: the same manual, chapter 8, "The Keyboard", "Type of data
//!   received": the lists "RAW Keycodes 40-5F hex" and "60-67 hex". Used to
//!   cross-check the matrix table.
//! - **UI Events**: W3C, "UI Events KeyboardEvent code Values". The names of
//!   the host's physical keys in [`KEY_TABLE`] are the `code` values of that
//!   specification.
//!
//! # How the tables were read
//!
//! The manual was first read from an OCR copy in which the matrix table is
//! damaged and the keyboard pictures are illegible. Every code below was then
//! checked against scans of the printed pages:
//!
//! - **Matrix table**, book pages 362 and 363. The scan settles the cells the
//!   OCR copy garbles: `(SD)`, `(SE)`, `(SC)` are `5D`, `5E`, `5C` (numeric
//!   pad `*`, `+`, `/`); `(UF)` and `(JE)` are `1F` and `1E` (numeric pad 3
//!   and 2); `(3c)` is `3C` (numeric pad period); the key of code 00 is
//!   `` ` `` and `~`, that of 06 is "6" and "^", and that of 2E is the
//!   numeric pad 5.
//! - **Figure 8-10**, "The Amiga 500/2000/3000 Keyboard, Showing Keycodes in
//!   Hexadecimal", book page 254. It gives the position of every key and
//!   agrees with the matrix table in every code but one: the figure prints
//!   `64` on both Alt keys. That is a misprint in the figure. The matrix
//!   table (book page 363) and the list of qualifier keys in HRM 8 (book page
//!   252) both give 65 for the right Alt key.
//!
//! The matrix table has seven spare positions: `0E`, `1C`, `2C`, `3B`, `47`,
//! `48` and `49`. No key of the Amiga 500 produces them, and neither do `4B`
//! and `68` to `77`, which no list of the manual mentions.

/// A key of the Amiga 500 keyboard, named after its position.
///
/// The value of each variant is the key's raw key code (HRM G, "Matrix
/// Table"): the code the keyboard sends when the key goes down. Raw key
/// codes are positional, "the legend which is printed on top of the keys
/// changes from country to country" (HRM 8), so the variants are named after
/// the legends of the USA keyboard.
///
/// All 96 keys of the international keyboard are here. The USA keyboard has
/// 94: it lacks [`RawKey::InternationalReturn`] and
/// [`RawKey::InternationalShift`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u8)]
pub enum RawKey {
    /// `` ` `` and `~`, left of "1".
    Backquote = 0x00,
    /// "1" and "!".
    Digit1 = 0x01,
    /// "2" and "@".
    Digit2 = 0x02,
    /// "3" and "#".
    Digit3 = 0x03,
    /// "4" and "$".
    Digit4 = 0x04,
    /// "5" and "%".
    Digit5 = 0x05,
    /// "6" and "^".
    Digit6 = 0x06,
    /// "7" and "&".
    Digit7 = 0x07,
    /// "8" and "*".
    Digit8 = 0x08,
    /// "9" and "(".
    Digit9 = 0x09,
    /// "0" and ")".
    Digit0 = 0x0A,
    /// "-" and "_".
    Minus = 0x0B,
    /// "=" and "+".
    Equal = 0x0C,
    /// "\" and "|", the last key of the number row before Backspace.
    Backslash = 0x0D,
    /// Numeric pad "0".
    Numpad0 = 0x0F,
    /// "Q".
    Q = 0x10,
    /// "W".
    W = 0x11,
    /// "E".
    E = 0x12,
    /// "R".
    R = 0x13,
    /// "T".
    T = 0x14,
    /// "Y".
    Y = 0x15,
    /// "U".
    U = 0x16,
    /// "I".
    I = 0x17,
    /// "O".
    O = 0x18,
    /// "P".
    P = 0x19,
    /// "[" and "{".
    BracketLeft = 0x1A,
    /// "]" and "}".
    BracketRight = 0x1B,
    /// Numeric pad "1".
    Numpad1 = 0x1D,
    /// Numeric pad "2".
    Numpad2 = 0x1E,
    /// Numeric pad "3".
    Numpad3 = 0x1F,
    /// "A".
    A = 0x20,
    /// "S".
    S = 0x21,
    /// "D".
    D = 0x22,
    /// "F".
    F = 0x23,
    /// "G".
    G = 0x24,
    /// "H".
    H = 0x25,
    /// "J".
    J = 0x26,
    /// "K".
    K = 0x27,
    /// "L".
    L = 0x28,
    /// ";" and ":".
    Semicolon = 0x29,
    /// "'" and '"'.
    Quote = 0x2A,
    /// International keyboards only: the key "cut out" of the Return key
    /// (HRM G, note 2 of the matrix table). Its legend depends on the country.
    InternationalReturn = 0x2B,
    /// Numeric pad "4".
    Numpad4 = 0x2D,
    /// Numeric pad "5".
    Numpad5 = 0x2E,
    /// Numeric pad "6".
    Numpad6 = 0x2F,
    /// International keyboards only: the key "cut out" of the left Shift key
    /// (HRM G, note 2 of the matrix table). Its legend depends on the country.
    InternationalShift = 0x30,
    /// "Z".
    Z = 0x31,
    /// "X".
    X = 0x32,
    /// "C".
    C = 0x33,
    /// "V".
    V = 0x34,
    /// "B".
    B = 0x35,
    /// "N".
    N = 0x36,
    /// "M".
    M = 0x37,
    /// "," and "<".
    Comma = 0x38,
    /// "." and ">".
    Period = 0x39,
    /// "/" and "?".
    Slash = 0x3A,
    /// Numeric pad ".".
    NumpadDecimal = 0x3C,
    /// Numeric pad "7".
    Numpad7 = 0x3D,
    /// Numeric pad "8".
    Numpad8 = 0x3E,
    /// Numeric pad "9".
    Numpad9 = 0x3F,
    /// The space bar.
    Space = 0x40,
    /// Backspace.
    Backspace = 0x41,
    /// Tab.
    Tab = 0x42,
    /// Numeric pad "Enter".
    NumpadEnter = 0x43,
    /// Return.
    Return = 0x44,
    /// Esc.
    Escape = 0x45,
    /// Del.
    Delete = 0x46,
    /// Numeric pad "-".
    NumpadSubtract = 0x4A,
    /// Cursor up.
    CursorUp = 0x4C,
    /// Cursor down.
    CursorDown = 0x4D,
    /// Cursor right.
    CursorRight = 0x4E,
    /// Cursor left.
    CursorLeft = 0x4F,
    /// Function key F1.
    F1 = 0x50,
    /// Function key F2.
    F2 = 0x51,
    /// Function key F3.
    F3 = 0x52,
    /// Function key F4.
    F4 = 0x53,
    /// Function key F5.
    F5 = 0x54,
    /// Function key F6.
    F6 = 0x55,
    /// Function key F7.
    F7 = 0x56,
    /// Function key F8.
    F8 = 0x57,
    /// Function key F9.
    F9 = 0x58,
    /// Function key F10.
    F10 = 0x59,
    /// Numeric pad "(". Not on the Amiga 1000 (HRM G, note 1).
    NumpadParenLeft = 0x5A,
    /// Numeric pad ")". Not on the Amiga 1000 (HRM G, note 1).
    NumpadParenRight = 0x5B,
    /// Numeric pad "/". Not on the Amiga 1000 (HRM G, note 1).
    NumpadDivide = 0x5C,
    /// Numeric pad "*". Not on the Amiga 1000 (HRM G, note 1).
    NumpadMultiply = 0x5D,
    /// Numeric pad "+". Not on the Amiga 1000 (HRM G, note 1).
    NumpadAdd = 0x5E,
    /// Help.
    Help = 0x5F,
    /// Left Shift.
    ShiftLeft = 0x60,
    /// Right Shift.
    ShiftRight = 0x61,
    /// Caps Lock. Reported differently from all other keys: see
    /// [`Keyboard::key_down`](super::Keyboard::key_down).
    CapsLock = 0x62,
    /// Ctrl.
    Control = 0x63,
    /// Left Alt.
    AltLeft = 0x64,
    /// Right Alt.
    AltRight = 0x65,
    /// Left Amiga ("or Commodore key", HRM 8).
    AmigaLeft = 0x66,
    /// Right Amiga.
    AmigaRight = 0x67,
}

impl RawKey {
    /// The raw key code: the byte the keyboard sends when the key goes down.
    /// When the key goes up it sends this value plus `$80` (HRM 8, "Type of
    /// data received").
    pub const fn code(self) -> u8 {
        self as u8
    }

    /// The key that has the raw key code `code`, if the Amiga 500 keyboard
    /// has one. Only the codes of key presses are recognised: a code with the
    /// key-up flag (`$80`) set gives `None`.
    pub fn from_code(code: u8) -> Option<RawKey> {
        KEY_TABLE
            .iter()
            .find(|info| info.key.code() == code)
            .map(|info| info.key)
    }

    /// All keys, in ascending order of their raw key codes.
    pub fn all() -> impl Iterator<Item = RawKey> {
        KEY_TABLE.iter().map(|info| info.key)
    }
}

/// One row of [`KEY_TABLE`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct KeyInfo {
    /// The Amiga key.
    pub key: RawKey,
    /// What the key is, in words: its legend on the USA keyboard.
    pub legend: &'static str,
    /// The physical keys of the host that act as this key: `code` values of
    /// `KeyboardEvent` (UI Events). Empty if no host key is assigned.
    pub host_codes: &'static [&'static str],
}

const fn row(key: RawKey, legend: &'static str, host_codes: &'static [&'static str]) -> KeyInfo {
    KeyInfo {
        key,
        legend,
        host_codes,
    }
}

/// Every key of the Amiga 500 keyboard, in ascending order of raw key codes,
/// with the host keys that act as it.
///
/// This is the one table to revise when the mapping should change. The
/// mapping is positional: a host key acts as the Amiga key in the same place
/// on a USA layout, whatever the host's keyboard layout prints on it. Where
/// the two keyboards differ, these are the choices:
///
/// - **Amiga keys.** The host's Meta keys (Windows or Command keys):
///   `MetaLeft` and `MetaRight`. `OSLeft` and `OSRight` are older names some
///   browsers used for the same keys. `ContextMenu` also acts as the right
///   Amiga key, because many host keyboards have that key where a right Meta
///   key would be.
/// - **Ctrl.** The Amiga has one Ctrl key. Both `ControlLeft` and
///   `ControlRight` act as it.
/// - **Help.** `Help` where a host keyboard has it, and `Insert` and
///   `PageDown`: the Amiga has Del and Help side by side above the cursor
///   keys (figure 8-10), the host has Insert and Delete there, and `PageDown`
///   can be reached on host keyboards without an Insert key.
/// - **Return and Enter.** The host's main `Enter` key is the Amiga's Return;
///   `NumpadEnter` is the numeric pad's Enter.
/// - **Backslash.** On the Amiga this key is the last of the number row,
///   between "=" and Backspace (figure 8-10). The host's `Backslash` key acts
///   as it although it sits one or two rows lower, because it carries the
///   same legend. `IntlYen` is the host key that really is in that position
///   (Japanese keyboards).
/// - **The two international keys.** `IntlBackslash` (between left Shift and
///   Z) is exactly the key cut out of the left Shift. The key cut out of
///   Return is `IntlHash` for browsers that report such a code. Most report
///   the key in that position of an ISO keyboard as `Backslash`, which is
///   taken by the backslash key above: a user interface that knows the host
///   has an ISO keyboard may want to remap it.
/// - **Numeric pad.** Digits, period and Enter are positional. The Amiga
///   pad's top row is "(", ")", "/", "*" and its right column continues with
///   "-", "+" and Enter (figure 8-10). A host pad has its four operators in
///   other places, so they are mapped by legend, not by position:
///   `NumpadDivide`, `NumpadMultiply`, `NumpadSubtract`, `NumpadAdd`. The
///   two parenthesis keys are `NumpadParenLeft` and `NumpadParenRight` where
///   a host has them, and the pad keys of the host that have no Amiga
///   counterpart: `NumLock` (Clear on some keyboards), which is in the place
///   of "(", and `NumpadEqual` for ")". `ScrollLock` also acts as ")" for
///   host pads without an equals key.
/// - **Host keys without an Amiga counterpart** are not mapped: F11, F12 and
///   above, `PrintScreen`, `Pause`, `Home`, `End`, `PageUp`, `NumpadComma`,
///   `IntlRo` and the rest.
pub const KEY_TABLE: [KeyInfo; 96] = [
    row(RawKey::Backquote, "` ~", &["Backquote"]),
    row(RawKey::Digit1, "1 !", &["Digit1"]),
    row(RawKey::Digit2, "2 @", &["Digit2"]),
    row(RawKey::Digit3, "3 #", &["Digit3"]),
    row(RawKey::Digit4, "4 $", &["Digit4"]),
    row(RawKey::Digit5, "5 %", &["Digit5"]),
    row(RawKey::Digit6, "6 ^", &["Digit6"]),
    row(RawKey::Digit7, "7 &", &["Digit7"]),
    row(RawKey::Digit8, "8 *", &["Digit8"]),
    row(RawKey::Digit9, "9 (", &["Digit9"]),
    row(RawKey::Digit0, "0 )", &["Digit0"]),
    row(RawKey::Minus, "- _", &["Minus"]),
    row(RawKey::Equal, "= +", &["Equal"]),
    row(RawKey::Backslash, "\\ |", &["Backslash", "IntlYen"]),
    row(RawKey::Numpad0, "numeric pad 0", &["Numpad0"]),
    row(RawKey::Q, "Q", &["KeyQ"]),
    row(RawKey::W, "W", &["KeyW"]),
    row(RawKey::E, "E", &["KeyE"]),
    row(RawKey::R, "R", &["KeyR"]),
    row(RawKey::T, "T", &["KeyT"]),
    row(RawKey::Y, "Y", &["KeyY"]),
    row(RawKey::U, "U", &["KeyU"]),
    row(RawKey::I, "I", &["KeyI"]),
    row(RawKey::O, "O", &["KeyO"]),
    row(RawKey::P, "P", &["KeyP"]),
    row(RawKey::BracketLeft, "[ {", &["BracketLeft"]),
    row(RawKey::BracketRight, "] }", &["BracketRight"]),
    row(RawKey::Numpad1, "numeric pad 1", &["Numpad1"]),
    row(RawKey::Numpad2, "numeric pad 2", &["Numpad2"]),
    row(RawKey::Numpad3, "numeric pad 3", &["Numpad3"]),
    row(RawKey::A, "A", &["KeyA"]),
    row(RawKey::S, "S", &["KeyS"]),
    row(RawKey::D, "D", &["KeyD"]),
    row(RawKey::F, "F", &["KeyF"]),
    row(RawKey::G, "G", &["KeyG"]),
    row(RawKey::H, "H", &["KeyH"]),
    row(RawKey::J, "J", &["KeyJ"]),
    row(RawKey::K, "K", &["KeyK"]),
    row(RawKey::L, "L", &["KeyL"]),
    row(RawKey::Semicolon, "; :", &["Semicolon"]),
    row(RawKey::Quote, "' \"", &["Quote"]),
    row(
        RawKey::InternationalReturn,
        "international key cut out of Return",
        &["IntlHash"],
    ),
    row(RawKey::Numpad4, "numeric pad 4", &["Numpad4"]),
    row(RawKey::Numpad5, "numeric pad 5", &["Numpad5"]),
    row(RawKey::Numpad6, "numeric pad 6", &["Numpad6"]),
    row(
        RawKey::InternationalShift,
        "international key cut out of left Shift",
        &["IntlBackslash"],
    ),
    row(RawKey::Z, "Z", &["KeyZ"]),
    row(RawKey::X, "X", &["KeyX"]),
    row(RawKey::C, "C", &["KeyC"]),
    row(RawKey::V, "V", &["KeyV"]),
    row(RawKey::B, "B", &["KeyB"]),
    row(RawKey::N, "N", &["KeyN"]),
    row(RawKey::M, "M", &["KeyM"]),
    row(RawKey::Comma, ", <", &["Comma"]),
    row(RawKey::Period, ". >", &["Period"]),
    row(RawKey::Slash, "/ ?", &["Slash"]),
    row(RawKey::NumpadDecimal, "numeric pad .", &["NumpadDecimal"]),
    row(RawKey::Numpad7, "numeric pad 7", &["Numpad7"]),
    row(RawKey::Numpad8, "numeric pad 8", &["Numpad8"]),
    row(RawKey::Numpad9, "numeric pad 9", &["Numpad9"]),
    row(RawKey::Space, "space bar", &["Space"]),
    row(RawKey::Backspace, "Backspace", &["Backspace"]),
    row(RawKey::Tab, "Tab", &["Tab"]),
    row(RawKey::NumpadEnter, "numeric pad Enter", &["NumpadEnter"]),
    row(RawKey::Return, "Return", &["Enter"]),
    row(RawKey::Escape, "Esc", &["Escape"]),
    row(RawKey::Delete, "Del", &["Delete"]),
    row(RawKey::NumpadSubtract, "numeric pad -", &["NumpadSubtract"]),
    row(RawKey::CursorUp, "cursor up", &["ArrowUp"]),
    row(RawKey::CursorDown, "cursor down", &["ArrowDown"]),
    row(RawKey::CursorRight, "cursor right", &["ArrowRight"]),
    row(RawKey::CursorLeft, "cursor left", &["ArrowLeft"]),
    row(RawKey::F1, "F1", &["F1"]),
    row(RawKey::F2, "F2", &["F2"]),
    row(RawKey::F3, "F3", &["F3"]),
    row(RawKey::F4, "F4", &["F4"]),
    row(RawKey::F5, "F5", &["F5"]),
    row(RawKey::F6, "F6", &["F6"]),
    row(RawKey::F7, "F7", &["F7"]),
    row(RawKey::F8, "F8", &["F8"]),
    row(RawKey::F9, "F9", &["F9"]),
    row(RawKey::F10, "F10", &["F10"]),
    row(
        RawKey::NumpadParenLeft,
        "numeric pad (",
        &["NumpadParenLeft", "NumLock"],
    ),
    row(
        RawKey::NumpadParenRight,
        "numeric pad )",
        &["NumpadParenRight", "NumpadEqual", "ScrollLock"],
    ),
    row(RawKey::NumpadDivide, "numeric pad /", &["NumpadDivide"]),
    row(RawKey::NumpadMultiply, "numeric pad *", &["NumpadMultiply"]),
    row(RawKey::NumpadAdd, "numeric pad +", &["NumpadAdd"]),
    row(RawKey::Help, "Help", &["Help", "Insert", "PageDown"]),
    row(RawKey::ShiftLeft, "left Shift", &["ShiftLeft"]),
    row(RawKey::ShiftRight, "right Shift", &["ShiftRight"]),
    row(RawKey::CapsLock, "Caps Lock", &["CapsLock"]),
    row(RawKey::Control, "Ctrl", &["ControlLeft", "ControlRight"]),
    row(RawKey::AltLeft, "left Alt", &["AltLeft"]),
    row(RawKey::AltRight, "right Alt", &["AltRight"]),
    row(RawKey::AmigaLeft, "left Amiga", &["MetaLeft", "OSLeft"]),
    row(
        RawKey::AmigaRight,
        "right Amiga",
        &["MetaRight", "OSRight", "ContextMenu"],
    ),
];

/// The Amiga key that the host's physical key `code` acts as, if any.
///
/// `code` is the `code` value of a browser's `KeyboardEvent`, such as
/// `"KeyA"`, `"ShiftLeft"`, `"ArrowUp"`, `"F1"` or `"Numpad5"`. It names a
/// physical key, not a character, so the mapping does not depend on the
/// keyboard layout chosen on the host. The mapping and the choices behind it
/// are in [`KEY_TABLE`].
pub fn raw_key_from_code(code: &str) -> Option<RawKey> {
    KEY_TABLE
        .iter()
        .find(|info| info.host_codes.contains(&code))
        .map(|info| info.key)
}
