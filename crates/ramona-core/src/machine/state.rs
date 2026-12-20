//! The machine in a saved state. The format, what is in a state and what
//! is not, and the rules for later versions are described in
//! [`crate::state`].

use std::sync::Arc;

use crate::cpu::Cpu;
use crate::state::codec::ensure;
use crate::state::{self, ImageId, Sections, StateError, StateInfo, tag};

use super::board::Board;
use super::{Machine, MachineConfig};

/// The most instructions a machine has run: an instruction takes at least
/// four clock periods, and see the limit for those in the board.
const INSTRUCTIONS_LIMIT: u64 = 1 << 56;

impl Machine {
    /// The complete state of the machine as bytes: see [`crate::state`]
    /// for what that is and for the format.
    ///
    /// The state does not contain the ROM or the disk images that the
    /// disks in the drives were made from; it names them
    /// ([`state::inspect`]). It does contain the memory of the machine, so
    /// it is as private as what the machine was used for.
    ///
    /// A machine can be saved whenever the host holds it: it is always
    /// between two instructions then.
    #[must_use]
    pub fn save_state(&self) -> Vec<u8> {
        let Self {
            cpu,
            board,
            instructions,
            held_in_reset,
        } = self;
        // Room for memory that does not pack at all; a state is usually a
        // fraction of it.
        let capacity = board.config.chip_memory + board.config.slow_memory + (1 << 16);
        state::write_state(capacity, |w| {
            w.section(tag::CONFIG, |w| state::save_config(&board.config, w));
            w.section(tag::MEDIA, |w| {
                state::save_media(ImageId::of(&board.mem.rom), &board.state_disks(), w);
            });
            w.section(tag::MACHINE, |w| {
                w.u64(*instructions);
                w.bool(*held_in_reset);
            });
            w.section(tag::CPU, |w| cpu.save_state(w));
            board.save_state(w);
        })
    }

    /// Builds the machine that `state` was saved from.
    ///
    /// `rom` is the ROM image that machine was built with, and `disks`
    /// has, for each drive that holds a disk made from a disk image, the
    /// bytes of that image: `disks[0]` for DF0, and so on. Entries for
    /// other drives are not looked at, and may be `None` or missing.
    /// [`state::inspect`] says what a state needs.
    ///
    /// The machine has the configuration of the state, including its
    /// audio rate. To load a state into a machine with another audio rate,
    /// build that machine and use [`Machine::load_state`].
    ///
    /// The records for tests and debuggers are off in the new machine.
    ///
    /// # Errors
    ///
    /// [`StateError`]. The state is untrusted input: this function gives
    /// an error for anything that is not a state this build can load
    /// completely, and never panics.
    pub fn from_state(
        state: &[u8],
        rom: Vec<u8>,
        disks: &[Option<&[u8]>],
    ) -> Result<Self, StateError> {
        let sections = Sections::parse(state)?;
        let info = state::inspect_sections(&sections)?;
        let given = ImageId::of(&rom);
        if given != info.rom {
            return Err(StateError::WrongRom {
                needed: info.rom,
                given,
            });
        }
        Self::read_state(&sections, &info, info.config, rom.into(), disks)
    }

    /// Replaces the state of this machine by `state`, which was saved from
    /// a machine with the same ROM and the same configuration. `disks` is
    /// as for [`Machine::from_state`]. The disks that are in the drives now
    /// are dropped, with their unsaved changes: a host that wants them
    /// takes them out first.
    ///
    /// The audio rate is not part of what has to be the same: the machine
    /// keeps its own. If the state was saved at another rate, the samples
    /// in it that its host had not taken are left out.
    ///
    /// Either everything is replaced or nothing: after an error the
    /// machine is exactly as it was. The records for tests and debuggers
    /// are switched off by a successful load.
    ///
    /// # Errors
    ///
    /// [`StateError`]; see [`Machine::from_state`].
    pub fn load_state(&mut self, state: &[u8], disks: &[Option<&[u8]>]) -> Result<(), StateError> {
        let sections = Sections::parse(state)?;
        let info = state::inspect_sections(&sections)?;
        let own = self.board.config;
        let wanted = MachineConfig {
            audio_rate: own.audio_rate,
            ..info.config
        };
        if wanted != own {
            return Err(StateError::WrongConfiguration {
                state: info.config,
                machine: own,
            });
        }
        let given = ImageId::of(&self.board.mem.rom);
        if given != info.rom {
            return Err(StateError::WrongRom {
                needed: info.rom,
                given,
            });
        }
        let rom = Arc::clone(&self.board.mem.rom);
        *self = Self::read_state(&sections, &info, own, rom, disks)?;
        Ok(())
    }

    /// Builds a machine of configuration `config` from the sections of a
    /// state whose frame, configuration and ROM have been checked.
    fn read_state(
        sections: &Sections<'_>,
        info: &StateInfo,
        config: MachineConfig,
        rom: Arc<[u8]>,
        disks: &[Option<&[u8]>],
    ) -> Result<Self, StateError> {
        // The ROM has the length the state names, and the state may name
        // any: only an image of a size that a machine takes is one.
        ensure(
            rom.len() == super::ROM_SIZE_256K || rom.len() == super::ROM_SIZE_512K,
            "the state names a ROM of a size no machine takes",
        )?;
        // Everything as at power-on, without the processor's reset
        // sequence: the state has what came of that.
        let mut machine = Self {
            cpu: Cpu::with_model(config.model.processor()),
            board: Board::with_shared_rom(config, rom),
            instructions: 0,
            held_in_reset: false,
        };
        let Self {
            cpu,
            board,
            instructions,
            held_in_reset,
        } = &mut machine;
        sections.read(tag::MACHINE, |r| {
            *instructions = r.u64()?;
            ensure(
                *instructions < INSTRUCTIONS_LIMIT,
                "more instructions than there was time for",
            )?;
            *held_in_reset = r.bool()?;
            Ok(())
        })?;
        sections.read(tag::CPU, |r| cpu.load_state(r))?;
        ensure(
            cpu.model() == config.model.processor(),
            "the processor is not the one of the model",
        )?;
        board.load_state(sections, info, disks)?;
        Ok(machine)
    }
}
