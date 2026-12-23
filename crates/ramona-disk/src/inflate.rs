//! A decoder for the DEFLATE compressed data format, written from RFC 1951.
//!
//! Section numbers in the comments refer to that RFC. The decoder works on a
//! complete input held in memory and produces the complete output, and it is
//! meant for untrusted input:
//!
//! - it never produces more than the number of bytes the caller allows;
//! - it never reserves memory on the word of a size found in the input;
//! - it refuses a stream of far more blocks than its output needs, so that
//!   the work follows the size of the output;
//! - every malformed input ends in an [`InflateError`], never in a panic.

use std::fmt;

/// Why a DEFLATE stream could not be decoded.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InflateError {
    /// The input ends before the stream does.
    UnexpectedEnd,
    /// A block has the reserved type 3 (section 3.2.3).
    ReservedBlockType,
    /// The length of a stored block and its complement do not agree
    /// (section 3.2.4).
    StoredLengthMismatch,
    /// The description of the Huffman codes of a dynamic block is not valid
    /// (section 3.2.7): too many codes, more codes of one length than fit, a
    /// repeat with nothing to repeat, or no code for the end of the block.
    BadCodeLengths,
    /// The compressed data contains a bit pattern that is not a code, or a
    /// code that the format does not use (length codes 286 and 287, distance
    /// codes 30 and 31).
    InvalidCode,
    /// A distance points back before the start of the output.
    DistanceTooFar,
    /// The output would be larger than the caller allows.
    OutputTooLarge,
    /// The stream has far more blocks than its output needs (see
    /// [`FREE_BLOCKS`]).
    TooManyBlocks,
}

impl fmt::Display for InflateError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            InflateError::UnexpectedEnd => "the compressed data ends too early",
            InflateError::ReservedBlockType => "the compressed data has a block of an unknown type",
            InflateError::StoredLengthMismatch => {
                "the compressed data has a stored block with an inconsistent length"
            }
            InflateError::BadCodeLengths => "the compressed data has an invalid code table",
            InflateError::InvalidCode => "the compressed data has an invalid code",
            InflateError::DistanceTooFar => {
                "the compressed data refers to data before its own start"
            }
            InflateError::OutputTooLarge => "the decompressed data is larger than allowed",
            InflateError::TooManyBlocks => "the compressed data is split into too many blocks",
        })
    }
}

impl std::error::Error for InflateError {}

/// The result of decoding a DEFLATE stream.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Inflated {
    /// The decompressed data.
    pub data: Vec<u8>,
    /// How many bytes of the input the stream occupied. The stream ends
    /// inside the last of these bytes; whatever follows belongs to the
    /// container, for example the trailer of a gzip file.
    pub consumed: usize,
}

/// Decodes the DEFLATE stream at the start of `input`.
///
/// The output may be up to `max_output` bytes long. A stream that would
/// produce more is refused with [`InflateError::OutputTooLarge`] as soon as
/// that is known, so a small input cannot make the decoder fill the memory.
pub fn inflate(input: &[u8], max_output: usize) -> Result<Inflated, InflateError> {
    let mut decoder = Decoder::new(input, max_output, AtLimit::Fail);
    decoder.run()?;
    Ok(Inflated {
        consumed: decoder.input.consumed(),
        data: decoder.output,
    })
}

/// Decodes only the beginning of the DEFLATE stream at the start of `input`
/// and returns the first `len` bytes of its output, or all of the output if
/// the stream produces less.
///
/// This is how a caller looks at the first bytes of a compressed file without
/// paying for the rest. Nothing after those bytes is checked.
pub fn inflate_prefix(input: &[u8], len: usize) -> Result<Vec<u8>, InflateError> {
    let mut decoder = Decoder::new(input, len, AtLimit::Stop);
    decoder.run()?;
    Ok(decoder.output)
}

/// How many blocks a stream may have whatever its output is, and how many
/// bytes of output allow one block more.
///
/// The format sets no limit, and a block may be empty and take only ten bits.
/// Each costs the decoder its code tables all the same, so a small file of
/// empty blocks would keep it busy for a long time. Packers make blocks of
/// thousands of bytes. One that ends its blocks early, twice for each sector
/// of 512 bytes, still stays far within these numbers.
pub(crate) const FREE_BLOCKS: usize = 64;
pub(crate) const OUTPUT_PER_BLOCK: usize = 64;

/// The longest Huffman code the format allows (section 3.2.7).
const MAX_CODE_LENGTH: usize = 15;
/// The size of the literal/length alphabet, including the two unused codes.
const LITERAL_CODES: usize = 288;
/// The largest number of literal/length codes a dynamic block may describe.
const MAX_HLIT: usize = 286;
/// The number of distance codes that have a meaning.
const DISTANCE_CODES: usize = 30;
/// The literal/length symbol that ends a block.
const END_OF_BLOCK: u16 = 256;

/// The base match length for each length code 257 to 285 (section 3.2.5).
pub(crate) const LENGTH_BASE: [u16; 29] = [
    3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31, 35, 43, 51, 59, 67, 83, 99, 115, 131,
    163, 195, 227, 258,
];
/// The number of extra bits that follow each length code 257 to 285.
pub(crate) const LENGTH_EXTRA_BITS: [u8; 29] = [
    0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 4, 5, 5, 5, 5, 0,
];
/// The base distance for each distance code 0 to 29 (section 3.2.5).
pub(crate) const DISTANCE_BASE: [u16; 30] = [
    1, 2, 3, 4, 5, 7, 9, 13, 17, 25, 33, 49, 65, 97, 129, 193, 257, 385, 513, 769, 1025, 1537,
    2049, 3073, 4097, 6145, 8193, 12289, 16385, 24577,
];
/// The number of extra bits that follow each distance code 0 to 29.
pub(crate) const DISTANCE_EXTRA_BITS: [u8; 30] = [
    0, 0, 0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6, 6, 7, 7, 8, 8, 9, 9, 10, 10, 11, 11, 12, 12, 13,
    13,
];
/// The order in which a dynamic block stores the code lengths of the code
/// length alphabet (section 3.2.7).
pub(crate) const CODE_LENGTH_ORDER: [usize; 19] = [
    16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15,
];

/// Reads the input bit by bit. Data elements are packed starting at the
/// least significant bit of each byte (section 3.1.1).
struct BitReader<'a> {
    data: &'a [u8],
    /// Index of the next byte not yet taken from `data`.
    position: usize,
    /// Bits taken from `data` and not yet handed out, the next one lowest.
    /// Never more than 7 of them between calls.
    buffer: u32,
    buffered: u32,
}

impl<'a> BitReader<'a> {
    fn new(data: &'a [u8]) -> Self {
        BitReader {
            data,
            position: 0,
            buffer: 0,
            buffered: 0,
        }
    }

    /// Reads `count` bits (at most 16) as a number, first bit lowest.
    fn bits(&mut self, count: u32) -> Result<u32, InflateError> {
        debug_assert!(count <= 16);
        while self.buffered < count {
            let byte = *self
                .data
                .get(self.position)
                .ok_or(InflateError::UnexpectedEnd)?;
            self.position += 1;
            self.buffer |= u32::from(byte) << self.buffered;
            self.buffered += 8;
        }
        let value = self.buffer & ((1 << count) - 1);
        self.buffer >>= count;
        self.buffered -= count;
        Ok(value)
    }

    /// Reads one bit.
    fn bit(&mut self) -> Result<u32, InflateError> {
        self.bits(1)
    }

    /// Drops the rest of the byte that was last read from, so that reading
    /// goes on at a byte boundary.
    fn align_to_byte(&mut self) {
        self.buffer = 0;
        self.buffered = 0;
    }

    /// Takes `count` whole bytes. Only valid at a byte boundary.
    fn bytes(&mut self, count: usize) -> Result<&'a [u8], InflateError> {
        debug_assert_eq!(self.buffered, 0);
        let end = self
            .position
            .checked_add(count)
            .ok_or(InflateError::UnexpectedEnd)?;
        let bytes = self
            .data
            .get(self.position..end)
            .ok_or(InflateError::UnexpectedEnd)?;
        self.position = end;
        Ok(bytes)
    }

    /// The number of input bytes read from so far. Because fewer than eight
    /// bits are ever held back, this counts exactly the bytes that the
    /// stream has touched.
    fn consumed(&self) -> usize {
        self.position
    }
}

/// A Huffman code in the canonical form that section 3.2.2 defines: within
/// one code length the codes are consecutive numbers, given to the symbols in
/// rising order, and shorter codes come before longer ones.
struct HuffmanCode {
    /// How many symbols have a code of each length.
    count: [u16; MAX_CODE_LENGTH + 1],
    /// The numerically first code of each length (`next_code` in the RFC).
    first_code: [u32; MAX_CODE_LENGTH + 1],
    /// Where the symbols of each length start in `symbols`.
    first_index: [u16; MAX_CODE_LENGTH + 1],
    /// The symbols that have a code, ordered by code length and then by value.
    symbols: [u16; LITERAL_CODES],
}

impl HuffmanCode {
    /// Builds the code from the code length of every symbol. A length of
    /// zero means that the symbol has no code.
    ///
    /// A set of lengths that asks for more codes than exist is refused. A
    /// set that leaves codes unused is accepted, because the format needs it
    /// (a block with a single distance code, section 3.2.7); reading an
    /// unused code is an error when it happens.
    fn new(lengths: &[u8]) -> Result<Self, InflateError> {
        debug_assert!(lengths.len() <= LITERAL_CODES);
        let mut count = [0u16; MAX_CODE_LENGTH + 1];
        for &length in lengths {
            let slot = count
                .get_mut(usize::from(length))
                .ok_or(InflateError::BadCodeLengths)?;
            *slot += 1;
        }
        count[0] = 0;

        // Step 2 of the algorithm in section 3.2.2, with a check that the
        // codes of each length fit into the space the shorter ones leave.
        let mut first_code = [0u32; MAX_CODE_LENGTH + 1];
        let mut first_index = [0u16; MAX_CODE_LENGTH + 1];
        let mut code = 0u32;
        let mut index = 0u16;
        for length in 1..=MAX_CODE_LENGTH {
            code = (code + u32::from(count[length - 1])) << 1;
            first_code[length] = code;
            first_index[length] = index;
            if code + u32::from(count[length]) > 1 << length {
                return Err(InflateError::BadCodeLengths);
            }
            index += count[length];
        }

        // Step 3: hand out the positions in rising order of symbol value.
        let mut symbols = [0u16; LITERAL_CODES];
        let mut next_index = first_index;
        for (symbol, &length) in lengths.iter().enumerate() {
            if length != 0 {
                let slot = &mut next_index[usize::from(length)];
                symbols[usize::from(*slot)] = symbol as u16;
                *slot += 1;
            }
        }

        Ok(HuffmanCode {
            count,
            first_code,
            first_index,
            symbols,
        })
    }

    /// Reads one symbol. Huffman codes are packed starting with their most
    /// significant bit (section 3.1.1), so the code is built up bit by bit
    /// until it falls into the range of codes of its length.
    fn read(&self, input: &mut BitReader<'_>) -> Result<u16, InflateError> {
        let mut code = 0u32;
        for length in 1..=MAX_CODE_LENGTH {
            code = (code << 1) | input.bit()?;
            if let Some(offset) = code.checked_sub(self.first_code[length])
                && offset < u32::from(self.count[length])
            {
                let index = usize::from(self.first_index[length]) + offset as usize;
                return Ok(self.symbols[index]);
            }
        }
        Err(InflateError::InvalidCode)
    }
}

/// What to do when the output reaches the limit.
#[derive(Clone, Copy, PartialEq, Eq)]
enum AtLimit {
    /// Refuse the stream.
    Fail,
    /// Stop quietly: the caller wanted only the beginning.
    Stop,
}

/// Whether decoding goes on after a block or a symbol.
#[derive(PartialEq, Eq)]
enum Progress {
    Continue,
    /// The limit was reached in [`AtLimit::Stop`] mode.
    Stop,
}

struct Decoder<'a> {
    input: BitReader<'a>,
    output: Vec<u8>,
    limit: usize,
    at_limit: AtLimit,
}

impl<'a> Decoder<'a> {
    fn new(input: &'a [u8], limit: usize, at_limit: AtLimit) -> Self {
        Decoder {
            input: BitReader::new(input),
            // The output grows as data arrives. Nothing is reserved ahead.
            output: Vec::new(),
            limit,
            at_limit,
        }
    }

    /// Decodes blocks until the one marked as final (section 3.2.3).
    fn run(&mut self) -> Result<(), InflateError> {
        if self.at_limit == AtLimit::Stop && self.limit == 0 {
            return Ok(());
        }
        // The codes of blocks of type 1 never change, so they are built once.
        let (fixed_literals, fixed_distances) = fixed_codes()?;
        let mut blocks = 0;
        loop {
            blocks += 1;
            if blocks > FREE_BLOCKS + self.output.len() / OUTPUT_PER_BLOCK {
                return Err(InflateError::TooManyBlocks);
            }
            let is_final = self.input.bit()? == 1;
            let progress = match self.input.bits(2)? {
                0 => self.stored_block()?,
                1 => self.compressed_block(&fixed_literals, &fixed_distances)?,
                2 => {
                    let (literals, distances) = self.read_dynamic_codes()?;
                    self.compressed_block(&literals, &distances)?
                }
                _ => return Err(InflateError::ReservedBlockType),
            };
            if is_final || progress == Progress::Stop {
                return Ok(());
            }
        }
    }

    /// How many more bytes the output may take.
    fn room(&self) -> usize {
        self.limit - self.output.len()
    }

    /// Decides what happens when `wanted` more bytes are due: how many of
    /// them may be written, and whether decoding goes on afterwards.
    fn admit(&self, wanted: usize) -> Result<(usize, Progress), InflateError> {
        let room = self.room();
        if wanted < room {
            Ok((wanted, Progress::Continue))
        } else if self.at_limit == AtLimit::Stop {
            Ok((room, Progress::Stop))
        } else if wanted == room {
            Ok((wanted, Progress::Continue))
        } else {
            Err(InflateError::OutputTooLarge)
        }
    }

    /// A block of data that is not compressed (section 3.2.4).
    fn stored_block(&mut self) -> Result<Progress, InflateError> {
        self.input.align_to_byte();
        let header = self.input.bytes(4)?;
        let length = u16::from_le_bytes([header[0], header[1]]);
        let complement = u16::from_le_bytes([header[2], header[3]]);
        if length != !complement {
            return Err(InflateError::StoredLengthMismatch);
        }
        let length = usize::from(length);
        let (allowed, progress) = self.admit(length)?;
        let data = self.input.bytes(length)?;
        self.output.extend_from_slice(&data[..allowed]);
        Ok(progress)
    }

    /// A block compressed with the given Huffman codes (section 3.2.3 gives
    /// the decoding loop, section 3.2.5 the alphabets).
    fn compressed_block(
        &mut self,
        literals: &HuffmanCode,
        distances: &HuffmanCode,
    ) -> Result<Progress, InflateError> {
        loop {
            let symbol = literals.read(&mut self.input)?;
            if symbol < END_OF_BLOCK {
                let (allowed, progress) = self.admit(1)?;
                if allowed == 1 {
                    self.output.push(symbol as u8);
                }
                if progress == Progress::Stop {
                    return Ok(progress);
                }
                continue;
            }
            if symbol == END_OF_BLOCK {
                return Ok(Progress::Continue);
            }

            // A length and a distance: copy `length` bytes that start
            // `distance` bytes back in the output.
            let length_code = usize::from(symbol - 257);
            let base = *LENGTH_BASE
                .get(length_code)
                .ok_or(InflateError::InvalidCode)?;
            let extra = self.input.bits(u32::from(LENGTH_EXTRA_BITS[length_code]))?;
            let length = usize::from(base) + extra as usize;

            let distance_code = usize::from(distances.read(&mut self.input)?);
            let base = *DISTANCE_BASE
                .get(distance_code)
                .ok_or(InflateError::InvalidCode)?;
            let extra = self
                .input
                .bits(u32::from(DISTANCE_EXTRA_BITS[distance_code]))?;
            let distance = usize::from(base) + extra as usize;

            if distance > self.output.len() {
                return Err(InflateError::DistanceTooFar);
            }
            let (allowed, progress) = self.admit(length)?;
            // The copy may overlap what it writes (section 3.2.3): with a
            // distance shorter than the length, the bytes just written are
            // copied again. Each round copies everything from the start of
            // the source up to the end of the output, so the amount doubles.
            let start = self.output.len() - distance;
            let mut remaining = allowed;
            while remaining > 0 {
                let step = (self.output.len() - start).min(remaining);
                self.output.extend_from_within(start..start + step);
                remaining -= step;
            }
            if progress == Progress::Stop {
                return Ok(progress);
            }
        }
    }

    /// Reads the Huffman codes that a dynamic block carries in front of its
    /// data (section 3.2.7).
    fn read_dynamic_codes(&mut self) -> Result<(HuffmanCode, HuffmanCode), InflateError> {
        let literal_count = self.input.bits(5)? as usize + 257;
        let distance_count = self.input.bits(5)? as usize + 1;
        let code_length_count = self.input.bits(4)? as usize + 4;
        if literal_count > MAX_HLIT || distance_count > DISTANCE_CODES {
            return Err(InflateError::BadCodeLengths);
        }

        // The code that the code lengths themselves are written in.
        let mut code_length_lengths = [0u8; 19];
        for &symbol in &CODE_LENGTH_ORDER[..code_length_count] {
            code_length_lengths[symbol] = self.input.bits(3)? as u8;
        }
        let code_length_code = HuffmanCode::new(&code_length_lengths)?;

        // The code lengths of both alphabets form one sequence, and a repeat
        // may run from the first alphabet into the second.
        let total = literal_count + distance_count;
        let mut lengths = [0u8; MAX_HLIT + DISTANCE_CODES];
        let mut filled = 0;
        while filled < total {
            let symbol = code_length_code.read(&mut self.input)?;
            let (value, repeat) = match symbol {
                0..=15 => (symbol as u8, 1),
                16 => {
                    let previous = *filled
                        .checked_sub(1)
                        .and_then(|last| lengths.get(last))
                        .ok_or(InflateError::BadCodeLengths)?;
                    (previous, 3 + self.input.bits(2)? as usize)
                }
                17 => (0, 3 + self.input.bits(3)? as usize),
                18 => (0, 11 + self.input.bits(7)? as usize),
                _ => return Err(InflateError::InvalidCode),
            };
            let end = filled + repeat;
            if end > total {
                return Err(InflateError::BadCodeLengths);
            }
            lengths[filled..end].fill(value);
            filled = end;
        }

        // A block that cannot end is not valid.
        if lengths[usize::from(END_OF_BLOCK)] == 0 {
            return Err(InflateError::BadCodeLengths);
        }
        let literals = HuffmanCode::new(&lengths[..literal_count])?;
        let distances = HuffmanCode::new(&lengths[literal_count..total])?;
        Ok((literals, distances))
    }
}

/// The Huffman codes of a block of type 1, which are fixed by the format
/// (section 3.2.6).
fn fixed_codes() -> Result<(HuffmanCode, HuffmanCode), InflateError> {
    let mut lengths = [0u8; LITERAL_CODES];
    lengths[..144].fill(8);
    lengths[144..256].fill(9);
    lengths[256..280].fill(7);
    lengths[280..].fill(8);
    let literals = HuffmanCode::new(&lengths)?;
    // All 32 five-bit distance codes exist; 30 and 31 never occur in valid
    // data and are refused when they are read.
    let distances = HuffmanCode::new(&[5u8; 32])?;
    Ok((literals, distances))
}
