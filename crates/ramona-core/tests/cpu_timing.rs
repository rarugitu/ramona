//! Instruction execution times: the clock periods and the numbers of read
//! and write cycles of each instruction against Motorola's tables.
//!
//! The figures here are typed from page images of the tables of the M68000
//! User's Manual (UM, Tables 8-1 to 8-14, pages 8-2 to 8-11) and of the 1983
//! MC68000 data sheet (DS, Tables 7-3 to 7-16, pages 7-5 to 7-11/7-12),
//! separately from the processor's own timing module. A figure "n(r/w)" is
//! n clock periods with r read and w write cycles. The two manuals agree in
//! all but thirteen cells; at each of those the comment says what each
//! prints and which is expected here. `src/cpu/timing.rs` gives the reasons.
//!
//! Every measurement also checks that the clock periods are four for each
//! bus cycle plus the idle time reported to the bus.

mod common;

use common::*;
use ramona_core::bus::InterruptAck;

/// Clock periods, read cycles, write cycles.
type Time = (u32, u32, u32);

const fn plus(a: Time, b: Time) -> Time {
    (a.0 + b.0, a.1 + b.1, a.2 + b.2)
}

/// One step, measured.
#[track_caller]
fn measure(m: &mut Machine) -> Time {
    m.bus.log.clear();
    let clocks = m.step();
    let (reads, writes) = (m.bus.reads(), m.bus.writes());
    assert_eq!(
        clocks,
        4 * (reads + writes) + m.bus.idle_clocks(),
        "clock periods are four for each bus cycle plus the idle time"
    );
    (clocks, reads, writes)
}

/// Runs one instruction after `setup` and measures it.
#[track_caller]
fn time_of(words: &[u16], setup: impl FnOnce(&mut Machine)) -> Time {
    let mut m = Machine::new(words);
    setup(&mut m);
    measure(&mut m)
}

// ----- effective address calculation ------------------------------------------

/// The rows of the tables, in their order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Dn,
    An,
    Ind,
    Inc,
    Dec,
    Disp,
    Idx,
    AbsW,
    AbsL,
    PcDisp,
    PcIdx,
    Imm,
}

const KINDS: [Kind; 12] = [
    Kind::Dn,
    Kind::An,
    Kind::Ind,
    Kind::Inc,
    Kind::Dec,
    Kind::Disp,
    Kind::Idx,
    Kind::AbsW,
    Kind::AbsL,
    Kind::PcDisp,
    Kind::PcIdx,
    Kind::Imm,
];

/// A sample source operand of each kind, to be set up with `prepare`.
fn source(kind: Kind, value: u32) -> Ea {
    match kind {
        Kind::Dn => Ea::D(1),
        Kind::An => Ea::A(1),
        Kind::Ind => Ea::Ind(2),
        Kind::Inc => Ea::Inc(2),
        Kind::Dec => Ea::Dec(2),
        Kind::Disp => Ea::Disp(2, 0x40),
        Kind::Idx => Ea::Idx(2, Xn::Dw(3), 0x10),
        Kind::AbsW => Ea::AbsW(OPERAND as u16),
        Kind::AbsL => Ea::AbsL(OPERAND),
        Kind::PcDisp => Ea::PcDisp(0x7E),
        Kind::PcIdx => Ea::PcIdx(Xn::Dl(3), 0x30),
        Kind::Imm => Ea::Imm(value),
    }
}

const TARGET: u32 = DATA + 0x400;

/// A sample destination operand of each of the nine destination kinds.
fn destination(kind: Kind) -> Ea {
    match kind {
        Kind::Dn => Ea::D(7),
        Kind::An => Ea::A(5),
        Kind::Ind => Ea::Ind(5),
        Kind::Inc => Ea::Inc(5),
        Kind::Dec => Ea::Dec(5),
        Kind::Disp => Ea::Disp(5, -0x40),
        Kind::Idx => Ea::Idx(5, Xn::Al(6), 0x10),
        Kind::AbsW => Ea::AbsW(TARGET as u16),
        _ => Ea::AbsL(TARGET),
    }
}

/// "Effective Address Calculation Times", UM Table 8-1 (p. 8-2) and DS
/// Table 7-3 (p. 7-5), which agree in every cell: byte and word, then long.
/// "The total includes fetching any extension words, computing the address,
/// and fetching the memory operand."
fn ea_time(kind: Kind, size: Sz) -> Time {
    let (short, long) = match kind {
        Kind::Dn | Kind::An => ((0, 0, 0), (0, 0, 0)),
        Kind::Ind => ((4, 1, 0), (8, 2, 0)),
        Kind::Inc => ((4, 1, 0), (8, 2, 0)),
        Kind::Dec => ((6, 1, 0), (10, 2, 0)),
        Kind::Disp => ((8, 2, 0), (12, 3, 0)),
        Kind::Idx => ((10, 2, 0), (14, 3, 0)),
        Kind::AbsW => ((8, 2, 0), (12, 3, 0)),
        Kind::AbsL => ((12, 3, 0), (16, 4, 0)),
        Kind::PcDisp => ((8, 2, 0), (12, 3, 0)),
        Kind::PcIdx => ((10, 2, 0), (14, 3, 0)),
        Kind::Imm => ((4, 1, 0), (8, 2, 0)),
    };
    if size == Sz::L { long } else { short }
}

fn is_memory(kind: Kind) -> bool {
    !matches!(kind, Kind::Dn | Kind::An | Kind::Imm)
}

// ----- MOVE ----------------------------------------------------------------------

/// "Move Long Instruction Execution Times", UM Table 8-3 (p. 8-3) and DS
/// Table 7-5 (p. 7-5), which agree in every cell. Rows are sources in the
/// order of [`KINDS`]; columns are the destinations Dn, An, (An), (An)+,
/// -(An), (d16,An), (d8,An,Xn), (xxx).W, (xxx).L.
///
/// One cell is not as printed: row (d16,PC), column (xxx).L, is "32(5/2)"
/// in both manuals. The instruction has four words and reads a long
/// operand, which is six read cycles, as in the rows (d16,An) and (xxx).W
/// with the same total, and as the MC68008 table has it (UM Table 7-4,
/// p. 7-3: "64(12/4)"). "32(6/2)" is expected here.
#[rustfmt::skip]
const MOVE_LONG: [[Time; 9]; 12] = [
    // Dn
    [(4, 1, 0), (4, 1, 0), (12, 1, 2), (12, 1, 2), (12, 1, 2), (16, 2, 2), (18, 2, 2), (16, 2, 2), (20, 3, 2)],
    // An
    [(4, 1, 0), (4, 1, 0), (12, 1, 2), (12, 1, 2), (12, 1, 2), (16, 2, 2), (18, 2, 2), (16, 2, 2), (20, 3, 2)],
    // (An)
    [(12, 3, 0), (12, 3, 0), (20, 3, 2), (20, 3, 2), (20, 3, 2), (24, 4, 2), (26, 4, 2), (24, 4, 2), (28, 5, 2)],
    // (An)+
    [(12, 3, 0), (12, 3, 0), (20, 3, 2), (20, 3, 2), (20, 3, 2), (24, 4, 2), (26, 4, 2), (24, 4, 2), (28, 5, 2)],
    // -(An)
    [(14, 3, 0), (14, 3, 0), (22, 3, 2), (22, 3, 2), (22, 3, 2), (26, 4, 2), (28, 4, 2), (26, 4, 2), (30, 5, 2)],
    // (d16,An)
    [(16, 4, 0), (16, 4, 0), (24, 4, 2), (24, 4, 2), (24, 4, 2), (28, 5, 2), (30, 5, 2), (28, 5, 2), (32, 6, 2)],
    // (d8,An,Xn)
    [(18, 4, 0), (18, 4, 0), (26, 4, 2), (26, 4, 2), (26, 4, 2), (30, 5, 2), (32, 5, 2), (30, 5, 2), (34, 6, 2)],
    // (xxx).W
    [(16, 4, 0), (16, 4, 0), (24, 4, 2), (24, 4, 2), (24, 4, 2), (28, 5, 2), (30, 5, 2), (28, 5, 2), (32, 6, 2)],
    // (xxx).L
    [(20, 5, 0), (20, 5, 0), (28, 5, 2), (28, 5, 2), (28, 5, 2), (32, 6, 2), (34, 6, 2), (32, 6, 2), (36, 7, 2)],
    // (d16,PC)
    [(16, 4, 0), (16, 4, 0), (24, 4, 2), (24, 4, 2), (24, 4, 2), (28, 5, 2), (30, 5, 2), (28, 5, 2), (32, 6, 2)],
    // (d8,PC,Xn)
    [(18, 4, 0), (18, 4, 0), (26, 4, 2), (26, 4, 2), (26, 4, 2), (30, 5, 2), (32, 5, 2), (30, 5, 2), (34, 6, 2)],
    // #<data>
    [(12, 3, 0), (12, 3, 0), (20, 3, 2), (20, 3, 2), (20, 3, 2), (24, 4, 2), (26, 4, 2), (24, 4, 2), (28, 5, 2)],
];

/// "Move Byte and Word Instruction Execution Times", UM Table 8-2 (p. 8-2)
/// and DS Table 7-4 (p. 7-5), which agree in every cell. Rows and columns
/// as in [`MOVE_LONG`].
#[rustfmt::skip]
const MOVE_WORD: [[Time; 9]; 12] = [
    // Dn
    [(4, 1, 0), (4, 1, 0), (8, 1, 1), (8, 1, 1), (8, 1, 1), (12, 2, 1), (14, 2, 1), (12, 2, 1), (16, 3, 1)],
    // An
    [(4, 1, 0), (4, 1, 0), (8, 1, 1), (8, 1, 1), (8, 1, 1), (12, 2, 1), (14, 2, 1), (12, 2, 1), (16, 3, 1)],
    // (An)
    [(8, 2, 0), (8, 2, 0), (12, 2, 1), (12, 2, 1), (12, 2, 1), (16, 3, 1), (18, 3, 1), (16, 3, 1), (20, 4, 1)],
    // (An)+
    [(8, 2, 0), (8, 2, 0), (12, 2, 1), (12, 2, 1), (12, 2, 1), (16, 3, 1), (18, 3, 1), (16, 3, 1), (20, 4, 1)],
    // -(An)
    [(10, 2, 0), (10, 2, 0), (14, 2, 1), (14, 2, 1), (14, 2, 1), (18, 3, 1), (20, 3, 1), (18, 3, 1), (22, 4, 1)],
    // (d16,An)
    [(12, 3, 0), (12, 3, 0), (16, 3, 1), (16, 3, 1), (16, 3, 1), (20, 4, 1), (22, 4, 1), (20, 4, 1), (24, 5, 1)],
    // (d8,An,Xn)
    [(14, 3, 0), (14, 3, 0), (18, 3, 1), (18, 3, 1), (18, 3, 1), (22, 4, 1), (24, 4, 1), (22, 4, 1), (26, 5, 1)],
    // (xxx).W
    [(12, 3, 0), (12, 3, 0), (16, 3, 1), (16, 3, 1), (16, 3, 1), (20, 4, 1), (22, 4, 1), (20, 4, 1), (24, 5, 1)],
    // (xxx).L
    [(16, 4, 0), (16, 4, 0), (20, 4, 1), (20, 4, 1), (20, 4, 1), (24, 5, 1), (26, 5, 1), (24, 5, 1), (28, 6, 1)],
    // (d16,PC)
    [(12, 3, 0), (12, 3, 0), (16, 3, 1), (16, 3, 1), (16, 3, 1), (20, 4, 1), (22, 4, 1), (20, 4, 1), (24, 5, 1)],
    // (d8,PC,Xn)
    [(14, 3, 0), (14, 3, 0), (18, 3, 1), (18, 3, 1), (18, 3, 1), (22, 4, 1), (24, 4, 1), (22, 4, 1), (26, 5, 1)],
    // #<data>
    [(8, 2, 0), (8, 2, 0), (12, 2, 1), (12, 2, 1), (12, 2, 1), (16, 3, 1), (18, 3, 1), (16, 3, 1), (20, 4, 1)],
];

fn time_of_move(size: Sz, src: Kind, dst: Kind) -> Time {
    let value = 0x0123_4567 & size.mask();
    let (from, to) = (source(src, value), destination(dst));
    let words = asm::move_(size, from, to);
    let source_words = from.extension(size).len() as u32;
    time_of(&words, |m| {
        prepare(m, from, size, value, PROGRAM + 2);
        prepare_at(m, to, size, 0, PROGRAM + 2 + 2 * source_words, TARGET);
    })
}

#[test]
fn move_long_table() {
    for (row, &src) in KINDS.iter().enumerate() {
        for (column, &dst) in KINDS[..9].iter().enumerate() {
            let measured = time_of_move(Sz::L, src, dst);
            assert_eq!(measured, MOVE_LONG[row][column], "MOVE.L {src:?},{dst:?}");
        }
    }
}

#[test]
fn move_byte_and_word_table() {
    for (row, &src) in KINDS.iter().enumerate() {
        for (column, &dst) in KINDS[..9].iter().enumerate() {
            let expected = MOVE_WORD[row][column];
            assert_eq!(
                time_of_move(Sz::W, src, dst),
                expected,
                "MOVE.W {src:?},{dst:?}"
            );
            // Bytes: no address register on either side.
            if src != Kind::An && dst != Kind::An {
                assert_eq!(
                    time_of_move(Sz::B, src, dst),
                    expected,
                    "MOVE.B {src:?},{dst:?}"
                );
            }
        }
    }
}

/// The effective address table by itself, through TST, whose own time is
/// "4(1/0)+" for every size (UM Table 8-6, p. 8-6; DS Table 7-8, p. 7-7).
#[test]
fn effective_address_times_through_tst() {
    for size in SIZES {
        for kind in [
            Kind::Ind,
            Kind::Inc,
            Kind::Dec,
            Kind::Disp,
            Kind::Idx,
            Kind::AbsW,
            Kind::AbsL,
        ] {
            let ea = source(kind, 0);
            let measured = time_of(&asm::tst(size, ea), |m| {
                prepare(m, ea, size, 0, PROGRAM + 2);
            });
            assert_eq!(
                measured,
                plus((4, 1, 0), ea_time(kind, size)),
                "TST.{size:?} {kind:?}"
            );
        }
        let measured = time_of(&asm::tst(size, Ea::D(0)), |_| {});
        assert_eq!(measured, (4, 1, 0));
    }
}

// ----- standard instructions --------------------------------------------------------

/// The base time of `op <ea>,Dn`. UM Table 8-4 (p. 8-4) and DS Table 7-6
/// (p. 7-6), which agree in every cell:
///
/// | instruction | size       | op<ea>,An  | op<ea>,Dn  | op Dn,<M>  |
/// | ADD, SUB    | byte, word | 8(1/0)+    | 4(1/0)+    | 8(1/1)+    |
/// |             | long       | 6(1/0)+**  | 6(1/0)+**  | 12(1/2)+   |
/// | AND, OR     | byte, word | -          | 4(1/0)+    | 8(1/1)+    |
/// |             | long       | -          | 6(1/0)+**  | 12(1/2)+   |
/// | CMP         | byte, word | 6(1/0)+    | 4(1/0)+    | -          |
/// |             | long       | 6(1/0)+    | 6(1/0)+    | -          |
/// | EOR         | byte, word | -          | 4(1/0)***  | 8(1/1)+    |
/// |             | long       | -          | 8(1/0)***  | 12(1/2)+   |
///
/// "** The base time of six clock periods is increased to eight if the
/// effective address mode is register direct or immediate". "*** Only
/// available effective address mode is data register direct."
fn to_register_base(compare: bool, size: Sz, src: Kind) -> Time {
    match size {
        Sz::L if !compare && !is_memory(src) => (8, 1, 0),
        Sz::L => (6, 1, 0),
        _ => (4, 1, 0),
    }
}

#[test]
fn standard_instructions_to_a_data_register() {
    type Encoder = fn(Sz, Ea, u16) -> Vec<u16>;
    let ops: [(&str, Encoder, bool, bool); 5] = [
        ("ADD", asm::add, false, true),
        ("SUB", asm::sub, false, true),
        ("AND", asm::and, false, false),
        ("OR", asm::or, false, false),
        ("CMP", asm::cmp, true, true),
    ];
    for (name, encode, compare, address_source) in ops {
        for size in SIZES {
            for kind in KINDS {
                if kind == Kind::An && (size == Sz::B || !address_source) {
                    continue;
                }
                let ea = source(kind, 0x55);
                let measured = time_of(&encode(size, ea, 5), |m| {
                    prepare(m, ea, size, 0x55, PROGRAM + 2);
                });
                let expected = plus(to_register_base(compare, size, kind), ea_time(kind, size));
                assert_eq!(measured, expected, "{name}.{size:?} {kind:?},Dn");
            }
        }
    }
}

#[test]
fn standard_instructions_to_memory_and_eor() {
    type Encoder = fn(Sz, u16, Ea) -> Vec<u16>;
    let ops: [(&str, Encoder); 5] = [
        ("ADD", asm::add_to),
        ("SUB", asm::sub_to),
        ("AND", asm::and_to),
        ("OR", asm::or_to),
        ("EOR", asm::eor_to),
    ];
    for (name, encode) in ops {
        for size in SIZES {
            let base = if size == Sz::L { (12, 1, 2) } else { (8, 1, 1) };
            for kind in [
                Kind::Ind,
                Kind::Inc,
                Kind::Dec,
                Kind::Disp,
                Kind::Idx,
                Kind::AbsW,
                Kind::AbsL,
            ] {
                let ea = source(kind, 0);
                let measured = time_of(&encode(size, 5, ea), |m| {
                    prepare(m, ea, size, 0x55, PROGRAM + 2);
                });
                assert_eq!(
                    measured,
                    plus(base, ea_time(kind, size)),
                    "{name}.{size:?} Dn,{kind:?}"
                );
            }
        }
    }
    for size in SIZES {
        let expected = if size == Sz::L { (8, 1, 0) } else { (4, 1, 0) };
        assert_eq!(
            time_of(&asm::eor_to(size, 5, Ea::D(1)), |_| {}),
            expected,
            "EOR.{size:?} Dn,Dn"
        );
    }
}

/// ADDA and SUBA: word 8(1/0)+, long 6(1/0)+**. CMPA: 6(1/0)+ in both
/// sizes, without the note.
#[test]
fn standard_instructions_to_an_address_register() {
    for size in [Sz::W, Sz::L] {
        for kind in KINDS {
            let ea = source(kind, 0x55);
            let setup = |m: &mut Machine| {
                prepare(m, ea, size, 0x55, PROGRAM + 2);
            };
            let base = match size {
                Sz::L if is_memory(kind) => (6, 1, 0),
                _ => (8, 1, 0),
            };
            let expected = plus(base, ea_time(kind, size));
            assert_eq!(
                time_of(&asm::adda(size, ea, 5), setup),
                expected,
                "ADDA.{size:?} {kind:?}"
            );
            assert_eq!(
                time_of(&asm::suba(size, ea, 5), setup),
                expected,
                "SUBA.{size:?} {kind:?}"
            );
            let expected = plus((6, 1, 0), ea_time(kind, size));
            assert_eq!(
                time_of(&asm::cmpa(size, ea, 5), setup),
                expected,
                "CMPA.{size:?} {kind:?}"
            );
        }
    }
}

/// "MULS, MULU — The multiply algorithm requires 38+2n clocks where n is
/// defined as: MULU: n = the number of ones in the <ea>; MULS: n =
/// concatenate the <ea> with a zero as the LSB; n is the resultant number of
/// 10 or 01 patterns in the 17-bit source; i.e., worst case happens when
/// the source is $5555." (The note under UM Table 8-4, p. 8-4. The DS
/// prints "MULU" at both definitions under its Table 7-6, p. 7-6.) The
/// table's own entry, "70(1/0)+*", is the maximum.
#[test]
fn multiply_times_depend_on_the_source() {
    // (source, n for MULU, n for MULS), counted by hand.
    let cases: [(u32, u32, u32); 8] = [
        (0x0000, 0, 0),
        (0xFFFF, 16, 1), // 1 1111 1111 1111 1110: one change
        (0x5555, 8, 16), // 0 1010 1010 1010 1010: sixteen changes
        (0xAAAA, 8, 15), // 1 0101 0101 0101 0100
        (0x0001, 1, 2),  // ...0010
        (0x8000, 1, 1),  // 1 0000 0000 0000 0000
        (0x00F0, 4, 2),  // 0 0000 0001 1110 0000
        (0x7FFF, 15, 2), // 0 1111 1111 1111 1110
    ];
    for (value, unsigned_n, signed_n) in cases {
        for kind in [Kind::Dn, Kind::Ind, Kind::Idx, Kind::AbsL, Kind::Imm] {
            let ea = source(kind, value);
            let setup = |m: &mut Machine| {
                prepare(m, ea, Sz::W, value, PROGRAM + 2);
                m.cpu.set_d(5, 0xFFFF_FFFF);
            };
            let ea_part = ea_time(kind, Sz::W);
            let measured = time_of(&asm::mulu(ea, 5), setup);
            assert_eq!(
                measured,
                plus((38 + 2 * unsigned_n, 1, 0), ea_part),
                "MULU {value:#X}"
            );
            let measured = time_of(&asm::muls(ea, 5), setup);
            assert_eq!(
                measured,
                plus((38 + 2 * signed_n, 1, 0), ea_part),
                "MULS {value:#X}"
            );
        }
    }
}

/// DIVU "140(1/0)+*", DIVS "158(1/0)+*", "* indicates maximum value" (UM
/// Table 8-4, p. 8-4; DS Table 7-6, p. 7-6). Neither manual gives a formula
/// ("less than 10% difference between the best- and worst-case timings"),
/// so the processor takes the maximum for every division. This test pins
/// that down; it is not a measurement of a real processor, and the exact
/// times remain open.
#[test]
fn divide_times_are_the_tables_maximum() {
    for (dividend, divisor) in [
        (100u32, 7u32),
        (0xFFFF_FFFF, 1),
        (0, 0xFFFF),
        (0x7FFF_0000, 0x8000),
    ] {
        for kind in [Kind::Dn, Kind::Ind, Kind::AbsW, Kind::Imm] {
            let ea = source(kind, divisor);
            let setup = |m: &mut Machine| {
                prepare(m, ea, Sz::W, divisor, PROGRAM + 2);
                m.cpu.set_d(5, dividend);
            };
            let ea_part = ea_time(kind, Sz::W);
            assert_eq!(
                time_of(&asm::divu(ea, 5), setup),
                plus((140, 1, 0), ea_part)
            );
            assert_eq!(
                time_of(&asm::divs(ea, 5), setup),
                plus((158, 1, 0), ea_part)
            );
        }
    }
}

// ----- immediate instructions ----------------------------------------------------------

const MEMORY_DESTINATIONS: [Kind; 7] = [
    Kind::Ind,
    Kind::Inc,
    Kind::Dec,
    Kind::Disp,
    Kind::Idx,
    Kind::AbsW,
    Kind::AbsL,
];

/// UM Table 8-5 (p. 8-5) and DS Table 7-7 (p. 7-7):
///
/// | instruction                 | size       | op #,Dn | op #,An | op #,M   |
/// | ADDI, SUBI, ANDI, ORI, EORI | byte, word | 8(2/0)  | -       | 12(2/1)+ |
/// |                             | long       | 16(3/0) | -       | 20(3/2)+ |
/// | CMPI                        | byte, word | 8(2/0)  | -       | 8(2/0)+  |
/// |                             | long       | 14(3/0) | -       | 12(3/0)+ |
/// | ADDQ, SUBQ                  | byte, word | 4(1/0)  | 8(1/0)* | 8(1/1)+  |
/// |                             | long       | 8(1/0)  | 8(1/0)  | 12(1/2)+ |
/// | MOVEQ                       | long       | 4(1/0)  | -       | -        |
///
/// "* word only" (DS). The manuals disagree in three cells:
///
/// - ANDI long to Dn: DS "16(3/0)", UM "14(3/0)". The DS figure, which
///   both manuals have for ADDI, SUBI, ORI and EORI, is expected here.
/// - ANDI long to memory: UM "20(3/2)+", DS "20(3/1)+". The UM figure is
///   expected here: a long word is written in two cycles.
/// - ADDQ word to An: DS "8(1/0)*", UM "4(1/0)*". The DS figure, which
///   both manuals have for SUBQ, is expected here.
#[test]
fn immediate_instructions() {
    type Encoder = fn(Sz, u32, Ea) -> Vec<u16>;
    let ops: [(&str, Encoder, bool); 6] = [
        ("ADDI", asm::addi, false),
        ("SUBI", asm::subi, false),
        ("ANDI", asm::andi, false),
        ("ORI", asm::ori, false),
        ("EORI", asm::eori, false),
        ("CMPI", asm::cmpi, true),
    ];
    for (name, encode, compare) in ops {
        for size in SIZES {
            let long = size == Sz::L;
            let register = match (compare, long) {
                (_, false) => (8, 2, 0),
                (false, true) => (16, 3, 0),
                (true, true) => (14, 3, 0),
            };
            let measured = time_of(&encode(size, 0x1234, Ea::D(1)), |_| {});
            assert_eq!(measured, register, "{name}.{size:?} #,Dn");
            let memory = match (compare, long) {
                (false, false) => (12, 2, 1),
                (false, true) => (20, 3, 2),
                (true, false) => (8, 2, 0),
                (true, true) => (12, 3, 0),
            };
            for kind in MEMORY_DESTINATIONS {
                let ea = source(kind, 0);
                let extension_at = PROGRAM + if long { 6 } else { 4 };
                let measured = time_of(&encode(size, 0x1234, ea), |m| {
                    prepare(m, ea, size, 0x55, extension_at);
                });
                assert_eq!(
                    measured,
                    plus(memory, ea_time(kind, size)),
                    "{name}.{size:?} #,{kind:?}"
                );
            }
        }
    }
}

#[test]
fn quick_instructions() {
    type Encoder = fn(Sz, u16, Ea) -> Vec<u16>;
    let ops: [(&str, Encoder); 2] = [("ADDQ", asm::addq), ("SUBQ", asm::subq)];
    for (name, encode) in ops {
        for size in SIZES {
            let long = size == Sz::L;
            let register = if long { (8, 1, 0) } else { (4, 1, 0) };
            assert_eq!(
                time_of(&encode(size, 3, Ea::D(1)), |_| {}),
                register,
                "{name}.{size:?} Dn"
            );
            if size != Sz::B {
                let measured = time_of(&encode(size, 3, Ea::A(1)), |_| {});
                assert_eq!(measured, (8, 1, 0), "{name}.{size:?} An");
            }
            let memory = if long { (12, 1, 2) } else { (8, 1, 1) };
            for kind in MEMORY_DESTINATIONS {
                let ea = source(kind, 0);
                let measured = time_of(&encode(size, 3, ea), |m| {
                    prepare(m, ea, size, 0x55, PROGRAM + 2);
                });
                assert_eq!(
                    measured,
                    plus(memory, ea_time(kind, size)),
                    "{name}.{size:?} {kind:?}"
                );
            }
        }
    }
    assert_eq!(time_of(&asm::moveq(5, 0), |_| {}), (4, 1, 0));
}

// ----- single operand instructions ---------------------------------------------------------

/// UM Table 8-6 (p. 8-6) and DS Table 7-8 (p. 7-7):
///
/// | instruction         | size        | register | memory    |
/// | CLR, NEG, NEGX, NOT | byte, word  | 4(1/0)   | 8(1/1)+   |
/// |                     | long        | 6(1/0)   | 12(1/2)+  |
/// | NBCD                | byte        | 6(1/0)   | 8(1/1)+   |
/// | Scc                 | byte, false | 4(1/0)   | 8(1/1)+   |
/// |                     | byte, true  | 6(1/0)   | 8(1/1)+   |
/// | TAS                 | byte        | 4(1/0)   | 10(1/1)+  |
/// | TST                 | all         | 4(1/0)   | 4(1/0)+   |
///
/// The manuals disagree in one cell: TAS in memory is "10(1/1)+" in the DS
/// and "14(2/1)+" in the UM, which is the figure of the MC68008 (UM Table
/// 7-7, p. 7-6). The DS figure is expected here.
#[test]
fn single_operand_instructions() {
    type Encoder = fn(Sz, Ea) -> Vec<u16>;
    let ops: [(&str, Encoder); 4] = [
        ("CLR", asm::clr),
        ("NEG", asm::neg),
        ("NEGX", asm::negx),
        ("NOT", asm::not),
    ];
    for (name, encode) in ops {
        for size in SIZES {
            let long = size == Sz::L;
            let register = if long { (6, 1, 0) } else { (4, 1, 0) };
            assert_eq!(
                time_of(&encode(size, Ea::D(1)), |_| {}),
                register,
                "{name}.{size:?} Dn"
            );
            let memory = if long { (12, 1, 2) } else { (8, 1, 1) };
            for kind in MEMORY_DESTINATIONS {
                let ea = source(kind, 0);
                let measured = time_of(&encode(size, ea), |m| {
                    prepare(m, ea, size, 0x55, PROGRAM + 2);
                });
                assert_eq!(
                    measured,
                    plus(memory, ea_time(kind, size)),
                    "{name}.{size:?} {kind:?}"
                );
            }
        }
    }
}

#[test]
fn nbcd_scc_and_tas() {
    assert_eq!(time_of(&asm::nbcd(Ea::D(1)), |_| {}), (6, 1, 0));
    assert_eq!(time_of(&asm::tas(Ea::D(1)), |_| {}), (4, 1, 0));
    // ST and SF.
    assert_eq!(time_of(&asm::scc(0, Ea::D(1)), |_| {}), (6, 1, 0));
    assert_eq!(time_of(&asm::scc(1, Ea::D(1)), |_| {}), (4, 1, 0));
    for kind in MEMORY_DESTINATIONS {
        let ea = source(kind, 0);
        let setup = |m: &mut Machine| {
            prepare(m, ea, Sz::B, 0x55, PROGRAM + 2);
        };
        let ea_part = ea_time(kind, Sz::B);
        assert_eq!(
            time_of(&asm::nbcd(ea), setup),
            plus((8, 1, 1), ea_part),
            "NBCD {kind:?}"
        );
        assert_eq!(
            time_of(&asm::tas(ea), setup),
            plus((10, 1, 1), ea_part),
            "TAS {kind:?}"
        );
        assert_eq!(
            time_of(&asm::scc(0, ea), setup),
            plus((8, 1, 1), ea_part),
            "ST {kind:?}"
        );
        assert_eq!(
            time_of(&asm::scc(1, ea), setup),
            plus((8, 1, 1), ea_part),
            "SF {kind:?}"
        );
    }
}

// ----- shifts ---------------------------------------------------------------------------------

/// UM Table 8-7 (p. 8-6) and DS Table 7-9 (p. 7-8), which agree: register
/// "6 + 2n(1/0)" for byte and word, "8 + 2n(1/0)" for long; memory
/// "8(1/1)+"; "n is the shift or rotate count".
#[test]
fn shift_and_rotate_instructions() {
    for kind in [asm::AS, asm::LS, asm::ROX, asm::RO] {
        for left in [false, true] {
            for size in SIZES {
                let base = if size == Sz::L { 8 } else { 6 };
                for count in 1..=8u32 {
                    let measured =
                        time_of(&asm::shift_imm(kind, left, size, count as u16, 1), |_| {});
                    assert_eq!(measured, (base + 2 * count, 1, 0), "#{count} {size:?}");
                }
                // The count in a register is taken modulo 64.
                for count in [0u32, 1, 17, 31, 32, 63, 64, 65, 0xFFFF_FFFF] {
                    let measured = time_of(&asm::shift_reg(kind, left, size, 2, 1), |m| {
                        m.cpu.set_d(2, count);
                    });
                    assert_eq!(
                        measured,
                        (base + 2 * (count % 64), 1, 0),
                        "by {count} {size:?}"
                    );
                }
            }
            for ea_kind in MEMORY_DESTINATIONS {
                let ea = source(ea_kind, 0);
                let measured = time_of(&asm::shift_mem(kind, left, ea), |m| {
                    prepare(m, ea, Sz::W, 0x55, PROGRAM + 2);
                });
                assert_eq!(
                    measured,
                    plus((8, 1, 1), ea_time(ea_kind, Sz::W)),
                    "memory {ea_kind:?}"
                );
            }
        }
    }
}

// ----- bit manipulation --------------------------------------------------------------------------

/// UM Table 8-8 (p. 8-7) and DS Table 7-10 (p. 7-8), which agree in every
/// cell:
///
/// | instruction | size | dynamic register | dynamic memory | static register | static memory |
/// | BCHG        | byte | -                | 8(1/1)+        | -               | 12(2/1)+      |
/// |             | long | 8(1/0)*          | -              | 12(2/0)*        | -             |
/// | BCLR        | byte | -                | 8(1/1)+        | -               | 12(2/1)+      |
/// |             | long | 10(1/0)*         | -              | 14(2/0)*        | -             |
/// | BSET        | byte | -                | 8(1/1)+        | -               | 12(2/1)+      |
/// |             | long | 8(1/0)*          | -              | 12(2/0)*        | -             |
/// | BTST        | byte | -                | 4(1/0)+        | -               | 8(2/0)+       |
/// |             | long | 6(1/0)           | -              | 10(2/0)         | -             |
///
/// "* indicates maximum value" (UM: "Indicates maximum value; data
/// addressing mode only"): neither manual says what the lower values are or
/// when they apply, so the processor takes the maximum for every bit
/// number, and this test pins that down. The exact times remain open.
#[test]
fn bit_manipulation_instructions() {
    // (kind, dynamic register, dynamic memory, static register, static memory)
    let table: [(u16, Time, Time, Time, Time); 4] = [
        (asm::BCHG, (8, 1, 0), (8, 1, 1), (12, 2, 0), (12, 2, 1)),
        (asm::BCLR, (10, 1, 0), (8, 1, 1), (14, 2, 0), (12, 2, 1)),
        (asm::BSET, (8, 1, 0), (8, 1, 1), (12, 2, 0), (12, 2, 1)),
        (asm::BTST, (6, 1, 0), (4, 1, 0), (10, 2, 0), (8, 2, 0)),
    ];
    for (kind, dynamic_register, dynamic_memory, static_register, static_memory) in table {
        for number in [0u32, 7, 15, 16, 31] {
            let measured = time_of(&asm::bit_dynamic(kind, 2, Ea::D(1)), |m| {
                m.cpu.set_d(2, number)
            });
            assert_eq!(measured, dynamic_register, "kind {kind} bit {number}");
            let measured = time_of(&asm::bit_static(kind, number as u16, Ea::D(1)), |_| {});
            assert_eq!(measured, static_register, "kind {kind} bit #{number}");
        }
        for ea_kind in MEMORY_DESTINATIONS {
            let ea = source(ea_kind, 0);
            let ea_part = ea_time(ea_kind, Sz::B);
            let measured = time_of(&asm::bit_dynamic(kind, 6, ea), |m| {
                prepare(m, ea, Sz::B, 0x55, PROGRAM + 2);
            });
            assert_eq!(
                measured,
                plus(dynamic_memory, ea_part),
                "kind {kind} Dn,{ea_kind:?}"
            );
            let measured = time_of(&asm::bit_static(kind, 3, ea), |m| {
                prepare(m, ea, Sz::B, 0x55, PROGRAM + 4);
            });
            assert_eq!(
                measured,
                plus(static_memory, ea_part),
                "kind {kind} #,{ea_kind:?}"
            );
        }
    }
}

// ----- conditional instructions ---------------------------------------------------------------------

/// UM Table 8-9 (p. 8-7) and DS Table 7-11 (p. 7-9), which agree in every
/// cell:
///
/// | instruction | displacement | branch taken | branch not taken |
/// | Bcc         | byte         | 10(2/0)      | 8(1/0)           |
/// |             | word         | 10(2/0)      | 12(2/0)          |
/// | BRA         | byte, word   | 10(2/0)      | -                |
/// | BSR         | byte, word   | 18(2/2)      | -                |
/// | DBcc        | cc true      | -            | 12(2/0)          |
/// |             | cc false     | 10(2/0)      | 14(3/0)          |
#[test]
fn conditional_instructions() {
    // BEQ with Z set and clear.
    let z = |m: &mut Machine| m.cpu.set_ccr(Z);
    let not_z = |m: &mut Machine| m.cpu.set_ccr(0);
    assert_eq!(time_of(&asm::bcc_b(7, 0x10), z), (10, 2, 0));
    assert_eq!(time_of(&asm::bcc_b(7, 0x10), not_z), (8, 1, 0));
    assert_eq!(time_of(&asm::bcc_w(7, 0x100), z), (10, 2, 0));
    assert_eq!(time_of(&asm::bcc_w(7, 0x100), not_z), (12, 2, 0));
    assert_eq!(time_of(&asm::bcc_b(0, 0x10), |_| {}), (10, 2, 0), "BRA.S");
    assert_eq!(time_of(&asm::bcc_w(0, 0x100), |_| {}), (10, 2, 0), "BRA.W");
    assert_eq!(time_of(&asm::bcc_b(1, 0x10), |_| {}), (18, 2, 2), "BSR.S");
    assert_eq!(time_of(&asm::bcc_w(1, 0x100), |_| {}), (18, 2, 2), "BSR.W");
    // DBEQ with Z set: condition true. DBF: condition false.
    assert_eq!(time_of(&asm::dbcc(7, 0, 0x100), z), (12, 2, 0));
    assert_eq!(
        time_of(&asm::dbcc(1, 0, 0x100), |m| m.cpu.set_d(0, 5)),
        (10, 2, 0)
    );
    assert_eq!(
        time_of(&asm::dbcc(1, 0, 0x100), |m| m.cpu.set_d(0, 0)),
        (14, 3, 0)
    );
}

// ----- JMP, JSR, LEA, PEA, MOVEM ------------------------------------------------------------------------

/// The columns of UM Table 8-10 and DS Table 7-12: (An), d(An), d(An,ix),
/// xxx.W, xxx.L, d(PC), d(PC,ix). ((An)+ and -(An) exist for MOVEM only.)
const CONTROL: [Kind; 7] = [
    Kind::Ind,
    Kind::Disp,
    Kind::Idx,
    Kind::AbsW,
    Kind::AbsL,
    Kind::PcDisp,
    Kind::PcIdx,
];

/// UM Table 8-10 (p. 8-8) and DS Table 7-12 (p. 7-9), which agree in these
/// rows:
///
/// | instr | (An)    | d(An)   | d(An,ix) | xxx.W   | xxx.L   | d(PC)   | d(PC,ix) |
/// | JMP   | 8(2/0)  | 10(2/0) | 14(3/0)  | 10(2/0) | 12(3/0) | 10(2/0) | 14(3/0)  |
/// | JSR   | 16(2/2) | 18(2/2) | 22(2/2)  | 18(2/2) | 20(3/2) | 18(2/2) | 22(2/2)  |
/// | LEA   | 4(1/0)  | 8(2/0)  | 12(2/0)  | 8(2/0)  | 12(3/0) | 8(2/0)  | 12(2/0)  |
/// | PEA   | 12(1/2) | 16(2/2) | 20(2/2)  | 16(2/2) | 20(3/2) | 16(2/2) | 20(2/2)  |
#[test]
fn jmp_jsr_lea_pea() {
    const JMP: [Time; 7] = [
        (8, 2, 0),
        (10, 2, 0),
        (14, 3, 0),
        (10, 2, 0),
        (12, 3, 0),
        (10, 2, 0),
        (14, 3, 0),
    ];
    const JSR: [Time; 7] = [
        (16, 2, 2),
        (18, 2, 2),
        (22, 2, 2),
        (18, 2, 2),
        (20, 3, 2),
        (18, 2, 2),
        (22, 2, 2),
    ];
    const LEA: [Time; 7] = [
        (4, 1, 0),
        (8, 2, 0),
        (12, 2, 0),
        (8, 2, 0),
        (12, 3, 0),
        (8, 2, 0),
        (12, 2, 0),
    ];
    const PEA: [Time; 7] = [
        (12, 1, 2),
        (16, 2, 2),
        (20, 2, 2),
        (16, 2, 2),
        (20, 3, 2),
        (16, 2, 2),
        (20, 2, 2),
    ];
    for (column, kind) in CONTROL.into_iter().enumerate() {
        let ea = source(kind, 0);
        let setup = |m: &mut Machine| {
            prepare(m, ea, Sz::W, 0x4E71, PROGRAM + 2);
        };
        assert_eq!(time_of(&asm::jmp(ea), setup), JMP[column], "JMP {kind:?}");
        assert_eq!(time_of(&asm::jsr(ea), setup), JSR[column], "JSR {kind:?}");
        assert_eq!(
            time_of(&asm::lea(ea, 5), setup),
            LEA[column],
            "LEA {kind:?}"
        );
        assert_eq!(time_of(&asm::pea(ea), setup), PEA[column], "PEA {kind:?}");
    }
}

/// UM Table 8-10 (p. 8-8) and DS Table 7-12 (p. 7-9), MOVEM, "n is the
/// number of registers to move":
///
/// | direction | size | (An)  | (An)+ | -(An) | d(An)  | d(An,ix) | xxx.W  | xxx.L  | d(PC)  | d(PC,ix) |
/// | M -> R    | word | 12+4n | 12+4n | -     | 16+4n  | 18+4n    | 16+4n  | 20+4n  | 16+4n  | 18+4n    |
/// |           |      | (3+n/0)| (3+n/0)|     | (4+n/0)| (4+n/0)  | (4+n/0)| (5+n/0)| (4+n/0)| (4+n/0)  |
/// |           | long | 12+8n | 12+8n | -     | 16+8n  | 18+8n    | 16+8n  | 20+8n  | 16+8n  | 18+8n    |
/// |           |      | (3+2n/0) ... as the word row with 2n                                          |
/// | R -> M    | word | 8+4n  | -     | 8+4n  | 12+4n  | 14+4n    | 12+4n  | 16+4n  | -      | -        |
/// |           |      | (2/n) |       | (2/n) | (3/n)  | (3/n)    | (3/n)  | (4/n)  |        |          |
/// |           | long | 8+8n  | -     | 8+8n  | 12+8n  | 14+8n    | 12+8n  | 16+8n  | -      | -        |
/// |           |      | (2/2n)|       | (2/2n)| (3/2n) | (3/2n)   | (3/2n) | (4/2n) |        |          |
///
/// The manuals disagree in two cells: the UM prints "(3+n/0)" for (An)+
/// long and "(4n/0)" for d(PC) word, the DS "(3+2n/0)" and "(4+n/0)", as
/// the cells next to them in both manuals. The DS figures are expected
/// here.
#[test]
fn movem() {
    // (kind, base clocks, base reads) for memory to registers.
    let to_registers: [(Kind, u32, u32); 8] = [
        (Kind::Ind, 12, 3),
        (Kind::Inc, 12, 3),
        (Kind::Disp, 16, 4),
        (Kind::Idx, 18, 4),
        (Kind::AbsW, 16, 4),
        (Kind::AbsL, 20, 5),
        (Kind::PcDisp, 16, 4),
        (Kind::PcIdx, 18, 4),
    ];
    // (kind, base clocks, base reads) for registers to memory.
    let to_memory: [(Kind, u32, u32); 6] = [
        (Kind::Ind, 8, 2),
        (Kind::Dec, 8, 2),
        (Kind::Disp, 12, 3),
        (Kind::Idx, 14, 3),
        (Kind::AbsW, 12, 3),
        (Kind::AbsL, 16, 4),
    ];
    for size in [Sz::W, Sz::L] {
        let per_register = size.bytes() / 2;
        for mask in [0x0000u16, 0x0001, 0x0180, 0x00FF, 0x7FFE, 0xFFFF] {
            let n = mask.count_ones();
            for (kind, clocks, reads) in to_registers {
                let ea = source(kind, 0);
                let measured = time_of(&asm::movem_to_registers(size, ea, mask), |m| {
                    prepare(m, ea, size, 0, PROGRAM + 4);
                });
                let expected = (clocks + 4 * per_register * n, reads + per_register * n, 0);
                assert_eq!(measured, expected, "MOVEM.{size:?} {kind:?},{mask:#X}");
            }
            for (kind, clocks, reads) in to_memory {
                let ea = source(kind, 0);
                let measured = time_of(&asm::movem_to_memory(size, mask, ea), |m| {
                    // Room below a predecrement destination.
                    prepare_at(m, ea, size, 0, PROGRAM + 4, OPERAND + 0x80);
                });
                let expected = (clocks + 4 * per_register * n, reads, per_register * n);
                assert_eq!(measured, expected, "MOVEM.{size:?} {mask:#X},{kind:?}");
            }
        }
    }
}

// ----- multiprecision ---------------------------------------------------------------------------------------

/// UM Table 8-11 (p. 8-9) and DS Table 7-13 (p. 7-10), which agree in every
/// cell:
///
/// | instruction | size       | op Dn,Dn | op M,M   |
/// | ADDX, SUBX  | byte, word | 4(1/0)   | 18(3/1)  |
/// |             | long       | 8(1/0)   | 30(5/2)  |
/// | CMPM        | byte, word | -        | 12(3/0)  |
/// |             | long       | -        | 20(5/0)  |
/// | ABCD, SBCD  | byte       | 6(1/0)   | 18(3/1)  |
#[test]
fn multiprecision_instructions() {
    let memory = |m: &mut Machine| {
        m.cpu.set_a(1, OPERAND + 8);
        m.cpu.set_a(2, OPERAND + 0x48);
    };
    for size in SIZES {
        let long = size == Sz::L;
        let register = if long { (8, 1, 0) } else { (4, 1, 0) };
        let in_memory = if long { (30, 5, 2) } else { (18, 3, 1) };
        assert_eq!(
            time_of(&asm::addx(size, false, 1, 2), |_| {}),
            register,
            "ADDX.{size:?}"
        );
        assert_eq!(
            time_of(&asm::subx(size, false, 1, 2), |_| {}),
            register,
            "SUBX.{size:?}"
        );
        assert_eq!(
            time_of(&asm::addx(size, true, 1, 2), memory),
            in_memory,
            "ADDX.{size:?} M"
        );
        assert_eq!(
            time_of(&asm::subx(size, true, 1, 2), memory),
            in_memory,
            "SUBX.{size:?} M"
        );
        let compare = if long { (20, 5, 0) } else { (12, 3, 0) };
        assert_eq!(
            time_of(&asm::cmpm(size, 1, 2), memory),
            compare,
            "CMPM.{size:?}"
        );
    }
    assert_eq!(time_of(&asm::abcd(false, 1, 2), |_| {}), (6, 1, 0));
    assert_eq!(time_of(&asm::sbcd(false, 1, 2), |_| {}), (6, 1, 0));
    assert_eq!(time_of(&asm::abcd(true, 1, 2), memory), (18, 3, 1));
    assert_eq!(time_of(&asm::sbcd(true, 1, 2), memory), (18, 3, 1));
}

// ----- miscellaneous ------------------------------------------------------------------------------------------

/// UM Table 8-12 (p. 8-10) and DS Table 7-14 (p. 7-10):
///
/// | instruction                 | register  | memory    |
/// | ANDI, EORI, ORI to CCR, SR  | 20(3/0)   | -         |
/// | CHK                         | 10(1/0)+  | -         |
/// | MOVE from SR                | 6(1/0)    | 8(1/1)+   |
/// | MOVE to CCR, MOVE to SR     | 12(2/0)   | 12(2/0)+  |
/// | EXG                         | 6(1/0)    | -         |
/// | EXT                         | 4(1/0)    | -         |
/// | LINK                        | 16(2/2)   | -         |
/// | MOVE from USP, MOVE to USP  | 4(1/0)    | -         |
/// | NOP                         | 4(1/0)    | -         |
/// | RESET                       | 132(1/0)  | -         |
/// | RTE, RTR                    | 20(5/0)   | -         |
/// | RTS                         | 16(4/0)   | -         |
/// | STOP                        | 4(0/0)    | -         |
/// | SWAP                        | 4(1/0)    | -         |
/// | TRAPV                       | 4(1/0)    | -         |
/// | UNLK                        | 12(3/0)   | -         |
///
/// The manuals disagree on two instructions. MOVE to CCR is "12(2/0)" and
/// "12(2/0)+" in the DS and "12(1/0)" and "12(1/0)+" in the UM; RTR is
/// "20(5/0)" in the DS and "20(2/0)" in the UM. The DS figures, which both
/// manuals have for MOVE to SR and for RTE, are expected here.
#[test]
fn miscellaneous_instructions() {
    let cases: Vec<(&str, Vec<u16>, Time)> = vec![
        ("ANDI to CCR", asm::andi_ccr(0x1F), (20, 3, 0)),
        ("ANDI to SR", asm::andi_sr(0xFFFF), (20, 3, 0)),
        ("EORI to CCR", asm::eori_ccr(0), (20, 3, 0)),
        ("EORI to SR", asm::eori_sr(0), (20, 3, 0)),
        ("ORI to CCR", asm::ori_ccr(0), (20, 3, 0)),
        ("ORI to SR", asm::ori_sr(0), (20, 3, 0)),
        ("MOVE from SR", asm::move_from_sr(Ea::D(0)), (6, 1, 0)),
        ("MOVE to CCR", asm::move_to_ccr(Ea::D(0)), (12, 2, 0)),
        ("MOVE to SR", asm::move_to_sr(Ea::D(0)), (12, 2, 0)),
        ("EXG", asm::exg_dd(0, 1), (6, 1, 0)),
        ("EXG", asm::exg_aa(0, 1), (6, 1, 0)),
        ("EXG", asm::exg_da(0, 1), (6, 1, 0)),
        ("EXT.W", asm::ext(Sz::W, 0), (4, 1, 0)),
        ("EXT.L", asm::ext(Sz::L, 0), (4, 1, 0)),
        ("LINK", asm::link(6, -8), (16, 2, 2)),
        ("MOVE from USP", asm::move_from_usp(0), (4, 1, 0)),
        ("MOVE to USP", asm::move_to_usp(0), (4, 1, 0)),
        ("NOP", asm::nop(), (4, 1, 0)),
        ("RESET", asm::reset(), (132, 1, 0)),
        ("STOP", asm::stop(0x2700), (4, 0, 0)),
        ("SWAP", asm::swap(0), (4, 1, 0)),
        ("TRAPV", asm::trapv(), (4, 1, 0)),
    ];
    for (name, words, expected) in cases {
        let measured = time_of(&words, |m| m.cpu.set_d(0, 0x2700));
        assert_eq!(measured, expected, "{name}");
    }
    let stacked = |m: &mut Machine| {
        m.cpu.set_a(7, SSP - 8);
        m.bus.set_word(SSP - 8, 0x2700);
        m.bus.set_long(SSP - 6, 0x2000);
        m.cpu.set_a(6, SSP - 8);
    };
    assert_eq!(time_of(&asm::rte(), stacked), (20, 5, 0), "RTE");
    assert_eq!(time_of(&asm::rtr(), stacked), (20, 5, 0), "RTR");
    assert_eq!(time_of(&asm::unlk(6), stacked), (12, 3, 0), "UNLK");
    let return_address = |m: &mut Machine| {
        m.cpu.set_a(7, SSP - 4);
        m.bus.set_long(SSP - 4, 0x2000);
    };
    assert_eq!(time_of(&asm::rts(), return_address), (16, 4, 0), "RTS");

    for kind in KINDS {
        if kind == Kind::An {
            continue;
        }
        let ea = source(kind, 0x2700);
        let setup = |m: &mut Machine| {
            prepare(m, ea, Sz::W, 0x2700, PROGRAM + 2);
            m.cpu.set_d(5, 0);
        };
        let ea_part = ea_time(kind, Sz::W);
        let expected = plus((12, 2, 0), ea_part);
        assert_eq!(
            time_of(&asm::move_to_ccr(ea), setup),
            expected,
            "MOVE {kind:?},CCR"
        );
        assert_eq!(
            time_of(&asm::move_to_sr(ea), setup),
            expected,
            "MOVE {kind:?},SR"
        );
        // CHK without a trap: D5 = 0 is inside any bound that is not
        // negative.
        let expected = plus((10, 1, 0), ea_part);
        assert_eq!(time_of(&asm::chk(ea, 5), setup), expected, "CHK {kind:?}");
    }
    for kind in MEMORY_DESTINATIONS {
        let ea = source(kind, 0);
        let measured = time_of(&asm::move_from_sr(ea), |m| {
            prepare(m, ea, Sz::W, 0, PROGRAM + 2);
        });
        assert_eq!(
            measured,
            plus((8, 1, 1), ea_time(kind, Sz::W)),
            "MOVE SR,{kind:?}"
        );
    }
}

/// UM Table 8-13 (p. 8-10) and DS Table 7-15 (p. 7-10), MOVEP: word 16(2/2) to memory and
/// 16(4/0) to the register; long 24(2/4) and 24(6/0).
#[test]
fn movep() {
    let setup = |m: &mut Machine| m.cpu.set_a(4, OPERAND);
    assert_eq!(
        time_of(&asm::movep(Sz::W, true, 3, 4, 0x10), setup),
        (16, 2, 2)
    );
    assert_eq!(
        time_of(&asm::movep(Sz::W, false, 3, 4, 0x10), setup),
        (16, 4, 0)
    );
    assert_eq!(
        time_of(&asm::movep(Sz::L, true, 3, 4, 0x10), setup),
        (24, 2, 4)
    );
    assert_eq!(
        time_of(&asm::movep(Sz::L, false, 3, 4, 0x10), setup),
        (24, 6, 0)
    );
}

// ----- exception processing --------------------------------------------------------------------------------------

/// UM Table 8-14 (p. 8-11): "the times for all stacking, the vector fetch,
/// and the fetch of the first instruction of the handler routine".
///
/// | exception           | periods   |
/// | Address Error       | 50(4/7)   |
/// | Bus Error           | 50(4/7)   |
/// | CHK Instruction     | 40(4/3)+  |
/// | Divide by Zero      | 38(4/3)+  |
/// | Illegal Instruction | 34(4/3)   |
/// | Interrupt           | 44(5/3)*  |
/// | Privilege Violation | 34(4/3)   |
/// | RESET               | 40(6/0)   |
/// | Trace               | 34(4/3)   |
/// | TRAP Instruction    | 34(4/3)   |
/// | TRAPV Instruction   | 34(5/3)   |
///
/// "* The interrupt acknowledge cycle is assumed to take four clock
/// periods."
///
/// DS Table 7-16 (p. 7-11/7-12) has the same figures but for CHK, zero
/// divide, TRAP and TRAPV: see
/// [`exception_processing_times_of_the_trapping_instructions`]. The line
/// 1010 and line 1111 exceptions have no row in either table; the figure of
/// the illegal instruction is assumed for them.
#[test]
fn exception_processing_times_of_the_rows_the_manuals_agree_on() {
    assert_eq!(
        time_of(&asm::illegal(), |_| {}),
        (34, 4, 3),
        "illegal instruction"
    );
    assert_eq!(
        time_of(&[0xA123], |_| {}),
        (34, 4, 3),
        "line 1010, as illegal"
    );
    assert_eq!(
        time_of(&[0xF123], |_| {}),
        (34, 4, 3),
        "line 1111, as illegal"
    );
    let user = |m: &mut Machine| m.cpu.set_sr(0);
    assert_eq!(
        time_of(&asm::reset(), user),
        (34, 4, 3),
        "privilege violation"
    );
    // Trace: the traced NOP, 4(1/0), and the exception in one step.
    let traced = time_of(&asm::nop(), |m| m.cpu.set_sr(0xA700));
    assert_eq!(traced, plus((4, 1, 0), (34, 4, 3)), "NOP and trace");

    // Interrupt: the acknowledge cycle is one of the five read cycles.
    for ack in [
        InterruptAck::Autovector,
        InterruptAck::Vector(0x40),
        InterruptAck::Spurious,
    ] {
        let measured = time_of(&asm::nop(), |m| {
            m.cpu.set_sr(0x2000);
            m.bus.level = 4;
            m.bus.ack = ack;
        });
        assert_eq!(measured, (44, 5, 3), "interrupt answered with {ack:?}");
    }

    // Reset.
    let mut m = Machine::new(&asm::nop());
    m.bus.log.clear();
    let clocks = m.cpu.reset(&mut m.bus);
    assert_eq!((clocks, m.bus.reads(), m.bus.writes()), (40, 6, 0), "reset");
    assert_eq!(clocks, 4 * 6 + m.bus.idle_clocks());
}

/// The four rows in which the manuals disagree:
///
/// | exception         | UM Table 8-14 | DS Table 7-16 |
/// | CHK Instruction   | 40(4/3)+      | 44(5/4)+      |
/// | Divide by Zero    | 38(4/3)+      | 42(5/4)       |
/// | TRAP Instruction  | 34(4/3)       | 38(4/4)       |
/// | TRAPV Instruction | 34(5/3)       | 34(4/3)       |
///
/// The UM figures are expected here. They fit the frame these exceptions
/// stack (UM Figure 6-5: three words, three write cycles), and they are the
/// ones that correspond to the MC68008 table of the same manual (UM Table
/// 7-15, p. 7-11: "68(8/6)+", "66(8/6)+", "62(8/6)", "66(10/6)", with two
/// byte cycles for each word).
#[test]
fn exception_processing_times_of_the_trapping_instructions() {
    assert_eq!(time_of(&asm::trap(5), |_| {}), (34, 4, 3), "TRAP");
    assert_eq!(
        time_of(&asm::trapv(), |m| m.cpu.set_ccr(V)),
        (34, 5, 3),
        "TRAPV"
    );
    for kind in [Kind::Dn, Kind::Ind, Kind::Disp, Kind::AbsL, Kind::Imm] {
        let ea = source(kind, 0x0010);
        let ea_part = ea_time(kind, Sz::W);
        let measured = time_of(&asm::chk(ea, 5), |m| {
            prepare(m, ea, Sz::W, 0x0010, PROGRAM + 2);
            m.cpu.set_d(5, 0x0011);
        });
        assert_eq!(measured, plus((40, 4, 3), ea_part), "CHK {kind:?}");
        let ea = source(kind, 0);
        for words in [asm::divu(ea, 5), asm::divs(ea, 5)] {
            let measured = time_of(&words, |m| {
                prepare(m, ea, Sz::W, 0, PROGRAM + 2);
            });
            assert_eq!(measured, plus((38, 4, 3), ea_part), "zero divide {kind:?}");
        }
    }
}

/// The fifth read of the TRAPV exception has no explanation in the manuals.
/// The processor makes it the fetch TRAPV makes when it does not trap, at
/// the word after the next operation word, before it stacks anything. This
/// test pins that choice down; it is not documented behaviour.
#[test]
fn the_fifth_read_of_the_trapv_exception() {
    let mut m = Machine::new(&asm::trapv());
    m.cpu.set_ccr(V);
    measure(&mut m);
    let cycles = m.bus.cycles();
    assert_eq!(cycles.len(), 8, "{cycles:?}");
    assert_eq!((cycles[0].0, cycles[0].1), ('r', PROGRAM + 4), "{cycles:?}");
    assert!(cycles[1..4].iter().all(|c| c.0 == 'w'), "{cycles:?}");
    assert!(cycles[4..].iter().all(|c| c.0 == 'r'), "{cycles:?}");
}

/// Bus error and address error: "50(4/7)" for the exception processing.
/// How much of the faulting instruction's own time has passed before it is
/// not in the tables; the bus cycles of the processing itself are checked:
/// seven writes, then four reads.
#[test]
fn group_0_exception_processing() {
    // TST.W (A0) with A0 odd: the address error is found before any bus
    // cycle of the instruction.
    let mut m = Machine::new(&asm::tst(Sz::W, Ea::Ind(0)));
    m.cpu.set_a(0, OPERAND + 1);
    let (clocks, reads, writes) = measure(&mut m);
    assert_eq!((reads, writes), (4, 7), "address error");
    assert_eq!(clocks, 50, "nothing of the instruction had taken time yet");

    // TST.W $20000.L: the faulting read is a bus cycle of its own.
    let mut m = Machine::new(&asm::tst(Sz::W, Ea::AbsL(0x0002_0000)));
    let (clocks, reads, writes) = measure(&mut m);
    assert_eq!(
        (reads, writes),
        (3 + 4, 7),
        "two extension words, the faulting read, the frame"
    );
    assert_eq!(clocks, 12 + 50, "three read cycles, then the exception");
    let cycles = m.bus.cycles();
    let frame = &cycles[cycles.len() - 11..];
    assert!(frame[..7].iter().all(|c| c.0 == 'w'), "{frame:?}");
    assert!(frame[7..].iter().all(|c| c.0 == 'r'), "{frame:?}");
}

/// A stopped or halted processor lets time pass in small steps with no bus
/// cycle. (The length of such a step is this implementation's choice; the
/// manuals have no figure for it.)
#[test]
fn stopped_and_halted_steps_take_time_without_bus_cycles() {
    let mut m = Machine::new(&asm::stop(0x2700));
    m.step();
    let (clocks, reads, writes) = measure(&mut m);
    assert_eq!(
        (clocks, reads, writes),
        (ramona_core::cpu::WAITING_STEP_CLOCKS, 0, 0)
    );
}
