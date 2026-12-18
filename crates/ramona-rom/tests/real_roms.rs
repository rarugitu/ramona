//! A look at real ROM files, for a machine that has them.
//!
//! No ROM is in this repository and none may be added, so the automated tests
//! work on made-up data. This test is for the owner's own machine: it reads
//! the files of a folder and prints what `ramona_rom::identify` says about
//! each. It is ignored by default, never fails because of what it finds, and
//! does nothing when the folder is not named.
//!
//! ```text
//! RAMONA_ROM_DIR="/path/to/Amiga Files/Shared/rom" \
//!     cargo test -p ramona-rom --test real_roms -- --ignored --nocapture
//! ```

use std::path::Path;

use ramona_rom::{Machine, RomKind, identify, machine_roms};

/// Files larger than this are named but not read: no ROM is that large.
const LARGEST_FILE_READ: u64 = 16 * 1024 * 1024;

#[test]
#[ignore = "reads real ROM files from the folder named by RAMONA_ROM_DIR"]
fn report_on_the_files_in_ramona_rom_dir() {
    let Some(dir) = std::env::var_os("RAMONA_ROM_DIR") else {
        println!("RAMONA_ROM_DIR is not set: nothing to examine.");
        return;
    };
    let dir = Path::new(&dir);
    let entries = match std::fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(error) => {
            println!("Cannot read {}: {error}", dir.display());
            return;
        }
    };
    let mut paths: Vec<_> = entries
        .filter_map(|entry| entry.ok())
        .map(|entry| entry.path())
        .filter(|path| path.is_file())
        .collect();
    paths.sort();

    let mut imported = Vec::new();
    for path in &paths {
        let name = path
            .file_name()
            .map(|name| name.to_string_lossy())
            .unwrap_or_default();
        let size = std::fs::metadata(path).map(|meta| meta.len()).unwrap_or(0);
        if size > LARGEST_FILE_READ {
            println!("{name}: {size} bytes, too large to be a ROM, not read");
            continue;
        }
        let data = match std::fs::read(path) {
            Ok(data) => data,
            Err(error) => {
                println!("{name}: cannot be read: {error}");
                continue;
            }
        };
        let info = identify(&data);
        println!(
            "{name}: {} [{} bytes, CRC-32 {}, SHA-1 {}]",
            info.summary(),
            info.size,
            info.crc32_hex(),
            info.sha1_hex()
        );
        if let Some(fault) = info.fault {
            println!("    {}", fault.describe());
        }
        if let RomKind::Known(rom) = info.kind {
            imported.push(rom.id);
        }
    }

    println!();
    for machine in Machine::ALL {
        let needs = machine_roms(machine);
        match needs.default_rom(&imported) {
            Some(rom) => println!("{}: ready with {}", machine.name(), rom.name),
            None => println!(
                "{}: needs Kickstart {} ({})",
                machine.name(),
                needs.kickstart,
                needs.amiga_forever_file
            ),
        }
    }
}
