//! Every one of the 65536 operation words: none may panic, and exactly the
//! words that are not MC68000 instructions take the illegal instruction
//! exception (or the line 1010 / line 1111 one).
//!
//! Which words are instructions is decided here by [`is_instruction`], a
//! second reading of the instruction pages of the Programmer's Reference
//! Manual (section 4, with the privileged instructions of section 6 and the
//! operation code map of section 8), written without reference to the
//! processor's decoder. Only what the manual marks for the MC68000 counts:
//! encodings that belong to the MC68010, MC68020 or CPU32 alone are not
//! instructions here. What the MC68EC020 has beside them is decided by
//! [`is_later_instruction`].

mod common;

use common::ec020::Machine20;
use common::*;
use ramona_core::cpu::State;

// ----- which words are instructions ----------------------------------------------

/// The addressing mode categories of PRM Table 2-4 for the mode and
/// register fields of an effective address. On the MC68000 the modes are
/// Dn, An, (An), (An)+, -(An), (d16,An), (d8,An,Xn), (xxx).W, (xxx).L,
/// (d16,PC), (d8,PC,Xn) and #<data>; mode 7 with register 5, 6 or 7 is
/// none.
#[derive(Clone, Copy)]
struct Field {
    mode: u16,
    reg: u16,
}

impl Field {
    fn of(op: u16) -> Self {
        Self {
            mode: (op >> 3) & 7,
            reg: op & 7,
        }
    }

    fn exists(self) -> bool {
        self.mode < 7 || self.reg <= 4
    }

    fn is_dn(self) -> bool {
        self.mode == 0
    }

    fn is_an(self) -> bool {
        self.mode == 1
    }

    fn is_immediate(self) -> bool {
        self.mode == 7 && self.reg == 4
    }

    fn is_pc_relative(self) -> bool {
        self.mode == 7 && (self.reg == 2 || self.reg == 3)
    }

    /// Data: everything but An.
    fn data(self) -> bool {
        self.exists() && !self.is_an()
    }

    /// Memory: everything but the two register modes.
    fn memory(self) -> bool {
        self.exists() && self.mode >= 2
    }

    /// Control: memory without (An)+, -(An) and immediate.
    fn control(self) -> bool {
        self.memory() && self.mode != 3 && self.mode != 4 && !self.is_immediate()
    }

    /// Alterable: everything but the program counter modes and immediate.
    fn alterable(self) -> bool {
        self.exists() && !self.is_pc_relative() && !self.is_immediate()
    }

    fn data_alterable(self) -> bool {
        self.data() && self.alterable()
    }

    fn memory_alterable(self) -> bool {
        self.memory() && self.alterable()
    }

    fn control_alterable(self) -> bool {
        self.control() && self.alterable()
    }
}

/// Whether `op` is the first word of an MC68000 instruction. Lines 1010 and
/// 1111 are not asked.
fn is_instruction(op: u16) -> bool {
    let ea = Field::of(op);
    let size = (op >> 6) & 3;
    let bit8 = op & 0x0100 != 0;
    let opmode = (op >> 6) & 7;
    match op >> 12 {
        0x0 => {
            if bit8 {
                // MOVEP has the mode field 001; otherwise the bit number is
                // in a data register. BTST Dn takes every data mode, the
                // others data alterable ones.
                return ea.is_an()
                    || if size == 0 {
                        ea.data()
                    } else {
                        ea.data_alterable()
                    };
            }
            match (op >> 9) & 7 {
                // ORI, ANDI, EORI, with "to CCR" (byte) and "to SR" (word)
                // in the place of immediate mode.
                0 | 1 | 5 => size != 3 && (ea.data_alterable() || (ea.is_immediate() && size != 2)),
                // SUBI, ADDI, CMPI.
                2 | 3 | 6 => size != 3 && ea.data_alterable(),
                // BTST #: data modes but immediate; BCHG, BCLR, BSET #.
                4 => {
                    if size == 0 {
                        ea.data() && !ea.is_immediate()
                    } else {
                        ea.data_alterable()
                    }
                }
                // MOVES is an MC68010 instruction.
                _ => false,
            }
        }
        // MOVE and MOVEA: the destination has its register in bits 11-9 and
        // its mode in bits 8-6. MOVEA is word and long only; a byte cannot
        // come from an address register.
        0x1..=0x3 => {
            let byte = op >> 12 == 1;
            let destination = Field {
                mode: (op >> 6) & 7,
                reg: (op >> 9) & 7,
            };
            let source_ok = ea.exists() && !(byte && ea.is_an());
            let destination_ok = destination.data_alterable() || (destination.is_an() && !byte);
            source_ok && destination_ok
        }
        0x4 => {
            if bit8 {
                return match opmode {
                    6 => ea.data(),    // CHK (word)
                    7 => ea.control(), // LEA
                    _ => false,        // CHK long is MC68020
                };
            }
            match (op >> 9) & 7 {
                // NEGX; MOVE from SR.
                0 => ea.data_alterable(),
                // CLR; MOVE from CCR is MC68010.
                1 => size != 3 && ea.data_alterable(),
                // NEG; MOVE to CCR.  NOT; MOVE to SR.
                2 | 3 => {
                    if size == 3 {
                        ea.data()
                    } else {
                        ea.data_alterable()
                    }
                }
                4 => match size {
                    // NBCD. (Mode 001 is LINK long, MC68020.)
                    0 => ea.data_alterable(),
                    // SWAP, PEA. (Mode 001 is BKPT, MC68010.)
                    1 => ea.is_dn() || ea.control(),
                    // EXT, MOVEM registers to memory.
                    _ => ea.is_dn() || ea.control_alterable() || ea.mode == 4,
                },
                // TST; TAS. ILLEGAL, $4AFC, is TAS with immediate mode and
                // falls out by itself.
                5 => ea.data_alterable(),
                // MOVEM memory to registers. (Size 0x is MULx/DIVx long,
                // MC68020.)
                6 => size >= 2 && (ea.control() || ea.mode == 3),
                _ => match size {
                    // $4E40-$4E7F.
                    1 => match op & 0x3F {
                        0x00..=0x2F => true, // TRAP, LINK, UNLK, MOVE USP
                        0x30..=0x33 => true, // RESET, NOP, STOP, RTE
                        0x34 => false,       // RTD is MC68010
                        0x35..=0x37 => true, // RTS, TRAPV, RTR
                        _ => false,          // MOVEC is MC68010
                    },
                    2 | 3 => ea.control(), // JSR, JMP
                    _ => false,
                },
            }
        }
        0x5 => {
            if size == 3 {
                // DBcc has the mode field 001; Scc is data alterable.
                // (TRAPcc, MC68020, sits in modes 7/2-4.)
                ea.is_an() || ea.data_alterable()
            } else {
                // ADDQ, SUBQ: alterable, and not a byte to An.
                ea.alterable() && !(size == 0 && ea.is_an())
            }
        }
        // Bcc, BRA, BSR.
        0x6 => true,
        // MOVEQ has bit 8 clear.
        0x7 => !bit8,
        0x8 | 0xC => {
            let and = op >> 12 == 0xC;
            match opmode {
                // OR, AND <ea>,Dn.
                0..=2 => ea.data(),
                // DIVU, DIVS; MULU, MULS.
                3 | 7 => ea.data(),
                // SBCD, ABCD in the modes 000 and 001; else OR, AND Dn,<ea>.
                4 => ea.mode <= 1 || ea.memory_alterable(),
                // EXG Dn,Dn and EXG An,An (line C). PACK is MC68020.
                5 => (and && ea.mode <= 1) || ea.memory_alterable(),
                // EXG Dn,An (line C, mode 001). UNPK is MC68020.
                _ => (and && ea.is_an()) || ea.memory_alterable(),
            }
        }
        0x9 | 0xD => match opmode {
            // SUB, ADD <ea>,Dn: all modes, not a byte from An.
            0 => ea.exists() && !ea.is_an(),
            1 | 2 => ea.exists(),
            // SUBA, ADDA.
            3 | 7 => ea.exists(),
            // SUBX, ADDX in the modes 000 and 001; else SUB, ADD Dn,<ea>.
            _ => ea.mode <= 1 || ea.memory_alterable(),
        },
        0xB => match opmode {
            // CMP: all modes, not a byte from An.
            0 => ea.exists() && !ea.is_an(),
            1 | 2 => ea.exists(),
            // CMPA.
            3 | 7 => ea.exists(),
            // CMPM in the mode 001; else EOR Dn,<ea>, data alterable.
            _ => ea.is_an() || ea.data_alterable(),
        },
        0xE => {
            if size == 3 {
                // Memory shifts have bit 11 clear. (The bit field
                // instructions, MC68020, have it set.)
                op & 0x0800 == 0 && ea.memory_alterable()
            } else {
                true
            }
        }
        _ => unreachable!("lines 1010 and 1111 are not asked"),
    }
}

/// How many operation words of lines 0-9 and B-E are instructions, as a
/// guard against a change to [`is_instruction`] going unnoticed. The number
/// was obtained from the function itself, not from a manual.
#[test]
fn count_of_instruction_words() {
    let count = (0..=0xFFFFu16)
        .filter(|op| !matches!(op >> 12, 0xA | 0xF))
        .filter(|&op| is_instruction(op))
        .count();
    assert_eq!(count, 45815);
    assert!(is_instruction(0x4E71));
    assert!(!is_instruction(0x4AFC), "ILLEGAL");
    assert!(!is_instruction(0x4E7B), "MOVEC");
    assert!(!is_instruction(0x4E74), "RTD");
    assert!(!is_instruction(0x42C0), "MOVE from CCR");
    assert!(!is_instruction(0x4848), "BKPT");
    assert!(!is_instruction(0x0E10), "MOVES");
    assert!(!is_instruction(0x4C00), "MULU long");
    assert!(!is_instruction(0xE8C0), "BFTST");
    assert!(!is_instruction(0x50FA), "TRAPcc");
    assert!(!is_instruction(0x4A3A), "TST (d16,PC) is MC68020");
    assert!(!is_instruction(0x0C3A), "CMPI (d16,PC) is MC68010 and up");
    assert!(!is_instruction(0x06C0), "RTM/CALLM");
    assert!(!is_instruction(0x00C0), "CMP2/CHK2");
    assert!(!is_instruction(0x7100), "MOVEQ with bit 8 set");
}

// ----- running every word ---------------------------------------------------------------

/// A machine with `op` as the next instruction, followed by extension words
/// that keep every operand inside the test memory: registers point into
/// the operand area, the extension words are small positive numbers.
fn machine_for(op: u16, user: bool) -> Machine {
    let words = [
        op, 0x0010, 0x0020, 0x0030, 0x0040, 0x4E71, 0x4E71, 0x4E71, 0x4E71,
    ];
    let mut m = if user {
        Machine::user(&words)
    } else {
        Machine::new(&words)
    };
    for register in 0..7 {
        m.cpu.set_a(register, OPERAND + 0x40 * register as u32);
        m.cpu.set_d(register, 0x0000_0102 * (register as u32 + 1));
    }
    m.cpu.set_d(7, 3);
    // Something to return to for RTS, RTR and RTE.
    let sp = m.cpu.a(7) - 8;
    m.cpu.set_a(7, sp);
    m.bus.set_word(sp, 0x2000);
    m.bus.set_long(sp + 2, 0x0000_2000);
    m.bus.set_long(sp + 4, 0x0000_2000);
    m
}

/// Every operation word once on a fresh processor in supervisor state: no
/// panic, and the illegal instruction, line 1010 and line 1111 exceptions
/// for exactly the words that are not instructions.
#[test]
fn every_operation_word_runs_or_is_rejected() {
    let mut mismatches = Vec::new();
    for op in 0..=0xFFFFu16 {
        let mut m = machine_for(op, false);
        let clocks = m.step_logged();
        assert!(clocks > 0, "{op:04X} took no time");
        let cycles = m.bus.reads() + m.bus.writes();
        assert_eq!(clocks, 4 * cycles + m.bus.idle_clocks(), "{op:04X}");
        assert_eq!(
            m.cpu.sr() & !0xA71F,
            0,
            "{op:04X}: unimplemented status bits"
        );
        assert_ne!(
            m.cpu.state(),
            State::Halted,
            "{op:04X} halted the processor"
        );

        let expected_vector = match op >> 12 {
            0xA => Some(10),
            0xF => Some(11),
            _ if !is_instruction(op) => Some(4),
            _ => None,
        };
        let took = [4u32, 10, 11]
            .into_iter()
            .find(|&vector| m.cpu.pc() == handler(vector));
        if took != expected_vector {
            mismatches.push((op, expected_vector, took));
            continue;
        }
        if expected_vector.is_some() {
            // The frame names the word itself and nothing else changed.
            assert_eq!(m.bus.long(m.cpu.ssp() + 2), PROGRAM, "{op:04X}");
            assert_eq!(m.bus.word(m.cpu.ssp()), 0x2700, "{op:04X}");
            assert_eq!(m.cpu.d(7), 3, "{op:04X}");
        }
    }
    assert!(
        mismatches.is_empty(),
        "{} words differ (word, expected vector, taken vector): {:04X?}",
        mismatches.len(),
        &mismatches[..mismatches.len().min(40)]
    );
}

/// The privileged instructions of the MC68000 (PRM section 6): ANDI to SR,
/// EORI to SR, ORI to SR, MOVE to SR, MOVE USP, RESET, RTE and STOP. (MOVE
/// from SR is privileged from the MC68010 on only.)
fn is_privileged(op: u16) -> bool {
    matches!(op, 0x007C | 0x027C | 0x0A7C | 0x4E70 | 0x4E72 | 0x4E73)
        || op & 0xFFF0 == 0x4E60
        || (op & 0xFFC0 == 0x46C0 && is_instruction(op))
}

/// The same in user state: exactly the privileged instructions take the
/// privilege violation exception, and an illegal word still the illegal
/// instruction one; whatever runs cannot change the system byte without an
/// exception.
#[test]
fn every_operation_word_in_user_state() {
    for op in 0..=0xFFFFu16 {
        let mut m = machine_for(op, true);
        m.step_logged();
        let line_a_or_f = matches!(op >> 12, 0xA | 0xF);
        let violation = m.cpu.pc() == handler(8);
        assert_eq!(
            violation,
            !line_a_or_f && is_privileged(op),
            "{op:04X}: privilege violation"
        );
        if violation {
            assert_eq!(m.bus.long(SSP - 4), PROGRAM, "{op:04X}");
            assert_eq!(m.bus.word(SSP - 6), 0x0000, "{op:04X}");
        } else if !line_a_or_f && !is_instruction(op) {
            assert_eq!(
                m.cpu.pc(),
                handler(4),
                "{op:04X}: still illegal in user state"
            );
        }
        assert_ne!(
            m.cpu.state(),
            State::Halted,
            "{op:04X} halted the processor"
        );
        if m.cpu.is_supervisor() {
            // Only an exception leads here; it used the supervisor stack.
            assert!(
                m.cpu.ssp() <= SSP - 6,
                "{op:04X}: no frame on the supervisor stack"
            );
            let frame_status = m
                .bus
                .word(m.cpu.ssp() + if m.cpu.ssp() == SSP - 14 { 8 } else { 0 });
            assert_eq!(
                frame_status & 0xFF00,
                0,
                "{op:04X}: the frame holds the user status"
            );
        } else {
            assert_eq!(
                m.cpu.sr() & 0xFF00,
                0,
                "{op:04X} changed the system byte in user state"
            );
            assert_eq!(
                m.cpu.ssp(),
                SSP,
                "{op:04X} changed the supervisor stack pointer"
            );
        }
    }
}

/// Every operation word a few more times with random registers, random
/// extension words and random status, then some further steps wherever
/// that leads: nothing may panic, the clock count must stay consistent
/// with the bus cycles, and the test bus checks that no word access is at
/// an odd address and no address is wider than 24 bits.
#[test]
fn every_operation_word_with_random_state_does_not_panic() {
    let mut rng = Rng::new(0x0BAD_5EED);
    let mut m = Machine::new(&[]);
    let pristine = m.bus.ram.clone();
    for op in 0..=0xFFFFu16 {
        for _ in 0..8 {
            m.bus.ram.copy_from_slice(&pristine);
            m.bus.faulty.clear();
            m.bus.level = 0;
            let words: Vec<u16> = std::iter::once(op)
                .chain((0..7).map(|_| rng.next() as u16))
                .collect();
            m.bus.set_words(PROGRAM, &words);
            m.cpu.reset(&mut m.bus);
            for register in 0..8 {
                // Mostly inside memory, sometimes anywhere, sometimes odd.
                let roll = rng.next();
                let address = match roll & 7 {
                    0 => rng.next(),
                    1 => (rng.next() & 0xFFFE) | 1,
                    _ => rng.next() & 0xFFFE,
                };
                m.cpu.set_a(register, address);
                m.cpu.set_d(register, rng.operand());
            }
            m.cpu.set_usp(rng.next() & 0xFFFE);
            m.cpu.set_sr(rng.next() as u16);
            if rng.next() & 15 == 0 {
                m.bus.level = (rng.next() & 7) as u8;
            }
            for _ in 0..4 {
                m.bus.log.clear();
                let clocks = m.step();
                let cycles = m.bus.reads() + m.bus.writes();
                assert_eq!(clocks, 4 * cycles + m.bus.idle_clocks(), "{op:04X}");
                assert!(clocks > 0, "{op:04X}");
                assert_eq!(m.cpu.sr() & !0xA71F, 0, "{op:04X}");
            }
        }
    }
}

// ----- the MC68EC020 ------------------------------------------------------------------------

/// Whether `op` is the first word of an instruction that the MC68020 has and
/// the MC68000 has not, from the same pages of the manual. Lines 1010 and
/// 1111 are not asked.
fn is_later_instruction(op: u16) -> bool {
    let ea = Field::of(op);
    let size = (op >> 6) & 3;
    let pc_relative = ea.is_pc_relative();
    // Bit fields: a data register or a control mode, and only an alterable
    // one for those that write: BFCHG 2, BFCLR 4, BFSET 6, BFINS 7.
    if op & 0xF8C0 == 0xE8C0 {
        return match (op >> 8) & 7 {
            2 | 4 | 6 | 7 => ea.is_dn() || ea.control_alterable(),
            _ => ea.is_dn() || ea.control(),
        };
    }
    match op & 0xFFC0 {
        // CMP2 and CHK2: byte, word, long.
        0x00C0 | 0x02C0 | 0x04C0 => return ea.control(),
        // RTM has the two register modes, CALLM the control modes.
        0x06C0 => return ea.is_dn() || ea.is_an() || ea.control(),
        // CAS; CAS2 (word, long) in the place of the immediate mode.
        0x0AC0 => return ea.memory_alterable(),
        0x0CC0 | 0x0EC0 => return ea.memory_alterable() || ea.is_immediate(),
        // CMPI with the program counter.
        0x0C00 | 0x0C40 | 0x0C80 => return pc_relative,
        // MOVES.
        0x0E00 | 0x0E40 | 0x0E80 => return ea.memory_alterable(),
        // MOVE from CCR.
        0x42C0 => return ea.data_alterable(),
        // LINK long, BKPT, EXTB.
        0x4800 | 0x4840 => return ea.is_an(),
        0x49C0 => return ea.is_dn(),
        // TST with An (not a byte), the program counter, immediate data.
        0x4A00 => return pc_relative || ea.is_immediate(),
        0x4A40 | 0x4A80 => return pc_relative || ea.is_immediate() || ea.is_an(),
        // MULU, MULS, DIVU, DIVS long.
        0x4C00 | 0x4C40 => return ea.data(),
        // RTD, MOVEC.
        0x4E40 => return matches!(op, 0x4E74 | 0x4E7A | 0x4E7B),
        _ => {}
    }
    // CHK long.
    if op & 0xF1C0 == 0x4100 {
        return ea.data();
    }
    // TRAPcc: opmodes 2, 3 and 4 in the place of registers of mode 7.
    if op & 0xF0F8 == 0x50F8 {
        return (2..=4).contains(&(op & 7));
    }
    // PACK, UNPK: register or predecrement form.
    matches!(op & 0xF1C0, 0x8140 | 0x8180) && size != 0 && ea.mode <= 1
}

#[test]
fn every_operation_word_on_the_ec020() {
    for user in [false, true] {
        for op in 0..=0xFFFFu16 {
            let common = !matches!(op >> 12, 0xA | 0xF) && is_instruction(op);
            let later = !matches!(op >> 12, 0xA | 0xF) && is_later_instruction(op);
            assert!(!(common && later), "{op:04X} is in both lists");
            let words = [
                op, 0x0010, 0x0020, 0x0030, 0x0040, 0x4E71, 0x4E71, 0x4E71, 0x4E71,
            ];
            let mut m = if user {
                Machine20::user(&words)
            } else {
                Machine20::new(&words)
            };
            for register in 0..7 {
                m.cpu.set_a(register, OPERAND + 0x40 * register as u32);
                m.cpu.set_d(register, 0x0000_0102 * (register as u32 + 1));
            }
            m.cpu.set_d(7, 3);
            let sp = m.cpu.a(7) - 8;
            m.cpu.set_a(7, sp);
            m.bus.set_word(sp, if op == 0x4E73 { 0x2000 } else { 0 });
            m.bus.set_long(sp + 2, 0x0000_2000);
            if op != 0x4E73 {
                m.bus.set_long(sp + 4, 0x0000_2000);
            }
            m.step();

            // BKPT finds nobody who answers; $0010 is no control register.
            let no_effect = op & 0xFFF8 == 0x4848 || matches!(op, 0x4E7A | 0x4E7B);
            // MOVE from SR, MOVEC and MOVES are privileged here.
            let privileged = (op < 0xA000 && is_privileged(op))
                || ((common || later)
                    && (matches!(op & 0xFFC0, 0x40C0 | 0x0E00 | 0x0E40 | 0x0E80)
                        || matches!(op, 0x4E7A | 0x4E7B)));
            let expected = match op >> 12 {
                0xA => Some(10),
                // The coprocessor number 0 with type 0, and cpSAVE and
                // cpRESTORE, are privilege violations in user state.
                0xF if user
                    && ((op >> 6) & 0x3F == 0
                        || (op & 0x0E00 != 0 && matches!((op >> 6) & 7, 4 | 5))) =>
                {
                    Some(8)
                }
                0xF => Some(11),
                _ if !common && !later => Some(4),
                _ if user && privileged => Some(8),
                _ if no_effect => Some(4),
                _ => None,
            };
            let took = [4u32, 8, 10, 11]
                .into_iter()
                .find(|&vector| m.cpu.pc() == handler(vector));
            assert_eq!(took, expected, "{op:04X} user {user}");
            assert_ne!(m.cpu.state(), State::Halted, "{op:04X}");
            if let Some(vector) = expected {
                let frame = m.cpu.ssp();
                assert_eq!(m.bus.long(frame + 2), PROGRAM, "{op:04X}");
                assert_eq!(m.bus.word(frame + 6), 4 * vector as u16, "{op:04X}");
                assert_eq!(m.cpu.d(7), 3, "{op:04X}");
            }
        }
    }
}
