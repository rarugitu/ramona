//! States that earlier versions of this code wrote still load, and the
//! machines in them go on as they did (the rules for that are in the
//! module `state`, "Versions").
//!
//! The states are in `tests/fixtures/states/<generation>/`, as bytes made
//! by the version that wrote them:
//!
//! - `1`: every section in its first version. The code of that time had no
//!   second fire button, no fast loading, and of the Enhanced Chip Set
//!   only a part.
//! - `2`: `BORD`, `AGNS` and `DENI` in their second version, with all of
//!   that.
//! - `3`: the sections as in `2`. A machine of that time starts its
//!   processor half a line after the chips
//!   (`machine::PROCESSOR_START_CLOCKS`); the machines in `1` and `2` started
//!   both together, so a new machine no longer gets to exactly the moment at
//!   which those were saved.
//!
//! Next to each state is a text file with what the version that wrote it
//! did with the machine afterwards: for each of the next fields a checksum
//! of the picture, the sound, the memory, the clock and the registers of
//! the processor. A state that loads and goes on differently fails here.
//!
//! The programs in the states are the ones in this file, written for this
//! test; the disk is synthetic. **Do not change them**: a state names its
//! ROM and its disk by their checksums. To make the states of a new
//! generation, name it in [`GENERATIONS`] and run
//!
//! ```sh
//! RAMONA_STATE_GENERATION=<name> cargo test -p ramona-core \
//!     --test machine_old_states -- --ignored write_the_states
//! ```

mod common;
mod machine_common;

use std::path::PathBuf;

use ramona_core::floppy::Disk;
use ramona_core::machine::{Joystick, Machine, MachineConfig};
use ramona_core::state::crc32;

use common::asm::{BTST, add, addq, bit_static, lea, move_, move_to_sr, moveq, rte, subq};
use common::{Ea, Sz};
use machine_common::{Asm, CIAA, CIAB, CODE, CUSTOM, cc, reg, rom_image};

/// The generations of states that must load.
const GENERATIONS: [&str; 3] = ["1", "2", "3"];

/// The generation that the present code makes by itself, byte for byte the
/// same machine. When a change of the emulation ends that on purpose, make a
/// new generation; the older ones still have to load and go on as they did.
const PRESENT: &str = "3";

/// For how many fields the machines are followed after they were saved.
const FIELDS: usize = 12;

/// Where the programs keep their stack: in Chip memory, which every
/// configuration has.
const CHIP_STACK: u32 = 0x7_F000;
/// A counter of vertical blanks.
const TICKS: u32 = 0x7_F100;
/// The buffer of the disk program.
const BUFFER: u32 = 0x1_0000;
/// Port B of CIA-B, the lines of the drives.
const PRB: u32 = CIAB + 0x100;

/// One machine that is saved.
struct Scene {
    name: &'static str,
    config: MachineConfig,
    rom: Vec<u8>,
    /// The image of the disk in the internal drive.
    disk: Option<Vec<u8>>,
    /// Brings a new machine to the moment at which it is saved.
    run: fn(&mut Machine),
}

// ----- The programs -----

/// Reads the word at `address` into a data register and adds it to D7.
fn take(asm: &mut Asm, address: u32) {
    asm.put(move_(Sz::W, Ea::AbsL(address), Ea::D(6)));
    asm.put(add(Sz::W, Ea::D(6), 7));
}

/// Fills `words` words at `address` with D1, which grows by `step`.
fn fill(asm: &mut Asm, address: u32, words: u16, step: u32) {
    asm.put(lea(Ea::AbsL(address), 1));
    asm.put(move_(Sz::W, Ea::Imm(u32::from(words) - 1), Ea::D(0)));
    let top = asm.here();
    asm.put(move_(Sz::W, Ea::D(1), Ea::Inc(1)));
    asm.put(add(Sz::W, Ea::Imm(step), 1));
    asm.dbra(0, top);
}

/// A display of `planes` bit-planes at `at` with a Copper list at $400 that
/// changes the background colour down the screen, a sprite, a sample, and
/// a blit in every vertical blank. `setup` adds register writes, `blit`
/// starts the blit.
fn show(setup: fn(&mut Asm), bplcon0: u16, planes: u32, at: u32, blit: fn(&mut Asm, u32)) -> Asm {
    const PLANE: u32 = 0x2800;
    let mut asm = Asm::new();
    asm.boot();
    asm.put(lea(Ea::AbsL(CHIP_STACK), 7));
    // The Copper list, written by the program word by word.
    let mut list: Vec<(u16, u16)> = Vec::new();
    for plane in 0..planes {
        let address = at + plane * PLANE;
        let register = reg::BPL1PTH + 4 * plane as u16;
        list.push((register, (address >> 16) as u16));
        list.push((register + 2, address as u16));
    }
    for sprite in 0..8u16 {
        let address: u16 = if sprite == 0 { 0x3100 } else { 0x3180 };
        list.push((reg::SPR0PTH + 4 * sprite, 0));
        list.push((reg::SPR0PTL + 4 * sprite, address));
    }
    for line in (0x30u16..0xF0).step_by(16) {
        list.push((line << 8 | 1, 0xFFFE));
        list.push((reg::COLOR00, line * 0x011));
    }
    list.push((0xFFFF, 0xFFFE));
    asm.put(lea(Ea::AbsL(0x400), 2));
    for (first, second) in list {
        let long = u32::from(first) << 16 | u32::from(second);
        asm.put(move_(Sz::L, Ea::Imm(long), Ea::Inc(2)));
    }
    // A square wave, and a sprite of sixteen lines at line $60.
    asm.put(moveq(0x7F, 1));
    fill(&mut asm, 0x3000, 16, 0x10F3);
    asm.write_l(0x6050_7000, 0x3100);
    fill(&mut asm, 0x3104, 32, 0x0331);
    asm.write_l(0, 0x3144);
    asm.write_l(0, 0x3180);
    for plane in 0..planes {
        fill(
            &mut asm,
            at + plane * PLANE + 0x400,
            0x600,
            1 + 0x100 * plane,
        );
    }
    asm.custom(reg::DIWSTRT, 0x2C81);
    asm.custom(reg::DIWSTOP, 0x2CC1);
    asm.custom(
        reg::DDFSTRT,
        if bplcon0 & 0x8000 != 0 { 0x3C } else { 0x38 },
    );
    asm.custom(
        reg::DDFSTOP,
        if bplcon0 & 0x8000 != 0 { 0xD4 } else { 0xD0 },
    );
    asm.custom(reg::BPLCON0, bplcon0);
    asm.custom(reg::BPLCON1, 0x0021);
    asm.custom(reg::BPLCON2, 0x0024);
    asm.custom(reg::BPL1MOD, 0);
    asm.custom(reg::BPL2MOD, 0);
    for colour in 0..32u16 {
        asm.custom(reg::COLOR00 + 2 * colour, (colour * 0x421) & 0xFFF);
    }
    setup(&mut asm);
    asm.custom_l(reg::COP1LCH, 0x400);
    asm.custom(reg::COPJMP1, 0);
    asm.custom_l(reg::AUD0LCH, 0x3000);
    asm.custom(reg::AUD0LEN, 16);
    asm.custom(reg::AUD0PER, 300);
    asm.custom(reg::AUD0VOL, 48);
    asm.custom(reg::POTGO, 0xFF00);
    asm.custom(reg::DMACON, 0x83E1);
    asm.custom(reg::INTENA, 0x7FFF);
    asm.custom(reg::INTREQ, 0x7FFF);
    asm.custom(reg::INTENA, 0xC020);
    asm.put(move_to_sr(Ea::Imm(0x2000)));
    let top = asm.here();
    // Everything the user can do, the beam, and the chips' numbers.
    for register in [
        reg::JOY0DAT,
        reg::JOY1DAT,
        reg::POTGOR,
        reg::VPOSR,
        reg::VHPOSR,
        reg::DMACONR,
        0x07C,
    ] {
        take(&mut asm, CUSTOM + u32::from(register));
    }
    asm.put(move_(Sz::B, Ea::AbsL(CIAA), Ea::D(6)));
    asm.put(add(Sz::W, Ea::D(6), 7));
    asm.put(move_(Sz::W, Ea::D(7), Ea::AbsL(TICKS + 8)));
    asm.branch(cc::T, top);
    asm.custom(reg::INTREQ, 0x0020);
    asm.put(addq(Sz::L, 1, Ea::AbsL(TICKS)));
    blit(&mut asm, at);
    asm.put(rte());
    asm
}

/// The ROM of a display program: the vertical blank handler is found by
/// its first instruction, the only write of $0020 to INTREQ.
fn show_rom(asm: &Asm) -> Vec<u8> {
    let first = move_(
        Sz::W,
        Ea::Imm(0x0020),
        Ea::AbsL(CUSTOM + u32::from(reg::INTREQ)),
    );
    let at = asm
        .words()
        .windows(first.len())
        .position(|words| words == first)
        .expect("the handler");
    rom_image(CODE, &[(24 + 3, CODE + 2 * at as u32)], &[asm])
}

/// Copies 64 rows of 20 words one plane further.
fn common_blit(asm: &mut Asm, at: u32) {
    asm.custom(reg::BLTCON0, 0x39F0);
    asm.custom(reg::BLTCON1, 0);
    asm.custom(reg::BLTAFWM, 0xFFFF);
    asm.custom(reg::BLTALWM, 0xFFFF);
    asm.custom_l(reg::BLTAPTH, at + 0x800);
    asm.custom_l(reg::BLTDPTH, at + 0x2800 + 0x600);
    asm.custom(reg::BLTAMOD, 0);
    asm.custom(reg::BLTDMOD, 0);
    asm.custom(reg::BLTSIZE, 64 << 6 | 20);
}

/// The same with the size registers of the Enhanced Chip Set.
fn enhanced_blit(asm: &mut Asm, at: u32) {
    asm.custom(reg::BLTCON0, 0x3900);
    asm.custom(0x05A, 0x00F0); // BLTCON0L
    asm.custom(reg::BLTCON1, 0);
    asm.custom(reg::BLTAFWM, 0xFFFF);
    asm.custom(reg::BLTALWM, 0xFFFF);
    asm.custom_l(reg::BLTAPTH, at + 0x800);
    asm.custom_l(reg::BLTDPTH, at + 0x2800 + 0x600);
    asm.custom(reg::BLTAMOD, 0);
    asm.custom(reg::BLTDMOD, 0);
    asm.custom(0x05C, 80); // BLTSIZV
    asm.custom(0x05E, 20); // BLTSIZH
}

/// A delay of `turns` turns of a loop.
fn delay(asm: &mut Asm, turns: u32) {
    asm.put(move_(Sz::L, Ea::Imm(turns), Ea::D(0)));
    let top = asm.here();
    asm.put(subq(Sz::L, 1, Ea::D(0)));
    asm.branch(cc::NE, top);
}

/// A program that starts the internal drive, steps to cylinder 2, and then
/// reads the track and writes it back, for ever.
fn disk_rom() -> Vec<u8> {
    let mut asm = Asm::new();
    asm.boot();
    asm.put(lea(Ea::AbsL(CHIP_STACK), 7));
    asm.write_b(0xFF, CIAB + 0x300);
    asm.write_b(0xFF, PRB);
    asm.write_b(0x7F, PRB); // motor
    asm.write_b(0x77, PRB); // and drive 0
    let wait = asm.here();
    asm.put(bit_static(BTST, 5, Ea::AbsL(CIAA)));
    asm.branch(cc::NE, wait);
    for _ in 0..2 {
        asm.write_b(0x74, PRB); // inward, a step
        asm.write_b(0x75, PRB);
        delay(&mut asm, 1_500);
    }
    delay(&mut asm, 8_000);
    let top = asm.here();
    for write in [false, true] {
        // D5 says what is going on.
        asm.put(moveq(i8::from(write), 5));
        asm.custom(reg::DSKLEN, 0x4000);
        asm.custom(reg::DSKSYNC, 0x4489);
        asm.custom(reg::ADKCON, 0x7F00);
        asm.custom(reg::ADKCON, if write { 0x9100 } else { 0x9500 });
        asm.custom_l(reg::DSKPTH, BUFFER);
        asm.custom(reg::INTREQ, 0x0002);
        asm.custom(reg::DMACON, 0x8210);
        let length = 0x8000 | if write { 0x4000 } else { 0 } | 0x0600;
        asm.custom(reg::DSKLEN, length);
        asm.custom(reg::DSKLEN, length);
        let wait = asm.here();
        asm.put(addq(Sz::W, 1, Ea::AbsL(TICKS)));
        asm.put(bit_static(
            BTST,
            1,
            Ea::AbsL(CUSTOM + u32::from(reg::INTREQR) + 1),
        ));
        asm.branch(cc::EQ, wait);
    }
    asm.branch(cc::T, top);
    rom_image(CODE, &[], &[&asm])
}

/// A disk whose sectors hold a byte each that says which they are.
fn plain_adf() -> Vec<u8> {
    (0..901_120u32).map(|n| (n / 512 * 7) as u8).collect()
}

// ----- The scenes -----

/// Input of every kind, and time.
fn with_input(machine: &mut Machine) {
    for _ in 0..4 {
        machine.run_frame();
    }
    machine.clear_audio();
    machine.move_mouse(0, 5, -9);
    machine.set_mouse_buttons(0, true, true, false);
    let stick = Joystick {
        up: true,
        right: true,
        ..Joystick::default()
    };
    machine.set_joystick(1, stick, true);
    machine.key_down(0x45);
    machine.run_frame();
    machine.run_clocks(70_001);
}

/// Whether the disk program is at its writing half.
fn writing(machine: &Machine) -> bool {
    machine.cpu().d(5) == 1
}

/// To the middle of a transfer.
fn to_the_transfer(machine: &mut Machine, write: bool) {
    for _ in 0..200_000 {
        machine.run_clocks(500);
        let left = machine.disk_controller().words_remaining();
        if writing(machine) == write && (0x100..0x400).contains(&left) {
            return;
        }
    }
    panic!("no transfer");
}

fn scenes() -> Vec<Scene> {
    let no_setup: fn(&mut Asm) = |_| {};
    let a500 = show(no_setup, 0x4200, 4, 0x1_0000, common_blit);
    // An ECS display: high resolution from the upper half of the megabyte,
    // a window set with DIWHIGH, and a blit with the new size registers.
    let plus = show(
        |asm| {
            asm.custom(0x1E4, 0x2100); // DIWHIGH
            asm.custom(0x02E, 0x0002); // COPCON
        },
        0xA200,
        2,
        0xC_0000,
        enhanced_blit,
    );
    // Programmed lines and fields: BEAMCON0 with VARBEAMEN and PAL.
    let beam = show(
        |asm| {
            asm.custom(0x1C0, 0x0071); // HTOTAL
            asm.custom(0x1C8, 524); // VTOTAL
            asm.custom(0x1DC, 0x00A0); // BEAMCON0
        },
        0x2200,
        2,
        0x1_0000,
        common_blit,
    );
    let scene = |name, config, rom, disk, run| Scene {
        name,
        config,
        rom,
        disk,
        run,
    };
    vec![
        scene(
            "a500-display",
            MachineConfig::a500(),
            show_rom(&a500),
            None,
            with_input,
        ),
        scene(
            "a500-disk-read",
            MachineConfig::a500(),
            disk_rom(),
            Some(plain_adf()),
            |machine| to_the_transfer(machine, false),
        ),
        scene(
            "a500-disk-write",
            MachineConfig::a500(),
            disk_rom(),
            Some(plain_adf()),
            |machine| to_the_transfer(machine, true),
        ),
        scene(
            "a500-plus-display",
            MachineConfig::a500_plus(),
            show_rom(&plus),
            None,
            with_input,
        ),
        scene(
            "a500-plus-programmed-beam",
            MachineConfig::a500_plus(),
            show_rom(&beam),
            None,
            with_input,
        ),
    ]
}

// ----- Saving and checking -----

/// The checksum of what can be seen, heard and read of a machine.
fn fingerprint(machine: &Machine) -> u32 {
    let mut bytes = machine.frame_buffer().to_vec();
    for &sample in machine.audio_samples() {
        bytes.extend(sample.to_le_bytes());
    }
    bytes.extend(machine.chip_memory());
    bytes.extend(machine.slow_memory());
    bytes.extend(machine.clock().to_le_bytes());
    bytes.extend(machine.frames().to_le_bytes());
    bytes.extend(machine.cpu().pc().to_le_bytes());
    for n in 0..8 {
        bytes.extend(machine.cpu().d(n).to_le_bytes());
        bytes.extend(machine.cpu().a(n).to_le_bytes());
    }
    crc32(&bytes)
}

/// Runs a machine on, with the input of a host, and gives the fingerprint
/// after each field.
fn follow(machine: &mut Machine) -> Vec<u32> {
    (0..FIELDS)
        .map(|field| {
            match field {
                2 => machine.set_mouse_buttons(0, false, false, false),
                4 => machine.set_joystick(1, Joystick::default(), false),
                6 => {
                    machine.key_up(0x45);
                }
                8 => machine.set_mouse_buttons(0, false, true, true),
                _ => {}
            }
            machine.run_frame();
            let print = fingerprint(machine);
            if field % 3 == 2 {
                machine.clear_audio();
            }
            print
        })
        .collect()
}

fn directory(generation: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/states")
        .join(generation)
}

/// A new machine brought to the moment of its scene.
fn staged(scene: &Scene) -> Machine {
    let mut machine = Machine::new(scene.config, scene.rom.clone()).expect("a valid machine");
    if let Some(adf) = &scene.disk {
        let disk = Disk::from_adf_bytes(adf).expect("an ADF image");
        machine.insert_disk(0, disk).expect("a drive");
    }
    (scene.run)(&mut machine);
    machine
}

#[test]
fn states_of_every_earlier_version_load_and_go_on_as_they_did() {
    for generation in GENERATIONS {
        for scene in scenes() {
            let path = directory(generation).join(scene.name);
            let state = std::fs::read(path.with_extension("state")).expect("the state");
            let expected = std::fs::read_to_string(path.with_extension("txt")).expect("its text");
            let images = [scene.disk.as_deref(), None, None, None];
            let mut machine = match Machine::from_state(&state, scene.rom.clone(), &images) {
                Ok(machine) => machine,
                Err(error) => panic!("{} of generation {generation}: {error}", scene.name),
            };
            let name = scene.name;
            // The present code gets to the same machine by itself...
            assert!(
                generation != PRESENT || fingerprint(&staged(&scene)) == fingerprint(&machine),
                "{name} of generation {generation}: the machine of today is another one"
            );
            // ... the state can be saved again ...
            let again = Machine::from_state(&machine.save_state(), scene.rom.clone(), &images)
                .expect("the state saved again");
            assert!(again == machine, "{name} of generation {generation}");
            // ... and the machine goes on as it did then.
            let lines: Vec<String> = follow(&mut machine)
                .iter()
                .map(|print| format!("{print:08X}"))
                .collect();
            assert_eq!(
                lines,
                expected.lines().collect::<Vec<_>>(),
                "{name} of generation {generation}"
            );
        }
    }
}

#[test]
fn the_scenes_show_what_they_are_made_for() {
    for scene in scenes() {
        let mut machine = staged(&scene);
        match scene.name {
            "a500-disk-read" | "a500-disk-write" => {
                assert_eq!(writing(&machine), scene.name == "a500-disk-write");
                assert_eq!(machine.drive(0).unwrap().cylinder(), 2);
                let left = machine.disk_controller().words_remaining();
                let pointer = machine.agnus().disk_pointer();
                machine.run_clocks(5_000);
                assert!(machine.disk_controller().words_remaining() < left);
                assert!(machine.agnus().disk_pointer() > pointer);
                follow(&mut machine);
                assert!(machine.disk(0).unwrap().has_dirty_tracks());
            }
            _ => {
                let ticks = u32::from_be_bytes(
                    machine.chip_memory()[TICKS as usize..TICKS as usize + 4]
                        .try_into()
                        .unwrap(),
                );
                assert!(ticks >= 2, "{}: {ticks} vertical blanks", scene.name);
                let colours: std::collections::BTreeSet<&[u8; 4]> =
                    machine.frame_buffer().as_chunks::<4>().0.iter().collect();
                assert!(colours.len() >= 8, "{}: {}", scene.name, colours.len());
            }
        }
    }
}

/// Writes the states of the present version. See the top of this file.
#[test]
#[ignore = "writes files"]
fn write_the_states() {
    let generation = std::env::var("RAMONA_STATE_GENERATION").expect("RAMONA_STATE_GENERATION");
    let directory = directory(&generation);
    assert!(
        !directory.exists(),
        "{} exists: states of a version are written once",
        directory.display()
    );
    std::fs::create_dir_all(&directory).expect("the directory");
    for scene in scenes() {
        let mut machine = staged(&scene);
        let path = directory.join(scene.name);
        std::fs::write(path.with_extension("state"), machine.save_state()).expect("the state");
        let text: String = follow(&mut machine)
            .iter()
            .map(|print| format!("{print:08X}\n"))
            .collect();
        std::fs::write(path.with_extension("txt"), text).expect("its text");
    }
}
