//! Describes ROM files to the shell, as JSON text.
//!
//! # Documents
//!
//! The result of examining one file:
//!
//! ```json
//! {
//!   "kind": "known",
//!   "size": 262144,
//!   "crc32": "c4f0f55f",
//!   "sha1": "891e9a547772fe0c6c19b610baf8bc4ea7fcb785",
//!   "rom": { ... }
//! }
//! ```
//!
//! `kind` is `known`, `encoded`, `unrecognised`, `not-a-rom`, or `other` for
//! a kind that this crate does not know yet. `size` is in bytes. `crc32` is
//! eight and `sha1` forty small hexadecimal digits. `rom` is the table entry
//! for kind `known`, and `null` otherwise.
//!
//! `fault` is `null`, or says that an unrecognised file is a faulty copy of
//! a known image (requirement ROM-12):
//!
//! ```json
//! {
//!   "kind": "repeated",
//!   "rom_name": "Kickstart 1.3 (34.5) for Amiga 500",
//!   "copies": 2,
//!   "extra_bytes": null,
//!   "description": "This is Kickstart 1.3 ... repeated 2 times; ..."
//! }
//! ```
//!
//! Its `kind` is `byte-swapped`, `repeated` (with `copies`), `over-dump`
//! (with `extra_bytes`), or `other` for a fault that this crate does not know
//! yet. `description` is the core's own sentence about the fault, in English.
//!
//! One entry of the table of known Kickstart images:
//!
//! ```json
//! {
//!   "id": "kick-1.3-34.005-a500",
//!   "name": "Kickstart 1.3 (34.5) for Amiga 500",
//!   "version": "1.3",
//!   "revision": "34.005",
//!   "size": 262144,
//!   "crc32": "c4f0f55f",
//!   "sha1": "891e9a547772fe0c6c19b610baf8bc4ea7fcb785",
//!   "machines": ["a500"],
//!   "amiga_forever_file": "amiga-os-130.rom"
//! }
//! ```
//!
//! `machines` lists the machine presets the ROM serves: `a500`, `a500plus`,
//! `a1200`. It is empty for a Kickstart of a model that Ramona does not
//! emulate. `amiga_forever_file` is `null` when the name is not known.
//!
//! The whole table: `{"roms": [ ...entries... ]}`.
//!
//! The machine presets and the Kickstarts they use:
//!
//! ```json
//! {
//!   "amiga_forever_folder": "Amiga Files/Shared/rom",
//!   "rom_sizes": [262144, 524288],
//!   "machines": [
//!     {
//!       "id": "a500",
//!       "name": "Amiga 500",
//!       "kickstart": "1.3",
//!       "preferred": ["kick-1.3-34.005-a500"],
//!       "substitutes": [],
//!       "optional": ["kick-1.2-33.180-a500"],
//!       "amiga_forever_file": "amiga-os-130.rom",
//!       "available": true,
//!       "options": {
//!         "chip_memory": [262144, 524288],
//!         "slow_memory": [0, 262144, 524288],
//!         "default_chip_memory": 524288,
//!         "default_slow_memory": 524288,
//!         "max_drives": 4,
//!         "video": ["pal", "ntsc"]
//!       }
//!     }
//!   ]
//! }
//! ```
//!
//! `rom_sizes` holds the sizes in bytes that a ROM image must have for a
//! machine to start on it at all. The core refuses every other size
//! (`rom-size`), whatever the file is called and wherever it comes from.
//!
//! `preferred`, `substitutes` and `optional` hold identifiers of table
//! entries, best choice first. One preferred or substitute image makes the
//! machine ready; an optional one alone does not. `amiga_forever_file` is
//! the file to look for, in `amiga_forever_folder`, while the machine is not
//! ready (requirement ROM-5). `available` says whether this version of the
//! core can start the machine at all ([`crate::session::preset_config`]).
//! `options` says what can be chosen about it ([`PresetOptions`]; sizes in
//! bytes), and is `null` for a machine that cannot be started.
//!
//! # How this module is put together
//!
//! `ramona-rom` owns the facts. This module first copies what it needs into
//! plain descriptions of its own ([`RomDescription`], [`KnownDescription`],
//! [`FaultDescription`], [`MachineDescription`]), and writes JSON from those. The copying is the only place that looks
//! inside the types of `ramona-rom`, so that crate can grow new fields and
//! variants without breaking this one.

use ramona_core::machine::{ROM_SIZE_256K, ROM_SIZE_512K};
use ramona_rom::{KnownRom, Machine, RomFault, RomInfo, RomKind};

use crate::json::JsonWriter;
use crate::session::{PresetOptions, video_name};

/// What a file turned out to be, in the terms of the JSON document.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KindDescription<'a> {
    Known(KnownDescription<'a>),
    Encoded,
    Unrecognised,
    NotARom,
    /// A kind added to `ramona-rom` after this crate was written.
    Other,
}

impl KindDescription<'_> {
    /// The value of `kind` in the JSON document.
    pub fn name(&self) -> &'static str {
        match self {
            KindDescription::Known(_) => "known",
            KindDescription::Encoded => "encoded",
            KindDescription::Unrecognised => "unrecognised",
            KindDescription::NotARom => "not-a-rom",
            KindDescription::Other => "other",
        }
    }
}

/// One examined file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RomDescription<'a> {
    pub kind: KindDescription<'a>,
    pub size: u64,
    pub crc32: u32,
    pub sha1: &'a [u8],
    pub fault: Option<FaultDescription<'a>>,
}

/// What is wrong with a file that is a faulty copy of a known image.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FaultDescription<'a> {
    /// The value of `kind` in the JSON document.
    pub kind: &'static str,
    /// The name of the image that the file contains.
    pub rom_name: &'a str,
    /// For `repeated`: how many times the image appears.
    pub copies: Option<u64>,
    /// For `over-dump`: the number of bytes after the image.
    pub extra_bytes: Option<u64>,
    /// The core's own sentence about the fault.
    pub description: String,
}

/// One machine preset and the Kickstarts it uses.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MachineDescription<'a> {
    pub id: String,
    pub name: &'a str,
    pub kickstart: &'a str,
    pub preferred: &'a [&'a str],
    pub substitutes: &'a [&'a str],
    pub optional: &'a [&'a str],
    pub amiga_forever_file: &'a str,
    /// Whether this version of the core can start the machine.
    pub available: bool,
    /// What can be chosen about the machine, if it can be started.
    pub options: Option<PresetOptions>,
}

/// One entry of the table of known Kickstart images.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KnownDescription<'a> {
    pub id: &'a str,
    pub name: &'a str,
    pub version: &'a str,
    pub revision: &'a str,
    pub size: u64,
    pub crc32: u32,
    pub sha1: &'a [u8],
    pub machines: Vec<String>,
    pub amiga_forever_file: Option<&'a str>,
}

/// Examines a file and returns the JSON document that describes it.
pub fn identify_json(data: &[u8]) -> String {
    let info = ramona_rom::identify(data);
    rom_json(&describe(&info))
}

/// The built-in table of known Kickstart images as a JSON document.
pub fn known_roms_json() -> String {
    let entries: Vec<KnownDescription<'static>> = ramona_rom::known_roms()
        .iter()
        .map(describe_known)
        .collect();
    table_json(&entries)
}

/// The machine presets and the Kickstarts they use, as a JSON document.
pub fn machines_json() -> String {
    let machines: Vec<MachineDescription<'static>> =
        Machine::ALL.into_iter().map(describe_machine).collect();
    machine_list_json(ramona_rom::AMIGA_FOREVER_ROM_FOLDER, &machines)
}

/// Copies what the shell needs to know about a machine preset.
pub fn describe_machine(machine: Machine) -> MachineDescription<'static> {
    let roms = ramona_rom::machine_roms(machine);
    let id = machine_name(machine);
    MachineDescription {
        available: crate::session::preset_config(&id).is_some(),
        options: crate::session::preset_options(&id),
        id,
        name: machine.name(),
        kickstart: roms.kickstart,
        preferred: roms.preferred,
        substitutes: roms.substitutes,
        optional: roms.optional,
        amiga_forever_file: roms.amiga_forever_file,
    }
}

/// Copies what the shell needs out of an examined file.
pub fn describe(info: &RomInfo) -> RomDescription<'_> {
    // The wildcard arm is unreachable today. It is there so that a new
    // variant in `ramona-rom` reaches the shell as "other" instead of
    // breaking this crate.
    #[allow(unreachable_patterns)]
    let kind = match &info.kind {
        RomKind::Known(rom) => KindDescription::Known(describe_known(rom)),
        RomKind::Encoded => KindDescription::Encoded,
        RomKind::Unrecognised => KindDescription::Unrecognised,
        RomKind::NotARom => KindDescription::NotARom,
        _ => KindDescription::Other,
    };
    RomDescription {
        kind,
        size: size_as_u64(info.size),
        crc32: info.crc32,
        sha1: &info.sha1,
        fault: info.fault.as_ref().map(describe_fault),
    }
}

/// Copies what the shell needs out of a fault.
pub fn describe_fault(fault: &RomFault) -> FaultDescription<'static> {
    // As in `describe`: the wildcard arm serves a fault added later.
    #[allow(unreachable_patterns)]
    let (kind, copies, extra_bytes) = match *fault {
        RomFault::ByteSwapped(_) => ("byte-swapped", None, None),
        RomFault::Repeated { copies, .. } => ("repeated", Some(size_as_u64(copies)), None),
        RomFault::OverDump { extra_bytes, .. } => {
            ("over-dump", None, Some(size_as_u64(extra_bytes)))
        }
        _ => ("other", None, None),
    };
    FaultDescription {
        kind,
        rom_name: fault.rom().name,
        copies,
        extra_bytes,
        description: fault.describe(),
    }
}

/// Copies what the shell needs out of a table entry.
pub fn describe_known(rom: &KnownRom) -> KnownDescription<'_> {
    KnownDescription {
        id: rom.id,
        name: rom.name,
        version: rom.version,
        revision: rom.revision,
        size: size_as_u64(rom.size),
        crc32: rom.crc32,
        sha1: &rom.sha1,
        machines: rom.machines.iter().copied().map(machine_name).collect(),
        amiga_forever_file: rom.amiga_forever_file,
    }
}

/// The name of a machine preset in the JSON documents.
pub fn machine_name(machine: Machine) -> String {
    // As in `describe`: the wildcard arm serves a machine added later. Its
    // name is then derived from the variant's own name, in small letters.
    #[allow(unreachable_patterns)]
    match machine {
        Machine::A500 => "a500".to_owned(),
        Machine::A500Plus => "a500plus".to_owned(),
        Machine::A1200 => "a1200".to_owned(),
        other => format!("{other:?}").to_ascii_lowercase(),
    }
}

fn size_as_u64(size: usize) -> u64 {
    u64::try_from(size).unwrap_or(u64::MAX)
}

/// The JSON document for one examined file.
pub fn rom_json(description: &RomDescription<'_>) -> String {
    let mut writer = JsonWriter::new();
    writer
        .begin_object()
        .key("kind")
        .string(description.kind.name())
        .key("size")
        .number(description.size)
        .key("crc32")
        .string(&crc32_hex(description.crc32))
        .key("sha1")
        .string(&hex(description.sha1))
        .key("rom");
    match &description.kind {
        KindDescription::Known(known) => write_known(&mut writer, known),
        _ => {
            writer.null();
        }
    }
    writer.key("fault");
    match &description.fault {
        Some(fault) => {
            writer
                .begin_object()
                .key("kind")
                .string(fault.kind)
                .key("rom_name")
                .string(fault.rom_name)
                .key("copies")
                .optional_number(fault.copies)
                .key("extra_bytes")
                .optional_number(fault.extra_bytes)
                .key("description")
                .string(&fault.description)
                .end_object();
        }
        None => {
            writer.null();
        }
    }
    writer.end_object();
    writer.finish()
}

/// The JSON document for the machine presets.
pub fn machine_list_json(folder: &str, machines: &[MachineDescription<'_>]) -> String {
    let mut writer = JsonWriter::new();
    writer
        .begin_object()
        .key("amiga_forever_folder")
        .string(folder)
        .key("rom_sizes")
        .begin_array();
    for size in [ROM_SIZE_256K, ROM_SIZE_512K] {
        writer.number(size_as_u64(size));
    }
    writer.end_array().key("machines").begin_array();
    for machine in machines {
        writer
            .begin_object()
            .key("id")
            .string(&machine.id)
            .key("name")
            .string(machine.name)
            .key("kickstart")
            .string(machine.kickstart);
        for (key, ids) in [
            ("preferred", machine.preferred),
            ("substitutes", machine.substitutes),
            ("optional", machine.optional),
        ] {
            writer.key(key).begin_array();
            for id in ids {
                writer.string(id);
            }
            writer.end_array();
        }
        writer
            .key("amiga_forever_file")
            .string(machine.amiga_forever_file)
            .key("available")
            .boolean(machine.available)
            .key("options");
        match &machine.options {
            Some(options) => write_options(&mut writer, options),
            None => {
                writer.null();
            }
        }
        writer.end_object();
    }
    writer.end_array().end_object();
    writer.finish()
}

/// Writes what can be chosen about a machine as an object.
fn write_options(writer: &mut JsonWriter, options: &PresetOptions) {
    writer.begin_object();
    for (key, sizes) in [
        ("chip_memory", &options.chip_memory),
        ("slow_memory", &options.slow_memory),
    ] {
        writer.key(key).begin_array();
        for &bytes in sizes {
            writer.number(size_as_u64(bytes));
        }
        writer.end_array();
    }
    writer
        .key("default_chip_memory")
        .number(size_as_u64(options.default_chip_memory))
        .key("default_slow_memory")
        .number(size_as_u64(options.default_slow_memory))
        .key("max_drives")
        .number(size_as_u64(options.max_drives))
        .key("video")
        .begin_array();
    for &video in &options.video {
        writer.string(video_name(video));
    }
    writer.end_array().end_object();
}

/// The JSON document for a table of known Kickstart images.
pub fn table_json(entries: &[KnownDescription<'_>]) -> String {
    let mut writer = JsonWriter::new();
    writer.begin_object().key("roms").begin_array();
    for entry in entries {
        write_known(&mut writer, entry);
    }
    writer.end_array().end_object();
    writer.finish()
}

fn write_known(writer: &mut JsonWriter, known: &KnownDescription<'_>) {
    writer
        .begin_object()
        .key("id")
        .string(known.id)
        .key("name")
        .string(known.name)
        .key("version")
        .string(known.version)
        .key("revision")
        .string(known.revision)
        .key("size")
        .number(known.size)
        .key("crc32")
        .string(&crc32_hex(known.crc32))
        .key("sha1")
        .string(&hex(known.sha1))
        .key("machines")
        .begin_array();
    for machine in &known.machines {
        writer.string(machine);
    }
    writer
        .end_array()
        .key("amiga_forever_file")
        .optional_string(known.amiga_forever_file)
        .end_object();
}

/// Bytes as small hexadecimal digits, two per byte.
pub fn hex(bytes: &[u8]) -> String {
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    let mut text = String::with_capacity(bytes.len() * 2);
    for &byte in bytes {
        text.push(char::from(DIGITS[usize::from(byte >> 4)]));
        text.push(char::from(DIGITS[usize::from(byte & 0x0F)]));
    }
    text
}

/// A CRC-32 as eight small hexadecimal digits.
pub fn crc32_hex(crc32: u32) -> String {
    format!("{crc32:08x}")
}

#[cfg(test)]
mod tests {
    use ramona_core::agnus::VideoStandard;

    use super::*;

    const SHA1: [u8; 20] = [
        0x00, 0x01, 0x02, 0x0f, 0x10, 0x7f, 0x80, 0xff, 0xde, 0xad, 0xbe, 0xef, 0x12, 0x34, 0x56,
        0x78, 0x9a, 0xbc, 0xde, 0xf0,
    ];
    const SHA1_HEX: &str = "0001020f107f80ffdeadbeef123456789abcdef0";

    /// A made-up table entry. It describes no real ROM.
    fn example_known() -> KnownDescription<'static> {
        KnownDescription {
            id: "test-1.0",
            name: "Test ROM 1.0 \"quoted\"",
            version: "1.0",
            revision: "1.002",
            size: 262_144,
            crc32: 0x0000_BEEF,
            sha1: &SHA1,
            machines: vec!["a500".to_owned(), "a500plus".to_owned()],
            amiga_forever_file: Some("test-os-100.rom"),
        }
    }

    const EXAMPLE_KNOWN_JSON: &str = concat!(
        r#"{"id":"test-1.0","name":"Test ROM 1.0 \"quoted\"","version":"1.0","#,
        r#""revision":"1.002","size":262144,"crc32":"0000beef","#,
        r#""sha1":"0001020f107f80ffdeadbeef123456789abcdef0","#,
        r#""machines":["a500","a500plus"],"amiga_forever_file":"test-os-100.rom"}"#
    );

    #[test]
    fn hex_has_two_small_digits_per_byte() {
        assert_eq!(hex(&[]), "");
        assert_eq!(hex(&SHA1), SHA1_HEX);
    }

    #[test]
    fn crc32_keeps_leading_zeros() {
        assert_eq!(crc32_hex(0), "00000000");
        assert_eq!(crc32_hex(0x0000_BEEF), "0000beef");
        assert_eq!(crc32_hex(0xC4F0_F55F), "c4f0f55f");
    }

    #[test]
    fn a_known_rom_carries_its_table_entry() {
        let description = RomDescription {
            kind: KindDescription::Known(example_known()),
            size: 262_144,
            crc32: 0x0000_BEEF,
            sha1: &SHA1,
            fault: None,
        };
        assert_eq!(
            rom_json(&description),
            format!(
                r#"{{"kind":"known","size":262144,"crc32":"0000beef","sha1":"{SHA1_HEX}","rom":{EXAMPLE_KNOWN_JSON},"fault":null}}"#
            )
        );
    }

    #[test]
    fn other_kinds_have_no_table_entry() {
        for (kind, name) in [
            (KindDescription::Encoded, "encoded"),
            (KindDescription::Unrecognised, "unrecognised"),
            (KindDescription::NotARom, "not-a-rom"),
            (KindDescription::Other, "other"),
        ] {
            let description = RomDescription {
                kind,
                size: 11,
                crc32: 0x1234_5678,
                sha1: &SHA1,
                fault: None,
            };
            assert_eq!(
                rom_json(&description),
                format!(
                    r#"{{"kind":"{name}","size":11,"crc32":"12345678","sha1":"{SHA1_HEX}","rom":null,"fault":null}}"#
                )
            );
        }
    }

    #[test]
    fn a_rom_without_machines_or_file_name() {
        let mut known = example_known();
        known.machines.clear();
        known.amiga_forever_file = None;
        let text = table_json(&[known]);
        assert!(
            text.ends_with(r#""machines":[],"amiga_forever_file":null}]}"#),
            "{text}"
        );
    }

    #[test]
    fn the_table_is_a_list_of_entries() {
        assert_eq!(table_json(&[]), r#"{"roms":[]}"#);
        assert_eq!(
            table_json(&[example_known(), example_known()]),
            format!(r#"{{"roms":[{EXAMPLE_KNOWN_JSON},{EXAMPLE_KNOWN_JSON}]}}"#)
        );
    }

    #[test]
    fn machine_names() {
        assert_eq!(machine_name(Machine::A500), "a500");
        assert_eq!(machine_name(Machine::A500Plus), "a500plus");
        assert_eq!(machine_name(Machine::A1200), "a1200");
    }

    #[test]
    fn a_fault_is_described() {
        let description = RomDescription {
            kind: KindDescription::Unrecognised,
            size: 524_288,
            crc32: 1,
            sha1: &SHA1,
            fault: Some(FaultDescription {
                kind: "repeated",
                rom_name: "Test ROM",
                copies: Some(2),
                extra_bytes: None,
                description: "Twice.".to_owned(),
            }),
        };
        let text = rom_json(&description);
        assert!(
            text.ends_with(concat!(
                r#""rom":null,"fault":{"kind":"repeated","rom_name":"Test ROM","#,
                r#""copies":2,"extra_bytes":null,"description":"Twice."}}"#
            )),
            "{text}"
        );
    }

    #[test]
    fn machines_are_listed_with_their_roms() {
        let machine = MachineDescription {
            id: "test".to_owned(),
            name: "Test machine",
            kickstart: "1.0",
            preferred: &["rom-a", "rom-b"],
            substitutes: &[],
            optional: &["rom-c"],
            amiga_forever_file: "test.rom",
            available: true,
            options: Some(PresetOptions {
                chip_memory: vec![1024, 2048],
                default_chip_memory: 2048,
                slow_memory: vec![0, 512],
                default_slow_memory: 0,
                video: vec![VideoStandard::Pal, VideoStandard::Ntsc],
                max_drives: 3,
            }),
        };
        assert_eq!(
            machine_list_json("Some/Folder", &[machine]),
            concat!(
                r#"{"amiga_forever_folder":"Some/Folder","rom_sizes":[262144,524288],"machines":[{"id":"test","#,
                r#""name":"Test machine","kickstart":"1.0","preferred":["rom-a","rom-b"],"#,
                r#""substitutes":[],"optional":["rom-c"],"amiga_forever_file":"test.rom","#,
                r#""available":true,"options":{"chip_memory":[1024,2048],"slow_memory":[0,512],"#,
                r#""default_chip_memory":2048,"default_slow_memory":0,"max_drives":3,"#,
                r#""video":["pal","ntsc"]}}]}"#
            )
        );
        assert_eq!(
            machine_list_json("x", &[]),
            r#"{"amiga_forever_folder":"x","rom_sizes":[262144,524288],"machines":[]}"#
        );
    }

    // The tests below go through `ramona-rom` itself. They use made-up data
    // only: no ROM image is part of this repository.

    #[test]
    fn the_built_in_table_is_described_entry_by_entry() {
        let table = ramona_rom::known_roms();
        let text = known_roms_json();
        assert!(text.starts_with(r#"{"roms":["#), "{text}");
        assert!(text.ends_with("]}"), "{text}");
        for rom in table {
            let description = describe_known(rom);
            assert_eq!(description.id, rom.id);
            assert_eq!(description.sha1.len(), 20);
            assert_eq!(description.machines.len(), rom.machines.len());
            assert!(text.contains(&format!(r#""id":"{}""#, rom.id)));
            assert!(text.contains(&format!(r#""sha1":"{}""#, hex(&rom.sha1))));
        }
    }

    #[test]
    fn an_encoded_rom_is_reported_as_encoded() {
        let mut data = b"AMIROMTYPE1".to_vec();
        data.resize(262_144 + 11, 0x5A);
        let text = identify_json(&data);
        assert!(
            text.starts_with(r#"{"kind":"encoded","size":262155,"#),
            "{text}"
        );
        assert!(text.ends_with(r#""rom":null,"fault":null}"#), "{text}");
    }

    #[test]
    fn a_file_of_the_wrong_size_is_not_a_rom() {
        let text = identify_json(&[0x11; 1000]);
        assert!(
            text.starts_with(r#"{"kind":"not-a-rom","size":1000,"#),
            "{text}"
        );
        assert!(text.ends_with(r#""rom":null,"fault":null}"#), "{text}");
    }

    #[test]
    fn every_machine_preset_is_described() {
        let text = machines_json();
        assert!(text.starts_with(r#"{"amiga_forever_folder":""#), "{text}");
        for machine in Machine::ALL {
            let description = describe_machine(machine);
            assert_eq!(description.id, machine_name(machine));
            assert!(!description.preferred.is_empty());
            assert!(text.contains(&format!(r#""id":"{}""#, description.id)));
            // Every image a machine names is an entry of the table.
            for id in description
                .preferred
                .iter()
                .chain(description.substitutes)
                .chain(description.optional)
            {
                assert!(
                    ramona_rom::find_by_id(id).is_some(),
                    "{id} is not in the table"
                );
            }
        }
    }

    /// 256 KB of bytes from a fixed formula: no real ROM has this content.
    fn made_up_image() -> Vec<u8> {
        (0u32..262_144)
            .map(|i| (i.wrapping_mul(2_654_435_761) >> 24) as u8)
            .collect()
    }

    /// A table with one entry, for the made-up image. This is the one place
    /// in this crate that builds a `KnownRom`, so it is the place to adjust
    /// if that type gains a field.
    fn made_up_table() -> &'static [KnownRom] {
        let image = made_up_image();
        Box::leak(Box::new([KnownRom {
            id: "made-up-1.0",
            name: "Made-up ROM 1.0",
            version: "1.0",
            revision: "1.000",
            size: image.len(),
            crc32: ramona_rom::crc32(&image),
            sha1: ramona_rom::sha1(&image),
            machines: &[Machine::A500],
            amiga_forever_file: Some("made-up.rom"),
        }]))
    }

    #[test]
    fn a_known_image_is_reported_with_its_entry() {
        let table = made_up_table();
        let info = ramona_rom::identify_with_table(&made_up_image(), table);
        let description = describe(&info);
        assert_eq!(description.kind.name(), "known");
        assert_eq!(description.fault, None);
        let text = rom_json(&description);
        assert!(
            text.contains(r#""rom":{"id":"made-up-1.0","name":"Made-up ROM 1.0""#),
            "{text}"
        );
        assert!(
            text.contains(r#""machines":["a500"],"amiga_forever_file":"made-up.rom"}"#),
            "{text}"
        );
        assert!(text.ends_with(r#""fault":null}"#), "{text}");
    }

    #[test]
    fn faulty_copies_are_reported_with_their_fault() {
        let table = made_up_table();
        let image = made_up_image();

        let doubled = [image.clone(), image.clone()].concat();
        let info = ramona_rom::identify_with_table(&doubled, table);
        let description = describe(&info);
        assert_eq!(description.kind, KindDescription::Unrecognised);
        let fault = description.fault.expect("a doubled image has a fault");
        assert_eq!(
            (fault.kind, fault.copies, fault.extra_bytes),
            ("repeated", Some(2), None)
        );
        assert_eq!(fault.rom_name, "Made-up ROM 1.0");
        assert!(!fault.description.is_empty());

        let mut swapped = image.clone();
        for pair in swapped.as_chunks_mut::<2>().0 {
            pair.swap(0, 1);
        }
        let info = ramona_rom::identify_with_table(&swapped, table);
        let fault = describe(&info).fault.expect("a swapped image has a fault");
        assert_eq!(
            (fault.kind, fault.copies, fault.extra_bytes),
            ("byte-swapped", None, None)
        );

        let mut too_long = image.clone();
        too_long.extend_from_slice(&[0xEE; 100]);
        let info = ramona_rom::identify_with_table(&too_long, table);
        let fault = describe(&info)
            .fault
            .expect("an over-long image has a fault");
        assert_eq!(
            (fault.kind, fault.copies, fault.extra_bytes),
            ("over-dump", None, Some(100))
        );
        let text = rom_json(&describe(&info));
        assert!(text.contains(r#""fault":{"kind":"over-dump","rom_name":"Made-up ROM 1.0","copies":null,"extra_bytes":100,"#), "{text}");
    }

    #[test]
    fn an_unknown_file_of_rom_size_is_unrecognised() {
        let data = made_up_image();
        let info = ramona_rom::identify(&data);
        let description = describe(&info);
        assert_eq!(description.kind, KindDescription::Unrecognised);
        assert_eq!(description.size, 262_144);
        let text = rom_json(&description);
        assert!(
            text.starts_with(r#"{"kind":"unrecognised","size":262144,"crc32":""#),
            "{text}"
        );
        assert!(text.contains(&format!(r#""sha1":"{}""#, hex(&info.sha1))));
    }
}
