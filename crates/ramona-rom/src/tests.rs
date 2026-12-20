//! Tests of the table and of identification.
//!
//! No real ROM is used. Where a test needs a file to be recognised, it makes
//! up images from a pseudo-random generator and builds a table from their
//! checksums.

use std::sync::LazyLock;

use super::*;

/// The ROM guide. The table has to stay in step with it (requirement ROM-9).
const ROM_GUIDE: &str = include_str!("../../../docs/rom-guide.md");

/// A small deterministic pseudo-random generator (xorshift, 64 bits of state),
/// so that the made-up images are the same in every run.
struct Random(u64);

impl Random {
    fn new(seed: u64) -> Self {
        Random(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1)
    }

    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    fn bytes(&mut self, len: usize) -> Vec<u8> {
        (0..len).map(|_| (self.next() >> 32) as u8).collect()
    }
}

/// A made-up image: `len` pseudo-random bytes that depend on `seed`.
fn synthetic_image(seed: u64, len: usize) -> Vec<u8> {
    Random::new(seed).bytes(len)
}

const SMALL_SEED: u64 = 1;
const LARGE_SEED: u64 = 2;
const OTHER_SEED: u64 = 3;

/// A table of three made-up images: a 256 KB one and a 512 KB one for
/// machines of Ramona, and a 512 KB one for no machine.
static SYNTHETIC_TABLE: LazyLock<Vec<KnownRom>> = LazyLock::new(|| {
    let entry = |id, name, seed, size, machines| {
        let image = synthetic_image(seed, size);
        KnownRom {
            id,
            name,
            version: "9.9",
            revision: "99.009",
            size,
            crc32: crc32(&image),
            sha1: sha1(&image),
            machines,
            amiga_forever_file: None,
        }
    };
    const A500: &[Machine] = &[Machine::A500];
    const A1200: &[Machine] = &[Machine::A1200];
    vec![
        entry(
            "test-small",
            "Test ROM, small",
            SMALL_SEED,
            ROM_SIZE_256K,
            A500,
        ),
        entry(
            "test-large",
            "Test ROM, large",
            LARGE_SEED,
            ROM_SIZE_512K,
            A1200,
        ),
        entry(
            "test-other",
            "Test ROM for another machine",
            OTHER_SEED,
            ROM_SIZE_512K,
            &[],
        ),
    ]
});

fn identify_synthetic(data: &[u8]) -> RomInfo {
    identify_with_table(data, &SYNTHETIC_TABLE)
}

fn swap_pairs(data: &[u8]) -> Vec<u8> {
    let mut swapped = data.to_vec();
    for pair in swapped.as_chunks_mut::<2>().0 {
        pair.swap(0, 1);
    }
    swapped
}

// ---------------------------------------------------------------------------
// The built-in table
// ---------------------------------------------------------------------------

#[test]
fn table_identifiers_and_checksums_are_unique() {
    let table = known_roms();
    assert!(!table.is_empty());
    for (i, rom) in table.iter().enumerate() {
        for other in &table[i + 1..] {
            assert_ne!(rom.id, other.id);
            assert_ne!(rom.sha1, other.sha1, "{} and {}", rom.id, other.id);
            assert_ne!(rom.crc32, other.crc32, "{} and {}", rom.id, other.id);
            assert_ne!(rom.name, other.name, "{} and {}", rom.id, other.id);
        }
    }
}

#[test]
fn table_entries_are_well_formed() {
    for rom in known_roms() {
        assert!(
            rom.size == ROM_SIZE_256K || rom.size == ROM_SIZE_512K,
            "{} has the size {}",
            rom.id,
            rom.size
        );
        // Identifiers are plain lower-case text, safe to store anywhere.
        assert!(rom.id.starts_with("kick-"), "{}", rom.id);
        assert!(
            rom.id
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '.' || c == '-'),
            "{}",
            rom.id
        );
        // The identifier and the name carry the version and the revision.
        assert!(
            rom.id.starts_with(&format!("kick-{}-", rom.version)),
            "{}",
            rom.id
        );
        assert!(
            rom.name.starts_with(&format!("Kickstart {} ", rom.version)),
            "{}",
            rom.name
        );
        if rom.revision.is_empty() {
            assert!(!rom.name.contains('('), "{}", rom.name);
        } else {
            assert!(rom.id.contains(rom.revision), "{}", rom.id);
            assert!(
                rom.name.contains(&format!("({})", rom.short_revision())),
                "{} lacks ({})",
                rom.name,
                rom.short_revision()
            );
            let (major, minor) = rom.revision.split_once('.').expect("major.minor");
            assert!(major.len() == 2 && minor.len() == 3, "{}", rom.revision);
            assert!(rom.revision.chars().all(|c| c.is_ascii_digit() || c == '.'));
        }
        // Checksums survive the trip to text and back.
        assert_eq!(parse_sha1_hex(&rom.sha1_hex()), Some(rom.sha1));
        assert_eq!(parse_crc32_hex(&rom.crc32_hex()), Some(rom.crc32));
        assert_eq!(find_by_id(rom.id), Some(rom));
        assert_eq!(find_by_sha1(&rom.sha1), Some(rom));
        // A file name from Amiga Forever follows its naming pattern.
        if let Some(file) = rom.amiga_forever_file {
            assert!(
                file.starts_with("amiga-os-") && file.ends_with(".rom"),
                "{file}"
            );
            assert!(!rom.machines.is_empty());
        }
        // Each name of a usable ROM ends with, or names, its machine.
        for machine in rom.machines {
            assert!(rom.name.contains(machine.name()), "{}", rom.name);
        }
    }
}

/// The table "Checking your files" of the ROM guide, copied by hand: version,
/// revision, size, CRC-32 and SHA-1.
const GUIDE_CHECKSUMS: [(&str, &str, usize, &str, &str); 6] = [
    (
        "1.2",
        "33.180",
        262_144,
        "A6CE1636",
        "11f9e62cf299f72184835b7b2a70a16333fc0d88",
    ),
    (
        "1.3",
        "34.005",
        262_144,
        "C4F0F55F",
        "891e9a547772fe0c6c19b610baf8bc4ea7fcb785",
    ),
    (
        "1.3",
        "34.005",
        262_144,
        "E0F37258",
        "c39bd9094d4e5f4e28c1411f3086950406062e87",
    ),
    (
        "2.04",
        "37.175",
        524_288,
        "C3BDB240",
        "c5839f5cb98a7a8947065c3ed2f14f5f42e334a1",
    ),
    (
        "3.0",
        "39.106",
        524_288,
        "6C9B07D2",
        "70033828182fffc7ed106e5373a8b89dda76faa5",
    ),
    (
        "3.1",
        "40.068",
        524_288,
        "1483A091",
        "e21545723fe8374e91342617604f1b3d703094f1",
    ),
];

#[test]
fn the_six_images_of_the_guide_are_in_the_table() {
    for (version, revision, size, crc, digest) in GUIDE_CHECKSUMS {
        let digest_bytes = parse_sha1_hex(digest).expect("a digest");
        let rom = find_by_sha1(&digest_bytes).unwrap_or_else(|| panic!("{crc} is missing"));
        assert_eq!(rom.version, version);
        assert_eq!(rom.revision, revision);
        assert_eq!(rom.size, size);
        assert_eq!(rom.crc32_hex(), crc);
        assert_eq!(rom.sha1_hex(), digest);
        assert!(!rom.is_for_another_machine(), "{}", rom.id);
    }
    // These six, and no others, serve a machine.
    let usable = known_roms().iter().filter(|rom| !rom.machines.is_empty());
    assert_eq!(usable.count(), GUIDE_CHECKSUMS.len());
}

#[test]
fn the_plain_names_of_the_guide_images() {
    let name = |id| find_by_id(id).expect("in the table").name;
    assert_eq!(
        name("kick-1.3-34.005-a500"),
        "Kickstart 1.3 (34.5) for Amiga 500"
    );
    assert_eq!(
        name("kick-1.3-34.005-a500-corrected"),
        "Kickstart 1.3 (34.5) for Amiga 500, corrected image"
    );
    assert_eq!(
        name("kick-1.2-33.180-a500"),
        "Kickstart 1.2 (33.180) for Amiga 500"
    );
    assert_eq!(
        name("kick-2.04-37.175-a500plus"),
        "Kickstart 2.04 (37.175) for Amiga 500 Plus"
    );
    assert_eq!(
        name("kick-3.0-39.106-a1200"),
        "Kickstart 3.0 (39.106) for Amiga 1200"
    );
    assert_eq!(
        name("kick-3.1-40.068-a1200"),
        "Kickstart 3.1 (40.68) for Amiga 1200"
    );
}

/// The cells of the table rows of one section of the ROM guide.
fn guide_table_rows(heading: &str) -> Vec<Vec<String>> {
    let start = ROM_GUIDE
        .find(&format!("\n## {heading}\n"))
        .unwrap_or_else(|| panic!("the guide has no section \"{heading}\""));
    let section = &ROM_GUIDE[start + 4..];
    let section = &section[..section.find("\n## ").unwrap_or(section.len())];
    section
        .lines()
        .filter(|line| line.starts_with('|') && !line.starts_with("|---"))
        .skip(1) // the header row
        .map(|line| {
            line.trim_matches('|')
                .split('|')
                .map(|cell| cell.trim().replace(['`', '*'], ""))
                .collect()
        })
        .collect()
}

/// Reads the guide itself, so that a change to its checksum table that is not
/// made here as well is noticed.
#[test]
fn the_guide_and_the_table_agree_on_checksums() {
    let rows = guide_table_rows("Checking your files");
    assert_eq!(rows.len(), GUIDE_CHECKSUMS.len());
    for row in rows {
        let [_, revision, size, crc, digest] = row.as_slice() else {
            panic!("unexpected row {row:?}");
        };
        let digest = parse_sha1_hex(digest).unwrap_or_else(|| panic!("bad SHA-1 in {row:?}"));
        let rom = find_by_sha1(&digest).unwrap_or_else(|| panic!("{crc} is not in the table"));
        assert_eq!(&rom.crc32_hex(), crc);
        assert_eq!(rom.revision, revision);
        assert_eq!(rom.size.to_string(), size.replace(',', ""));
        assert!(!rom.machines.is_empty());
    }
}

#[test]
fn the_guide_and_the_table_agree_on_machines_and_files() {
    let rows = guide_table_rows("Which ROM goes with which machine");
    assert_eq!(rows.len(), 5);
    for row in rows {
        let [machine, version, revision, file, _role] = row.as_slice() else {
            panic!("unexpected row {row:?}");
        };
        let machine = Machine::ALL
            .into_iter()
            .find(|candidate| candidate.name() == machine)
            .unwrap_or_else(|| panic!("unknown machine in {row:?}"));
        let matching: Vec<_> = known_roms()
            .iter()
            .filter(|rom| {
                rom.serves(machine)
                    && rom.version == version
                    && rom.revision == revision
                    && rom.amiga_forever_file == Some(file.as_str())
            })
            .collect();
        // Kickstart 1.3 has two accepted images; every other row has one.
        let expected = if version == "1.3" { 2 } else { 1 };
        assert_eq!(matching.len(), expected, "{row:?}");
    }
}

#[test]
fn roms_for_other_machines() {
    let other: Vec<_> = known_roms()
        .iter()
        .filter(|rom| rom.is_for_another_machine())
        .collect();
    assert!(!other.is_empty());
    for rom in &other {
        assert_eq!(rom.amiga_forever_file, None, "{}", rom.id);
        for machine in Machine::ALL {
            assert!(!rom.serves(machine));
            assert_eq!(machine_roms(machine).role_of(rom.id), None);
        }
    }
    // A few of them by name, as checks on the spelling of the short revision.
    let name = |id| find_by_id(id).expect("in the table").name;
    assert_eq!(
        name("kick-3.1-40.063-a600"),
        "Kickstart 3.1 (40.63) for Amiga 500, 600 and 2000"
    );
    assert_eq!(
        name("kick-3.1-40.068-a4000"),
        "Kickstart 3.1 (40.68) for Amiga 4000"
    );
    assert_eq!(
        name("kick-3.1-40.070-a4000t"),
        "Kickstart 3.1 (40.70) for Amiga 4000T"
    );
    assert_eq!(
        name("kick-2.05-37.350-a600hd"),
        "Kickstart 2.05 (37.350) for Amiga 600HD"
    );
    assert_eq!(name("kick-1.0-a1000"), "Kickstart 1.0 for Amiga 1000");
}

#[test]
fn short_revisions() {
    let with = |revision| KnownRom {
        id: "",
        name: "",
        version: "",
        revision,
        size: 0,
        crc32: 0,
        sha1: [0; 20],
        machines: &[],
        amiga_forever_file: None,
    };
    assert_eq!(with("34.005").short_revision(), "34.5");
    assert_eq!(with("40.068").short_revision(), "40.68");
    assert_eq!(with("40.070").short_revision(), "40.70");
    assert_eq!(with("33.180").short_revision(), "33.180");
    assert_eq!(with("36.000").short_revision(), "36.0");
    assert_eq!(with("").short_revision(), "");
    assert_eq!(with("30").short_revision(), "30");
}

#[test]
fn machines() {
    assert_eq!(Machine::A500.name(), "Amiga 500");
    assert_eq!(Machine::A500Plus.name(), "Amiga 500 Plus");
    assert_eq!(Machine::A1200.name(), "Amiga 1200");
    for machine in Machine::ALL {
        assert_eq!(Machine::from_id(machine.id()), Some(machine));
    }
    assert_eq!(Machine::from_id("a600"), None);
    assert_eq!(Machine::from_id("A500"), None);
}

// ---------------------------------------------------------------------------
// Identification with the built-in table, on made-up data
// ---------------------------------------------------------------------------

#[test]
fn random_data_of_rom_size_is_unrecognised() {
    for (seed, size) in [(10, ROM_SIZE_256K), (11, ROM_SIZE_512K)] {
        let data = synthetic_image(seed, size);
        let info = identify(&data);
        assert_eq!(info.kind, RomKind::Unrecognised);
        assert_eq!(info.fault, None);
        assert_eq!(info.size, size);
        assert_eq!(info.sha1, sha1(&data));
        assert_eq!(info.crc32, crc32(&data));
        assert_eq!(info.known(), None);
        assert!(!info.is_usable());
        assert_eq!(info.summary(), "Unrecognised ROM");
        assert_eq!(info.sha1_hex().len(), 40);
        assert_eq!(info.crc32_hex().len(), 8);
    }
}

/// Files of any size and with changed beginnings: nothing panics, the facts
/// about the file are right, and made-up bytes are never taken for a known
/// ROM.
#[test]
fn made_up_files_of_every_kind_are_examined_without_a_panic() {
    let mut random = Random::new(0x51AB);
    let beginnings: [&[u8]; 5] = [
        b"",
        ENCODED_ROM_SIGNATURE,
        &[0x11, 0x11, 0x4E, 0xF9],
        &[0x11, 0x14, 0x4E, 0xF9],
        &[0x11, 0x11, 0xF9, 0x4E],
    ];
    for round in 0..400usize {
        let len = match round % 4 {
            0 => (random.next() % 64) as usize,
            1 => (random.next() % 70_000) as usize,
            2 => ROM_SIZE_256K,
            _ => ROM_SIZE_256K - 2 + (random.next() % 5) as usize,
        };
        let mut data = random.bytes(len);
        let beginning = beginnings[(random.next() % 5) as usize];
        let kept = beginning.len().min(len);
        data[..kept].copy_from_slice(&beginning[..kept]);
        if random.next().is_multiple_of(3) && len > 0 {
            let at = (random.next() % len as u64) as usize;
            data[at..].fill(random.next() as u8);
        }
        let info = identify(&data);
        assert_eq!((info.size, info.known()), (len, None), "round {round}");
        assert_eq!(info.crc32, crc32(&data));
        if len != ROM_SIZE_256K {
            assert!(!info.is_usable(), "round {round}");
        }
        let encoded = data.starts_with(ENCODED_ROM_SIGNATURE);
        assert_eq!(info.kind == RomKind::Encoded, encoded, "round {round}");
    }
}

#[test]
fn other_sizes_are_not_roms() {
    let sizes = [
        0,
        1,
        11,
        8_192, // the size of the Amiga 1000 boot ROM, which is not a Kickstart
        65_536,
        131_072,
        ROM_SIZE_256K - 1,
        ROM_SIZE_256K + 1,
        ROM_SIZE_512K - 2,
        ROM_SIZE_512K + 2,
        901_120, // a floppy disk image
        1_048_576,
    ];
    for size in sizes {
        let data = synthetic_image(20 + size as u64, size);
        let info = identify(&data);
        assert_eq!(info.kind, RomKind::NotARom, "size {size}");
        assert_eq!(info.fault, None);
        assert_eq!(info.size, size);
        assert_eq!(info.summary(), "Not a ROM");
    }
}

#[test]
fn empty_file() {
    let info = identify(&[]);
    assert_eq!(info.kind, RomKind::NotARom);
    assert_eq!(info.size, 0);
    assert_eq!(info.crc32, 0);
    assert_eq!(info.sha1_hex(), "da39a3ee5e6b4b0d3255bfef95601890afd80709");
}

#[test]
fn blank_files_are_not_roms() {
    for value in [0x00, 0xFF, 0x4E] {
        for size in [ROM_SIZE_256K, ROM_SIZE_512K] {
            let info = identify(&vec![value; size]);
            assert_eq!(info.kind, RomKind::NotARom, "{size} bytes of {value:#04x}");
        }
    }
    // One byte that differs is enough for the file to count as content.
    let mut data = vec![0xFF; ROM_SIZE_256K];
    data[ROM_SIZE_256K - 1] = 0xFE;
    assert_eq!(identify(&data).kind, RomKind::Unrecognised);
}

#[test]
fn encoded_roms_are_told_apart_by_their_first_bytes() {
    // The size of an encoded file is not known here, so several are tried.
    for size in [
        11,
        12,
        4_096,
        ROM_SIZE_256K,
        ROM_SIZE_256K + 11,
        ROM_SIZE_512K + 11,
    ] {
        let mut data = synthetic_image(30, size);
        data[..11].copy_from_slice(b"AMIROMTYPE1");
        let info = identify(&data);
        assert_eq!(info.kind, RomKind::Encoded, "size {size}");
        assert_eq!(info.fault, None);
        assert_eq!(info.summary(), "Encoded ROM");
        assert!(!info.is_usable());
    }
    // The whole signature is needed, in capitals, at the very start.
    for start in [
        &b"AMIROMTYPE"[..],
        b"AMIROMTYPE2",
        b"amiromtype1",
        b" AMIROMTYPE1",
    ] {
        let mut data = synthetic_image(31, ROM_SIZE_256K);
        data[..start.len()].copy_from_slice(start);
        assert_eq!(identify(&data).kind, RomKind::Unrecognised, "{start:?}");
    }
    assert_eq!(identify(b"AMIROMTYPE").kind, RomKind::NotARom);
}

#[test]
fn file_names_play_no_part() {
    // `identify` does not even take a name: the same bytes always give the
    // same answer.
    let data = synthetic_image(40, ROM_SIZE_512K);
    assert_eq!(identify(&data), identify(&data));
}

// ---------------------------------------------------------------------------
// Identification with a made-up table
// ---------------------------------------------------------------------------

#[test]
fn known_images_are_recognised() {
    let small = synthetic_image(SMALL_SEED, ROM_SIZE_256K);
    let info = identify_synthetic(&small);
    assert_eq!(info.kind, RomKind::Known(&SYNTHETIC_TABLE[0]));
    assert_eq!(info.fault, None);
    assert_eq!(info.known().map(|rom| rom.id), Some("test-small"));
    assert!(info.is_usable());
    assert_eq!(info.summary(), "Test ROM, small");
    assert_eq!(info.crc32, SYNTHETIC_TABLE[0].crc32);
    assert_eq!(info.sha1, SYNTHETIC_TABLE[0].sha1);

    let large = synthetic_image(LARGE_SEED, ROM_SIZE_512K);
    assert_eq!(
        identify_synthetic(&large).kind,
        RomKind::Known(&SYNTHETIC_TABLE[1])
    );

    // The built-in table does not know the made-up images.
    assert_eq!(identify(&small).kind, RomKind::Unrecognised);
    assert_eq!(identify(&large).kind, RomKind::Unrecognised);
}

#[test]
fn a_rom_for_another_machine_is_known_but_not_usable() {
    let other = synthetic_image(OTHER_SEED, ROM_SIZE_512K);
    let info = identify_synthetic(&other);
    assert_eq!(info.kind, RomKind::Known(&SYNTHETIC_TABLE[2]));
    assert!(!info.is_usable());
    assert_eq!(
        info.summary(),
        "ROM for another machine: Test ROM for another machine"
    );
}

#[test]
fn one_changed_bit_makes_an_image_unrecognised() {
    let mut data = synthetic_image(SMALL_SEED, ROM_SIZE_256K);
    data[100_000] ^= 0x10;
    let info = identify_synthetic(&data);
    assert_eq!(info.kind, RomKind::Unrecognised);
    assert_eq!(info.fault, None);
}

#[test]
fn swapped_bytes_are_diagnosed() {
    for (seed, size, index) in [
        (SMALL_SEED, ROM_SIZE_256K, 0),
        (LARGE_SEED, ROM_SIZE_512K, 1),
    ] {
        let swapped = swap_pairs(&synthetic_image(seed, size));
        let info = identify_synthetic(&swapped);
        assert_eq!(info.kind, RomKind::Unrecognised);
        let fault = info.fault.expect("a fault");
        assert_eq!(fault, RomFault::ByteSwapped(&SYNTHETIC_TABLE[index]));
        assert_eq!(fault.rom().id, SYNTHETIC_TABLE[index].id);
        assert!(fault.describe().contains("swapped"));
        assert!(!info.is_usable());
        assert_eq!(info.summary(), "Unrecognised ROM");
        // The checksums reported are those of the file as it is.
        assert_eq!(info.sha1, sha1(&swapped));
    }
}

#[test]
fn a_doubled_image_is_diagnosed() {
    // A 256 KB image doubled to 512 KB.
    let small = synthetic_image(SMALL_SEED, ROM_SIZE_256K);
    let doubled = [small.as_slice(), small.as_slice()].concat();
    assert_eq!(doubled.len(), ROM_SIZE_512K);
    let info = identify_synthetic(&doubled);
    assert_eq!(info.kind, RomKind::Unrecognised);
    assert_eq!(
        info.fault,
        Some(RomFault::Repeated {
            rom: &SYNTHETIC_TABLE[0],
            copies: 2
        })
    );
    assert!(
        info.fault
            .expect("a fault")
            .describe()
            .contains("repeated 2 times")
    );

    // A 512 KB image written twice, and a 256 KB image written four times:
    // both are 1 MB files, which would otherwise not be ROMs at all.
    let large = synthetic_image(LARGE_SEED, ROM_SIZE_512K);
    let twice = [large.as_slice(), large.as_slice()].concat();
    let info = identify_synthetic(&twice);
    assert_eq!(info.kind, RomKind::Unrecognised);
    assert_eq!(
        info.fault,
        Some(RomFault::Repeated {
            rom: &SYNTHETIC_TABLE[1],
            copies: 2
        })
    );
    let four_times = small.repeat(4);
    assert_eq!(
        identify_synthetic(&four_times).fault,
        Some(RomFault::Repeated {
            rom: &SYNTHETIC_TABLE[0],
            copies: 4
        })
    );
}

#[test]
fn an_over_dump_is_diagnosed() {
    let small = synthetic_image(SMALL_SEED, ROM_SIZE_256K);
    let large = synthetic_image(LARGE_SEED, ROM_SIZE_512K);

    // A known image followed by other data.
    for extra in [1, 2, 1_024, ROM_SIZE_256K, ROM_SIZE_512K] {
        let mut data = small.clone();
        data.extend(synthetic_image(50, extra));
        let info = identify_synthetic(&data);
        assert_eq!(info.kind, RomKind::Unrecognised, "{extra} extra bytes");
        assert_eq!(
            info.fault,
            Some(RomFault::OverDump {
                rom: &SYNTHETIC_TABLE[0],
                extra_bytes: extra
            })
        );
    }
    let mut data = large.clone();
    data.extend_from_slice(&[0xFF; 4_096]);
    let info = identify_synthetic(&data);
    assert_eq!(
        info.fault,
        Some(RomFault::OverDump {
            rom: &SYNTHETIC_TABLE[1],
            extra_bytes: 4_096
        })
    );
    assert!(
        info.fault
            .expect("a fault")
            .describe()
            .contains("4096 bytes too long")
    );

    // A copy that is cut short in its last repetition is an over-dump too.
    let mut data = small.repeat(2);
    data.truncate(ROM_SIZE_512K - 1);
    assert_eq!(
        identify_synthetic(&data).fault,
        Some(RomFault::OverDump {
            rom: &SYNTHETIC_TABLE[0],
            extra_bytes: ROM_SIZE_256K - 1
        })
    );
}

#[test]
fn a_truncated_image_is_not_a_rom() {
    let mut data = synthetic_image(LARGE_SEED, ROM_SIZE_512K);
    data.truncate(ROM_SIZE_512K - 512);
    let info = identify_synthetic(&data);
    assert_eq!(info.kind, RomKind::NotARom);
    assert_eq!(info.fault, None);
    // Half of a 512 KB image has the size of a ROM, so it is unrecognised.
    data.truncate(ROM_SIZE_256K);
    assert_eq!(identify_synthetic(&data).kind, RomKind::Unrecognised);
}

#[test]
fn an_encoded_file_is_never_examined_further() {
    // Even if what follows the signature were a known image, the answer is
    // "encoded" and nothing else.
    let mut data = b"AMIROMTYPE1".to_vec();
    data.extend(synthetic_image(SMALL_SEED, ROM_SIZE_256K));
    let info = identify_synthetic(&data);
    assert_eq!(info.kind, RomKind::Encoded);
    assert_eq!(info.fault, None);
}

#[test]
fn swapping_helper_matches_a_plain_swap() {
    for len in [0, 1, 2, 3, 255, 256, 257, 1_000] {
        let data = synthetic_image(60, len);
        assert_eq!(
            sha1_of_swapped_pairs(&data),
            sha1(&swap_pairs(&data)),
            "length {len}"
        );
    }
}
