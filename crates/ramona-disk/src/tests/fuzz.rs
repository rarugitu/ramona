//! Fuzz-style tests: valid files are changed at random, thousands of times,
//! and every reader is run on the result.
//!
//! A deterministic pseudo-random generator drives the changes, so a failure
//! can be repeated. The tests pass when nothing panics and every result
//! keeps within its limits; what the readers make of the damaged files is
//! not prescribed, except that data which passes a checksum is right.
//!
//! The number of rounds is chosen so that the tests stay quick. For a longer
//! run, set `RAMONA_FUZZ_SCALE` to a factor, for example:
//!
//! ```text
//! RAMONA_FUZZ_SCALE=50 cargo test -p ramona-disk --release fuzz
//! ```

use super::vectors::{
    DEFLATE_DYNAMIC, DEFLATE_FIXED, DEFLATE_HUFFMAN_ONLY, DEFLATE_STORED, GZIP_NAMED, GZIP_PLAIN,
    ZIP_SMALL, text_long,
};
use crate::adf::{ADF_SIZE, SECTOR_SIZE};
use crate::amigados::{BOOT_BLOCK_SIZE, ROOT_BLOCK, disk_info};
use crate::crc32::crc32;
use crate::gzip::gunzip;
use crate::inflate::{inflate, inflate_prefix};
use crate::testutil::{
    GzipOptions, Random, ZipFile, deflate_dynamic, deflate_fixed, dos_disk, gzip, gzip_member, zip,
    zip_with_comment,
};
use crate::zip::ZipArchive;
use crate::{Limits, inspect_with_limits};

/// Numbers that tend to upset parsers when they turn up in a size field.
const INTERESTING: [u32; 10] = [
    0,
    1,
    0x7F,
    0xFF,
    0x7FFF,
    0xFFFF,
    0x0001_0000,
    ADF_SIZE as u32,
    0x7FFF_FFFF,
    0xFFFF_FFFF,
];

/// Changes `data` in one random way.
fn mutate(random: &mut Random, data: &mut Vec<u8>) {
    if data.is_empty() {
        data.push(random.byte());
        return;
    }
    let len = data.len();
    let position = random.below(len);
    match random.below(11) {
        0 => data[position] ^= 1 << random.below(8),
        1 => data[position] = random.byte(),
        2 => data[position] = if random.below(2) == 0 { 0x00 } else { 0xFF },
        3 => data.truncate(position),
        4 => {
            let end = (position + 1 + random.below(16)).min(len);
            data.drain(position..end);
        }
        5 => {
            let count = 1 + random.below(16);
            let extra = random.bytes(count);
            data.splice(position..position, extra);
        }
        6 => {
            let end = (position + 1 + random.below(64)).min(len);
            let copy = data[position..end].to_vec();
            data.splice(position..position, copy);
        }
        7 => {
            let value = INTERESTING[random.below(INTERESTING.len())] as u16;
            for (slot, byte) in data[position..].iter_mut().zip(value.to_le_bytes()) {
                *slot = byte;
            }
        }
        8 => {
            let value = INTERESTING[random.below(INTERESTING.len())];
            for (slot, byte) in data[position..].iter_mut().zip(value.to_le_bytes()) {
                *slot = byte;
            }
        }
        9 => {
            let other = random.below(len);
            data.swap(position, other);
        }
        _ => {
            // Move a piece of the file somewhere else.
            let end = (position + 1 + random.below(32)).min(len);
            let piece: Vec<u8> = data.drain(position..end).collect();
            let target = random.below(data.len() + 1);
            data.splice(target..target, piece);
        }
    }
}

/// Runs every reader on `data` and checks what can be checked.
fn exercise(name: &str, data: &[u8], limits: &Limits) {
    let report = inspect_with_limits(name, data, limits);
    let mut total = 0;
    for image in &report.images {
        assert_eq!(image.data.len(), ADF_SIZE);
        total += image.data.len();
        let _ = disk_info(&image.data);
    }
    assert!(total <= limits.max_total_size);
    assert!(report.images.len() + report.skipped.len() <= limits.max_archive_entries.max(1));
    for item in &report.skipped {
        // Every reason can be put into words.
        assert!(!item.reason.to_string().is_empty());
    }

    let limit = limits.max_image_size;
    if let Ok(unpacked) = gunzip(data, limit) {
        assert!(unpacked.data.len() <= limit);
        assert!(unpacked.members >= 1);
        assert!(unpacked.trailing_bytes <= data.len());
    }
    if let Ok(archive) = ZipArchive::open(data, limits.max_archive_entries) {
        assert!(archive.entries().len() <= limits.max_archive_entries);
        for entry in archive.entries() {
            if let Ok(contents) = archive.read(entry, limit) {
                assert!(contents.len() <= limit);
                assert_eq!(contents.len(), entry.uncompressed_size as usize);
                assert_eq!(crc32(&contents), entry.crc32);
            }
            if let Ok(prefix) = archive.read_prefix(entry, 8) {
                assert!(prefix.len() <= 8);
            }
        }
    }
    if let Ok(inflated) = inflate(data, limit) {
        assert!(inflated.data.len() <= limit);
        assert!(inflated.consumed <= data.len());
    }
    if let Ok(prefix) = inflate_prefix(data, 8) {
        assert!(prefix.len() <= 8);
    }
    assert!(disk_info(data).is_none() || data.len() == ADF_SIZE);
}

/// The factor by which the number of rounds is multiplied: 1 unless the
/// environment variable `RAMONA_FUZZ_SCALE` says otherwise.
fn scale() -> usize {
    std::env::var("RAMONA_FUZZ_SCALE")
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(1)
}

/// Changes each seed file `rounds` times, one to three changes at a time,
/// and runs the readers on every result.
fn fuzz(seeds: &[(&str, Vec<u8>)], rounds: usize, limits: &Limits, random: &mut Random) {
    let rounds = rounds * scale();
    for (name, seed) in seeds {
        // The unchanged file first: it must not trip any check either.
        exercise(name, seed, limits);
        for _ in 0..rounds {
            let mut data = seed.clone();
            for _ in 0..1 + random.below(3) {
                mutate(random, &mut data);
            }
            exercise(name, &data, limits);
        }
    }
}

#[test]
fn small_files_changed_at_random() {
    let text = text_long();
    let mut with_descriptor = ZipFile::deflated("dir/b.txt", &text);
    with_descriptor.data_descriptor = true;
    let mut with_extra = ZipFile::stored("c.bin", &Random::new(1).bytes(300));
    with_extra.local_extra = vec![1, 0, 2, 0, 9, 9];
    let built_zip = zip_with_comment(
        &[
            ZipFile::stored("a.txt", b"stored text"),
            ZipFile::folder("dir/"),
            with_descriptor,
            with_extra,
            ZipFile::stored("nested.adz", &gzip(b"not a disk")),
            ZipFile::deflated("d.dms", b"DMS! pretend"),
        ],
        b"comment",
    );
    let options = GzipOptions {
        extra: Some(b"\x01\x02\x02\x00ab"),
        name: Some(b"name.adf"),
        comment: Some(b"comment"),
        header_crc: true,
    };
    let built_gzip = gzip_member(&deflate_dynamic(&text), &text, &options);
    let two_members = [gzip(b"first"), gzip(&text)].concat();

    let seeds = [
        ("small.zip", ZIP_SMALL.to_vec()),
        ("built.zip", built_zip),
        ("plain.gz", GZIP_PLAIN.to_vec()),
        ("named.adz", GZIP_NAMED.to_vec()),
        ("built.adf.gz", built_gzip),
        ("two.gz", two_members),
        ("fixed", DEFLATE_FIXED.to_vec()),
        ("dynamic", DEFLATE_DYNAMIC.to_vec()),
        ("stored", DEFLATE_STORED.to_vec()),
        ("huffman", DEFLATE_HUFFMAN_ONLY.to_vec()),
        ("mine.fixed", deflate_fixed(&text)),
        ("mine.dynamic", deflate_dynamic(&text)),
    ];
    // Tight limits, so that the limits themselves are hit often.
    let limits = Limits {
        max_image_size: 2_000,
        max_archive_entries: 8,
        max_total_size: 4_000,
    };
    let mut random = Random::new(0xA316_0001);
    fuzz(&seeds, 1_500, &limits, &mut random);
    fuzz(&seeds, 500, &Limits::DEFAULT, &mut random);
}

#[test]
fn archives_of_disks_changed_at_random() {
    let disk = dos_disk(0, b"Fuzz");
    let seeds = [
        (
            "disks.zip",
            zip(&[
                ZipFile::deflated("one.adf", &disk),
                ZipFile::stored("two.adz", &gzip(&disk)),
                ZipFile::stored("readme.txt", b"read me"),
            ]),
        ),
        ("disk.adz", gzip(&disk)),
    ];
    let mut random = Random::new(0xA316_0002);
    fuzz(&seeds, 400, &Limits::DEFAULT, &mut random);
    // With room for one disk only.
    let limits = Limits {
        max_total_size: ADF_SIZE,
        ..Limits::DEFAULT
    };
    fuzz(&seeds, 100, &limits, &mut random);
}

#[test]
fn random_bytes_behind_a_signature() {
    let signatures: [&[u8]; 6] = [
        &[0x1F, 0x8B, 0x08],
        &[0x1F, 0x8B, 0x08, 0x1F],
        b"PK\x03\x04",
        b"PK\x05\x06",
        b"PK\x01\x02",
        b"DMS!",
    ];
    let limits = Limits {
        max_image_size: 10_000,
        max_archive_entries: 16,
        max_total_size: 20_000,
    };
    let mut random = Random::new(0xA316_0003);
    for round in 0..6_000 * scale() {
        let mut data = signatures[round % signatures.len()].to_vec();
        let count = random.below(200);
        data.extend(random.bytes(count));
        // Now and then, an end record at the end, so that the ZIP reader
        // gets past its first check.
        if round % 5 == 0 {
            data.extend_from_slice(b"PK\x05\x06");
            data.extend(random.bytes(18));
        }
        exercise("random.bin", &data, &limits);
    }
}

#[test]
fn disks_with_random_boot_and_root_blocks() {
    let pristine = dos_disk(0, b"A disk to change");
    let mut disk = pristine.clone();
    let root = ROOT_BLOCK * SECTOR_SIZE;
    let mut random = Random::new(0xA316_0004);
    let mut named = 0;
    let rounds = 5_000 * scale();
    for _ in 0..rounds {
        for _ in 0..1 + random.below(4) {
            let position = if random.below(2) == 0 {
                random.below(BOOT_BLOCK_SIZE)
            } else {
                root + random.below(SECTOR_SIZE)
            };
            disk[position] = match random.below(3) {
                0 => random.byte(),
                1 => 0xFF,
                _ => disk[position] ^ (1 << random.below(8)),
            };
        }
        let info = disk_info(&disk).expect("standard size");
        if let Some(name) = info.volume_name {
            let length = name.chars().count();
            assert!((1..=30).contains(&length));
            assert!(!name.chars().any(char::is_control));
            named += 1;
        }
        // Put the two blocks back as they were.
        disk[..BOOT_BLOCK_SIZE].copy_from_slice(&pristine[..BOOT_BLOCK_SIZE]);
        disk[root..root + SECTOR_SIZE].copy_from_slice(&pristine[root..root + SECTOR_SIZE]);
    }
    // Changes to the boot block alone leave the name readable, so some
    // rounds do give a name; changes to the root block take it away.
    assert!(named > 0 && named < rounds, "{named}");
}
