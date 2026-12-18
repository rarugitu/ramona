//! Tests of the boot block and volume name readers, on made-up disks.

use crate::adf::{ADF_SIZE, Adf, SECTOR_SIZE};
use crate::amigados::{
    BOOT_BLOCK_SIZE, BootBlock, BootBlockKind, FileSystem, ROOT_BLOCK, disk_info, volume_name,
};
use crate::testutil::{blank_disk, dos_disk, fix_block_checksum, fix_boot_checksum, random_disk};

fn name_of(disk: &[u8]) -> Option<String> {
    volume_name(&Adf::new(disk).expect("standard size"))
}

fn root_of(disk: &mut [u8]) -> &mut [u8] {
    &mut disk[ROOT_BLOCK * SECTOR_SIZE..(ROOT_BLOCK + 1) * SECTOR_SIZE]
}

#[test]
fn an_amigados_disk() {
    let disk = dos_disk(0, b"TestDisk");
    let info = disk_info(&disk).expect("standard size");
    assert_eq!(info.boot.kind, BootBlockKind::Dos { flags: 0 });
    assert!(info.boot.checksum_valid);
    assert!(info.boot.is_bootable());
    assert_eq!(info.boot.file_system(), Some(FileSystem::Ofs));
    assert_eq!(info.volume_name.as_deref(), Some("TestDisk"));
}

#[test]
fn the_smallest_valid_boot_block() {
    // "DOS", a zero byte, and nothing else: the checksum has to be the
    // complement of the first longword.
    let mut disk = blank_disk();
    disk[..8].copy_from_slice(&[b'D', b'O', b'S', 0, 0xBB, 0xB0, 0xAC, 0xFF]);
    let boot = BootBlock::read(&disk).expect("long enough");
    assert_eq!(boot.kind, BootBlockKind::Dos { flags: 0 });
    assert!(boot.checksum_valid);
    assert!(boot.is_bootable());
}

#[test]
fn the_boot_checksum_wraps_its_carry_around() {
    // Two more longwords of all ones. Each addition overflows, and the
    // carry comes back in at the bottom, so the sum of the rest stays what
    // it was and the checksum of the smallest boot block is still right.
    // A sum that dropped the carries would want 0xBBB0AD01 here.
    let mut disk = blank_disk();
    disk[..8].copy_from_slice(&[b'D', b'O', b'S', 0, 0xBB, 0xB0, 0xAC, 0xFF]);
    disk[8..16].fill(0xFF);
    assert!(BootBlock::read(&disk).expect("long enough").checksum_valid);
    disk[4..8].copy_from_slice(&[0xBB, 0xB0, 0xAD, 0x01]);
    assert!(!BootBlock::read(&disk).expect("long enough").checksum_valid);
}

#[test]
fn the_checksum_covers_both_sectors() {
    let good = dos_disk(1, b"Disk");
    for position in [0, 3, 4, 7, 8, 12, 511, 512, 1_023] {
        let mut disk = good.clone();
        disk[position] ^= 0x01;
        let boot = BootBlock::read(&disk).expect("long enough");
        assert!(!boot.checksum_valid, "byte {position}");
        assert!(!boot.is_bootable());
    }
    // The third sector is not part of the boot block.
    let mut disk = good.clone();
    disk[BOOT_BLOCK_SIZE] ^= 0x01;
    assert!(BootBlock::read(&disk).expect("long enough").checksum_valid);
}

#[test]
fn file_system_variants() {
    let expected = [
        (0, FileSystem::Ofs, "OFS"),
        (1, FileSystem::Ffs, "FFS"),
        (2, FileSystem::OfsInternational, "OFS, international"),
        (3, FileSystem::FfsInternational, "FFS, international"),
        (4, FileSystem::OfsDirectoryCache, "OFS, directory cache"),
        (5, FileSystem::FfsDirectoryCache, "FFS, directory cache"),
        (6, FileSystem::OfsLongNames, "OFS, long names"),
        (7, FileSystem::FfsLongNames, "FFS, long names"),
    ];
    for (flags, file_system, name) in expected {
        let disk = dos_disk(flags, b"Volume");
        let info = disk_info(&disk).expect("standard size");
        assert_eq!(info.boot.kind, BootBlockKind::Dos { flags });
        assert_eq!(info.boot.file_system(), Some(file_system));
        assert_eq!(file_system.name(), name);
        assert_eq!(FileSystem::from_flags(flags), Some(file_system));
        // The volume name is read for the six variants that the manuals
        // describe, and not for the two later ones.
        let expected_name = (flags <= 5).then(|| "Volume".to_owned());
        assert_eq!(info.volume_name, expected_name, "DOS\\{flags}");
    }
    for flags in [8, 0x20, b'0', 0xFF] {
        let disk = dos_disk(flags, b"Volume");
        let info = disk_info(&disk).expect("standard size");
        assert_eq!(info.boot.kind, BootBlockKind::Dos { flags });
        assert_eq!(info.boot.file_system(), None);
        assert_eq!(info.volume_name, None);
        // The boot block itself is still one that Kickstart would start.
        assert!(info.boot.is_bootable());
        assert_eq!(FileSystem::from_flags(flags), None);
    }
}

#[test]
fn disks_that_are_not_amigados_disks() {
    let blank = blank_disk();
    let info = disk_info(&blank).expect("standard size");
    assert_eq!(info.boot.kind, BootBlockKind::Other);
    assert!(!info.boot.checksum_valid);
    assert!(!info.boot.is_bootable());
    assert_eq!(info.boot.file_system(), None);
    assert_eq!(info.volume_name, None);

    let random = random_disk(1);
    let info = disk_info(&random).expect("standard size");
    assert_eq!(info.boot.kind, BootBlockKind::Other);
    assert_eq!(info.volume_name, None);

    // A boot block of another type with a correct checksum is not bootable,
    // and a valid root block behind it is not read.
    let mut disk = dos_disk(0, b"Hidden");
    disk[..4].copy_from_slice(b"KICK");
    fix_boot_checksum(&mut disk);
    let info = disk_info(&disk).expect("standard size");
    assert_eq!(info.boot.kind, BootBlockKind::Other);
    assert!(info.boot.checksum_valid);
    assert!(!info.boot.is_bootable());
    assert_eq!(info.volume_name, None);

    // "DOS" has to be in capitals, at the very start.
    let mut disk = dos_disk(0, b"Hidden");
    disk[..3].copy_from_slice(b"dos");
    assert_eq!(
        disk_info(&disk).expect("standard size").boot.kind,
        BootBlockKind::Other
    );
}

#[test]
fn a_data_disk_has_a_name_without_being_bootable() {
    let mut disk = dos_disk(0, b"Save Disk");
    disk[100] = 0x55; // spoils the boot checksum
    let info = disk_info(&disk).expect("standard size");
    assert!(!info.boot.is_bootable());
    assert_eq!(info.volume_name.as_deref(), Some("Save Disk"));
}

#[test]
fn root_blocks_that_are_not_valid() {
    let good = dos_disk(0, b"Good");
    assert_eq!(name_of(&good).as_deref(), Some("Good"));

    // Wrong primary type.
    let mut disk = good.clone();
    root_of(&mut disk)[3] = 8;
    fix_block_checksum(root_of(&mut disk));
    assert_eq!(name_of(&disk), None);

    // Wrong secondary type: 2 is a directory, not the root.
    let mut disk = good.clone();
    root_of(&mut disk)[511] = 2;
    fix_block_checksum(root_of(&mut disk));
    assert_eq!(name_of(&disk), None);

    // Wrong checksum, by a change anywhere in the block.
    for position in [4, 20, 23, 24, 300, 433, 500] {
        let mut disk = good.clone();
        root_of(&mut disk)[position] ^= 0x01;
        assert_eq!(name_of(&disk), None, "byte {position}");
    }

    // No root block at all.
    let mut disk = good.clone();
    root_of(&mut disk).fill(0);
    assert_eq!(name_of(&disk), None);
}

#[test]
fn volume_name_lengths() {
    let longest = [b'n'; 30];
    assert_eq!(
        name_of(&dos_disk(0, &longest)).as_deref(),
        Some("n".repeat(30).as_str())
    );
    assert_eq!(name_of(&dos_disk(0, b"x")).as_deref(), Some("x"));
    assert_eq!(name_of(&dos_disk(0, b"")), None);
    for length in [31, 32, 79, 255] {
        let mut disk = dos_disk(0, &longest);
        root_of(&mut disk)[432] = length;
        fix_block_checksum(root_of(&mut disk));
        assert_eq!(name_of(&disk), None, "length {length}");
    }
}

#[test]
fn volume_name_characters() {
    // ISO 8859-1: E9 is e with an acute accent, FC is u with a diaeresis.
    assert_eq!(
        name_of(&dos_disk(3, b"D\xE9j\xE0 v\xFC")).as_deref(),
        Some("D\u{E9}j\u{E0} v\u{FC}")
    );
    assert_eq!(
        name_of(&dos_disk(0, b"With Space & Co.")).as_deref(),
        Some("With Space & Co.")
    );
    // Control characters are not passed on.
    assert_eq!(
        name_of(&dos_disk(0, b"a\x00b\x1Bc\x7Fd\x9Be")).as_deref(),
        Some("a\u{FFFD}b\u{FFFD}c\u{FFFD}d\u{FFFD}e")
    );
}

#[test]
fn images_of_other_sizes_are_not_looked_at() {
    let disk = dos_disk(0, b"Disk");
    assert!(disk_info(&disk[..ADF_SIZE - 1]).is_none());
    assert!(disk_info(&[]).is_none());
    let mut longer = disk.clone();
    longer.push(0);
    assert!(disk_info(&longer).is_none());

    // The boot block alone can be read from anything of two sectors or more.
    assert!(BootBlock::read(&disk[..BOOT_BLOCK_SIZE]).is_some());
    assert!(BootBlock::read(&disk[..BOOT_BLOCK_SIZE - 1]).is_none());
    assert!(BootBlock::read(&[]).is_none());
}
