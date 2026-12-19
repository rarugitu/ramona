//! The MC68000 and the MC68EC020 side by side: random instructions that
//! both have, with the same registers and the same memory, must give the
//! same registers, memory and condition codes wherever the Programmer's
//! Reference Manual (PRM) says that they agree.

mod common;

use common::ec020::Machine20;
use common::*;
use ramona_core::cpu::State;

/// What the manual says is different, or leaves open, for this word.
enum Verdict {
    Same,
    /// The condition codes in this mask are undefined.
    Except(u8),
    Different,
}

fn verdict(op: u16, old: &Machine) -> Verdict {
    let mode = op >> 3 & 7;
    match op {
        // MOVE from SR is privileged on the MC68EC020, and its status
        // register has more bits.
        _ if op & 0xFFC0 == 0x40C0 => Verdict::Different,
        // MOVE to SR, ANDI, EORI, ORI to SR, STOP: T0 and M exist.
        _ if op & 0xFFC0 == 0x46C0 || matches!(op, 0x007C | 0x027C | 0x0A7C | 0x4E72) => {
            Verdict::Different
        }
        // RTE has another frame.
        0x4E73 => Verdict::Different,
        // A displacement byte of $FF means 32 bits.
        _ if op >> 12 == 6 && op & 0xFF == 0xFF => Verdict::Different,
        // MOVEM -(An) stores another value for An itself. (An)+ and -(An)
        // are the only modes in which the MC68000 reads or writes more.
        _ if op & 0xFF80 == 0x4880 && mode == 4 => Verdict::Different,
        // BCD: N and V are undefined.
        _ if op & 0xFFC0 == 0x4800 || op & 0xB1F0 == 0x8100 => Verdict::Except(N | V),
        // DIVU, DIVS with an overflow: N and Z are undefined.
        _ if op & 0xF0C0 == 0x80C0 && old.cpu.ccr() & V != 0 => Verdict::Except(N | Z),
        _ => Verdict::Same,
    }
}

#[test]
fn shared_instructions_agree() {
    let mut rng = Rng::new(0x68_0020);
    let mut compared = 0u32;
    let mut lines = [0u32; 16];
    // Made once and copied: the vectors, the handlers and the operand area.
    let (mut old_start, mut new_start) = (Machine::new(&[]), Machine20::new(&[]));
    for at in (DATA..DATA + 0x2000).step_by(4) {
        let value = at.wrapping_mul(0x9E37_79B9).rotate_left(at / 4 % 32);
        old_start.bus.set_long(at, value);
        new_start.bus.set_long(at, value);
    }
    for _ in 0..400_000 {
        let op = rng.next() as u16;
        // Bits 10-8 of a brief extension word are the scale and the mark of
        // the full one on the MC68020; the MC68000 wants them zero.
        let extensions = [0; 4].map(|_| rng.next() as u16 & 0xF8FE);
        let words = [&[op][..], &extensions, &[0x4E71; 4]].concat();
        let mut old = Machine {
            cpu: old_start.cpu.clone(),
            bus: old_start.bus.clone(),
        };
        let mut new = Machine20 {
            cpu: new_start.cpu.clone(),
            bus: new_start.bus.clone(),
        };
        old.bus.set_words(PROGRAM, &words);
        new.bus.set_words(PROGRAM, &words);
        old.cpu.reset(&mut old.bus);
        new.cpu.reset(&mut new.bus);
        let user = rng.next().is_multiple_of(2);
        let status = if user { 0 } else { 0x2700 } | (rng.next() as u16 & 0x1F);
        old.cpu.set_sr(status);
        new.cpu.set_sr(status);
        for r in 0..8 {
            let value = rng.operand();
            old.cpu.set_d(r, value);
            new.cpu.set_d(r, value);
        }
        for r in 0..7 {
            // Around the operand area, even more often than not.
            let odd = u32::from(rng.next().is_multiple_of(8));
            let value = DATA + (rng.next() & 0x1FFE) + odd;
            old.cpu.set_a(r, value);
            new.cpu.set_a(r, value);
        }
        let (old_before, new_before) = (old.cpu.exception_count(), new.cpu.exception_count());
        old.step();
        new.step();
        // What ends in an exception on either is covered elsewhere: the
        // frames are different, and so is what is allowed (operands at odd
        // addresses).
        if old.cpu.exception_count() != old_before {
            let vector = old.cpu.last_exception_vector();
            // Traps of instructions are the same on both.
            if matches!(vector, 5..=7 | 32..=47) {
                assert_eq!(new.cpu.last_exception_vector(), vector, "{op:04X}");
            }
            continue;
        }
        // A stack pointer at an odd address: a double fault there.
        if old.cpu.state() == State::Halted {
            continue;
        }
        let difference = match verdict(op, &old) {
            Verdict::Same => 0,
            Verdict::Except(mask) => mask,
            Verdict::Different => continue,
        };
        assert_eq!(
            new.cpu.exception_count(),
            new_before,
            "{op:04X} {extensions:04X?}: exception {}",
            new.cpu.last_exception_vector()
        );
        let what = format!("{op:04X} {extensions:04X?} {status:04X}");
        for r in 0..8 {
            assert_eq!(new.cpu.d(r), old.cpu.d(r), "{what}: D{r}");
            assert_eq!(new.cpu.a(r), old.cpu.a(r), "{what}: A{r}");
        }
        assert_eq!(new.cpu.usp(), old.cpu.usp(), "{what}");
        assert_eq!(new.cpu.pc(), old.cpu.pc(), "{what}");
        assert_eq!(
            new.cpu.state() == State::Running,
            old.cpu.state() == State::Running
        );
        assert_eq!(
            new.cpu.sr() & !u16::from(difference),
            old.cpu.sr() & !u16::from(difference),
            "{what}: status"
        );
        assert!(new.bus.ram == old.bus.ram, "{what}: memory");
        compared += 1;
        lines[usize::from(op >> 12)] += 1;
    }
    assert!(compared > 150_000, "only {compared}");
    for (line, &count) in lines.iter().enumerate() {
        assert!(
            count > 1000 || matches!(line, 0xA | 0xF),
            "line {line:X}: only {count}"
        );
    }
}
