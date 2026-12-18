//! Shared helpers for the blitter tests: a random number generator, a test
//! memory, and reference models written from the definitions in the "Amiga
//! Hardware Reference Manual" (AHRM), chapter 6, without looking at how the
//! blitter under test goes about its work.

#![allow(dead_code)]

use ramona_core::blitter::{Blitter, BlitterCycle, Channel, ChipMemory, register};

/// A small deterministic pseudo-random number generator (an add-and-mix
/// generator on 64 bits).
pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Self {
        Self(seed)
    }

    pub fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// A number from 0 to `bound - 1`.
    pub fn below(&mut self, bound: u32) -> u32 {
        ((self.next_u64() >> 16) % u64::from(bound)) as u32
    }

    pub fn word(&mut self) -> u16 {
        (self.next_u64() >> 24) as u16
    }

    pub fn flag(&mut self) -> bool {
        self.below(2) == 1
    }
}

/// Chip memory for tests. It checks what the blitter promises (even
/// addresses within the pointer mask) and keeps a log of all writes.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Ram {
    pub words: Vec<u16>,
    pub pointer_mask: u32,
    pub writes: Vec<(u32, u16)>,
    pub reads: u32,
}

impl Ram {
    /// A memory of `words` words (a power of two) filled with zeros.
    pub fn new(words: usize, pointer_mask: u32) -> Self {
        assert!(words.is_power_of_two());
        Self {
            words: vec![0; words],
            pointer_mask,
            writes: Vec::new(),
            reads: 0,
        }
    }

    pub fn randomize(&mut self, rng: &mut Rng) {
        for word in &mut self.words {
            *word = rng.word();
        }
    }

    fn index(&self, address: u32) -> usize {
        assert_eq!(address & 1, 0, "odd address {address:#x}");
        assert_eq!(
            address & !self.pointer_mask,
            0,
            "address {address:#x} outside the pointer mask"
        );
        (address as usize / 2) % self.words.len()
    }

    /// Reads a word without counting it as a bus access.
    pub fn peek(&self, address: u32) -> u16 {
        self.words[self.index(address)]
    }

    /// Writes a word without logging it.
    pub fn poke(&mut self, address: u32, value: u16) {
        let index = self.index(address);
        self.words[index] = value;
    }

    /// Stores consecutive words starting at `address`.
    pub fn load(&mut self, address: u32, words: &[u16]) {
        for (i, &word) in words.iter().enumerate() {
            self.poke(address + 2 * i as u32, word);
        }
    }

    /// Reads `count` consecutive words starting at `address`.
    pub fn dump(&self, address: u32, count: usize) -> Vec<u16> {
        (0..count)
            .map(|i| self.peek(address + 2 * i as u32))
            .collect()
    }
}

impl ChipMemory for Ram {
    fn read_word(&mut self, address: u32) -> u16 {
        self.reads += 1;
        self.peek(address)
    }

    fn write_word(&mut self, address: u32, value: u16) {
        self.writes.push((address, value));
        self.poke(address, value);
    }
}

/// Writes a 32-bit pointer the way a processor does: high word, then low.
pub fn write_pointer(blitter: &mut Blitter, high_offset: u16, value: u32) {
    blitter.write_register(high_offset, (value >> 16) as u16);
    blitter.write_register(high_offset + 2, value as u16);
}

/// Steps a blit to its end and returns everything it did.
pub fn trace(blitter: &mut Blitter, ram: &mut Ram) -> Vec<BlitterCycle> {
    let mut cycles = Vec::new();
    while blitter.is_running() {
        cycles.push(blitter.step(ram));
        assert!(cycles.len() < 10_000_000, "the blit does not end");
    }
    cycles
}

/// The fill modes of area mode.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fill {
    None,
    Inclusive,
    Exclusive,
}

/// The parameters of an area blit, as a program would choose them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AreaBlit {
    pub use_a: bool,
    pub use_b: bool,
    pub use_c: bool,
    pub use_d: bool,
    pub minterm: u8,
    pub a_shift: u16,
    pub b_shift: u16,
    pub descending: bool,
    pub fill: Fill,
    pub fill_carry_in: bool,
    pub first_word_mask: u16,
    pub last_word_mask: u16,
    pub a_pointer: u32,
    pub b_pointer: u32,
    pub c_pointer: u32,
    pub d_pointer: u32,
    pub a_modulo: u16,
    pub b_modulo: u16,
    pub c_modulo: u16,
    pub d_modulo: u16,
    pub a_data: u16,
    pub b_data: u16,
    pub c_data: u16,
    /// The width field of BLTSIZE, 0 to 63.
    pub width_field: u16,
    /// The height field of BLTSIZE, 0 to 1023.
    pub height_field: u16,
}

impl Default for AreaBlit {
    /// A blit of one word with all channels off, masks open, and the
    /// function "D = A".
    fn default() -> Self {
        Self {
            use_a: false,
            use_b: false,
            use_c: false,
            use_d: false,
            minterm: 0xF0,
            a_shift: 0,
            b_shift: 0,
            descending: false,
            fill: Fill::None,
            fill_carry_in: false,
            first_word_mask: 0xFFFF,
            last_word_mask: 0xFFFF,
            a_pointer: 0,
            b_pointer: 0,
            c_pointer: 0,
            d_pointer: 0,
            a_modulo: 0,
            b_modulo: 0,
            c_modulo: 0,
            d_modulo: 0,
            a_data: 0,
            b_data: 0,
            c_data: 0,
            width_field: 1,
            height_field: 1,
        }
    }
}

impl AreaBlit {
    /// Bits 11-8 of BLTCON0.
    pub fn use_code(&self) -> u8 {
        (u8::from(self.use_a) << 3)
            | (u8::from(self.use_b) << 2)
            | (u8::from(self.use_c) << 1)
            | u8::from(self.use_d)
    }

    pub fn bltcon0(&self) -> u16 {
        (self.a_shift << 12) | (u16::from(self.use_code()) << 8) | u16::from(self.minterm)
    }

    pub fn bltcon1(&self) -> u16 {
        let mut value = self.b_shift << 12;
        match self.fill {
            Fill::None => {}
            Fill::Inclusive => value |= 0x0008,
            Fill::Exclusive => value |= 0x0010,
        }
        if self.fill_carry_in {
            value |= 0x0004;
        }
        if self.descending {
            value |= 0x0002;
        }
        value
    }

    /// Width in words: zero in the field stands for 64.
    pub fn width(&self) -> usize {
        if self.width_field == 0 {
            64
        } else {
            usize::from(self.width_field)
        }
    }

    /// Height in rows: zero in the field stands for 1024.
    pub fn height(&self) -> usize {
        if self.height_field == 0 {
            1024
        } else {
            usize::from(self.height_field)
        }
    }

    pub fn bltsize(&self) -> u16 {
        (self.height_field << 6) | self.width_field
    }

    /// Writes all registers except BLTSIZE, in the order the manual asks
    /// for: control registers before the data registers.
    ///
    /// BLTBDAT is written twice, first with zero. The manual says that a
    /// word loaded into BLTBDAT is shifted as it is loaded; it does not say
    /// what comes in at the open end. After a zero, zeros come in whatever
    /// the answer is, so the reference model does not depend on it.
    pub fn write_setup(&self, blitter: &mut Blitter) {
        blitter.write_register(register::BLTCON0, self.bltcon0());
        blitter.write_register(register::BLTCON1, self.bltcon1());
        blitter.write_register(register::BLTAFWM, self.first_word_mask);
        blitter.write_register(register::BLTALWM, self.last_word_mask);
        write_pointer(blitter, register::BLTAPTH, self.a_pointer);
        write_pointer(blitter, register::BLTBPTH, self.b_pointer);
        write_pointer(blitter, register::BLTCPTH, self.c_pointer);
        write_pointer(blitter, register::BLTDPTH, self.d_pointer);
        blitter.write_register(register::BLTAMOD, self.a_modulo);
        blitter.write_register(register::BLTBMOD, self.b_modulo);
        blitter.write_register(register::BLTCMOD, self.c_modulo);
        blitter.write_register(register::BLTDMOD, self.d_modulo);
        blitter.write_register(register::BLTADAT, self.a_data);
        blitter.write_register(register::BLTBDAT, 0);
        blitter.write_register(register::BLTBDAT, self.b_data);
        blitter.write_register(register::BLTCDAT, self.c_data);
    }

    /// Writes all registers, BLTSIZE last, which starts the blit.
    pub fn start(&self, blitter: &mut Blitter) {
        self.write_setup(blitter);
        blitter.write_register(register::BLTSIZE, self.bltsize());
    }
}

/// What a blit must leave behind.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Expected {
    /// The words written through D, in order.
    pub writes: Vec<(u32, u16)>,
    /// BZERO.
    pub zero: bool,
    /// The pointer registers afterwards, for A, B, C and D.
    pub pointers: [u32; 4],
}

/// Bit `j` of a word, counted in the direction in which the shifter moves
/// data: from the left in ascending mode, from the right in descending mode.
fn stream_bit(word: u16, j: usize, descending: bool) -> bool {
    if descending {
        (word >> j) & 1 == 1
    } else {
        (word >> (15 - j)) & 1 == 1
    }
}

/// The reference model of area mode: every destination bit is worked out
/// from the definitions of AHRM chapter 6.
///
/// - The words of a channel are taken in the order of fetching: along a row,
///   then the next row, the pointer moving by two for every word and by the
///   modulo after every row; in descending mode everything is subtracted.
/// - Source A is masked: the first word of each row with the first word
///   mask, the last with the last word mask, before the shift.
/// - A shift moves the whole stream of bits of a channel by that many
///   places in the direction of travel, across word and row boundaries,
///   with zeros entering at the very start of the blit.
/// - A channel that is off supplies its data register for every word. For B
///   that word was shifted, with zeros entering, when it was loaded.
/// - The destination bit is the bit of the LF byte selected by the three
///   source bits, read as the binary number ABC.
/// - Fill (descending mode only): scanning a row from its right edge, the
///   state starts as the carry-in bit and flips at every one bit. Inclusive
///   fill puts out "bit or state before", exclusive fill "bit exclusive-or
///   state before".
/// - BZERO says that no destination bit was one.
///
/// With `pipelined` false the model reads everything from the memory as it
/// is before the blit and leaves the memory alone: this is for blits whose
/// destination does not overlap a source. With `pipelined` true it reads
/// from and writes to `ram` in the order Table 6-2 shows for every
/// combination of channels: the sources of word n+1 are fetched before the
/// result of word n is written, and that result is written before the
/// sources of word n+2 are fetched.
pub fn reference_area(blit: &AreaBlit, ram: &mut Ram, pipelined: bool) -> Expected {
    let width = blit.width();
    let height = blit.height();
    let count = width * height;
    let mask = ram.pointer_mask;
    let descending = blit.descending;

    let address = |pointer: u32, modulo: u16, k: usize| -> u32 {
        let rows_done = (k / width) as i64;
        let modulo = i64::from((modulo & 0xFFFE) as i16);
        let offset = 2 * k as i64 + rows_done * modulo;
        let start = i64::from(pointer & !1);
        let moved = if descending {
            start - offset
        } else {
            start + offset
        };
        (moved.rem_euclid(1 << 32) as u32) & mask
    };

    let a_shift = usize::from(blit.a_shift);
    let b_shift = usize::from(blit.b_shift);
    let b_constant = if descending {
        blit.b_data << blit.b_shift
    } else {
        blit.b_data >> blit.b_shift
    };

    let mut a_stream: Vec<bool> = Vec::with_capacity(count * 16);
    let mut b_stream: Vec<bool> = Vec::with_capacity(count * 16);
    // The number of one bits among the unfilled result bits of the current
    // row that lie to the right of the bit being looked at.
    let mut ones_to_the_right = 0u32;
    let mut results: Vec<u16> = Vec::with_capacity(count);
    let mut writes = Vec::new();
    let mut zero = true;

    for k in 0..count {
        let column = k % width;

        let mut a_word = if blit.use_a {
            ram.peek(address(blit.a_pointer, blit.a_modulo, k))
        } else {
            blit.a_data
        };
        if column == 0 {
            a_word &= blit.first_word_mask;
        }
        if column == width - 1 {
            a_word &= blit.last_word_mask;
        }
        let b_word = if blit.use_b {
            ram.peek(address(blit.b_pointer, blit.b_modulo, k))
        } else {
            0
        };
        let c_word = if blit.use_c {
            ram.peek(address(blit.c_pointer, blit.c_modulo, k))
        } else {
            blit.c_data
        };
        for j in 0..16 {
            a_stream.push(stream_bit(a_word, j, descending));
            b_stream.push(stream_bit(b_word, j, descending));
        }

        if column == 0 {
            ones_to_the_right = 0;
        }
        let mut result = 0u16;
        for j in 0..16 {
            let position = 16 * k + j;
            let a = position >= a_shift && a_stream[position - a_shift];
            let b = if blit.use_b {
                position >= b_shift && b_stream[position - b_shift]
            } else {
                stream_bit(b_constant, j, descending)
            };
            let c = stream_bit(c_word, j, descending);
            let selector = (u8::from(a) << 2) | (u8::from(b) << 1) | u8::from(c);
            let bit = (blit.minterm >> selector) & 1 == 1;

            let out = match blit.fill {
                Fill::None => bit,
                Fill::Inclusive | Fill::Exclusive => {
                    assert!(
                        descending,
                        "the reference model fills in descending mode only"
                    );
                    let state_before = blit.fill_carry_in != (ones_to_the_right % 2 == 1);
                    if bit {
                        ones_to_the_right += 1;
                    }
                    if blit.fill == Fill::Inclusive {
                        bit || state_before
                    } else {
                        bit != state_before
                    }
                }
            };
            if out {
                zero = false;
                result |= if descending { 1 << j } else { 0x8000 >> j };
            }
        }
        results.push(result);

        if pipelined && blit.use_d && k > 0 {
            let target = address(blit.d_pointer, blit.d_modulo, k - 1);
            ram.poke(target, results[k - 1]);
            writes.push((target, results[k - 1]));
        }
    }

    if blit.use_d {
        if pipelined {
            let target = address(blit.d_pointer, blit.d_modulo, count - 1);
            ram.poke(target, results[count - 1]);
            writes.push((target, results[count - 1]));
        } else {
            for (k, &result) in results.iter().enumerate() {
                writes.push((address(blit.d_pointer, blit.d_modulo, k), result));
            }
        }
    }

    let end = |used: bool, pointer: u32, modulo: u16| {
        if used {
            address(pointer, modulo, count)
        } else {
            pointer & !1 & mask
        }
    };
    Expected {
        writes,
        zero,
        pointers: [
            end(blit.use_a, blit.a_pointer, blit.a_modulo),
            end(blit.use_b, blit.b_pointer, blit.b_modulo),
            end(blit.use_c, blit.c_pointer, blit.c_modulo),
            end(blit.use_d, blit.d_pointer, blit.d_modulo),
        ],
    }
}

/// The pointer registers of a blitter, for A, B, C and D.
pub fn pointers(blitter: &Blitter) -> [u32; 4] {
    [
        blitter.pointer(Channel::A),
        blitter.pointer(Channel::B),
        blitter.pointer(Channel::C),
        blitter.pointer(Channel::D),
    ]
}

/// A random area blit. `centres` are the addresses around which the four
/// channels (A, B, C, D) work; `big` allows the sizes 64 and 1024.
pub fn random_area_blit(rng: &mut Rng, centres: [u32; 4], big: bool) -> AreaBlit {
    let use_code = rng.below(16);
    let mut descending = rng.flag();
    let fill = match rng.below(4) {
        0 => Fill::Inclusive,
        1 => Fill::Exclusive,
        _ => Fill::None,
    };
    if fill != Fill::None {
        descending = true;
    }
    let (width_field, height_field) = match rng.below(40) {
        0 if big => (0, 1 + rng.below(3) as u16),
        1 if big => (1 + rng.below(2) as u16, 0),
        _ => (1 + rng.below(6) as u16, 1 + rng.below(5) as u16),
    };
    let shift = |rng: &mut Rng| {
        if rng.below(4) == 0 {
            0
        } else {
            rng.below(16) as u16
        }
    };
    let a_shift = shift(rng);
    let b_shift = shift(rng);
    let mask = |rng: &mut Rng| {
        if rng.flag() { 0xFFFF } else { rng.word() }
    };
    let first_word_mask = mask(rng);
    let last_word_mask = mask(rng);
    // Modulos from -16 to 16, odd ones included: the lowest bit is ignored.
    let modulo = |rng: &mut Rng| (rng.below(33) as i32 - 16) as u16;
    let a_modulo = modulo(rng);
    let b_modulo = modulo(rng);
    let c_modulo = modulo(rng);
    let d_modulo = modulo(rng);
    // Pointers near the centre, odd ones included: the lowest bit is
    // ignored.
    let pointer = |rng: &mut Rng, centre: u32| centre + rng.below(128);
    AreaBlit {
        use_a: use_code & 8 != 0,
        use_b: use_code & 4 != 0,
        use_c: use_code & 2 != 0,
        use_d: use_code & 1 != 0,
        minterm: rng.below(256) as u8,
        a_shift,
        b_shift,
        descending,
        fill,
        fill_carry_in: rng.flag(),
        first_word_mask,
        last_word_mask,
        a_pointer: pointer(rng, centres[0]),
        b_pointer: pointer(rng, centres[1]),
        c_pointer: pointer(rng, centres[2]),
        d_pointer: pointer(rng, centres[3]),
        a_modulo,
        b_modulo,
        c_modulo,
        d_modulo,
        a_data: rng.word(),
        b_data: rng.word(),
        c_data: rng.word(),
        width_field,
        height_field,
    }
}
