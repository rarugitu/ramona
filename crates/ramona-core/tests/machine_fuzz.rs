//! Random ROMs and random inputs: whatever a program does, the machine
//! must not panic, must keep its clocks in step and must keep delivering
//! fields.

mod common;
mod machine_common;

use ramona_core::floppy::Disk;
use ramona_core::machine::{FRAME_HEIGHT, FRAME_WIDTH, Joystick, Machine, MachineConfig};

use common::asm::{dbcc, jmp, lea, move_, move_to_sr, movea, rte};
use common::{Ea, Rng, Sz};
use machine_common::{CIAA, CIAB, CODE, CUSTOM, ROM, STACK, reg};

/// Random input between two fields.
fn random_input(machine: &mut Machine, rng: &mut Rng, adf: &[u8]) {
    for _ in 0..rng.next() % 4 {
        match rng.next() % 10 {
            0 => {
                machine.key_down(rng.next() as u8);
            }
            1 => {
                machine.key_up(rng.next() as u8);
            }
            2 => machine.move_mouse(
                (rng.next() % 2) as usize,
                rng.next() as i8,
                rng.next() as i8,
            ),
            3 => {
                let bits = rng.next();
                let stick = Joystick {
                    up: bits & 1 != 0,
                    down: bits & 2 != 0,
                    left: bits & 4 != 0,
                    right: bits & 8 != 0,
                };
                machine.set_joystick((bits >> 8 & 1) as usize, stick, bits & 16 != 0);
            }
            4 => {
                let bits = rng.next();
                machine.set_mouse_buttons(
                    (bits >> 8 & 1) as usize,
                    bits & 1 != 0,
                    bits & 2 != 0,
                    bits & 4 != 0,
                );
            }
            5 => {
                let mut disk = if rng.next().is_multiple_of(2) {
                    Disk::from_adf_bytes(adf).expect("an ADF image")
                } else {
                    Disk::unformatted()
                };
                disk.set_write_protected(rng.next().is_multiple_of(2));
                let _ = machine.insert_disk((rng.next() % 5) as usize, disk);
            }
            6 => {
                machine.eject_disk((rng.next() % 5) as usize);
            }
            7 if rng.next().is_multiple_of(16) => machine.reset(),
            8 if rng.next().is_multiple_of(64) => machine.power_on(),
            9 => {
                let bits = rng.next();
                machine.set_second_fire((bits >> 8 & 1) as usize, bits & 1 != 0);
                if bits & 6 == 0 {
                    machine.set_fast_loading(bits & 8 != 0);
                }
            }
            _ => {}
        }
    }
}

/// Runs a machine on `rom` for `frames` fields with random inputs and
/// checks what must hold whatever happens.
fn torture(config: MachineConfig, rom: Vec<u8>, seed: u64, frames: u32) {
    torture_with(config, rom, seed, frames, |_, _| {});
}

/// The same, on a machine that `prepare` has changed before the first
/// instruction.
fn torture_with(
    config: MachineConfig,
    rom: Vec<u8>,
    seed: u64,
    frames: u32,
    prepare: impl Fn(&mut Machine, &mut Rng),
) {
    let mut rng = Rng::new(seed);
    let adf: Vec<u8> = (0..901_120)
        .map(|n| (n as u32).wrapping_mul(2_654_435_761) as u8)
        .collect();
    let mut machine = Machine::new(config, rom).expect("a valid machine");
    prepare(&mut machine, &mut rng);
    // The record of accesses is part of what must not fail.
    machine.record_accesses(seed.is_multiple_of(2));
    machine.watch_io(seed.is_multiple_of(4));
    for _ in 0..frames {
        random_input(&mut machine, &mut rng, &adf);
        let clock = machine.clock();
        let fields = machine.frames();
        let ended = machine.run_frame();
        // A field has ended, or the call has given up after two fields'
        // time. (An instruction can end more than one field if it waits
        // for the chip bus as long as the machine lets it.)
        assert_eq!(ended, machine.frames() > fields);
        // Not more than the limit and the longest wait of one instruction
        // on top: a field for each of its bus cycles.
        let elapsed = machine.clock() - clock;
        let per_cck = u64::from(config.model.clocks_per_colour_clock());
        assert!(elapsed <= (2 + 40) * 313 * 228 * per_cck, "{elapsed}");
        assert_eq!(machine.colour_clocks(), machine.clock() / per_cck);
        assert_eq!(machine.frame_buffer().len(), FRAME_WIDTH * FRAME_HEIGHT * 4);
        assert!(
            machine
                .frame_buffer()
                .as_chunks::<4>()
                .0
                .iter()
                .all(|pixel| pixel[3] == 255)
        );
        assert_eq!(
            machine.may_run_unthrottled(),
            machine.fast_loading() && machine.is_loading()
        );
        let (line, h) = machine.beam();
        // The beam is where the counters can be: nine bits of line number
        // on the original chips, eleven on the Enhanced Chip Set (HRM
        // Appendix C, VPOSR), and eight bits of horizontal position. A
        // program can put the line counter anywhere with VPOSW, so the 313
        // lines of a PAL field are not a limit.
        let (lines, width) = match config.model.chip_set() {
            ramona_core::agnus::ChipSet::Ocs => (512, 256),
            ramona_core::agnus::ChipSet::Ecs | ramona_core::agnus::ChipSet::Aga => (2048, 256),
        };
        assert!(
            line < lines && h < width,
            "line {line} h {h} on {config:?}, seed {seed}"
        );
        if rng.next().is_multiple_of(3) {
            machine.clear_audio();
        }
        if rng.next().is_multiple_of(8) {
            let copy = machine.clone();
            assert!(copy == machine);
            machine = copy;
        }
    }
}

/// An image of random bytes.
fn random_bytes(rng: &mut Rng, size: usize) -> Vec<u8> {
    (0..size).map(|_| rng.next() as u8).collect()
}

/// Gives a random image reset vectors and exception vectors that lead
/// into the ROM, so that the processor keeps running whatever it meets.
fn with_vectors(mut image: Vec<u8>, rng: &mut Rng) -> Vec<u8> {
    let base = if image.len() == 0x4_0000 {
        0xFC_0000
    } else {
        ROM
    };
    for vector in 0..256usize {
        let target = base + 0x400 + ((rng.next() % 0x3_0000) & !1);
        image[4 * vector..4 * vector + 4].copy_from_slice(&target.to_be_bytes());
    }
    image[0..4].copy_from_slice(&STACK.to_be_bytes());
    image[4..8].copy_from_slice(&(base + 0x400).to_be_bytes());
    image
}

/// A program of random instructions that mostly write random values to
/// the custom chip registers and the 8520s, between random other words.
fn register_storm(rng: &mut Rng, size: usize) -> Vec<u8> {
    let mut image = vec![0u8; size];
    let mut program: Vec<u16> = Vec::new();
    let mut put = |_: &mut Vec<u8>, word: u16| program.push(word);
    // Overlay off first, in most images.
    if !rng.next().is_multiple_of(4) {
        for word in [
            0x13FC, 0x0003, 0x00BF, 0xE201, 0x13FC, 0x0002, 0x00BF, 0xE001,
        ] {
            put(&mut image, word);
        }
        // In half of those the vectors go to Chip memory with it, so
        // that interrupts lead into the program and not to address 0.
        if rng.next().is_multiple_of(2) {
            for word in copy_vectors() {
                put(&mut image, word);
            }
        }
    }
    for _ in 0..0x3000 {
        match rng.next() % 16 {
            // MOVE.W #random,$DFFxxx
            0..=7 => {
                let register = (rng.next() % 0x100 * 2) as u16;
                for word in [0x33FC, rng.next() as u16, 0x00DF, 0xF000 | register] {
                    put(&mut image, word);
                }
            }
            // MOVE.B #random,$BFDx00 or $BFEx01
            8..=9 => {
                let register = (rng.next() % 16 * 0x100) as u16;
                let low = if rng.next().is_multiple_of(2) {
                    0xD000
                } else {
                    0xE001
                };
                for word in [0x13FC, rng.next() as u16 & 0xFF, 0x00BF, low | register] {
                    put(&mut image, word);
                }
            }
            // MOVE.W $DFFxxx,D0 and MOVE.B from an 8520
            10 => {
                for word in [0x3039, 0x00DF, 0xF000 | (rng.next() % 0x100 * 2) as u16] {
                    put(&mut image, word);
                }
            }
            11 => {
                let register = (rng.next() % 16 * 0x100) as u16;
                let low = if rng.next().is_multiple_of(2) {
                    0xD000
                } else {
                    0xE001
                };
                for word in [0x1039, 0x00BF, low | register] {
                    put(&mut image, word);
                }
            }
            // MOVE.L #random,address in Chip memory
            12..=13 => {
                let address = (rng.next() % 0x8_0000) & !1;
                for word in [
                    0x23FC,
                    rng.next() as u16,
                    rng.next() as u16,
                    (address >> 16) as u16,
                    address as u16,
                ] {
                    put(&mut image, word);
                }
            }
            // MOVE #random,SR with the supervisor bit kept: interrupts.
            14 => {
                for word in [0x46FC, 0x2000 | (rng.next() as u16 & 0x0700)] {
                    put(&mut image, word);
                }
            }
            _ => put(&mut image, rng.next() as u16),
        }
    }
    // Back to the start.
    for word in [0x4EF9, 0x00F8, 0x0400] {
        put(&mut image, word);
    }
    for (index, word) in program.iter().enumerate() {
        let at = 0x400 + 2 * index;
        image[at..at + 2].copy_from_slice(&word.to_be_bytes());
    }
    // Vectors: random even addresses in the program.
    let base = if size == 0x4_0000 { 0xFC_0000 } else { ROM };
    for vector in 2..256usize {
        let target = base + 0x400 + ((rng.next() % 0x1_0000) & !1);
        image[4 * vector..4 * vector + 4].copy_from_slice(&target.to_be_bytes());
    }
    image[0..4].copy_from_slice(&STACK.to_be_bytes());
    image[4..8].copy_from_slice(&CODE.to_be_bytes());
    image
}

/// How many times each test repeats its runs with other seeds: 1, or the
/// number in the environment variable `RAMONA_FUZZ_ROUNDS` for a longer
/// search (`RAMONA_FUZZ_ROUNDS=50 cargo test --release ...`).
fn rounds() -> u64 {
    std::env::var("RAMONA_FUZZ_ROUNDS")
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(1)
}

#[test]
fn roms_of_random_bytes() {
    for round in 0..rounds() {
        let mut rng = Rng::new(0xF00D + round);
        for seed in 0..6u64 {
            let size = if seed.is_multiple_of(2) {
                0x8_0000
            } else {
                0x4_0000
            };
            let image = random_bytes(&mut rng, size);
            torture(MachineConfig::a500(), image, 1000 * round + seed, 12);
        }
    }
}

#[test]
fn random_roms_with_vectors_that_keep_the_processor_running() {
    for round in 0..rounds() {
        let mut rng = Rng::new(0xBEEF + round);
        for seed in 0..8u64 {
            let size = if seed.is_multiple_of(2) {
                0x8_0000
            } else {
                0x4_0000
            };
            let image = with_vectors(random_bytes(&mut rng, size), &mut rng);
            torture(MachineConfig::a500(), image, 1000 * round + 100 + seed, 12);
        }
    }
}

#[test]
fn storms_of_random_register_writes() {
    for round in 0..rounds() {
        let mut rng = Rng::new(0xC0FFEE + round);
        for seed in 0..12 {
            let image = register_storm(&mut rng, 0x8_0000);
            torture(MachineConfig::a500(), image, 1000 * round + 200 + seed, 15);
        }
    }
}

#[test]
fn storms_on_other_configurations() {
    let mut plus = MachineConfig::a500_plus();
    plus.drives = 4;
    let mut small = MachineConfig::a500();
    small.chip_memory = 0x4_0000;
    small.slow_memory = 0;
    small.drives = 2;
    small.audio_rate = 22_050;
    let mut ntsc = MachineConfig::a500();
    ntsc.video = ramona_core::agnus::VideoStandard::Ntsc;
    for round in 0..rounds() {
        let mut rng = Rng::new(0xABCD + round);
        let aga = MachineConfig::a1200();
        for (seed, config) in [plus, small, ntsc, aga, plus, small, ntsc, aga]
            .into_iter()
            .enumerate()
        {
            let image = register_storm(&mut rng, 0x8_0000);
            torture(config, image, 1000 * round + 300 + seed as u64, 12);
        }
    }
}

// ----- Programs that aim at one part of the machine -----
//
// The storms above write anything anywhere, and so seldom get far into a
// state that takes several right steps to reach: a drive that turns with
// disk DMA running, a blitter that is started with all its registers set,
// a Copper that executes what it finds. The programs below take those
// steps and then do random things from there.

/// What a directed program is mostly about.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Theme {
    /// Register writes at random beam positions with all DMA on.
    Beam,
    /// The 8520s.
    Cia,
    /// The disk controller and the drives.
    Disk,
    /// The blitter.
    Blitter,
    /// The Copper, on lists of random words.
    Copper,
    /// Code in Chip memory that changes itself, under an overlay that
    /// comes and goes.
    Overlay,
    /// The Enhanced Chip Set: programmed beam counters and blanking,
    /// SuperHires, and the registers that go with them. The original chips
    /// get the same programs, and have to ignore most of it.
    Enhanced,
}

/// Where the interrupt handler and the restart routine of a directed
/// program are in its ROM.
const HANDLER: u32 = ROM + 0x7_0000;
const RESTART: u32 = ROM + 0x7_0100;
/// Their stack, and the long word that says where the restart routine
/// goes on with the program. Both are in Chip memory, which every
/// configuration has; that the program can overwrite them is part of the
/// test.
const FUZZ_STACK: u32 = 0x3_F000;
const RESUME: u32 = 0x3_F100;

/// A program under construction.
struct Program {
    words: Vec<u16>,
    chip_size: u32,
}

impl Program {
    fn put(&mut self, instruction: Vec<u16>) {
        self.words.extend(instruction);
    }

    /// MOVE.W #value,register.
    fn w(&mut self, register: u16, value: u16) {
        self.put(move_(
            Sz::W,
            Ea::Imm(u32::from(value)),
            Ea::AbsL(CUSTOM + u32::from(register)),
        ));
    }

    /// MOVE.L #value,register: a pointer.
    fn l(&mut self, register: u16, value: u32) {
        self.put(move_(
            Sz::L,
            Ea::Imm(value),
            Ea::AbsL(CUSTOM + u32::from(register)),
        ));
    }

    /// MOVE.B #value,address.
    fn b(&mut self, address: u32, value: u8) {
        self.put(move_(Sz::B, Ea::Imm(u32::from(value)), Ea::AbsL(address)));
    }

    /// A delay loop of `count` turns of ten clocks.
    fn spin(&mut self, count: u16) {
        self.put(move_(Sz::W, Ea::Imm(u32::from(count)), Ea::D(7)));
        self.put(dbcc(1, 7, -2));
    }

    /// An address for a DMA pointer: anywhere, and often at the edges of
    /// Chip memory.
    fn pointer(&self, rng: &mut Rng) -> u32 {
        match rng.next() % 8 {
            0 => 0,
            1 => self.chip_size - 2 * (rng.next() % 64),
            2 => self.chip_size + 2 * (rng.next() % 64),
            3 => 0x1F_FFFE - 2 * (rng.next() % 64),
            4 => rng.next(),
            _ => (rng.next() % self.chip_size) & !1,
        }
    }
}

/// A word with a liking for the values at the edges.
fn word(rng: &mut Rng) -> u16 {
    match rng.next() % 8 {
        0 => 0,
        1 => 0xFFFF,
        2 => 0x8000,
        3 => 0x7FFF,
        4 => 1,
        _ => rng.next() as u16,
    }
}

/// One random step of a program about `theme`.
fn step(program: &mut Program, rng: &mut Rng, theme: Theme) {
    match theme {
        Theme::Beam => {
            // Somewhere else on the screen, then a register that the
            // display or a DMA channel depends on.
            program.spin((rng.next() % 700) as u16);
            const REGISTERS: [u16; 24] = [
                reg::BPLCON0,
                reg::BPLCON0,
                reg::BPLCON1,
                reg::BPLCON2,
                reg::DDFSTRT,
                reg::DDFSTOP,
                reg::DIWSTRT,
                reg::DIWSTOP,
                reg::BPL1MOD,
                reg::BPL2MOD,
                reg::DMACON,
                reg::DMACON,
                0x02A, // VPOSW
                0x02C, // VHPOSW
                0x02E, // COPCON
                reg::COPJMP1,
                0x08A, // COPJMP2
                reg::ADKCON,
                reg::INTENA,
                reg::INTREQ,
                0x142, // SPR0CTL
                0x140, // SPR0POS
                0x1DC, // BEAMCON0
                0x1E4, // DIWHIGH
            ];
            match rng.next() % 8 {
                0 => {
                    // A bit-plane, sprite, audio or Copper pointer.
                    let register = match rng.next() % 4 {
                        0 => reg::BPL1PTH + (rng.next() % 6 * 4) as u16,
                        1 => 0x120 + (rng.next() % 8 * 4) as u16,
                        2 => 0x0A0 + (rng.next() % 4 * 0x10) as u16,
                        _ => reg::COP1LCH + (rng.next() % 2 * 4) as u16,
                    };
                    let pointer = program.pointer(rng);
                    program.l(register, pointer);
                }
                1 => {
                    // An audio channel: length, period, volume.
                    let channel = 0x0A0 + (rng.next() % 4 * 0x10) as u16;
                    program.w(channel + 4, word(rng));
                    program.w(channel + 6, word(rng) % 300);
                    program.w(channel + 8, word(rng));
                }
                2 => program.w((rng.next() % 0x100 * 2) as u16, word(rng)),
                _ => {
                    let register = REGISTERS[rng.next() as usize % REGISTERS.len()];
                    program.w(register, word(rng));
                }
            }
        }
        Theme::Enhanced => {
            program.spin((rng.next() % 700) as u16);
            match rng.next() % 12 {
                // A scan rate: lines and fields from a few counts to the
                // longest, sometimes of a size that a program would use.
                // A line of a few positions has no slot left for the
                // processor: it then waits as long as the machine lets it
                // for every access, and the program gets nowhere. That is
                // tried too, but seldom.
                0 if rng.next().is_multiple_of(32) => program.w(0x1C0, word(rng)), // HTOTAL
                0 | 1 => program.w(0x1C0, 0x60 + (rng.next() % 0xA0) as u16),
                2 => program.w(0x1C8, word(rng)), // VTOTAL
                3 => program.w(0x1C8, 100 + (rng.next() % 600) as u16),
                // BEAMCON0: any bits, or the programmed counters and
                // blanking with the rest at random.
                4 => program.w(0x1DC, word(rng)),
                5 => program.w(0x1DC, (rng.next() as u16 & 0x50A0) | 0x0080),
                // HSSTOP to VBSTOP, and HSSTRT, VSSTRT and HCENTER.
                6 => program.w(0x1C2 + (rng.next() % 7 * 2) as u16, word(rng) & 0x07FF),
                7 => program.w(0x1DE + (rng.next() % 3 * 2) as u16, word(rng)),
                // SuperHires, with any planes, modes and ENBPLCN3.
                8 => program.w(reg::BPLCON0, rng.next() as u16 | 0x0040),
                9 => {
                    // BPLCON3, and BPLCON2 with the genlock bits.
                    program.w(0x106, word(rng));
                    program.w(reg::BPLCON2, word(rng));
                }
                10 => {
                    // A sprite with all bits of its position, and colours.
                    let sprite = 0x140 + (rng.next() % 8 * 8) as u16;
                    program.w(sprite, word(rng));
                    program.w(sprite + 2, word(rng));
                    program.w(sprite + 4, word(rng));
                    program.w(0x180 + (rng.next() % 32 * 2) as u16, word(rng));
                }
                _ => program.w(0x1E4, word(rng)), // DIWHIGH
            }
        }
        Theme::Cia => {
            let base = if rng.next().is_multiple_of(2) {
                CIAA
            } else {
                CIAB
            };
            let register = base + 0x100 * (rng.next() % 16);
            match rng.next() % 8 {
                0 => program.put(move_(Sz::B, Ea::AbsL(register), Ea::D(0))),
                // The addresses that select both chips, or none.
                1 => program.b(0xBF_C001 + 0x100 * (rng.next() % 16), rng.next() as u8),
                2 => program.b(0xBF_F000 + 0x100 * (rng.next() % 16), rng.next() as u8),
                // A word access reaches both data bus halves.
                3 => program.put(move_(
                    Sz::W,
                    Ea::Imm(rng.next() & 0xFFFF),
                    Ea::AbsL(0xBF_D000 + 0x100 * (rng.next() % 16)),
                )),
                // Timers that run out soon, and their control registers.
                4 => {
                    let timer = 4 + 2 * (rng.next() % 2);
                    program.b(base + 0x100 * timer, rng.next() as u8 % 8);
                    program.b(base + 0x100 * (timer + 1), 0);
                    program.b(base + 0x100 * (0xE + rng.next() % 2), rng.next() as u8);
                }
                // The interrupt mask.
                5 => program.b(base + 0xD00, 0x80 | rng.next() as u8),
                _ => program.b(register, rng.next() as u8),
            }
            program.spin((rng.next() % 60) as u16);
        }
        Theme::Disk => {
            let prb = CIAB + 0x100;
            match rng.next() % 12 {
                // Motor and selection of any set of drives.
                0 => {
                    let motor = (rng.next() as u8 & 1) << 7;
                    let selects = (rng.next() as u8 & 0xF) << 3;
                    let rest = rng.next() as u8 & 7;
                    program.b(prb, 0x78 | motor | rest);
                    program.b(prb, motor | !selects & 0x78 | rest);
                }
                // A step pulse.
                1 => {
                    let lines = rng.next() as u8 & 0xFE;
                    program.b(prb, lines);
                    program.b(prb, lines | 1);
                }
                2 => program.b(prb, rng.next() as u8),
                3 => {
                    let pointer = program.pointer(rng);
                    program.l(reg::DSKPTH, pointer);
                }
                4 => program.w(
                    reg::DSKSYNC,
                    if rng.next().is_multiple_of(2) {
                        0x4489
                    } else {
                        word(rng)
                    },
                ),
                5 => program.w(reg::ADKCON, word(rng)),
                // A transfer started as the manual says, of any length,
                // read or write.
                6..=8 => {
                    let length = match rng.next() % 4 {
                        0 => 0x8000 | word(rng),
                        1 => 0x8000 | (rng.next() as u16 & 0x4000) | (rng.next() % 16) as u16,
                        2 => 0x8000 | (rng.next() % 0x2000) as u16,
                        _ => 0xC000 | (rng.next() % 0x40) as u16,
                    };
                    program.w(reg::DMACON, 0x8210);
                    program.w(reg::DSKLEN, 0x4000);
                    program.w(reg::DSKLEN, length);
                    program.w(reg::DSKLEN, length);
                }
                9 => program.w(reg::DSKLEN, word(rng)),
                10 => program.w(0x026, word(rng)), // DSKDAT
                _ => program.put(move_(
                    Sz::W,
                    Ea::AbsL(
                        CUSTOM
                            + if rng.next().is_multiple_of(2) {
                                0x01A
                            } else {
                                0x008
                            },
                    ),
                    Ea::D(0),
                )),
            }
            program.spin(word(rng) % 3000);
        }
        Theme::Blitter => {
            match rng.next() % 16 {
                0 => program.w(reg::BLTCON0, word(rng)),
                1 => program.w(reg::BLTCON1, word(rng)),
                2 => program.w(reg::BLTAFWM, word(rng)),
                3 => program.w(reg::BLTALWM, word(rng)),
                4..=6 => {
                    let register = reg::BLTCPTH + (rng.next() % 4 * 4) as u16;
                    let pointer = program.pointer(rng);
                    program.l(register, pointer);
                }
                7 => program.w(reg::BLTCMOD + (rng.next() % 4 * 2) as u16, word(rng)),
                8 => program.w(0x070 + (rng.next() % 3 * 2) as u16, word(rng)),
                // Priority and enable.
                9 => program.w(reg::DMACON, (rng.next() as u16 & 0x8000) | 0x0400),
                10 => program.w(reg::DMACON, (rng.next() as u16 & 0x8000) | 0x0040),
                // The registers of the Enhanced Chip Set.
                11 => {
                    program.w(0x05C, word(rng)); // BLTSIZV
                    program.w(0x05E, word(rng) % 64); // BLTSIZH
                }
                12 => program.w(0x05A, word(rng)), // BLTCON0L
                // A blit: sizes small and large, and 0 for the largest.
                _ => {
                    let size = match rng.next() % 4 {
                        0 => word(rng),
                        1 => (((rng.next() % 8) << 6) | (rng.next() % 8)) as u16,
                        2 => (((rng.next() % 300) << 6) | (rng.next() % 4)) as u16,
                        _ => (((rng.next() % 4) << 6) | (rng.next() % 64)) as u16,
                    };
                    program.w(reg::BLTSIZE, size);
                }
            }
            if rng.next().is_multiple_of(4) {
                program.spin((rng.next() % 2000) as u16);
            }
        }
        Theme::Copper => {
            match rng.next() % 6 {
                0 => {
                    let pointer = program.pointer(rng);
                    program.l(reg::COP1LCH + (rng.next() % 2 * 4) as u16, pointer);
                }
                1 => program.w(reg::COPJMP1 + (rng.next() % 2 * 2) as u16, 0),
                2 => program.w(0x02E, rng.next() as u16), // COPCON: the danger bit
                3 => program.w(reg::DMACON, 0x83FF),
                4 => program.w(0x08C, word(rng)), // COPINS
                _ => {}
            }
            program.spin(word(rng) % 8000);
        }
        Theme::Overlay => match rng.next() % 8 {
            // The overlay on or off.
            0 | 1 => {
                program.b(CIAA + 0x200, 0x03);
                program.b(CIAA, rng.next() as u8 & 3);
            }
            // A word or a long word somewhere in the first kilobytes
            // behind the vectors, where the code is that runs.
            2 | 3 => program.put(move_(
                Sz::W,
                Ea::Imm(u32::from(word(rng))),
                Ea::AbsL(0x400 + ((rng.next() % 0x1C00) & !1)),
            )),
            4 => program.put(move_(
                Sz::L,
                Ea::Imm(rng.next()),
                Ea::AbsL(0x400 + ((rng.next() % 0x1C00) & !1)),
            )),
            // A jump into Chip memory, or into the ROM image that lies
            // over it. What is there is random code, or this program
            // itself; the next exception or interrupt brings the processor
            // back to the instruction after the jump.
            5 => {
                // MOVE.L #next,RESUME is five words and JMP is three.
                let next = CODE + 2 * (program.words.len() as u32 + 5 + 3);
                program.put(move_(Sz::L, Ea::Imm(next), Ea::AbsL(RESUME)));
                program.put(jmp(Ea::AbsL(0x400 + ((rng.next() % 0x1C00) & !1))));
            }
            // The RESET instruction: the overlay comes back under the
            // program.
            6 if rng.next().is_multiple_of(4) => program.put(vec![0x4E70]),
            _ => program.spin((rng.next() % 100) as u16),
        },
    }
}

/// The instructions that copy the 256 vectors from the start of the ROM
/// to address 0, for a program that has switched the overlay off.
fn copy_vectors() -> Vec<u16> {
    let mut words = Vec::new();
    words.extend(lea(Ea::AbsL(ROM), 0));
    words.extend(lea(Ea::AbsL(0), 1));
    words.extend(move_(Sz::W, Ea::Imm(255), Ea::D(0)));
    words.extend(move_(Sz::L, Ea::Inc(0), Ea::Inc(1)));
    words.extend(dbcc(1, 0, -4));
    words
}

/// A ROM with a program about `theme`: a preamble that brings the machine
/// into the state the theme needs, `steps` random steps, and a jump back.
/// The interrupt vectors lead to a handler that takes the requests back,
/// all other vectors to a routine that goes on with the program where
/// [`RESUME`] says: after the preamble, or after the last jump into the
/// unknown. For [`Theme::Overlay`] the interrupts lead there too, so that
/// random code that loops is left at the next vertical blank.
fn directed_rom(rng: &mut Rng, theme: Theme, config: MachineConfig, steps: usize) -> Vec<u8> {
    let mut program = Program {
        words: Vec::new(),
        chip_size: config.chip_memory as u32,
    };
    program.put(lea(Ea::AbsL(FUZZ_STACK), 7));
    // Overlay off, and the vectors of the ROM copied to where the
    // processor now finds them.
    program.b(CIAA + 0x200, 0x03);
    program.b(CIAA, 0x02);
    program.put(copy_vectors());
    // The drive lines are outputs.
    program.b(CIAB + 0x300, 0xFF);
    program.b(CIAB + 0x100, 0xFF);
    program.w(reg::INTENA, 0x7FFF);
    program.w(reg::INTREQ, 0x7FFF);
    match theme {
        Theme::Beam | Theme::Copper | Theme::Enhanced => {
            program.l(reg::COP1LCH, 0x1000);
            program.l(reg::COP1LCH + 4, 0x2000);
            program.w(reg::COPJMP1, 0);
            program.w(reg::DIWSTRT, 0x2C81);
            program.w(reg::DIWSTOP, 0x2CC1);
            program.w(reg::DDFSTRT, 0x0038);
            program.w(reg::DDFSTOP, 0x00D0);
            program.w(reg::BPLCON0, (rng.next() as u16 & 0xF000) | 0x0200);
            for plane in 0..6u16 {
                let pointer = program.pointer(rng);
                program.l(reg::BPL1PTH + 4 * plane, pointer);
            }
            for sprite in 0..8u16 {
                let pointer = program.pointer(rng);
                program.l(0x120 + 4 * sprite, pointer);
            }
            program.w(reg::DMACON, 0x83FF | (rng.next() as u16 & 0x0400));
        }
        Theme::Disk => {
            // Motor on for drive 0, and the drive stays selected.
            program.b(CIAB + 0x100, 0x7F);
            program.b(CIAB + 0x100, 0x77);
            program.w(reg::ADKCON, 0x7FFF);
            program.w(reg::ADKCON, 0x9500);
            program.w(reg::DSKSYNC, 0x4489);
            program.l(reg::DSKPTH, 0x1_0000);
            program.w(reg::DMACON, 0x8210);
        }
        Theme::Blitter => {
            program.w(reg::DMACON, 0x8240 | (rng.next() as u16 & 0x0400));
        }
        Theme::Cia | Theme::Overlay => {}
    }
    program.w(reg::INTENA, 0xC000 | rng.next() as u16 & 0x3FFF);
    // MOVE.L #start,RESUME (five words) and MOVE #$2000,SR (two).
    let start = CODE + 2 * (program.words.len() as u32 + 5 + 2);
    program.put(move_(Sz::L, Ea::Imm(start), Ea::AbsL(RESUME)));
    program.put(move_to_sr(Ea::Imm(0x2000)));
    assert_eq!(start, CODE + 2 * program.words.len() as u32);
    for _ in 0..steps {
        // Mostly the theme, now and then another one.
        let theme = if rng.next().is_multiple_of(16) {
            [
                Theme::Beam,
                Theme::Cia,
                Theme::Disk,
                Theme::Blitter,
                Theme::Copper,
            ][rng.next() as usize % 5]
        } else {
            theme
        };
        step(&mut program, rng, theme);
    }
    program.put(jmp(Ea::AbsL(start)));

    // The rest of the image is random: with the overlay on it is what
    // lies at the addresses of Chip memory.
    let mut image = random_bytes(rng, 0x8_0000);
    let mut place = |address: u32, words: &[u16]| {
        for (index, word) in words.iter().enumerate() {
            let at = (address - ROM) as usize + 2 * index;
            image[at..at + 2].copy_from_slice(&word.to_be_bytes());
        }
    };
    assert!(program.words.len() < 0x3_0000);
    place(CODE, &program.words);
    // The handler: all requests taken back, both ICRs read.
    let mut handler = Vec::new();
    handler.extend(move_(
        Sz::W,
        Ea::Imm(0x7FFF),
        Ea::AbsL(CUSTOM + u32::from(reg::INTREQ)),
    ));
    handler.extend(move_(Sz::B, Ea::AbsL(CIAA + 0xD00), Ea::D(6)));
    handler.extend(move_(Sz::B, Ea::AbsL(CIAB + 0xD00), Ea::D(6)));
    handler.extend(rte());
    place(HANDLER, &handler);
    let mut restart = Vec::new();
    restart.extend(move_to_sr(Ea::Imm(0x2700)));
    restart.extend(lea(Ea::AbsL(FUZZ_STACK), 7));
    restart.extend(handler[..handler.len() - 1].iter().copied());
    restart.extend(movea(Sz::L, Ea::AbsL(RESUME), 0));
    restart.extend(move_to_sr(Ea::Imm(0x2000)));
    restart.extend(jmp(Ea::Ind(0)));
    place(RESTART, &restart);
    for vector in 2..256usize {
        let target = if (25..=31).contains(&vector) && theme != Theme::Overlay {
            HANDLER
        } else {
            RESTART
        };
        image[4 * vector..4 * vector + 4].copy_from_slice(&target.to_be_bytes());
    }
    image[0..4].copy_from_slice(&FUZZ_STACK.to_be_bytes());
    image[4..8].copy_from_slice(&CODE.to_be_bytes());
    image
}

/// Fills Chip memory with random words; with `copper`, most of them make
/// Copper instructions that do something: moves to registers that exist,
/// waits for positions on the screen, skips.
fn fill_chip_memory(machine: &mut Machine, rng: &mut Rng, copper: bool) {
    let memory = machine.chip_memory_mut();
    for pair in memory.as_chunks_mut::<4>().0 {
        let (first, second) = if !copper {
            (rng.next() as u16, rng.next() as u16)
        } else {
            match rng.next() % 8 {
                // MOVE to any register.
                0..=2 => ((rng.next() % 0x100 * 2) as u16, word(rng)),
                // MOVE to a Copper jump strobe or a location register.
                3 => (0x080 + (rng.next() % 6 * 2) as u16, rng.next() as u16),
                // WAIT and SKIP for a position in the upper lines.
                4 => (
                    (((rng.next() % 0x40) << 8) | (rng.next() % 0x100) | 1) as u16,
                    0xFFFE | (rng.next() as u16 & 1),
                ),
                5 => (rng.next() as u16 | 1, rng.next() as u16),
                _ => (rng.next() as u16, rng.next() as u16),
            }
        };
        pair[..2].copy_from_slice(&first.to_be_bytes());
        pair[2..].copy_from_slice(&second.to_be_bytes());
    }
}

/// Runs directed programs about `theme` on the usual configurations.
fn directed(theme: Theme, seed_base: u64, frames: u32) {
    let mut plus = MachineConfig::a500_plus();
    plus.drives = 2;
    let mut small = MachineConfig::a500();
    small.chip_memory = 0x4_0000;
    small.drives = 3;
    let mut ntsc = MachineConfig::a500();
    ntsc.video = ramona_core::agnus::VideoStandard::Ntsc;
    let configs = [MachineConfig::a500(), plus, small, ntsc];
    for round in 0..rounds() {
        let mut rng = Rng::new(seed_base + round);
        for (index, config) in configs.into_iter().enumerate() {
            let image = directed_rom(&mut rng, theme, config, 600);
            let seed = seed_base + 1000 * round + index as u64;
            torture_with(config, image, seed, frames, |machine, rng| {
                match theme {
                    Theme::Copper => fill_chip_memory(machine, rng, true),
                    Theme::Overlay | Theme::Beam | Theme::Enhanced => {
                        fill_chip_memory(machine, rng, false)
                    }
                    Theme::Blitter if rng.next().is_multiple_of(2) => {
                        fill_chip_memory(machine, rng, false);
                    }
                    _ => {}
                }
                if theme == Theme::Disk && rng.next().is_multiple_of(2) {
                    let image: Vec<u8> = (0..901_120u32).map(|n| (n >> 3) as u8).collect();
                    let disk = Disk::from_adf_bytes(&image).expect("an ADF image");
                    let _ = machine.insert_disk(0, disk);
                }
            });
        }
    }
}

#[test]
fn register_writes_at_random_beam_positions_with_dma_on() {
    directed(Theme::Beam, 0x1_0000, 10);
}

#[test]
fn random_programming_of_the_8520s() {
    directed(Theme::Cia, 0x2_0000, 10);
}

#[test]
fn disk_dma_with_random_lengths_with_and_without_disks() {
    directed(Theme::Disk, 0x3_0000, 12);
}

#[test]
fn blits_with_random_registers() {
    directed(Theme::Blitter, 0x4_0000, 10);
}

#[test]
fn copper_lists_of_random_words() {
    directed(Theme::Copper, 0x5_0000, 10);
}

#[test]
fn code_that_changes_itself_under_the_overlay() {
    directed(Theme::Overlay, 0x6_0000, 10);
}

#[test]
fn random_scan_rates_and_modes_of_the_enhanced_chip_set() {
    directed(Theme::Enhanced, 0x8_0000, 10);
}

#[test]
fn the_directed_programs_get_to_the_parts_they_aim_at() {
    // Without this the tests above could pass by doing nothing.
    let run_on = |config: MachineConfig, theme: Theme, seen: &dyn Fn(&Machine) -> bool| {
        let mut rng = Rng::new(0x7_0000);
        let image = directed_rom(&mut rng, theme, config, 600);
        let mut machine = Machine::new(config, image).expect("a valid machine");
        fill_chip_memory(&mut machine, &mut rng, theme == Theme::Copper);
        if theme == Theme::Disk {
            let image: Vec<u8> = (0..901_120u32).map(|n| (n >> 3) as u8).collect();
            let disk = Disk::from_adf_bytes(&image).expect("an ADF image");
            machine.insert_disk(0, disk).unwrap();
        }
        // Ten fields and some more. (A processor that gets no slot on the
        // chip bus takes fields for one instruction.) Some of the states
        // last for a few instructions only, so the steps are small.
        while machine.clock() <= 3_000_000 {
            machine.run_clocks(20);
            if seen(&machine) {
                return;
            }
        }
        panic!("{theme:?} never got there");
    };
    let run = |theme, seen: &dyn Fn(&Machine) -> bool| run_on(MachineConfig::a500(), theme, seen);
    let enhanced = |seen: &dyn Fn(&Machine) -> bool| {
        run_on(MachineConfig::a500_plus(), Theme::Enhanced, seen);
    };
    enhanced(&|m| m.denise().bplcon0() & 0x7040 == 0x2040);
    enhanced(&|m| m.beam().0 > 320);
    enhanced(&|m| m.beam().1 > 0xE4);
    enhanced(&|m| m.agnus().in_programmed_horizontal_blank(m.beam().1));
    run(Theme::Beam, &|m| m.denise().bplcon0() & 0x7000 != 0);
    run(Theme::Beam, &|m| m.agnus().dmaconr() & 0x0300 == 0x0300);
    run(Theme::Cia, &|m| m.cia_a().irq() || m.cia_b().irq());
    run(Theme::Disk, &|m| {
        m.drive(0).unwrap().motor_on() && m.agnus().disk_pointer() != 0x1_0000
    });
    run(Theme::Disk, &|m| m.drive(0).unwrap().cylinder() > 0);
    run(Theme::Disk, &|m| m.disk(0).unwrap().has_dirty_tracks());
    run(Theme::Blitter, &|m| m.agnus().dmaconr() & 0x4000 != 0);
    run(Theme::Copper, &|m| {
        let copper = m.agnus().copper();
        copper.pc != copper.location[0] && copper.pc != copper.location[1]
    });
    run(Theme::Overlay, &|m| m.overlay() && m.cpu().pc() < 0x2000);
    run(Theme::Overlay, &|m| !m.overlay() && m.cpu().pc() < 0x2000);
}

// ----- Saved states at random moments -----

/// Runs two machines on `rom` with the same random inputs. One runs
/// straight through. The other is saved at random moments, between any two
/// instructions of whatever the program is doing, and replaced by what its
/// state gives: by a new machine, or by itself after it has run on and
/// gone back to the state. The two must stay the same machine, with the
/// same picture and the same sound.
///
/// No record of accesses is kept here: the records are not part of a
/// state.
fn saved_at_random_moments(
    config: MachineConfig,
    rom: Vec<u8>,
    seed: u64,
    frames: u32,
    prepare: impl Fn(&mut Machine, &mut Rng),
) {
    let adf: Vec<u8> = (0..901_120)
        .map(|n| (n as u32).wrapping_mul(2_654_435_761) as u8)
        .collect();
    // Every disk in a drive was made from this image or from none.
    let images = [Some(&adf[..]); 4];
    let mut straight = Machine::new(config, rom.clone()).expect("a valid machine");
    prepare(&mut straight, &mut Rng::new(seed));
    let mut chained = Machine::new(config, rom.clone()).expect("a valid machine");
    prepare(&mut chained, &mut Rng::new(seed));
    let mut inputs_straight = Rng::new(seed + 1);
    let mut inputs_chained = Rng::new(seed + 1);
    let mut moments = Rng::new(seed + 2);
    for frame in 0..frames {
        random_input(&mut straight, &mut inputs_straight, &adf);
        random_input(&mut chained, &mut inputs_chained, &adf);
        for _ in 0..1 + moments.next() % 2 {
            let clocks = u64::from(moments.next() % 60_000) + 1;
            straight.run_clocks(clocks);
            chained.run_clocks(clocks);
            for _ in 0..moments.next() % 4 {
                straight.step_instruction();
                chained.step_instruction();
            }
            let state = chained.save_state();
            let loaded = match moments.next() % 3 {
                0 => None,
                _ => Some(Machine::from_state(&state, rom.clone(), &images)),
            };
            match loaded {
                Some(Ok(loaded)) => {
                    assert!(
                        loaded == chained,
                        "seed {seed}, field {frame}: the state gives another machine"
                    );
                    chained = loaded;
                }
                Some(Err(error)) => panic!("seed {seed}, field {frame}: {error}"),
                None => {
                    // On, somewhere else, and back.
                    chained.run_clocks(u64::from(moments.next() % 30_000) + 1);
                    if let Err(error) = chained.load_state(&state, &images) {
                        panic!("seed {seed}, field {frame}: {error}");
                    }
                }
            }
            assert!(chained == straight, "seed {seed}, field {frame}");
        }
        assert_eq!(straight.run_frame(), chained.run_frame());
        assert!(
            straight.frame_buffer() == chained.frame_buffer(),
            "seed {seed}, field {frame}: the picture"
        );
        assert!(
            straight.audio_samples() == chained.audio_samples(),
            "seed {seed}, field {frame}: the sound"
        );
        assert!(chained == straight, "seed {seed}, field {frame}");
        if moments.next().is_multiple_of(3) {
            straight.clear_audio();
            chained.clear_audio();
        }
    }
}

/// States at random moments of directed programs about `theme`, on the
/// usual configurations.
fn directed_states(theme: Theme, seed_base: u64, frames: u32) {
    let mut plus = MachineConfig::a500_plus();
    plus.drives = 2;
    let mut small = MachineConfig::a500();
    small.chip_memory = 0x4_0000;
    small.drives = 3;
    let mut ntsc = MachineConfig::a500();
    ntsc.video = ramona_core::agnus::VideoStandard::Ntsc;
    let configs = [MachineConfig::a500(), plus, small, ntsc];
    for round in 0..rounds() {
        let mut rng = Rng::new(seed_base + round);
        for (index, config) in configs.into_iter().enumerate() {
            let image = directed_rom(&mut rng, theme, config, 600);
            let seed = seed_base + 1000 * round + index as u64;
            saved_at_random_moments(config, image, seed, frames, |machine, rng| {
                match theme {
                    Theme::Copper => fill_chip_memory(machine, rng, true),
                    Theme::Overlay | Theme::Beam | Theme::Enhanced => {
                        fill_chip_memory(machine, rng, false)
                    }
                    Theme::Blitter if rng.next().is_multiple_of(2) => {
                        fill_chip_memory(machine, rng, false);
                    }
                    _ => {}
                }
                if theme == Theme::Disk {
                    // The image of `saved_at_random_moments`.
                    let image: Vec<u8> = (0..901_120)
                        .map(|n| (n as u32).wrapping_mul(2_654_435_761) as u8)
                        .collect();
                    let disk = Disk::from_adf_bytes(&image).expect("an ADF image");
                    let _ = machine.insert_disk(0, disk);
                }
            });
        }
    }
}

#[test]
fn states_at_random_moments_of_register_writes_with_dma_on() {
    directed_states(Theme::Beam, 0x11_0000, 5);
}

#[test]
fn states_at_random_moments_of_the_8520s() {
    directed_states(Theme::Cia, 0x12_0000, 5);
}

#[test]
fn states_at_random_moments_of_disk_dma() {
    directed_states(Theme::Disk, 0x13_0000, 8);
}

#[test]
fn states_at_random_moments_of_blits() {
    directed_states(Theme::Blitter, 0x14_0000, 5);
}

#[test]
fn states_at_random_moments_of_copper_lists() {
    directed_states(Theme::Copper, 0x15_0000, 5);
}

#[test]
fn states_at_random_moments_of_code_under_the_overlay() {
    directed_states(Theme::Overlay, 0x16_0000, 5);
}

#[test]
fn states_at_random_moments_of_the_enhanced_chip_set() {
    directed_states(Theme::Enhanced, 0x18_0000, 5);
}

#[test]
fn states_at_random_moments_of_random_roms_and_storms() {
    let mut small = MachineConfig::a500();
    small.chip_memory = 0x4_0000;
    small.slow_memory = 0;
    small.drives = 2;
    small.audio_rate = 22_050;
    let mut plus = MachineConfig::a500_plus();
    plus.drives = 4;
    for round in 0..rounds() {
        let mut rng = Rng::new(0x17_0000 + round);
        let seed = 0x17_0000 + 1000 * round;
        // Random bytes: the processor is soon halted or in a tight loop
        // of exceptions.
        let image = random_bytes(&mut rng, 0x4_0000);
        saved_at_random_moments(MachineConfig::a500(), image, seed, 4, |_, _| {});
        let image = with_vectors(random_bytes(&mut rng, 0x8_0000), &mut rng);
        saved_at_random_moments(MachineConfig::a500(), image, seed + 1, 4, |_, _| {});
        for (index, config) in [MachineConfig::a500(), plus, small].into_iter().enumerate() {
            let image = register_storm(&mut rng, 0x8_0000);
            saved_at_random_moments(config, image, seed + 2 + index as u64, 5, |_, _| {});
        }
    }
}
