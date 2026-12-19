//! Random code on the MC68EC020: whatever a program does, with bus errors,
//! interrupts, ports of every width and the cache on or off, the processor
//! must not panic, and every step must come to an end.
//!
//! `RAMONA_FUZZ_ROUNDS=200 cargo test --release -p ramona-core --test
//! cpu_ec020_fuzz` runs more of it.

mod common;

use common::ec020::*;
use common::*;
use ramona_core::bus::{InterruptAck, Port};
use ramona_core::cpu::State;

fn rounds() -> u64 {
    std::env::var("RAMONA_FUZZ_ROUNDS")
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(1)
}

/// More clock periods than any step takes. The longest are a chain of
/// throwaway frames around the whole memory and the RESET instruction; an
/// ordinary instruction stays below a few hundred.
const LIMIT: u32 = 200_000_000;

/// Runs `steps` steps of whatever is in memory, with disturbances.
fn torture(mut m: Machine20, rng: &mut Rng, steps: u32) {
    m.bus.quiet = true;
    let mut executed = 0;
    for number in 0..steps {
        match rng.next() % 512 {
            0 => m.bus.level = (rng.next() % 8) as u8,
            1 => m.bus.fail_in = Some(rng.next() % 64),
            2 => {
                let start = rng.next() & 0xFFFC;
                m.bus.faulty = vec![(start, start + (rng.next() & 0xFF))];
            }
            3 => m.bus.faulty.clear(),
            4 => {
                m.bus.port = [Port::Long, Port::Word, Port::Byte][(rng.next() % 3) as usize];
            }
            5 => {
                m.bus.ack = match rng.next() % 3 {
                    0 => InterruptAck::Autovector,
                    1 => InterruptAck::Vector(rng.next() as u8),
                    _ => InterruptAck::Spurious,
                };
            }
            6 => m.cpu.set_vbr(rng.next() & 0xFC00),
            7 => {
                m.bus.cpu_space = (0..16)
                    .map(|n| (0x1_0000 * (n / 8) + 4 * (n % 8), rng.next()))
                    .collect();
            }
            8 => {
                // Registers that point into memory again.
                for r in 0..8 {
                    m.cpu.set_a(r, rng.next() & 0xFFFF);
                }
            }
            _ => {}
        }
        // A twin with the same past has the same future.
        let twin = number
            .is_multiple_of(1024)
            .then(|| (m.cpu.clone(), m.bus.clone()));
        let (exceptions, running) = (m.cpu.exception_count(), m.cpu.state() == State::Running);
        let clocks = m.cpu.step(&mut m.bus);
        executed += u32::from(running && m.cpu.exception_count() == exceptions);
        assert!((1..LIMIT).contains(&clocks), "{clocks}");
        if let Some((mut cpu, mut bus)) = twin {
            assert_eq!(cpu.step(&mut bus), clocks);
            assert!(cpu == m.cpu && bus.ram == m.bus.ram);
        }
        if m.cpu.state() == State::Halted {
            m.bus.fail_in = None;
            m.bus.faulty.clear();
            let start = rng.next() & 0xFFFE;
            m.bus.set_long(0, rng.next() & 0xFFFC);
            m.bus.set_long(4, start);
            m.cpu.reset(&mut m.bus);
        }
        if m.cpu.state() == State::Stopped {
            m.bus.level = 7 - m.bus.level % 2 * 7;
        }
    }
    // Otherwise the test would be about exceptions only.
    assert!(executed > steps / 4, "only {executed} of {steps} steps");
}

#[test]
fn memory_full_of_random_words() {
    for round in 0..rounds() {
        let mut rng = Rng::new(0xEC02_0000 + round);
        for _ in 0..4 {
            let mut m = Machine20::new(&[]);
            for at in (0x400..RAM_SIZE).step_by(4) {
                m.bus.set_long(at, rng.next());
            }
            m.cpu.reset(&mut m.bus);
            torture(m, &mut rng, 30_000);
        }
    }
}

/// Mostly the instructions that only this processor has, so that they are
/// not drowned by exceptions.
#[test]
fn programs_of_the_new_instructions() {
    const WORDS: [(u16, u16); 22] = [
        (0xE8C0, 0x073F), // bit fields
        (0x4C00, 0x007F), // MULx.L, DIVx.L
        (0x4C00, 0x007F),
        (0x00C0, 0x063F), // CMP2, CHK2, CALLM, RTM
        (0x08C0, 0x063F), // CAS, CAS2
        (0x0E00, 0x00FF), // MOVES
        (0x4E7A, 0x0001), // MOVEC
        (0x4E73, 0x0007), // RTE, RTD, RTS, TRAPV, RTR
        (0x50F8, 0x0F07), // TRAPcc
        (0x8140, 0x0E0F), // PACK
        (0x8180, 0x0E0F), // UNPK
        (0x4848, 0x0007), // BKPT
        (0x4808, 0x0007), // LINK.L
        (0x4E50, 0x000F), // LINK, UNLK
        (0x4100, 0x0E3F), // CHK.L
        (0xF000, 0x0FFF), // line F
        (0x2030, 0x0E07), // MOVE.L (d8,An,Xn),Dn: full extension words
        (0x21B0, 0x0E07), // MOVE.L indexed, indexed
        (0x48C0, 0x043F), // MOVEM
        (0x46C0, 0x003F), // MOVE to SR
        (0x60FF, 0x0F00), // Bcc.L
        (0x4E40, 0x000F), // TRAP
    ];
    for round in 0..rounds() {
        let mut rng = Rng::new(0x00C0_FFEE + round);
        for _ in 0..4 {
            let mut m = Machine20::new(&[]);
            for at in (0x400..RAM_SIZE).step_by(2) {
                let word = match rng.next() % 3 {
                    0 => {
                        let (base, variable) = WORDS[(rng.next() % 22) as usize];
                        base | rng.next() as u16 & variable
                    }
                    1 => rng.next() as u16 & 0x0FFF,
                    _ => rng.next() as u16 & 0x00FF,
                };
                m.bus.set_word(at, word);
            }
            for vector in 2..256 {
                m.bus.set_long(vector * 4, rng.next() & 0xFFFE);
            }
            m.cpu.reset(&mut m.bus);
            torture(m, &mut rng, 30_000);
        }
    }
}
