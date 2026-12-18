//! SHA-1, written from FIPS 180-4 ("Secure Hash Standard").
//!
//! Section numbers in the comments refer to that standard. SHA-1 is used
//! here only to tell files apart (requirement ROM-3), not for security.

/// The size of a message block in bytes (FIPS 180-4, section 5.2.1).
const BLOCK_SIZE: usize = 64;

/// The initial hash value (FIPS 180-4, section 5.3.1).
const INITIAL_STATE: [u32; 5] = [
    0x6745_2301,
    0xEFCD_AB89,
    0x98BA_DCFE,
    0x1032_5476,
    0xC3D2_E1F0,
];

/// The round constants, one per group of twenty rounds (FIPS 180-4, section 4.2.1).
const ROUND_CONSTANTS: [u32; 4] = [0x5A82_7999, 0x6ED9_EBA1, 0x8F1B_BCDC, 0xCA62_C1D6];

/// A SHA-1 computation that takes its input in pieces.
///
/// ```
/// let mut hasher = ramona_rom::Sha1::new();
/// hasher.update(b"a");
/// hasher.update(b"bc");
/// assert_eq!(hasher.finish(), ramona_rom::sha1(b"abc"));
/// ```
#[derive(Debug, Clone)]
pub struct Sha1 {
    state: [u32; 5],
    /// Input that does not yet fill a whole block.
    pending: [u8; BLOCK_SIZE],
    pending_len: usize,
    /// Number of input bytes taken so far.
    total_len: u64,
}

impl Default for Sha1 {
    fn default() -> Self {
        Self::new()
    }
}

impl Sha1 {
    /// Starts a new computation.
    pub fn new() -> Self {
        Self {
            state: INITIAL_STATE,
            pending: [0; BLOCK_SIZE],
            pending_len: 0,
            total_len: 0,
        }
    }

    /// Adds `data` to the message.
    pub fn update(&mut self, data: &[u8]) {
        self.total_len = self.total_len.wrapping_add(data.len() as u64);
        let mut rest = data;

        // Complete a block that an earlier call left unfinished.
        if self.pending_len > 0 {
            let wanted = BLOCK_SIZE - self.pending_len;
            let taken = wanted.min(rest.len());
            self.pending[self.pending_len..self.pending_len + taken]
                .copy_from_slice(&rest[..taken]);
            self.pending_len += taken;
            rest = &rest[taken..];
            if self.pending_len < BLOCK_SIZE {
                return;
            }
            let block = self.pending;
            process_block(&mut self.state, &block);
            self.pending_len = 0;
        }

        let (blocks, tail) = rest.as_chunks::<BLOCK_SIZE>();
        for block in blocks {
            process_block(&mut self.state, block);
        }
        self.pending[..tail.len()].copy_from_slice(tail);
        self.pending_len = tail.len();
    }

    /// Ends the message and returns its 160-bit digest.
    pub fn finish(mut self) -> [u8; 20] {
        // Padding (FIPS 180-4, section 5.1.1): a single one bit, then zero
        // bits up to 64 bits short of a block boundary, then the length of
        // the message in bits as a 64-bit big-endian number.
        let bit_len = self.total_len.wrapping_mul(8);
        let mut padding = [0u8; BLOCK_SIZE + 8];
        padding[0] = 0x80;
        let used = self.pending_len;
        let zeros_and_marker = if used < BLOCK_SIZE - 8 {
            BLOCK_SIZE - 8 - used
        } else {
            2 * BLOCK_SIZE - 8 - used
        };
        self.update(&padding[..zeros_and_marker]);
        self.update(&bit_len.to_be_bytes());
        debug_assert_eq!(self.pending_len, 0);

        let mut digest = [0u8; 20];
        for (bytes, word) in digest.as_chunks_mut::<4>().0.iter_mut().zip(self.state) {
            *bytes = word.to_be_bytes();
        }
        digest
    }
}

/// Mixes one 512-bit block into the hash state (FIPS 180-4, section 6.1.2).
fn process_block(state: &mut [u32; 5], block: &[u8; BLOCK_SIZE]) {
    // Step 1: the message schedule.
    let mut schedule = [0u32; 80];
    for (word, bytes) in schedule.iter_mut().zip(block.as_chunks::<4>().0) {
        *word = u32::from_be_bytes(*bytes);
    }
    for t in 16..80 {
        schedule[t] = (schedule[t - 3] ^ schedule[t - 8] ^ schedule[t - 14] ^ schedule[t - 16])
            .rotate_left(1);
    }

    // Step 2: the working variables.
    let [mut a, mut b, mut c, mut d, mut e] = *state;

    // Step 3: eighty rounds. The function f changes every twenty rounds
    // (FIPS 180-4, section 4.1.1): Ch, Parity, Maj, Parity.
    for (t, &word) in schedule.iter().enumerate() {
        let f = match t / 20 {
            0 => (b & c) ^ (!b & d),
            2 => (b & c) ^ (b & d) ^ (c & d),
            _ => b ^ c ^ d,
        };
        let temp = a
            .rotate_left(5)
            .wrapping_add(f)
            .wrapping_add(e)
            .wrapping_add(ROUND_CONSTANTS[t / 20])
            .wrapping_add(word);
        e = d;
        d = c;
        c = b.rotate_left(30);
        b = a;
        a = temp;
    }

    // Step 4: the next intermediate hash value.
    state[0] = state[0].wrapping_add(a);
    state[1] = state[1].wrapping_add(b);
    state[2] = state[2].wrapping_add(c);
    state[3] = state[3].wrapping_add(d);
    state[4] = state[4].wrapping_add(e);
}

/// Computes the SHA-1 digest of `data`.
pub fn sha1(data: &[u8]) -> [u8; 20] {
    let mut hasher = Sha1::new();
    hasher.update(data);
    hasher.finish()
}

#[cfg(test)]
mod tests {
    use super::{Sha1, sha1};
    use crate::hex::sha1_hex;

    fn hex_of(data: &[u8]) -> String {
        sha1_hex(&sha1(data))
    }

    /// The one-block example message of the Secure Hash Standard.
    #[test]
    fn abc() {
        assert_eq!(hex_of(b"abc"), "a9993e364706816aba3e25717850c26c9cd0d89d");
    }

    #[test]
    fn empty_message() {
        assert_eq!(hex_of(b""), "da39a3ee5e6b4b0d3255bfef95601890afd80709");
    }

    /// The two-block example message of the Secure Hash Standard (448 bits).
    #[test]
    fn two_block_message() {
        assert_eq!(
            hex_of(b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq"),
            "84983e441c3bd26ebaae4aa1f95129e5e54670f1"
        );
    }

    /// The 896-bit example message published with the SHA-2 examples.
    #[test]
    fn message_of_896_bits() {
        assert_eq!(
            hex_of(
                b"abcdefghbcdefghicdefghijdefghijkefghijklfghijklmghijklmnhijklmno\
                  ijklmnopjklmnopqklmnopqrlmnopqrsmnopqrstnopqrstu"
            ),
            "a49b2446a02c645bf419f995b67091253a04a259"
        );
    }

    /// The long example message of the Secure Hash Standard: one million
    /// letters "a".
    #[test]
    fn one_million_a() {
        let message = vec![b'a'; 1_000_000];
        assert_eq!(hex_of(&message), "34aa973cd4c4daa4f61eeb2bdbad27316534016f");
    }

    #[test]
    fn quick_brown_fox() {
        assert_eq!(
            hex_of(b"The quick brown fox jumps over the lazy dog"),
            "2fd4e1c67a2d28fced849ee1bb76e7391b93eb12"
        );
    }

    /// Feeding the message in pieces of any size gives the same digest as
    /// feeding it at once, in particular around the block boundaries.
    #[test]
    fn pieces_give_the_same_digest() {
        let message: Vec<u8> = (0..1000u32).map(|i| (i * 7 + 3) as u8).collect();
        for len in [0, 1, 55, 56, 57, 63, 64, 65, 119, 120, 127, 128, 129, 1000] {
            let whole = sha1(&message[..len]);
            for piece in [1, 3, 7, 63, 64, 65, 200] {
                let mut hasher = Sha1::new();
                for chunk in message[..len].chunks(piece) {
                    hasher.update(chunk);
                }
                assert_eq!(hasher.finish(), whole, "length {len}, pieces of {piece}");
            }
        }
    }

    /// Every message length from 0 to 129 bytes, which covers both padding
    /// cases (the length fits into the last block, or needs one more): byte
    /// by byte gives the same digest as at once, and no two lengths collide.
    #[test]
    fn padding_boundaries() {
        let zeros = [0u8; 130];
        let mut digests = Vec::new();
        for len in 0..zeros.len() {
            let mut hasher = Sha1::new();
            for byte in &zeros[..len] {
                hasher.update(std::slice::from_ref(byte));
            }
            let digest = hasher.finish();
            assert_eq!(digest, sha1(&zeros[..len]), "length {len}");
            assert!(!digests.contains(&digest), "length {len} repeats a digest");
            digests.push(digest);
        }
    }
}
