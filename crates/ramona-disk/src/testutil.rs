//! Helpers for the tests: a pseudo-random generator, a small DEFLATE
//! encoder, writers of gzip files and ZIP archives, and made-up disk images.
//!
//! No disk image, archive or other file is stored in the repository for the
//! tests. Everything is built here, in memory, when a test runs. The encoder
//! is written from the same specifications as the decoder (RFC 1951,
//! RFC 1952 and PKWARE's APPNOTE) and exists only to produce test input: it
//! is simple, not good.

use crate::adf::{ADF_SIZE, SECTOR_SIZE};
use crate::amigados::ROOT_BLOCK;
use crate::crc32::crc32;
use crate::inflate::{
    CODE_LENGTH_ORDER, DISTANCE_BASE, DISTANCE_EXTRA_BITS, LENGTH_BASE, LENGTH_EXTRA_BITS,
};

// ---------------------------------------------------------------------------
// Pseudo-random numbers
// ---------------------------------------------------------------------------

/// A deterministic pseudo-random generator (xorshift with 64 bits of state),
/// so that every run of the tests sees the same data.
pub struct Random(u64);

impl Random {
    pub fn new(seed: u64) -> Self {
        Random(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1)
    }

    pub fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    /// A number from 0 up to, but not including, `bound`.
    pub fn below(&mut self, bound: usize) -> usize {
        ((self.next() >> 16) % bound as u64) as usize
    }

    pub fn byte(&mut self) -> u8 {
        (self.next() >> 32) as u8
    }

    pub fn bytes(&mut self, len: usize) -> Vec<u8> {
        (0..len).map(|_| self.byte()).collect()
    }
}

// ---------------------------------------------------------------------------
// A DEFLATE encoder for test input (RFC 1951)
// ---------------------------------------------------------------------------

/// Writes bits into bytes, starting at the least significant bit of each
/// byte (RFC 1951, section 3.1.1).
#[derive(Default)]
pub struct BitWriter {
    bytes: Vec<u8>,
    /// How many bits of the last byte are in use; 0 means a byte boundary.
    used: u32,
}

impl BitWriter {
    pub fn new() -> Self {
        BitWriter::default()
    }

    fn bit(&mut self, bit: u32) {
        if self.used == 0 {
            self.bytes.push(0);
        }
        let last = self.bytes.last_mut().expect("a byte was pushed");
        *last |= ((bit & 1) as u8) << self.used;
        self.used = (self.used + 1) % 8;
    }

    /// Writes the lowest `count` bits of `value` as a number: lowest bit
    /// first.
    pub fn bits(&mut self, value: u32, count: u32) {
        for index in 0..count {
            self.bit(value >> index);
        }
    }

    /// Writes a Huffman code of `length` bits: highest bit first.
    pub fn code(&mut self, code: u32, length: u32) {
        for index in (0..length).rev() {
            self.bit(code >> index);
        }
    }

    /// Moves on to the next byte boundary.
    pub fn align(&mut self) {
        self.used = 0;
    }

    /// Writes whole bytes at a byte boundary.
    pub fn bytes(&mut self, bytes: &[u8]) {
        assert_eq!(self.used, 0, "not at a byte boundary");
        self.bytes.extend_from_slice(bytes);
    }

    pub fn finish(self) -> Vec<u8> {
        self.bytes
    }
}

/// Assigns the canonical Huffman codes for the given code lengths: the
/// algorithm of RFC 1951, section 3.2.2.
pub fn canonical_codes(lengths: &[u8]) -> Vec<u32> {
    let mut count = [0u32; 16];
    for &length in lengths {
        count[usize::from(length)] += 1;
    }
    count[0] = 0;
    let mut next_code = [0u32; 16];
    let mut code = 0;
    for bits in 1..16 {
        code = (code + count[bits - 1]) << 1;
        next_code[bits] = code;
    }
    lengths
        .iter()
        .map(|&length| {
            let slot = &mut next_code[usize::from(length)];
            let code = *slot;
            if length != 0 {
                *slot += 1;
            }
            code
        })
        .collect()
}

/// One element of compressed data: a byte, or a copy of earlier output.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Token {
    Literal(u8),
    Match { length: usize, distance: usize },
}

/// Every byte as a literal: no compression at all.
pub fn literal_tokens(data: &[u8]) -> Vec<Token> {
    data.iter().map(|&byte| Token::Literal(byte)).collect()
}

/// A simple greedy search for repetitions: at each position the last place
/// where the same three bytes occurred is tried.
pub fn tokens_of(data: &[u8]) -> Vec<Token> {
    let mut last_seen = vec![usize::MAX; 1 << 13];
    let mut tokens = Vec::new();
    let mut position = 0;
    while position < data.len() {
        let mut found = None;
        if position + 3 <= data.len() {
            let key = ((usize::from(data[position]) << 5)
                ^ (usize::from(data[position + 1]) << 2)
                ^ (usize::from(data[position + 2]) * 31))
                & (last_seen.len() - 1);
            let candidate = last_seen[key];
            last_seen[key] = position;
            if candidate != usize::MAX && position - candidate <= 32_768 {
                let limit = (data.len() - position).min(258);
                let length = (0..limit)
                    .take_while(|&offset| data[candidate + offset] == data[position + offset])
                    .count();
                if length >= 3 {
                    found = Some(Token::Match {
                        length,
                        distance: position - candidate,
                    });
                }
            }
        }
        let token = found.unwrap_or(Token::Literal(data[position]));
        position += match token {
            Token::Literal(_) => 1,
            Token::Match { length, .. } => length,
        };
        tokens.push(token);
    }
    tokens
}

/// The length code for a match length, with its extra bits: (symbol, number
/// of extra bits, value of the extra bits). RFC 1951, section 3.2.5.
fn length_code(length: usize) -> (usize, u32, u32) {
    assert!((3..=258).contains(&length));
    let index = LENGTH_BASE
        .iter()
        .rposition(|&base| usize::from(base) <= length)
        .expect("a length of at least 3");
    (
        257 + index,
        u32::from(LENGTH_EXTRA_BITS[index]),
        (length - usize::from(LENGTH_BASE[index])) as u32,
    )
}

/// The distance code for a distance, with its extra bits.
fn distance_code(distance: usize) -> (usize, u32, u32) {
    assert!((1..=32_768).contains(&distance));
    let index = DISTANCE_BASE
        .iter()
        .rposition(|&base| usize::from(base) <= distance)
        .expect("a distance of at least 1");
    (
        index,
        u32::from(DISTANCE_EXTRA_BITS[index]),
        (distance - usize::from(DISTANCE_BASE[index])) as u32,
    )
}

/// The code lengths of the fixed Huffman codes (RFC 1951, section 3.2.6).
pub fn fixed_lengths() -> (Vec<u8>, Vec<u8>) {
    let mut literals = vec![8u8; 288];
    literals[144..256].fill(9);
    literals[256..280].fill(7);
    (literals, vec![5u8; 32])
}

/// Writes the tokens and the end-of-block code with the given codes.
fn write_tokens(writer: &mut BitWriter, tokens: &[Token], literals: &[u8], distances: &[u8]) {
    let literal_codes = canonical_codes(literals);
    let distance_codes = canonical_codes(distances);
    let symbol = |writer: &mut BitWriter, symbol: usize| {
        assert_ne!(literals[symbol], 0, "symbol {symbol} has no code");
        writer.code(literal_codes[symbol], u32::from(literals[symbol]));
    };
    for &token in tokens {
        match token {
            Token::Literal(byte) => symbol(writer, usize::from(byte)),
            Token::Match { length, distance } => {
                let (code, extra_bits, extra) = length_code(length);
                symbol(writer, code);
                writer.bits(extra, extra_bits);
                let (code, extra_bits, extra) = distance_code(distance);
                assert_ne!(distances[code], 0, "distance code {code} has no code");
                writer.code(distance_codes[code], u32::from(distances[code]));
                writer.bits(extra, extra_bits);
            }
        }
    }
    symbol(writer, 256);
}

/// Writes a stored block (RFC 1951, section 3.2.4). At most 65,535 bytes.
pub fn stored_block(writer: &mut BitWriter, data: &[u8], is_final: bool) {
    let length = u16::try_from(data.len()).expect("at most 65,535 bytes in a stored block");
    writer.bits(u32::from(is_final), 1);
    writer.bits(0, 2);
    writer.align();
    writer.bytes(&length.to_le_bytes());
    writer.bytes(&(!length).to_le_bytes());
    writer.bytes(data);
}

/// Writes a block with the fixed Huffman codes (RFC 1951, section 3.2.6).
pub fn fixed_block(writer: &mut BitWriter, tokens: &[Token], is_final: bool) {
    let (literals, distances) = fixed_lengths();
    writer.bits(u32::from(is_final), 1);
    writer.bits(1, 2);
    write_tokens(writer, tokens, &literals, &distances);
}

/// Code lengths that give every used symbol a code of nearly the same
/// length, and together use up all codes: with `n` used symbols and
/// `2^(L-1) < n <= 2^L`, the first `2^L - n` of them get `L - 1` bits and the
/// others `L` bits. A single used symbol gets one bit.
pub fn balanced_lengths(used: &[bool]) -> Vec<u8> {
    let count = used.iter().filter(|&&used| used).count();
    let mut lengths = vec![0u8; used.len()];
    if count == 0 {
        return lengths;
    }
    let long = count.next_power_of_two().trailing_zeros().max(1) as u8;
    let mut short_ones = if count == 1 {
        0
    } else {
        (1usize << long) - count
    };
    for (length, _) in lengths.iter_mut().zip(used).filter(|(_, used)| **used) {
        if short_ones > 0 {
            *length = long - 1;
            short_ones -= 1;
        } else {
            *length = long;
        }
    }
    lengths
}

/// The code lengths that [`dynamic_block`] gives to a set of tokens: every
/// literal, length and distance code in use, and the end of the block.
pub fn lengths_for(tokens: &[Token]) -> (Vec<u8>, Vec<u8>) {
    let mut literal_used = [false; 286];
    let mut distance_used = [false; 30];
    literal_used[256] = true;
    for &token in tokens {
        match token {
            Token::Literal(byte) => literal_used[usize::from(byte)] = true,
            Token::Match { length, distance } => {
                literal_used[length_code(length).0] = true;
                distance_used[distance_code(distance).0] = true;
            }
        }
    }
    (
        balanced_lengths(&literal_used),
        balanced_lengths(&distance_used),
    )
}

/// Writes a block with dynamic Huffman codes chosen by [`lengths_for`].
pub fn dynamic_block(writer: &mut BitWriter, tokens: &[Token], is_final: bool) {
    let (literals, distances) = lengths_for(tokens);
    dynamic_block_with(writer, tokens, &literals, &distances, is_final);
}

/// Writes a block with dynamic Huffman codes of the given lengths
/// (RFC 1951, section 3.2.7). Runs in the code lengths are written with the
/// repeat codes 16, 17 and 18.
pub fn dynamic_block_with(
    writer: &mut BitWriter,
    tokens: &[Token],
    literals: &[u8],
    distances: &[u8],
    is_final: bool,
) {
    writer.bits(u32::from(is_final), 1);
    writer.bits(2, 2);
    write_code_lengths(writer, literals, distances);
    write_tokens(writer, tokens, literals, distances);
}

/// Writes the description of the Huffman codes of a dynamic block.
pub fn write_code_lengths(writer: &mut BitWriter, literals: &[u8], distances: &[u8]) {
    let used = |lengths: &[u8], least: usize| {
        lengths
            .iter()
            .rposition(|&length| length != 0)
            .map_or(least, |last| (last + 1).max(least))
    };
    let literal_count = used(literals, 257);
    let distance_count = used(distances, 1);
    let mut sequence = literals[..literal_count].to_vec();
    sequence.extend((0..distance_count).map(|index| distances.get(index).copied().unwrap_or(0)));

    // Run-length encode the sequence: (symbol, extra bits, extra value).
    let mut items: Vec<(usize, u32, u32)> = Vec::new();
    let mut position = 0;
    while position < sequence.len() {
        let value = sequence[position];
        let mut run = sequence[position..]
            .iter()
            .take_while(|&&other| other == value)
            .count();
        position += run;
        if value == 0 {
            while run >= 11 {
                let step = run.min(138);
                items.push((18, 7, (step - 11) as u32));
                run -= step;
            }
            while run >= 3 {
                let step = run.min(10);
                items.push((17, 3, (step - 3) as u32));
                run -= step;
            }
        } else {
            items.push((usize::from(value), 0, 0));
            run -= 1;
            while run >= 3 {
                let step = run.min(6);
                items.push((16, 2, (step - 3) as u32));
                run -= step;
            }
        }
        for _ in 0..run {
            items.push((usize::from(value), 0, 0));
        }
    }

    let mut code_length_used = [false; 19];
    for &(symbol, _, _) in &items {
        code_length_used[symbol] = true;
    }
    let code_length_lengths = balanced_lengths(&code_length_used);
    let code_length_codes = canonical_codes(&code_length_lengths);
    let code_length_count = CODE_LENGTH_ORDER
        .iter()
        .rposition(|&symbol| code_length_lengths[symbol] != 0)
        .map_or(4, |last| (last + 1).max(4));

    writer.bits((literal_count - 257) as u32, 5);
    writer.bits((distance_count - 1) as u32, 5);
    writer.bits((code_length_count - 4) as u32, 4);
    for &symbol in &CODE_LENGTH_ORDER[..code_length_count] {
        writer.bits(u32::from(code_length_lengths[symbol]), 3);
    }
    for (symbol, extra_bits, extra) in items {
        writer.code(
            code_length_codes[symbol],
            u32::from(code_length_lengths[symbol]),
        );
        writer.bits(extra, extra_bits);
    }
}

/// `data` as a DEFLATE stream of stored blocks.
pub fn deflate_stored(data: &[u8]) -> Vec<u8> {
    let mut writer = BitWriter::new();
    let mut chunks = data.chunks(65_535).peekable();
    if chunks.peek().is_none() {
        stored_block(&mut writer, &[], true);
    }
    while let Some(chunk) = chunks.next() {
        stored_block(&mut writer, chunk, chunks.peek().is_none());
    }
    writer.finish()
}

/// `data` as a DEFLATE stream of one block with the fixed Huffman codes.
pub fn deflate_fixed(data: &[u8]) -> Vec<u8> {
    let mut writer = BitWriter::new();
    fixed_block(&mut writer, &tokens_of(data), true);
    writer.finish()
}

/// `data` as a DEFLATE stream of one block with dynamic Huffman codes.
pub fn deflate_dynamic(data: &[u8]) -> Vec<u8> {
    let mut writer = BitWriter::new();
    dynamic_block(&mut writer, &tokens_of(data), true);
    writer.finish()
}

// ---------------------------------------------------------------------------
// gzip files (RFC 1952)
// ---------------------------------------------------------------------------

/// The optional parts of a gzip header.
#[derive(Default, Clone)]
pub struct GzipOptions<'a> {
    pub extra: Option<&'a [u8]>,
    pub name: Option<&'a [u8]>,
    pub comment: Option<&'a [u8]>,
    pub header_crc: bool,
}

/// Wraps a DEFLATE stream of `data` into a gzip member.
pub fn gzip_member(deflated: &[u8], data: &[u8], options: &GzipOptions<'_>) -> Vec<u8> {
    let mut flags = 0u8;
    flags |= if options.header_crc { 0x02 } else { 0 };
    flags |= if options.extra.is_some() { 0x04 } else { 0 };
    flags |= if options.name.is_some() { 0x08 } else { 0 };
    flags |= if options.comment.is_some() { 0x10 } else { 0 };
    // Magic, method 8, flags, no time, no extra flags, operating system
    // "unknown".
    let mut file = vec![0x1F, 0x8B, 8, flags, 0, 0, 0, 0, 0, 255];
    if let Some(extra) = options.extra {
        file.extend_from_slice(&(extra.len() as u16).to_le_bytes());
        file.extend_from_slice(extra);
    }
    for text in [options.name, options.comment].into_iter().flatten() {
        file.extend_from_slice(text);
        file.push(0);
    }
    if options.header_crc {
        let crc = crc32(&file) as u16;
        file.extend_from_slice(&crc.to_le_bytes());
    }
    file.extend_from_slice(deflated);
    file.extend_from_slice(&crc32(data).to_le_bytes());
    file.extend_from_slice(&(data.len() as u32).to_le_bytes());
    file
}

/// `data` as a plain gzip file, compressed with the fixed Huffman codes.
pub fn gzip(data: &[u8]) -> Vec<u8> {
    gzip_member(&deflate_fixed(data), data, &GzipOptions::default())
}

// ---------------------------------------------------------------------------
// ZIP archives (PKWARE APPNOTE)
// ---------------------------------------------------------------------------

/// One file for [`zip`]. The fields can be changed after construction to
/// build archives that are wrong in a chosen way.
#[derive(Clone)]
pub struct ZipFile {
    pub name: Vec<u8>,
    pub method: u16,
    pub flags: u16,
    /// The data as it goes into the archive.
    pub payload: Vec<u8>,
    pub crc32: u32,
    pub uncompressed_size: u32,
    /// Whether the sizes and the checksum follow the data in a data
    /// descriptor, with zeros in the local header (APPNOTE, section 4.3.9).
    pub data_descriptor: bool,
    /// Extra field bytes for the local header only.
    pub local_extra: Vec<u8>,
}

impl ZipFile {
    pub fn stored(name: &str, data: &[u8]) -> Self {
        ZipFile {
            name: name.as_bytes().to_vec(),
            method: 0,
            flags: 0,
            payload: data.to_vec(),
            crc32: crc32(data),
            uncompressed_size: data.len() as u32,
            data_descriptor: false,
            local_extra: Vec::new(),
        }
    }

    pub fn deflated(name: &str, data: &[u8]) -> Self {
        ZipFile {
            method: 8,
            payload: deflate_dynamic(data),
            ..ZipFile::stored(name, data)
        }
    }

    pub fn folder(name: &str) -> Self {
        ZipFile::stored(name, &[])
    }
}

/// Builds a ZIP archive with an archive comment.
pub fn zip_with_comment(files: &[ZipFile], comment: &[u8]) -> Vec<u8> {
    let mut archive = Vec::new();
    let mut directory = Vec::new();
    for file in files {
        let offset = archive.len() as u32;
        let flags = file.flags | if file.data_descriptor { 0x0008 } else { 0 };
        let compressed_size = file.payload.len() as u32;
        // The three fields that a data descriptor moves behind the data.
        let mut sizes = Vec::new();
        sizes.extend_from_slice(&file.crc32.to_le_bytes());
        sizes.extend_from_slice(&compressed_size.to_le_bytes());
        sizes.extend_from_slice(&file.uncompressed_size.to_le_bytes());

        // Local file header (APPNOTE, section 4.3.7).
        archive.extend_from_slice(b"PK\x03\x04");
        archive.extend_from_slice(&20u16.to_le_bytes()); // version needed
        archive.extend_from_slice(&flags.to_le_bytes());
        archive.extend_from_slice(&file.method.to_le_bytes());
        archive.extend_from_slice(&[0; 4]); // time and date
        if file.data_descriptor {
            archive.extend_from_slice(&[0; 12]);
        } else {
            archive.extend_from_slice(&sizes);
        }
        archive.extend_from_slice(&(file.name.len() as u16).to_le_bytes());
        archive.extend_from_slice(&(file.local_extra.len() as u16).to_le_bytes());
        archive.extend_from_slice(&file.name);
        archive.extend_from_slice(&file.local_extra);
        archive.extend_from_slice(&file.payload);
        if file.data_descriptor {
            archive.extend_from_slice(b"PK\x07\x08");
            archive.extend_from_slice(&sizes);
        }

        // Central directory header (APPNOTE, section 4.3.12).
        directory.extend_from_slice(b"PK\x01\x02");
        directory.extend_from_slice(&20u16.to_le_bytes()); // version made by
        directory.extend_from_slice(&20u16.to_le_bytes()); // version needed
        directory.extend_from_slice(&flags.to_le_bytes());
        directory.extend_from_slice(&file.method.to_le_bytes());
        directory.extend_from_slice(&[0; 4]); // time and date
        directory.extend_from_slice(&sizes);
        directory.extend_from_slice(&(file.name.len() as u16).to_le_bytes());
        directory.extend_from_slice(&[0; 2]); // extra field length
        directory.extend_from_slice(&[0; 2]); // comment length
        directory.extend_from_slice(&[0; 2]); // disk number
        directory.extend_from_slice(&[0; 2]); // internal attributes
        directory.extend_from_slice(&[0; 4]); // external attributes
        directory.extend_from_slice(&offset.to_le_bytes());
        directory.extend_from_slice(&file.name);
    }

    // End of central directory record (APPNOTE, section 4.3.16).
    let directory_offset = archive.len() as u32;
    let count = files.len() as u16;
    archive.extend_from_slice(&directory);
    archive.extend_from_slice(b"PK\x05\x06");
    archive.extend_from_slice(&[0; 4]); // disk numbers
    archive.extend_from_slice(&count.to_le_bytes());
    archive.extend_from_slice(&count.to_le_bytes());
    archive.extend_from_slice(&(directory.len() as u32).to_le_bytes());
    archive.extend_from_slice(&directory_offset.to_le_bytes());
    archive.extend_from_slice(&(comment.len() as u16).to_le_bytes());
    archive.extend_from_slice(comment);
    archive
}

/// Builds a ZIP archive.
pub fn zip(files: &[ZipFile]) -> Vec<u8> {
    zip_with_comment(files, b"")
}

/// Where the end of central directory record of an archive built by [`zip`]
/// starts.
pub fn end_record_offset(archive: &[u8]) -> usize {
    archive.len() - 22
}

// ---------------------------------------------------------------------------
// Made-up disk images
// ---------------------------------------------------------------------------

/// A disk image full of zeros.
pub fn blank_disk() -> Vec<u8> {
    vec![0; ADF_SIZE]
}

/// A disk image of pseudo-random bytes that depend on `seed`. It starts with
/// a few fixed bytes so that it cannot look like an archive by accident.
pub fn random_disk(seed: u64) -> Vec<u8> {
    let mut disk = Random::new(seed).bytes(ADF_SIZE);
    disk[..4].copy_from_slice(b"TEST");
    disk
}

/// Sets the checksum of a boot block so that the sum of its longwords, with
/// the carry wrapped around, is `0xFFFFFFFF`.
pub fn fix_boot_checksum(disk: &mut [u8]) {
    disk[4..8].fill(0);
    let mut sum = 0u32;
    for word in disk[..1024].as_chunks::<4>().0 {
        let (next, carry) = sum.overflowing_add(u32::from_be_bytes(*word));
        sum = next.wrapping_add(u32::from(carry));
    }
    disk[4..8].copy_from_slice(&(!sum).to_be_bytes());
}

/// Sets the checksum of a file system block (its sixth longword) so that the
/// sum of its longwords is zero.
pub fn fix_block_checksum(block: &mut [u8]) {
    block[20..24].fill(0);
    let sum = block.as_chunks::<4>().0.iter().fold(0u32, |sum, word| {
        sum.wrapping_add(u32::from_be_bytes(*word))
    });
    block[20..24].copy_from_slice(&sum.wrapping_neg().to_be_bytes());
}

/// A made-up AmigaDOS disk: a boot block of type `DOS` with the given flags
/// byte and a correct checksum, and a root block with the given volume name.
/// Everything else is zeros, so the image compresses very well.
pub fn dos_disk(flags: u8, volume_name: &[u8]) -> Vec<u8> {
    let mut disk = blank_disk();
    disk[..4].copy_from_slice(&[b'D', b'O', b'S', flags]);
    // The reserved third longword, and a few bytes in place of boot code.
    disk[8..12].copy_from_slice(&880u32.to_be_bytes());
    disk[12..16].copy_from_slice(&[0x4E, 0x75, 0x4E, 0x71]);
    fix_boot_checksum(&mut disk);

    let root = &mut disk[ROOT_BLOCK * SECTOR_SIZE..(ROOT_BLOCK + 1) * SECTOR_SIZE];
    root[0..4].copy_from_slice(&2u32.to_be_bytes()); // T.SHORT
    root[12..16].copy_from_slice(&72u32.to_be_bytes()); // hash table size
    root[432] = volume_name.len() as u8;
    root[433..433 + volume_name.len()].copy_from_slice(volume_name);
    root[508..512].copy_from_slice(&1u32.to_be_bytes()); // ST.ROOT
    fix_block_checksum(root);
    disk
}
