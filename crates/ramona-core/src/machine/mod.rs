//! The machine: an Amiga put together from the chips of this crate.
//!
//! [`Machine`] owns the processor, the custom chips, the two 8520s, the
//! disk drives, the keyboard and the memory, and connects them as the
//! main board does. A host creates one from a [`MachineConfig`] and a ROM
//! image, calls [`Machine::run_frame`] fifty times a second, shows
//! [`Machine::frame_buffer`], plays [`Machine::audio_samples`] and passes
//! on what the user does with the keyboard, the mouse, a joystick and
//! disks.
//!
//! Sources, as everywhere in this crate: the Amiga Hardware Reference
//! Manual, third edition (HRM), and Motorola's MC68000 User's Manual (UM)
//! and 1983 data sheet. Where they leave something open, the simplest
//! behaviour that agrees with them is chosen and marked `UNDOCUMENTED:` on a
//! named constant or a small function.
//!
//! # Memory map
//!
//! See the table in [`memory`].
//!
//! # Time
//!
//! There is one clock: the processor clock, 7,093,790 Hz on a PAL machine,
//! counted from power-on ([`Machine::clock`]). A colour clock, the unit of
//! the custom chips, is two of its periods (HRM chapter 2: one horizontal
//! count is "280 ns", 1 / 3,546,895 s); colour clock `k` is the clock
//! periods `2k` and `2k + 1`. A cycle of the E clock, the unit of the 8520s,
//! is ten periods.
//!
//! The processor is the driver. It runs one instruction at a time and makes
//! bus cycles on the way; the board does the colour clocks that fit into
//! the time that has passed. So the chips are never ahead of the processor
//! and never more than one colour clock behind.
//!
//! How long a bus cycle takes depends on what it addresses:
//!
//! - **ROM and unmapped addresses:** four clock periods. "The custom chips
//!   cannot steal cycles when the 680x0 is using ROM or external memory"
//!   (HRM chapter 1).
//! - **Chip memory, slow memory and custom chip registers** are on the chip
//!   bus, which the processor shares with the DMA channels (see
//!   [`memory::Area::on_chip_bus`] for the source of each). The first two
//!   clock periods of the cycle are the processor's alone
//!   ([`CHIP_BUS_LEAD_CLOCKS`]). From the next colour clock boundary on, the
//!   processor asks for every colour clock, and gets the first one in which
//!   all of this holds:
//!   - Agnus has no use for the slot: no bit-plane, sprite, refresh or
//!     Copper cycle, and no disk or audio transfer that is really made;
//!   - the horizontal position is even: "The 68000 uses only the
//!     even-numbered memory access cycles" (HRM chapter 6; see
//!     [`cpu_can_use`]);
//!   - the blitter does not take it. A blit in progress takes every slot
//!     that Agnus leaves, even or odd, for its cycles with bus access. With
//!     BLTPRI ("blitter nasty") set it keeps them all. With BLTPRI clear,
//!     "If the 68000 is unsatisfied for three consecutive memory cycles,
//!     the blitter will release the bus for one cycle"
//!     ([`BLITTER_YIELDS_AFTER_MISSED_CYCLES`]).
//!
//!   The data is moved in that colour clock, and the bus cycle ends with
//!   it. A cycle that begins on a colour clock boundary before an even
//!   position, with nothing in its way, takes four clock periods. A
//!   processor that runs in Chip memory stays in that step, which is the
//!   picture of HRM Figure 6-10.
//! - **The 8520s** are reached with a cycle that is tied to the E clock:
//!   10 to 19 clock periods ([`E_CYCLE_MIN_CLOCKS`]). So is the interrupt
//!   acknowledge cycle.
//!
//! ## One colour clock
//!
//! In every colour clock the board does the following, in this order:
//!
//! 1. Every fifth colour clock: both 8520s count one cycle of the E clock.
//!    Their interrupt lines go to Paula (CIA-A to PORTS, level 2; CIA-B to
//!    EXTER, level 6), the serial port of CIA-A to the keyboard, port B of
//!    CIA-B to the drives.
//! 2. Agnus does its step: it advances the beam and uses the slot for
//!    bit-plane, sprite, refresh or Copper. Every register write this
//!    produces (fetched bit-plane and sprite words, Copper MOVEs, strobes)
//!    goes to Denise, Paula, the blitter and the disk controller in the
//!    same colour clock. At the first colour clock of a line CIA-B gets a
//!    TOD pulse, the pot counters count, and Paula's audio DMA requests
//!    are taken over. At the first colour clock of a field the VERTB
//!    interrupt is requested and CIA-A gets a TOD pulse. At horizontal
//!    count `$0E` a picture line is complete ([`PICTURE_LINE_START_H`]);
//!    in line 0 that completes the picture, which is handed to the host.
//! 3. In a disk slot, the disk controller moves a word if it has asked for
//!    one; in an audio slot, the channel gets the word it has asked for.
//! 4. The blitter does a cycle if a blit is running, blitter DMA is on and
//!    the slot is left for it (see above). Its interrupt goes to Paula.
//! 5. The processor's bus cycle is carried out if it waits for the chip
//!    bus and the slot is left for it.
//! 6. Paula's audio channels, serial port and interrupt logic tick; the
//!    audio output takes its sample; the drives turn, and the disk
//!    controller's interrupts (DSKBLK, DSKSYN) and the index pulse (to the
//!    FLAG pin of CIA-B) are passed on; the keyboard gets its time.
//! 7. Denise makes the four pixels of the colour clock, which go into the
//!    frame buffer.
//!
//! The processor reads the interrupt level from Paula between instructions.
//!
//! # Custom chip registers
//!
//! A register is 16 bits wide and is selected by bits 8 to 1 of the
//! address. A write goes to every chip that has the register: DMACON to
//! Agnus and from there to Paula (audio DMA) and the disk controller,
//! ADKCON to Paula and the disk controller, BPLCON0 and the sprite position
//! registers to Agnus and Denise, and so on (HRM Appendix B marks the chips
//! of each register). A read is answered by the chip that has a readable
//! register there.
//!
//! - A **byte write** loads the whole register with the byte in both
//!   halves: the MC68000 drives both halves of the data bus with it (UM
//!   Table 3-1), and the registers are taken not to look at the data
//!   strobes.
//! - A **byte read** reads the register (once, with whatever that does)
//!   and gives the half that was addressed.
//! - A **read of a register that cannot be read** gives what the last cycle
//!   left on the data bus of the chips, and loads the register with it. See
//!   [`READ_LOADS_WRITE_ONLY_REGISTER`].
//!
//! # Wiring
//!
//! - **CIA-A port A** (HRM Appendix F): bit 0 is the overlay line, bit 1
//!   the power light and audio filter (both outputs, read by
//!   [`Machine::overlay`] and [`Machine::power_led`]); bits 2 to 5 are the
//!   drive status lines (disk change, write protect, track 0, ready); bits
//!   6 and 7 are the fire buttons of ports 0 and 1.
//! - **CIA-A serial port**: the keyboard. KDAT is on SP, KCLK on CNT; the
//!   handshake is CIA-A pulling SP low (HRM Appendix G).
//! - **CIA-A TOD**: one pulse per field. **CIA-B TOD**: one per line.
//! - **CIA-B port B**: the drive control lines (motor, select 3 to 0, side,
//!   direction, step). **CIA-B FLAG**: the index pulse of the drives.
//! - **CIA-A port B** (the parallel port) and **CIA-B port A** (serial
//!   port control lines and three parallel port lines) have nothing
//!   connected: their inputs are high, their outputs go nowhere.
//! - **The battery-backed clock** (A500 Plus): address lines A5 to A2 and
//!   data lines D3 to D0; its interrupt output is not connected.
//! - **Controller ports**: the direction pins go to Denise (JOY0DAT,
//!   JOY1DAT), the fire button to CIA-A, pins 5 and 9 to Paula's pot inputs
//!   (pin 5: the middle mouse button; pin 9: the right mouse button and the
//!   second fire button; HRM chapter 8).
//!
//! # Reset
//!
//! - **Power-on** ([`Machine::new`], [`Machine::power_on`]): everything is
//!   in its initial state, memory is zero, the keyboard does its self test,
//!   and the processor loads its stack pointer and program counter from
//!   the first eight bytes of the ROM, which the overlay puts at address 0.
//!   The chips have run for half a line by then
//!   ([`PROCESSOR_START_CLOCKS`]).
//! - **The reset line** ([`Machine::reset`], and the keyboard's Ctrl-Amiga-
//!   Amiga): the chips with a reset pin go to their reset state, which
//!   turns the overlay on, and the processor starts again. Memory, the
//!   keyboard, the drives' heads and disks, and Denise's registers keep
//!   their state.
//! - **The RESET instruction** does the same to the chips; "the difference
//!   is that the CPU continues execution with the next instruction" (HRM
//!   chapter 7). A program that runs in Chip memory below 512 KB therefore
//!   finds the ROM under its feet, as on the real machine.
//!
//! # Saved states
//!
//! [`Machine::save_state`] gives the complete state of the machine as
//! bytes, and [`Machine::from_state`] and [`Machine::load_state`] make a
//! machine of them again that goes on exactly as the one that was saved.
//! A state can be taken whenever the host holds the machine, which is
//! always between two instructions. It names the ROM and the disk images
//! and does not contain them. The format, its versions and what is checked
//! when a state is loaded are described in [`crate::state`].
//!
//! # Fast loading
//!
//! [`Machine::set_fast_loading`] is an option, off at first, that shortens
//! the time a user waits for a floppy disk. It changes nothing in the
//! emulated machine. The drive turns at its speed, a track takes its 200 ms
//! and every program sees the timing it always sees. What changes is how
//! much of that time passes in a second of the host: while the machine is
//! loading, [`Machine::may_run_unthrottled`] is true, and the host does not
//! wait for the next picture but runs field after field, as fast as it can:
//!
//! ```text
//! // Once per picture of the host's display:
//! machine.run_frame();
//! while machine.may_run_unthrottled() && there_is_time_left() {
//!     machine.clear_audio();  // the sound of the field that is passed over
//!     machine.run_frame();
//! }
//! show(machine.frame_buffer());
//! ```
//!
//! The other way would be to let the drive deliver its data faster. Agnus
//! has three disk slots in a line (HRM Figure 6-9) and a disk at its normal
//! speed already fills two of them, so that could gain at most half as much
//! speed again; and it would take the timing away that loaders with their
//! own disk routines, and protected disks, measure. The host gains as much
//! as it is faster than an Amiga, which is far more.
//!
//! What a user can notice: everything the machine does while it loads, it
//! does faster. Music and animation of a loading screen run fast (and the
//! sound of the fields that are passed over is dropped), and so does a game
//! that goes on while it loads: for such a game the option is better off.
//! Writing to a disk is not sped up.
//!
//! The setting is part of a saved state, and it stays as it is when the
//! machine is reset or turned off and on.
//!
//! # The Amiga 1200
//!
//! What is said above is the Amiga 500 and 500 Plus. The board of the
//! Amiga 1200 ([`Model::A1200`]) differs in this (A1200 schematics; the
//! sheets are named at each place):
//!
//! - The processor is an MC68EC020 with four clock periods in a colour
//!   clock instead of two ([`Model::clocks_per_colour_clock`]).
//! - A bus cycle that nothing holds up takes three clock periods
//!   ([`BUS_CYCLE_CLOCKS_EC020`]).
//! - Chip memory and the ROM are 32 bits wide. A cycle to Chip memory waits
//!   for a slot by the rules above, except that the processor can have the
//!   odd positions too ([`cpu_can_use`]), and can move a long word in it.
//! - The custom registers and the 8520s are a port of 16 bits.
//!
//! - The chips are the AGA ones: Alice with eight bit-planes and fetches of
//!   up to four words ([`crate::agnus::FetchMode`]), and Lisa with 256
//!   colours of 24 bits ([`crate::denise::Revision::Aga`]). Scan doubling is
//!   not there.
//!
//! UNDOCUMENTED: what VPOSR and DENISEID say on these chips. For the values
//! that were chosen see [`crate::agnus::beam::identification`] and
//! [`crate::denise::timing::LISAID`].
//!
//! UNDOCUMENTED: how the ROM gets out of the way of Chip memory after a
//! reset. The pin of CIA-A that does it on the other models is not connected
//! (schematics, sheet 7), and the gate array must do it in some other way.
//! Here the bit of CIA-A works as on the other models, which is what the
//! manual tells programs to use.
//!
//! The registers of the gate array, the IDE port and the card slot are not
//! modelled: their addresses are empty.
//!
//! # What is not there
//!
//! The battery-backed clocks of the A501 memory expansion and the A1200,
//! expansion boards (autoconfig), devices on the serial and parallel ports, the light pen, proportional controllers (the pot inputs
//! carry only the buttons), the audio filters, and bus errors.
//!
//! A program that reaches for one of these gets what an empty machine
//! gives: 0 from an address without a device, lines that nothing pulls.
//! [`Machine::record_accesses`] keeps a record of such accesses ([`access`])
//! for finding out whether a program that goes wrong went there first.

pub mod access;
mod audio;
mod board;
mod config;
mod cpu_bus;
pub mod memory;
mod state;
pub mod video;

use crate::agnus::Agnus;
use crate::blitter::Blitter;
use crate::bus::Bus;
use crate::cia::Cia;
use crate::cpu::Cpu;
use crate::denise::{ControllerPins, Denise};
use crate::floppy::{Disk, DiskController, Drive};
use crate::keyboard::{Keyboard, RawKey};
use crate::paula::{Paula, PotInput};

use access::AccessLog;
use board::Board;
use memory::Area;

pub use board::{
    BLITTER_IDLE_CYCLE_NEEDS_FREE_SLOT, BLITTER_YIELDS_AFTER_MISSED_CYCLES, CCKS_PER_E_CYCLE,
    ChipBusEvent, ChipBusUser, E_CLOCK_FIRST_CCK, LOADING_HOLD_MILLISECONDS, PICTURE_LINE_START_H,
    READ_LOADS_WRITE_ONLY_REGISTER, cpu_can_use,
};
pub use config::{
    MachineConfig, MachineError, Model, ROM_SIZE_256K, ROM_SIZE_512K, SLOW_MEMORY_MAX,
};
pub use cpu_bus::{
    BUS_CYCLE_CLOCKS, BUS_CYCLE_CLOCKS_EC020, CHIP_BUS_LEAD_CLOCKS, CHIP_BUS_LEAD_CLOCKS_EC020,
    CHIP_BUS_WAIT_LIMIT_CCKS, E_CYCLE_CLOCKS, E_CYCLE_MIN_CLOCKS,
};
pub use video::{BYTES_PER_PIXEL, FRAME_HEIGHT, FRAME_WIDTH};

/// Clock periods per second of the processor of a PAL machine: twice the
/// colour clock, 2 * 3,546,895.
pub const PAL_CLOCK_HZ: u32 = 2 * crate::agnus::beam::PAL_CCK_PER_SECOND;
/// Clock periods per second of the processor of an NTSC machine: twice the
/// colour clock, 2 * 3,579,545.
pub const NTSC_CLOCK_HZ: u32 = 2 * crate::agnus::beam::NTSC_CCK_PER_SECOND;

/// The longest [`Machine::run_frame`] runs without a field ending, in clock
/// periods: the time of two long PAL fields.
///
/// For the A1200, whose processor has twice as many clock periods in that
/// time, it is doubled.
pub const RUN_FRAME_LIMIT_CLOCKS: u64 = 2 * 313 * 227 * 2;

/// How long the processor is taken to do nothing per step while the reset
/// line is held, in clock periods. Only the granularity of the emulation.
const RESET_HOLD_STEP_CLOCKS: u32 = 16;

/// How long the chips run after a reset before the processor starts, in
/// clock periods: 110 colour clocks, about half a line.
///
/// UNDOCUMENTED: where the beam is when the processor starts. Nothing in a
/// real machine ties the two together, so a program finds the beam anywhere;
/// here it is always the same place, so that a run can be repeated. The place
/// is a choice, and the middle of a line is the one farthest from a change
/// of line. A program that reads the beam position as a long word (HRM
/// chapter 7: "the address pairs VPOSR,VHPOSR ... can be read from and
/// written to as long words") reads two words one after the other, and if
/// the line changes between them, they belong to two different lines. Between
/// lines 255 and 256 that looks like line 0. A real machine is seldom caught
/// by it, and one that always starts at the same place must not be caught
/// every time.
///
/// It is a whole number of cycles of the E clock (22), so the processor
/// starts at the beginning of one.
pub const PROCESSOR_START_CLOCKS: u32 = 220;

/// The switches of a joystick. Opposite directions can be set together, as
/// they can be on a real port; no joystick does it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Joystick {
    /// Pushed forward.
    pub up: bool,
    /// Pulled back.
    pub down: bool,
    /// Pushed left.
    pub left: bool,
    /// Pushed right.
    pub right: bool,
}

/// An Amiga. See the [module documentation](self).
///
/// # Copies
///
/// A `Machine` is `Clone`, and the copy runs exactly like the original
/// from then on (and compares equal with `==` for as long as both get the
/// same inputs). The ROM image is shared between the copies, because it
/// never changes. Everything else is copied: Chip and slow memory, the
/// two frame buffers (1.7 MB together), up to one second of audio samples,
/// and the inserted disks with their encoded tracks (about 2 MB per disk).
/// A copy of an A500 with one disk is about 5 MB.
#[derive(Clone, Debug, PartialEq)]
pub struct Machine {
    cpu: Cpu,
    board: Board,
    /// Instructions executed since power-on, exceptions included.
    instructions: u64,
    /// The processor is held by the reset line.
    held_in_reset: bool,
}

impl Machine {
    /// Builds a machine and turns it on.
    ///
    /// `rom` is the Kickstart image, 262,144 or 524,288 bytes. Only its
    /// size is checked. The machine is in the state after the processor's
    /// reset sequence: stack pointer and program counter are loaded from
    /// the first eight bytes of the image, and no instruction has run.
    ///
    /// # Errors
    ///
    /// [`MachineError`] if the ROM has another size or the configuration is
    /// not possible.
    pub fn new(config: MachineConfig, rom: Vec<u8>) -> Result<Self, MachineError> {
        config.validate()?;
        if rom.len() != ROM_SIZE_256K && rom.len() != ROM_SIZE_512K {
            return Err(MachineError::RomSize(rom.len()));
        }
        let mut machine = Self {
            cpu: Cpu::with_model(config.model.processor()),
            board: Board::new(config, rom),
            instructions: 0,
            held_in_reset: false,
        };
        machine.start_processor();
        Ok(machine)
    }

    /// The configuration the machine was built with.
    #[must_use]
    pub fn config(&self) -> &MachineConfig {
        &self.board.config
    }

    // ----- Reset -----

    /// Turns the machine off and on again. Memory is cleared and time
    /// starts at zero; the disks stay in their drives, with their unsaved
    /// changes, and [fast loading](Self::set_fast_loading) stays on or off.
    /// Keys, joysticks and buttons that are held stay held: the keyboard
    /// reports such keys when it starts.
    /// The recording of the chip bus is switched off.
    pub fn power_on(&mut self) {
        let rom = self.board.mem.rom.to_vec();
        let mut board = Board::new(self.board.config, rom);
        // The same image, not a copy of it.
        board.mem.rom = self.board.mem.rom.clone();
        // A wish of the host, not a state of the hardware.
        board.fast_loading = self.board.fast_loading;
        for unit in 0..crate::floppy::DRIVES {
            if let Some(disk) = self.board.disk.eject_disk(unit) {
                // The new board has the same drives.
                let _ = board.disk.insert_disk(unit, disk);
            }
        }
        board.keep_inputs(&self.board);
        // It runs from its battery.
        if let Some(mut clock) = self.board.battery_clock.take() {
            clock.restart_count(self.board.ccks);
            board.battery_clock = Some(clock);
        }
        self.board = board;
        self.cpu = Cpu::with_model(self.board.config.model.processor());
        self.instructions = 0;
        self.held_in_reset = false;
        self.start_processor();
    }

    /// Pulls the reset line, as the keyboard's Ctrl-Amiga-Amiga does: the
    /// chips are reset, the overlay comes on, and the processor starts from
    /// the vectors of the ROM. Memory keeps its contents. See "Reset" in
    /// the [module documentation](self).
    pub fn reset(&mut self) {
        self.board.reset_chips();
        self.start_processor();
    }

    /// The processor's reset sequence, [`PROCESSOR_START_CLOCKS`] after the
    /// chips have started.
    fn start_processor(&mut self) {
        let per_cck = self.board.config.model.clocks_per_colour_clock();
        self.board.idle(PROCESSOR_START_CLOCKS / 2 * per_cck);
        self.cpu.reset(&mut self.board);
    }

    // ----- Running -----

    /// Runs one instruction, or one exception sequence, and returns the
    /// number of clock periods it took, with all waiting for the bus.
    ///
    /// A stopped processor (STOP) and a halted one (double bus fault) take
    /// two clock periods per call. While the keyboard holds the reset line,
    /// a call lets some time pass and runs nothing.
    pub fn step_instruction(&mut self) -> u32 {
        let before = self.board.clock;
        if self.board.reset_line {
            if !self.held_in_reset {
                self.held_in_reset = true;
                self.board.reset_chips();
            }
            self.board.idle(RESET_HOLD_STEP_CLOCKS);
        } else if self.held_in_reset {
            self.held_in_reset = false;
            self.board.reset_chips();
            self.start_processor();
        } else {
            if let Some(log) = &mut self.board.access_log {
                log.pc = self.cpu.pc();
            }
            self.cpu.step(&mut self.board);
            self.instructions += 1;
        }
        (self.board.clock - before) as u32
    }

    /// Runs to the start of the next field: until the picture of the
    /// field in progress is complete, which is fourteen colour clocks into
    /// line 0 of the next one ([`PICTURE_LINE_START_H`]), and the
    /// instruction in progress is finished. After it,
    /// [`frame_buffer`](Self::frame_buffer) holds the field that has just
    /// ended. Returns `true`.
    ///
    /// A PAL field is 312 lines of 227 colour clocks (313 for the long
    /// field of an interlaced picture), which is 141,648 clock periods and
    /// 1/50.08 of a second.
    ///
    /// If no field ends within [`RUN_FRAME_LIMIT_CLOCKS`], the call returns
    /// `false` after the instruction that passes that limit. That happens
    /// to a program that resets the chips again and again (every reset
    /// starts the beam at line 0), and it keeps such a program from
    /// hanging the host.
    pub fn run_frame(&mut self) -> bool {
        let frames = self.board.video.frames();
        let limit = self.board.clock + RUN_FRAME_LIMIT_CLOCKS / 2 * self.board.cck_clocks;
        while self.board.video.frames() == frames {
            if self.board.clock >= limit {
                return false;
            }
            self.step_instruction();
        }
        true
    }

    /// Runs instructions until at least `clocks` clock periods have passed,
    /// and returns how many did.
    pub fn run_clocks(&mut self, clocks: u64) -> u64 {
        let start = self.board.clock;
        let end = start + clocks;
        while self.board.clock < end {
            self.step_instruction();
        }
        self.board.clock - start
    }

    /// Clock periods of the processor since power-on.
    #[must_use]
    pub fn clock(&self) -> u64 {
        self.board.clock
    }

    /// Clock periods per second: [`PAL_CLOCK_HZ`] or [`NTSC_CLOCK_HZ`], and
    /// twice that for the A1200.
    #[must_use]
    pub fn clock_hz(&self) -> u32 {
        let config = &self.board.config;
        let hz = match config.video {
            crate::agnus::VideoStandard::Pal => PAL_CLOCK_HZ,
            crate::agnus::VideoStandard::Ntsc => NTSC_CLOCK_HZ,
        };
        hz / 2 * config.model.clocks_per_colour_clock()
    }

    /// Colour clocks the chips have completed since power-on.
    #[must_use]
    pub fn colour_clocks(&self) -> u64 {
        self.board.ccks
    }

    /// Instructions and exception sequences executed since power-on.
    #[must_use]
    pub fn instructions(&self) -> u64 {
        self.instructions
    }

    /// Fields completed since power-on.
    #[must_use]
    pub fn frames(&self) -> u64 {
        self.board.video.frames()
    }

    /// The beam position: raster line and horizontal count of the colour
    /// clock that comes next.
    #[must_use]
    pub fn beam(&self) -> (u16, u16) {
        self.board.agnus.beam()
    }

    /// Whether the keyboard holds the reset line at present.
    #[must_use]
    pub fn in_reset(&self) -> bool {
        self.board.reset_line || self.held_in_reset
    }

    // ----- The parts -----

    /// The processor.
    #[must_use]
    pub fn cpu(&self) -> &Cpu {
        &self.cpu
    }

    /// The processor, for a debugger or a test that sets registers.
    pub fn cpu_mut(&mut self) -> &mut Cpu {
        &mut self.cpu
    }

    /// Agnus.
    #[must_use]
    pub fn agnus(&self) -> &Agnus {
        &self.board.agnus
    }

    /// Denise.
    #[must_use]
    pub fn denise(&self) -> &Denise {
        &self.board.denise
    }

    /// Paula.
    #[must_use]
    pub fn paula(&self) -> &Paula {
        &self.board.paula
    }

    /// The blitter.
    #[must_use]
    pub fn blitter(&self) -> &Blitter {
        &self.board.blitter
    }

    /// CIA-A, the 8520 at `$BFE001`.
    #[must_use]
    pub fn cia_a(&self) -> &Cia {
        &self.board.cia_a
    }

    /// CIA-B, the 8520 at `$BFD000`.
    #[must_use]
    pub fn cia_b(&self) -> &Cia {
        &self.board.cia_b
    }

    /// The disk controller with its drives.
    #[must_use]
    pub fn disk_controller(&self) -> &DiskController {
        &self.board.disk
    }

    /// The keyboard.
    #[must_use]
    pub fn keyboard(&self) -> &Keyboard {
        &self.board.keyboard
    }

    // ----- Memory -----

    /// Chip memory.
    #[must_use]
    pub fn chip_memory(&self) -> &[u8] {
        self.board.chip.bytes()
    }

    /// Chip memory, for a host that loads something into it.
    pub fn chip_memory_mut(&mut self) -> &mut [u8] {
        self.board.chip.bytes_mut()
    }

    /// Slow memory, the memory at `$C00000`.
    #[must_use]
    pub fn slow_memory(&self) -> &[u8] {
        &self.board.mem.slow
    }

    /// Slow memory, for a host that loads something into it.
    pub fn slow_memory_mut(&mut self) -> &mut [u8] {
        &mut self.board.mem.slow
    }

    /// The ROM image.
    #[must_use]
    pub fn rom(&self) -> &[u8] {
        &self.board.mem.rom
    }

    /// Whether the overlay is on: the ROM answers at address 0 (the OVL
    /// line, port A bit 0 of CIA-A, is high).
    #[must_use]
    pub fn overlay(&self) -> bool {
        self.board.mem.overlay
    }

    /// The byte the processor would read at `address` (24 bits), if it is
    /// in RAM or ROM; `None` for the 8520s and the custom chip registers,
    /// whose reads can have effects. An unmapped address gives the value an
    /// unmapped read gives. Takes no time and changes nothing.
    #[must_use]
    pub fn peek_byte(&self, address: u32) -> Option<u8> {
        match self.board.mem.decode(address & 0x00FF_FFFF) {
            Area::Chip(offset) => Some(self.board.chip.bytes()[offset]),
            Area::Slow(offset) => Some(self.board.mem.slow[offset]),
            Area::Rom(offset) => Some(self.board.mem.rom[offset]),
            Area::Unmapped => Some(memory::UNMAPPED_READ as u8),
            Area::Cia | Area::Custom | Area::Clock => None,
        }
    }

    /// The word at `address` and `address + 1`, read like
    /// [`peek_byte`](Self::peek_byte) reads.
    #[must_use]
    pub fn peek_word(&self, address: u32) -> Option<u16> {
        let high = self.peek_byte(address)?;
        let low = self.peek_byte(address.wrapping_add(1))?;
        Some(u16::from_be_bytes([high, low]))
    }

    // ----- Video -----

    /// The last completed field: [`FRAME_HEIGHT`] rows of [`FRAME_WIDTH`]
    /// pixels, four bytes each in the order red, green, blue, alpha. See
    /// [`video`] for which part of the raster it is.
    #[must_use]
    pub fn frame_buffer(&self) -> &[u8] {
        self.board.video.frame()
    }

    /// Whether the field in the frame buffer was a long one (313 lines on a
    /// PAL machine). The long and the short field of an interlaced picture
    /// alternate; the long field is the one whose lines lie above those of
    /// the short field that follows.
    #[must_use]
    pub fn long_frame(&self) -> bool {
        self.board.video.long_frame()
    }

    /// Whether interlace was on (BPLCON0, LACE) when the field in the
    /// frame buffer ended.
    #[must_use]
    pub fn interlace(&self) -> bool {
        self.board.video.interlace()
    }

    /// The rows of the frame buffer that show bit-planes: the first one,
    /// and the one after the last. A program can put its picture higher or
    /// lower than the normal display window (rows 15 to 270 on a PAL
    /// machine), and a host that does not show the whole frame buffer can
    /// follow it. `None` if the field shows no bit-planes, and after a saved
    /// state was loaded until the next field is complete.
    #[must_use]
    pub fn picture_rows(&self) -> Option<(u16, u16)> {
        self.board.video.picture_rows()
    }

    // ----- Audio -----

    /// The samples made since [`clear_audio`](Self::clear_audio): signed
    /// 16-bit, interleaved left, right, at [`MachineConfig::audio_rate`].
    /// The buffer holds one second; what does not fit is dropped.
    #[must_use]
    pub fn audio_samples(&self) -> &[i16] {
        self.board.audio.samples()
    }

    /// Empties the sample buffer, after the host has taken the samples.
    pub fn clear_audio(&mut self) {
        self.board.audio.clear();
    }

    /// Stereo samples lost since power-on because the buffer was full.
    #[must_use]
    pub fn audio_samples_dropped(&self) -> u64 {
        self.board.audio.dropped()
    }

    /// Whether the power light is bright (CIA-A port A bit 1 is low).
    #[must_use]
    pub fn power_led(&self) -> bool {
        self.board.power_led()
    }

    /// Whether the switchable low-pass filter of the audio output is in
    /// the signal path. The machine applies no filter; this is for a host
    /// that does.
    ///
    /// "there is a control bit that allows the audio output to bypass the
    /// low pass filter. This control bit is the same output bit of the 8520
    /// CIA that controls the brightness of the red 'power' LED" (HRM
    /// chapter 5).
    ///
    /// The filter is in the path while the light is bright: the Amiga 1200
    /// schematics note at that output "LED off, filters bypassed".
    #[must_use]
    pub fn audio_filter(&self) -> bool {
        self.board.power_led()
    }

    /// The rate of the audio output in samples per second.
    #[must_use]
    pub fn audio_rate(&self) -> u32 {
        self.board.audio.rate()
    }

    // ----- Input -----

    /// Sets the switches of a joystick in controller port `port` (0 is the
    /// port the mouse is usually in, read through JOY0DAT; 1 the usual
    /// joystick port, read through JOY1DAT) and its fire button.
    ///
    /// # Panics
    ///
    /// Panics if `port` is not 0 or 1.
    pub fn set_joystick(&mut self, port: usize, directions: Joystick, fire: bool) {
        assert!(port < 2, "controller port {port}");
        self.board.denise.set_controller_pins(
            port,
            ControllerPins {
                forward: directions.up,
                back: directions.down,
                left: directions.left,
                right: directions.right,
            },
        );
        self.board.fire[port] = fire;
    }

    /// Moves a mouse in controller port `port` by `dx` counts to the right
    /// and `dy` counts towards the user (negative: left, away). The
    /// counters behind JOYxDAT have eight bits and wrap; software can tell
    /// a movement of up to 127 counts between two of its reads, which it
    /// makes once per field.
    ///
    /// # Panics
    ///
    /// Panics if `port` is not 0 or 1.
    pub fn move_mouse(&mut self, port: usize, dx: i8, dy: i8) {
        assert!(port < 2, "controller port {port}");
        self.board.denise.move_mouse(port, dx, dy);
    }

    /// Sets the buttons of a mouse in controller port `port`.
    ///
    /// The left button is the fire button line (pin 6, to CIA-A). "The
    /// right and middle buttons are connected to pins 9 and 5 respectively"
    /// (HRM chapter 8, "Mouse Buttons"), which are Paula's pot inputs: a
    /// pressed button connects the pin to ground, a released one leaves it
    /// open.
    ///
    /// # Panics
    ///
    /// Panics if `port` is not 0 or 1.
    pub fn set_mouse_buttons(&mut self, port: usize, left: bool, right: bool, middle: bool) {
        assert!(port < 2, "controller port {port}");
        self.board.fire[port] = left;
        let input = if middle {
            PotInput::Level(false)
        } else {
            PotInput::Open
        };
        self.board.paula.set_pot_input(board::PIN_5[port], input);
        let (_, second_fire) = self.board.pin_9_switches(port);
        self.board.set_pin_9(port, right, second_fire);
    }

    /// Presses or releases the second fire button of a joystick in
    /// controller port `port` (0 or 1, as for
    /// [`set_joystick`](Self::set_joystick), which leaves this button
    /// alone).
    ///
    /// "Some, but not all, joysticks have a second button. ... This button
    /// may be read in the same manner as the right mouse button" (HRM
    /// chapter 8, "Reading Digital Joystick Controllers"): it is on pin 9 of
    /// the port and grounds it, and a program reads it at POTGOR (POTINP),
    /// bit 10 for port 0 and bit 14 for port 1, after it has made the pin an
    /// output that is high with POTGO ("set both OUT... and DAT... to 1").
    ///
    /// The right mouse button of [`set_mouse_buttons`](Self::set_mouse_buttons)
    /// is on the same pin. The machine keeps the two apart: a program sees a
    /// 0 as long as either is pressed, and releasing one does not release
    /// the other.
    ///
    /// # Panics
    ///
    /// Panics if `port` is not 0 or 1.
    pub fn set_second_fire(&mut self, port: usize, pressed: bool) {
        assert!(port < 2, "controller port {port}");
        let (right, _) = self.board.pin_9_switches(port);
        self.board.set_pin_9(port, right, pressed);
    }

    /// A key goes down. `code` is the raw key code of the key, `$00` to
    /// `$67` (HRM Appendix G). Returns `false`, and does nothing, if there
    /// is no key with that code.
    pub fn key_down(&mut self, code: u8) -> bool {
        let Some(key) = RawKey::from_code(code) else {
            return false;
        };
        self.board.keyboard_catch_up();
        self.board.keyboard.key_down(key);
        self.board.keyboard_wires();
        true
    }

    /// A key goes up. See [`key_down`](Self::key_down).
    pub fn key_up(&mut self, code: u8) -> bool {
        let Some(key) = RawKey::from_code(code) else {
            return false;
        };
        self.board.keyboard_catch_up();
        self.board.keyboard.key_up(key);
        self.board.keyboard_wires();
        true
    }

    /// Whether the light in the Caps Lock key is on.
    #[must_use]
    pub fn caps_lock_led(&self) -> bool {
        self.board.keyboard.caps_lock_led()
    }

    // ----- Disks -----

    /// The number of drives.
    #[must_use]
    pub fn drives(&self) -> usize {
        self.board.config.drives
    }

    /// Drive `drive` (0 is DF0), or `None` if there is no such drive.
    #[must_use]
    pub fn drive(&self, drive: usize) -> Option<&Drive> {
        if drive < self.board.config.drives {
            self.board.disk.drive(drive)
        } else {
            None
        }
    }

    /// Puts a disk into drive `drive`. If one is in it, it is taken out
    /// first and returned: the caller decides what becomes of its unsaved
    /// changes.
    ///
    /// Use [`Disk::from_adf_bytes`] to make the disk from an ADF image and
    /// [`Disk::set_write_protected`] to set its write-protect tab.
    ///
    /// # Errors
    ///
    /// Gives the disk back if there is no such drive.
    pub fn insert_disk(&mut self, drive: usize, disk: Disk) -> Result<Option<Disk>, Disk> {
        if drive >= self.board.config.drives {
            return Err(disk);
        }
        self.board.disk.insert_disk(drive, disk)
    }

    /// Takes the disk out of drive `drive` and returns it.
    pub fn eject_disk(&mut self, drive: usize) -> Option<Disk> {
        self.board.disk.eject_disk(drive)
    }

    /// The disk in drive `drive`. [`Disk::dirty_tracks`] lists the tracks
    /// the machine has written since they were last saved, and
    /// [`Disk::save_dirty_tracks`] decodes them into an ADF image.
    #[must_use]
    pub fn disk(&self, drive: usize) -> Option<&Disk> {
        self.board.disk.disk(drive)
    }

    /// The disk in drive `drive`, to change its write-protect tab or to
    /// mark tracks as saved ([`Disk::mark_saved`]).
    pub fn disk_mut(&mut self, drive: usize) -> Option<&mut Disk> {
        self.board.disk.disk_mut(drive)
    }

    // ----- The battery-backed clock -----

    /// Says what time it is for the host: `seconds` since the beginning of
    /// 1970, in local time. A host says so when it has built a machine,
    /// turned it off and on, loaded a state into it or let it go on after a
    /// pause; in between the clock counts in the time of the machine. A
    /// clock that a program has set keeps its difference: see
    /// [`clock`](crate::clock). Returns whether the machine has a clock.
    pub fn set_host_time(&mut self, seconds: u64) -> bool {
        let now = self.board.ccks;
        match &mut self.board.battery_clock {
            Some(clock) => {
                clock.host_time(seconds, now);
                true
            }
            None => false,
        }
    }

    // ----- Fast loading -----

    /// Switches fast loading on or off; it is off in a new machine. It can
    /// be switched at any time and changes nothing in the emulated machine:
    /// it makes [`may_run_unthrottled`](Self::may_run_unthrottled) answer.
    /// See "Fast loading" in the [module documentation](self).
    pub fn set_fast_loading(&mut self, on: bool) {
        self.board.fast_loading = on;
    }

    /// Whether fast loading is switched on.
    #[must_use]
    pub fn fast_loading(&self) -> bool {
        self.board.fast_loading
    }

    /// Whether the machine is loading from a floppy disk at present,
    /// whatever the option says: the disk controller has read a word from a
    /// disk within the last [`LOADING_HOLD_MILLISECONDS`] of the machine's
    /// time, or the motor of a drive with a disk in it is getting up to
    /// speed.
    ///
    /// Reading means disk DMA. A program that takes single bytes from
    /// DSKBYTR with the processor is not noticed, nor is one that writes.
    #[must_use]
    pub fn is_loading(&self) -> bool {
        self.board.is_loading()
    }

    /// Whether the host may run the machine as fast as it can, without
    /// waiting for real time to pass: [fast loading](Self::set_fast_loading)
    /// is on and the machine [is loading](Self::is_loading). To be asked
    /// after every field.
    #[must_use]
    pub fn may_run_unthrottled(&self) -> bool {
        self.board.fast_loading && self.board.is_loading()
    }

    // ----- For tests and debuggers -----

    /// Switches the recording of chip bus uses on or off. While it is on,
    /// every colour clock in which the processor or the blitter has the
    /// chip bus adds a [`ChipBusEvent`] to the record that
    /// [`chip_bus_log`](Self::chip_bus_log) returns, without limit: it is
    /// meant for tests and short traces. Switching it on or off empties the record. A machine
    /// that records does not compare equal to one that does not.
    pub fn record_chip_bus(&mut self, on: bool) {
        self.board.log = if on { Some(Vec::new()) } else { None };
    }

    /// What has been recorded since the recording was switched on with
    /// [`record_chip_bus`](Self::record_chip_bus).
    #[must_use]
    pub fn chip_bus_log(&self) -> &[ChipBusEvent] {
        self.board.log.as_deref().unwrap_or(&[])
    }

    /// Empties the record and leaves the recording on.
    pub fn clear_chip_bus_log(&mut self) {
        if let Some(log) = &mut self.board.log {
            log.clear();
        }
    }

    /// Switches the record of accesses that deserve a second look on or
    /// off: reads and writes where the machine has nothing, writes to the
    /// ROM, accesses to custom chip registers in the direction they do not
    /// have, and the values the processor writes to COLOR00. See
    /// [`access`]. Switching it on or off empties the record, and
    /// [`power_on`](Self::power_on) switches it off. It holds addresses
    /// and counts and no contents of memory, and its size is bounded. A
    /// machine that records does not compare equal to one that does not.
    pub fn record_accesses(&mut self, on: bool) {
        self.board.access_log = on.then(|| Box::new(AccessLog::new()));
    }

    /// Switches the watch of register accesses on or off: while it is on,
    /// every access of the processor to a custom chip register or to an
    /// 8520 is kept, with its value, up to
    /// [`IO_ACCESSES_KEPT`](access::IO_ACCESSES_KEPT) of them
    /// ([`AccessLog::io_accesses`]). It is meant for a look at what a
    /// short stretch of a program does with the hardware. Switching it on
    /// starts an empty list, and switches the record of accesses on if it
    /// is off.
    pub fn watch_io(&mut self, on: bool) {
        if on && self.board.access_log.is_none() {
            self.record_accesses(true);
        }
        if let Some(log) = &mut self.board.access_log {
            log.io = on.then(Vec::new);
        }
    }

    /// Switches the watch of chosen registers on: the record of accesses then
    /// keeps every access of the processor to the registers of the custom
    /// chips and the 8520s whose addresses lie in one of `ranges` (first and
    /// last address), with repeated accesses of an instruction as one entry
    /// ([`AccessLog::register_runs`]). It is meant for a look at how a program
    /// uses a part of the hardware over a longer time. Switching it on starts
    /// an empty list, and switches the record of accesses on if it is off. No
    /// ranges switch it off.
    pub fn watch_registers(&mut self, ranges: &[(u32, u32)]) {
        if !ranges.is_empty() && self.board.access_log.is_none() {
            self.record_accesses(true);
        }
        if let Some(log) = &mut self.board.access_log {
            log.watch_registers(ranges);
        }
    }

    /// Switches the watch of blits on or off: while it is on, the
    /// blitter's registers are kept for every blit the processor starts,
    /// up to [`BLITS_KEPT`](access::BLITS_KEPT) of them
    /// ([`AccessLog::blits`]). Switching it on starts an empty list, and
    /// switches the record of accesses on if it is off.
    pub fn watch_blits(&mut self, on: bool) {
        if on && self.board.access_log.is_none() {
            self.record_accesses(true);
        }
        if let Some(log) = &mut self.board.access_log {
            log.blits = on.then(Vec::new);
        }
    }

    /// Switches the watch of Chip memory on or off: while it is on, the
    /// record of accesses keeps who writes to the addresses from the first
    /// to the last of `range`, every write of the processor to DSKLEN, and
    /// every change of the Copper's location registers
    /// ([`AccessLog::chip_events`]). It is meant for finding out what
    /// overwrites something. Switching it on starts an empty list, and
    /// switches the record of accesses on if it is off.
    pub fn watch_chip_memory(&mut self, range: Option<(u32, u32)>) {
        if range.is_some() && self.board.access_log.is_none() {
            self.record_accesses(true);
        }
        if let Some(log) = &mut self.board.access_log {
            log.watch_chip(range);
        }
    }

    /// The record of accesses, if it is switched on with
    /// [`record_accesses`](Self::record_accesses).
    #[must_use]
    pub fn access_log(&self) -> Option<&AccessLog> {
        self.board.access_log.as_deref()
    }
}
