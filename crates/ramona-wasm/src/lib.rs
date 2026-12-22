//! The WebAssembly face of Ramona: plain exported functions that the web shell
//! calls. There is no generated binding layer; the shell's own loader in
//! `web/` speaks this interface directly.
//!
//! # The interface
//!
//! The module imports nothing and exports its memory plus these functions:
//!
//! | Export | Meaning |
//! |---|---|
//! | `ramona_init()` | Call once after instantiation. Installs the panic hook. |
//! | `ramona_alloc(len) -> ptr` | A buffer of `len` bytes for the caller to fill. `0` if memory ran out. |
//! | `ramona_free(ptr, len)` | Gives back a buffer from `ramona_alloc` or from a packed result. |
//! | `ramona_version() -> packed` | The version of the core, as UTF-8 text. |
//! | `ramona_identify_rom(ptr, len) -> packed` | Examines the `len` bytes at `ptr`; a JSON document. |
//! | `ramona_known_roms() -> packed` | The built-in table of Kickstart images; a JSON document. |
//! | `ramona_machines() -> packed` | The machine presets, the Kickstarts they use and what can be chosen about them; a JSON document. |
//! | `ramona_key_map() -> packed` | The Amiga keys and the host keys that act as them; a JSON document. |
//! | `ramona_last_panic() -> packed` | The message of the panic that stopped this instance, or empty. |
//!
//! A *packed* result is a 64-bit integer: the address of a UTF-8 buffer in
//! the upper 32 bits and its length in bytes in the lower 32 bits. The caller
//! owns the buffer and returns it with `ramona_free(ptr, len)`. The one
//! exception is `ramona_last_panic`, whose buffer stays with the module.
//!
//! # The machine
//!
//! An instance holds one [`session::Session`]: at most one machine, and the
//! disks in its drives. A text or a file goes in as an address and a length
//! of a buffer that stays with the caller.
//!
//! | Export | Meaning |
//! |---|---|
//! | `ramona_machine_start(preset_ptr, preset_len, rom_ptr, rom_len, audio_rate, drives, chip_memory, slow_memory, video) -> packed` | Builds the machine of a preset (`a500` or `a500plus`) on a ROM image, with the memory (in bytes) and the television standard (0 PAL, 1 NTSC) asked for, each the preset's own if the number is the largest there is, and turns it on; a JSON document with its facts or the error. |
//! | `ramona_machine_stop()` | Turns the machine off. Disks stay in their drives. |
//! | `ramona_machine_run_frame() -> i32` | Runs to the start of the next field: 1 a field ended, 0 none did, -1 the machine is off. |
//! | `ramona_machine_frame() -> lent` | The last completed field: 736 by 284 pixels of four bytes, red, green, blue, alpha. |
//! | `ramona_machine_audio() -> lent` | The samples made since the last clear: address and count of signed 16-bit values, interleaved left, right. |
//! | `ramona_machine_audio_clear()` | Empties the sample buffer. |
//! | `ramona_machine_status() -> lent` | The status block: lights, counters and drives in 56 bytes (layout in [`session`]). |
//! | `ramona_machine_fast_loading(on) -> u32` | Switches fast loading on or off. Set it after every start and after every load of a state. |
//! | `ramona_machine_may_run_unthrottled() -> u32` | 1 if the next field may be run at once: fast loading is on and the machine is loading. Ask after every field. |
//! | `ramona_machine_reset() -> u32` | Pulls the reset line. |
//! | `ramona_machine_power_cycle() -> u32` | Off and on again; disks stay in. |
//! | `ramona_machine_joystick(port, bits) -> u32` | Joystick switches: bit 0 up, 1 down, 2 left, 3 right, 4 fire, 5 the second fire button. |
//! | `ramona_machine_mouse_move(port, dx, dy) -> u32` | Mouse movement in counts, at most 127 per call and axis. |
//! | `ramona_machine_mouse_buttons(port, bits) -> u32` | Mouse buttons: bit 0 left, 1 right, 2 middle. |
//! | `ramona_machine_key(raw, down) -> u32` | A key by its raw key code. |
//! | `ramona_machine_key_code(ptr, len, down) -> i32` | A key by the `code` of a browser's keyboard event; the raw key code, or -1. |
//! | `ramona_disk_insert(drive, name_ptr, name_len, data_ptr, data_len, write_protected) -> packed` | Reads an ADF, ADZ or ZIP file and puts its first disk image into a drive; a JSON document about what went in and what was left out. |
//! | `ramona_disk_eject(drive) -> u32` | Takes the disk out. |
//! | `ramona_disk_write_protect(drive, protected) -> u32` | Moves the write-protect tab. |
//! | `ramona_disk_export(drive) -> packed` | Makes a standard image of the disk as it is now; a JSON document about it. |
//! | `ramona_disk_export_data() -> lent` | The image of the last export. |
//! | `ramona_disk_export_release()` | Frees that image. |
//! | `ramona_disk_format(name_ptr, name_len, seconds) -> packed` | Makes the image of an empty, formatted disk with a name, for a game to save on; `seconds` (64 bits) is the local time counted from 1970. A JSON document. No drive is touched. |
//! | `ramona_disk_format_data() -> lent` | That image. |
//! | `ramona_disk_format_release()` | Frees it. |
//! | `ramona_disk_inspect(name_ptr, name_len, data_ptr, data_len) -> packed` | Reads an ADF, ADZ or ZIP file for the game library; a JSON document about the disk images in it, with their volume names, and about what was left out. No drive is touched. |
//! | `ramona_disk_inspect_image(index) -> lent` | The plain image number `index` of the last inspection. |
//! | `ramona_disk_inspect_picture() -> u64` | The picture of the RP9 package among them, lent; empty without one. |
//! | `ramona_disk_inspect_release()` | Frees those images. |
//! | `ramona_disk_insert_image(drive, name_ptr, name_len, image_ptr, image_len, changes_ptr, changes_len, write_protected) -> packed` | Puts a plain image into a drive with the changes stored for it (a block of [`changes`]); the JSON document of `ramona_disk_insert`. |
//! | `ramona_disk_changes(drive) -> lent` | The tracks written since the last call, as a block of [`changes`]; they count as saved from then on. |
//! | `ramona_disk_changes_release()` | Frees that block. |
//! | `ramona_disk_all_changes(drive) -> lent` | Every track that differs from the disk's image, as a block of [`changes`]: what the host asks for after a state was loaded. Nothing counts as written afterwards. |
//! | `ramona_state_save() -> packed` | Writes the state of the running machine; a JSON document with its size and what it needs. |
//! | `ramona_state_data() -> lent` | The state of the last save. |
//! | `ramona_state_release()` | Frees that state. |
//! | `ramona_state_inspect(ptr, len) -> packed` | Says what a state is of and which ROM and disk images it needs, without loading it; a JSON document. Needs no machine. |
//! | `ramona_state_offer_disk(drive, name_ptr, name_len, image_ptr, image_len, write_protected) -> u32` | Offers the imported disk image of one drive for the next load. |
//! | `ramona_state_load(state_ptr, state_len, rom_ptr, rom_len, audio_rate) -> packed` | Loads a state: into the machine that is on (`rom_len` 0), or into a machine built for it on the ROM; a JSON document with the machine and its disks, or with the reason why nothing was loaded. |
//!
//! A *lent* result is packed like a text, but the memory stays with the
//! module: the caller copies what it needs before its next call and frees
//! nothing. Nothing is copied inside the module for it. The functions that
//! return `u32` answer 1 for "done" and 0 for "there is no such thing": no
//! machine, no such port or drive, no such key.
//!
//! # Failures
//!
//! The release profile aborts on panic, which WebAssembly turns into a trap:
//! the call throws in the host. The instance must not be used again after
//! that, except to read `ramona_last_panic`. The loader in `web/` then makes a
//! fresh instance, so a failure in here cannot damage the shell.
//!
//! # Layout
//!
//! All logic is in safe functions that are tested natively: [`json`] writes
//! JSON, [`report`] describes ROMs, [`session`] holds the machine and its
//! disks, [`session::saved`] saves and loads its state, [`changes`] is the
//! form in which changed tracks cross the boundary, [`buffer`] hands out
//! memory. The exported functions themselves are in the private module
//! `abi`, which only exists in WebAssembly builds and contains nothing but
//! the boundary.

pub mod buffer;
pub mod changes;
pub mod json;
pub mod report;
pub mod session;

#[cfg(target_arch = "wasm32")]
mod abi;

/// The version of the core, taken from the workspace version.
pub fn version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

#[cfg(test)]
mod tests {
    #[test]
    fn version_is_the_package_version() {
        assert_eq!(super::version(), env!("CARGO_PKG_VERSION"));
        assert!(!super::version().is_empty());
    }
}
