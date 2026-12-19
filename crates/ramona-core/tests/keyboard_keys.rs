//! The table of raw key codes and the mapping from the host's keys.
//!
//! Source: HRM G, "Matrix Table" (book pages 362 and 363, read from the page
//! scans); HRM 8, "Type of data received" (book page 252) and figure 8-10
//! (book page 254).

use std::collections::{BTreeMap, BTreeSet};

use ramona_core::keyboard::{KEY_TABLE, RawKey, raw_key_from_code};

/// The matrix table of the manual, copied cell by cell from the scans of
/// book pages 362 and 363: one line per column of the matrix, from column 15
/// down to column 0, each with the codes of rows 5 to 0. `None` is a cell the
/// table marks "(spare)".
const MATRIX: [[Option<u8>; 6]; 16] = [
    [None, None, None, None, None, None], // spares 0E 1C 2C 47 48 49
    [
        Some(0x5D),
        Some(0x30),
        Some(0x62),
        Some(0x42),
        Some(0x00),
        Some(0x45),
    ],
    [
        Some(0x5E),
        Some(0x31),
        Some(0x20),
        Some(0x10),
        Some(0x01),
        Some(0x5A),
    ],
    [
        Some(0x3F),
        Some(0x32),
        Some(0x21),
        Some(0x11),
        Some(0x02),
        Some(0x50),
    ],
    [
        Some(0x2F),
        Some(0x33),
        Some(0x22),
        Some(0x12),
        Some(0x03),
        Some(0x51),
    ],
    [
        Some(0x1F),
        Some(0x34),
        Some(0x23),
        Some(0x13),
        Some(0x04),
        Some(0x52),
    ],
    [
        Some(0x3C),
        Some(0x35),
        Some(0x24),
        Some(0x14),
        Some(0x05),
        Some(0x53),
    ],
    [
        Some(0x3E),
        Some(0x36),
        Some(0x25),
        Some(0x15),
        Some(0x06),
        Some(0x54),
    ],
    [
        Some(0x2E),
        Some(0x37),
        Some(0x26),
        Some(0x16),
        Some(0x07),
        Some(0x5B),
    ],
    [
        Some(0x1E),
        Some(0x38),
        Some(0x27),
        Some(0x17),
        Some(0x08),
        Some(0x55),
    ],
    [
        Some(0x43),
        Some(0x39),
        Some(0x28),
        Some(0x18),
        Some(0x09),
        Some(0x5C),
    ],
    [
        Some(0x3D),
        Some(0x3A),
        Some(0x29),
        Some(0x19),
        Some(0x0A),
        Some(0x56),
    ],
    [
        Some(0x2D),
        None,
        Some(0x2A),
        Some(0x1A),
        Some(0x0B),
        Some(0x57),
    ], // spare 3B
    [
        Some(0x1D),
        Some(0x40),
        Some(0x2B),
        Some(0x1B),
        Some(0x0C),
        Some(0x58),
    ],
    [
        Some(0x0F),
        Some(0x41),
        Some(0x46),
        Some(0x44),
        Some(0x0D),
        Some(0x59),
    ],
    [
        Some(0x4A),
        Some(0x4D),
        Some(0x4E),
        Some(0x4F),
        Some(0x4C),
        Some(0x5F),
    ],
];

/// The seven keys outside the matrix, from the second table of book page
/// 363: left Amiga, left Alt, left Shift, Ctrl, right Amiga, right Alt, right
/// Shift.
const QUALIFIERS: [u8; 7] = [0x66, 0x64, 0x60, 0x63, 0x67, 0x65, 0x61];

/// The codes the matrix table marks as spare.
const SPARES: [u8; 7] = [0x0E, 0x1C, 0x2C, 0x3B, 0x47, 0x48, 0x49];

fn manual_codes() -> BTreeSet<u8> {
    let mut codes: BTreeSet<u8> = MATRIX.iter().flatten().flatten().copied().collect();
    codes.extend(QUALIFIERS);
    codes
}

#[test]
fn the_table_has_exactly_the_keys_of_the_manual() {
    let manual = manual_codes();
    assert_eq!(manual.len(), 89 + 7, "89 matrix keys and 7 qualifiers");
    let table: BTreeSet<u8> = KEY_TABLE.iter().map(|info| info.key.code()).collect();
    assert_eq!(table, manual);
    assert_eq!(KEY_TABLE.len(), 96);
}

#[test]
fn every_code_is_unique_and_seven_bits_long() {
    // HRM G, "Keycodes": "Keycodes are always 7 bits long. The eighth bit is
    // a key-up/key-down flag".
    let mut seen = BTreeSet::new();
    for info in &KEY_TABLE {
        let code = info.key.code();
        assert!(code < 0x80, "{:?} has code {code:#04X}", info.key);
        assert!(seen.insert(code), "{code:#04X} appears twice");
        // No key code, down or up, can be taken for a special code.
        for special in [0x78, 0xF9, 0xFA, 0xFB, 0xFC, 0xFD, 0xFE, 0xFF] {
            assert_ne!(code, special);
            assert_ne!(code | 0x80, special);
        }
    }
    for spare in SPARES {
        assert!(!seen.contains(&spare), "{spare:#04X} is a spare");
    }
}

#[test]
fn the_table_is_in_ascending_order() {
    for pair in KEY_TABLE.windows(2) {
        assert!(pair[0].key.code() < pair[1].key.code());
    }
    let all: Vec<RawKey> = RawKey::all().collect();
    let table: Vec<RawKey> = KEY_TABLE.iter().map(|info| info.key).collect();
    assert_eq!(all, table);
}

#[test]
fn the_named_keys_have_the_codes_of_chapter_8() {
    // HRM 8, "RAW Keycodes 40-5F hex" and "60-67 hex" (book page 252).
    let listed = [
        (0x40, RawKey::Space),
        (0x41, RawKey::Backspace),
        (0x42, RawKey::Tab),
        (0x43, RawKey::NumpadEnter),
        (0x44, RawKey::Return),
        (0x45, RawKey::Escape),
        (0x46, RawKey::Delete),
        (0x4A, RawKey::NumpadSubtract),
        (0x4C, RawKey::CursorUp),
        (0x4D, RawKey::CursorDown),
        (0x4E, RawKey::CursorRight),
        (0x4F, RawKey::CursorLeft),
        (0x50, RawKey::F1),
        (0x51, RawKey::F2),
        (0x52, RawKey::F3),
        (0x53, RawKey::F4),
        (0x54, RawKey::F5),
        (0x55, RawKey::F6),
        (0x56, RawKey::F7),
        (0x57, RawKey::F8),
        (0x58, RawKey::F9),
        (0x59, RawKey::F10),
        (0x5A, RawKey::NumpadParenLeft),
        (0x5B, RawKey::NumpadParenRight),
        (0x5C, RawKey::NumpadDivide),
        (0x5D, RawKey::NumpadMultiply),
        (0x5E, RawKey::NumpadAdd),
        (0x5F, RawKey::Help),
        (0x60, RawKey::ShiftLeft),
        (0x61, RawKey::ShiftRight),
        (0x62, RawKey::CapsLock),
        (0x63, RawKey::Control),
        (0x64, RawKey::AltLeft),
        (0x65, RawKey::AltRight),
        (0x66, RawKey::AmigaLeft),
        (0x67, RawKey::AmigaRight),
    ];
    for (code, key) in listed {
        assert_eq!(key.code(), code, "{key:?}");
        assert_eq!(RawKey::from_code(code), Some(key));
    }
    // "These are $30, cut out from the left shift, and $2B, cut out from the
    // return key."
    assert_eq!(RawKey::InternationalShift.code(), 0x30);
    assert_eq!(RawKey::InternationalReturn.code(), 0x2B);
    // HRM G, "Keycodes": "The keycode for B is $35".
    assert_eq!(RawKey::B.code(), 0x35);
}

#[test]
fn the_main_block_follows_figure_8_10_row_by_row() {
    // Figure 8-10 (book page 254), the rows of the main block from left to
    // right, as host keys of a USA layout.
    let rows: [(&[&str], u8); 4] = [
        (
            &[
                "Backquote",
                "Digit1",
                "Digit2",
                "Digit3",
                "Digit4",
                "Digit5",
                "Digit6",
                "Digit7",
                "Digit8",
                "Digit9",
                "Digit0",
                "Minus",
                "Equal",
                "Backslash",
            ],
            0x00,
        ),
        (
            &[
                "KeyQ",
                "KeyW",
                "KeyE",
                "KeyR",
                "KeyT",
                "KeyY",
                "KeyU",
                "KeyI",
                "KeyO",
                "KeyP",
                "BracketLeft",
                "BracketRight",
            ],
            0x10,
        ),
        (
            &[
                "KeyA",
                "KeyS",
                "KeyD",
                "KeyF",
                "KeyG",
                "KeyH",
                "KeyJ",
                "KeyK",
                "KeyL",
                "Semicolon",
                "Quote",
                "IntlHash",
            ],
            0x20,
        ),
        (
            &[
                "IntlBackslash",
                "KeyZ",
                "KeyX",
                "KeyC",
                "KeyV",
                "KeyB",
                "KeyN",
                "KeyM",
                "Comma",
                "Period",
                "Slash",
            ],
            0x30,
        ),
    ];
    for (codes, first) in rows {
        for (offset, code) in codes.iter().enumerate() {
            let key = raw_key_from_code(code).unwrap_or_else(|| panic!("{code} is unmapped"));
            assert_eq!(key.code(), first + offset as u8, "{code}");
        }
    }
    // The numeric pad's digits, from figure 8-10.
    let pad = [0x0F, 0x1D, 0x1E, 0x1F, 0x2D, 0x2E, 0x2F, 0x3D, 0x3E, 0x3F];
    for (digit, code) in pad.into_iter().enumerate() {
        let key = raw_key_from_code(&format!("Numpad{digit}")).unwrap();
        assert_eq!(key.code(), code);
    }
}

#[test]
fn host_keys_map_to_the_keys_the_task_names() {
    let examples = [
        ("KeyA", RawKey::A),
        ("ShiftLeft", RawKey::ShiftLeft),
        ("ShiftRight", RawKey::ShiftRight),
        ("ArrowUp", RawKey::CursorUp),
        ("ArrowDown", RawKey::CursorDown),
        ("ArrowLeft", RawKey::CursorLeft),
        ("ArrowRight", RawKey::CursorRight),
        ("F1", RawKey::F1),
        ("F10", RawKey::F10),
        ("Numpad5", RawKey::Numpad5),
        ("Backquote", RawKey::Backquote),
        ("MetaLeft", RawKey::AmigaLeft),
        ("MetaRight", RawKey::AmigaRight),
        ("OSLeft", RawKey::AmigaLeft),
        ("OSRight", RawKey::AmigaRight),
        ("ContextMenu", RawKey::AmigaRight),
        ("ControlLeft", RawKey::Control),
        ("ControlRight", RawKey::Control),
        ("AltLeft", RawKey::AltLeft),
        ("AltRight", RawKey::AltRight),
        ("CapsLock", RawKey::CapsLock),
        ("Enter", RawKey::Return),
        ("NumpadEnter", RawKey::NumpadEnter),
        ("Space", RawKey::Space),
        ("Backspace", RawKey::Backspace),
        ("Tab", RawKey::Tab),
        ("Escape", RawKey::Escape),
        ("Delete", RawKey::Delete),
        ("Help", RawKey::Help),
        ("Insert", RawKey::Help),
        ("PageDown", RawKey::Help),
        ("NumpadDecimal", RawKey::NumpadDecimal),
        ("NumpadAdd", RawKey::NumpadAdd),
        ("NumpadSubtract", RawKey::NumpadSubtract),
        ("NumpadMultiply", RawKey::NumpadMultiply),
        ("NumpadDivide", RawKey::NumpadDivide),
        ("NumpadParenLeft", RawKey::NumpadParenLeft),
        ("NumpadParenRight", RawKey::NumpadParenRight),
        ("NumLock", RawKey::NumpadParenLeft),
        ("NumpadEqual", RawKey::NumpadParenRight),
        ("ScrollLock", RawKey::NumpadParenRight),
        ("IntlYen", RawKey::Backslash),
    ];
    for (code, key) in examples {
        assert_eq!(raw_key_from_code(code), Some(key), "{code}");
    }
}

#[test]
fn host_keys_without_a_counterpart_map_to_nothing() {
    for code in [
        "",
        "F11",
        "F12",
        "F13",
        "PrintScreen",
        "Pause",
        "Home",
        "End",
        "PageUp",
        "NumpadComma",
        "IntlRo",
        "Fn",
        "AudioVolumeUp",
        "Unidentified",
        "keya",
        "KEYA",
        "KeyA ",
        "A",
        "a",
        "Key",
        "Numpad",
        "Digit10",
    ] {
        assert_eq!(raw_key_from_code(code), None, "{code:?}");
    }
}

#[test]
fn every_amiga_key_can_be_reached_from_the_host() {
    for info in &KEY_TABLE {
        assert!(
            !info.host_codes.is_empty(),
            "{:?} has no host key",
            info.key
        );
        for code in info.host_codes {
            assert_eq!(raw_key_from_code(code), Some(info.key), "{code}");
        }
        assert!(!info.legend.is_empty());
    }
}

#[test]
fn no_host_key_acts_as_two_amiga_keys() {
    let mut owner: BTreeMap<&str, RawKey> = BTreeMap::new();
    for info in &KEY_TABLE {
        for code in info.host_codes {
            if let Some(other) = owner.insert(code, info.key) {
                panic!("{code} acts as {other:?} and as {:?}", info.key);
            }
        }
    }
    // 96 keys, 12 of them with a second or third host key.
    assert!(owner.len() >= 96);
}

#[test]
fn codes_convert_to_keys_and_back() {
    let manual = manual_codes();
    for code in 0..=0xFF_u8 {
        match RawKey::from_code(code) {
            Some(key) => {
                assert_eq!(key.code(), code);
                assert!(manual.contains(&code));
            }
            None => assert!(!manual.contains(&code), "{code:#04X} is missing"),
        }
    }
    // Codes with the key-up flag are not keys.
    assert_eq!(RawKey::from_code(0xA0), None);
    for spare in SPARES {
        assert_eq!(RawKey::from_code(spare), None);
    }
    assert_eq!(RawKey::from_code(0x4B), None);
    assert_eq!(RawKey::from_code(0x68), None);
    assert_eq!(RawKey::from_code(0x78), None);
}
