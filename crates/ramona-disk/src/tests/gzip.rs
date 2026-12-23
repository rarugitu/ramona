//! Tests of the gzip reader.

use super::vectors::{GZIP_NAMED, GZIP_PLAIN, TEXT_SHORT, text_long};
use crate::gzip::{GzipError, MAX_MEMBERS, gunzip, is_gzip};
use crate::inflate::InflateError;
use crate::testutil::{
    BitWriter, GzipOptions, Random, Token, deflate_dynamic, deflate_fixed, deflate_stored,
    fixed_block, gzip, gzip_member,
};

const PLENTY: usize = 1 << 30;

#[test]
fn reference_files() {
    let plain = gunzip(GZIP_PLAIN, PLENTY).expect("a valid file");
    assert_eq!(plain.data, TEXT_SHORT);
    assert_eq!(plain.original_name, None);
    assert_eq!(plain.members, 1);
    assert_eq!(plain.trailing_bytes, 0);

    let named = gunzip(GZIP_NAMED, PLENTY).expect("a valid file");
    assert_eq!(named.data, text_long());
    assert_eq!(named.original_name.as_deref(), Some("Disk1.adf"));
    assert_eq!(named.members, 1);
}

#[test]
fn signature() {
    assert!(is_gzip(GZIP_PLAIN));
    assert!(is_gzip(&[0x1F, 0x8B]));
    assert!(!is_gzip(&[0x1F]));
    assert!(!is_gzip(&[]));
    assert!(!is_gzip(b"PK\x03\x04"));
    for data in [&b""[..], &[0x1F], b"plain text", &[0x8B, 0x1F, 8, 0]] {
        assert_eq!(gunzip(data, PLENTY), Err(GzipError::NotGzip));
    }
}

#[test]
fn every_combination_of_optional_header_fields() {
    let data = b"The header is the thing under test here.";
    let deflated = deflate_fixed(data);
    for bits in 0..16 {
        let options = GzipOptions {
            extra: (bits & 1 != 0).then_some(&b"\x41\x70\x04\x00abcd"[..]),
            // ISO 8859-1: the byte E9 is the letter e with an acute accent.
            name: (bits & 2 != 0).then_some(&b"D\xE9mo.adf"[..]),
            comment: (bits & 4 != 0).then_some(&b"a comment"[..]),
            header_crc: bits & 8 != 0,
        };
        let file = gzip_member(&deflated, data, &options);
        let unpacked = gunzip(&file, PLENTY).unwrap_or_else(|error| panic!("{bits}: {error}"));
        assert_eq!(unpacked.data, data);
        let expected_name = (bits & 2 != 0).then(|| "D\u{E9}mo.adf".to_owned());
        assert_eq!(unpacked.original_name, expected_name);
        assert_eq!(unpacked.trailing_bytes, 0);

        // Cut anywhere, the file is refused.
        for len in 2..file.len() {
            assert_eq!(
                gunzip(&file[..len], PLENTY),
                Err(GzipError::Truncated),
                "{bits}, {len}"
            );
        }
    }
}

#[test]
fn an_empty_extra_field_and_empty_texts() {
    let options = GzipOptions {
        extra: Some(b""),
        name: Some(b""),
        comment: Some(b""),
        header_crc: true,
    };
    let file = gzip_member(&deflate_stored(b"x"), b"x", &options);
    let unpacked = gunzip(&file, PLENTY).expect("a valid file");
    assert_eq!(unpacked.data, b"x");
    assert_eq!(unpacked.original_name.as_deref(), Some(""));
}

#[test]
fn a_wrong_header_checksum() {
    let options = GzipOptions {
        name: Some(b"name"),
        header_crc: true,
        ..GzipOptions::default()
    };
    let good = gzip_member(&deflate_fixed(b"data"), b"data", &options);
    assert!(gunzip(&good, PLENTY).is_ok());
    // The header is 10 fixed bytes, "name" and its zero, then the CRC16.
    for position in [4, 10, 15, 16] {
        let mut bad = good.clone();
        bad[position] ^= 0x01;
        assert_eq!(
            gunzip(&bad, PLENTY),
            Err(GzipError::HeaderChecksum),
            "{position}"
        );
    }
}

#[test]
fn reserved_flags_and_unknown_methods() {
    for bit in [0x20, 0x40, 0x80] {
        let mut file = GZIP_PLAIN.to_vec();
        file[3] |= bit;
        assert_eq!(gunzip(&file, PLENTY), Err(GzipError::ReservedFlags));
    }
    for method in [0, 7, 9, 255] {
        let mut file = GZIP_PLAIN.to_vec();
        file[2] = method;
        assert_eq!(
            gunzip(&file, PLENTY),
            Err(GzipError::UnsupportedMethod(method))
        );
    }
}

#[test]
fn the_text_flag_and_the_other_header_bytes_do_not_matter() {
    let mut file = GZIP_PLAIN.to_vec();
    file[3] |= 0x01; // FTEXT
    file[4..8].copy_from_slice(&[0xFF; 4]); // modification time
    file[8] = 2; // extra flags
    file[9] = 1; // operating system
    assert_eq!(gunzip(&file, PLENTY).expect("still valid").data, TEXT_SHORT);
}

#[test]
fn wrong_checksum_and_wrong_size() {
    let len = GZIP_PLAIN.len();
    // The last eight bytes are the CRC-32 and the size.
    for position in len - 8..len - 4 {
        let mut file = GZIP_PLAIN.to_vec();
        file[position] ^= 0x80;
        assert_eq!(
            gunzip(&file, PLENTY),
            Err(GzipError::Checksum),
            "{position}"
        );
    }
    for position in len - 4..len {
        let mut file = GZIP_PLAIN.to_vec();
        file[position] ^= 0x80;
        assert_eq!(gunzip(&file, PLENTY), Err(GzipError::Size), "{position}");
    }
    // A changed byte in stored data shows only in the checksum.
    let data = b"stored data is not protected by its own format";
    let mut file = gzip_member(&deflate_stored(data), data, &GzipOptions::default());
    file[10 + 5 + 7] ^= 0x04;
    assert_eq!(gunzip(&file, PLENTY), Err(GzipError::Checksum));
}

#[test]
fn damaged_compressed_data() {
    // A block of the reserved type.
    let mut file = vec![0x1F, 0x8B, 8, 0, 0, 0, 0, 0, 0, 255];
    file.push(0x07);
    file.extend_from_slice(&[0; 8]);
    assert_eq!(
        gunzip(&file, PLENTY),
        Err(GzipError::Inflate(InflateError::ReservedBlockType))
    );
}

#[test]
fn a_file_cut_short_at_any_byte_is_an_error() {
    for file in [GZIP_PLAIN, GZIP_NAMED] {
        assert_eq!(gunzip(&file[..0], PLENTY), Err(GzipError::NotGzip));
        assert_eq!(gunzip(&file[..1], PLENTY), Err(GzipError::NotGzip));
        for len in 2..file.len() {
            assert_eq!(
                gunzip(&file[..len], PLENTY),
                Err(GzipError::Truncated),
                "cut at {len}"
            );
        }
        assert!(gunzip(file, PLENTY).is_ok());
    }
}

#[test]
fn several_members() {
    let first = gzip_member(
        &deflate_fixed(b"first, "),
        b"first, ",
        &GzipOptions {
            name: Some(b"one"),
            ..GzipOptions::default()
        },
    );
    let second = gzip_member(
        &deflate_dynamic(b"second, "),
        b"second, ",
        &GzipOptions {
            name: Some(b"two"),
            ..GzipOptions::default()
        },
    );
    let third = gzip(b"third");
    let file = [first.as_slice(), &second, &third].concat();
    let unpacked = gunzip(&file, PLENTY).expect("a valid file");
    assert_eq!(unpacked.data, b"first, second, third");
    assert_eq!(unpacked.members, 3);
    assert_eq!(unpacked.original_name.as_deref(), Some("one"));
    assert_eq!(unpacked.trailing_bytes, 0);

    // The limit holds for the members together.
    assert!(gunzip(&file, 20).is_ok());
    assert_eq!(gunzip(&file, 19), Err(GzipError::TooLarge));
    assert_eq!(gunzip(&file, 7), Err(GzipError::TooLarge));

    // A damaged later member spoils the file.
    let mut damaged = file.clone();
    let last = damaged.len() - 1;
    damaged[last] ^= 1;
    assert_eq!(gunzip(&damaged, PLENTY), Err(GzipError::Size));
}

#[test]
fn bytes_after_the_last_member_are_ignored() {
    let mut file = GZIP_PLAIN.to_vec();
    file.extend_from_slice(&[0; 100]);
    let unpacked = gunzip(&file, PLENTY).expect("a valid file");
    assert_eq!(unpacked.data, TEXT_SHORT);
    assert_eq!(unpacked.members, 1);
    assert_eq!(unpacked.trailing_bytes, 100);

    let mut file = GZIP_PLAIN.to_vec();
    file.push(0x1F);
    assert_eq!(
        gunzip(&file, PLENTY).expect("a valid file").trailing_bytes,
        1
    );
}

#[test]
fn empty_content() {
    let file = gzip(b"");
    let unpacked = gunzip(&file, 0).expect("a valid file");
    assert_eq!(unpacked.data, b"");
    assert_eq!(unpacked.members, 1);
}

#[test]
fn the_output_limit() {
    let data = Random::new(5).bytes(10_000);
    for deflated in [
        deflate_stored(&data),
        deflate_fixed(&data),
        deflate_dynamic(&data),
    ] {
        let file = gzip_member(&deflated, &data, &GzipOptions::default());
        assert_eq!(gunzip(&file, 10_000).expect("fits exactly").data, data);
        assert_eq!(gunzip(&file, 9_999), Err(GzipError::TooLarge));
        assert_eq!(gunzip(&file, 0), Err(GzipError::TooLarge));
    }
}

#[test]
fn a_gzip_bomb_stops_at_the_limit() {
    // 64 MB of zeros in a file of about 420 KB. The trailer does not matter:
    // the reader gives up long before it gets there.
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
    let mut file = vec![0x1F, 0x8B, 8, 0, 0, 0, 0, 0, 0, 255];
    file.extend_from_slice(&writer.finish());
    file.extend_from_slice(&[0; 8]);
    assert!(file.len() < 450_000);
    assert_eq!(gunzip(&file, 4 * 1024 * 1024), Err(GzipError::TooLarge));
}

#[test]
fn a_file_of_too_many_members_is_refused() {
    let mut file = gzip(b"data");
    for _ in 1..MAX_MEMBERS {
        file.extend_from_slice(&gzip(b""));
    }
    let unpacked = gunzip(&file, 4).unwrap();
    assert_eq!(
        (unpacked.data.as_slice(), unpacked.members),
        (&b"data"[..], MAX_MEMBERS)
    );
    file.extend_from_slice(&gzip(b""));
    assert_eq!(gunzip(&file, 4), Err(GzipError::TooManyMembers));
}
