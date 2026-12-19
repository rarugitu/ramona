//! Shared tools of the machine tests: a builder for test ROMs.
//!
//! No Kickstart is used anywhere. Every test assembles its own small
//! program with the instruction encoder of the processor tests
//! (`tests/common`), puts it into a ROM image of the right size with the
//! reset vectors at the start, and runs the machine on it.

#![allow(dead_code)]

use ramona_core::machine::{Machine, MachineConfig};

use crate::common::asm::{bcc_b, bcc_w, dbcc, lea, move_};
use crate::common::{Ea, Sz};

/// Where a 512 KB ROM image begins.
pub const ROM: u32 = 0xF8_0000;
/// Where the code of a test ROM begins: after 256 vectors.
pub const CODE: u32 = ROM + 0x400;
/// The custom chip registers.
pub const CUSTOM: u32 = 0xDF_F000;
/// The registers of CIA-A, at odd addresses, `$100` apart.
pub const CIAA: u32 = 0xBF_E001;
/// The registers of CIA-B, at even addresses, `$100` apart.
pub const CIAB: u32 = 0xBF_D000;
/// Slow memory.
pub const SLOW: u32 = 0xC0_0000;
/// The initial supervisor stack pointer of the test ROMs: in slow memory,
/// which is there whatever the overlay does.
pub const STACK: u32 = SLOW + 0x1_0000;

/// Custom chip register offsets used by the tests (HRM Appendix B).
pub mod reg {
    pub const DMACONR: u16 = 0x002;
    pub const VPOSR: u16 = 0x004;
    pub const VHPOSR: u16 = 0x006;
    pub const VHPOSW: u16 = 0x02C;
    pub const JOY0DAT: u16 = 0x00A;
    pub const JOY1DAT: u16 = 0x00C;
    pub const ADKCONR: u16 = 0x010;
    pub const POTGOR: u16 = 0x016;
    pub const DSKBYTR: u16 = 0x01A;
    pub const INTENAR: u16 = 0x01C;
    pub const INTREQR: u16 = 0x01E;
    pub const DSKPTH: u16 = 0x020;
    pub const DSKPTL: u16 = 0x022;
    pub const DSKLEN: u16 = 0x024;
    pub const POTGO: u16 = 0x034;
    pub const BLTCON0: u16 = 0x040;
    pub const BLTCON1: u16 = 0x042;
    pub const BLTAFWM: u16 = 0x044;
    pub const BLTALWM: u16 = 0x046;
    pub const BLTCPTH: u16 = 0x048;
    pub const BLTBPTH: u16 = 0x04C;
    pub const BLTAPTH: u16 = 0x050;
    pub const BLTDPTH: u16 = 0x054;
    pub const BLTSIZE: u16 = 0x058;
    pub const BLTCMOD: u16 = 0x060;
    pub const BLTBMOD: u16 = 0x062;
    pub const BLTAMOD: u16 = 0x064;
    pub const BLTDMOD: u16 = 0x066;
    pub const BLTCDAT: u16 = 0x070;
    pub const BLTBDAT: u16 = 0x072;
    pub const BLTADAT: u16 = 0x074;
    pub const DSKSYNC: u16 = 0x07E;
    pub const COP1LCH: u16 = 0x080;
    pub const COP1LCL: u16 = 0x082;
    pub const COPJMP1: u16 = 0x088;
    pub const DIWSTRT: u16 = 0x08E;
    pub const DIWSTOP: u16 = 0x090;
    pub const DDFSTRT: u16 = 0x092;
    pub const DDFSTOP: u16 = 0x094;
    pub const DMACON: u16 = 0x096;
    pub const INTENA: u16 = 0x09A;
    pub const INTREQ: u16 = 0x09C;
    pub const ADKCON: u16 = 0x09E;
    pub const AUD0LCH: u16 = 0x0A0;
    pub const AUD0LCL: u16 = 0x0A2;
    pub const AUD0LEN: u16 = 0x0A4;
    pub const AUD0PER: u16 = 0x0A6;
    pub const AUD0VOL: u16 = 0x0A8;
    pub const BPL1PTH: u16 = 0x0E0;
    pub const BPL1PTL: u16 = 0x0E2;
    pub const BPLCON0: u16 = 0x100;
    pub const BPLCON1: u16 = 0x102;
    pub const BPLCON2: u16 = 0x104;
    pub const BPL1MOD: u16 = 0x108;
    pub const BPL2MOD: u16 = 0x10A;
    pub const SPR0PTH: u16 = 0x120;
    pub const SPR0PTL: u16 = 0x122;
    pub const COLOR00: u16 = 0x180;
    pub const COLOR01: u16 = 0x182;
    pub const COLOR17: u16 = 0x1A2;
}

/// Condition codes of Bcc and DBcc.
pub mod cc {
    pub const T: u16 = 0;
    pub const F: u16 = 1;
    pub const HI: u16 = 2;
    pub const LS: u16 = 3;
    pub const CC: u16 = 4;
    pub const CS: u16 = 5;
    pub const NE: u16 = 6;
    pub const EQ: u16 = 7;
    pub const PL: u16 = 10;
    pub const MI: u16 = 11;
}

/// A forward branch whose target is not known yet.
#[derive(Clone, Copy)]
pub struct Fixup(usize);

/// A program under construction at a known address.
pub struct Asm {
    origin: u32,
    words: Vec<u16>,
}

impl Asm {
    /// An empty program at [`CODE`].
    pub fn new() -> Self {
        Self::at(CODE)
    }

    /// An empty program at `origin`.
    pub fn at(origin: u32) -> Self {
        Self {
            origin,
            words: Vec::new(),
        }
    }

    /// The address of the next instruction.
    pub fn here(&self) -> u32 {
        self.origin + 2 * self.words.len() as u32
    }

    /// Appends one instruction.
    pub fn put(&mut self, instruction: Vec<u16>) -> &mut Self {
        self.words.extend(instruction);
        self
    }

    /// Bcc.W to an address that is known.
    pub fn branch(&mut self, condition: u16, target: u32) -> &mut Self {
        let displacement = i64::from(target) - i64::from(self.here() + 2);
        let displacement = i16::try_from(displacement).expect("branch out of range");
        self.put(bcc_w(condition, displacement))
    }

    /// Bcc.W to an address that [`land`](Self::land) fixes later.
    pub fn branch_forward(&mut self, condition: u16) -> Fixup {
        self.put(bcc_w(condition, 0));
        Fixup(self.words.len() - 1)
    }

    /// Makes the forward branch `fixup` arrive here.
    pub fn land(&mut self, fixup: Fixup) -> &mut Self {
        let from = self.origin + 2 * fixup.0 as u32;
        self.words[fixup.0] = (self.here() - from) as u16;
        self
    }

    /// DBRA Dn to an address that is known.
    pub fn dbra(&mut self, dn: u16, target: u32) -> &mut Self {
        let displacement = i64::from(target) - i64::from(self.here() + 2);
        let displacement = i16::try_from(displacement).expect("branch out of range");
        self.put(dbcc(cc::F, dn, displacement))
    }

    /// `BRA.S *`: stays here for ever, with nothing but ROM accesses.
    pub fn halt(&mut self) -> &mut Self {
        self.put(bcc_b(cc::T, -2))
    }

    /// MOVE.W #value,address.
    pub fn write_w(&mut self, value: u16, address: u32) -> &mut Self {
        self.put(move_(Sz::W, Ea::Imm(u32::from(value)), Ea::AbsL(address)))
    }

    /// MOVE.B #value,address.
    pub fn write_b(&mut self, value: u8, address: u32) -> &mut Self {
        self.put(move_(Sz::B, Ea::Imm(u32::from(value)), Ea::AbsL(address)))
    }

    /// MOVE.L #value,address.
    pub fn write_l(&mut self, value: u32, address: u32) -> &mut Self {
        self.put(move_(Sz::L, Ea::Imm(value), Ea::AbsL(address)))
    }

    /// MOVE.W #value to the custom chip register at `offset`.
    pub fn custom(&mut self, offset: u16, value: u16) -> &mut Self {
        self.write_w(value, CUSTOM + u32::from(offset))
    }

    /// MOVE.L #value to the pair of custom chip registers at `offset`
    /// (a pointer: high word, then low word).
    pub fn custom_l(&mut self, offset: u16, value: u32) -> &mut Self {
        self.write_l(value, CUSTOM + u32::from(offset))
    }

    /// Turns the overlay off, so that Chip memory is at address 0, and
    /// copies the 256 vectors of the ROM there. The power light stays dim.
    ///
    /// CIA-A: data direction of port A bits 1 and 0 to output (register 2),
    /// then OVL low and LED high (register 0).
    pub fn boot(&mut self) -> &mut Self {
        self.write_b(0x03, CIAA + 0x200);
        self.write_b(0x02, CIAA);
        self.put(lea(Ea::AbsL(ROM), 0));
        self.put(lea(Ea::AbsL(0), 1));
        self.put(move_(Sz::W, Ea::Imm(255), Ea::D(0)));
        let top = self.here();
        self.put(move_(Sz::L, Ea::Inc(0), Ea::Inc(1)));
        self.dbra(0, top)
    }

    /// The words of the program.
    pub fn words(&self) -> &[u16] {
        &self.words
    }

    /// The first address after the program.
    pub fn end(&self) -> u32 {
        self.here()
    }
}

/// The address every vector of a test ROM points to unless the test sets
/// it: a `BRA.S *` in the last word of the first 64 KB of the image.
pub const TRAP: u32 = ROM + 0xFFFE;

/// Builds a 512 KB ROM image: the initial stack pointer [`STACK`], the
/// initial program counter `entry`, all other vectors [`TRAP`] except the
/// ones in `vectors` (vector number, address), and the programs.
pub fn rom_image(entry: u32, vectors: &[(usize, u32)], programs: &[&Asm]) -> Vec<u8> {
    let mut image = vec![0u8; 0x8_0000];
    let mut table = [TRAP; 256];
    table[0] = STACK;
    table[1] = entry;
    for &(number, address) in vectors {
        table[number] = address;
    }
    for (number, address) in table.iter().enumerate() {
        image[4 * number..4 * number + 4].copy_from_slice(&address.to_be_bytes());
    }
    let trap = (TRAP - ROM) as usize;
    image[trap..trap + 2].copy_from_slice(&0x60FEu16.to_be_bytes());
    for program in programs {
        let mut at = (program.origin - ROM) as usize;
        assert!(at >= 0x400, "a program lies in the vector table");
        for word in &program.words {
            image[at..at + 2].copy_from_slice(&word.to_be_bytes());
            at += 2;
        }
        assert!(
            !(at > trap && (program.origin - ROM) as usize <= trap),
            "a program covers the trap"
        );
    }
    image
}

/// A 512 KB ROM with one program at [`CODE`], which is also the entry.
pub fn rom_of(program: &Asm) -> Vec<u8> {
    rom_image(CODE, &[], &[program])
}

/// An A500 running the ROM `rom`.
pub fn a500(rom: Vec<u8>) -> Machine {
    Machine::new(MachineConfig::a500(), rom).expect("a valid machine")
}

/// An A500 running one program at [`CODE`].
pub fn a500_with(program: &Asm) -> Machine {
    a500(rom_of(program))
}

/// Runs instructions until the program counter is `address`, at most
/// `limit` of them. Panics if it does not get there.
pub fn run_to(machine: &mut Machine, address: u32, limit: u32) {
    for _ in 0..limit {
        if machine.cpu().pc() == address {
            return;
        }
        machine.step_instruction();
    }
    panic!(
        "the program did not reach {address:#X} in {limit} instructions; it is at {:#X}",
        machine.cpu().pc()
    );
}

/// The pixel at column `x` of row `y` of the frame buffer as 0xRRGGBB.
pub fn pixel(machine: &Machine, x: usize, y: usize) -> u32 {
    let at = (y * ramona_core::machine::FRAME_WIDTH + x) * 4;
    let bytes = &machine.frame_buffer()[at..at + 4];
    assert_eq!(bytes[3], 255, "alpha");
    u32::from(bytes[0]) << 16 | u32::from(bytes[1]) << 8 | u32::from(bytes[2])
}

/// The 24-bit colour of a 12-bit colour register value.
pub fn rgb(colour: u16) -> u32 {
    let wide = |c: u16| u32::from(c & 0xF) * 17;
    wide(colour >> 8) << 16 | wide(colour >> 4) << 8 | wide(colour)
}

/// Writes big-endian words into Chip memory from the host.
pub fn poke_words(machine: &mut Machine, address: u32, words: &[u16]) {
    let memory = machine.chip_memory_mut();
    for (index, word) in words.iter().enumerate() {
        let at = address as usize + 2 * index;
        memory[at..at + 2].copy_from_slice(&word.to_be_bytes());
    }
}

/// Reads a big-endian word of Chip memory from the host.
pub fn peek_chip(machine: &Machine, address: u32) -> u16 {
    let memory = machine.chip_memory();
    u16::from_be_bytes([memory[address as usize], memory[address as usize + 1]])
}

/// A ROM that keeps the machine busy without any help from the host: a
/// low-resolution display of four bit-planes, a Copper list that changes
/// the background colour every second line and reloads the bit-plane and
/// sprite pointers, a sprite, a square wave on audio channel 0, a blit in
/// every vertical blank interrupt, and a main loop that reads the beam
/// position, the mouse counters and port A of CIA-A and writes to Chip
/// memory and to a colour register.
///
/// It is the workload of the determinism tests and of the speed
/// measurement. Everything it needs in Chip memory it copies there from
/// the ROM itself.
pub fn busy_rom() -> Vec<u8> {
    use crate::common::asm::{add, addq, jmp, moveq, rte};

    const LIST: u32 = 0x400;
    const SAMPLE: u32 = 0x3000;
    const SPRITE: u32 = 0x3100;
    const NO_SPRITE: u32 = 0x3180;
    const PLANES: u32 = 0x1_0000;
    const PLANE_BYTES: u32 = 40 * 256;
    const DATA: u32 = ROM + 0x1_0000;

    // The Copper list.
    let mut list = Vec::new();
    for plane in 0..4u32 {
        let address = PLANES + plane * PLANE_BYTES;
        list.extend([
            reg::BPL1PTH + 4 * plane as u16,
            (address >> 16) as u16,
            reg::BPL1PTL + 4 * plane as u16,
            address as u16,
        ]);
    }
    for sprite in 0..8u16 {
        let address = if sprite == 0 { SPRITE } else { NO_SPRITE };
        list.extend([
            reg::SPR0PTH + 4 * sprite,
            (address >> 16) as u16,
            reg::SPR0PTL + 4 * sprite,
            address as u16,
        ]);
    }
    for line in (0x30u16..0x100).step_by(2) {
        list.extend([line << 8 | 0x01, 0xFFFE, reg::COLOR00, line * 0x011]);
    }
    list.extend([0xFFFF, 0xFFFE]);
    // The sample: 32 bytes of a square wave.
    let mut sample = vec![0x7F7Fu16; 8];
    sample.extend([0x8080u16; 8]);
    // Sprite 0: sixteen lines at line $60, position $A0.
    let mut sprite = vec![0x6050u16, 0x7000];
    for line in 0..16 {
        sprite.extend([0xFFFF >> line, 0x0FF0]);
    }
    sprite.extend([0, 0]);

    // The data blocks in the ROM, one after the other: (address in the
    // ROM, address in Chip memory, words).
    let mut data = Asm::at(DATA);
    let mut blocks = Vec::new();
    for (target, words) in [(LIST, &list), (SAMPLE, &sample), (SPRITE, &sprite)] {
        blocks.push((data.here(), target, words.len()));
        data.put(words.clone());
    }

    let mut asm = Asm::new();
    asm.boot();
    for &(source, target, words) in &blocks {
        asm.put(lea(Ea::AbsL(source), 0));
        asm.put(lea(Ea::AbsL(target), 1));
        asm.put(move_(Sz::W, Ea::Imm(words as u32 - 1), Ea::D(0)));
        let top = asm.here();
        asm.put(move_(Sz::W, Ea::Inc(0), Ea::Inc(1)));
        asm.dbra(0, top);
    }
    asm.write_l(0, NO_SPRITE);
    // A pattern in the four bit-planes.
    asm.put(lea(Ea::AbsL(PLANES), 1));
    asm.put(move_(Sz::L, Ea::Imm(0x0F0F_3355), Ea::D(1)));
    asm.put(move_(Sz::W, Ea::Imm(PLANE_BYTES - 1), Ea::D(0)));
    let top = asm.here();
    asm.put(move_(Sz::L, Ea::D(1), Ea::Inc(1)));
    asm.put(add(Sz::L, Ea::Imm(0x0123_4567), 1));
    asm.dbra(0, top);
    // The display.
    asm.custom(reg::DIWSTRT, 0x2C81);
    asm.custom(reg::DIWSTOP, 0x2CC1);
    asm.custom(reg::DDFSTRT, 0x0038);
    asm.custom(reg::DDFSTOP, 0x00D0);
    asm.custom(reg::BPLCON0, 0x4200);
    asm.custom(reg::BPLCON1, 0);
    asm.custom(reg::BPLCON2, 0x0024);
    asm.custom(reg::BPL1MOD, 0);
    asm.custom(reg::BPL2MOD, 0);
    for colour in 0..32u16 {
        asm.custom(reg::COLOR00 + 2 * colour, (colour * 0x421) & 0xFFF);
    }
    asm.custom_l(reg::COP1LCH, LIST);
    asm.custom(reg::COPJMP1, 0);
    // Sound.
    asm.custom_l(reg::AUD0LCH, SAMPLE);
    asm.custom(reg::AUD0LEN, 16);
    asm.custom(reg::AUD0PER, 300);
    asm.custom(reg::AUD0VOL, 48);
    // DMA: bit-planes, Copper, blitter, sprites, audio 0.
    asm.custom(reg::DMACON, 0x83E1);
    asm.custom(reg::INTENA, 0x7FFF);
    asm.custom(reg::INTREQ, 0x7FFF);
    asm.custom(reg::INTENA, 0xC020);
    asm.put(move_to_sr_value(0x2000));
    asm.put(moveq(0, 3));
    let main = asm.here();
    asm.put(move_(
        Sz::W,
        Ea::AbsL(CUSTOM + u32::from(reg::VHPOSR)),
        Ea::D(0),
    ));
    asm.put(move_(
        Sz::W,
        Ea::D(0),
        Ea::AbsL(CUSTOM + u32::from(reg::COLOR00) + 2 * 31),
    ));
    asm.put(addq(Sz::L, 1, Ea::AbsL(SLOW + 0x10)));
    asm.put(move_(Sz::B, Ea::AbsL(CIAA), Ea::D(1)));
    asm.put(move_(
        Sz::W,
        Ea::AbsL(CUSTOM + u32::from(reg::JOY0DAT)),
        Ea::D(2),
    ));
    asm.put(add(Sz::W, Ea::D(2), 3));
    asm.put(add(Sz::W, Ea::D(1), 3));
    asm.put(move_(Sz::W, Ea::D(3), Ea::AbsL(0x100)));
    asm.put(jmp(Ea::AbsL(main)));
    // The vertical blank: acknowledge, count, and copy 64 rows of plane 1
    // into plane 2 with the blitter, shifted by the count.
    let handler = asm.here();
    asm.custom(reg::INTREQ, 0x0020);
    asm.put(addq(Sz::L, 1, Ea::AbsL(SLOW + 0x14)));
    asm.custom(reg::BLTCON0, 0x09F0);
    asm.custom(reg::BLTCON1, 0);
    asm.custom(reg::BLTAFWM, 0xFFFF);
    asm.custom(reg::BLTALWM, 0xFFFF);
    asm.custom_l(reg::BLTAPTH, PLANES);
    asm.custom_l(reg::BLTDPTH, PLANES + PLANE_BYTES);
    asm.custom(reg::BLTAMOD, 0);
    asm.custom(reg::BLTDMOD, 0);
    asm.custom(reg::BLTSIZE, 64 << 6 | 20);
    asm.put(rte());
    assert!(asm.end() < DATA);
    rom_image(CODE, &[(24 + 3, handler)], &[&asm, &data])
}

/// MOVE #value,SR.
fn move_to_sr_value(value: u16) -> Vec<u16> {
    crate::common::asm::move_to_sr(Ea::Imm(u32::from(value)))
}
