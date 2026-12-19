//! Line mode, against AHRM chapter 6, "Line Mode", and appendix A.
//!
//! The registers are set up exactly as "Register Summary for Line Mode"
//! says. What must come out is worked out by a rasteriser of this file's
//! own, which does not step along the line with an error term as the blitter
//! does, but computes every pixel directly.

#[path = "blitter_common/mod.rs"]
mod common;

use common::{Ram, Rng, trace, write_pointer};
use ramona_core::blitter::{
    Blitter, BlitterCycle, Channel, ChipSet, LINE_CYCLES_PER_PIXEL, OCS_POINTER_MASK, register,
};

/// Table 6-3, "BLTCON1 Code Bits for Octant Line Drawing": the value of
/// bits 4-2 for octants 0 to 7. (Appendix A has the same table under SUD,
/// SUL, AUL.)
const OCTANT_CODE: [u16; 8] = [0b110, 0b001, 0b011, 0b111, 0b101, 0b010, 0b000, 0b100];

/// "D = AB + (not A)C", the usual function for a line.
const DRAW: u8 = 0xCA;
/// "D = AB(not C) + (not A)C", the function for an exclusive-or line.
const INVERT: u8 = 0x4A;

/// A bitplane in the test memory.
#[derive(Clone, Copy)]
struct Bitplane {
    address: u32,
    bytes_per_row: u32,
}

#[derive(Clone, Copy, Debug)]
struct Line {
    from: (i32, i32),
    to: (i32, i32),
    pattern: u16,
    /// "start bit for line texture".
    texture_start: u16,
    /// "one pixel/row".
    one_dot: bool,
    function: u8,
    /// The octant to ask for, when the line lies on the border between two
    /// octants and the other one is wanted.
    octant: Option<usize>,
}

impl Line {
    fn solid(from: (i32, i32), to: (i32, i32)) -> Self {
        Self {
            from,
            to,
            pattern: 0xFFFF,
            texture_start: 0,
            one_dot: false,
            function: DRAW,
            octant: None,
        }
    }

    /// The octant of the line in Figure 6-8: x grows to the right and y
    /// grows downwards; octant 0 lies to the right of the starting point
    /// and just above the horizontal, and the numbers go round
    /// counter-clockwise.
    fn octant(&self) -> usize {
        if let Some(octant) = self.octant {
            return octant;
        }
        let right = self.to.0 >= self.from.0;
        let up = self.to.1 < self.from.1;
        let flat = (self.to.0 - self.from.0).abs() >= (self.to.1 - self.from.1).abs();
        match (right, up, flat) {
            (true, true, true) => 0,
            (true, true, false) => 1,
            (false, true, false) => 2,
            (false, true, true) => 3,
            (false, false, true) => 4,
            (false, false, false) => 5,
            (true, false, false) => 6,
            (true, false, true) => 7,
        }
    }

    /// The longer and the shorter extent: "dx = max(abs(x2 - x1), abs(y2 -
    /// y1)); dy = min(abs(x2 - x1), abs(y2 - y1))".
    fn extents(&self) -> (i32, i32) {
        let x = (self.to.0 - self.from.0).abs();
        let y = (self.to.1 - self.from.1).abs();
        (x.max(y), x.min(y))
    }

    /// "Register Summary for Line Mode", in the order given there, BLTSIZE
    /// last.
    fn start(&self, blitter: &mut Blitter, plane: Bitplane) {
        let (dx, dy) = self.extents();
        let (x1, y1) = self.from;
        let accumulator = 4 * dy - 2 * dx;
        let first_word = plane.address + y1 as u32 * plane.bytes_per_row + (x1 as u32 >> 4) * 2;

        let mut bltcon1 = (self.texture_start << 12) | (OCTANT_CODE[self.octant()] << 2) | 0x0001;
        if accumulator < 0 {
            bltcon1 |= 0x0040; // SIGNFLAG
        }
        if self.one_dot {
            bltcon1 |= 0x0002; // ONEDOT
        }
        let bltcon0 = ((x1 as u16 & 15) << 12) | 0x0B00 | u16::from(self.function);

        // "Be sure to load the blitter immediate data registers only after
        // setting the shift count in BLTCON0/BLTCON1".
        blitter.write_register(register::BLTCON0, bltcon0);
        blitter.write_register(register::BLTCON1, bltcon1);
        blitter.write_register(register::BLTADAT, 0x8000);
        blitter.write_register(register::BLTBDAT, self.pattern);
        blitter.write_register(register::BLTAFWM, 0xFFFF);
        blitter.write_register(register::BLTALWM, 0xFFFF);
        blitter.write_register(register::BLTAMOD, (4 * (dy - dx)) as u16);
        blitter.write_register(register::BLTBMOD, (4 * dy) as u16);
        blitter.write_register(register::BLTCMOD, plane.bytes_per_row as u16);
        blitter.write_register(register::BLTDMOD, plane.bytes_per_row as u16);
        write_pointer(blitter, register::BLTAPTH, accumulator as u32);
        write_pointer(blitter, register::BLTCPTH, first_word);
        write_pointer(blitter, register::BLTDPTH, first_word);
        // "BLTSIZE bits 15-6 = dx + 1, bits 5-0 = 2"; a length of 1024 does
        // not fit in ten bits and is written as zero.
        let length = (dx + 1) as u16;
        blitter.write_register(register::BLTSIZE, ((length & 0x03FF) << 6) | 2);
    }

    /// The pixels of the line in the order of drawing, each with the number
    /// of its texture bit.
    ///
    /// The line has dx + 1 pixels, one for every step along its longer
    /// extent. The registers the manual prescribes (4dy - 2dx to start with,
    /// 4dy and 4(dy - dx) as the two increments) are those of the midpoint
    /// line: pixel i lies i steps along the longer extent and round(i * dy /
    /// dx) steps along the shorter one, a half rounding away from the
    /// starting point. The texture starts at the given bit of the pattern
    /// and takes the next lower bit for every pixel, going round from 0 to
    /// 15.
    fn pixels(&self) -> Vec<((i32, i32), u16)> {
        let (dx, dy) = self.extents();
        let flat = matches!(self.octant(), 0 | 3 | 4 | 7);
        let step_x = if self.to.0 >= self.from.0 { 1 } else { -1 };
        let step_y = if self.to.1 >= self.from.1 { 1 } else { -1 };
        (0..=dx)
            .map(|i| {
                let across = if dx == 0 {
                    0
                } else {
                    (2 * i * dy + dx) / (2 * dx)
                };
                let (x, y) = if flat {
                    (self.from.0 + step_x * i, self.from.1 + step_y * across)
                } else {
                    (self.from.0 + step_x * across, self.from.1 + step_y * i)
                };
                let texture_bit = (i32::from(self.texture_start) - i).rem_euclid(16) as u16;
                ((x, y), texture_bit)
            })
            .collect()
    }

    /// Draws the line into `ram` by the definitions and returns what BZERO
    /// must be.
    ///
    /// For every pixel the word that holds it is combined by the logic
    /// function: source A is the single bit of the pixel, source B the
    /// texture bit, source C the word as it is. With "one pixel/row", only
    /// the first pixel drawn on each row has its bit in A.
    fn draw_reference(&self, ram: &mut Ram, plane: Bitplane) -> bool {
        let mut zero = true;
        let mut previous_row = None;
        for ((x, y), texture_bit) in self.pixels() {
            let address = plane.address + y as u32 * plane.bytes_per_row + (x as u32 >> 4) * 2;
            let dot_bit = 15 - (x & 15);
            let has_dot = !(self.one_dot && previous_row == Some(y));
            previous_row = Some(y);
            let texture = (self.pattern >> texture_bit) & 1;
            let old = ram.peek(address);
            let mut new = 0u16;
            for bit in 0..16 {
                let a = u8::from(has_dot && bit == dot_bit);
                let b = texture as u8;
                let c = ((old >> bit) & 1) as u8;
                let selector = (a << 2) | (b << 1) | c;
                if (self.function >> selector) & 1 == 1 {
                    new |= 1 << bit;
                }
            }
            if new != 0 {
                zero = false;
            }
            ram.poke(address, new);
        }
        zero
    }
}

/// A bitplane of 128 by 128 pixels at $1000.
const SMALL: Bitplane = Bitplane {
    address: 0x1000,
    bytes_per_row: 16,
};

fn small_machine() -> (Blitter, Ram) {
    (
        Blitter::new(ChipSet::Ocs),
        Ram::new(0x1000, OCS_POINTER_MASK),
    )
}

/// Draws a line on an empty small bitplane and returns the first `rows` rows
/// of its first two words.
fn draw_on_empty(line: &Line, rows: usize) -> Vec<[u16; 2]> {
    let (mut blitter, mut ram) = small_machine();
    line.start(&mut blitter, SMALL);
    blitter.run_to_completion(&mut ram);
    (0..rows)
        .map(|row| {
            let address = SMALL.address + row as u32 * SMALL.bytes_per_row;
            [ram.peek(address), ram.peek(address + 2)]
        })
        .collect()
}

/// Draws a line with the blitter and with the reference rasteriser, on the
/// same random background, and compares everything.
fn check_line(line: &Line, plane: Bitplane, ram: &mut Ram, blitter: &mut Blitter) {
    let mut reference = ram.clone();
    let zero = line.draw_reference(&mut reference, plane);

    line.start(blitter, plane);
    let cycles = blitter.run_to_completion(ram);

    assert_eq!(ram.words, reference.words, "{line:?}");
    assert_eq!(blitter.zero(), zero, "{line:?}");
    let (dx, _) = line.extents();
    assert_eq!(cycles, LINE_CYCLES_PER_PIXEL * (dx as u32 + 1), "{line:?}");
    assert!(!blitter.busy());
    assert!(blitter.take_interrupt());
}

#[test]
fn horizontal_line() {
    // (3,2) to (7,2): pixels 3 to 7 of row 2.
    let rows = draw_on_empty(&Line::solid((3, 2), (7, 2)), 4);
    assert_eq!(rows, [[0, 0], [0, 0], [0b0001_1111_0000_0000, 0], [0, 0]]);
}

#[test]
fn horizontal_line_across_a_word_boundary_in_both_directions() {
    // Pixels 14 to 18 of row 0: two in the first word, three in the second.
    let expected = [[0x0003, 0xE000], [0, 0]];
    assert_eq!(draw_on_empty(&Line::solid((14, 0), (18, 0)), 2), expected);
    assert_eq!(draw_on_empty(&Line::solid((18, 0), (14, 0)), 2), expected);
}

#[test]
fn a_horizontal_line_can_be_asked_for_in_either_neighbouring_octant() {
    for (to, octants) in [((9, 1), [0, 7]), ((1, 1), [3, 4])] {
        for octant in octants {
            let line = Line {
                octant: Some(octant),
                ..Line::solid((5, 1), to)
            };
            let rows = draw_on_empty(&line, 3);
            let expected = if to.0 > 5 { 0x07C0 } else { 0x7C00 };
            assert_eq!(rows, [[0, 0], [expected, 0], [0, 0]], "octant {octant}");
        }
    }
}

#[test]
fn vertical_line() {
    // (5,1) to (5,4), downwards and upwards.
    let expected = [
        [0, 0],
        [0x0400, 0],
        [0x0400, 0],
        [0x0400, 0],
        [0x0400, 0],
        [0, 0],
    ];
    assert_eq!(draw_on_empty(&Line::solid((5, 1), (5, 4)), 6), expected);
    assert_eq!(draw_on_empty(&Line::solid((5, 4), (5, 1)), 6), expected);
}

#[test]
fn diagonal_lines() {
    // (0,0) to (3,3): one step right and one down for every pixel.
    let rows = draw_on_empty(&Line::solid((0, 0), (3, 3)), 5);
    assert_eq!(
        rows,
        [[0x8000, 0], [0x4000, 0], [0x2000, 0], [0x1000, 0], [0, 0]]
    );
    // (17,3) to (14,0): up and to the left, across a word boundary.
    let rows = draw_on_empty(&Line::solid((17, 3), (14, 0)), 5);
    assert_eq!(
        rows,
        [[0x0002, 0], [0x0001, 0], [0, 0x8000], [0, 0x4000], [0, 0]]
    );
}

#[test]
fn a_line_of_slope_one_half_by_hand() {
    // (0,0) to (4,2): dx = 4, dy = 2. The accumulator starts at 4dy - 2dx =
    // 0, which is not negative, so the first step already goes down:
    // 0 -> down, -8; -8 -> +8 = 0; 0 -> down, -8; -8 -> 0.
    // Pixels: (0,0) (1,1) (2,1) (3,2) (4,2).
    let rows = draw_on_empty(&Line::solid((0, 0), (4, 2)), 4);
    assert_eq!(rows, [[0x8000, 0], [0x6000, 0], [0x1800, 0], [0, 0]]);

    // The same line with "one pixel/row": only the first pixel drawn on
    // each row, for a later area fill.
    let line = Line {
        one_dot: true,
        ..Line::solid((0, 0), (4, 2))
    };
    let rows = draw_on_empty(&line, 4);
    assert_eq!(rows, [[0x8000, 0], [0x4000, 0], [0x1000, 0], [0, 0]]);
}

#[test]
fn a_single_point() {
    // dx = dy = 0: a line of one pixel.
    let rows = draw_on_empty(&Line::solid((9, 1), (9, 1)), 3);
    assert_eq!(rows, [[0, 0], [0x0040, 0], [0, 0]]);
}

#[test]
fn texture_is_taken_from_bltbdat_bit_by_bit() {
    // Sixteen pixels from the left edge, texture starting at bit 15: the
    // pattern appears as it is written. Where the pattern has a zero the
    // usual function clears the pixel.
    let (mut blitter, mut ram) = small_machine();
    ram.load(SMALL.address, &[0xFFFF, 0xFFFF]);
    let line = Line {
        pattern: 0xF0C5,
        texture_start: 15,
        ..Line::solid((0, 0), (15, 0))
    };
    line.start(&mut blitter, SMALL);
    blitter.run_to_completion(&mut ram);
    assert_eq!(ram.dump(SMALL.address, 2), [0xF0C5, 0xFFFF]);

    // "The B shift value should be set to the bit number at which to start
    // the line texture (zero means the last significant bit)": starting at
    // bit 0, the first pixel shows bit 0, the next ones bits 15, 14, ...
    let (mut blitter, mut ram) = small_machine();
    let line = Line {
        pattern: 0xF0C5,
        texture_start: 0,
        ..Line::solid((0, 0), (15, 0))
    };
    line.start(&mut blitter, SMALL);
    blitter.run_to_completion(&mut ram);
    assert_eq!(ram.dump(SMALL.address, 2), [0xF862, 0]);
}

#[test]
fn the_rotatebits_example_turns_a_raster_row_into_a_column() {
    // The RotateBits example of chapter 6: for every word of a raster row a
    // vertical line of 16 pixels is drawn with the word as texture, into an
    // "array" of words that is a bitplane two bytes wide. Only BLTBDAT and
    // BLTSIZE are written between the lines.
    let (mut blitter, mut ram) = small_machine();
    let raster = [0xA5C3u16, 0x0F01];
    let bit_number = 3u16;
    let array = 0x400u32;
    ram.load(array, &[0x5555; 34]);

    write_pointer(&mut blitter, register::BLTAPTH, (-30i32) as u32);
    blitter.write_register(register::BLTAMOD, (-60i16) as u16);
    blitter.write_register(register::BLTBMOD, 0);
    blitter.write_register(register::BLTCMOD, 2);
    blitter.write_register(register::BLTDMOD, 2);
    blitter.write_register(register::BLTCON0, (bit_number << 12) | 0x0BCA);
    blitter.write_register(register::BLTCON1, 0xF049);
    blitter.write_register(register::BLTADAT, 0x8000);
    blitter.write_register(register::BLTAFWM, 0xFFFF);
    blitter.write_register(register::BLTALWM, 0xFFFF);
    write_pointer(&mut blitter, register::BLTCPTH, array);
    write_pointer(&mut blitter, register::BLTDPTH, array);
    for word in raster {
        blitter.write_register(register::BLTBDAT, word);
        blitter.write_register(register::BLTSIZE, 0x0402);
        assert_eq!(blitter.run_to_completion(&mut ram), 64);
    }

    // "setting the specified bit of each word in the array according to the
    // corresponding bit in the raster row": pixel i of the row, counted from
    // the left, goes to word i, at the place of the line's pixel (the bit
    // $8000 moved right by the bit number). The rest of each word stays.
    for (w, &word) in raster.iter().enumerate() {
        for i in 0..16 {
            let pixel = (word >> (15 - i)) & 1;
            let expected = (0x5555 & !(0x8000 >> bit_number)) | (pixel << (15 - bit_number));
            let address = array + 2 * (16 * w as u32 + i);
            assert_eq!(ram.peek(address), expected, "word {w}, pixel {i}");
        }
    }
    assert_eq!(ram.dump(array + 64, 2), [0x5555, 0x5555]);
    assert_eq!(blitter.pointer(Channel::D), array + 64);
}

#[test]
fn an_exclusive_or_line_drawn_twice_is_gone() {
    // "To draw the line using exclusive-or mode, so it can be easily erased
    // by drawing it again, the function ABC + AC can be used" (with the
    // bars of the print: A and B and not C, or not A and C).
    let mut rng = Rng::new(0xE0);
    let (mut blitter, mut ram) = small_machine();
    ram.randomize(&mut rng);
    let before = ram.words.clone();
    let line = Line {
        function: INVERT,
        ..Line::solid((100, 20), (13, 77))
    };
    line.start(&mut blitter, SMALL);
    blitter.run_to_completion(&mut ram);
    assert_ne!(ram.words, before);
    line.start(&mut blitter, SMALL);
    blitter.run_to_completion(&mut ram);
    assert_eq!(ram.words, before);
}

#[test]
fn lines_in_all_octants_match_the_rasteriser() {
    let mut rng = Rng::new(0x0C7A);
    let (mut blitter, mut ram) = small_machine();
    ram.randomize(&mut rng);
    // Extents along the longer and the shorter axis: flat, steep, diagonal,
    // short and long ones.
    let extents = [
        (1, 0),
        (1, 1),
        (2, 1),
        (3, 1),
        (5, 2),
        (7, 7),
        (16, 0),
        (17, 5),
        (31, 30),
        (40, 1),
        (45, 13),
        (60, 59),
        (60, 60),
    ];
    for octant in 0..8 {
        for (long, short) in extents {
            for one_dot in [false, true] {
                // Directions of the octant, with y growing downwards.
                let (x, y) = match octant {
                    0 => (long, -short),
                    1 => (short, -long),
                    2 => (-short, -long),
                    3 => (-long, -short),
                    4 => (-long, short),
                    5 => (-short, long),
                    6 => (short, long),
                    _ => (long, short),
                };
                let from = (61 + rng.below(6) as i32, 61 + rng.below(6) as i32);
                let line = Line {
                    from,
                    to: (from.0 + x, from.1 + y),
                    pattern: if rng.flag() { 0xFFFF } else { rng.word() },
                    texture_start: rng.below(16) as u16,
                    one_dot,
                    function: if rng.flag() { DRAW } else { INVERT },
                    octant: Some(octant),
                };
                check_line(&line, SMALL, &mut ram, &mut blitter);
            }
        }
    }
}

#[test]
fn random_lines_match_the_rasteriser() {
    let mut rng = Rng::new(0x11FE);
    let (mut blitter, mut ram) = small_machine();
    ram.randomize(&mut rng);
    for _ in 0..4000 {
        let point = |rng: &mut Rng| (rng.below(128) as i32, rng.below(128) as i32);
        let from = point(&mut rng);
        let to = point(&mut rng);
        let line = Line {
            from,
            to,
            pattern: if rng.flag() { 0xFFFF } else { rng.word() },
            texture_start: rng.below(16) as u16,
            one_dot: rng.below(4) == 0,
            // Mostly the two functions of the manual, now and then any.
            function: match rng.below(8) {
                0 => rng.below(256) as u8,
                1..=4 => DRAW,
                _ => INVERT,
            },
            octant: None,
        };
        check_line(&line, SMALL, &mut ram, &mut blitter);
    }
}

#[test]
fn a_line_can_be_1024_pixels_long() {
    // "In line draw mode, the blitter can draw lines up to 1024 pixels
    // long"; the length field of BLTSIZE is then zero.
    let plane = Bitplane {
        address: 0x2000,
        bytes_per_row: 128,
    };
    let mut blitter = Blitter::new(ChipSet::Ocs);
    let mut ram = Ram::new(0x1_0000, OCS_POINTER_MASK);
    let line = Line::solid((0, 1), (1023, 1));
    line.start(&mut blitter, plane);
    assert_eq!(blitter.run_to_completion(&mut ram), 4 * 1024);
    assert_eq!(ram.dump(plane.address, 64), [0; 64]);
    assert_eq!(ram.dump(plane.address + 128, 64), [0xFFFF; 64]);
    assert_eq!(ram.dump(plane.address + 256, 64), [0; 64]);

    let mut rng = Rng::new(0x400);
    ram.randomize(&mut rng);
    for (from, to) in [
        ((0, 0), (1023, 300)),
        ((1023, 2), (0, 700)),
        ((3, 1023), (700, 0)),
        ((1000, 1023), (990, 0)),
    ] {
        check_line(&Line::solid(from, to), plane, &mut ram, &mut blitter);
    }
}

#[test]
fn every_pixel_takes_four_cycles() {
    // "When in line mode, each pixel takes eight ticks": four bus cycles.
    // One of them fetches the word through C and one writes it through D;
    // the order chosen (marked UNDOCUMENTED in the blitter) is: no access,
    // fetch, no access, write.
    let (mut blitter, mut ram) = small_machine();
    Line::solid((2, 0), (4, 0)).start(&mut blitter, SMALL);
    let cycles = trace(&mut blitter, &mut ram);
    let address = SMALL.address;
    let fetch = |value| BlitterCycle::Read {
        channel: Channel::C,
        address,
        value,
    };
    let write = |value| BlitterCycle::Write { address, value };
    let idle = BlitterCycle::Internal;
    assert_eq!(
        cycles,
        [
            idle,
            fetch(0x0000),
            idle,
            write(0x2000),
            idle,
            fetch(0x2000),
            idle,
            write(0x3000),
            idle,
            fetch(0x3000),
            idle,
            write(0x3800),
        ]
    );
}

#[test]
fn the_zero_flag_works_in_line_mode() {
    let (mut blitter, mut ram) = small_machine();
    let line = Line {
        pattern: 0x0000,
        ..Line::solid((0, 0), (20, 5))
    };
    line.start(&mut blitter, SMALL);
    blitter.run_to_completion(&mut ram);
    assert!(blitter.zero());
    Line::solid((0, 0), (20, 5)).start(&mut blitter, SMALL);
    blitter.run_to_completion(&mut ram);
    assert!(!blitter.zero());
}

#[test]
fn the_pointers_follow_the_line() {
    // Appendix A, BLTxPTH: after a blit the pointer has moved on. After a
    // line it points to the word of the pixel that would come next, which
    // the RotateBits example relies on.
    let (mut blitter, mut ram) = small_machine();
    // Four pixels down from (5,1): the next pixel would be on row 5.
    Line::solid((5, 1), (5, 4)).start(&mut blitter, SMALL);
    blitter.run_to_completion(&mut ram);
    let expected = SMALL.address + 5 * SMALL.bytes_per_row;
    assert_eq!(blitter.pointer(Channel::C), expected);
    assert_eq!(blitter.pointer(Channel::D), expected);
    // Pixels 14 to 18 of row 0: the next pixel, 19, is in the second word.
    Line::solid((14, 0), (18, 0)).start(&mut blitter, SMALL);
    blitter.run_to_completion(&mut ram);
    assert_eq!(blitter.pointer(Channel::C), SMALL.address + 2);
    assert_eq!(blitter.pointer(Channel::D), SMALL.address + 2);
}

#[test]
fn chosen_behaviour_the_modulo_of_channel_c_moves_both_pointers() {
    // Not in the manual (marked UNDOCUMENTED in the blitter), which has both
    // modulos set to the width of the bitplane: with any other value in
    // BLTDMOD the line is the same, in every direction.
    let centre = (40, 40);
    for (x, y) in [
        (20, 7),
        (7, 20),
        (-7, 20),
        (-20, 7),
        (-20, -7),
        (-7, -20),
        (7, -20),
        (20, -7),
        (0, 20),
        (0, -20),
    ] {
        let line = Line::solid(centre, (centre.0 + x, centre.1 + y));
        for modulo in [0, 2, 0xFFF0] {
            let (mut blitter, mut ram) = small_machine();
            let mut reference = ram.clone();
            line.draw_reference(&mut reference, SMALL);
            line.start(&mut blitter, SMALL);
            // The line has been started and has not had a cycle yet.
            blitter.write_register(register::BLTDMOD, modulo);
            blitter.run_to_completion(&mut ram);
            assert_eq!(
                ram.words, reference.words,
                "{line:?}, BLTDMOD {modulo:#06X}"
            );
            assert_eq!(blitter.pointer(Channel::D), blitter.pointer(Channel::C));
        }
    }
}

#[test]
fn chosen_behaviour_the_blitter_keeps_the_moving_values_in_the_control_registers() {
    // Not in the manual (marked UNDOCUMENTED in the blitter): the A shift,
    // the texture position and the sign flag are changed in place.
    let (mut blitter, mut ram) = small_machine();
    let line = Line {
        texture_start: 9,
        ..Line::solid((14, 0), (18, 2))
    };
    line.start(&mut blitter, SMALL);
    assert_eq!(blitter.control0() >> 12, 14);
    assert_eq!(blitter.control1() >> 12, 9);
    blitter.run_to_completion(&mut ram);
    // Five pixels on: x = 19, texture bit 4.
    assert_eq!(blitter.control0() >> 12, 3);
    assert_eq!(blitter.control1() >> 12, 4);
    // The rest of the two registers is as written.
    assert_eq!(blitter.control0() & 0x0FFF, 0x0BCA);
    assert_eq!(blitter.control1() & 0x0FBF, (OCTANT_CODE[7] << 2) | 1);
}
