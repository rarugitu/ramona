//! The disk and the mechanism of one drive.

use std::fmt;

use ramona_disk::adf::{ADF_SIZE, Adf, CYLINDERS, TRACK_SIZE, TRACKS};
use ramona_disk::mfm::{MfmTrack, NOMINAL_TRACK_BITS, decode_track, encode_track};

use crate::state::codec::{Reader, Writer, ensure};
use crate::state::{ImageId, StateError};

use super::{
    ControlLines, REVOLUTIONS_PER_SECOND, STATUS_CHANGE, STATUS_PROTECTED, STATUS_READY,
    STATUS_TRACK_0,
};

// ---------------------------------------------------------------------------
// The numbers of the mechanism
// ---------------------------------------------------------------------------

/// The longest track a [`Disk`] may hold, in bit cells: twice the nominal
/// length.
///
/// This is a limit of the model, not of a drive: it keeps the arithmetic of
/// the rotation in 32 bits and guarantees that at most one bit cell passes
/// per colour clock.
pub const MAX_TRACK_BITS: usize = 2 * NOMINAL_TRACK_BITS;

/// The time from switching the motor on until the drive reports ready, in
/// milliseconds.
///
// UNDOCUMENTED: no text gives the spin-up time of a drive. AHRM, chapter 8,
// table 8-5, only tells software how long to wait: "After turning on the
// motor, software must further wait for one half second (500ms), or for the
// DSKRDY* line to go low", and figure 8-7 (page 242) shows "500ms min" from
// motor on to the write gate. Here the line goes low after exactly that
// half second.
pub const SPIN_UP_MILLISECONDS: u32 = 500;

/// The time from a step pulse until the head reads the next cylinder, in
/// colour clocks: none.
///
// UNDOCUMENTED: how long the head takes and what it reads on the way. AHRM,
// chapter 8, gives only limits: "The drives used for the Amiga are
// guaranteed to get to the next track within 3 milliseconds", "Settle time
// for Amiga drives is specified at 15 milliseconds" (table 8-5), and in
// figure 8-8 (page 243) valid read data "18 ms max" and the track-0 signal
// "4ms max" after a step pulse. Here the head is over the next cylinder at
// the end of the pulse and reads it at once, which is within all of these.
// A value other than 0 makes the drive deliver no bit cells for that long
// after a step.
pub const HEAD_STEP_CCKS: u32 = 0;

/// The innermost cylinder: 79.
///
/// AHRM, chapter 1: "Disks are 80 track"; RKM Devices, appendix C: "80
/// cylinders/160 tracks".
const LAST_CYLINDER: u8 = CYLINDERS as u8 - 1;

/// The number of bits of an identification (AHRM, appendix E: "a 32-bit
/// serial identification data stream").
const ID_BITS: u32 = 32;

// ---------------------------------------------------------------------------
// The disk
// ---------------------------------------------------------------------------

/// Why a set of tracks cannot be a [`Disk`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DiskError {
    /// A disk has 160 tracks, no more and no fewer.
    TrackCount {
        /// The number of tracks that were given.
        tracks: usize,
    },
    /// A track has more than [`MAX_TRACK_BITS`] bit cells.
    TrackTooLong {
        /// The number of the track, 0 to 159.
        track: usize,
        /// Its length in bit cells.
        bits: usize,
    },
    /// A disk has no track with this number: they are 0 to 159.
    NoSuchTrack {
        /// The number that was given.
        track: usize,
    },
}

impl fmt::Display for DiskError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            DiskError::TrackCount { tracks } => {
                write!(f, "a disk has {TRACKS} tracks, not {tracks}")
            }
            DiskError::TrackTooLong { track, bits } => write!(
                f,
                "track {track} has {bits} bit cells, more than the {MAX_TRACK_BITS} a track may have"
            ),
            DiskError::NoSuchTrack { track } => {
                write!(f, "a disk has the tracks 0 to {}, not {track}", TRACKS - 1)
            }
        }
    }
}

impl std::error::Error for DiskError {}

/// What a track of a [`Disk`] holds, as far as a disk image can keep it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TrackContent {
    /// A standard track: all eleven sectors were found with good checksums
    /// and with the number of this track in their headers. The value is the
    /// data of the track as an ADF holds it, sector 0 first.
    ///
    /// The sector labels are not part of it: an ADF has no place for them.
    Standard(Box<[u8; TRACK_SIZE]>),
    /// Anything else: the track cannot be stored in an ADF without loss.
    NonStandard {
        /// How many sector headers were found after a sync mark, good or
        /// bad.
        sectors_found: usize,
        /// How many of the eleven sectors of this track were found in a
        /// good state.
        sectors_good: usize,
    },
}

/// What [`Disk::save_dirty_tracks`] did.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SaveReport {
    /// The tracks that were written since they were last marked as saved,
    /// decode as standard tracks, and were copied into the image.
    pub saved: Vec<usize>,
    /// The tracks that were written and do not decode as standard tracks.
    /// The image was left as it was for them: an ADF cannot hold them.
    pub non_standard: Vec<usize>,
}

/// A floppy disk: 160 tracks of bit cells, and its write-protect tab.
///
/// Track `2 * cylinder + side` is the one under the head of that side, which
/// is the order of an ADF. Abacus, section 8.1: "Block = 2*11*Cylinder +
/// 11*Side + Sector". (The same section first says that "the tracks on the
/// lower side of the disk have even numbers, those on the upper side have
/// odd numbers" and then that track 0 is on the upper side. The first
/// statement is the one that agrees with AHRM, where a level of 0 on the
/// side line selects "the upper head" in chapter 8 and "side 1" in appendix
/// H.)
///
/// The disk remembers which tracks were written to, so that the host can
/// bring a stored image up to date: see [`Disk::dirty_tracks`],
/// [`Disk::track_content`] and [`Disk::save_dirty_tracks`].
///
/// # Where the disk came from
///
/// A disk also remembers which disk image it was made from
/// ([`Disk::image_id`]) and which of its tracks are no longer, or never
/// were, the tracks of that image ([`Disk::changed_tracks`]). A saved state
/// holds those tracks and the name of the image, and not the image (see
/// [`crate::state`]). Unlike the note of the written tracks, this one is
/// never cleared: it says how the disk differs from its image, not what
/// the host has still to store.
///
/// - [`Disk::from_adf`] and [`Disk::from_adf_bytes`]: the image is known,
///   and no track is changed.
/// - [`Disk::with_track`] changes a track of such a disk. A host that keeps
///   the changes of a disk beside its image builds the disk this way: the
///   image first, then each stored track.
/// - [`Disk::unformatted`]: no image, and no track is changed.
/// - [`Disk::from_tracks`]: no image, and every track counts as changed,
///   because nothing is known about any of them. A saved state holds such a
///   disk as a whole.
#[derive(Clone, PartialEq, Eq)]
pub struct Disk {
    /// Exactly [`TRACKS`] tracks.
    tracks: Vec<MfmTrack>,
    write_protected: bool,
    /// One bit per track: set when a bit cell of the track was recorded.
    written: TrackSet,
    /// The disk image the disk was made from, if it was made from one.
    image: Option<ImageId>,
    /// One bit per track: set when the track is not, or may not be, the
    /// track that `image` describes; for a disk without an image, the track
    /// of an unformatted disk.
    changed: TrackSet,
}

/// One bit per track of a disk.
type TrackSet = [u64; TRACKS.div_ceil(64)];

/// No track.
const NO_TRACKS: TrackSet = [0; TRACKS.div_ceil(64)];

/// Every track.
const ALL_TRACKS: TrackSet = {
    let mut set = NO_TRACKS;
    let mut track = 0;
    while track < TRACKS {
        set[track / 64] |= 1 << (track % 64);
        track += 1;
    }
    set
};

/// How a changed track is written into a saved state: as the data of its
/// eleven sectors.
const FORM_SECTORS: u8 = 1;
/// How a changed track is written into a saved state: as its bit cells.
const FORM_BIT_CELLS: u8 = 2;

impl fmt::Debug for Disk {
    /// The tracks themselves are left out: they are two megabytes of bit
    /// cells.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Disk")
            .field("tracks", &self.tracks.len())
            .field("write_protected", &self.write_protected)
            .field("written", &self.dirty_tracks().collect::<Vec<_>>())
            .field("image", &self.image)
            .field("changed", &self.changed_tracks().count())
            .finish()
    }
}

impl Disk {
    /// A disk made of 160 tracks, track 0 first.
    ///
    /// A track may have any length up to [`MAX_TRACK_BITS`] bit cells; it
    /// always takes one revolution to pass under the head. A track without
    /// any bit cells reads as a track without flux changes.
    pub fn from_tracks(tracks: Vec<MfmTrack>) -> Result<Disk, DiskError> {
        if tracks.len() != TRACKS {
            return Err(DiskError::TrackCount {
                tracks: tracks.len(),
            });
        }
        for (track, cells) in tracks.iter().enumerate() {
            if cells.bit_len() > MAX_TRACK_BITS {
                return Err(DiskError::TrackTooLong {
                    track,
                    bits: cells.bit_len(),
                });
            }
        }
        Ok(Disk {
            tracks,
            write_protected: false,
            written: NO_TRACKS,
            image: None,
            changed: ALL_TRACKS,
        })
    }

    /// The disk that a standard disk image describes: every track encoded
    /// as `ramona_disk::mfm::encode_track` lays it out. All 160 tracks are
    /// encoded here, so that nothing has to be built while the machine runs.
    ///
    /// The disk remembers the image by its length and CRC-32
    /// ([`Disk::image_id`]).
    pub fn from_adf(image: &Adf<'_>) -> Disk {
        Disk::from_adf_with_id(image, ImageId::of(image.as_bytes()))
    }

    /// [`Disk::from_adf`] for an image whose identification is known.
    pub(crate) fn from_adf_with_id(image: &Adf<'_>, id: ImageId) -> Disk {
        Disk {
            tracks: (0..TRACKS)
                .map(|track| image.mfm_track(track).unwrap_or_default())
                .collect(),
            write_protected: false,
            written: NO_TRACKS,
            image: Some(id),
            changed: NO_TRACKS,
        }
    }

    /// Like [`Disk::from_adf`], from the bytes of the image. `None` if they
    /// do not have the size of a standard image.
    pub fn from_adf_bytes(image: &[u8]) -> Option<Disk> {
        Adf::new(image).map(|image| Disk::from_adf(&image))
    }

    /// A disk on which nothing was ever recorded.
    ///
    // UNDOCUMENTED: what a drive reads from a disk that was never written.
    // Here every track has the nominal length and no flux changes: all bit
    // cells are 0.
    pub fn unformatted() -> Disk {
        Disk {
            tracks: (0..TRACKS)
                .map(|_| MfmTrack::from_bytes(vec![0; NOMINAL_TRACK_BITS / 8]))
                .collect(),
            write_protected: false,
            written: NO_TRACKS,
            image: None,
            changed: NO_TRACKS,
        }
    }

    /// The same disk with the bit cells `cells` as its track `track` (0 to
    /// 159). The track counts as changed against the disk's image
    /// ([`Disk::changed_tracks`]) and not as written
    /// ([`Disk::dirty_tracks`]): this is for a host that puts back what it
    /// has stored, before the disk goes into a drive.
    ///
    /// # Errors
    ///
    /// [`DiskError::NoSuchTrack`] or [`DiskError::TrackTooLong`].
    pub fn with_track(mut self, track: usize, cells: MfmTrack) -> Result<Disk, DiskError> {
        let Some(place) = self.tracks.get_mut(track) else {
            return Err(DiskError::NoSuchTrack { track });
        };
        if cells.bit_len() > MAX_TRACK_BITS {
            return Err(DiskError::TrackTooLong {
                track,
                bits: cells.bit_len(),
            });
        }
        *place = cells;
        self.changed[track / 64] |= 1 << (track % 64);
        Ok(self)
    }

    /// The disk image the disk was made from, by length and CRC-32, or
    /// `None` if it was not made from one. See "Where the disk came from"
    /// above.
    pub fn image_id(&self) -> Option<ImageId> {
        self.image
    }

    /// The tracks that are not, or may not be, the tracks of the disk's
    /// image, in rising order: what a drive recorded on, what
    /// [`Disk::with_track`] put there, and every track of a disk made with
    /// [`Disk::from_tracks`].
    pub fn changed_tracks(&self) -> impl Iterator<Item = usize> + '_ {
        (0..TRACKS).filter(|&track| self.is_changed(track))
    }

    /// Whether track `track` is one of [`Disk::changed_tracks`].
    pub fn is_changed(&self, track: usize) -> bool {
        track < TRACKS && self.changed[track / 64] >> (track % 64) & 1 != 0
    }

    /// Whether the write-protect tab of the disk is open.
    pub fn is_write_protected(&self) -> bool {
        self.write_protected
    }

    /// Opens or closes the write-protect tab. A drive does not record on a
    /// protected disk.
    pub fn set_write_protected(&mut self, protected: bool) {
        self.write_protected = protected;
    }

    /// The bit cells of track `track` (0 to 159), or `None` if there is no
    /// such track.
    pub fn track(&self, track: usize) -> Option<&MfmTrack> {
        self.tracks.get(track)
    }

    /// The tracks that a drive recorded on since they were last marked as
    /// saved, in rising order.
    pub fn dirty_tracks(&self) -> impl Iterator<Item = usize> + '_ {
        (0..TRACKS).filter(|&track| self.is_dirty(track))
    }

    /// Whether a drive recorded on track `track` since it was last marked
    /// as saved.
    pub fn is_dirty(&self, track: usize) -> bool {
        track < TRACKS && self.written[track / 64] >> (track % 64) & 1 != 0
    }

    /// Whether a drive recorded on any track since it was last marked as
    /// saved.
    pub fn has_dirty_tracks(&self) -> bool {
        self.written.iter().any(|&bits| bits != 0)
    }

    /// Forgets that track `track` was written to: the host has stored it.
    pub fn mark_saved(&mut self, track: usize) {
        if track < TRACKS {
            self.written[track / 64] &= !(1 << (track % 64));
        }
    }

    /// Forgets that any track was written to.
    pub fn mark_all_saved(&mut self) {
        self.written = NO_TRACKS;
    }

    /// Decodes track `track` (0 to 159) and says whether it is a standard
    /// track, with its data if it is. `None` if there is no such track.
    ///
    /// The track is searched with `ramona_disk::mfm::decode_track`. It is
    /// standard if all eleven sectors are there with good checksums and with
    /// the number `track` in their headers.
    pub fn track_content(&self, track: usize) -> Option<TrackContent> {
        let cells = self.tracks.get(track)?;
        let number = u8::try_from(track).ok()?;
        let Ok(decoded) = decode_track(cells) else {
            return Some(TrackContent::NonStandard {
                sectors_found: 0,
                sectors_good: 0,
            });
        };
        Some(match decoded.track_data(number) {
            Some(data) => TrackContent::Standard(Box::new(data)),
            None => TrackContent::NonStandard {
                sectors_found: decoded.sectors.len(),
                sectors_good: decoded.good_count(number),
            },
        })
    }

    /// Brings a standard disk image up to date: the data of every written
    /// track that decodes as a standard track is copied to its place in
    /// `image`. A written track that does not decode is named in the report
    /// and its place in the image is not touched.
    ///
    /// Nothing is marked as saved: the host does that with
    /// [`Disk::mark_saved`] once the image is stored. `None`, and no change,
    /// if `image` does not have the size of a standard image.
    pub fn save_dirty_tracks(&self, image: &mut [u8]) -> Option<SaveReport> {
        if image.len() != ADF_SIZE {
            return None;
        }
        let mut report = SaveReport::default();
        for track in self.dirty_tracks() {
            match self.track_content(track) {
                Some(TrackContent::Standard(data)) => {
                    if let Some(place) = image.get_mut(track * TRACK_SIZE..(track + 1) * TRACK_SIZE)
                    {
                        place.copy_from_slice(&data[..]);
                        report.saved.push(track);
                    }
                }
                _ => report.non_standard.push(track),
            }
        }
        Some(report)
    }

    /// The length of track `track` as the rotation counts it: an empty
    /// track counts as a nominal one.
    fn rotation_bits(&self, track: usize) -> u32 {
        match self.tracks.get(track).map(MfmTrack::bit_len) {
            Some(bits) if bits > 0 => bits as u32,
            _ => NOMINAL_TRACK_BITS as u32,
        }
    }
}

// ---------------------------------------------------------------------------
// The disk in a saved state
// ---------------------------------------------------------------------------

impl Disk {
    /// Writes the disk into a saved state: where it came from, and every
    /// track that is not the track of its image. See [`crate::state`].
    pub(crate) fn save_state(&self, w: &mut Writer) {
        let Self {
            tracks,
            write_protected,
            written,
            image,
            changed,
        } = self;
        match image {
            None => w.u8(0),
            Some(image) => {
                w.u8(1);
                image.save_state(w);
            }
        }
        w.bool(*write_protected);
        w.u64s(written);
        w.u64s(changed);
        for track in self.changed_tracks() {
            let Some(cells) = tracks.get(track) else {
                continue;
            };
            match sectors_that_give(cells, track) {
                Some(sectors) => {
                    w.u8(FORM_SECTORS);
                    w.pack(&sectors[..]);
                }
                None => {
                    w.u8(FORM_BIT_CELLS);
                    // A track has at most `MAX_TRACK_BITS` bit cells.
                    w.u32(cells.bit_len() as u32);
                    w.pack(cells.as_bytes());
                }
            }
        }
    }

    /// Reads a disk from a saved state. `base` is the disk as its image
    /// describes it, or an unformatted disk if the state's disk has no
    /// image: the tracks that the state holds take their places on it.
    pub(crate) fn load_state(r: &mut Reader<'_>, base: Disk) -> Result<Disk, StateError> {
        let mut disk = base;
        let Self {
            tracks,
            write_protected,
            written,
            image,
            changed,
        } = &mut disk;
        let stated = match r.u8()? {
            0 => None,
            1 => Some(ImageId::load_state(r)?),
            _ => return Err(StateError::Damaged("a disk comes from nowhere known")),
        };
        ensure(
            stated == *image,
            "a disk does not have the image the list of disks names",
        )?;
        *write_protected = r.bool()?;
        r.u64s(written)?;
        r.u64s(changed)?;
        for (index, (written, changed)) in written.iter().zip(changed.iter()).enumerate() {
            ensure(
                changed & !ALL_TRACKS[index] == 0,
                "a disk has more than 160 tracks",
            )?;
            // A drive notes both when it records.
            ensure(
                written & !changed == 0,
                "a track was written and has not changed",
            )?;
        }
        for (track, place) in tracks.iter_mut().enumerate() {
            if changed[track / 64] >> (track % 64) & 1 == 0 {
                continue;
            }
            *place = match r.u8()? {
                FORM_SECTORS => {
                    let mut sectors = Box::new([0; TRACK_SIZE]);
                    r.unpack(&mut sectors[..])?;
                    // `tracks` has 160 entries: the number fits a byte.
                    encode_track(&sectors, track as u8)
                }
                FORM_BIT_CELLS => {
                    let bits = r.u32()? as usize;
                    ensure(bits <= MAX_TRACK_BITS, "a track is too long")?;
                    let mut bytes = vec![0; bits.div_ceil(8)];
                    r.unpack(&mut bytes)?;
                    MfmTrack::new(bytes, bits).ok_or(StateError::Damaged("a track is too long"))?
                }
                _ => return Err(StateError::Damaged("a track has no known form")),
            };
        }
        Ok(disk)
    }
}

/// The data of the eleven sectors of track `track`, if encoding them the
/// standard way gives exactly the bit cells `cells`: then the sectors say
/// everything about the track, in less than half the room.
///
/// A track that a program wrote is a standard track at most in what it
/// holds: its sectors begin wherever the disk stood when the write began,
/// and its gap holds what the program put there. Such a track is kept as
/// its bit cells.
fn sectors_that_give(cells: &MfmTrack, track: usize) -> Option<Box<[u8; TRACK_SIZE]>> {
    if cells.bit_len() != NOMINAL_TRACK_BITS {
        return None;
    }
    let number = u8::try_from(track).ok()?;
    let sectors = decode_track(cells).ok()?.track_data(number)?;
    (encode_track(&sectors, number) == *cells).then(|| Box::new(sectors))
}

// ---------------------------------------------------------------------------
// The drive
// ---------------------------------------------------------------------------

/// What is connected at one of the four places on the drive cable.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DriveKind {
    /// Nothing. No line is ever pulled low, so the identification reads as
    /// `$0000 0000`: "no drive present" (AHRM, appendix E, "External Disk
    /// Connector Defined Identifications").
    NotConnected,
    /// A standard 3.5 inch drive of 80 cylinders. Its identification is
    /// `$FFFF FFFF` (same list: "Amiga standard 3.25 diskette"; both
    /// appendices print 3.25 where chapter 8 says 3.5 inch).
    Standard35,
}

impl DriveKind {
    /// The 32 bits that the drive sends in identification mode, the most
    /// significant bit first.
    ///
    /// AHRM, appendix E: "$0000 0000 - no drive present. $FFFF FFFF - Amiga
    /// standard 3.25 diskette." A bit that is 1 is a low level on `RDY*`:
    /// "The serial input data is active low and must therefore be inverted
    /// to be consistent with the above table."
    ///
    // UNDOCUMENTED: the manual describes the identification for the
    // external connector only. Here the internal drive answers like an
    // external standard drive.
    pub fn identification(self) -> u32 {
        match self {
            DriveKind::NotConnected => 0x0000_0000,
            DriveKind::Standard35 => 0xFFFF_FFFF,
        }
    }
}

/// What one colour clock did to the disk in a drive.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Rotation {
    /// No bit cell ended, or the motor is off.
    Within,
    /// A bit cell ended: `Drive::read_bit` gives it, `Drive::write_bit`
    /// records over it.
    Cell,
    /// The last bit cell of the track ended, and with it a revolution: the
    /// drive gives its index pulse.
    CellAndIndex,
}

/// One floppy drive: the mechanism, without the controller.
///
/// # The state after power-on
///
/// The motor is off, the drive is not selected, the head is over cylinder
/// 0, side 0 is chosen, the disk stands at the index mark, and the
/// disk-change latch is set (AHRM, appendix E, pin 11: "Drive's change flop
/// is set at power up"). There is no disk in the drive.
///
// UNDOCUMENTED: where the head stands when a drive is switched on. It is
// wherever it was left; here that is cylinder 0.
///
/// # Rotation
///
/// While the motor is on, the disk turns at [`REVOLUTIONS_PER_SECOND`], and
/// the position of the head on the track is kept exactly (see the notes on
/// time in the documentation of this module).
///
// UNDOCUMENTED: how a motor gains and loses speed. Here the disk turns at
// full speed from the colour clock in which the motor is switched on, and
// stands still from the one in which it is switched off. Only `RDY*` shows
// the spin-up time.
//
// UNDOCUMENTED: whether a drive without a disk gives index pulses. AHRM,
// appendix H, says "A selected drive pulses this signal low once for each
// revolution of its motor", and appendix E "once per disk revolution". Here
// the pulses follow the motor, with or without a disk.
//
// UNDOCUMENTED: what the read line carries while the motor is off or the
// drive is empty. Here no bit cells are delivered at all in those states.
///
/// When the head comes over another track (a step, a change of side, a disk
/// put in or taken out), the place on the circumference stays the same: the
/// position is carried over in proportion to the lengths of the two tracks.
/// For two tracks of the same length it does not change at all.
///
// UNDOCUMENTED: how the bit cells of neighbouring tracks lie in relation to
// each other. The proportional rule is the one that needs no further
// assumption: all tracks start at the index mark (see `encode_track` in
// `ramona_disk::mfm`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Drive {
    kind: DriveKind,
    disk: Option<Disk>,

    // The lines as the drive saw them last.
    selected: bool,
    step_line: bool,
    side: u8,

    // The mechanism.
    cylinder: u8,
    motor: bool,
    /// Colour clocks until the motor counts as up to speed.
    spin_up: u32,
    /// Colour clocks until the head has arrived after a step.
    stepping: u32,
    /// The disk-change latch.
    changed: bool,

    // Identification mode.
    /// The bits still to be sent, the next one in the top bit.
    id_register: u32,
    /// The bit that is on `RDY*` now.
    id_line: bool,

    // The rotation: see the notes on time in the module documentation.
    /// Colour clocks per second: what the accumulator counts up to.
    clock: u32,
    /// The length of the track under the head in bit cells, as the rotation
    /// counts it. Never 0.
    track_bits: u32,
    /// What one colour clock adds to the accumulator: `5 * track_bits`.
    increment: u32,
    /// The bit cell that is passing under the head, 0 to `track_bits - 1`.
    cell: u32,
    /// The fraction accumulator: how far the passing cell has passed, in
    /// units of `1 / clock` of a cell. Always less than `clock`.
    accumulator: u32,
}

impl Drive {
    /// A drive as it is after power-on, for a machine with
    /// `ccks_per_second` colour clocks per second.
    ///
    /// The clock must be at least `5 * MAX_TRACK_BITS` (one million), so
    /// that no more than one bit cell passes per colour clock, and less than
    /// 2^31. [`super::DiskController`] checks that.
    pub(super) fn new(kind: DriveKind, ccks_per_second: u32) -> Drive {
        let track_bits = NOMINAL_TRACK_BITS as u32;
        Drive {
            kind,
            disk: None,
            selected: false,
            step_line: false,
            side: 0,
            cylinder: 0,
            motor: false,
            spin_up: 0,
            stepping: 0,
            changed: true,
            id_register: kind.identification(),
            id_line: false,
            clock: ccks_per_second,
            track_bits,
            increment: REVOLUTIONS_PER_SECOND * track_bits,
            cell: 0,
            accumulator: 0,
        }
    }

    /// What is connected here.
    pub fn kind(&self) -> DriveKind {
        self.kind
    }

    /// Whether there is a drive here at all.
    pub fn is_connected(&self) -> bool {
        self.kind != DriveKind::NotConnected
    }

    /// Connects another kind of drive, or none. A drive that is taken away
    /// loses its motor state and its selection; the disk stays where it is.
    pub(super) fn set_kind(&mut self, kind: DriveKind) {
        if kind == self.kind {
            return;
        }
        self.kind = kind;
        self.selected = false;
        self.motor = false;
        self.spin_up = 0;
        self.stepping = 0;
        self.changed = true;
        self.id_register = kind.identification();
        self.id_line = false;
    }

    // -- The disk ----------------------------------------------------------

    /// Puts a disk into the drive and gives back the one that was in it.
    ///
    /// This can happen at any time, also while the motor runs. The
    /// disk-change latch is not cleared by it: that takes a step pulse.
    pub(super) fn insert_disk(&mut self, disk: Disk) -> Option<Disk> {
        let before = self.disk.replace(disk);
        if before.is_some() {
            // One disk was taken out to make room for the other.
            self.changed = true;
        }
        self.track_changed();
        before
    }

    /// Takes the disk out of the drive, at any time.
    ///
    /// AHRM, chapter 8, table 8-5, `DSKCHANGE*`: "The signal goes low
    /// whenever a disk is removed."
    pub(super) fn eject_disk(&mut self) -> Option<Disk> {
        let disk = self.disk.take();
        self.changed = true;
        self.track_changed();
        disk
    }

    /// The disk in the drive.
    pub fn disk(&self) -> Option<&Disk> {
        self.disk.as_ref()
    }

    /// The disk in the drive, for the host: to mark tracks as saved or to
    /// move the write-protect tab.
    pub(super) fn disk_mut(&mut self) -> Option<&mut Disk> {
        self.disk.as_mut()
    }

    /// Whether there is a disk in the drive.
    pub fn has_disk(&self) -> bool {
        self.disk.is_some()
    }

    // -- The lines from the computer ------------------------------------------

    /// Shows the drive the levels of the lines of the drive cable.
    /// `select` is the select line of this drive; the other lines are the
    /// same for all drives. Call it whenever a line changes.
    ///
    /// **Motor.** The motor line is taken over at the moment the drive
    /// becomes selected, and at no other time. AHRM, chapter 8, table 8-5:
    /// "Each drive will latch the motor signal at the time its select signal
    /// turns on. The disk drive motor will stay in this state until the next
    /// time select turns on." Appendix H describes "a D flip-flop, whose D
    /// input is the MTRXD- signal, and whose clock input is activated by the
    /// off-to-on (high-to-low) transition of its SELxB- signal."
    ///
    // UNDOCUMENTED: what the flip-flop takes when the motor line changes in
    // the same write as the select line. The manual promises 1.4
    // microseconds between the two and "All software that selects drives
    // must set up the motor signal before selecting any drives." Here the
    // new level of the motor line counts.
    ///
    /// **Step.** The heads move by one cylinder at the end of a step pulse:
    /// when the step line goes back from low to high while the drive is
    /// selected. AHRM, appendix H: "Pulsed to step the selected drive's
    /// head." The edge is taken from AHRM, chapter 8, figure 8-8 "Amiga
    /// Floppy Disk Access Timing" (page 243): every time in it is measured
    /// from the rising edge of a step pulse, and the select and direction
    /// lines have to be set up 1 microsecond before that edge and held 1
    /// microsecond after it. (Abacus, section 9.4.2, says the opposite:
    /// "During a change from HIGH to LOW, the head moves". The figure of the
    /// manufacturer is followed.)
    ///
    /// At cylinder 0 a step outward is refused. AHRM, chapter 8, table 8-5:
    /// "All new drives must refuse to step outward in this condition."
    ///
    // UNDOCUMENTED: what a step inward does at the innermost cylinder. Here
    // it is refused in the same way, and the head stays at cylinder 79.
    //
    // UNDOCUMENTED: lines that change in the same write as the step line,
    // against the set-up and hold times of figure 8-8. Here the levels of
    // one write are taken together: the selection and the direction of the
    // write that ends the pulse apply.
    ///
    /// **Disk change.** A step pulse clears the disk-change latch if there
    /// is a disk in the drive. AHRM, chapter 8, table 8-5: "It remains low
    /// until a disk is inserted AND a step pulse is received"; appendix E,
    /// pin 11: "Flop is reset when drive is selected and the head stepped,
    /// but only if a disk is installed."
    ///
    // UNDOCUMENTED: whether a pulse that is refused at a stop clears the
    // latch too. Chapter 8 asks for a pulse that "is received", so here it
    // does.
    ///
    /// **Identification.** While the motor is off, each time the drive
    /// becomes selected it puts the next bit of its identification on
    /// `RDY*`, and switching the motor off starts the sequence again. AHRM,
    /// appendix E, "External Disk Connector Identification Mode": "The
    /// transition from motor on to motor off reinitializes the serial shift
    /// register ... enter a loop where SELxB* is driven active, read serial
    /// input data on RDY* (pin 1), and drive SELxB* inactive. Repeat this
    /// loop a total of 32 times ... The most significant bit is received
    /// first." Appendix H gives the same as nine steps, in which the select
    /// pulse that switches the motor off is followed by the 32 pulses that
    /// read.
    ///
    // UNDOCUMENTED: what `RDY*` shows during the select pulse that switches
    // the motor off (here: nothing, the line is high), and what comes after
    // the 32 bits (here: the same 32 bits again).
    pub(super) fn set_lines(&mut self, select: bool, lines: ControlLines) {
        if !self.is_connected() {
            return;
        }
        // "The system drives this signal to all disk drives" (AHRM,
        // appendix H, SIDEB-).
        if lines.side() != self.side {
            self.side = lines.side();
            self.track_changed();
        }
        if select && !self.selected {
            self.latch_motor(lines.motor());
        }
        if select && !lines.step() && self.step_line {
            self.step(lines.steps_outward());
        }
        self.selected = select;
        self.step_line = lines.step();
    }

    /// The lines as they are, for a drive from a saved state: nothing that
    /// the drive does at a change of a line happens.
    pub(super) fn restore_lines(&mut self, select: bool, lines: ControlLines) {
        if !self.is_connected() {
            // As `set_kind` leaves it: no line can change it any more.
            self.selected = false;
            self.motor = false;
            return;
        }
        if lines.side() != self.side {
            self.side = lines.side();
            self.track_changed();
        }
        self.selected = select;
        self.step_line = lines.step();
    }

    /// The motor flip-flop takes over the motor line.
    fn latch_motor(&mut self, on: bool) {
        match (self.motor, on) {
            (false, true) => {
                self.motor = true;
                self.spin_up = spin_up_ccks(self.clock);
            }
            (true, false) => {
                self.motor = false;
                self.spin_up = 0;
                self.id_register = self.kind.identification();
                self.id_line = false;
            }
            (false, false) => {
                // Identification mode: the next bit, the most significant
                // one first.
                self.id_line = self.id_register >> (ID_BITS - 1) != 0;
                self.id_register = self.id_register.rotate_left(1);
            }
            (true, true) => {}
        }
    }

    /// One step pulse.
    fn step(&mut self, outward: bool) {
        if self.disk.is_some() {
            self.changed = false;
        }
        let target = if outward {
            self.cylinder.checked_sub(1)
        } else {
            (self.cylinder < LAST_CYLINDER).then(|| self.cylinder + 1)
        };
        if let Some(cylinder) = target {
            self.cylinder = cylinder;
            self.stepping = HEAD_STEP_CCKS;
            self.track_changed();
        }
    }

    /// The reset line of the drive cable.
    ///
    /// AHRM, appendix H, `DRESB-`: "External disk drives should respond to
    /// DRESB- by shutting off their motor flip-flops and write protecting
    /// themselves"; chapter 8, table 8-5: "All drive motors turn off after
    /// system reset." The write protection lasts as long as the line is
    /// active and leaves no state behind. The head, the disk and the
    /// disk-change latch are not touched by a reset.
    pub(super) fn reset(&mut self) {
        self.selected = false;
        self.step_line = false;
        self.motor = false;
        self.spin_up = 0;
        self.id_register = self.kind.identification();
        self.id_line = false;
    }

    // -- The lines to the computer --------------------------------------------

    /// The status lines that this drive pulls low, as a mask of
    /// [`STATUS_READY`], [`STATUS_TRACK_0`], [`STATUS_PROTECTED`] and
    /// [`STATUS_CHANGE`]. A drive that is not selected pulls none.
    ///
    /// - `RDY*`, motor on: "indicates the selected disk is installed and
    ///   rotating at speed" (AHRM, appendix H). Motor off: the bit of the
    ///   identification that the drive has put out.
    /// - `TK0*`: "A selected drive pulls this signal low whenever its
    ///   read-write head is on track 00" (appendix H).
    /// - `WPRO*`: "A selected drive pulls this signal low whenever it has a
    ///   write-protected diskette installed" (appendix H). An empty drive
    ///   has none installed and leaves the line high.
    /// - `CHNG*`: "A selected drive will drive this signal low whenever its
    ///   internal 'disk change' latch is set. This latch is set when the
    ///   drive is first powered on, or whenever there is no diskette in the
    ///   drive" (appendix H).
    pub fn pulled_low(&self) -> u8 {
        if !self.selected {
            return 0;
        }
        let mut low = 0;
        let ready = if self.motor {
            self.is_ready()
        } else {
            self.id_line
        };
        if ready {
            low |= STATUS_READY;
        }
        if self.cylinder == 0 {
            low |= STATUS_TRACK_0;
        }
        if self.disk.as_ref().is_some_and(Disk::is_write_protected) {
            low |= STATUS_PROTECTED;
        }
        if self.changed {
            low |= STATUS_CHANGE;
        }
        low
    }

    /// Whether the drive is selected.
    pub fn is_selected(&self) -> bool {
        self.selected
    }

    /// Whether the motor is on. It also lights the activity light of the
    /// drive (AHRM, chapter 8, table 8-5).
    pub fn motor_on(&self) -> bool {
        self.motor
    }

    /// Whether the motor is on and up to speed with a disk in the drive.
    ///
    // UNDOCUMENTED: a disk that is put into a drive whose motor has been
    // running for longer than the spin-up time. Here the drive is ready at
    // once.
    pub fn is_ready(&self) -> bool {
        self.motor && self.spin_up == 0 && self.disk.is_some()
    }

    /// Whether the disk-change latch is set.
    pub fn disk_changed(&self) -> bool {
        self.changed
    }

    /// The cylinder the heads are over, 0 (outermost) to 79.
    pub fn cylinder(&self) -> u8 {
        self.cylinder
    }

    /// The side that the side line picks, 0 or 1.
    pub fn side(&self) -> u8 {
        self.side
    }

    /// The number of the track under the chosen head, 0 to 159:
    /// `2 * cylinder + side` (see [`Disk`]).
    pub fn track_number(&self) -> usize {
        2 * usize::from(self.cylinder) + usize::from(self.side)
    }

    /// The number of the bit cell that is passing under the head, counted
    /// from the index mark.
    pub fn bit_position(&self) -> usize {
        self.cell as usize
    }

    /// The length of the track under the head in bit cells, as the rotation
    /// counts it: the nominal length if the drive is empty or the track has
    /// no bit cells.
    pub fn track_bits(&self) -> usize {
        self.track_bits as usize
    }

    // -- Rotation ----------------------------------------------------------

    /// Whether time changes anything in the drive: the motor is on, or the
    /// head is on its way.
    #[inline]
    pub(super) fn is_active(&self) -> bool {
        self.motor || self.stepping != 0
    }

    /// Lets one colour clock pass.
    #[inline]
    pub(super) fn tick(&mut self) -> Rotation {
        if self.stepping != 0 {
            self.stepping -= 1;
        }
        if !self.motor {
            return Rotation::Within;
        }
        if self.spin_up != 0 {
            self.spin_up -= 1;
        }
        self.accumulator += self.increment;
        if self.accumulator < self.clock {
            return Rotation::Within;
        }
        self.accumulator -= self.clock;
        self.cell += 1;
        if self.cell == self.track_bits {
            self.cell = 0;
            Rotation::CellAndIndex
        } else {
            Rotation::Cell
        }
    }

    /// How many colour clocks can pass before the one in which the next bit
    /// cell ends. `u32::MAX` if the motor is off.
    pub(super) fn quiet_ccks(&self) -> u32 {
        if !self.motor {
            return u32::MAX;
        }
        (self.clock - 1 - self.accumulator) / self.increment
    }

    /// Lets `ccks` colour clocks pass at once. The result is the same as
    /// that of as many calls of `tick`, on condition that `ccks` is no more
    /// than `quiet_ccks`: no bit cell may end in that time.
    pub(super) fn skip_quiet(&mut self, ccks: u32) {
        self.stepping = self.stepping.saturating_sub(ccks);
        if !self.motor {
            return;
        }
        debug_assert!(ccks <= self.quiet_ccks());
        self.spin_up = self.spin_up.saturating_sub(ccks);
        self.accumulator += ccks.min(self.quiet_ccks()) * self.increment;
    }

    /// Whether bit cells come from this drive: the motor is on, there is a
    /// disk in it, and the head is not on its way to another cylinder.
    #[inline]
    pub(super) fn delivers_cells(&self) -> bool {
        self.motor && self.stepping == 0 && self.disk.is_some()
    }

    /// The bit cell that ended last. An empty drive reads as 0.
    #[inline]
    pub(super) fn read_bit(&self) -> bool {
        match &self.disk {
            Some(disk) => disk
                .tracks
                .get(self.track_number())
                .is_some_and(|track| track.bit(self.ended_cell())),
            None => false,
        }
    }

    /// Records `bit` over the bit cell that ended last, and notes the track
    /// as written.
    ///
    /// Nothing is recorded on a write-protected disk, and the drive does
    /// not have to be told: the tab of the disk decides. Nothing is recorded
    /// while the motor is off either.
    #[inline]
    pub(super) fn write_bit(&mut self, bit: bool) {
        if !self.delivers_cells() {
            return;
        }
        let track = self.track_number();
        let position = self.ended_cell();
        if let Some(disk) = &mut self.disk
            && !disk.write_protected
            && let Some(cells) = disk.tracks.get_mut(track)
            && !cells.is_empty()
        {
            cells.set_bit(position, bit);
            disk.written[track / 64] |= 1 << (track % 64);
            disk.changed[track / 64] |= 1 << (track % 64);
        }
    }

    /// The number of the bit cell that ended last: the one before the cell
    /// that is passing now.
    #[inline]
    fn ended_cell(&self) -> usize {
        (if self.cell == 0 {
            self.track_bits
        } else {
            self.cell
        }) as usize
            - 1
    }

    /// Another track has come under the head: carries the position over in
    /// proportion to the lengths of the two tracks.
    fn track_changed(&mut self) {
        let bits = match &self.disk {
            Some(disk) => disk.rotation_bits(self.track_number()),
            None => NOMINAL_TRACK_BITS as u32,
        };
        if bits == self.track_bits {
            return;
        }
        // The place on the circumference, in units of which `clock` make a
        // bit cell of the old track.
        let clock = u128::from(self.clock);
        let angle = u128::from(self.cell) * clock + u128::from(self.accumulator);
        let angle = angle * u128::from(bits) / u128::from(self.track_bits);
        self.cell = (angle / clock) as u32;
        self.accumulator = (angle % clock) as u32;
        self.track_bits = bits;
        self.increment = REVOLUTIONS_PER_SECOND * bits;
    }
}

// ---------------------------------------------------------------------------
// The drive in a saved state
// ---------------------------------------------------------------------------

impl Drive {
    /// Writes the mechanism into a saved state. The disk is written apart
    /// from it ([`Disk::save_state`]).
    pub(super) fn save_state(&self, w: &mut Writer) {
        let Self {
            // What is connected follows from the configuration.
            kind: _,
            disk: _,
            selected,
            step_line,
            side,
            cylinder,
            motor,
            spin_up,
            stepping,
            changed,
            id_register,
            id_line,
            // The clock follows from the configuration.
            clock: _,
            // The length of the track follows from the disk and the place
            // of the head.
            track_bits: _,
            increment: _,
            cell,
            accumulator,
        } = self;
        w.bool(*selected);
        w.bool(*step_line);
        w.u8(*side);
        w.u8(*cylinder);
        w.bool(*motor);
        w.u32(*spin_up);
        w.u32(*stepping);
        w.bool(*changed);
        w.u32(*id_register);
        w.bool(*id_line);
        w.u32(*cell);
        w.u32(*accumulator);
    }

    /// Reads the mechanism from a saved state into a drive as it is after
    /// power-on, and puts `disk` into it.
    pub(super) fn load_state(
        &mut self,
        r: &mut Reader<'_>,
        disk: Option<Disk>,
    ) -> Result<(), StateError> {
        let Self {
            kind: _,
            disk: place,
            selected,
            step_line,
            side,
            cylinder,
            motor,
            spin_up,
            stepping,
            changed,
            id_register,
            id_line,
            clock,
            track_bits,
            increment,
            cell,
            accumulator,
        } = self;
        *selected = r.bool()?;
        *step_line = r.bool()?;
        *side = r.u8()?;
        ensure(*side <= 1, "a disk has two sides")?;
        *cylinder = r.u8()?;
        ensure(*cylinder <= LAST_CYLINDER, "a disk has 80 cylinders")?;
        *motor = r.bool()?;
        *spin_up = r.u32()?;
        ensure(
            *spin_up <= spin_up_ccks(*clock),
            "a motor takes too long to spin up",
        )?;
        *stepping = r.u32()?;
        // The time of a step is a constant that is 0 at present.
        #[allow(clippy::absurd_extreme_comparisons)]
        let in_time = *stepping <= HEAD_STEP_CCKS;
        ensure(in_time, "a head takes too long to step")?;
        *changed = r.bool()?;
        *id_register = r.u32()?;
        *id_line = r.bool()?;
        *cell = r.u32()?;
        *accumulator = r.u32()?;
        // As `track_changed` leaves them.
        let track = 2 * usize::from(*cylinder) + usize::from(*side);
        *track_bits = match &disk {
            Some(disk) => disk.rotation_bits(track),
            None => NOMINAL_TRACK_BITS as u32,
        };
        *increment = REVOLUTIONS_PER_SECOND * *track_bits;
        ensure(*cell < *track_bits, "a head is beyond the end of its track")?;
        ensure(
            *accumulator < *clock,
            "a bit cell has passed and was not counted",
        )?;
        *place = disk;
        Ok(())
    }
}

/// The spin-up time in colour clocks, rounded up.
fn spin_up_ccks(ccks_per_second: u32) -> u32 {
    (u64::from(ccks_per_second) * u64::from(SPIN_UP_MILLISECONDS)).div_ceil(1000) as u32
}
