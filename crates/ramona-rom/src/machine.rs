//! Which Kickstart each machine preset needs.
//!
//! The data restates the table "Which ROM goes with which machine" of
//! `docs/rom-guide.md` and the machine presets MACH-1 to MACH-3 of
//! `docs/PRD.md`.

use crate::{KnownRom, Machine, find_by_id};

/// The folder of an Amiga Forever installation that holds the ROM files, as
/// `docs/rom-guide.md` gives it ("Where the files are in Amiga Forever").
pub const AMIGA_FOREVER_ROM_FOLDER: &str = "Amiga Files/Shared/rom";

/// The Kickstart images that one machine preset can use.
///
/// Every list holds identifiers of entries of the built-in table
/// ([`KnownRom::id`]), best choice first.
#[derive(Debug, PartialEq, Eq)]
pub struct MachineRoms {
    /// The machine preset.
    pub machine: Machine,
    /// The Kickstart version the machine uses by default, for example `1.3`.
    pub kickstart: &'static str,
    /// The images of the default Kickstart. Any one of them makes the machine
    /// ready.
    pub preferred: &'static [&'static str],
    /// Images that are accepted in place of the default Kickstart. Any one of
    /// them makes the machine ready as well.
    pub substitutes: &'static [&'static str],
    /// Images that can be chosen for single games (requirement ROM-10) but do
    /// not make the machine ready by themselves.
    pub optional: &'static [&'static str],
    /// The file to look for in Amiga Forever when the ROM is missing
    /// (requirement ROM-5). It is in [`AMIGA_FOREVER_ROM_FOLDER`].
    pub amiga_forever_file: &'static str,
}

static MACHINE_ROMS: [MachineRoms; 3] = [
    // Amiga 500: Kickstart 1.3 is required and is the default. Amiga Forever
    // has shipped two good 1.3 images and either is accepted; the original
    // image for the Amiga 500 comes first. Kickstart 1.2 is optional, for a
    // few early games that fail on 1.3.
    MachineRoms {
        machine: Machine::A500,
        kickstart: "1.3",
        preferred: &["kick-1.3-34.005-a500", "kick-1.3-34.005-a500-corrected"],
        substitutes: &[],
        optional: &["kick-1.2-33.180-a500"],
        amiga_forever_file: "amiga-os-130.rom",
    },
    // Amiga 500 Plus: Kickstart 2.04 is required.
    MachineRoms {
        machine: Machine::A500Plus,
        kickstart: "2.04",
        preferred: &["kick-2.04-37.175-a500plus"],
        substitutes: &[],
        optional: &[],
        amiga_forever_file: "amiga-os-204.rom",
    },
    // Amiga 1200: Kickstart 3.1 for the A1200 is required and is the default.
    // Kickstart 3.0 for the A1200 is accepted in place of 3.1.
    MachineRoms {
        machine: Machine::A1200,
        kickstart: "3.1",
        preferred: &["kick-3.1-40.068-a1200"],
        substitutes: &["kick-3.0-39.106-a1200"],
        optional: &[],
        amiga_forever_file: "amiga-os-310-a1200.rom",
    },
];

/// Says which Kickstart images `machine` can use.
pub fn machine_roms(machine: Machine) -> &'static MachineRoms {
    match machine {
        Machine::A500 => &MACHINE_ROMS[0],
        Machine::A500Plus => &MACHINE_ROMS[1],
        Machine::A1200 => &MACHINE_ROMS[2],
    }
}

/// How a Kickstart image stands with a machine preset.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RomRole {
    /// An image of the machine's default Kickstart.
    Preferred,
    /// Accepted in place of the default Kickstart.
    Substitute,
    /// Can be chosen for single games; does not make the machine ready.
    Optional,
}

impl MachineRoms {
    /// The identifiers of all images the machine accepts: the preferred ones,
    /// then the substitutes, then the optional ones.
    pub fn accepted(&self) -> impl Iterator<Item = &'static str> + use<> {
        self.preferred
            .iter()
            .chain(self.substitutes)
            .chain(self.optional)
            .copied()
    }

    /// The role of the image with the identifier `rom_id` for this machine,
    /// or `None` if the machine does not accept it.
    pub fn role_of(&self, rom_id: &str) -> Option<RomRole> {
        if self.preferred.contains(&rom_id) {
            Some(RomRole::Preferred)
        } else if self.substitutes.contains(&rom_id) {
            Some(RomRole::Substitute)
        } else if self.optional.contains(&rom_id) {
            Some(RomRole::Optional)
        } else {
            None
        }
    }

    /// Picks the Kickstart the machine starts with by default, given the
    /// identifiers of the images the user has imported: the best preferred
    /// image, or else the best substitute. `None` means the machine is not
    /// ready: an optional image alone is not enough.
    pub fn default_rom<S: AsRef<str>>(&self, imported_ids: &[S]) -> Option<&'static KnownRom> {
        self.preferred
            .iter()
            .chain(self.substitutes)
            .find(|wanted| imported_ids.iter().any(|have| have.as_ref() == **wanted))
            .and_then(|id| find_by_id(id))
    }

    /// Whether the machine can start with the imported images.
    pub fn is_ready<S: AsRef<str>>(&self, imported_ids: &[S]) -> bool {
        self.default_rom(imported_ids).is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::known_roms;

    #[test]
    fn every_machine_has_its_own_entry() {
        for machine in Machine::ALL {
            assert_eq!(machine_roms(machine).machine, machine);
        }
    }

    /// The lists name table entries, and the table's `machines` field says
    /// the same thing from the other side.
    #[test]
    fn lists_and_table_agree() {
        for machine in Machine::ALL {
            let needs = machine_roms(machine);
            assert!(!needs.preferred.is_empty());
            let accepted: Vec<&str> = needs.accepted().collect();
            for id in &accepted {
                let rom = find_by_id(id).unwrap_or_else(|| panic!("{id} is not in the table"));
                assert!(rom.serves(machine), "{id} does not list {machine:?}");
                assert!(needs.role_of(id).is_some());
            }
            for rom in known_roms() {
                assert_eq!(
                    rom.serves(machine),
                    accepted.contains(&rom.id),
                    "{} and {machine:?}",
                    rom.id
                );
            }
            // No identifier appears twice.
            let mut sorted = accepted.clone();
            sorted.sort_unstable();
            sorted.dedup();
            assert_eq!(sorted.len(), accepted.len());
        }
    }

    /// The preferred images are images of the default Kickstart version, and
    /// the file named for a missing ROM is the file of a preferred image.
    #[test]
    fn preferred_images_match_the_default_kickstart() {
        for machine in Machine::ALL {
            let needs = machine_roms(machine);
            for id in needs.preferred {
                let rom = find_by_id(id).expect("in the table");
                assert_eq!(rom.version, needs.kickstart);
                assert_eq!(rom.amiga_forever_file, Some(needs.amiga_forever_file));
            }
        }
    }

    /// The table "Which ROM goes with which machine" of the ROM guide.
    #[test]
    fn the_guide_table() {
        let a500 = machine_roms(Machine::A500);
        assert_eq!(a500.kickstart, "1.3");
        assert_eq!(a500.amiga_forever_file, "amiga-os-130.rom");
        assert_eq!(
            a500.role_of("kick-1.3-34.005-a500"),
            Some(RomRole::Preferred)
        );
        assert_eq!(
            a500.role_of("kick-1.3-34.005-a500-corrected"),
            Some(RomRole::Preferred)
        );
        assert_eq!(
            a500.role_of("kick-1.2-33.180-a500"),
            Some(RomRole::Optional)
        );
        assert_eq!(a500.role_of("kick-2.04-37.175-a500plus"), None);

        let plus = machine_roms(Machine::A500Plus);
        assert_eq!(plus.kickstart, "2.04");
        assert_eq!(plus.amiga_forever_file, "amiga-os-204.rom");
        assert_eq!(
            plus.accepted().collect::<Vec<_>>(),
            ["kick-2.04-37.175-a500plus"]
        );

        let a1200 = machine_roms(Machine::A1200);
        assert_eq!(a1200.kickstart, "3.1");
        assert_eq!(a1200.amiga_forever_file, "amiga-os-310-a1200.rom");
        assert_eq!(
            a1200.role_of("kick-3.1-40.068-a1200"),
            Some(RomRole::Preferred)
        );
        assert_eq!(
            a1200.role_of("kick-3.0-39.106-a1200"),
            Some(RomRole::Substitute)
        );
        assert_eq!(a1200.role_of("kick-3.1-40.068-a4000"), None);
    }

    #[test]
    fn default_rom_follows_the_order_of_preference() {
        let a500 = machine_roms(Machine::A500);
        let none: [&str; 0] = [];
        assert_eq!(a500.default_rom(&none), None);
        assert!(!a500.is_ready(&none));
        // Kickstart 1.2 alone does not make the Amiga 500 ready.
        assert!(!a500.is_ready(&["kick-1.2-33.180-a500"]));
        assert_eq!(
            a500.default_rom(&["kick-1.2-33.180-a500", "kick-1.3-34.005-a500-corrected"])
                .map(|rom| rom.id),
            Some("kick-1.3-34.005-a500-corrected")
        );
        assert_eq!(
            a500.default_rom(&[
                String::from("kick-1.3-34.005-a500-corrected"),
                String::from("kick-1.3-34.005-a500"),
            ])
            .map(|rom| rom.id),
            Some("kick-1.3-34.005-a500")
        );

        let a1200 = machine_roms(Machine::A1200);
        // Kickstart 3.0 is accepted in place of 3.1.
        assert_eq!(
            a1200
                .default_rom(&["kick-3.0-39.106-a1200"])
                .map(|rom| rom.id),
            Some("kick-3.0-39.106-a1200")
        );
        assert_eq!(
            a1200
                .default_rom(&["kick-3.0-39.106-a1200", "kick-3.1-40.068-a1200"])
                .map(|rom| rom.id),
            Some("kick-3.1-40.068-a1200")
        );
        // A ROM for another machine does not help.
        assert!(!a1200.is_ready(&["kick-3.1-40.068-a4000", "kick-1.3-34.005-a500"]));
    }
}
