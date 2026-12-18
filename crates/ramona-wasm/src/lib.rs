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
//! | `ramona_machines() -> packed` | The machine presets and the Kickstarts they use; a JSON document. |
//! | `ramona_last_panic() -> packed` | The message of the panic that stopped this instance, or empty. |
//!
//! A *packed* result is a 64-bit integer: the address of a UTF-8 buffer in
//! the upper 32 bits and its length in bytes in the lower 32 bits. The caller
//! owns the buffer and returns it with `ramona_free(ptr, len)`. The one
//! exception is `ramona_last_panic`, whose buffer stays with the module.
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
//! JSON, [`report`] describes ROMs, [`buffer`] hands out memory. The exported
//! functions themselves are in the private module `abi`, which only exists
//! in WebAssembly builds and contains nothing but the boundary.

pub mod buffer;
pub mod json;
pub mod report;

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
