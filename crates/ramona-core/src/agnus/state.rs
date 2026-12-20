//! Agnus in a saved state. See [`crate::state`].

use crate::state::StateError;
use crate::state::codec::{Reader, Writer, ensure};

use super::dma::DMACON_WRITABLE;
use super::{
    Agnus, Beam, ChipSet, Copper, CopperState, Events, FetchMode, HORIZONTAL_BITS, LineSettings,
    Resolution, SpriteChannel, SyncRegisters, VERTICAL_BITS, bitplanes,
};

/// The highest line number the beam counter can hold: nine bits on the
/// original chips, eleven on the Enhanced Chip Set (HRM Appendix C,
/// VPOSR).
const fn highest_line(chip_set: ChipSet) -> u16 {
    // With VTOTAL at its highest and a long field, the Enhanced Chip Set
    // counts one line past its eleven bits before it starts again.
    match chip_set {
        ChipSet::Ocs => 0x01FF,
        ChipSet::Ecs | ChipSet::Aga => 0x0800,
    }
}

/// The highest horizontal count: eight bits (HRM chapter 7, Table 7-5).
const HIGHEST_H: u16 = 0x00FF;

/// The longest a line can be, in colour clocks: HTOTAL has eight bits.
const LONGEST_LINE: u16 = 0x0100;

impl Events {
    fn save_state(self, w: &mut Writer) {
        let Self {
            line_start,
            frame_start,
        } = self;
        w.bool(line_start);
        w.bool(frame_start);
    }

    fn load_state(r: &mut Reader<'_>) -> Result<Self, StateError> {
        Ok(Self {
            line_start: r.bool()?,
            frame_start: r.bool()?,
        })
    }
}

impl LineSettings {
    fn save_state(&self, w: &mut Writer) {
        let Self {
            line_length,
            dmacon,
            resolution,
            planes,
            // What FMODE says, see `save_alice`.
            fetch: _,
            ddfstrt,
            ddfstop,
            bitplane_window,
            sprite_lines,
        } = self;
        w.u16(*line_length);
        w.u16(*dmacon);
        w.u8(match resolution {
            Resolution::Lores => 0,
            Resolution::Hires => 1,
            Resolution::SuperHires => 2,
        });
        w.u8(*planes);
        w.u16(*ddfstrt);
        w.u16(*ddfstop);
        w.bool(*bitplane_window);
        w.u8(*sprite_lines);
    }

    fn load_state(r: &mut Reader<'_>, most_planes: u8) -> Result<Self, StateError> {
        let settings = Self {
            line_length: r.u16()?,
            dmacon: r.u16()?,
            resolution: match r.u8()? {
                0 => Resolution::Lores,
                1 => Resolution::Hires,
                2 => Resolution::SuperHires,
                _ => return Err(StateError::Damaged("there is no such resolution")),
            },
            planes: r.u8()?,
            fetch: FetchMode::Agnus,
            ddfstrt: r.u16()?,
            ddfstop: r.u16()?,
            bitplane_window: r.bool()?,
            sprite_lines: r.u8()?,
        };
        ensure(
            (1..=LONGEST_LINE).contains(&settings.line_length),
            "a line has an impossible length",
        )?;
        ensure(
            settings.dmacon & !DMACON_WRITABLE == 0,
            "DMACON has bits it does not have",
        )?;
        ensure(
            settings.planes <= most_planes,
            "more bit-planes than BPLCON0 can ask for",
        )?;
        ensure(
            (settings.ddfstrt | settings.ddfstop) & !bitplanes::DDF_MASK == 0,
            "a data fetch position has bits it does not have",
        )?;
        Ok(settings)
    }
}

impl Agnus {
    /// Writes what only the AGA chip has into a section of its own.
    pub(crate) fn save_alice(&self, w: &mut Writer) {
        w.u16(self.fmode);
        w.u32s(&self.bplpt[6..]);
    }

    /// Reads what [`save_alice`](Self::save_alice) wrote, after the rest.
    pub(crate) fn load_alice(&mut self, r: &mut Reader<'_>) -> Result<(), StateError> {
        self.fmode = r.u16()?;
        let mask = self.pointer_mask();
        for place in &mut self.bplpt[6..] {
            *place = r.u32()?;
            ensure(
                *place & !mask == 0,
                "a DMA pointer has bits the chip does not have",
            )?;
        }
        self.line.fetch = FetchMode::from_fmode(self.fmode);
        self.line.fill(&mut self.slots);
        Ok(())
    }

    /// Writes Agnus into a saved state. (Version 2 of the section.)
    pub(crate) fn save_state(&self, w: &mut Writer) {
        let Self {
            // The kind of chip follows from the configuration.
            standard: _,
            chip_set: _,
            beam,
            dmacon,
            blitter_busy,
            blitter_zero,
            bplcon0,
            diw_vstart,
            diw_vstop,
            ddfstrt,
            ddfstop,
            bplpt,
            // In a section of its own, see `save_alice`.
            fmode: _,
            bplmod,
            sprites,
            sprite_control_lines,
            sprite_data_lines,
            copper,
            dskpt,
            audlc,
            beamcon0,
            htotal,
            vtotal,
            hblank,
            vblank,
            sync,
            line,
            // The table of slots follows from the settings of the line.
            slots: _,
            pending,
            events,
        } = self;
        let Beam {
            v,
            h,
            long_frame,
            long_line,
        } = beam;
        w.u16(*v);
        w.u16(*h);
        w.bool(*long_frame);
        w.bool(*long_line);
        w.u16(*dmacon);
        w.bool(*blitter_busy);
        w.bool(*blitter_zero);
        w.u16(*bplcon0);
        w.u16(*diw_vstart);
        w.u16(*diw_vstop);
        w.u16(*ddfstrt);
        w.u16(*ddfstop);
        w.u32s(&bplpt[..6]);
        w.u16s(bplmod);
        for sprite in sprites {
            let SpriteChannel {
                pointer,
                vstart,
                vstop,
                active,
            } = sprite;
            w.u32(*pointer);
            w.u16(*vstart);
            w.u16(*vstop);
            w.bool(*active);
        }
        w.u8(*sprite_control_lines);
        w.u8(*sprite_data_lines);
        let Copper {
            pc,
            location,
            ir1,
            ir2,
            state,
            danger,
        } = copper;
        w.u32(*pc);
        w.u32s(location);
        w.u16(*ir1);
        w.u16(*ir2);
        w.u8(match state {
            CopperState::FetchFirst => 0,
            CopperState::FetchSecond => 1,
            CopperState::Waiting => 2,
            CopperState::WakeUp => 3,
            CopperState::Compare => 4,
        });
        w.bool(*danger);
        w.u32(*dskpt);
        w.u32s(audlc);
        w.u16(*beamcon0);
        w.u16(*htotal);
        w.u16(*vtotal);
        line.save_state(w);
        pending.save_state(w);
        events.save_state(w);
        // Since version 2.
        w.u16s(hblank);
        w.u16s(vblank);
        let SyncRegisters {
            hsstrt,
            hsstop,
            vsstrt,
            vsstop,
            hcenter,
        } = sync;
        w.u16s(&[*hsstrt, *hsstop, *vsstrt, *vsstop, *hcenter]);
    }

    /// Reads Agnus from a saved state into a chip of the right kind.
    pub(crate) fn load_state(&mut self, r: &mut Reader<'_>) -> Result<(), StateError> {
        let mask = self.pointer_mask();
        let pointer = |value: u32| {
            ensure(
                value & !mask == 0,
                "a DMA pointer has bits the chip does not have",
            )
            .map(|()| value)
        };
        let Self {
            standard: _,
            chip_set,
            beam,
            dmacon,
            blitter_busy,
            blitter_zero,
            bplcon0,
            diw_vstart,
            diw_vstop,
            ddfstrt,
            ddfstop,
            bplpt,
            // In a section of its own, see `save_alice`.
            fmode: _,
            bplmod,
            sprites,
            sprite_control_lines,
            sprite_data_lines,
            copper,
            dskpt,
            audlc,
            beamcon0,
            htotal,
            vtotal,
            hblank,
            vblank,
            sync,
            line,
            slots,
            pending,
            events,
        } = self;
        *beam = Beam {
            v: r.u16()?,
            h: r.u16()?,
            long_frame: r.bool()?,
            long_line: r.bool()?,
        };
        ensure(
            beam.v <= highest_line(*chip_set),
            "the beam is below the last line",
        )?;
        ensure(beam.h <= HIGHEST_H, "the beam is beyond the end of a line")?;
        *dmacon = r.u16()?;
        ensure(
            *dmacon & !DMACON_WRITABLE == 0,
            "DMACON has bits it does not have",
        )?;
        *blitter_busy = r.bool()?;
        *blitter_zero = r.bool()?;
        *bplcon0 = r.u16()?;
        *diw_vstart = r.u16()?;
        *diw_vstop = r.u16()?;
        ensure(
            *diw_vstart <= 0x07FF && *diw_vstop <= 0x07FF,
            "the display window is outside the lines there are",
        )?;
        *ddfstrt = r.u16()?;
        *ddfstop = r.u16()?;
        ensure(
            (*ddfstrt | *ddfstop) & !bitplanes::DDF_MASK == 0,
            "a data fetch position has bits it does not have",
        )?;
        for place in &mut bplpt[..6] {
            *place = pointer(r.u32()?)?;
        }
        r.u16s(bplmod)?;
        for sprite in sprites {
            *sprite = SpriteChannel {
                pointer: pointer(r.u32()?)?,
                vstart: r.u16()?,
                vstop: r.u16()?,
                active: r.bool()?,
            };
            let highest = if matches!(chip_set, ChipSet::Aga) {
                0x03FF
            } else {
                0x01FF
            };
            ensure(
                sprite.vstart <= highest && sprite.vstop <= highest,
                "a sprite is outside the lines there are",
            )?;
        }
        *sprite_control_lines = r.u8()?;
        *sprite_data_lines = r.u8()?;
        *copper = Copper {
            pc: pointer(r.u32()?)?,
            location: [pointer(r.u32()?)?, pointer(r.u32()?)?],
            ir1: r.u16()?,
            ir2: r.u16()?,
            state: match r.u8()? {
                0 => CopperState::FetchFirst,
                1 => CopperState::FetchSecond,
                2 => CopperState::Waiting,
                3 => CopperState::WakeUp,
                4 => CopperState::Compare,
                _ => return Err(StateError::Damaged("the Copper is in no known state")),
            },
            danger: r.bool()?,
        };
        *dskpt = pointer(r.u32()?)?;
        for place in audlc {
            *place = pointer(r.u32()?)?;
        }
        *beamcon0 = r.u16()?;
        *htotal = r.u16()?;
        ensure(*htotal <= 0x00FF, "HTOTAL has bits it does not have")?;
        *vtotal = r.u16()?;
        ensure(*vtotal <= 0x07FF, "VTOTAL has bits it does not have")?;
        let most_planes = if matches!(chip_set, ChipSet::Aga) {
            8
        } else {
            7
        };
        *line = LineSettings::load_state(r, most_planes)?;
        line.fill(slots);
        *pending = Events::load_state(r)?;
        *events = Events::load_state(r)?;
        // Version 1 ignored writes to these registers. Their reset state,
        // zero, gives what it did: no programmed blanking and no effect of
        // the rest.
        if r.version() >= 2 {
            r.u16s(hblank)?;
            r.u16s(vblank)?;
            ensure(
                (hblank[0] | hblank[1]) & !HORIZONTAL_BITS == 0
                    && (vblank[0] | vblank[1]) & !VERTICAL_BITS == 0,
                "a blanking position has bits it does not have",
            )?;
            *sync = SyncRegisters {
                hsstrt: r.u16()?,
                hsstop: r.u16()?,
                vsstrt: r.u16()?,
                vsstop: r.u16()?,
                hcenter: r.u16()?,
            };
        }
        Ok(())
    }
}
