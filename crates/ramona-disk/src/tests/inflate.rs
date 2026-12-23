//! Tests of the DEFLATE decoder.

use super::vectors::{
    DEFLATE_DYNAMIC, DEFLATE_FIXED, DEFLATE_HUFFMAN_ONLY, DEFLATE_STORED, TEXT_LONG_UNIT,
    TEXT_SHORT, text_long,
};
use crate::inflate::{
    CODE_LENGTH_ORDER, DISTANCE_BASE, DISTANCE_EXTRA_BITS, FREE_BLOCKS, InflateError, inflate,
    inflate_prefix,
};
use crate::testutil::{
    BitWriter, Random, Token, deflate_dynamic, deflate_fixed, deflate_stored, dynamic_block,
    dynamic_block_with, fixed_block, lengths_for, literal_tokens, stored_block, tokens_of,
    write_code_lengths,
};

/// A limit that no test output comes near.
const PLENTY: usize = 1 << 30;

/// What a list of tokens stands for, worked out the slow and obvious way.
fn expand(tokens: &[Token]) -> Vec<u8> {
    let mut output = Vec::new();
    for &token in tokens {
        match token {
            Token::Literal(byte) => output.push(byte),
            Token::Match { length, distance } => {
                for _ in 0..length {
                    output.push(output[output.len() - distance]);
                }
            }
        }
    }
    output
}

fn inflate_all(stream: &[u8]) -> Vec<u8> {
    let inflated = inflate(stream, PLENTY).expect("a valid stream");
    assert_eq!(inflated.consumed, stream.len(), "the whole stream is used");
    inflated.data
}

fn fixed_stream(tokens: &[Token]) -> Vec<u8> {
    let mut writer = BitWriter::new();
    fixed_block(&mut writer, tokens, true);
    writer.finish()
}

fn dynamic_stream(tokens: &[Token]) -> Vec<u8> {
    let mut writer = BitWriter::new();
    dynamic_block(&mut writer, tokens, true);
    writer.finish()
}

// ---------------------------------------------------------------------------
// Streams from a standard tool
// ---------------------------------------------------------------------------

#[test]
fn reference_stream_with_fixed_codes() {
    assert_eq!(inflate_all(DEFLATE_FIXED), TEXT_SHORT);
}

#[test]
fn reference_stream_with_dynamic_codes() {
    assert_eq!(inflate_all(DEFLATE_DYNAMIC), text_long());
}

#[test]
fn reference_stream_of_stored_blocks() {
    assert_eq!(inflate_all(DEFLATE_STORED), TEXT_SHORT);
}

#[test]
fn reference_stream_without_distance_codes() {
    assert_eq!(inflate_all(DEFLATE_HUFFMAN_ONLY), TEXT_LONG_UNIT);
}

// ---------------------------------------------------------------------------
// Streams built by hand
// ---------------------------------------------------------------------------

#[test]
fn the_shortest_streams() {
    // A final block of type 1 that holds only the end-of-block code:
    // bits 1, then 1 0 (type 1, lowest bit first), then seven zeros.
    assert_eq!(inflate_all(&[0x03, 0x00]), b"");
    // The same with the literal "a" (code 1001 0001) in front of the end.
    assert_eq!(inflate_all(&[0x4B, 0x04, 0x00]), b"a");
    // A final stored block of no bytes: header bits, then LEN 0 and NLEN.
    assert_eq!(inflate_all(&[0x01, 0x00, 0x00, 0xFF, 0xFF]), b"");
}

#[test]
fn hand_built_fixed_block_with_a_copy() {
    // "a", then "copy 9 bytes from 1 back": ten letters "a".
    let mut writer = BitWriter::new();
    writer.bits(1, 1); // final block
    writer.bits(1, 2); // fixed Huffman codes
    writer.code(0x30 + u32::from(b'a'), 8); // literals 0 to 143: 8 bits from 00110000
    writer.code(263 - 256, 7); // length code 263 (length 9): 7 bits from 0000000
    writer.code(0, 5); // distance code 0 (distance 1)
    writer.code(0, 7); // end of block
    assert_eq!(inflate_all(&writer.finish()), b"aaaaaaaaaa");
}

#[test]
fn hand_built_fixed_block_with_nine_bit_literals_and_extra_bits() {
    // Literals 144 to 255 have 9 bits from 110010000. Length 13 is code 266
    // with one extra bit; distance 5 is code 4 with one extra bit.
    let mut writer = BitWriter::new();
    writer.bits(1, 1);
    writer.bits(1, 2);
    for byte in [200u32, 255, 144, 201, 202, 203] {
        writer.code(0x190 + (byte - 144), 9);
    }
    writer.code(266 - 256, 7); // lengths 13 and 14
    writer.bits(0, 1); // 13
    writer.code(4, 5); // distances 5 and 6
    writer.bits(0, 1); // 5
    writer.code(0, 7);
    let mut expected = vec![200u8, 255, 144, 201, 202, 203];
    for _ in 0..13 {
        expected.push(expected[expected.len() - 5]);
    }
    assert_eq!(inflate_all(&writer.finish()), expected);
}

#[test]
fn hand_built_dynamic_block() {
    // Three symbols in use: "a" (1 bit), "b" and the end of the block
    // (2 bits each). No distance codes.
    let mut literals = [0u8; 257];
    literals[usize::from(b'a')] = 1;
    literals[usize::from(b'b')] = 2;
    literals[256] = 2;
    let mut writer = BitWriter::new();
    writer.bits(1, 1);
    writer.bits(2, 2); // dynamic Huffman codes
    write_code_lengths(&mut writer, &literals, &[0]);
    writer.code(0b0, 1); // a
    writer.code(0b10, 2); // b
    writer.code(0b0, 1); // a
    writer.code(0b0, 1); // a
    writer.code(0b10, 2); // b
    writer.code(0b11, 2); // end of block
    assert_eq!(inflate_all(&writer.finish()), b"abaab");
}

#[test]
fn stored_blocks() {
    let data = Random::new(1).bytes(200_000);
    let stream = deflate_stored(&data);
    // Four blocks: three of 65,535 bytes and a short one, 5 bytes of header each.
    assert_eq!(stream.len(), data.len() + 4 * 5);
    assert_eq!(inflate_all(&stream), data);
    assert_eq!(inflate_all(&deflate_stored(b"")), b"");
    assert_eq!(inflate_all(&deflate_stored(b"x")), b"x");
}

#[test]
fn copies_that_overlap_their_own_output() {
    for distance in [1, 2, 3, 5, 7, 31, 257, 258] {
        let seed = Random::new(distance as u64).bytes(distance);
        let mut tokens = literal_tokens(&seed);
        for length in [3, 4, 10, 100, 257, 258] {
            tokens.push(Token::Match { length, distance });
        }
        let expected = expand(&tokens);
        assert_eq!(
            inflate_all(&fixed_stream(&tokens)),
            expected,
            "distance {distance}"
        );
        assert_eq!(
            inflate_all(&dynamic_stream(&tokens)),
            expected,
            "distance {distance}"
        );
    }
}

#[test]
fn every_length_and_every_distance_code() {
    // 32,768 literals to copy from, then a copy of every possible length,
    // with distances that go through the smallest and the largest distance
    // of every distance code.
    let mut tokens = literal_tokens(&Random::new(2).bytes(32_768));
    let mut distances = Vec::new();
    for (&base, &extra_bits) in DISTANCE_BASE.iter().zip(&DISTANCE_EXTRA_BITS) {
        distances.push(usize::from(base));
        distances.push(usize::from(base) + (1usize << extra_bits) - 1);
    }
    assert_eq!(distances.last(), Some(&32_768));
    for (index, length) in (3..=258).enumerate() {
        let distance = distances[index % distances.len()];
        tokens.push(Token::Match { length, distance });
    }
    let expected = expand(&tokens);
    assert_eq!(inflate_all(&fixed_stream(&tokens)), expected);
    assert_eq!(inflate_all(&dynamic_stream(&tokens)), expected);
}

#[test]
fn every_byte_value_as_a_literal() {
    let data: Vec<u8> = (0..=255).collect();
    let tokens = literal_tokens(&data);
    assert_eq!(inflate_all(&fixed_stream(&tokens)), data);
    assert_eq!(inflate_all(&dynamic_stream(&tokens)), data);
}

#[test]
fn text_survives_every_kind_of_block() {
    let text = text_long();
    assert_eq!(inflate_all(&deflate_stored(&text)), text);
    assert_eq!(inflate_all(&deflate_fixed(&text)), text);
    assert_eq!(inflate_all(&deflate_dynamic(&text)), text);
    // The search for repetitions found some, so the test covers copies.
    assert!(
        tokens_of(&text)
            .iter()
            .any(|token| matches!(token, Token::Match { .. }))
    );
    assert!(deflate_dynamic(&text).len() < text.len());
}

#[test]
fn blocks_of_different_kinds_in_one_stream() {
    let parts: [&[u8]; 5] = [
        b"stored first, ",
        b"then fixed, ",
        b"then dynamic, ",
        b"",
        b"stored.",
    ];
    let mut writer = BitWriter::new();
    stored_block(&mut writer, parts[0], false);
    fixed_block(&mut writer, &literal_tokens(parts[1]), false);
    dynamic_block(&mut writer, &literal_tokens(parts[2]), false);
    // An empty fixed block, and a stored block that starts in mid-byte.
    fixed_block(&mut writer, &[], false);
    stored_block(&mut writer, parts[4], true);
    assert_eq!(inflate_all(&writer.finish()), parts.concat());
}

#[test]
fn a_copy_may_reach_back_into_an_earlier_block() {
    let mut writer = BitWriter::new();
    stored_block(&mut writer, b"abcdefgh", false);
    fixed_block(
        &mut writer,
        &[Token::Match {
            length: 16,
            distance: 8,
        }],
        false,
    );
    dynamic_block(
        &mut writer,
        &[Token::Match {
            length: 5,
            distance: 24,
        }],
        true,
    );
    assert_eq!(
        inflate_all(&writer.finish()),
        b"abcdefghabcdefghabcdefghabcde"
    );
}

#[test]
fn dynamic_codes_of_every_length_up_to_fifteen_bits() {
    // Sixteen symbols with code lengths 1, 2, 3, ..., 14, 15, 15: the most
    // lopsided code there is. The end of the block has one of the 15-bit codes.
    let letters = b"abcdefghijklmno";
    let mut literals = vec![0u8; 257];
    for (index, &letter) in letters.iter().enumerate() {
        literals[usize::from(letter)] = index as u8 + 1;
    }
    literals[256] = 15;
    let mut random = Random::new(3);
    let data: Vec<u8> = (0..2_000)
        .map(|_| letters[random.below(letters.len())])
        .collect();
    let mut writer = BitWriter::new();
    dynamic_block_with(&mut writer, &literal_tokens(&data), &literals, &[0], true);
    assert_eq!(inflate_all(&writer.finish()), data);
}

#[test]
fn a_block_with_a_single_distance_code() {
    // All copies use distance 1, so one distance code is in use and it has a
    // code of one bit (section 3.2.7 of RFC 1951).
    let tokens = [
        Token::Literal(b'z'),
        Token::Match {
            length: 3,
            distance: 1,
        },
        Token::Literal(b'y'),
        Token::Match {
            length: 200,
            distance: 1,
        },
    ];
    let (_, distances) = lengths_for(&tokens);
    assert_eq!(distances.iter().filter(|&&length| length != 0).count(), 1);
    assert_eq!(inflate_all(&dynamic_stream(&tokens)), expand(&tokens));
}

#[test]
fn data_after_the_stream_is_left_alone() {
    for stream in [DEFLATE_FIXED, DEFLATE_DYNAMIC, DEFLATE_STORED] {
        let mut longer = stream.to_vec();
        longer.extend_from_slice(b"trailer of the container");
        let inflated = inflate(&longer, PLENTY).expect("a valid stream");
        assert_eq!(inflated.consumed, stream.len());
        assert_eq!(inflated.data, inflate_all(stream));
    }
}

// ---------------------------------------------------------------------------
// Limits
// ---------------------------------------------------------------------------

#[test]
fn the_output_limit_is_exact() {
    let text = text_long();
    for stream in [
        deflate_stored(&text),
        deflate_fixed(&text),
        deflate_dynamic(&text),
        fixed_stream(&literal_tokens(&text)),
    ] {
        assert_eq!(
            inflate(&stream, text.len()).expect("fits exactly").data,
            text
        );
        for limit in [0, 1, text.len() / 2, text.len() - 1] {
            assert_eq!(
                inflate(&stream, limit),
                Err(InflateError::OutputTooLarge),
                "{limit}"
            );
        }
    }
    // An empty stream fits into no room at all.
    assert_eq!(inflate(&[0x03, 0x00], 0).expect("empty").data, b"");
}

#[test]
fn a_deflate_bomb_stops_at_the_limit() {
    // One zero byte and 300,000 copies of 258 bytes, at 13 bits each: 77 MB
    // from less than 500 KB.
    let mut tokens = vec![Token::Literal(0)];
    tokens.resize(
        300_001,
        Token::Match {
            length: 258,
            distance: 1,
        },
    );
    let stream = fixed_stream(&tokens);
    assert!(stream.len() < 500_000);
    let limit = 4 * 1024 * 1024;
    assert_eq!(inflate(&stream, limit), Err(InflateError::OutputTooLarge));
    assert_eq!(inflate(&stream, 0), Err(InflateError::OutputTooLarge));
    // The beginning can still be looked at.
    assert_eq!(inflate_prefix(&stream, 4), Ok(vec![0; 4]));
}

#[test]
fn prefixes_of_the_output() {
    let text = text_long();
    for stream in [
        deflate_stored(&text),
        deflate_fixed(&text),
        deflate_dynamic(&text),
        DEFLATE_DYNAMIC.to_vec(),
    ] {
        for len in [
            0,
            1,
            2,
            3,
            4,
            5,
            100,
            text.len() - 1,
            text.len(),
            text.len() + 1,
            PLENTY,
        ] {
            let prefix = inflate_prefix(&stream, len).expect("a valid stream");
            assert_eq!(prefix, text[..len.min(text.len())], "prefix of {len}");
        }
    }
    // Nothing behind the wanted bytes is looked at: a stream that is cut
    // short still gives its beginning.
    let stream = deflate_fixed(&text);
    assert_eq!(
        inflate_prefix(&stream[..stream.len() / 2], 4),
        Ok(text[..4].to_vec())
    );
    assert_eq!(inflate_prefix(&[], 0), Ok(Vec::new()));
    assert_eq!(inflate_prefix(&[], 1), Err(InflateError::UnexpectedEnd));
}

// ---------------------------------------------------------------------------
// Malformed streams
// ---------------------------------------------------------------------------

#[test]
fn a_stream_cut_short_at_any_byte_is_an_error() {
    let text = text_long();
    let built = [
        deflate_stored(&text),
        deflate_fixed(&text),
        deflate_dynamic(&text),
    ];
    let streams = [
        DEFLATE_FIXED,
        DEFLATE_DYNAMIC,
        DEFLATE_STORED,
        DEFLATE_HUFFMAN_ONLY,
    ]
    .into_iter()
    .chain(built.iter().map(Vec::as_slice));
    for stream in streams {
        for len in 0..stream.len() {
            assert_eq!(
                inflate(&stream[..len], PLENTY),
                Err(InflateError::UnexpectedEnd),
                "cut at {len} of {}",
                stream.len()
            );
        }
    }
}

#[test]
fn reserved_block_type() {
    // Final block, type 3.
    assert_eq!(
        inflate(&[0x07], PLENTY),
        Err(InflateError::ReservedBlockType)
    );
    // Not final, type 3.
    assert_eq!(
        inflate(&[0x06, 0, 0, 0], PLENTY),
        Err(InflateError::ReservedBlockType)
    );
}

#[test]
fn stored_block_with_bad_lengths() {
    // LEN 5, NLEN not its complement.
    assert_eq!(
        inflate(&[0x01, 0x05, 0x00, 0x00, 0x00, 1, 2, 3, 4, 5], PLENTY),
        Err(InflateError::StoredLengthMismatch)
    );
    assert_eq!(
        inflate(&[0x01, 0x05, 0x00, 0xFB, 0xFF, 1, 2, 3, 4, 5], PLENTY),
        Err(InflateError::StoredLengthMismatch)
    );
    // Correct lengths, but only two of the five bytes are there.
    assert_eq!(
        inflate(&[0x01, 0x05, 0x00, 0xFA, 0xFF, 1, 2], PLENTY),
        Err(InflateError::UnexpectedEnd)
    );
    assert_eq!(
        inflate(&[0x01, 0x05, 0x00, 0xFA, 0xFF, 1, 2, 3, 4, 5], PLENTY).map(|i| i.data),
        Ok(vec![1, 2, 3, 4, 5])
    );
}

#[test]
fn a_distance_before_the_start_of_the_output() {
    let first = [Token::Match {
        length: 3,
        distance: 1,
    }];
    assert_eq!(
        inflate(&fixed_stream(&first), PLENTY),
        Err(InflateError::DistanceTooFar)
    );
    let tokens = [
        Token::Literal(1),
        Token::Literal(2),
        Token::Match {
            length: 3,
            distance: 3,
        },
    ];
    assert_eq!(
        inflate(&fixed_stream(&tokens), PLENTY),
        Err(InflateError::DistanceTooFar)
    );
    assert_eq!(
        inflate(&dynamic_stream(&tokens), PLENTY),
        Err(InflateError::DistanceTooFar)
    );
    assert_eq!(
        inflate_prefix(&fixed_stream(&tokens), 3),
        Err(InflateError::DistanceTooFar)
    );
}

#[test]
fn codes_that_the_format_does_not_use() {
    // Length codes 286 and 287 exist in the fixed code (8 bits from
    // 11000000 for 280 to 287) but have no meaning.
    for symbol in [286u32, 287] {
        let mut writer = BitWriter::new();
        writer.bits(1, 1);
        writer.bits(1, 2);
        writer.code(0x30, 8); // one literal, so that a copy would be possible
        writer.code(0xC0 + (symbol - 280), 8);
        writer.code(0, 5);
        writer.code(0, 7);
        assert_eq!(
            inflate(&writer.finish(), PLENTY),
            Err(InflateError::InvalidCode)
        );
    }
    // Distance codes 30 and 31 likewise.
    for distance_code in [30u32, 31] {
        let mut writer = BitWriter::new();
        writer.bits(1, 1);
        writer.bits(1, 2);
        writer.code(0x30, 8);
        writer.code(257 - 256, 7); // length 3
        writer.code(distance_code, 5);
        writer.code(0, 7);
        assert_eq!(
            inflate(&writer.finish(), PLENTY),
            Err(InflateError::InvalidCode)
        );
    }
}

/// Starts a dynamic block by hand: the three counts, then the lengths of
/// the code length code. `code_length_lengths` is indexed by symbol.
fn dynamic_header(
    literal_count: u32,
    distance_count: u32,
    code_length_lengths: &[u8; 19],
) -> BitWriter {
    let mut writer = BitWriter::new();
    writer.bits(1, 1);
    writer.bits(2, 2);
    writer.bits(literal_count - 257, 5);
    writer.bits(distance_count - 1, 5);
    writer.bits(19 - 4, 4);
    for &symbol in &CODE_LENGTH_ORDER {
        writer.bits(u32::from(code_length_lengths[symbol]), 3);
    }
    writer
}

/// A code length code in which the symbols 0 to 15 have 5 bits and the
/// three repeat symbols 4 bits: together these use up all codes. The
/// repeat symbols get the codes 0000, 0001 and 0010, and the symbol `n`
/// gets the code 00110 + n.
const PLAIN_CODE_LENGTH_CODE: [u8; 19] = [5, 5, 5, 5, 5, 5, 5, 5, 5, 5, 5, 5, 5, 5, 5, 5, 4, 4, 4];

fn write_length(writer: &mut BitWriter, length: u32) {
    writer.code(0b00110 + length, 5);
}

#[test]
fn hand_written_code_lengths_work() {
    // The helper above, used correctly: "a" and the end of the block with
    // one bit each, written as 97 zeros, a one, 158 zeros, a one.
    let mut writer = dynamic_header(257, 1, &PLAIN_CODE_LENGTH_CODE);
    writer.code(0b0010, 4); // symbol 18: 11 to 138 zeros
    writer.bits(97 - 11, 7);
    write_length(&mut writer, 1);
    writer.code(0b0010, 4);
    writer.bits(138 - 11, 7);
    writer.code(0b0001, 4); // symbol 17: 3 to 10 zeros
    writer.bits(10 - 3, 3);
    writer.code(0b0001, 4);
    writer.bits(10 - 3, 3);
    write_length(&mut writer, 1); // the end of the block
    write_length(&mut writer, 0); // the one distance code: unused
    writer.code(0, 1); // a
    writer.code(0, 1); // a
    writer.code(1, 1); // end
    assert_eq!(inflate_all(&writer.finish()), b"aa");
}

#[test]
fn too_many_codes_announced() {
    for literal_count in [287, 288] {
        let writer = dynamic_header(literal_count, 1, &PLAIN_CODE_LENGTH_CODE);
        let mut stream = writer.finish();
        stream.extend_from_slice(&[0; 64]);
        assert_eq!(inflate(&stream, PLENTY), Err(InflateError::BadCodeLengths));
    }
    for distance_count in [31, 32] {
        let writer = dynamic_header(257, distance_count, &PLAIN_CODE_LENGTH_CODE);
        let mut stream = writer.finish();
        stream.extend_from_slice(&[0; 64]);
        assert_eq!(inflate(&stream, PLENTY), Err(InflateError::BadCodeLengths));
    }
}

#[test]
fn a_code_length_code_that_asks_for_too_many_codes() {
    // Nineteen codes of one bit cannot exist.
    let mut stream = dynamic_header(257, 1, &[1; 19]).finish();
    stream.extend_from_slice(&[0; 64]);
    assert_eq!(inflate(&stream, PLENTY), Err(InflateError::BadCodeLengths));
    // Three codes of one bit neither.
    let mut lengths = [0u8; 19];
    lengths[..3].fill(1);
    let mut stream = dynamic_header(257, 1, &lengths).finish();
    stream.extend_from_slice(&[0; 64]);
    assert_eq!(inflate(&stream, PLENTY), Err(InflateError::BadCodeLengths));
}

#[test]
fn a_repeat_with_nothing_to_repeat() {
    let mut writer = dynamic_header(257, 1, &PLAIN_CODE_LENGTH_CODE);
    writer.code(0b0000, 4); // symbol 16: repeat the previous length
    writer.bits(0, 2);
    let mut stream = writer.finish();
    stream.extend_from_slice(&[0; 64]);
    assert_eq!(inflate(&stream, PLENTY), Err(InflateError::BadCodeLengths));
}

#[test]
fn a_repeat_that_runs_past_the_last_code() {
    // 258 lengths are wanted. 138 + 119 zeros leave room for one more, and
    // a repeat of three is two too many.
    let mut writer = dynamic_header(257, 1, &PLAIN_CODE_LENGTH_CODE);
    writer.code(0b0010, 4);
    writer.bits(138 - 11, 7);
    writer.code(0b0010, 4);
    writer.bits(119 - 11, 7);
    writer.code(0b0001, 4);
    writer.bits(0, 3);
    let mut stream = writer.finish();
    stream.extend_from_slice(&[0; 64]);
    assert_eq!(inflate(&stream, PLENTY), Err(InflateError::BadCodeLengths));
}

#[test]
fn a_block_without_an_end_code() {
    // "a" has a code and the end of the block has none.
    let mut literals = vec![0u8; 257];
    literals[usize::from(b'a')] = 1;
    let mut writer = BitWriter::new();
    writer.bits(1, 1);
    writer.bits(2, 2);
    write_code_lengths(&mut writer, &literals, &[0]);
    let mut stream = writer.finish();
    stream.extend_from_slice(&[0; 64]);
    assert_eq!(inflate(&stream, PLENTY), Err(InflateError::BadCodeLengths));
}

#[test]
fn literal_codes_that_ask_for_too_many_codes() {
    // Three symbols of one bit.
    let mut literals = vec![0u8; 257];
    literals[0] = 1;
    literals[1] = 1;
    literals[256] = 1;
    let mut writer = BitWriter::new();
    writer.bits(1, 1);
    writer.bits(2, 2);
    write_code_lengths(&mut writer, &literals, &[0]);
    let mut stream = writer.finish();
    stream.extend_from_slice(&[0; 64]);
    assert_eq!(inflate(&stream, PLENTY), Err(InflateError::BadCodeLengths));

    // The same for the distance codes.
    let mut literals = vec![0u8; 257];
    literals[256] = 1;
    let mut writer = BitWriter::new();
    writer.bits(1, 1);
    writer.bits(2, 2);
    write_code_lengths(&mut writer, &literals, &[1, 1, 1]);
    let mut stream = writer.finish();
    stream.extend_from_slice(&[0; 64]);
    assert_eq!(inflate(&stream, PLENTY), Err(InflateError::BadCodeLengths));
}

#[test]
fn a_bit_pattern_that_is_no_code() {
    // Only the end of the block has a code, of one bit: 0. A 1 bit is not a
    // code of any symbol, however many bits follow.
    let mut literals = vec![0u8; 257];
    literals[256] = 1;
    let mut writer = BitWriter::new();
    writer.bits(1, 1);
    writer.bits(2, 2);
    write_code_lengths(&mut writer, &literals, &[0]);
    writer.bits(1, 1);
    let mut stream = writer.finish();
    stream.extend_from_slice(&[0xFF; 8]);
    assert_eq!(inflate(&stream, PLENTY), Err(InflateError::InvalidCode));
}

#[test]
fn a_copy_in_a_block_without_distance_codes() {
    // "a", a length code and the end of the block have codes, but no
    // distance code has one.
    let mut literals = vec![0u8; 258];
    literals[usize::from(b'a')] = 1;
    literals[256] = 2;
    literals[257] = 2;
    let mut writer = BitWriter::new();
    writer.bits(1, 1);
    writer.bits(2, 2);
    write_code_lengths(&mut writer, &literals, &[0]);
    writer.code(0b0, 1); // a
    writer.code(0b11, 2); // length 3
    let mut stream = writer.finish();
    stream.extend_from_slice(&[0; 8]);
    assert_eq!(inflate(&stream, PLENTY), Err(InflateError::InvalidCode));
}

#[test]
fn random_bytes_never_panic() {
    let mut random = Random::new(4);
    let mut failures = 0;
    for _ in 0..20_000 {
        let len = random.below(64);
        let input = random.bytes(len);
        match inflate(&input, 1 << 20) {
            Ok(inflated) => {
                assert!(inflated.consumed <= input.len());
                assert!(inflated.data.len() <= 1 << 20);
            }
            Err(_) => failures += 1,
        }
        if let Ok(prefix) = inflate_prefix(&input, 16) {
            assert!(prefix.len() <= 16);
        }
    }
    // Nearly all random input is invalid; the count shows the loop did work.
    assert!(failures > 10_000);
}

#[test]
fn a_stream_of_far_more_blocks_than_its_output_needs_is_refused() {
    let stream = |empty: usize, data: &[u8]| {
        let mut writer = BitWriter::new();
        for _ in 0..empty {
            fixed_block(&mut writer, &[], false);
        }
        fixed_block(&mut writer, &literal_tokens(data), true);
        writer.finish()
    };
    assert_eq!(inflate_all(&stream(FREE_BLOCKS - 1, b"data")), b"data");
    let many = stream(FREE_BLOCKS, b"data");
    assert_eq!(inflate(&many, PLENTY), Err(InflateError::TooManyBlocks));
    assert_eq!(inflate_prefix(&many, 4), Err(InflateError::TooManyBlocks));

    // A packer that ends its blocks after each sector, with an empty block
    // behind it, is read.
    let sector = [0x5A; 512];
    let mut writer = BitWriter::new();
    for _ in 0..1760 {
        stored_block(&mut writer, &sector, false);
        stored_block(&mut writer, &[], false);
    }
    stored_block(&mut writer, &[], true);
    assert_eq!(inflate_all(&writer.finish()).len(), 1760 * 512);
}
