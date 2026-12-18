//! Memory that crosses the boundary between the core and its host.
//!
//! Every buffer handed to the host is a boxed byte slice that the core has
//! let go of. The host names it by address and length, and gives it back with
//! the same two numbers.

/// A zeroed buffer of `len` bytes for the host to fill.
///
/// Returns a null pointer when the memory cannot be had. A buffer of length
/// zero has an address that is not null and must not be read or written.
pub fn allocate(len: usize) -> *mut u8 {
    let mut bytes: Vec<u8> = Vec::new();
    if bytes.try_reserve_exact(len).is_err() {
        return std::ptr::null_mut();
    }
    bytes.resize(len, 0);
    into_raw(bytes).0
}

/// Lets go of `bytes` and returns the address and length under which the
/// host can read them and later return them through [`release`].
pub fn into_raw(bytes: Vec<u8>) -> (*mut u8, usize) {
    let boxed: Box<[u8]> = bytes.into_boxed_slice();
    let len = boxed.len();
    (Box::into_raw(boxed).cast::<u8>(), len)
}

/// Takes back a buffer that [`allocate`] or [`into_raw`] gave out, and frees
/// it.
///
/// # Safety
///
/// `ptr` and `len` must be exactly the address and length of a buffer that
/// came from [`allocate`] or [`into_raw`], and that buffer must not have been
/// released before. Nothing may use the buffer afterwards.
pub unsafe fn release(ptr: *mut u8, len: usize) {
    if ptr.is_null() {
        return;
    }
    let slice = std::ptr::slice_from_raw_parts_mut(ptr, len);
    // SAFETY: by the contract of this function, `ptr` and `len` describe a
    // boxed byte slice that `into_raw` leaked with `Box::into_raw`, and
    // nobody else owns it any more. Rebuilding the box hands the memory back
    // to the allocator with the layout it was allocated with. A length of
    // zero is covered as well: such a box owns no memory.
    drop(unsafe { Box::from_raw(slice) });
}

/// Packs an address and a length into the one number that an exported
/// function returns: the address in the upper 32 bits, the length in the
/// lower 32 bits.
pub fn pack(address: u32, len: u32) -> u64 {
    (u64::from(address) << 32) | u64::from(len)
}

/// The reverse of [`pack`]: address and length.
pub fn unpack(packed: u64) -> (u32, u32) {
    ((packed >> 32) as u32, (packed & 0xFFFF_FFFF) as u32)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn allocated_memory_is_zeroed_and_writable() {
        let len = 4096;
        let ptr = allocate(len);
        assert!(!ptr.is_null());
        // SAFETY: `ptr` is a live buffer of `len` bytes that this test owns.
        let bytes = unsafe { std::slice::from_raw_parts_mut(ptr, len) };
        assert!(bytes.iter().all(|&byte| byte == 0));
        bytes.fill(0xA5);
        assert!(bytes.iter().all(|&byte| byte == 0xA5));
        // SAFETY: the buffer came from `allocate(len)` and is released once.
        unsafe { release(ptr, len) };
    }

    #[test]
    fn an_empty_buffer_can_be_allocated_and_released() {
        let ptr = allocate(0);
        assert!(!ptr.is_null());
        // SAFETY: the buffer came from `allocate(0)` and is released once.
        unsafe { release(ptr, 0) };
    }

    #[test]
    fn an_impossible_size_gives_null() {
        assert!(allocate(usize::MAX).is_null());
    }

    #[test]
    fn releasing_null_does_nothing() {
        // SAFETY: a null pointer is explicitly allowed and ignored.
        unsafe { release(std::ptr::null_mut(), 16) };
    }

    #[test]
    fn leaked_bytes_keep_their_content() {
        let (ptr, len) = into_raw(b"Kickstart".to_vec());
        assert_eq!(len, 9);
        // SAFETY: `ptr` is a live buffer of `len` bytes that this test owns.
        let bytes = unsafe { std::slice::from_raw_parts(ptr, len) };
        assert_eq!(bytes, b"Kickstart");
        // SAFETY: the buffer came from `into_raw` and is released once.
        unsafe { release(ptr, len) };
    }

    #[test]
    fn spare_capacity_is_not_part_of_the_buffer() {
        let mut bytes = Vec::with_capacity(1024);
        bytes.extend_from_slice(b"abc");
        let (ptr, len) = into_raw(bytes);
        assert_eq!(len, 3);
        // SAFETY: the buffer came from `into_raw` and is released once.
        unsafe { release(ptr, len) };
    }

    #[test]
    fn packing_keeps_both_halves() {
        assert_eq!(pack(0, 0), 0);
        assert_eq!(pack(1, 2), 0x0000_0001_0000_0002);
        assert_eq!(pack(u32::MAX, u32::MAX), u64::MAX);
        for (address, len) in [(0, 0), (1, 2), (0x8000_0000, 7), (u32::MAX, u32::MAX)] {
            assert_eq!(unpack(pack(address, len)), (address, len));
        }
    }
}
