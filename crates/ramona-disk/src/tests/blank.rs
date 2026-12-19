//! Tests of the formatted blank disk: read back with the readers of this
//! crate, and field by field at the byte offsets that the book gives.

use crate::adf::{ADF_SIZE, Adf, BLOCKS, SECTOR_SIZE, TRACKS};
use crate::amigados::{BootBlockKind, FileSystem, disk_info};
use crate::blank::{DiskDate, VolumeNameError, blank_data_disk};
use crate::import::inspect;
use crate::mfm::{decode_track, encode_track};

/// 19 December 2026, 14:35:20.
const DATE: DiskDate = DiskDate::from_unix_seconds(1_797_690_920);

fn long(block: &[u8], offset: usize) -> u32 {
    u32::from_be_bytes(block[offset..offset + 4].try_into().unwrap())
}

fn sum(block: &[u8]) -> u32 {
    (0..block.len())
        .step_by(4)
        .fold(0, |sum, offset| long(block, offset).wrapping_add(sum))
}

#[test]
fn the_reader_knows_the_disk() {
    let disk = blank_data_disk("Savegames", DATE).unwrap();
    assert_eq!(disk.len(), ADF_SIZE);
    let info = disk_info(&disk).expect("standard size");
    assert_eq!(info.boot.kind, BootBlockKind::Dos { flags: 0 });
    assert_eq!(info.boot.file_system(), Some(FileSystem::Ofs));
    assert!(!info.boot.is_bootable());
    assert_eq!(info.volume_name.as_deref(), Some("Savegames"));
    // The import takes it as it takes any disk.
    let report = inspect("save.adf", &disk);
    assert_eq!(report.images.len(), 1);
    assert!(report.skipped.is_empty());
}

#[test]
fn every_field_is_where_the_book_has_it() {
    let disk = blank_data_disk("AB", DATE).unwrap();
    let adf = Adf::new(&disk).unwrap();
    let boot = adf.block(0).unwrap();
    assert_eq!(boot[..4], *b"DOS\0");
    assert_eq!(long(boot, 8), 0x370);

    // The byte numbers of the table in section 6.2.3.
    let root = adf.block(880).unwrap();
    let mut expected = [0u32; 128];
    for (offset, value) in [
        (0, 2),
        (12, 72),
        (20, long(root, 20)),
        (312, long(root, 312)),
        (316, 881),
        (420, 17_884),
        (424, 14 * 60 + 35),
        (428, 20 * 50),
        (432, 0x0241_4200),
        (484, 17_884),
        (488, 14 * 60 + 35),
        (492, 20 * 50),
        (508, 1),
    ] {
        expected[offset / 4] = value;
    }
    for (index, value) in expected.into_iter().enumerate() {
        assert_eq!(long(root, 4 * index), value, "byte {}", 4 * index);
    }
    assert_ne!(long(root, 312), 0, "the bitmap is valid");
    assert_eq!(sum(root), 0);
    assert_eq!(sum(adf.block(881).unwrap()), 0);
    // Everything else is empty.
    for block in (1..BLOCKS).filter(|block| ![880, 881].contains(block)) {
        assert!(adf.block(block).unwrap().iter().all(|&byte| byte == 0));
    }
}

#[test]
fn the_bitmap_has_a_bit_for_every_free_block() {
    let disk = blank_data_disk("Disk", DATE).unwrap();
    let bitmap = &disk[881 * SECTOR_SIZE..882 * SECTOR_SIZE];
    // "The lowest bit of the second longword represents the second block."
    let free = |block: usize| {
        let bit = block - 2;
        long(bitmap, 4 + bit / 32 * 4) >> (bit % 32) & 1 != 0
    };
    for block in 2..BLOCKS {
        assert_eq!(free(block), block != 880 && block != 881, "block {block}");
    }
    // Nothing behind the last block, and nothing that is not counted.
    let bits: u32 = (4..SECTOR_SIZE)
        .step_by(4)
        .map(|offset| long(bitmap, offset).count_ones())
        .sum();
    assert_eq!(bits as usize, BLOCKS - 4);
}

#[test]
fn names() {
    let name_of = |name: &str| {
        let disk = blank_data_disk(name, DATE).unwrap();
        disk_info(&disk).unwrap().volume_name.unwrap()
    };
    let longest = "123456789 123456789 123456789 ";
    assert_eq!(longest.len(), 30);
    for name in ["A", "Save Disk", "Größe", "caf\u{e9} \u{ff}", longest] {
        assert_eq!(name_of(name), name);
    }
    // The longest name ends before the creation date.
    let disk = blank_data_disk(longest, DATE).unwrap();
    assert_eq!(long(&disk[880 * SECTOR_SIZE..], 484), DATE.days());

    let error = |name: &str| blank_data_disk(name, DATE).unwrap_err();
    assert_eq!(error(""), VolumeNameError::Empty);
    assert_eq!(
        error(&format!("{longest}1")),
        VolumeNameError::TooLong { length: 31 }
    );
    for character in [
        ':', '/', '#', '?', '\0', '\n', '\u{7f}', '\u{85}', '\u{100}', '€',
    ] {
        assert_eq!(
            error(&format!("a{character}b")),
            VolumeNameError::Character(character)
        );
    }
    assert!(error("a:b").to_string().contains("':'"));
}

#[test]
fn dates() {
    let parts = |date: DiskDate| (date.days(), date.minutes(), date.ticks());
    assert_eq!(parts(DiskDate::default()), (0, 0, 0));
    assert_eq!(parts(DiskDate::from_amiga_seconds(86_399)), (0, 1439, 2950));
    assert_eq!(parts(DiskDate::from_amiga_seconds(86_400)), (1, 0, 0));
    // 1 January 1978 is 252,460,800 in Unix time.
    assert_eq!(parts(DiskDate::from_unix_seconds(252_460_800)), (0, 0, 0));
    assert_eq!(parts(DiskDate::from_unix_seconds(252_460_861)), (0, 1, 50));
    assert_eq!(parts(DATE), (17_884, 875, 1000));
    // Times that do not fit.
    for early in [252_460_799, 0, -1, i64::MIN] {
        assert_eq!(DiskDate::from_unix_seconds(early), DiskDate::default());
    }
    assert_eq!(
        DiskDate::from_unix_seconds(i64::MAX),
        DiskDate::from_amiga_seconds(u32::MAX)
    );
}

#[test]
fn the_disk_survives_the_drive() {
    let disk = blank_data_disk("Savegames", DATE).unwrap();
    let adf = Adf::new(&disk).unwrap();
    for track in 0..TRACKS {
        let data = adf.track(track).unwrap();
        let cells = encode_track(data.try_into().unwrap(), track as u8);
        let decoded = decode_track(&cells).unwrap();
        assert!(decoded.track_data(track as u8).unwrap()[..] == *data);
    }
}
