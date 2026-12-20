//! What kind of machine to build.

use std::fmt;

use crate::agnus::{ChipSet, VideoStandard};

/// The size of a 256 KB Kickstart image.
pub const ROM_SIZE_256K: usize = 0x4_0000;
/// The size of a 512 KB Kickstart image.
pub const ROM_SIZE_512K: usize = 0x8_0000;

/// The most slow memory there is room for: `$C00000` to `$D7FFFF` (HRM
/// Appendix D, "Internal expansion (slow) memory").
pub const SLOW_MEMORY_MAX: usize = 0x18_0000;

/// The models the machine can be.
///
/// A model fixes the generation of the custom chips. Memory sizes and the
/// number of drives are separate fields of [`MachineConfig`], preset by
/// [`MachineConfig::a500`], [`MachineConfig::a500_plus`] and
/// [`MachineConfig::a1200`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Model {
    /// The Amiga 500: MC68000, original chip set with the Agnus that reaches
    /// 512 KB of Chip memory ("Fat Agnus", HRM chapter 1, "Amiga Memory
    /// System").
    A500,
    /// The Amiga 500 Plus: MC68000, Enhanced Chip Set with 1 MB of Chip
    /// memory.
    ///
    /// What the chips do of the Enhanced Chip Set is what HRM Appendix C
    /// describes: see the `ECS` notes in `agnus`, `denise` and `blitter`,
    /// which also name what is kept without an effect (the programmable sync
    /// signals and the genlock bits). It has a battery-backed clock
    /// ([`clock`](crate::clock)).
    A500Plus,
    /// The Amiga 1200: MC68EC020 at twice the clock of the other models,
    /// the AGA chips, and 2 MB of Chip memory that the processor reaches
    /// with 32 bits (A1200 schematics, sheets 2 to 4).
    ///
    /// See "The Amiga 1200" in the [module documentation](super) for what
    /// is modelled and what the sources leave open.
    A1200,
}

impl Model {
    /// The generation of the custom chips of the model.
    #[must_use]
    pub const fn chip_set(self) -> ChipSet {
        match self {
            Model::A500 => ChipSet::Ocs,
            Model::A500Plus => ChipSet::Ecs,
            Model::A1200 => ChipSet::Aga,
        }
    }

    /// The processor of the model.
    #[must_use]
    pub const fn processor(self) -> crate::cpu::Model {
        match self {
            Model::A500 | Model::A500Plus => crate::cpu::Model::Mc68000,
            Model::A1200 => crate::cpu::Model::Mc68ec020,
        }
    }

    /// Clock periods of the processor in a colour clock.
    ///
    /// The MC68000 runs at twice the colour clock. On the Amiga 1200 the
    /// processor's clock is half the oscillator of 28.37516 MHz (PAL) or
    /// 28.63636 MHz (NTSC), of which a colour clock has eight periods
    /// (A1200 schematics, sheet 2: CPUCLK is also the 14 MHz input of the
    /// gate array).
    #[must_use]
    pub const fn clocks_per_colour_clock(self) -> u32 {
        match self {
            Model::A500 | Model::A500Plus => 2,
            Model::A1200 => 4,
        }
    }

    /// Whether the board has a battery-backed clock. "The A500 Plus has a
    /// built-in RTC" (Service Manual A500 Plus, A501 Plus section); on the
    /// Amiga 500 it is on the A501 memory expansion, and not modelled. The
    /// clock of the Amiga 1200 is an option (schematics, sheet 10) that is
    /// not fitted here.
    #[must_use]
    pub const fn has_clock(self) -> bool {
        matches!(self, Model::A500Plus)
    }

    /// The most Chip memory the Agnus of the model reaches: 512 KB for the
    /// original chip set, 1 MB for the Enhanced Chip Set in an A500 (HRM
    /// chapter 1: "ECS Fat Agnus (8372A) can access up to one megabyte of
    /// Chip memory"), 2 MB for the Amiga 1200 (schematics, sheet 3).
    #[must_use]
    pub const fn chip_memory_max(self) -> usize {
        match self {
            Model::A500 => 0x8_0000,
            Model::A500Plus => 0x10_0000,
            Model::A1200 => 0x20_0000,
        }
    }

    /// The most slow memory the model has room for: [`SLOW_MEMORY_MAX`], and
    /// none on the Amiga 1200.
    #[must_use]
    pub const fn slow_memory_max(self) -> usize {
        match self {
            Model::A500 | Model::A500Plus => SLOW_MEMORY_MAX,
            Model::A1200 => 0,
        }
    }
}

/// The configuration of a [`Machine`](super::Machine). It does not change
/// while the machine exists.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MachineConfig {
    /// The model.
    pub model: Model,
    /// The television standard. Everything is tested for PAL; NTSC builds
    /// and runs, with a frame buffer that is laid out for PAL lines.
    pub video: VideoStandard,
    /// Bytes of Chip memory: 256 KB, 512 KB, 1 MB from
    /// the A500 Plus on, and 2 MB on the A1200.
    pub chip_memory: usize,
    /// Bytes of slow memory at `$C00000`: a multiple of 256 KB up to
    /// [`SLOW_MEMORY_MAX`], or 0 for none. The A1200 has no place for it.
    pub slow_memory: usize,
    /// The number of floppy drives, 1 to 4: DF0 is the internal drive.
    pub drives: usize,
    /// The rate of the audio output in samples per second, 8,000 to 192,000.
    pub audio_rate: u32,
}

impl MachineConfig {
    /// An Amiga 500 as most were used: PAL, 512 KB of Chip memory, 512 KB of
    /// slow memory, the internal drive, sound at 48,000 Hz.
    #[must_use]
    pub const fn a500() -> Self {
        Self {
            model: Model::A500,
            video: VideoStandard::Pal,
            chip_memory: 0x8_0000,
            slow_memory: 0x8_0000,
            drives: 1,
            audio_rate: 48_000,
        }
    }

    /// An Amiga 500 Plus: PAL, 1 MB of Chip memory, no slow memory, the
    /// internal drive, sound at 48,000 Hz. See [`Model::A500Plus`].
    #[must_use]
    pub const fn a500_plus() -> Self {
        Self {
            model: Model::A500Plus,
            video: VideoStandard::Pal,
            chip_memory: 0x10_0000,
            slow_memory: 0,
            drives: 1,
            audio_rate: 48_000,
        }
    }

    /// An Amiga 1200: PAL, 2 MB of Chip memory, the internal drive, sound at
    /// 48,000 Hz. See [`Model::A1200`].
    #[must_use]
    pub const fn a1200() -> Self {
        Self {
            model: Model::A1200,
            video: VideoStandard::Pal,
            chip_memory: 0x20_0000,
            slow_memory: 0,
            drives: 1,
            audio_rate: 48_000,
        }
    }

    /// Checks the fields against what the model allows.
    pub(crate) fn validate(&self) -> Result<(), MachineError> {
        let chip = self.chip_memory;
        if !chip.is_power_of_two() || chip < 0x4_0000 || chip > self.model.chip_memory_max() {
            return Err(MachineError::ChipMemorySize(chip));
        }
        if self.slow_memory > self.model.slow_memory_max()
            || !self.slow_memory.is_multiple_of(0x4_0000)
        {
            return Err(MachineError::SlowMemorySize(self.slow_memory));
        }
        if !(1..=crate::floppy::DRIVES).contains(&self.drives) {
            return Err(MachineError::DriveCount(self.drives));
        }
        if !(8_000..=192_000).contains(&self.audio_rate) {
            return Err(MachineError::AudioRate(self.audio_rate));
        }
        Ok(())
    }
}

impl Default for MachineConfig {
    /// [`MachineConfig::a500`].
    fn default() -> Self {
        Self::a500()
    }
}

/// Why a machine could not be built.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MachineError {
    /// The ROM image has this many bytes; it must have 262,144 or 524,288.
    RomSize(usize),
    /// The model cannot have this much Chip memory.
    ChipMemorySize(usize),
    /// There is no such amount of slow memory.
    SlowMemorySize(usize),
    /// The number of drives is not 1 to 4.
    DriveCount(usize),
    /// The audio rate is outside 8,000 to 192,000 Hz.
    AudioRate(u32),
}

impl fmt::Display for MachineError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match *self {
            MachineError::RomSize(size) => write!(
                f,
                "the ROM image has {size} bytes; it must have {ROM_SIZE_256K} or {ROM_SIZE_512K}"
            ),
            MachineError::ChipMemorySize(size) => {
                write!(f, "the model cannot have {size} bytes of Chip memory")
            }
            MachineError::SlowMemorySize(size) => {
                write!(f, "{size} bytes is not a possible amount of slow memory")
            }
            MachineError::DriveCount(count) => {
                write!(f, "{count} is not a possible number of drives (1 to 4)")
            }
            MachineError::AudioRate(rate) => {
                write!(f, "{rate} Hz is not a possible audio rate (8000 to 192000)")
            }
        }
    }
}

impl std::error::Error for MachineError {}
