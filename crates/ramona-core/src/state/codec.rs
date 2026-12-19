//! The writer and the reader of a state: integers, truth values, byte
//! strings, packed byte strings and sections.
//!
//! The layout of each of them is given in the documentation of the
//! [parent module](super), "Format".

use super::StateError;

/// The name and the version of a section. See the list in the parent
/// module.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Tag {
    /// Four characters.
    pub name: [u8; 4],
    /// The version of the section's contents that this build writes, and
    /// the newest that it reads.
    pub version: u16,
}

/// The shortest run of equal bytes that is written as a run.
const MIN_RUN: usize = 4;

/// The most bytes a number of variable length has: enough for 35 bits.
const VARIABLE_BYTES: usize = 5;

/// Gives [`StateError::Damaged`] with `what` unless `ok`.
#[inline]
pub(crate) fn ensure(ok: bool, what: &'static str) -> Result<(), StateError> {
    if ok {
        Ok(())
    } else {
        Err(StateError::Damaged(what))
    }
}

// ---------------------------------------------------------------------------
// Writing
// ---------------------------------------------------------------------------

/// Collects the bytes of a state.
#[derive(Debug, Default)]
pub(crate) struct Writer {
    bytes: Vec<u8>,
}

impl Writer {
    /// An empty writer with room for `capacity` bytes.
    pub fn with_capacity(capacity: usize) -> Self {
        Self {
            bytes: Vec::with_capacity(capacity),
        }
    }

    /// What has been written.
    #[cfg(test)]
    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }

    /// Ends the writing.
    pub fn into_bytes(self) -> Vec<u8> {
        self.bytes
    }

    /// Bytes as they are, without a length.
    pub fn raw(&mut self, bytes: &[u8]) {
        self.bytes.extend_from_slice(bytes);
    }

    pub fn u8(&mut self, value: u8) {
        self.bytes.push(value);
    }

    pub fn i8(&mut self, value: i8) {
        self.bytes.push(value as u8);
    }

    pub fn bool(&mut self, value: bool) {
        self.bytes.push(u8::from(value));
    }

    pub fn u16(&mut self, value: u16) {
        self.raw(&value.to_le_bytes());
    }

    pub fn u32(&mut self, value: u32) {
        self.raw(&value.to_le_bytes());
    }

    pub fn u64(&mut self, value: u64) {
        self.raw(&value.to_le_bytes());
    }

    pub fn i64(&mut self, value: i64) {
        self.raw(&value.to_le_bytes());
    }

    pub fn u128(&mut self, value: u128) {
        self.raw(&value.to_le_bytes());
    }

    pub fn u8s(&mut self, values: &[u8]) {
        self.raw(values);
    }

    pub fn u16s(&mut self, values: &[u16]) {
        for &value in values {
            self.u16(value);
        }
    }

    pub fn u32s(&mut self, values: &[u32]) {
        for &value in values {
            self.u32(value);
        }
    }

    pub fn u64s(&mut self, values: &[u64]) {
        for &value in values {
            self.u64(value);
        }
    }

    pub fn bools(&mut self, values: &[bool]) {
        for &value in values {
            self.bool(value);
        }
    }

    /// A number of variable length: seven bits to a byte, the lowest
    /// first, and the top bit of a byte says that another follows. The
    /// value is below 2^35.
    pub fn variable(&mut self, mut value: u64) {
        debug_assert!(value < 1 << (7 * VARIABLE_BYTES));
        loop {
            let low = (value & 0x7F) as u8;
            value >>= 7;
            if value == 0 {
                self.bytes.push(low);
                return;
            }
            self.bytes.push(low | 0x80);
        }
    }

    /// A byte string with its runs of equal bytes shortened: see "Packed
    /// bytes" in the parent module. The reader knows how long the string
    /// has to be; the length is written all the same, as a check.
    pub fn pack(&mut self, data: &[u8]) {
        debug_assert!(u32::try_from(data.len()).is_ok());
        self.u32(data.len() as u32);
        let mut literal = 0;
        let mut at = 0;
        while at < data.len() {
            let run = run_length(&data[at..]);
            if run >= MIN_RUN {
                self.literal(&data[literal..at]);
                self.variable(((run - MIN_RUN) as u64) << 1 | 1);
                self.bytes.push(data[at]);
                literal = at + run;
            }
            at += run;
        }
        self.literal(&data[literal..]);
    }

    /// Bytes that are written as they are, as part of a packed string.
    fn literal(&mut self, bytes: &[u8]) {
        if !bytes.is_empty() {
            self.variable(((bytes.len() - 1) as u64) << 1);
            self.raw(bytes);
        }
    }

    /// A section: its name, its version, the length of what `body` writes,
    /// and that.
    pub fn section(&mut self, tag: Tag, body: impl FnOnce(&mut Writer)) {
        self.raw(&tag.name);
        self.u16(tag.version);
        let length_at = self.bytes.len();
        self.u32(0);
        body(self);
        let length = self.bytes.len() - length_at - 4;
        debug_assert!(u32::try_from(length).is_ok());
        self.bytes[length_at..length_at + 4].copy_from_slice(&(length as u32).to_le_bytes());
    }
}

/// How many bytes at the start of `data` are equal to its first one.
/// `data` is not empty.
#[inline]
fn run_length(data: &[u8]) -> usize {
    let first = data[0];
    if data.len() < 2 || data[1] != first {
        return 1;
    }
    // Eight at a time while that goes, then one at a time.
    let pattern = [first; 8];
    let (blocks, _) = data.as_chunks::<8>();
    let mut length = 0;
    for block in blocks {
        if *block != pattern {
            break;
        }
        length += 8;
    }
    while length < data.len() && data[length] == first {
        length += 1;
    }
    length
}

// ---------------------------------------------------------------------------
// Reading
// ---------------------------------------------------------------------------

/// Reads the contents of one section. Every method gives
/// [`StateError::Damaged`] where the contents end too early or hold a
/// value that cannot be.
#[derive(Debug)]
pub(crate) struct Reader<'a> {
    bytes: &'a [u8],
    version: u16,
}

impl<'a> Reader<'a> {
    /// A reader of `bytes`, the contents of a section of version `version`.
    pub fn new(bytes: &'a [u8], version: u16) -> Self {
        Self { bytes, version }
    }

    /// The version of the section, 1 or more and no more than the newest
    /// that this build knows. A reader of a section that has had more than
    /// one layout asks here which one it has before it.
    #[allow(dead_code)] // No section has had a second version yet.
    pub fn version(&self) -> u16 {
        self.version
    }

    /// Whether everything has been read.
    #[cfg(test)]
    pub fn is_empty(&self) -> bool {
        self.bytes.is_empty()
    }

    /// The next `count` bytes.
    pub fn take(&mut self, count: usize) -> Result<&'a [u8], StateError> {
        let (taken, rest) = self
            .bytes
            .split_at_checked(count)
            .ok_or(StateError::Damaged("a section ends too early"))?;
        self.bytes = rest;
        Ok(taken)
    }

    fn array<const N: usize>(&mut self) -> Result<[u8; N], StateError> {
        let (taken, rest) = self
            .bytes
            .split_first_chunk::<N>()
            .ok_or(StateError::Damaged("a section ends too early"))?;
        self.bytes = rest;
        Ok(*taken)
    }

    pub fn u8(&mut self) -> Result<u8, StateError> {
        Ok(self.array::<1>()?[0])
    }

    pub fn i8(&mut self) -> Result<i8, StateError> {
        Ok(self.u8()? as i8)
    }

    /// A truth value: 0 or 1, nothing else.
    pub fn bool(&mut self) -> Result<bool, StateError> {
        match self.u8()? {
            0 => Ok(false),
            1 => Ok(true),
            _ => Err(StateError::Damaged("a truth value is neither 0 nor 1")),
        }
    }

    pub fn u16(&mut self) -> Result<u16, StateError> {
        Ok(u16::from_le_bytes(self.array()?))
    }

    pub fn u32(&mut self) -> Result<u32, StateError> {
        Ok(u32::from_le_bytes(self.array()?))
    }

    pub fn u64(&mut self) -> Result<u64, StateError> {
        Ok(u64::from_le_bytes(self.array()?))
    }

    pub fn i64(&mut self) -> Result<i64, StateError> {
        Ok(i64::from_le_bytes(self.array()?))
    }

    pub fn u128(&mut self) -> Result<u128, StateError> {
        Ok(u128::from_le_bytes(self.array()?))
    }

    pub fn u8s(&mut self, values: &mut [u8]) -> Result<(), StateError> {
        values.copy_from_slice(self.take(values.len())?);
        Ok(())
    }

    pub fn u16s(&mut self, values: &mut [u16]) -> Result<(), StateError> {
        for value in values {
            *value = self.u16()?;
        }
        Ok(())
    }

    pub fn u32s(&mut self, values: &mut [u32]) -> Result<(), StateError> {
        for value in values {
            *value = self.u32()?;
        }
        Ok(())
    }

    pub fn u64s(&mut self, values: &mut [u64]) -> Result<(), StateError> {
        for value in values {
            *value = self.u64()?;
        }
        Ok(())
    }

    pub fn bools(&mut self, values: &mut [bool]) -> Result<(), StateError> {
        for value in values {
            *value = self.bool()?;
        }
        Ok(())
    }

    /// A number of variable length, as [`Writer::variable`] writes it.
    pub fn variable(&mut self) -> Result<u64, StateError> {
        let mut value = 0;
        for index in 0..VARIABLE_BYTES {
            let byte = self.u8()?;
            value |= u64::from(byte & 0x7F) << (7 * index);
            if byte & 0x80 == 0 {
                return Ok(value);
            }
        }
        Err(StateError::Damaged("a number is too long"))
    }

    /// A packed byte string that fills `out` exactly. Nothing is allocated
    /// here: the caller has made `out` as long as the machine needs it, and
    /// a string of any other length is refused before a byte is moved.
    pub fn unpack(&mut self, out: &mut [u8]) -> Result<(), StateError> {
        let length = self.u32()? as usize;
        ensure(length == out.len(), "packed bytes have the wrong length")?;
        let mut at = 0;
        while at < out.len() {
            let token = self.variable()?;
            let left = (out.len() - at) as u64;
            if token & 1 == 0 {
                let count = (token >> 1) + 1;
                ensure(count <= left, "packed bytes are too long")?;
                let count = count as usize;
                out[at..at + count].copy_from_slice(self.take(count)?);
                at += count;
            } else {
                let count = (token >> 1) + MIN_RUN as u64;
                ensure(count <= left, "packed bytes are too long")?;
                let count = count as usize;
                let byte = self.u8()?;
                out[at..at + count].fill(byte);
                at += count;
            }
        }
        Ok(())
    }

    /// Ends the reading of the section: nothing may be left over.
    pub fn end(self) -> Result<(), StateError> {
        ensure(
            self.bytes.is_empty(),
            "a section is longer than its contents",
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn packed(data: &[u8]) -> Vec<u8> {
        let mut writer = Writer::default();
        writer.pack(data);
        writer.into_bytes()
    }

    fn unpacked(bytes: &[u8], length: usize) -> Result<Vec<u8>, StateError> {
        let mut out = vec![0xEE; length];
        let mut reader = Reader::new(bytes, 1);
        reader.unpack(&mut out)?;
        reader.end()?;
        Ok(out)
    }

    #[test]
    fn numbers_read_back_as_written() {
        let mut writer = Writer::default();
        writer.u8(0xAB);
        writer.i8(-5);
        writer.bool(true);
        writer.bool(false);
        writer.u16(0x1234);
        writer.u32(0xDEAD_BEEF);
        writer.u64(0x0123_4567_89AB_CDEF);
        writer.i64(-1_234_567_890_123);
        writer.u128(u128::MAX - 7);
        for value in [0, 1, 127, 128, 300, 16_383, 16_384, (1 << 35) - 1] {
            writer.variable(value);
        }
        let bytes = writer.into_bytes();
        // Little-endian.
        assert_eq!(&bytes[4..6], &[0x34, 0x12]);
        let mut reader = Reader::new(&bytes, 1);
        assert_eq!(reader.u8(), Ok(0xAB));
        assert_eq!(reader.i8(), Ok(-5));
        assert_eq!(reader.bool(), Ok(true));
        assert_eq!(reader.bool(), Ok(false));
        assert_eq!(reader.u16(), Ok(0x1234));
        assert_eq!(reader.u32(), Ok(0xDEAD_BEEF));
        assert_eq!(reader.u64(), Ok(0x0123_4567_89AB_CDEF));
        assert_eq!(reader.i64(), Ok(-1_234_567_890_123));
        assert_eq!(reader.u128(), Ok(u128::MAX - 7));
        for value in [0, 1, 127, 128, 300, 16_383, 16_384, (1 << 35) - 1] {
            assert_eq!(reader.variable(), Ok(value));
        }
        assert!(reader.is_empty());
        assert_eq!(reader.end(), Ok(()));
    }

    #[test]
    fn reading_past_the_end_is_an_error() {
        let mut reader = Reader::new(&[1, 2, 3], 1);
        assert!(reader.u32().is_err());
        assert_eq!(reader.u16(), Ok(0x0201));
        assert!(reader.u16().is_err());
        assert!(reader.take(2).is_err());
        assert_eq!(reader.take(1), Ok(&[3u8][..]));
        assert!(reader.u8().is_err());
        // Left over.
        assert!(Reader::new(&[0], 1).end().is_err());
        // Not a truth value.
        assert!(Reader::new(&[2], 1).bool().is_err());
        // A number that never ends.
        assert!(Reader::new(&[0x80; 8], 1).variable().is_err());
    }

    #[test]
    fn packed_bytes_unpack_to_what_they_were() {
        let mut seed = 99u32;
        let mut next = move || {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            seed >> 16
        };
        let mut cases: Vec<Vec<u8>> = vec![
            vec![],
            vec![7],
            vec![7, 7],
            vec![7, 7, 7],
            vec![7, 7, 7, 7],
            vec![1, 2, 3, 4, 5],
            vec![0; 100_000],
            (0..=255).collect(),
        ];
        // Runs of every short length between other bytes, at every
        // alignment of the eight-byte steps.
        for run in 0..40 {
            for lead in 0..9 {
                let mut case: Vec<u8> = (0..lead).map(|n| n as u8 + 1).collect();
                case.extend(std::iter::repeat_n(0xAA, run));
                case.extend([1, 2, 2, 3, 3, 3]);
                cases.push(case);
            }
        }
        for _ in 0..200 {
            let mut case = Vec::new();
            for _ in 0..next() % 12 {
                let length = (next() % 70) as usize;
                if next().is_multiple_of(2) {
                    case.extend(std::iter::repeat_n(next() as u8, length));
                } else {
                    case.extend((0..length).map(|_| next() as u8));
                }
            }
            cases.push(case);
        }
        for case in &cases {
            let bytes = packed(case);
            assert_eq!(unpacked(&bytes, case.len()).as_ref(), Ok(case));
            // Never much longer than the data: a length and a count.
            assert!(bytes.len() <= case.len() + 4 + 3);
        }
        // Empty memory packs to a few bytes.
        assert_eq!(packed(&[0; 100_000]).len(), 4 + 3 + 1);
    }

    #[test]
    fn packed_bytes_that_do_not_fit_are_refused() {
        let good = packed(&[1, 2, 3, 9, 9, 9, 9, 9, 9, 4]);
        assert!(unpacked(&good, 10).is_ok());
        // Another length than the reader expects.
        assert!(unpacked(&good, 9).is_err());
        assert!(unpacked(&good, 11).is_err());
        // Cut short anywhere.
        for length in 0..good.len() {
            assert!(unpacked(&good[..length], 10).is_err(), "{length}");
        }
        // A run that is longer than what is left: the length says 4, the
        // run 4 + 2.
        assert!(unpacked(&[4, 0, 0, 0, 2 << 1 | 1, 0x55], 4).is_err());
        // A literal that is longer than what is left.
        assert!(unpacked(&[2, 0, 0, 0, 2 << 1, 1, 2, 3], 2).is_err());
        // A run of a huge length does not allocate or loop.
        assert!(unpacked(&[4, 0, 0, 0, 0xFF, 0xFF, 0xFF, 0xFF, 0x7F, 0], 4).is_err());
    }

    #[test]
    fn a_section_has_its_length_in_front() {
        let mut writer = Writer::default();
        let tag = Tag {
            name: *b"TEST",
            version: 3,
        };
        writer.section(tag, |writer| writer.u16(0xBEEF));
        assert_eq!(
            writer.bytes(),
            &[b'T', b'E', b'S', b'T', 3, 0, 2, 0, 0, 0, 0xEF, 0xBE]
        );
    }
}
