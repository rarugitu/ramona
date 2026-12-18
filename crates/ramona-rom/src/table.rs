//! The built-in table of known Kickstart images.
//!
//! # Where the data comes from
//!
//! Every entry is taken from Cloanto's published list of Kickstart versions,
//! <https://cloanto.com/amiga/roms/>, and from the page of checksums that the
//! list links for each image, `https://cloanto.com/amiga/roms/getcrc/<crc>.html`.
//! Size, CRC-32 (the value those pages call "CRC-32 2", the zip variant) and
//! SHA-1 are copied from that page, whose address is noted next to each
//! entry. No other source was used, and no ROM image was needed.
//!
//! # Which images are listed
//!
//! 1. The images of `docs/rom-guide.md`, "Which ROM goes with which machine"
//!    (requirement ROM-6). These are the only entries with machines.
//! 2. Kickstarts for models that Ramona does not emulate, so that the app can
//!    say "ROM for another machine" instead of "Unrecognised ROM". An image is
//!    listed when the list has a page of checksums for it, its size is 256 KB
//!    or 512 KB, and it is either a release that the list marks as good or an
//!    image that the list says has shipped in Amiga Forever. The second group
//!    holds images whose status on the list is not "Good": a beta, two images
//!    of unknown status, and one modified image.
//!
//! Not listed, because the list has no SHA-1 for them: Cloanto's own "3.X"
//! ROMs and the Amiga 3000 boot ROM. Not listed on purpose: the 1998 image of
//! Kickstart 3.1 revision 40.071 for the Amiga 1200 (CRC-32 `BB0E2E3F`). It is
//! a ROM for a machine that Ramona does emulate, but the ROM guide does not
//! accept it, so neither "for another machine" nor a machine would be right.
//! It is reported as unrecognised, and whether to accept it is for the owner
//! to decide.
//!
//! Boot ROMs, extended ROMs and cartridges are not Kickstarts and are not
//! listed.

use crate::hex::sha1_from_hex;
use crate::{KnownRom, Machine, ROM_SIZE_256K, ROM_SIZE_512K};

/// The table. The images of the ROM guide come first.
pub(crate) static KNOWN_ROMS: [KnownRom; 29] = [
    // ---- The images of the ROM guide ----
    //
    // The names follow the guide: the list's "A2000" images are the general
    // versions for the 68000 models, which the guide assigns to the Amiga 500
    // and the Amiga 500 Plus. Amiga Forever's file names are from the guide.
    // Both Kickstart 1.3 images carry `amiga-os-130.rom`: the guide does not
    // know which of the two has that name in a current release.
    // List row: V. 1.2, 33.180, A2000, Release, Good.
    // Source: https://cloanto.com/amiga/roms/getcrc/a6ce1636.html
    KnownRom {
        id: "kick-1.2-33.180-a500",
        name: "Kickstart 1.2 (33.180) for Amiga 500",
        version: "1.2",
        revision: "33.180",
        size: ROM_SIZE_256K,
        crc32: 0xA6CE1636,
        sha1: sha1_from_hex("11f9e62cf299f72184835b7b2a70a16333fc0d88"),
        machines: &[Machine::A500],
        amiga_forever_file: Some("amiga-os-120.rom"),
    },
    // List row: V. 1.3, 34.005, A2000, Release, Good. The original image.
    // Source: https://cloanto.com/amiga/roms/getcrc/c4f0f55f.html
    KnownRom {
        id: "kick-1.3-34.005-a500",
        name: "Kickstart 1.3 (34.5) for Amiga 500",
        version: "1.3",
        revision: "34.005",
        size: ROM_SIZE_256K,
        crc32: 0xC4F0F55F,
        sha1: sha1_from_hex("891e9a547772fe0c6c19b610baf8bc4ea7fcb785"),
        machines: &[Machine::A500],
        amiga_forever_file: Some("amiga-os-130.rom"),
    },
    // List row: V. 1.3, 34.005, A3000 SK, Release, Good. The corrected image:
    // https://cloanto.com/amiga/roms/notes/e0f37258.html
    // Source: https://cloanto.com/amiga/roms/getcrc/e0f37258.html
    KnownRom {
        id: "kick-1.3-34.005-a500-corrected",
        name: "Kickstart 1.3 (34.5) for Amiga 500, corrected image",
        version: "1.3",
        revision: "34.005",
        size: ROM_SIZE_256K,
        crc32: 0xE0F37258,
        sha1: sha1_from_hex("c39bd9094d4e5f4e28c1411f3086950406062e87"),
        machines: &[Machine::A500],
        amiga_forever_file: Some("amiga-os-130.rom"),
    },
    // List row: V. 2.04, 37.175, A2000, Release, Good.
    // Source: https://cloanto.com/amiga/roms/getcrc/c3bdb240.html
    KnownRom {
        id: "kick-2.04-37.175-a500plus",
        name: "Kickstart 2.04 (37.175) for Amiga 500 Plus",
        version: "2.04",
        revision: "37.175",
        size: ROM_SIZE_512K,
        crc32: 0xC3BDB240,
        sha1: sha1_from_hex("c5839f5cb98a7a8947065c3ed2f14f5f42e334a1"),
        machines: &[Machine::A500Plus],
        amiga_forever_file: Some("amiga-os-204.rom"),
    },
    // List row: V. 3.0, 39.106, A1200, Release, Good.
    // Source: https://cloanto.com/amiga/roms/getcrc/6c9b07d2.html
    KnownRom {
        id: "kick-3.0-39.106-a1200",
        name: "Kickstart 3.0 (39.106) for Amiga 1200",
        version: "3.0",
        revision: "39.106",
        size: ROM_SIZE_512K,
        crc32: 0x6C9B07D2,
        sha1: sha1_from_hex("70033828182fffc7ed106e5373a8b89dda76faa5"),
        machines: &[Machine::A1200],
        amiga_forever_file: Some("amiga-os-300-a1200.rom"),
    },
    // List row: V. 3.1, 40.068, A1200, Release, Good.
    // Source: https://cloanto.com/amiga/roms/getcrc/1483a091.html
    KnownRom {
        id: "kick-3.1-40.068-a1200",
        name: "Kickstart 3.1 (40.68) for Amiga 1200",
        version: "3.1",
        revision: "40.068",
        size: ROM_SIZE_512K,
        crc32: 0x1483A091,
        sha1: sha1_from_hex("e21545723fe8374e91342617604f1b3d703094f1"),
        machines: &[Machine::A1200],
        amiga_forever_file: Some("amiga-os-310-a1200.rom"),
    },
    // ---- Kickstarts for machines that Ramona does not emulate ----

    // List row: V. 0.7, 27.003, A1000, Beta, status Unknown, in Amiga Forever.
    // Source: https://cloanto.com/amiga/roms/getcrc/428a9a4b.html
    KnownRom {
        id: "kick-0.7-27.003-a1000",
        name: "Kickstart 0.7 (27.3) beta for Amiga 1000",
        version: "0.7",
        revision: "27.003",
        size: ROM_SIZE_256K,
        crc32: 0x428A9A4B,
        sha1: sha1_from_hex("fa685ebb666c3d8b09afe1329b7e41b443312f69"),
        machines: &[],
        amiga_forever_file: None,
    },
    // List row: V. 1.0, 30.???, A1000, Release, Good. The list does not give
    // the full revision, so the revision is left empty.
    // Source: https://cloanto.com/amiga/roms/getcrc/299790ff.html
    KnownRom {
        id: "kick-1.0-a1000",
        name: "Kickstart 1.0 for Amiga 1000",
        version: "1.0",
        revision: "",
        size: ROM_SIZE_256K,
        crc32: 0x299790FF,
        sha1: sha1_from_hex("00c15406beb4b8ab1a16aa66c05860e1a7c1ad79"),
        machines: &[],
        amiga_forever_file: None,
    },
    // List row: V. 1.1 (NTSC), 31.034, A1000, Release, Good.
    // Source: https://cloanto.com/amiga/roms/getcrc/d060572a.html
    KnownRom {
        id: "kick-1.1-31.034-a1000-ntsc",
        name: "Kickstart 1.1 (31.34) NTSC for Amiga 1000",
        version: "1.1",
        revision: "31.034",
        size: ROM_SIZE_256K,
        crc32: 0xD060572A,
        sha1: sha1_from_hex("4192c505d130f446b2ada6bdc91dae730acafb4c"),
        machines: &[],
        amiga_forever_file: None,
    },
    // List row: V. 1.1 (PAL), 31.034, A1000, Release, Good.
    // Source: https://cloanto.com/amiga/roms/getcrc/ec86dae2.html
    KnownRom {
        id: "kick-1.1-31.034-a1000-pal",
        name: "Kickstart 1.1 (31.34) PAL for Amiga 1000",
        version: "1.1",
        revision: "31.034",
        size: ROM_SIZE_256K,
        crc32: 0xEC86DAE2,
        sha1: sha1_from_hex("16df8b5fd524c5a1c7584b2457ac15aff9e3ad6d"),
        machines: &[],
        amiga_forever_file: None,
    },
    // List row: V. 1.2, 33.166, A1000, Release, Good.
    // Source: https://cloanto.com/amiga/roms/getcrc/9ed783d0.html
    KnownRom {
        id: "kick-1.2-33.166-a1000",
        name: "Kickstart 1.2 (33.166) for Amiga 1000",
        version: "1.2",
        revision: "33.166",
        size: ROM_SIZE_256K,
        crc32: 0x9ED783D0,
        sha1: sha1_from_hex("6a7bfb5dbd6b8f179f03da84d8d9528267b6273b"),
        machines: &[],
        amiga_forever_file: None,
    },
    // List row: V. 2.02, 36.207, A3000 SK, Release, Good.
    // Source: https://cloanto.com/amiga/roms/getcrc/9a15519d.html
    KnownRom {
        id: "kick-2.02-36.207-a3000",
        name: "Kickstart 2.02 (36.207) for Amiga 3000",
        version: "2.02",
        revision: "36.207",
        size: ROM_SIZE_512K,
        crc32: 0x9A15519D,
        sha1: sha1_from_hex("f2cc0cc8bf9321df63456c439884c15cda0fe752"),
        machines: &[],
        amiga_forever_file: None,
    },
    // List row: V. 2.04, 37.175, A3000, Release, status Unknown, in Amiga Forever.
    // Source: https://cloanto.com/amiga/roms/getcrc/234a7233.html
    KnownRom {
        id: "kick-2.04-37.175-a3000",
        name: "Kickstart 2.04 (37.175) for Amiga 3000",
        version: "2.04",
        revision: "37.175",
        size: ROM_SIZE_512K,
        crc32: 0x234A7233,
        sha1: sha1_from_hex("d82ebb59afc53540ddf2d7187ecf239b7ea91590"),
        machines: &[],
        amiga_forever_file: None,
    },
    // List row: V. 2.05, 37.299, A600, Release, Good.
    // Source: https://cloanto.com/amiga/roms/getcrc/83028fb5.html
    KnownRom {
        id: "kick-2.05-37.299-a600",
        name: "Kickstart 2.05 (37.299) for Amiga 600",
        version: "2.05",
        revision: "37.299",
        size: ROM_SIZE_512K,
        crc32: 0x83028FB5,
        sha1: sha1_from_hex("87508de834dc7eb47359cede72d2e3c8a2e5d8db"),
        machines: &[],
        amiga_forever_file: None,
    },
    // List row: V. 2.05, 37.300, A600HD, Release, Good.
    // Source: https://cloanto.com/amiga/roms/getcrc/64466c2a.html
    KnownRom {
        id: "kick-2.05-37.300-a600hd",
        name: "Kickstart 2.05 (37.300) for Amiga 600HD",
        version: "2.05",
        revision: "37.300",
        size: ROM_SIZE_512K,
        crc32: 0x64466C2A,
        sha1: sha1_from_hex("f72d89148dac39c696e30b10859ebc859226637b"),
        machines: &[],
        amiga_forever_file: None,
    },
    // List row: V. 2.05, 37.350, A600HD, Release, Good.
    // Source: https://cloanto.com/amiga/roms/getcrc/43b0df7b.html
    KnownRom {
        id: "kick-2.05-37.350-a600hd",
        name: "Kickstart 2.05 (37.350) for Amiga 600HD",
        version: "2.05",
        revision: "37.350",
        size: ROM_SIZE_512K,
        crc32: 0x43B0DF7B,
        sha1: sha1_from_hex("02843c4253bbd29aba535b0aa3bd9a85034ecde4"),
        machines: &[],
        amiga_forever_file: None,
    },
    // List row: V. 3.0, 39.106, A4000, Release, Good.
    // Source: https://cloanto.com/amiga/roms/getcrc/9e6ac152.html
    KnownRom {
        id: "kick-3.0-39.106-a4000",
        name: "Kickstart 3.0 (39.106) for Amiga 4000",
        version: "3.0",
        revision: "39.106",
        size: ROM_SIZE_512K,
        crc32: 0x9E6AC152,
        sha1: sha1_from_hex("f0b4e9e29e12218c2d5bd7020e4e785297d91fd7"),
        machines: &[],
        amiga_forever_file: None,
    },
    // List row: V. 3.1, 40.060, CD32, Release, status Unknown, in Amiga Forever.
    // Source: https://cloanto.com/amiga/roms/getcrc/1e62d4a5.html
    KnownRom {
        id: "kick-3.1-40.060-cd32",
        name: "Kickstart 3.1 (40.60) for Amiga CD32",
        version: "3.1",
        revision: "40.060",
        size: ROM_SIZE_512K,
        crc32: 0x1E62D4A5,
        sha1: sha1_from_hex("3525be8887f79b5929e017b42380a79edfee542d"),
        machines: &[],
        amiga_forever_file: None,
    },
    // List row: V. 3.1, 40.063, A600, Release, Good. The list names the first
    // machine a ROM was made for; its page on machines says that the A600
    // ROMs also work in the A500, A500 Plus and A2000:
    // https://cloanto.com/amiga/roms/help/machine.html
    // Source: https://cloanto.com/amiga/roms/getcrc/fc24ae0d.html
    KnownRom {
        id: "kick-3.1-40.063-a600",
        name: "Kickstart 3.1 (40.63) for Amiga 500, 600 and 2000",
        version: "3.1",
        revision: "40.063",
        size: ROM_SIZE_512K,
        crc32: 0xFC24AE0D,
        sha1: sha1_from_hex("3b7f1493b27e212830f989f26ca76c02049f09ca"),
        machines: &[],
        amiga_forever_file: None,
    },
    // List row: V. 3.1, 40.068, A4000, Release, Good.
    // Source: https://cloanto.com/amiga/roms/getcrc/d6bae334.html
    KnownRom {
        id: "kick-3.1-40.068-a4000",
        name: "Kickstart 3.1 (40.68) for Amiga 4000",
        version: "3.1",
        revision: "40.068",
        size: ROM_SIZE_512K,
        crc32: 0xD6BAE334,
        sha1: sha1_from_hex("5fe04842d04a489720f0f4bb0e46948199406f49"),
        machines: &[],
        amiga_forever_file: None,
    },
    // List row: V. 3.1, 40.068, A4000, Release, status Hack, in Amiga Forever
    // (version 3.0). A changed copy of the image above, made for emulated
    // machines: https://cloanto.com/amiga/roms/notes/43b6dd22.html
    // Source: https://cloanto.com/amiga/roms/getcrc/43b6dd22.html
    KnownRom {
        id: "kick-3.1-40.068-a4000-modified",
        name: "Kickstart 3.1 (40.68) for Amiga 4000, modified image",
        version: "3.1",
        revision: "40.068",
        size: ROM_SIZE_512K,
        crc32: 0x43B6DD22,
        sha1: sha1_from_hex("c3c481160866e60d085e436a24db3617ff60b5f9"),
        machines: &[],
        amiga_forever_file: None,
    },
    // List row: V. 3.1, 40.068, A3000, Release, Good.
    // Source: https://cloanto.com/amiga/roms/getcrc/efb239cc.html
    KnownRom {
        id: "kick-3.1-40.068-a3000",
        name: "Kickstart 3.1 (40.68) for Amiga 3000",
        version: "3.1",
        revision: "40.068",
        size: ROM_SIZE_512K,
        crc32: 0xEFB239CC,
        sha1: sha1_from_hex("f8e210d72b4c4853e0c9b85d223ba20e3d1b36ee"),
        machines: &[],
        amiga_forever_file: None,
    },
    // List row: V. 3.1, 40.070, A4000T, Release, Good.
    // Source: https://cloanto.com/amiga/roms/getcrc/75932c3a.html
    KnownRom {
        id: "kick-3.1-40.070-a4000t",
        name: "Kickstart 3.1 (40.70) for Amiga 4000T",
        version: "3.1",
        revision: "40.070",
        size: ROM_SIZE_512K,
        crc32: 0x75932C3A,
        sha1: sha1_from_hex("b0ec8b84d6768321e01209f11e6248f2f5281a21"),
        machines: &[],
        amiga_forever_file: None,
    },
    // List row: V. 3.2 ("Walker" prototype), no revision, Walker, Beta, Good,
    // in Amiga Forever.
    // Source: https://cloanto.com/amiga/roms/getcrc/261339f8.html
    KnownRom {
        id: "kick-3.2-walker",
        name: "Kickstart 3.2 for the \"Walker\" prototype",
        version: "3.2",
        revision: "",
        size: ROM_SIZE_512K,
        crc32: 0x261339F8,
        sha1: sha1_from_hex("7a9095f1107966f90267dc4cb3c1972efb4b78a8"),
        machines: &[],
        amiga_forever_file: None,
    },
    // List row: V. 3.1 (Gateway), 40.071, A4000, Release, Good.
    // Source: https://cloanto.com/amiga/roms/getcrc/725c4cf7.html
    KnownRom {
        id: "kick-3.1-40.071-a4000",
        name: "Kickstart 3.1 (40.71) for Amiga 4000",
        version: "3.1",
        revision: "40.071",
        size: ROM_SIZE_512K,
        crc32: 0x725C4CF7,
        sha1: sha1_from_hex("ab4dbda81b6d118b9cd66aa17a7bd526c1230a6b"),
        machines: &[],
        amiga_forever_file: None,
    },
    // List row: V. 3.1 (Gateway), 40.071, A4000T, Release, Good.
    // Source: https://cloanto.com/amiga/roms/getcrc/6692fae4.html
    KnownRom {
        id: "kick-3.1-40.071-a4000t",
        name: "Kickstart 3.1 (40.71) for Amiga 4000T",
        version: "3.1",
        revision: "40.071",
        size: ROM_SIZE_512K,
        crc32: 0x6692FAE4,
        sha1: sha1_from_hex("a7625c0a6458e5f70d5d20c1f422ab56f362e15e"),
        machines: &[],
        amiga_forever_file: None,
    },
    // List row: V. 3.1 (Gateway), 40.071, A3000, Release, Good.
    // Source: https://cloanto.com/amiga/roms/getcrc/a82662a0.html
    KnownRom {
        id: "kick-3.1-40.071-a3000",
        name: "Kickstart 3.1 (40.71) for Amiga 3000",
        version: "3.1",
        revision: "40.071",
        size: ROM_SIZE_512K,
        crc32: 0xA82662A0,
        sha1: sha1_from_hex("a9bc4b6d48aa7905bb99e7d3504f8c84a3ff982d"),
        machines: &[],
        amiga_forever_file: None,
    },
    // List row: V. 3.1 (Gateway), 40.071, A600, Release, Good.
    // Source: https://cloanto.com/amiga/roms/getcrc/de57325c.html
    KnownRom {
        id: "kick-3.1-40.071-a600",
        name: "Kickstart 3.1 (40.71) for Amiga 600",
        version: "3.1",
        revision: "40.071",
        size: ROM_SIZE_512K,
        crc32: 0xDE57325C,
        sha1: sha1_from_hex("f94077eddff06ac2abc2f96c54544a9e174db4af"),
        machines: &[],
        amiga_forever_file: None,
    },
    // List row: V. 3.1 (Gateway), 40.071, A2000, Release, Good.
    // Source: https://cloanto.com/amiga/roms/getcrc/f7bd4f22.html
    KnownRom {
        id: "kick-3.1-40.071-a2000",
        name: "Kickstart 3.1 (40.71) for Amiga 2000",
        version: "3.1",
        revision: "40.071",
        size: ROM_SIZE_512K,
        crc32: 0xF7BD4F22,
        sha1: sha1_from_hex("fd3405dad913582735d2ade46f3bafe6c91e9b00"),
        machines: &[],
        amiga_forever_file: None,
    },
];
