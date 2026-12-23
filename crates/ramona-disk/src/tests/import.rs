//! Tests of the import: `inspect` on made-up files.

use super::vectors::{GZIP_NAMED, GZIP_PLAIN, TEXT_SHORT, ZIP_SMALL, text_long};
use crate::adf::{ADF_HD_SIZE, ADF_SIZE, SizeClass};
use crate::amigados::disk_info;
use crate::gzip::{GzipError, MAX_MEMBERS};
use crate::testutil::{
    BitWriter, GzipOptions, Random, Token, ZipFile, blank_disk, deflate_dynamic, deflate_stored,
    dos_disk, end_record_offset, fixed_block, gzip, gzip_member, random_disk, zip,
};
use crate::zip::ZipError;
use crate::{
    Damage, ImageKind, ImportReport, Limit, Limits, Packing, SkipReason, UnsupportedFormat,
    inspect, inspect_with_limits,
};

/// The names and reasons of what was skipped.
fn skipped(report: &ImportReport) -> Vec<(&str, SkipReason)> {
    report
        .skipped
        .iter()
        .map(|item| (item.name.as_str(), item.reason))
        .collect()
}

/// The names of the images found.
fn image_names(report: &ImportReport) -> Vec<&str> {
    report
        .images
        .iter()
        .map(|image| image.name.as_str())
        .collect()
}

/// Asserts that the report holds exactly one skipped item and no image.
fn only_skip(report: &ImportReport, name: &str, reason: SkipReason) {
    assert!(
        report.images.is_empty(),
        "unexpected images: {:?}",
        report.images
    );
    assert_eq!(skipped(report), [(name, reason)]);
}

// ---------------------------------------------------------------------------
// Plain images
// ---------------------------------------------------------------------------

#[test]
fn a_plain_disk_image() {
    let disk = dos_disk(0, b"Game");
    let report = inspect("Game (Disk 1 of 2).adf", &disk);
    assert!(report.skipped.is_empty());
    assert_eq!(report.images.len(), 1);
    let image = &report.images[0];
    assert_eq!(image.name, "Game (Disk 1 of 2).adf");
    assert_eq!(image.kind, ImageKind::AdfDd);
    assert_eq!(image.packing, Packing::Plain);
    assert_eq!(image.data, disk);
    // The result can go straight to the reader of the disk content.
    let info = disk_info(&image.data).expect("standard size");
    assert_eq!(info.volume_name.as_deref(), Some("Game"));
}

#[test]
fn the_name_plays_no_part_for_a_file_of_the_right_size() {
    let disk = random_disk(1);
    for name in [
        "disk.adf", "DISK.ADF", "disk", "disk.bin", "disk.txt", "", "disk.dms", "a/b\\c",
    ] {
        let report = inspect(name, &disk);
        assert_eq!(image_names(&report), [name]);
        assert!(report.skipped.is_empty());
    }
}

#[test]
fn a_disk_image_may_start_with_any_bytes() {
    // A file of exactly the right size is an image even if its first bytes
    // look like the signature of something else.
    let signatures: [&[u8]; 6] = [
        &[0x1F, 0x8B, 0x08, 0x00],
        b"PK\x03\x04",
        b"PK\x05\x06",
        b"PK\x07\x08",
        b"DMS!",
        b"AMIROMTYPE1",
    ];
    for signature in signatures {
        let mut disk = random_disk(2);
        disk[..signature.len()].copy_from_slice(signature);
        let report = inspect("odd.adf", &disk);
        assert_eq!(image_names(&report), ["odd.adf"], "{signature:?}");
        assert_eq!(report.images[0].packing, Packing::Plain);
        assert_eq!(report.images[0].data, disk);
        assert!(report.skipped.is_empty());
    }
}

#[test]
fn empty_files() {
    only_skip(&inspect("empty.adf", &[]), "empty.adf", SkipReason::Empty);
    only_skip(&inspect("", &[]), "", SkipReason::Empty);
    only_skip(&inspect("empty.zip", &[]), "empty.zip", SkipReason::Empty);
}

#[test]
fn files_of_other_sizes() {
    let disk = blank_disk();
    // Named like a disk image: the report says what is wrong with the size.
    only_skip(
        &inspect("short.adf", &disk[..ADF_SIZE - 1]),
        "short.adf",
        SkipReason::WrongSize(SizeClass::Short { missing: 1 }),
    );
    only_skip(
        &inspect("half.ADF", &disk[..ADF_SIZE / 2]),
        "half.ADF",
        SkipReason::WrongSize(SizeClass::Short {
            missing: ADF_SIZE / 2,
        }),
    );
    let mut longer = disk.clone();
    longer.extend_from_slice(&[0; 2 * 5_632]);
    only_skip(
        &inspect("81-cylinders.adf", &longer),
        "81-cylinders.adf",
        SkipReason::WrongSize(SizeClass::Long { extra: 11_264 }),
    );
    let huge = vec![0u8; ADF_HD_SIZE + 512];
    only_skip(
        &inspect("huge.adf", &huge),
        "huge.adf",
        SkipReason::WrongSize(SizeClass::Oversize { extra: 512 }),
    );

    // Not named like one: it is simply not a disk image.
    only_skip(
        &inspect("notes.txt", TEXT_SHORT),
        "notes.txt",
        SkipReason::NotADiskImage,
    );
    only_skip(
        &inspect("data.bin", &disk[..ADF_SIZE - 1]),
        "data.bin",
        SkipReason::NotADiskImage,
    );
    only_skip(
        &inspect("huge.bin", &huge),
        "huge.bin",
        SkipReason::NotADiskImage,
    );
    only_skip(
        &inspect("adf", &[1, 2, 3]),
        "adf",
        SkipReason::NotADiskImage,
    );

    // A high-density image is recognised by its size, whatever its name.
    let high_density = vec![0u8; ADF_HD_SIZE];
    for name in ["hd.adf", "hd.bin"] {
        only_skip(
            &inspect(name, &high_density),
            name,
            SkipReason::Unsupported(UnsupportedFormat::HighDensity),
        );
    }
}

#[test]
fn dms_files_are_named_as_unsupported() {
    let mut data = Random::new(3).bytes(40_000);
    data[..4].copy_from_slice(b"DMS!");
    for name in ["game.dms", "game.adf", "game"] {
        only_skip(
            &inspect(name, &data),
            name,
            SkipReason::Unsupported(UnsupportedFormat::Dms),
        );
    }
    only_skip(
        &inspect("x.dms", b"DMS!"),
        "x.dms",
        SkipReason::Unsupported(UnsupportedFormat::Dms),
    );
    // Without the signature the name does not make it one.
    only_skip(
        &inspect("x.dms", b"DMS?...."),
        "x.dms",
        SkipReason::NotADiskImage,
    );
    only_skip(
        &inspect("x.dms", b"DMS"),
        "x.dms",
        SkipReason::NotADiskImage,
    );
}

#[test]
fn ipf_files_are_named_as_what_they_are() {
    for name in ["Game.ipf", "Games/Game (Disk 1).IPF"] {
        only_skip(
            &inspect(name, b"made-up bytes, not those of an IPF file"),
            name,
            SkipReason::Unsupported(UnsupportedFormat::Ipf),
        );
    }
    only_skip(&inspect("x.ipf", b""), "x.ipf", SkipReason::Empty);
    assert_eq!(
        SkipReason::Unsupported(UnsupportedFormat::Ipf).to_string(),
        "Unsupported format: IPF files are not supported yet."
    );
}

// ---------------------------------------------------------------------------
// Compressed images (ADZ)
// ---------------------------------------------------------------------------

#[test]
fn a_compressed_disk_image() {
    let disk = dos_disk(1, b"Packed");
    let file = gzip(&disk);
    assert!(file.len() < 20_000);
    for (name, image_name) in [
        ("Game.adz", "Game.adf"),
        ("GAME.ADZ", "GAME.adf"),
        ("Game.adf.gz", "Game.adf"),
        ("Game.ADF.GZ", "Game.ADF"),
        ("Game.gz", "Game"),
        ("Game.bin", "Game.bin"),
        ("Game", "Game"),
        (".adz", ".adf"),
        (".gz", ".gz"),
        ("", ""),
        ("Spiel \u{FC}ber alles.adz", "Spiel \u{FC}ber alles.adf"),
        ("\u{65E5}\u{672C}.adz", "\u{65E5}\u{672C}.adf"),
    ] {
        let report = inspect(name, &file);
        assert!(report.skipped.is_empty(), "{name}: {:?}", report.skipped);
        assert_eq!(image_names(&report), [image_name]);
        assert_eq!(report.images[0].packing, Packing::Gzip);
        assert_eq!(report.images[0].kind, ImageKind::AdfDd);
        assert_eq!(report.images[0].data, disk);
    }
}

#[test]
fn a_compressed_image_of_random_data_in_stored_blocks() {
    let disk = random_disk(4);
    let file = gzip_member(&deflate_stored(&disk), &disk, &GzipOptions::default());
    let report = inspect("random.adz", &file);
    assert_eq!(image_names(&report), ["random.adf"]);
    assert_eq!(report.images[0].data, disk);
}

#[test]
fn a_gzip_file_of_something_else() {
    // The reference files hold text.
    only_skip(
        &inspect("notes.txt.gz", GZIP_PLAIN),
        "notes.txt.gz",
        SkipReason::NotADiskImage,
    );
    only_skip(
        &inspect("notes.gz", GZIP_NAMED),
        "notes.gz",
        SkipReason::NotADiskImage,
    );
    // Named like a compressed disk image, the size is what is wrong.
    only_skip(
        &inspect("notes.adz", GZIP_PLAIN),
        "notes.adz",
        SkipReason::WrongSize(SizeClass::Short {
            missing: ADF_SIZE - TEXT_SHORT.len(),
        }),
    );
    only_skip(
        &inspect("nothing.adz", &gzip(b"")),
        "nothing.adz",
        SkipReason::Empty,
    );

    // A compressed high-density image.
    let high_density = vec![0u8; ADF_HD_SIZE];
    only_skip(
        &inspect("hd.adz", &gzip(&high_density)),
        "hd.adz",
        SkipReason::Unsupported(UnsupportedFormat::HighDensity),
    );
    // A compressed DMS file, a compressed archive and a gzip file in a gzip
    // file.
    only_skip(
        &inspect("x.dms.gz", &gzip(b"DMS! and more")),
        "x.dms.gz",
        SkipReason::Unsupported(UnsupportedFormat::Dms),
    );
    only_skip(
        &inspect("x.zip.gz", &gzip(ZIP_SMALL)),
        "x.zip.gz",
        SkipReason::Unsupported(UnsupportedFormat::NestedArchive),
    );
    only_skip(
        &inspect("x.adz.gz", &gzip(&gzip(&blank_disk()))),
        "x.adz.gz",
        SkipReason::Unsupported(UnsupportedFormat::NestedArchive),
    );
}

#[test]
fn damaged_compressed_images() {
    let disk = dos_disk(0, b"Damaged");
    let good = gzip(&disk);
    assert_eq!(inspect("d.adz", &good).images.len(), 1);

    // Cut short.
    only_skip(
        &inspect("d.adz", &good[..good.len() - 1]),
        "d.adz",
        SkipReason::Damaged(Damage::Gzip(GzipError::Truncated)),
    );
    only_skip(
        &inspect("d.adz", &good[..good.len() / 2]),
        "d.adz",
        SkipReason::Damaged(Damage::Gzip(GzipError::Truncated)),
    );
    only_skip(
        &inspect("d.adz", &good[..2]),
        "d.adz",
        SkipReason::Damaged(Damage::Gzip(GzipError::Truncated)),
    );
    // A wrong checksum, and a wrong size.
    let mut bad = good.clone();
    let len = bad.len();
    bad[len - 8] ^= 1;
    only_skip(
        &inspect("d.adz", &bad),
        "d.adz",
        SkipReason::Damaged(Damage::Gzip(GzipError::Checksum)),
    );
    let mut bad = good.clone();
    bad[len - 1] ^= 1;
    only_skip(
        &inspect("d.adz", &bad),
        "d.adz",
        SkipReason::Damaged(Damage::Gzip(GzipError::Size)),
    );
    // A changed bit in the compressed data. Most changes break the stream
    // or the checksum. A few do not change the result at all, for example a
    // copy of zeros that is taken from another place that also holds zeros.
    // What may never happen is that a different image comes out.
    let mut noticed = 0;
    for position in (10..len - 8).step_by(41) {
        let mut bad = good.clone();
        bad[position] ^= 0x40;
        let report = inspect("d.adz", &bad);
        match report.images.as_slice() {
            [] => {
                assert!(
                    matches!(
                        skipped(&report)[..],
                        [("d.adz", SkipReason::Damaged(Damage::Gzip(_)))]
                    ),
                    "byte {position}: {:?}",
                    report.skipped
                );
                noticed += 1;
            }
            [image] => assert_eq!(image.data, disk, "byte {position}"),
            _ => panic!("byte {position}: more than one image"),
        }
    }
    assert!(noticed > 0);
}

#[test]
fn a_compressed_file_that_is_too_large() {
    // 5 MB of zeros: more than a decompressed file may have.
    let zeros = vec![0u8; 5 * 1024 * 1024];
    only_skip(
        &inspect("zeros.adz", &gzip(&zeros)),
        "zeros.adz",
        SkipReason::TooLarge(Limit::ImageSize),
    );

    // A bomb: 64 MB of zeros in 420 KB.
    let mut tokens = vec![Token::Literal(0)];
    tokens.resize(
        260_000,
        Token::Match {
            length: 258,
            distance: 1,
        },
    );
    let mut writer = BitWriter::new();
    fixed_block(&mut writer, &tokens, true);
    let mut bomb = vec![0x1F, 0x8B, 8, 0, 0, 0, 0, 0, 0, 255];
    bomb.extend_from_slice(&writer.finish());
    bomb.extend_from_slice(&[0; 8]);
    only_skip(
        &inspect("bomb.adz", &bomb),
        "bomb.adz",
        SkipReason::TooLarge(Limit::ImageSize),
    );

    // With a limit below the size of a disk, even a good image is too large.
    let limits = Limits {
        max_image_size: ADF_SIZE - 1,
        ..Limits::DEFAULT
    };
    let good = gzip(&blank_disk());
    only_skip(
        &inspect_with_limits("good.adz", &good, &limits),
        "good.adz",
        SkipReason::TooLarge(Limit::ImageSize),
    );
    let limits = Limits {
        max_image_size: ADF_SIZE,
        ..Limits::DEFAULT
    };
    assert_eq!(
        inspect_with_limits("good.adz", &good, &limits).images.len(),
        1
    );
}

// ---------------------------------------------------------------------------
// ZIP archives
// ---------------------------------------------------------------------------

#[test]
fn an_archive_with_disks_and_other_files() {
    let disk1 = dos_disk(0, b"Disk One");
    let disk2 = random_disk(5);
    let disk3 = dos_disk(1, b"Disk Three");
    let disk4 = dos_disk(0, b"Disk Four");
    let mut dms = Random::new(6).bytes(2_000);
    dms[..4].copy_from_slice(b"DMS!");
    let files = [
        ZipFile::stored("readme.txt", TEXT_SHORT),
        ZipFile::deflated("Game (Disk 1 of 4).adf", &disk1),
        ZipFile::folder("Game/"),
        ZipFile::folder("Game/Disks/"),
        ZipFile::stored("Game/Disks/Game (Disk 2 of 4).adf", &disk2),
        ZipFile::deflated("Game/Disks/Extra/Game (Disk 3 of 4).ADF", &disk3),
        ZipFile::stored("Game/Disks/Game (Disk 4 of 4).adz", &gzip(&disk4)),
        ZipFile::deflated("Game/manual.txt", &text_long()),
        ZipFile::stored("Game/other.dms", &dms),
        ZipFile::stored("Game/inner.zip", ZIP_SMALL),
        ZipFile::deflated("Game/short.adf", &disk1[..ADF_SIZE - 512]),
        ZipFile::deflated("Game/hd.adf", &vec![0u8; ADF_HD_SIZE]),
        ZipFile::stored("Game/empty.adf", b""),
        ZipFile::stored("Game/package.rp9", b"PK\x05\x06"),
        ZipFile::deflated("Game/notes.txt.gz", &gzip(TEXT_SHORT)),
    ];
    let archive = zip(&files);
    let report = inspect("Game.zip", &archive);

    assert_eq!(
        image_names(&report),
        [
            "Game (Disk 1 of 4).adf",
            "Game/Disks/Game (Disk 2 of 4).adf",
            "Game/Disks/Extra/Game (Disk 3 of 4).ADF",
            "Game/Disks/Game (Disk 4 of 4).adf",
        ]
    );
    for (image, disk) in report.images.iter().zip([&disk1, &disk2, &disk3, &disk4]) {
        assert_eq!(&image.data, disk, "{}", image.name);
        assert_eq!(image.kind, ImageKind::AdfDd);
        assert_eq!(image.packing, Packing::Zip);
    }
    assert_eq!(
        skipped(&report),
        [
            ("readme.txt", SkipReason::NotADiskImage),
            ("Game/manual.txt", SkipReason::NotADiskImage),
            (
                "Game/other.dms",
                SkipReason::Unsupported(UnsupportedFormat::Dms)
            ),
            (
                "Game/inner.zip",
                SkipReason::Unsupported(UnsupportedFormat::NestedArchive)
            ),
            (
                "Game/short.adf",
                SkipReason::WrongSize(SizeClass::Short { missing: 512 })
            ),
            (
                "Game/hd.adf",
                SkipReason::Unsupported(UnsupportedFormat::HighDensity)
            ),
            ("Game/empty.adf", SkipReason::Empty),
            (
                "Game/package.rp9",
                SkipReason::Unsupported(UnsupportedFormat::NestedArchive)
            ),
            ("Game/notes.txt.gz", SkipReason::NotADiskImage),
        ]
    );
}

#[test]
fn the_content_decides_not_the_name_of_the_archive() {
    let disk = dos_disk(0, b"Zipped");
    let archive = zip(&[ZipFile::deflated("disk.adf", &disk)]);
    for name in ["game.zip", "game.adf", "game.adz", "game", "game.txt"] {
        let report = inspect(name, &archive);
        assert_eq!(image_names(&report), ["disk.adf"], "{name}");
        assert_eq!(report.images[0].packing, Packing::Zip);
    }
    // And inside an archive: an image under any name, by its size.
    let archive = zip(&[ZipFile::deflated("savegame.dat", &disk)]);
    assert_eq!(image_names(&inspect("x.zip", &archive)), ["savegame.dat"]);
}

#[test]
fn the_reference_archive_holds_no_disks() {
    let report = inspect("small.zip", ZIP_SMALL);
    assert!(report.images.is_empty());
    assert_eq!(
        skipped(&report),
        [
            ("readme.txt", SkipReason::NotADiskImage),
            ("docs/manual/drive.txt", SkipReason::NotADiskImage),
            ("docs/manual/empty.txt", SkipReason::Empty),
        ]
    );
}

#[test]
fn an_empty_archive() {
    let report = inspect("empty.zip", &zip(&[]));
    assert!(report.images.is_empty());
    assert!(report.skipped.is_empty());
}

#[test]
fn damaged_archives() {
    let disk = dos_disk(0, b"Zipped");
    let files = [
        ZipFile::deflated("one.adf", &disk),
        ZipFile::stored("two.adf", &disk),
        ZipFile::deflated("three.adf", &disk),
    ];
    let good = zip(&files);
    assert_eq!(inspect("g.zip", &good).images.len(), 3);

    // The end is missing: nothing can be read.
    for len in [4, 100, good.len() / 2, good.len() - 1] {
        only_skip(
            &inspect("g.zip", &good[..len]),
            "g.zip",
            SkipReason::Damaged(Damage::Zip(ZipError::NoEndRecord)),
        );
    }
    // A damaged directory.
    let end = end_record_offset(&good);
    let mut bad = good.clone();
    bad[end + 16] ^= 0x01;
    only_skip(
        &inspect("g.zip", &bad),
        "g.zip",
        SkipReason::Damaged(Damage::Zip(ZipError::BadDirectory)),
    );

    // One damaged file: the others are still imported.
    let mut bad = good.clone();
    // The first file takes a header of 30 bytes, its name and its data; the
    // data of the second starts after a header and a name of the same size.
    let second_data = 2 * (30 + "one.adf".len()) + files[0].payload.len();
    bad[second_data + 1_000] ^= 0xFF;
    let report = inspect("g.zip", &bad);
    assert_eq!(image_names(&report), ["one.adf", "three.adf"]);
    assert_eq!(
        skipped(&report),
        [(
            "two.adf",
            SkipReason::Damaged(Damage::Zip(ZipError::Checksum))
        )]
    );
}

#[test]
fn archive_formats_that_are_not_read() {
    let disk = dos_disk(0, b"Zipped");
    let good = zip(&[ZipFile::deflated("one.adf", &disk)]);
    let end = end_record_offset(&good);

    let mut zip64 = good.clone();
    zip64[end + 10..end + 12].fill(0xFF);
    zip64[end + 8..end + 10].fill(0xFF);
    only_skip(
        &inspect("z.zip", &zip64),
        "z.zip",
        SkipReason::Unsupported(UnsupportedFormat::Zip64),
    );

    let mut split = good.clone();
    split[end + 4] = 2;
    only_skip(
        &inspect("s.zip", &split),
        "s.zip",
        SkipReason::Unsupported(UnsupportedFormat::SplitZip),
    );

    let mut encrypted = ZipFile::deflated("secret.adf", &disk);
    encrypted.flags = 1;
    let mut bzip2 = ZipFile::stored("other.adf", &disk);
    bzip2.method = 12;
    let report = inspect(
        "mixed.zip",
        &zip(&[encrypted, bzip2, ZipFile::deflated("ok.adf", &disk)]),
    );
    assert_eq!(image_names(&report), ["ok.adf"]);
    assert_eq!(
        skipped(&report),
        [
            (
                "secret.adf",
                SkipReason::Unsupported(UnsupportedFormat::Encrypted)
            ),
            (
                "other.adf",
                SkipReason::Unsupported(UnsupportedFormat::CompressionMethod(12))
            ),
        ]
    );
}

#[test]
fn limits_on_archives() {
    let disk = dos_disk(0, b"Zipped");
    let files: Vec<ZipFile> = (1..=4)
        .map(|index| ZipFile::deflated(&format!("disk{index}.adf"), &disk))
        .collect();
    let archive = zip(&files);
    assert_eq!(inspect("four.zip", &archive).images.len(), 4);

    // Too many entries: the archive is refused as a whole.
    let limits = Limits {
        max_archive_entries: 3,
        ..Limits::DEFAULT
    };
    only_skip(
        &inspect_with_limits("four.zip", &archive, &limits),
        "four.zip",
        SkipReason::TooLarge(Limit::ArchiveEntries),
    );

    // Room for two and a half disks: two are taken, the others are named.
    let limits = Limits {
        max_total_size: 2 * ADF_SIZE + ADF_SIZE / 2,
        ..Limits::DEFAULT
    };
    let report = inspect_with_limits("four.zip", &archive, &limits);
    assert_eq!(image_names(&report), ["disk1.adf", "disk2.adf"]);
    assert_eq!(
        skipped(&report),
        [
            ("disk3.adf", SkipReason::TooLarge(Limit::TotalSize)),
            ("disk4.adf", SkipReason::TooLarge(Limit::TotalSize)),
        ]
    );
    // The same limit holds for a single plain or compressed image.
    let limits = Limits {
        max_total_size: ADF_SIZE - 1,
        ..Limits::DEFAULT
    };
    only_skip(
        &inspect_with_limits("d.adf", &disk, &limits),
        "d.adf",
        SkipReason::TooLarge(Limit::TotalSize),
    );
    only_skip(
        &inspect_with_limits("d.adz", &gzip(&disk), &limits),
        "d.adz",
        SkipReason::TooLarge(Limit::TotalSize),
    );

    // A limit per file below the size of a disk.
    let limits = Limits {
        max_image_size: ADF_SIZE - 1,
        ..Limits::DEFAULT
    };
    let report = inspect_with_limits("four.zip", &archive, &limits);
    assert!(report.images.is_empty());
    assert_eq!(report.skipped.len(), 4);
    for item in &report.skipped {
        assert_eq!(item.reason, SkipReason::TooLarge(Limit::ImageSize));
    }
}

#[test]
fn archive_members_that_lie_about_their_size() {
    // Deflated data of a whole disk, said to be a few bytes: not an image
    // by its stated size, and never decompressed in full.
    let disk = dos_disk(0, b"Zipped");
    let mut small = ZipFile::deflated("small.adf", &disk);
    small.uncompressed_size = 100;
    // A bomb that says it is a disk image.
    let mut tokens = vec![Token::Literal(0)];
    tokens.resize(
        260_000,
        Token::Match {
            length: 258,
            distance: 1,
        },
    );
    let mut writer = BitWriter::new();
    fixed_block(&mut writer, &tokens, true);
    let mut bomb = ZipFile::stored("bomb.adf", b"");
    bomb.method = 8;
    bomb.payload = writer.finish();
    bomb.uncompressed_size = ADF_SIZE as u32;
    // A few bytes that say they are a disk image.
    let mut tiny = ZipFile::deflated("tiny.adf", b"tiny");
    tiny.uncompressed_size = ADF_SIZE as u32;
    // A compressed image inside the archive that is a bomb.
    let mut gzip_bomb = vec![0x1F, 0x8B, 8, 0, 0, 0, 0, 0, 0, 255];
    gzip_bomb.extend_from_slice(&bomb.payload);
    gzip_bomb.extend_from_slice(&[0; 8]);
    let inner_bomb = ZipFile::stored("inner.adz", &gzip_bomb);

    let report = inspect("liars.zip", &zip(&[small, bomb, tiny, inner_bomb]));
    assert!(report.images.is_empty());
    assert_eq!(
        skipped(&report),
        [
            (
                "small.adf",
                SkipReason::WrongSize(SizeClass::Short {
                    missing: ADF_SIZE - 100
                })
            ),
            ("bomb.adf", SkipReason::Damaged(Damage::Zip(ZipError::Size))),
            ("tiny.adf", SkipReason::Damaged(Damage::Zip(ZipError::Size))),
            ("inner.adz", SkipReason::TooLarge(Limit::ImageSize)),
        ]
    );
}

#[test]
fn a_compressed_image_inside_an_archive() {
    let disk = dos_disk(0, b"Twice packed");
    let adz = gzip(&disk);
    let mut bad_adz = adz.clone();
    let len = bad_adz.len();
    bad_adz[len - 6] ^= 1;
    let report = inspect(
        "x.zip",
        &zip(&[
            ZipFile::stored("a/stored.adz", &adz),
            ZipFile::deflated("a/deflated.adf.gz", &adz),
            ZipFile::stored("a/bad.adz", &bad_adz),
            ZipFile::stored("a/cut.adz", &adz[..len - 3]),
        ]),
    );
    assert_eq!(image_names(&report), ["a/stored.adf", "a/deflated.adf"]);
    assert_eq!(report.images[0].data, disk);
    assert_eq!(report.images[1].data, disk);
    assert_eq!(
        skipped(&report),
        [
            (
                "a/bad.adz",
                SkipReason::Damaged(Damage::Gzip(GzipError::Checksum))
            ),
            (
                "a/cut.adz",
                SkipReason::Damaged(Damage::Gzip(GzipError::Truncated))
            ),
        ]
    );
}

#[test]
fn work_on_damaged_members_is_limited() {
    // Six members that say they are disk images and fail their checksum
    // after being decompressed, then a good one. With room for two disks,
    // the import gives up once more than two disks were decompressed in
    // vain, and says so for everything after that.
    let disk = dos_disk(0, b"Zipped");
    let mut files: Vec<ZipFile> = (1..=6)
        .map(|index| {
            let mut file = ZipFile::deflated(&format!("bad{index}.adf"), &disk);
            file.crc32 ^= 1;
            file
        })
        .collect();
    files.push(ZipFile::deflated("good.adf", &disk));
    let archive = zip(&files);
    let limits = Limits {
        max_total_size: 2 * ADF_SIZE,
        ..Limits::DEFAULT
    };
    let report = inspect_with_limits("bad.zip", &archive, &limits);
    assert!(report.images.is_empty());
    let damaged = SkipReason::Damaged(Damage::Zip(ZipError::Checksum));
    let given_up = SkipReason::TooLarge(Limit::TotalSize);
    assert_eq!(
        skipped(&report),
        [
            ("bad1.adf", damaged),
            ("bad2.adf", damaged),
            ("bad3.adf", damaged),
            ("bad4.adf", given_up),
            ("bad5.adf", given_up),
            ("bad6.adf", given_up),
            ("good.adf", given_up),
        ]
    );
    // With the default limits all six are examined and the good one is taken.
    let report = inspect("bad.zip", &archive);
    assert_eq!(image_names(&report), ["good.adf"]);
    assert_eq!(report.skipped.len(), 6);
}

#[test]
fn work_on_compressed_members_that_are_no_disks_is_limited() {
    // Each member is a gzip file of some text: it has to be decompressed to
    // find out that it is no disk image. That work counts as well.
    let text = text_long();
    let packed = gzip(&text);
    let files: Vec<ZipFile> = (1..=5)
        .map(|index| ZipFile::stored(&format!("text{index}.gz"), &packed))
        .collect();
    let archive = zip(&files);
    let per_member = packed.len() + text.len();
    let limits = Limits {
        max_total_size: 2 * per_member - 1,
        ..Limits::DEFAULT
    };
    let report = inspect_with_limits("texts.zip", &archive, &limits);
    assert!(report.images.is_empty());
    let given_up = SkipReason::TooLarge(Limit::TotalSize);
    assert_eq!(
        skipped(&report),
        [
            ("text1.gz", SkipReason::NotADiskImage),
            ("text2.gz", SkipReason::NotADiskImage),
            ("text3.gz", given_up),
            ("text4.gz", given_up),
            ("text5.gz", given_up),
        ]
    );
    assert_eq!(inspect("texts.zip", &archive).skipped.len(), 5);
    for item in inspect("texts.zip", &archive).skipped {
        assert_eq!(item.reason, SkipReason::NotADiskImage);
    }
}

#[test]
fn a_member_of_the_right_size_may_start_with_any_bytes() {
    // As for a file outside an archive: exactly the size of a disk image,
    // so it is one, even if its first bytes look like gzip or ZIP.
    let mut gzip_like = random_disk(7);
    gzip_like[..4].copy_from_slice(&[0x1F, 0x8B, 0x08, 0x00]);
    let mut zip_like = random_disk(8);
    zip_like[..4].copy_from_slice(b"PK\x03\x04");
    let mut dms_like = random_disk(9);
    dms_like[..4].copy_from_slice(b"DMS!");
    let archive = zip(&[
        ZipFile::stored("gzip-like.adf", &gzip_like),
        ZipFile::stored("zip-like.adf", &zip_like),
        ZipFile::stored("dms-like.adf", &dms_like),
    ]);
    let report = inspect("odd.zip", &archive);
    assert_eq!(
        image_names(&report),
        ["gzip-like.adf", "zip-like.adf", "dms-like.adf"]
    );
    assert!(report.skipped.is_empty());
    assert_eq!(report.images[0].data, gzip_like);
    assert_eq!(report.images[1].data, zip_like);
    assert_eq!(report.images[2].data, dms_like);
}

// ---------------------------------------------------------------------------
// Truncation
// ---------------------------------------------------------------------------

#[test]
fn a_small_archive_cut_short_at_every_byte() {
    for (name, file) in [
        ("s.zip", ZIP_SMALL),
        ("s.gz", GZIP_PLAIN),
        ("n.adz", GZIP_NAMED),
    ] {
        for len in 0..file.len() {
            let report = inspect(name, &file[..len]);
            assert!(report.images.is_empty());
            assert_eq!(
                report.skipped.len(),
                1,
                "{name} cut at {len}: {:?}",
                report.skipped
            );
            let reason = report.skipped[0].reason;
            let expected = match len {
                0 => reason == SkipReason::Empty,
                // Too short to carry a signature.
                1 => matches!(reason, SkipReason::NotADiskImage | SkipReason::WrongSize(_)),
                _ if name.ends_with(".zip") && len < 4 => reason == SkipReason::NotADiskImage,
                _ => matches!(reason, SkipReason::Damaged(_)),
            };
            assert!(expected, "{name} cut at {len}: {reason:?}");
        }
    }
}

#[test]
fn an_archive_of_disks_cut_short_at_every_byte() {
    let disk = dos_disk(0, b"Cut");
    let archive = zip(&[
        ZipFile::deflated("one.adf", &disk),
        ZipFile::stored("two.adz", &gzip(&disk)),
    ]);
    assert_eq!(inspect("c.zip", &archive).images.len(), 2);
    for len in 0..archive.len() {
        let report = inspect("c.zip", &archive[..len]);
        assert!(report.images.is_empty(), "cut at {len}");
        assert_eq!(report.skipped.len(), 1, "cut at {len}");
    }
}

#[test]
fn a_compressed_disk_cut_short_at_many_bytes() {
    let disk = dos_disk(0, b"Cut");
    let file = gzip_member(&deflate_dynamic(&disk), &disk, &GzipOptions::default());
    assert_eq!(inspect("c.adz", &file).images.len(), 1);
    // Every length near both ends, and every seventh in between.
    let lengths =
        (0..file.len()).filter(|len| *len < 300 || *len > file.len() - 300 || len % 7 == 0);
    for len in lengths {
        let report = inspect("c.adz", &file[..len]);
        assert!(report.images.is_empty(), "cut at {len}");
        assert_eq!(report.skipped.len(), 1, "cut at {len}");
        if len >= 2 {
            assert_eq!(
                report.skipped[0].reason,
                SkipReason::Damaged(Damage::Gzip(GzipError::Truncated)),
                "cut at {len}"
            );
        }
    }
}

// ---------------------------------------------------------------------------
// The words of the report
// ---------------------------------------------------------------------------

#[test]
fn every_reason_has_a_sentence() {
    let reasons = [
        SkipReason::Empty,
        SkipReason::NotADiskImage,
        SkipReason::WrongSize(SizeClass::Short { missing: 512 }),
        SkipReason::WrongSize(SizeClass::Long { extra: 11_264 }),
        SkipReason::WrongSize(SizeClass::Oversize { extra: 1 }),
        SkipReason::WrongSize(SizeClass::Oversize {
            extra: usize::MAX - ADF_HD_SIZE,
        }),
        SkipReason::WrongSize(SizeClass::Empty),
        SkipReason::Unsupported(UnsupportedFormat::Dms),
        SkipReason::Unsupported(UnsupportedFormat::HardDisk),
        SkipReason::Unsupported(UnsupportedFormat::HighDensity),
        SkipReason::Unsupported(UnsupportedFormat::Zip64),
        SkipReason::Unsupported(UnsupportedFormat::SplitZip),
        SkipReason::Unsupported(UnsupportedFormat::Encrypted),
        SkipReason::Unsupported(UnsupportedFormat::CompressionMethod(12)),
        SkipReason::Unsupported(UnsupportedFormat::NestedArchive),
        SkipReason::Damaged(Damage::Gzip(GzipError::Checksum)),
        SkipReason::Damaged(Damage::Zip(ZipError::NoEndRecord)),
        SkipReason::TooLarge(Limit::ImageSize),
        SkipReason::TooLarge(Limit::ArchiveEntries),
        SkipReason::TooLarge(Limit::TotalSize),
        SkipReason::Unsupported(UnsupportedFormat::NoFloppy),
        SkipReason::Missing,
    ];
    let mut sentences = Vec::new();
    for reason in reasons {
        let sentence = reason.to_string();
        assert!(sentence.ends_with('.'), "{sentence}");
        assert!(
            sentence.chars().next().is_some_and(char::is_uppercase),
            "{sentence}"
        );
        sentences.push(sentence);
    }
    assert_eq!(
        sentences[2],
        "Not a standard disk image: 512 bytes are missing. The file may be cut short."
    );
    assert_eq!(
        sentences[4],
        "Not a standard disk image: it is 901121 bytes too long."
    );
    assert_eq!(
        sentences[7],
        "Unsupported format: DMS files are not supported yet."
    );
    assert_eq!(
        sentences[15],
        "Damaged compressed file: the decompressed data fails its checksum."
    );
    assert_eq!(
        sentences[16],
        "Damaged archive: the ZIP archive has no directory; its end may be missing."
    );
}

#[test]
fn the_debug_form_of_an_image_leaves_out_its_data() {
    let report = inspect("d.adf", &blank_disk());
    let text = format!("{:?}", report.images[0]);
    assert!(text.contains("901120 bytes"), "{text}");
    assert!(text.len() < 200, "{text}");
}

#[test]
fn work_on_members_that_hold_nothing_is_limited() {
    let given_up = SkipReason::TooLarge(Limit::TotalSize);
    let archive_of = |payload: &[u8]| {
        let files: Vec<ZipFile> = (0..200)
            .map(|index| ZipFile::stored(&format!("{index}.gz"), payload))
            .collect();
        inspect("nothing.zip", &zip(&files))
    };

    // As many empty gzip members as are allowed: read, but each of them
    // counts, so 128 MB are used up after a few dozen files.
    let most = gzip(b"").repeat(MAX_MEMBERS);
    let report = archive_of(&most);
    let read = report
        .skipped
        .iter()
        .filter(|s| s.reason != given_up)
        .count();
    assert!((1..40).contains(&read), "{read} files were read");

    // One more: refused, which counts too.
    let more = gzip(b"").repeat(MAX_MEMBERS + 1);
    let report = archive_of(&more);
    let read = report
        .skipped
        .iter()
        .filter(|s| s.reason != given_up)
        .count();
    assert!((1..40).contains(&read), "{read} files were read");
    assert_eq!(
        report.skipped[0].reason,
        SkipReason::Damaged(Damage::Gzip(GzipError::TooManyMembers))
    );
}
