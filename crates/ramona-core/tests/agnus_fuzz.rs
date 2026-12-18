//! Random register writes and random memory: Agnus must not panic, the beam
//! must advance in every step, and the same input must give the same output.

#[path = "agnus_common/mod.rs"]
mod common;

use common::Random;
use ramona_core::agnus::{
    Agnus, ChipMemory, ChipSet, RegisterBus, Slot, VideoStandard, cck_per_line, lines_per_frame,
    reg,
};

/// Chip memory filled with random words, which also get overwritten at
/// random. Checks the addresses Agnus asks for.
struct RandomMemory {
    words: Vec<u16>,
    limit: u32,
    reads: u64,
}

impl RandomMemory {
    fn new(random: &mut Random, limit: u32) -> Self {
        let words = (0..0x1_0000).map(|_| random.next() as u16).collect();
        Self {
            words,
            limit,
            reads: 0,
        }
    }
}

impl ChipMemory for RandomMemory {
    fn read_word(&mut self, address: u32) -> u16 {
        assert_eq!(address & 1, 0, "odd address {address:#x}");
        assert!(
            address < self.limit,
            "address {address:#x} beyond the pointer width"
        );
        self.reads += 1;
        self.words[(address as usize / 2) % self.words.len()]
    }

    fn write_word(&mut self, _address: u32, _value: u16) {
        panic!("Agnus's display side never writes memory");
    }
}

/// A bus that folds everything written to it into a checksum.
#[derive(Default)]
struct HashBus {
    hash: u64,
    writes: u64,
    /// Offset of the last write.
    last: u16,
}

impl RegisterBus for HashBus {
    fn write_register(&mut self, offset: u16, value: u16) {
        assert_eq!(offset & 1, 0);
        assert!(offset < 0x200);
        self.writes += 1;
        self.last = offset;
        self.hash = (self.hash ^ u64::from(offset) << 16 ^ u64::from(value))
            .wrapping_mul(0x0000_0100_0000_01B3)
            .rotate_left(7);
    }
}

/// What a run leaves behind.
#[derive(Debug, PartialEq)]
struct Outcome {
    agnus: Agnus,
    hash: u64,
    writes: u64,
    reads: u64,
    frames: u32,
    slots: [u64; 7],
}

fn kind(slot: Slot) -> usize {
    match slot {
        Slot::Free => 0,
        Slot::Refresh => 1,
        Slot::Disk => 2,
        Slot::Audio(channel) => {
            assert!(channel < 4);
            3
        }
        Slot::Sprite(sprite) => {
            assert!(sprite < 8);
            4
        }
        Slot::Bitplane(plane) => {
            assert!((1..=6).contains(&plane));
            5
        }
        Slot::Copper => 6,
    }
}

/// The registers that set the beam counters or the length of lines and
/// fields.
fn is_beam_register(offset: u16) -> bool {
    matches!(
        offset & 0x01FE,
        reg::VPOSW | reg::VHPOSW | reg::BEAMCON0 | reg::HTOTAL | reg::VTOTAL
    )
}

/// Runs `frames` fields. About every `interval` steps a random register gets
/// a random value. With `tame`, the registers that move the beam are left
/// alone, so that the length of lines and fields can be checked as well.
/// (That works on the original chip set only: there the Copper, which runs
/// on random memory, cannot reach these registers.)
fn run(
    standard: VideoStandard,
    chip_set: ChipSet,
    seed: u64,
    frames: u32,
    interval: u64,
    tame: bool,
) -> Outcome {
    let mut random = Random(seed);
    let limit = if chip_set == ChipSet::Ecs {
        0x20_0000
    } else {
        0x8_0000
    };
    let mut memory = RandomMemory::new(&mut random, limit);
    let mut bus = HashBus::default();
    let mut agnus = Agnus::new(standard, chip_set);
    // Start with everything on, so that the first fields are not idle.
    agnus.write_register(reg::DMACON, 0x87FF);
    let mut done = 0;
    let mut slots = [0u64; 7];
    let mut steps = 0u64;
    let mut line_steps = 0u32;
    let mut frame_lines = 0u32;
    while done < frames {
        if random.below(interval) == 0 {
            // Mostly a register of Agnus, now and then any register at all,
            // also odd offsets and offsets beyond $1FE.
            let offset = match random.below(8) {
                0 => random.next() as u16,
                1 => reg::DMACON,
                2 => reg::BPLCON0,
                3 => [reg::DDFSTRT, reg::DDFSTOP, reg::DIWSTRT, reg::DIWSTOP]
                    [random.below(4) as usize],
                4 => reg::COP1LCH + 2 * random.below(7) as u16,
                5 => reg::SPR0PTH + 2 * random.below(48) as u16,
                6 => reg::BPL1PTH + 2 * random.below(22) as u16,
                _ => 2 * random.below(256) as u16,
            };
            let beam_register = is_beam_register(offset);
            if !(tame && beam_register) {
                let value = random.next() as u16;
                let before = agnus.beam();
                agnus.write_register(offset, value);
                if !beam_register {
                    assert_eq!(agnus.beam(), before, "write to {offset:#x} moved the beam");
                }
            }
            // Reads, too.
            let offset = random.next() as u16;
            let before = agnus.clone();
            let value = agnus.read_register(offset);
            match offset & 0x01FE {
                reg::DMACONR | reg::VPOSR | reg::VHPOSR => {
                    assert!(value.is_some());
                    assert_eq!(agnus, before, "a read changed the state");
                }
                reg::COPJMP1 | reg::COPJMP2 => assert_eq!(value, None),
                _ => {
                    assert_eq!(value, None);
                    assert_eq!(agnus, before, "a read changed the state");
                }
            }
            agnus.set_blitter_status(random.below(2) == 0, random.below(2) == 0);
            let at = random.below(0x1_0000) as usize;
            memory.words[at] = random.next() as u16;
        }

        let (v, h) = agnus.beam();
        let length = agnus.line_length();
        let lines = agnus.frame_lines();
        assert!(h < 256 && v < 2048, "beam out of range: ({v}, {h})");
        let foretold = agnus.peek_slot();
        let writes = bus.writes;
        let slot = agnus.step(&mut memory, &mut bus);
        assert_eq!(slot, foretold, "peek_slot was wrong at ({v}, {h:#x})");
        assert!(
            bus.writes - writes <= 1,
            "more than one register write in a slot"
        );
        slots[kind(slot)] += 1;
        steps += 1;

        // The beam always advances: one position to the right, or to the
        // start of the next line, or to the start of the next field. The one
        // exception is a slot in which the Copper itself wrote a register
        // that sets the beam (ECS with the danger bit): then the beam is
        // where the Copper put it, plus one.
        let (v2, h2) = agnus.beam();
        let events = agnus.events();
        // (On the original chip set BEAMCON0, HTOTAL and VTOTAL are not
        // registers of Agnus; a MOVE to their addresses goes to the bus and
        // does nothing here.)
        let copper_set_beam =
            chip_set == ChipSet::Ecs && bus.writes > writes && is_beam_register(bus.last);
        assert!(!(tame && copper_set_beam));
        if copper_set_beam {
            assert_ne!((v2, h2), (v, h), "the beam stood still");
            if v2 == 0 && h2 == 0 {
                done += 1;
            }
        } else if h2 == h + 1 {
            assert_eq!(v2, v);
        } else {
            assert_eq!(h2, 0, "from ({v}, {h:#x}) to ({v2}, {h2:#x})");
            assert!(h + 1 >= length);
            if v2 == v + 1 {
                assert!(v2 < lines || !tame);
            } else {
                assert_eq!(v2, 0);
                assert!(v + 1 >= lines);
                done += 1;
            }
        }
        // The events belong to the slot just done.
        if tame {
            assert_eq!(events.line_start, h == 0);
        } else if events.line_start {
            assert_eq!(h, 0);
        }
        if events.frame_start {
            assert!(events.line_start);
            assert_eq!(v, 0);
        }

        if tame {
            line_steps += 1;
            if h2 == 0 {
                assert!(
                    line_steps == 227 || line_steps == 228,
                    "line of {line_steps}"
                );
                if standard == VideoStandard::Pal {
                    assert_eq!(line_steps, u32::from(cck_per_line(standard, false)));
                }
                line_steps = 0;
                frame_lines += 1;
                if v2 == 0 {
                    let short = u32::from(lines_per_frame(standard, false));
                    assert!(
                        frame_lines == short || frame_lines == short + 1,
                        "field of {frame_lines}"
                    );
                    frame_lines = 0;
                }
            }
        }
        assert!(
            steps < u64::from(frames) * 2048 * 256,
            "the fields do not end"
        );
    }
    Outcome {
        agnus,
        hash: bus.hash,
        writes: bus.writes,
        reads: memory.reads,
        frames: done,
        slots,
    }
}

#[test]
fn pal_ocs_random_writes_for_hundreds_of_fields() {
    let outcome = run(
        VideoStandard::Pal,
        ChipSet::Ocs,
        0x1234_5678_9ABC_DEF1,
        300,
        2000,
        true,
    );
    assert_eq!(outcome.frames, 300);
    let total: u64 = outcome.slots.iter().sum();
    // 300 fields of 312 or 313 lines of 227 colour clocks.
    assert!((300 * 312 * 227..=300 * 313 * 227).contains(&total));
    // Four refresh slots in every line, whatever was written.
    assert_eq!(outcome.slots[1] * 227, total * 4);
    // The run did something of every kind.
    for (index, &count) in outcome.slots.iter().enumerate() {
        assert!(count > 0, "no slot of kind {index}");
    }
    assert!(outcome.reads > 0 && outcome.writes > 0);
}

#[test]
fn other_machines_random_writes() {
    for (standard, chip_set, seed) in [
        (VideoStandard::Ntsc, ChipSet::Ocs, 11),
        (VideoStandard::Pal, ChipSet::Ecs, 12),
        (VideoStandard::Ntsc, ChipSet::Ecs, 13),
    ] {
        // ECS can change the line length through BEAMCON0, so only the OCS
        // run checks the lengths.
        let tame = chip_set == ChipSet::Ocs;
        let outcome = run(standard, chip_set, seed, 120, 1500, tame);
        assert_eq!(outcome.frames, 120);
        assert!(outcome.slots[1] > 0);
    }
}

#[test]
fn wild_writes_to_the_beam_registers() {
    // VPOSW, VHPOSW and on ECS BEAMCON0, HTOTAL and VTOTAL at random as
    // well, and a write every few slots: the beam still advances in every
    // step and the fields still end.
    for (standard, chip_set, seed) in [
        (VideoStandard::Pal, ChipSet::Ocs, 21),
        (VideoStandard::Ntsc, ChipSet::Ocs, 22),
        (VideoStandard::Pal, ChipSet::Ecs, 23),
        (VideoStandard::Ntsc, ChipSet::Ecs, 24),
    ] {
        let outcome = run(standard, chip_set, seed, 60, 40, false);
        assert_eq!(outcome.frames, 60);
    }
}

#[test]
fn deterministic() {
    let first = run(VideoStandard::Pal, ChipSet::Ocs, 99, 40, 300, false);
    let second = run(VideoStandard::Pal, ChipSet::Ocs, 99, 40, 300, false);
    assert_eq!(first, second);
    let other = run(VideoStandard::Pal, ChipSet::Ocs, 100, 40, 300, false);
    assert_ne!(first.hash, other.hash);
}
