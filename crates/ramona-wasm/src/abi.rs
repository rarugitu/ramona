//! The exported functions: the only place where the host's raw addresses
//! meet the core. See the crate documentation for the interface.
//!
//! This module is compiled for WebAssembly only. Addresses are 32 bits wide
//! there, which is what the packed results rely on.

use std::sync::Mutex;

use crate::{buffer, report};

// The packed results below put an address and a length into 32 bits each.
const _: () = assert!(usize::BITS == 32);

/// The message of the panic that stopped this instance. Empty until then.
static LAST_PANIC: Mutex<String> = Mutex::new(String::new());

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
    let data: &[u8] = if len == 0 {
        &[]
    } else {
        assert!(
            !ptr.is_null(),
            "ramona_identify_rom: null address with a length of {len}"
        );
        // SAFETY: `ptr` is not null, and by the caller's contract it is the
        // address of `len` initialised bytes that nothing changes during
        // this call. Bytes have no alignment requirement. A buffer from
        // `ramona_alloc` is a single allocation, so its length fits `isize`.
        unsafe { std::slice::from_raw_parts(ptr, len) }
    };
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
