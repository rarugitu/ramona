//! The exported functions: the only place where the host's raw addresses
//! meet the core. See the crate documentation for the interface.
//!
//! This module is compiled for WebAssembly only. Addresses are 32 bits wide
//! there, which is what the packed results rely on.

use std::sync::Mutex;

use crate::session::{self, Session, saved};
use crate::{buffer, report};

// The packed results below put an address and a length into 32 bits each.
const _: () = assert!(usize::BITS == 32);

/// The message of the panic that stopped this instance. Empty until then.
static LAST_PANIC: Mutex<String> = Mutex::new(String::new());

/// The one session of this instance: the machine and its disks. It is made
/// by the first call that needs it.
static SESSION: Mutex<Option<Box<Session>>> = Mutex::new(None);

/// Runs `work` on the session.
///
/// # Panics
///
/// If the session is in use, which cannot happen: the module has one thread,
/// and no call into it is made from inside another one.
fn with_session<R>(work: impl FnOnce(&mut Session) -> R) -> R {
    let mut guard = SESSION.try_lock().expect("the session is in use");
    work(guard.get_or_insert_with(|| Box::new(Session::new())))
}

/// The bytes the host passed as an address and a length.
///
/// A null `ptr` is accepted only together with a length of zero; anything
/// else is a mistake in the host and stops the instance with a panic that
/// names `what`.
///
/// # Safety
///
/// Unless `len` is zero, `ptr` must be the address of `len` readable bytes
/// that stay unchanged for as long as the result is used: in practice a
/// buffer from `ramona_alloc(len)` that the host has filled and does not
/// free or write to before the exported function returns.
unsafe fn host_bytes<'a>(ptr: *const u8, len: usize, what: &str) -> &'a [u8] {
    if len == 0 {
        return &[];
    }
    assert!(
        !ptr.is_null(),
        "{what}: null address with a length of {len}"
    );
    // SAFETY: `ptr` is not null, and by the caller's contract it is the
    // address of `len` initialised bytes that nothing changes while the
    // slice is in use. Bytes have no alignment requirement. A buffer from
    // `ramona_alloc` is a single allocation, so its length fits `isize`.
    unsafe { std::slice::from_raw_parts(ptr, len) }
}

/// Like [`host_bytes`], for a text. Bytes that are not UTF-8 are replaced
/// by the replacement character: a file name is shown to the user, and
/// nothing else is done with it.
///
/// # Safety
///
/// As for [`host_bytes`].
unsafe fn host_text(ptr: *const u8, len: usize, what: &str) -> String {
    // SAFETY: the caller's contract is the contract of `host_bytes`.
    String::from_utf8_lossy(unsafe { host_bytes(ptr, len, what) }).into_owned()
}

/// Address and length of memory that stays with the module, as a packed
/// result. The host copies what it needs before its next call.
fn lend<T>(slice: &[T]) -> u64 {
    // Lossless: addresses and lengths are 32 bits wide (asserted above).
    buffer::pack(slice.as_ptr() as usize as u32, slice.len() as u32)
}

/// Gives a text to the host as a packed result. The host owns the buffer
/// from here on and returns it with `ramona_free`.
fn give(text: String) -> u64 {
    let (ptr, len) = buffer::into_raw(text.into_bytes());
    // Lossless: addresses and lengths are 32 bits wide (asserted above).
    buffer::pack(ptr as usize as u32, len as u32)
}

/// Prepares the instance. The host calls this once, right after
/// instantiation, before anything else.
///
/// It installs a panic hook that keeps the panic message, so that the host
/// can show it after the trap that follows.
// SAFETY: no other symbol in the module has this name; every export of this
// crate starts with `ramona_`.
#[unsafe(no_mangle)]
pub extern "C" fn ramona_init() {
    std::panic::set_hook(Box::new(|info| {
        if let Ok(mut message) = LAST_PANIC.try_lock() {
            *message = info.to_string();
        }
    }));
}

/// A buffer of `len` bytes for the host to fill, or null if there is no
/// memory for it.
// SAFETY: the symbol name is unique, as for `ramona_init`.
#[unsafe(no_mangle)]
pub extern "C" fn ramona_alloc(len: usize) -> *mut u8 {
    buffer::allocate(len)
}

/// Takes back a buffer from `ramona_alloc` or from a packed result.
///
/// # Safety
///
/// `ptr` and `len` must be the address and length of such a buffer, exactly
/// as the host received them, and the host must give each buffer back only
/// once and not touch it afterwards.
// SAFETY: the symbol name is unique, as for `ramona_init`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ramona_free(ptr: *mut u8, len: usize) {
    // SAFETY: the caller's contract is the contract of `buffer::release`.
    unsafe { buffer::release(ptr, len) }
}

/// The version of the core, as a packed UTF-8 text.
// SAFETY: the symbol name is unique, as for `ramona_init`.
#[unsafe(no_mangle)]
pub extern "C" fn ramona_version() -> u64 {
    give(crate::version().to_owned())
}

/// Examines the `len` bytes at `ptr` and returns a packed JSON document that
/// says what they are. The input buffer stays with the host.
///
/// A null `ptr` is accepted only together with a length of zero; anything
/// else is a mistake in the host and stops the instance with a panic.
///
/// # Safety
///
/// Unless `len` is zero, `ptr` must be the address of `len` readable bytes
/// that stay unchanged for the duration of the call: in practice a buffer
/// from `ramona_alloc(len)` that the host has filled.
// SAFETY: the symbol name is unique, as for `ramona_init`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ramona_identify_rom(ptr: *const u8, len: usize) -> u64 {
    // SAFETY: the caller's contract is the contract of `host_bytes`.
    let data = unsafe { host_bytes(ptr, len, "ramona_identify_rom") };
    give(report::identify_json(data))
}

/// The built-in table of known Kickstart images, as a packed JSON document.
// SAFETY: the symbol name is unique, as for `ramona_init`.
#[unsafe(no_mangle)]
pub extern "C" fn ramona_known_roms() -> u64 {
    give(report::known_roms_json())
}

/// The machine presets and the Kickstarts they use, as a packed JSON
/// document.
// SAFETY: the symbol name is unique, as for `ramona_init`.
#[unsafe(no_mangle)]
pub extern "C" fn ramona_machines() -> u64 {
    give(report::machines_json())
}

/// The message of the panic that stopped this instance, as a packed UTF-8
/// text, or an empty text if there was none.
///
/// Unlike every other packed result, this buffer stays with the module: the
/// host copies the text and must not free it. This is the one call that is
/// still allowed after a trap.
// SAFETY: the symbol name is unique, as for `ramona_init`.
#[unsafe(no_mangle)]
pub extern "C" fn ramona_last_panic() -> u64 {
    match LAST_PANIC.try_lock() {
        // Lossless: addresses and lengths are 32 bits wide (asserted above).
        Ok(message) => buffer::pack(message.as_ptr() as usize as u32, message.len() as u32),
        Err(_) => 0,
    }
}

/// The keys of the Amiga keyboard and the host keys that act as them, as a
/// packed JSON document (see `session::key_map_json`).
// SAFETY: the symbol name is unique, as for `ramona_init`.
#[unsafe(no_mangle)]
pub extern "C" fn ramona_key_map() -> u64 {
    give(session::key_map_json())
}

// ---------------------------------------------------------------------------
// The machine
//
// One machine at a time. The frame buffer, the audio samples, the status
// block and an exported disk image are lent to the host: it gets their
// address and length and copies them out before its next call into the
// module, which may move or change them.
// ---------------------------------------------------------------------------

/// Builds the machine of a preset and turns it on. The preset is named by
/// the UTF-8 text at `preset_ptr` (`a500` or `a500plus`), the ROM image is the `rom_len`
/// bytes at `rom_ptr`; both buffers stay with the host. `audio_rate` is in
/// samples per second and `drives` is the number of floppy drives, 1 to 4.
/// `chip_memory` and `slow_memory` are sizes in bytes, `video` is 0 for PAL
/// and 1 for NTSC; the largest number (`session::PRESET_DEFAULT`) leaves any
/// of the three as the preset has it. `ramona_machines` lists the choices. A
/// machine that is on is turned off first; disks stay in their drives.
///
/// Returns a packed JSON document: the facts of the machine, or the error
/// (see `session::start_json`).
///
/// # Safety
///
/// Each pair of address and length must describe readable bytes that stay
/// unchanged for the duration of the call, or have a length of zero: in
/// practice buffers from `ramona_alloc` that the host has filled.
// SAFETY: the symbol name is unique, as for `ramona_init`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ramona_machine_start(
    preset_ptr: *const u8,
    preset_len: usize,
    rom_ptr: *const u8,
    rom_len: usize,
    audio_rate: u32,
    drives: u32,
    chip_memory: u32,
    slow_memory: u32,
    video: u32,
) -> u64 {
    // SAFETY: the caller's contract is the contract of `host_text`.
    let preset = unsafe { host_text(preset_ptr, preset_len, "ramona_machine_start: preset") };
    // SAFETY: the caller's contract is the contract of `host_bytes`. The
    // bytes are copied here, before anything else happens.
    let rom = unsafe { host_bytes(rom_ptr, rom_len, "ramona_machine_start: ROM") }.to_vec();
    let result =
        session::MachineChoice::from_numbers(chip_memory, slow_memory, video).and_then(|choice| {
            with_session(|session| {
                session.start_with(&preset, rom, audio_rate, drives as usize, choice)
            })
        });
    give(session::start_json(&preset, &result))
}

/// Turns the machine off. The disks stay in their drives.
// SAFETY: the symbol name is unique, as for `ramona_init`.
#[unsafe(no_mangle)]
pub extern "C" fn ramona_machine_stop() {
    with_session(Session::power_off);
}

/// Runs the machine to the start of the next field. Returns 1 if a field
/// ended, 0 if none did within the limit of `Machine::run_frame`, and -1 if
/// the machine is off.
// SAFETY: the symbol name is unique, as for `ramona_init`.
#[unsafe(no_mangle)]
pub extern "C" fn ramona_machine_run_frame() -> i32 {
    match with_session(Session::run_frame) {
        Some(true) => 1,
        Some(false) => 0,
        None => -1,
    }
}

/// The last completed field, lent as a packed address and length in bytes:
/// rows of pixels of four bytes, red, green, blue, alpha. The length is 0
/// while the machine is off. Valid until the next call that runs or changes
/// the machine.
// SAFETY: the symbol name is unique, as for `ramona_init`.
#[unsafe(no_mangle)]
pub extern "C" fn ramona_machine_frame() -> u64 {
    with_session(|session| lend(session.frame()))
}

/// The audio samples made since `ramona_machine_audio_clear`, lent as a
/// packed address and a count of 16-bit values: signed, interleaved left,
/// right. Valid until the next call that runs or changes the machine.
// SAFETY: the symbol name is unique, as for `ramona_init`.
#[unsafe(no_mangle)]
pub extern "C" fn ramona_machine_audio() -> u64 {
    with_session(|session| lend(session.audio()))
}

/// Empties the buffer of audio samples, after the host has copied them.
// SAFETY: the symbol name is unique, as for `ramona_init`.
#[unsafe(no_mangle)]
pub extern "C" fn ramona_machine_audio_clear() {
    with_session(Session::clear_audio);
}

/// Switches fast loading on (`on` not 0) or off (requirement DISK-5). A
/// machine that is built starts with it off, and a loaded state brings its
/// own setting, so the host sets it after either. Returns 1, or 0 if the
/// machine is off.
// SAFETY: the symbol name is unique, as for `ramona_init`.
#[unsafe(no_mangle)]
pub extern "C" fn ramona_machine_fast_loading(on: u32) -> u32 {
    u32::from(with_session(|session| session.set_fast_loading(on != 0)))
}

/// Whether the host may run the next field at once instead of waiting for
/// its time: 1 if fast loading is on and the machine is loading, otherwise
/// 0. The answer holds for one field: the host asks again after each.
// SAFETY: the symbol name is unique, as for `ramona_init`.
#[unsafe(no_mangle)]
pub extern "C" fn ramona_machine_may_run_unthrottled() -> u32 {
    u32::from(with_session(|session| session.may_run_unthrottled()))
}

/// Brings the status block up to date and lends it as a packed address and
/// length. Its layout is in the documentation of `session`. Valid until the
/// next call of this function.
// SAFETY: the symbol name is unique, as for `ramona_init`.
#[unsafe(no_mangle)]
pub extern "C" fn ramona_machine_status() -> u64 {
    with_session(|session| lend(session.status().as_slice()))
}

/// Says what time it is, for the machine's battery-backed clock: `seconds`
/// since the beginning of 1970 as the host's own clock shows them, in local
/// time. The host says so after it has built a machine, turned it off and on
/// or loaded a state, and when a pause ends. Returns 1, or 0 if the machine
/// is off or has no such clock.
// SAFETY: the symbol name is unique, as for `ramona_init`.
#[unsafe(no_mangle)]
pub extern "C" fn ramona_machine_host_time(seconds: u32) -> u32 {
    u32::from(with_session(|session| {
        session.set_host_time(u64::from(seconds))
    }))
}

/// Pulls the reset line. Returns 1, or 0 if the machine is off.
// SAFETY: the symbol name is unique, as for `ramona_init`.
#[unsafe(no_mangle)]
pub extern "C" fn ramona_machine_reset() -> u32 {
    u32::from(with_session(Session::reset))
}

/// Turns the machine off and on again; the disks stay in. Returns 1, or 0
/// if the machine is off.
// SAFETY: the symbol name is unique, as for `ramona_init`.
#[unsafe(no_mangle)]
pub extern "C" fn ramona_machine_power_cycle() -> u32 {
    u32::from(with_session(Session::power_cycle))
}

/// Sets the switches of a joystick in controller port `port` (0 or 1):
/// bit 0 up, bit 1 down, bit 2 left, bit 3 right, bit 4 fire, bit 5 the
/// second fire button. Returns 1, or 0 if the machine is off or there is no
/// such port.
// SAFETY: the symbol name is unique, as for `ramona_init`.
#[unsafe(no_mangle)]
pub extern "C" fn ramona_machine_joystick(port: u32, bits: u32) -> u32 {
    u32::from(with_session(|session| {
        session.set_joystick(port as usize, bits)
    }))
}

/// Moves a mouse in controller port `port` by `dx` counts to the right and
/// `dy` counts towards the user; more than 127 counts are cut to 127.
/// Returns 1, or 0 if the machine is off or there is no such port.
// SAFETY: the symbol name is unique, as for `ramona_init`.
#[unsafe(no_mangle)]
pub extern "C" fn ramona_machine_mouse_move(port: u32, dx: i32, dy: i32) -> u32 {
    u32::from(with_session(|session| session.move_mouse(port as usize, dx, dy)).is_some())
}

/// Sets the buttons of a mouse in controller port `port`: bit 0 left, bit 1
/// right, bit 2 middle. Returns 1, or 0 if the machine is off or there is
/// no such port.
// SAFETY: the symbol name is unique, as for `ramona_init`.
#[unsafe(no_mangle)]
pub extern "C" fn ramona_machine_mouse_buttons(port: u32, bits: u32) -> u32 {
    u32::from(with_session(|session| {
        session.set_mouse_buttons(port as usize, bits)
    }))
}

/// A key goes down (`down` not 0) or up, by its raw key code. Returns 1,
/// or 0 if the machine is off or there is no key with that code.
// SAFETY: the symbol name is unique, as for `ramona_init`.
#[unsafe(no_mangle)]
pub extern "C" fn ramona_machine_key(raw: u32, down: u32) -> u32 {
    u32::from(with_session(|session| session.key(raw, down != 0)))
}

/// A key goes down (`down` not 0) or up, by the `code` of a browser's
/// keyboard event: the UTF-8 text at `ptr`, which stays with the host.
/// Returns the raw key code it stands for, or -1 if the machine is off or
/// no Amiga key belongs to that code.
///
/// # Safety
///
/// Unless `len` is zero, `ptr` must be the address of `len` readable bytes
/// that stay unchanged for the duration of the call.
// SAFETY: the symbol name is unique, as for `ramona_init`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ramona_machine_key_code(ptr: *const u8, len: usize, down: u32) -> i32 {
    // SAFETY: the caller's contract is the contract of `host_text`.
    let code = unsafe { host_text(ptr, len, "ramona_machine_key_code") };
    match with_session(|session| session.key_by_code(&code, down != 0)) {
        Some(raw) => i32::from(raw),
        None => -1,
    }
}

/// Reads the file of `data_len` bytes at `data_ptr`, named by the UTF-8
/// text at `name_ptr`, and puts the first disk image in it into drive
/// `drive` (0 is DF0), with its write-protect tab open if `write_protected`
/// is not 0. Both buffers stay with the host. This works while the machine
/// is off as well: the disk then waits in the drive.
///
/// Returns a packed JSON document that says what went in and what was left
/// out (see `session::insert_json`).
///
/// # Safety
///
/// Each pair of address and length must describe readable bytes that stay
/// unchanged for the duration of the call, or have a length of zero.
// SAFETY: the symbol name is unique, as for `ramona_init`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ramona_disk_insert(
    drive: u32,
    name_ptr: *const u8,
    name_len: usize,
    data_ptr: *const u8,
    data_len: usize,
    write_protected: u32,
) -> u64 {
    // SAFETY: the caller's contract is the contract of `host_text`.
    let name = unsafe { host_text(name_ptr, name_len, "ramona_disk_insert: name") };
    // SAFETY: the caller's contract is the contract of `host_bytes`; the
    // slice is not used after this function returns.
    let data = unsafe { host_bytes(data_ptr, data_len, "ramona_disk_insert: data") };
    let outcome = with_session(|session| {
        session.insert_disk(drive as usize, &name, data, write_protected != 0)
    });
    give(session::insert_json(&outcome))
}

/// Takes the disk out of drive `drive`; what was written to it and not
/// exported is gone. Returns 1, or 0 if the drive was empty.
// SAFETY: the symbol name is unique, as for `ramona_init`.
#[unsafe(no_mangle)]
pub extern "C" fn ramona_disk_eject(drive: u32) -> u32 {
    u32::from(with_session(|session| session.eject_disk(drive as usize)))
}

/// Opens (`protected` not 0) or closes the write-protect tab of the disk in
/// drive `drive`. Returns 1, or 0 if the drive is empty.
// SAFETY: the symbol name is unique, as for `ramona_init`.
#[unsafe(no_mangle)]
pub extern "C" fn ramona_disk_write_protect(drive: u32, protected: u32) -> u32 {
    u32::from(with_session(|session| {
        session.set_write_protected(drive as usize, protected != 0)
    }))
}

/// Makes a standard disk image of the disk in drive `drive` as it is now,
/// and returns a packed JSON document about it (see `session::export_json`).
/// The image itself is fetched with `ramona_disk_export_data`.
// SAFETY: the symbol name is unique, as for `ramona_init`.
#[unsafe(no_mangle)]
pub extern "C" fn ramona_disk_export(drive: u32) -> u64 {
    let report = with_session(|session| session.export_disk(drive as usize));
    give(session::export_json(report.as_ref()))
}

/// The image of the last `ramona_disk_export`, lent as a packed address and
/// length in bytes. Valid until the next export or
/// `ramona_disk_export_release`.
// SAFETY: the symbol name is unique, as for `ramona_init`.
#[unsafe(no_mangle)]
pub extern "C" fn ramona_disk_export_data() -> u64 {
    with_session(|session| lend(session.exported()))
}

/// Frees the image of the last export, after the host has copied it.
// SAFETY: the symbol name is unique, as for `ramona_init`.
#[unsafe(no_mangle)]
pub extern "C" fn ramona_disk_export_release() {
    with_session(Session::release_export);
}

/// Makes the image of an empty, formatted disk for a game to save on, with
/// the name given by the UTF-8 text at `name_ptr`, which stays with the
/// host. `seconds` is the time since the start of 1 January 1970, shifted
/// to the user's local time. No drive is touched.
///
/// Returns a packed JSON document (see `session::format_json`). The image
/// itself is fetched with `ramona_disk_format_data`.
///
/// # Safety
///
/// Unless `name_len` is zero, `name_ptr` must be the address of `name_len`
/// readable bytes that stay unchanged for the duration of the call.
// SAFETY: the symbol name is unique, as for `ramona_init`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ramona_disk_format(
    name_ptr: *const u8,
    name_len: usize,
    seconds: i64,
) -> u64 {
    // SAFETY: the caller's contract is the contract of `host_text`.
    let name = unsafe { host_text(name_ptr, name_len, "ramona_disk_format: name") };
    give(with_session(|session| {
        let result = session.format_disk(&name, seconds);
        session::format_json(&result, session.formatted().len())
    }))
}

/// The image of the last `ramona_disk_format`, lent as a packed address and
/// length in bytes. Valid until the next such call or
/// `ramona_disk_format_release`.
// SAFETY: the symbol name is unique, as for `ramona_init`.
#[unsafe(no_mangle)]
pub extern "C" fn ramona_disk_format_data() -> u64 {
    with_session(|session| lend(session.formatted()))
}

/// Frees the image of the last `ramona_disk_format`, after the host has
/// copied it.
// SAFETY: the symbol name is unique, as for `ramona_init`.
#[unsafe(no_mangle)]
pub extern "C" fn ramona_disk_format_release() {
    with_session(Session::release_formatted);
}

/// Reads the file of `data_len` bytes at `data_ptr`, named by the UTF-8
/// text at `name_ptr`, for the game library: which disk images it holds,
/// with their volume names, and what was left out. Both buffers stay with
/// the host, and no drive is touched.
///
/// Returns a packed JSON document (see `session::inspect_json`). The images
/// themselves are kept until the next inspection or
/// `ramona_disk_inspect_release`, and fetched with
/// `ramona_disk_inspect_image`.
///
/// # Safety
///
/// Each pair of address and length must describe readable bytes that stay
/// unchanged for the duration of the call, or have a length of zero.
// SAFETY: the symbol name is unique, as for `ramona_init`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ramona_disk_inspect(
    name_ptr: *const u8,
    name_len: usize,
    data_ptr: *const u8,
    data_len: usize,
) -> u64 {
    // SAFETY: the caller's contract is the contract of `host_text`.
    let name = unsafe { host_text(name_ptr, name_len, "ramona_disk_inspect: name") };
    // SAFETY: the caller's contract is the contract of `host_bytes`; the
    // slice is not used after this function returns.
    let data = unsafe { host_bytes(data_ptr, data_len, "ramona_disk_inspect: data") };
    give(with_session(|session| session.inspect_file(&name, data)))
}

/// The plain image number `index` of the last `ramona_disk_inspect`, lent as
/// a packed address and length in bytes; the length is 0 if there is no
/// such image. Valid until the next inspection or
/// `ramona_disk_inspect_release`.
// SAFETY: the symbol name is unique, as for `ramona_init`.
#[unsafe(no_mangle)]
pub extern "C" fn ramona_disk_inspect_image(index: u32) -> u64 {
    with_session(|session| lend(session.inspected_image(index as usize)))
}

/// The picture that came with the RP9 package of the last
/// `ramona_disk_inspect`, lent as a packed address and length in bytes; the
/// length is 0 if there is none. Valid as long as the images.
// SAFETY: the symbol name is unique, as for `ramona_init`.
#[unsafe(no_mangle)]
pub extern "C" fn ramona_disk_inspect_picture() -> u64 {
    with_session(|session| lend(session.inspected_picture()))
}

/// Frees the images of the last inspection, after the host has copied them.
// SAFETY: the symbol name is unique, as for `ramona_init`.
#[unsafe(no_mangle)]
pub extern "C" fn ramona_disk_inspect_release() {
    with_session(Session::release_inspection);
}

/// Puts the plain disk image of `image_len` bytes at `image_ptr` into drive
/// `drive`, named by the UTF-8 text at `name_ptr`, together with the
/// changes stored for it: the block of `changes_len` bytes at `changes_ptr`
/// (see the module `changes`), which may be empty. All three buffers stay
/// with the host. Like `ramona_disk_insert`, this works while the machine is
/// off.
///
/// Returns the packed JSON document of `ramona_disk_insert`; `error` is
/// `no-drive`, `no-image` (not the size of a standard image) or
/// `bad-changes`.
///
/// # Safety
///
/// Each pair of address and length must describe readable bytes that stay
/// unchanged for the duration of the call, or have a length of zero.
// SAFETY: the symbol name is unique, as for `ramona_init`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ramona_disk_insert_image(
    drive: u32,
    name_ptr: *const u8,
    name_len: usize,
    image_ptr: *const u8,
    image_len: usize,
    changes_ptr: *const u8,
    changes_len: usize,
    write_protected: u32,
) -> u64 {
    // SAFETY: the caller's contract is the contract of `host_text`.
    let name = unsafe { host_text(name_ptr, name_len, "ramona_disk_insert_image: name") };
    // SAFETY: the caller's contract is the contract of `host_bytes`; the
    // slices are not used after this function returns.
    let image = unsafe { host_bytes(image_ptr, image_len, "ramona_disk_insert_image: image") };
    // SAFETY: as above.
    let stored = unsafe {
        host_bytes(
            changes_ptr,
            changes_len,
            "ramona_disk_insert_image: changes",
        )
    };
    let outcome = with_session(|session| {
        session.insert_image(drive as usize, &name, image, stored, write_protected != 0)
    });
    give(session::insert_json(&outcome))
}

/// Gathers the tracks of the disk in drive `drive` that were written since
/// the last call, and lends them as a packed address and length in bytes: a
/// block of the module `changes`. The length is 0 if nothing was written or
/// the drive is empty. The tracks count as saved from here on. Valid until
/// the next call of this function or `ramona_disk_changes_release`.
// SAFETY: the symbol name is unique, as for `ramona_init`.
#[unsafe(no_mangle)]
pub extern "C" fn ramona_disk_changes(drive: u32) -> u64 {
    with_session(|session| {
        session.collect_changes(drive as usize);
        lend(session.changes())
    })
}

/// Frees the block of the last `ramona_disk_changes`, after the host has
/// copied it.
// SAFETY: the symbol name is unique, as for `ramona_init`.
#[unsafe(no_mangle)]
pub extern "C" fn ramona_disk_changes_release() {
    with_session(Session::release_changes);
}

/// Like `ramona_disk_changes`, for every track of the disk in drive `drive`
/// that differs from the image it was made from, written lately or not: the
/// block the host asks for after a state was loaded. Nothing counts as
/// written afterwards. Valid until the next call of this function or of
/// `ramona_disk_changes`, or `ramona_disk_changes_release`.
// SAFETY: the symbol name is unique, as for `ramona_init`.
#[unsafe(no_mangle)]
pub extern "C" fn ramona_disk_all_changes(drive: u32) -> u64 {
    with_session(|session| {
        session.collect_all_changes(drive as usize);
        lend(session.changes())
    })
}

// ---------------------------------------------------------------------------
// Saved states
//
// A state is saved into memory that stays with the module and is lent to
// the host, like an exported disk image. A state to load, the ROM and the
// disk images it needs come in buffers that stay with the host.
// ---------------------------------------------------------------------------

/// Writes the state of the running machine and returns a packed JSON
/// document: its size and what it needs, or the error `no-machine` (see
/// `session::saved::save_json`). The state itself is fetched with
/// `ramona_state_data`.
// SAFETY: the symbol name is unique, as for `ramona_init`.
#[unsafe(no_mangle)]
pub extern "C" fn ramona_state_save() -> u64 {
    give(with_session(|session| {
        let info = session.save_state();
        saved::save_json(info.as_ref(), session.saved_state().len())
    }))
}

/// The state of the last `ramona_state_save`, lent as a packed address and
/// length in bytes. Valid until the next save or `ramona_state_release`.
// SAFETY: the symbol name is unique, as for `ramona_init`.
#[unsafe(no_mangle)]
pub extern "C" fn ramona_state_data() -> u64 {
    with_session(|session| lend(session.saved_state()))
}

/// Frees the state of the last save, after the host has copied it.
// SAFETY: the symbol name is unique, as for `ramona_init`.
#[unsafe(no_mangle)]
pub extern "C" fn ramona_state_release() {
    with_session(Session::release_saved_state);
}

/// Says what the state of `len` bytes at `ptr` is of and what it needs,
/// without loading it: a packed JSON document (see
/// `session::saved::state_info_json`). The buffer stays with the host. No
/// machine is needed and none is touched.
///
/// # Safety
///
/// Unless `len` is zero, `ptr` must be the address of `len` readable bytes
/// that stay unchanged for the duration of the call.
// SAFETY: the symbol name is unique, as for `ramona_init`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ramona_state_inspect(ptr: *const u8, len: usize) -> u64 {
    // SAFETY: the caller's contract is the contract of `host_bytes`; the
    // slice is not used after this function returns.
    let state = unsafe { host_bytes(ptr, len, "ramona_state_inspect") };
    give(saved::state_info_json(state))
}

/// Offers the disk image for drive `drive` of the next `ramona_state_load`:
/// the plain image of `image_len` bytes at `image_ptr`, as it was imported,
/// named by the UTF-8 text at `name_ptr`, with the write-protect tab the
/// disk is to have after the load. Both buffers stay with the host; the
/// image is copied. Returns 1, or 0 if there is no such drive or the image
/// does not have the size of a standard image.
///
/// # Safety
///
/// Each pair of address and length must describe readable bytes that stay
/// unchanged for the duration of the call, or have a length of zero.
// SAFETY: the symbol name is unique, as for `ramona_init`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ramona_state_offer_disk(
    drive: u32,
    name_ptr: *const u8,
    name_len: usize,
    image_ptr: *const u8,
    image_len: usize,
    write_protected: u32,
) -> u32 {
    // SAFETY: the caller's contract is the contract of `host_text`.
    let name = unsafe { host_text(name_ptr, name_len, "ramona_state_offer_disk: name") };
    // SAFETY: the caller's contract is the contract of `host_bytes`; the
    // slice is not used after this function returns.
    let image = unsafe { host_bytes(image_ptr, image_len, "ramona_state_offer_disk: image") };
    u32::from(with_session(|session| {
        session.offer_disk(drive as usize, &name, image, write_protected != 0)
    }))
}

/// Loads the state of `state_len` bytes at `state_ptr`, with the disk
/// images offered by `ramona_state_offer_disk`, which are forgotten
/// afterwards whatever the outcome.
///
/// With a `rom_len` of zero the state goes into the machine that is on.
/// Otherwise a machine of the state's configuration is built on the ROM
/// image of `rom_len` bytes at `rom_ptr`, with `audio_rate` samples per
/// second, and takes the place of the machine that is on, if any. Both
/// buffers stay with the host.
///
/// Returns a packed JSON document: the machine and its disks, or why
/// nothing was loaded (see `session::saved::restore_json`). After an error
/// the machine and its disks are as they were.
///
/// # Safety
///
/// Each pair of address and length must describe readable bytes that stay
/// unchanged for the duration of the call, or have a length of zero.
// SAFETY: the symbol name is unique, as for `ramona_init`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ramona_state_load(
    state_ptr: *const u8,
    state_len: usize,
    rom_ptr: *const u8,
    rom_len: usize,
    audio_rate: u32,
) -> u64 {
    // SAFETY: the caller's contract is the contract of `host_bytes`; the
    // slice is not used after this function returns.
    let state = unsafe { host_bytes(state_ptr, state_len, "ramona_state_load: state") };
    // SAFETY: as above. The bytes are copied here, before anything else
    // happens.
    let rom = unsafe { host_bytes(rom_ptr, rom_len, "ramona_state_load: ROM") };
    let rom = (!rom.is_empty()).then(|| rom.to_vec());
    let result = with_session(|session| session.restore_state(state, rom, audio_rate));
    give(saved::restore_json(&result))
}
