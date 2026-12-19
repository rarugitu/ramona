//! The instruction cache of the MC68EC020 (UM20 section 4).
//!
//! "The MC68020/EC020 contains a 256-byte, direct-mapped instruction cache":
//! 64 long words. Address bits 7-2 choose the entry; its tag holds address
//! bits 31-8 and FC2, and one valid bit counts for the whole long word. The
//! upper address byte is part of the tag on the MC68EC020 too, although it
//! has no pins for it.
//!
//! The contents are real: an instruction that is in the cache is taken from
//! there even if the memory behind it has changed, until a program clears
//! the entry.

use crate::state::StateError;
use crate::state::codec::{Reader, Writer, ensure};

/// How many long words the cache holds.
const ENTRIES: usize = 64;

/// The bits of the cache control register (UM20 4.3.1).
pub(super) mod cacr {
    /// E: enable the cache.
    pub const ENABLE: u8 = 0x01;
    /// F: freeze the cache: a miss does not replace an entry.
    pub const FREEZE: u8 = 0x02;
    /// CE: clear the entry that CAAR points to. Reads as zero.
    pub const CLEAR_ENTRY: u8 = 0x04;
    /// C: clear the cache. Reads as zero.
    pub const CLEAR: u8 = 0x08;
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Cache {
    /// Address bits 31-8, and FC2 in bit 0.
    tags: [u32; ENTRIES],
    data: [u32; ENTRIES],
    /// Bit n: entry n is valid.
    valid: u64,
    /// E and F of the cache control register.
    control: u8,
}

/// The entry for an address, and the tag it must have.
const fn place(address: u32, supervisor: bool) -> (usize, u32) {
    (
        (address >> 2) as usize % ENTRIES,
        address & 0xFFFF_FF00 | supervisor as u32,
    )
}

impl Cache {
    pub const fn new() -> Self {
        Self {
            tags: [0; ENTRIES],
            data: [0; ENTRIES],
            valid: 0,
            control: 0,
        }
    }

    /// The cache control register as MOVEC reads it: bits 31-2 are zero.
    pub const fn control(&self) -> u8 {
        self.control
    }

    /// MOVEC to the cache control register. `caar` is the cache address
    /// register, whose bits 7-2 are the index for the clear entry function.
    ///
    /// Both clear functions work whether or not the cache is enabled or
    /// frozen: UM20 4.3.1 ties neither of them to E or F.
    pub const fn set_control(&mut self, value: u32, caar: u32) {
        let value = value as u8;
        self.control = value & (cacr::ENABLE | cacr::FREEZE);
        if value & cacr::CLEAR != 0 {
            self.valid = 0;
        }
        if value & cacr::CLEAR_ENTRY != 0 {
            self.valid &= !(1 << place(caar, false).0);
        }
    }

    /// A reset: "all valid bits are cleared", and so are E and F (UM20
    /// 4.1, 6.1.1).
    pub const fn reset(&mut self) {
        self.valid = 0;
        self.control = 0;
    }

    /// The long word at `address`, if the cache is enabled and has it.
    pub const fn lookup(&self, address: u32, supervisor: bool) -> Option<u32> {
        let (index, tag) = place(address, supervisor);
        if self.control & cacr::ENABLE != 0
            && self.valid & (1 << index) != 0
            && self.tags[index] == tag
        {
            Some(self.data[index])
        } else {
            None
        }
    }

    /// A long word has come from the bus after a miss: it replaces the entry
    /// unless the cache is disabled or frozen.
    pub const fn fill(&mut self, address: u32, supervisor: bool, long: u32) {
        if self.control & (cacr::ENABLE | cacr::FREEZE) == cacr::ENABLE {
            let (index, tag) = place(address, supervisor);
            self.tags[index] = tag;
            self.data[index] = long;
            self.valid |= 1 << index;
        }
    }

    /// The bus cycle after a miss ended with a bus error: the entry that it
    /// would have filled is marked invalid (UM20 4.1 and 6.2).
    pub const fn fault(&mut self, address: u32, supervisor: bool) {
        if self.control & (cacr::ENABLE | cacr::FREEZE) == cacr::ENABLE {
            self.valid &= !(1 << place(address, supervisor).0);
        }
    }

    /// Entry `index` if it is valid: the address of its long word, whether
    /// it is from supervisor space, and the long word.
    pub const fn entry(&self, index: usize) -> Option<(u32, bool, u32)> {
        let index = index % ENTRIES;
        if self.valid & (1 << index) == 0 {
            return None;
        }
        let tag = self.tags[index];
        Some((
            tag & 0xFFFF_FF00 | (index as u32) << 2,
            tag & 1 != 0,
            self.data[index],
        ))
    }

    pub fn save_state(&self, w: &mut Writer) {
        let Self {
            tags,
            data,
            valid,
            control,
        } = self;
        w.u32s(tags);
        w.u32s(data);
        w.u64(*valid);
        w.u8(*control);
    }

    pub fn load_state(&mut self, r: &mut Reader<'_>) -> Result<(), StateError> {
        let Self {
            tags,
            data,
            valid,
            control,
        } = self;
        r.u32s(tags)?;
        ensure(
            tags.iter().all(|tag| tag & 0xFE == 0),
            "a tag of the instruction cache has bits there are none of",
        )?;
        r.u32s(data)?;
        *valid = r.u64()?;
        *control = r.u8()?;
        ensure(
            *control & !(cacr::ENABLE | cacr::FREEZE) == 0,
            "the cache control register has bits there are none of",
        )
    }
}
