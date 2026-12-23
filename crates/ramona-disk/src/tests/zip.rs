//! Tests of the ZIP reader.

use super::vectors::{TEXT_SHORT, ZIP_SMALL, text_long};
use crate::inflate::InflateError;
use crate::testutil::{
    BitWriter, Random, Token, ZipFile, deflate_stored, end_record_offset, fixed_block, zip,
    zip_with_comment,
};
use crate::zip::{METHOD_DEFLATED, METHOD_STORED, ZipArchive, ZipError, is_zip};

const PLENTY: usize = 1 << 30;
const MANY: usize = 1000;

fn names<'a>(archive: &'a ZipArchive<'_>) -> Vec<&'a str> {
    archive
        .entries()
        .iter()
        .map(|entry| entry.name.as_str())
        .collect()
}

/// Overwrites a 16-bit field.
fn put_u16(data: &mut [u8], offset: usize, value: u16) {
    data[offset..offset + 2].copy_from_slice(&value.to_le_bytes());
}

/// Overwrites a 32-bit field.
fn put_u32(data: &mut [u8], offset: usize, value: u32) {
    data[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
}

/// Where the central directory of an archive built by `zip` starts.
fn directory_offset(archive: &[u8]) -> usize {
    let end = end_record_offset(archive);
    u32::from_le_bytes(archive[end + 16..end + 20].try_into().expect("four bytes")) as usize
}

#[test]
fn reference_archive() {
    let archive = ZipArchive::open(ZIP_SMALL, MANY).expect("a valid archive");
    assert_eq!(
        names(&archive),
        [
            "readme.txt",
            "docs/",
            "docs/manual/drive.txt",
            "docs/manual/empty.txt"
        ]
    );
    let entries = archive.entries();

    assert_eq!(entries[0].method, METHOD_STORED);
    assert_eq!(entries[0].uncompressed_size, 54);
    assert_eq!(entries[0].crc32, 0x7487_1CA8);
    assert!(!entries[0].is_directory());
    assert_eq!(
        archive.read(&entries[0], PLENTY).expect("readable"),
        TEXT_SHORT
    );

    assert!(entries[1].is_directory());
    assert_eq!(archive.read(&entries[1], PLENTY).expect("readable"), b"");

    assert_eq!(entries[2].method, METHOD_DEFLATED);
    assert_eq!(entries[2].uncompressed_size, 868);
    assert_eq!(entries[2].compressed_size, 229);
    assert_eq!(entries[2].crc32, 0x809A_E0A9);
    assert_eq!(
        archive.read(&entries[2], PLENTY).expect("readable"),
        text_long()
    );

    assert_eq!(entries[3].uncompressed_size, 0);
    assert_eq!(archive.read(&entries[3], 0).expect("readable"), b"");
    for entry in entries {
        assert!(!entry.is_encrypted());
    }
}

#[test]
fn signature() {
    assert!(is_zip(ZIP_SMALL));
    assert!(is_zip(b"PK\x03\x04"));
    assert!(is_zip(b"PK\x05\x06")); // an empty archive
    assert!(is_zip(b"PK\x07\x08")); // a split archive
    assert!(!is_zip(b"PK\x01\x02"));
    assert!(!is_zip(b"PK\x03"));
    assert!(!is_zip(b""));
    assert!(!is_zip(&[0x1F, 0x8B, 8, 0]));
}

#[test]
fn built_archive_with_every_feature() {
    let text = text_long();
    let binary = Random::new(6).bytes(3_000);
    let mut with_descriptor = ZipFile::deflated("Games/Disks/b.bin", &binary);
    with_descriptor.data_descriptor = true;
    let mut stored_with_descriptor = ZipFile::stored("c.txt", b"descriptor after stored data");
    stored_with_descriptor.data_descriptor = true;
    let mut with_local_extra = ZipFile::stored("d.txt", b"extra field in the local header");
    with_local_extra.local_extra = vec![0xCA, 0xFE, 4, 0, 1, 2, 3, 4];
    let files = [
        ZipFile::stored("a.txt", &text),
        ZipFile::folder("Games/"),
        ZipFile::folder("Games/Disks/"),
        with_descriptor,
        stored_with_descriptor,
        with_local_extra,
        ZipFile::deflated("Games/Disks/deep/er/e.txt", &text),
    ];
    let data = zip_with_comment(&files, b"a comment at the end of the archive");
    let archive = ZipArchive::open(&data, MANY).expect("a valid archive");
    assert_eq!(
        names(&archive),
        [
            "a.txt",
            "Games/",
            "Games/Disks/",
            "Games/Disks/b.bin",
            "c.txt",
            "d.txt",
            "Games/Disks/deep/er/e.txt"
        ]
    );
    let read = |index: usize| {
        archive
            .read(&archive.entries()[index], PLENTY)
            .expect("readable")
    };
    assert_eq!(read(0), text);
    assert_eq!(read(3), binary);
    assert_eq!(read(4), b"descriptor after stored data");
    assert_eq!(read(5), b"extra field in the local header");
    assert_eq!(read(6), text);
    assert!(archive.entries()[1].is_directory());
    assert!(archive.entries()[2].is_directory());
}

#[test]
fn empty_archive() {
    let data = zip(&[]);
    assert_eq!(data.len(), 22);
    let archive = ZipArchive::open(&data, 0).expect("a valid archive");
    assert!(archive.entries().is_empty());
}

#[test]
fn archive_comments() {
    let files = [ZipFile::stored("a", b"A")];
    // No comment, a short one, the longest one, and one that holds the
    // signature of the end record itself.
    let longest = vec![b'c'; 65_535];
    for comment in [
        &b""[..],
        b"short",
        &longest,
        b"PK\x05\x06 is not the end",
        b"PK\x05\x06",
    ] {
        let data = zip_with_comment(&files, comment);
        let archive = ZipArchive::open(&data, MANY).expect("a valid archive");
        assert_eq!(names(&archive), ["a"]);
        assert_eq!(
            archive.read(&archive.entries()[0], 1).expect("readable"),
            b"A"
        );
    }
    // A comment length that points past the end of the file hides the record.
    let mut data = zip(&files);
    let end = end_record_offset(&data);
    put_u16(&mut data, end + 20, 1);
    assert_eq!(
        ZipArchive::open(&data, MANY).err(),
        Some(ZipError::NoEndRecord)
    );
}

#[test]
fn names_that_are_not_utf8() {
    let name_with = |name: &[u8], flags: u16| {
        let mut file = ZipFile::stored("x", b"data");
        file.name = name.to_vec();
        file.flags = flags;
        let data = zip(&[file]);
        let archive = ZipArchive::open(&data, MANY).expect("a valid archive");
        let entry = &archive.entries()[0];
        assert_eq!(archive.read(entry, PLENTY).expect("readable"), b"data");
        entry.name.clone()
    };
    // Without the flag for UTF-8 a name is in code page 437 (appendix D):
    // u with two dots is $81, and $FF is a space that does not break.
    assert_eq!(name_with(b"S\x81d.adf", 0), "S\u{FC}d.adf");
    assert_eq!(name_with(b"\x80\xE1\xFF", 0), "\u{C7}\u{DF}\u{A0}");
    // Many packers write UTF-8 and leave the flag out.
    assert_eq!(name_with("S\u{FC}d.adf".as_bytes(), 0), "S\u{FC}d.adf");
    assert_eq!(name_with("S\u{FC}d.adf".as_bytes(), 0x0800), "S\u{FC}d.adf");
    // With the flag, wrong bytes are wrong bytes.
    assert_eq!(name_with(b"S\x81.adf", 0x0800), "S\u{FFFD}.adf");
}

#[test]
fn not_an_archive() {
    for data in [
        &b""[..],
        b"PK",
        b"PK\x03\x04",
        b"just some text, long enough to hold a record",
    ] {
        assert_eq!(
            ZipArchive::open(data, MANY).err(),
            Some(ZipError::NoEndRecord)
        );
    }
    assert_eq!(
        ZipArchive::open(&[0; 100_000], MANY).err(),
        Some(ZipError::NoEndRecord)
    );
}

#[test]
fn an_archive_cut_short_at_any_byte_is_an_error() {
    let built = zip_with_comment(
        &[
            ZipFile::stored("one.txt", b"one"),
            ZipFile::deflated("two.txt", &text_long()),
        ],
        b"comment",
    );
    for data in [ZIP_SMALL, &built] {
        for len in 0..data.len() {
            let result = ZipArchive::open(&data[..len], MANY);
            assert!(result.is_err(), "cut at {len} of {}", data.len());
        }
        assert!(ZipArchive::open(data, MANY).is_ok());
    }
}

#[test]
fn zip64_archives_are_recognised() {
    let files = [ZipFile::stored("a", b"A"), ZipFile::stored("b", b"B")];
    let good = zip(&files);
    let end = end_record_offset(&good);
    let directory = directory_offset(&good);

    // A ZIP64 locator in front of the end record.
    let mut data = good[..end].to_vec();
    data.extend_from_slice(b"PK\x06\x07");
    data.extend_from_slice(&[0; 16]);
    data.extend_from_slice(&good[end..]);
    assert_eq!(ZipArchive::open(&data, MANY).err(), Some(ZipError::Zip64));

    // Fields of the end record that are too small for their value.
    for (offset, width) in [(8, 2), (10, 2), (12, 4), (16, 4)] {
        let mut data = good.clone();
        data[end + offset..end + offset + width].fill(0xFF);
        assert_eq!(
            ZipArchive::open(&data, MANY).err(),
            Some(ZipError::Zip64),
            "{offset}"
        );
    }
    // The same in an entry of the directory: sizes and offset.
    for offset in [20, 24, 42] {
        let mut data = good.clone();
        put_u32(&mut data, directory + offset, u32::MAX);
        assert_eq!(
            ZipArchive::open(&data, MANY).err(),
            Some(ZipError::Zip64),
            "{offset}"
        );
    }
}

#[test]
fn split_archives_are_recognised() {
    let good = zip(&[ZipFile::stored("a", b"A"), ZipFile::stored("b", b"B")]);
    let end = end_record_offset(&good);
    // Number of this disk, disk of the directory, entries on this disk.
    for (offset, value) in [(4, 1), (6, 1), (8, 1)] {
        let mut data = good.clone();
        put_u16(&mut data, end + offset, value);
        assert_eq!(
            ZipArchive::open(&data, MANY).err(),
            Some(ZipError::Split),
            "{offset}"
        );
    }
    // An entry that starts on another disk.
    let mut data = good.clone();
    let directory = directory_offset(&good);
    put_u16(&mut data, directory + 34, 3);
    assert_eq!(ZipArchive::open(&data, MANY).err(), Some(ZipError::Split));
}

#[test]
fn the_number_of_entries_is_limited() {
    let files: Vec<ZipFile> = (0..5)
        .map(|index| ZipFile::stored(&format!("file{index}"), b"x"))
        .collect();
    let data = zip(&files);
    assert_eq!(
        ZipArchive::open(&data, 5)
            .expect("within the limit")
            .entries()
            .len(),
        5
    );
    assert_eq!(
        ZipArchive::open(&data, 4).err(),
        Some(ZipError::TooManyEntries)
    );
    assert_eq!(
        ZipArchive::open(&data, 0).err(),
        Some(ZipError::TooManyEntries)
    );
}

#[test]
fn damaged_directories() {
    let good = zip(&[
        ZipFile::stored("first", b"1"),
        ZipFile::stored("second", b"2"),
    ]);
    let end = end_record_offset(&good);
    let directory = directory_offset(&good);
    let bad = |change: &dyn Fn(&mut Vec<u8>)| {
        let mut data = good.clone();
        change(&mut data);
        ZipArchive::open(&data, MANY).err()
    };

    // The directory is said to start beyond the end record.
    assert_eq!(
        bad(&|d| put_u32(d, end + 16, end as u32 + 1)),
        Some(ZipError::BadDirectory)
    );
    // The directory is said to be longer than the room before the end record.
    assert_eq!(
        bad(&|d| put_u32(d, end + 12, 0x7FFF_FFFF)),
        Some(ZipError::BadDirectory)
    );
    // Offset and size that overflow when added.
    assert_eq!(
        bad(&|d| {
            put_u32(d, end + 16, 0xFFFF_FFF0);
            put_u32(d, end + 12, 0xFFFF_FFF0);
        }),
        Some(ZipError::BadDirectory)
    );
    // More entries than the directory can hold.
    assert_eq!(
        bad(&|d| {
            put_u16(d, end + 8, 3);
            put_u16(d, end + 10, 3);
        }),
        Some(ZipError::BadDirectory)
    );
    assert_eq!(
        bad(&|d| {
            put_u16(d, end + 8, 60_000);
            put_u16(d, end + 10, 60_000);
        }),
        Some(ZipError::BadDirectory)
    );
    // A wrong signature on the first or the second entry.
    assert_eq!(bad(&|d| d[directory] = b'Q'), Some(ZipError::BadDirectory));
    assert_eq!(
        bad(&|d| d[directory + 46 + 5 + 3] = 0),
        Some(ZipError::BadDirectory)
    );
    // A name, an extra field or a comment that runs out of the directory.
    for offset in [28, 30, 32] {
        assert_eq!(
            bad(&|d| put_u16(d, directory + offset, 0xFFF0)),
            Some(ZipError::BadDirectory),
            "{offset}"
        );
    }
    // A directory of no bytes that claims an entry.
    assert_eq!(
        bad(&|d| put_u32(d, end + 12, 0)),
        Some(ZipError::BadDirectory)
    );
}

#[test]
fn damaged_files() {
    let text = text_long();
    let files = [
        ZipFile::stored("stored", &text),
        ZipFile::deflated("deflated", &text),
    ];
    let good = zip(&files);
    let directory = directory_offset(&good);
    let second = directory + 46 + 6;
    let read = |data: &[u8], index: usize| {
        let archive = ZipArchive::open(data, MANY).expect("the directory is intact");
        archive.read(&archive.entries()[index], PLENTY)
    };
    assert_eq!(read(&good, 0).as_deref(), Ok(text.as_slice()));
    assert_eq!(read(&good, 1).as_deref(), Ok(text.as_slice()));

    // Wrong checksums in the directory.
    let mut data = good.clone();
    data[directory + 16] ^= 1;
    data[second + 16] ^= 1;
    assert_eq!(read(&data, 0), Err(ZipError::Checksum));
    assert_eq!(read(&data, 1), Err(ZipError::Checksum));

    // A changed byte in the stored data, and in the deflated data.
    let mut data = good.clone();
    data[30 + 6 + 100] ^= 0x20;
    assert_eq!(read(&data, 0), Err(ZipError::Checksum));
    assert_eq!(read(&data, 1).as_deref(), Ok(text.as_slice()));
    let deflated_start = 30 + 6 + text.len() + 30 + 8;
    // A change is noticed wherever it is, except in the unused bits that
    // pad the last byte of the stream; and data that still reads is right.
    let mut failures = 0;
    for position in deflated_start..deflated_start + files[1].payload.len() {
        let mut data = good.clone();
        data[position] ^= 0x10;
        match read(&data, 1) {
            Ok(contents) => assert_eq!(contents, text),
            Err(_) => failures += 1,
        }
    }
    assert!(
        failures >= files[1].payload.len() - 1,
        "{failures} changes noticed"
    );

    // Wrong sizes: a stored file whose two sizes differ, and deflated data
    // that gives more or less than the directory says.
    let mut data = good.clone();
    put_u32(&mut data, directory + 24, text.len() as u32 - 1);
    assert_eq!(read(&data, 0), Err(ZipError::Size));
    for wrong in [text.len() as u32 - 1, text.len() as u32 + 1, 0, 1] {
        let mut data = good.clone();
        put_u32(&mut data, second + 24, wrong);
        assert_eq!(read(&data, 1), Err(ZipError::Size), "{wrong}");
    }

    // The compressed data is said to be shorter than it is.
    let mut data = good.clone();
    put_u32(&mut data, second + 20, 10);
    assert_eq!(
        read(&data, 1),
        Err(ZipError::Inflate(InflateError::UnexpectedEnd))
    );

    // The local header is somewhere else, nowhere, or not a header.
    for offset in [1, good.len() as u32 - 10, good.len() as u32, 0xFFFF_FFF0] {
        let mut data = good.clone();
        put_u32(&mut data, second + 42, offset);
        assert_eq!(read(&data, 1), Err(ZipError::BadLocalHeader), "{offset}");
    }
    // The name in the local header is said to be very long.
    let mut data = good.clone();
    put_u16(&mut data, 26, 0xFFFF);
    assert_eq!(read(&data, 0), Err(ZipError::BadLocalHeader));
    // The data is said to reach beyond the end of the archive.
    let mut data = good.clone();
    put_u32(&mut data, second + 20, good.len() as u32);
    assert_eq!(read(&data, 1), Err(ZipError::BadLocalHeader));
}

#[test]
fn encrypted_files_and_other_methods() {
    let mut encrypted = ZipFile::stored("secret", b"not really");
    encrypted.flags = 0x0001;
    // Method 12 is bzip2, method 14 is LZMA, method 9 is "Deflate64".
    let others: Vec<ZipFile> = [1, 9, 12, 14, 99]
        .into_iter()
        .map(|method| {
            let mut file = ZipFile::stored(&format!("method{method}"), b"data");
            file.method = method;
            file
        })
        .collect();
    let mut files = vec![encrypted];
    files.extend(others);
    let data = zip(&files);
    let archive = ZipArchive::open(&data, MANY).expect("the directory is fine");
    let entries = archive.entries();
    assert!(entries[0].is_encrypted());
    assert_eq!(archive.read(&entries[0], PLENTY), Err(ZipError::Encrypted));
    assert_eq!(
        archive.read_prefix(&entries[0], 4),
        Err(ZipError::Encrypted)
    );
    for (entry, method) in entries[1..].iter().zip([1, 9, 12, 14, 99]) {
        assert_eq!(
            archive.read(entry, PLENTY),
            Err(ZipError::UnsupportedMethod(method))
        );
        assert_eq!(
            archive.read_prefix(entry, 4),
            Err(ZipError::UnsupportedMethod(method))
        );
    }
}

#[test]
fn the_size_limit() {
    let data = Random::new(7).bytes(5_000);
    let archive_data = zip(&[ZipFile::stored("s", &data), ZipFile::deflated("d", &data)]);
    let archive = ZipArchive::open(&archive_data, MANY).expect("a valid archive");
    for entry in archive.entries() {
        assert_eq!(archive.read(entry, 5_000).as_deref(), Ok(data.as_slice()));
        assert_eq!(archive.read(entry, 4_999), Err(ZipError::TooLarge));
        assert_eq!(archive.read(entry, 0), Err(ZipError::TooLarge));
    }
}

#[test]
fn a_zip_bomb_is_refused() {
    // 64 MB of zeros, deflated.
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
    let payload = writer.finish();
    let real_size = 1 + 259_999 * 258;

    let bomb = |stated_size: u32| {
        let mut file = ZipFile::stored("bomb", b"");
        file.method = 8;
        file.payload = payload.clone();
        file.uncompressed_size = stated_size;
        zip(&[file])
    };
    let limit = 4 * 1024 * 1024;

    // Honest about its size: refused without being decompressed.
    let data = bomb(real_size as u32);
    let archive = ZipArchive::open(&data, MANY).expect("the directory is fine");
    assert_eq!(
        archive.read(&archive.entries()[0], limit),
        Err(ZipError::TooLarge)
    );

    // Lying about its size: decompression stops at the stated size.
    for stated in [0, 100, 901_120] {
        let data = bomb(stated);
        let archive = ZipArchive::open(&data, MANY).expect("the directory is fine");
        assert_eq!(
            archive.read(&archive.entries()[0], limit),
            Err(ZipError::Size),
            "{stated}"
        );
        // The first bytes can still be looked at.
        assert_eq!(
            archive.read_prefix(&archive.entries()[0], 4),
            Ok(vec![0; 4])
        );
    }
}

#[test]
fn prefixes_of_files() {
    let text = text_long();
    let data = zip(&[
        ZipFile::stored("stored", &text),
        ZipFile::deflated("deflated", &text),
        ZipFile::stored("tiny", b"ab"),
        ZipFile::stored("empty", b""),
    ]);
    let archive = ZipArchive::open(&data, MANY).expect("a valid archive");
    let entries = archive.entries();
    for entry in &entries[..2] {
        assert_eq!(archive.read_prefix(entry, 0), Ok(Vec::new()));
        assert_eq!(archive.read_prefix(entry, 4), Ok(text[..4].to_vec()));
        assert_eq!(archive.read_prefix(entry, PLENTY), Ok(text.clone()));
    }
    assert_eq!(archive.read_prefix(&entries[2], 4), Ok(b"ab".to_vec()));
    assert_eq!(archive.read_prefix(&entries[3], 4), Ok(Vec::new()));
}

#[test]
fn deflated_data_made_of_stored_blocks() {
    let data = Random::new(8).bytes(70_000);
    let mut file = ZipFile::stored("blocks", &data);
    file.method = 8;
    file.payload = deflate_stored(&data);
    let archive_data = zip(&[file]);
    let archive = ZipArchive::open(&archive_data, MANY).expect("a valid archive");
    assert_eq!(archive.read(&archive.entries()[0], 70_000), Ok(data));
}

#[test]
fn files_that_share_their_data() {
    // Two directory entries that point at the same local header are read
    // twice; nothing goes wrong.
    let good = zip(&[
        ZipFile::stored("a", b"shared"),
        ZipFile::stored("b", b"shared"),
    ]);
    let directory = directory_offset(&good);
    let mut data = good.clone();
    put_u32(&mut data, directory + 46 + 1 + 42, 0);
    let archive = ZipArchive::open(&data, MANY).expect("a valid archive");
    for entry in archive.entries() {
        assert_eq!(archive.read(entry, PLENTY), Ok(b"shared".to_vec()));
    }
}
