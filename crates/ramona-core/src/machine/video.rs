//! The picture: Denise's pixels collected into a frame buffer.
//!
//! # Geometry
//!
//! The frame buffer is [`FRAME_WIDTH`] by [`FRAME_HEIGHT`] pixels, each the
//! size of a high-resolution pixel, one row per raster line of a field.
//! Doubling the rows, and weaving the two fields of an interlaced picture,
//! is the business of the host: [`Video::long_frame`] and
//! [`Video::interlace`] tell it what the field was.
//!
//! **Rows.** Row 0 is raster line [`FIRST_VISIBLE_LINE`], the first line
//! after vertical blanking (HRM chapter 3, Table 3-13: "Vertical Blank Stop
//! $1D (29)" for PAL, which leaves 283 lines of a field of 312, the manual's
//! "displayable lines of screen video"). The last row, raster line 312,
//! exists only in the long field of an interlaced picture and is black in a
//! short one. The normal display window, lines `$2C` to `$12B`, is rows 15 to
//! 270.
//!
//! The vertical display window and vertical blanking apply to whole picture
//! lines, not to raster lines as the horizontal counter cuts them: see
//! [`PICTURE_LINE_START_H`](super::PICTURE_LINE_START_H).
//!
//! **Columns.** The buffer is 736 high-resolution pixels wide, which is the
//! manual's "max display pixels 368 (low res)" (Table 3-14: "horizontal
//! blanking actually limits the displayable video to 368 low resolution
//! pixels"). Which 368 they are is derived as follows. The manual puts
//! horizontal blanking at beam counts "$0F to $35" (chapter 2, "Horizontal
//! Beam Position"), which would leave 376 positions; it gives no figure in
//! display window units. The window of 368 is placed so that the normal
//! display window (`$81` to `$1C1`) is in its middle: column 0 is the
//! low-resolution position `$69` (105) in the units of DIWSTRT and SPRxPOS,
//! and column `x` is the position `$69 + x / 2`. The normal window is columns
//! 48 to 687, with 48 columns of border on each side.
//!
//! In terms of Denise's output (see the position convention in
//! [`crate::denise`]): the four pixels of `tick(h)` are columns
//! `4 * (h - 57)` to `4 * (h - 57) + 3`. A picture line begins with
//! `tick($39)` of its raster line and ends with `tick($0D)` of the next one:
//! positions lag the horizontal counter, so the right end of a picture line
//! is drawn while the counter is already in the next line. The colour clocks
//! `$0E` to `$38` are horizontal blanking and are not stored.
//!
//! UNDOCUMENTED: where exactly horizontal blanking begins and ends in display
//! window units, and the first and last line a monitor shows. The choice
//! above is collected in the constants of this module.
//!
//! # Format
//!
//! Four bytes per pixel in the order red, green, blue, alpha, the layout of
//! an HTML canvas `ImageData`. Each component of Denise's 12-bit colour is
//! widened from 4 to 8 bits by multiplying with 17 (see
//! [`crate::denise::rgb12_to_rgb888`]), and the AGA chip has all 8 bits
//! ([`Pixel::fine`](crate::denise::Pixel)); alpha is always 255. Pixels in
//! vertical blanking are black.
//!
//! # SuperHires and programmed scan rates
//!
//! The Enhanced Chip Set has pixels half as wide as a column of this buffer.
//! A column shows the mean of the two SuperHires pixels that share it: see
//! [`crate::denise::superhires`].
//!
//! It can also count other lines and fields than those of PAL and NTSC
//! (BEAMCON0, HTOTAL, VTOTAL; HRM Appendix C). The buffer keeps its size
//! and its place in the units of the beam counters: what a program shows
//! outside of it is cut off, rows and columns the beam does not reach are
//! black, and a field ends when the programmed counter wraps. Such a
//! picture is drawn at the size of a 15 kHz picture and not stretched to
//! the shape a monitor of that mode would give it.
//!
//! # Two buffers
//!
//! Denise draws into one buffer while the host reads the other; they change
//! places when the last picture line of a field is complete, which is at
//! horizontal count `$0E` of line 0 of the next field. So [`Video::frame`]
//! is always a whole field.

use crate::agnus::VideoStandard;
use crate::denise::Pixel;
use crate::state::StateError;
use crate::state::codec::{Reader, Writer, ensure};

/// Width of the frame buffer in pixels (high-resolution pixels).
pub const FRAME_WIDTH: usize = 736;
/// Height of the frame buffer in rows (raster lines of one field).
pub const FRAME_HEIGHT: usize = 284;
/// Bytes per pixel: red, green, blue, alpha.
pub const BYTES_PER_PIXEL: usize = 4;
/// The raster line of row 0 on a PAL machine: the line after vertical
/// blanking (HRM Table 3-13).
pub const FIRST_VISIBLE_LINE: u16 = 29;
/// The horizontal counter of the colour clock whose four pixels are columns
/// 0 to 3. See the module text.
pub const FIRST_VISIBLE_H: u16 = 57;
/// The low-resolution position, in the units of DIWSTRT and SPRxPOS, of
/// column 0: `2 * FIRST_VISIBLE_H - 9`.
pub const FIRST_VISIBLE_POSITION: u16 = 2 * FIRST_VISIBLE_H - crate::denise::timing::POSITION_LAG;

/// Colour clocks of a picture line that are stored.
const VISIBLE_CCKS: u16 = (FRAME_WIDTH / 4) as u16;

/// How many colour clocks at the start of a raster line still belong to
/// the picture line before it: `$00` to `$0D`. Horizontal blanking begins
/// at this count.
pub const TAIL_CCKS: u16 = VISIBLE_CCKS - (crate::agnus::CCK_PER_SHORT_LINE - FIRST_VISIBLE_H);

const BLACK: [u8; 4] = [0, 0, 0, 255];

/// The rows of a field that show bit-planes: the first one, and the one
/// after the last.
///
/// It is a remark about the picture for the host, which can follow a
/// program that puts its picture higher or lower than usual. The machine
/// does not depend on it, so it is not in a saved state (after a state was
/// loaded it is unknown until the next field is complete), and it takes no
/// part in the comparison of two machines.
#[derive(Clone, Copy, Debug, Default)]
struct PictureRows {
    front: Option<(u16, u16)>,
    back: Option<(u16, u16)>,
}

impl PartialEq for PictureRows {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

impl Eq for PictureRows {}

/// The frame buffers and what is known about the fields in them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Video {
    /// The field the host reads.
    front: Vec<u8>,
    /// The field being drawn.
    back: Vec<u8>,
    /// The raster line of row 0.
    first_line: u16,
    /// The raster line before the present one and its length in colour
    /// clocks. The line is `u16::MAX` if there is none (after a reset).
    previous_line: u16,
    previous_line_length: u16,
    /// LOF and LACE of the field in `front`.
    front_long: bool,
    front_interlace: bool,
    /// Fields completed since power-on.
    frames: u64,
    picture_rows: PictureRows,
}

impl Video {
    /// Black buffers.
    pub fn new(standard: VideoStandard) -> Self {
        let mut buffer = vec![0; FRAME_WIDTH * FRAME_HEIGHT * BYTES_PER_PIXEL];
        fill_black(&mut buffer);
        let line = crate::agnus::CCK_PER_SHORT_LINE;
        Self {
            front: buffer.clone(),
            back: buffer,
            first_line: crate::agnus::vertical_blank_stop(standard),
            previous_line: u16::MAX,
            previous_line_length: line,
            front_long: false,
            front_interlace: false,
            frames: 0,
            picture_rows: PictureRows::default(),
        }
    }

    /// The last completed field: [`FRAME_HEIGHT`] rows of [`FRAME_WIDTH`]
    /// pixels of four bytes, red, green, blue, alpha.
    pub fn frame(&self) -> &[u8] {
        &self.front
    }

    /// Whether the field in [`frame`](Self::frame) was a long one (LOF set:
    /// 313 lines on a PAL machine). In an interlaced picture the long and the
    /// short field alternate, and the host weaves them.
    pub fn long_frame(&self) -> bool {
        self.front_long
    }

    /// Whether interlace (BPLCON0 LACE) was on when the field in
    /// [`frame`](Self::frame) ended.
    pub fn interlace(&self) -> bool {
        self.front_interlace
    }

    /// The number of fields completed since power-on.
    pub fn frames(&self) -> u64 {
        self.frames
    }

    /// The rows of the field in [`frame`](Self::frame) that show
    /// bit-planes: the first one, and the one after the last. `None` if
    /// there are none, or if it is not known.
    pub fn picture_rows(&self) -> Option<(u16, u16)> {
        self.picture_rows.front
    }

    /// Bit-planes are fetched on raster line `line`.
    #[inline]
    pub fn picture_line(&mut self, line: u16) {
        let Some(row) = line.checked_sub(self.first_line) else {
            return;
        };
        if usize::from(row) >= FRAME_HEIGHT {
            return;
        }
        let first = self.picture_rows.back.map_or(row, |(first, _)| first);
        self.picture_rows.back = Some((first, row + 1));
    }

    /// The raster line that row 0 shows.
    pub fn first_line(&self) -> u16 {
        self.first_line
    }

    /// Stores the four pixels of the colour clock `h` of raster line `v`.
    #[inline]
    pub fn put(&mut self, v: u16, h: u16, pixels: &[Pixel; 4]) {
        let (line, column) = if h >= FIRST_VISIBLE_H {
            (v, h - FIRST_VISIBLE_H)
        } else if h < TAIL_CCKS {
            // The right end of the picture line before. (A line that the
            // ECS beam registers make shorter than the left edge of the
            // buffer has no such end.)
            let Some(column) = (h + self.previous_line_length).checked_sub(FIRST_VISIBLE_H) else {
                return;
            };
            (self.previous_line, column)
        } else {
            return;
        };
        let row = usize::from(line.wrapping_sub(self.first_line));
        if row >= FRAME_HEIGHT || column >= VISIBLE_CCKS {
            return;
        }
        let at = (row * FRAME_WIDTH + usize::from(column) * 4) * BYTES_PER_PIXEL;
        let out = &mut self.back[at..at + 4 * BYTES_PER_PIXEL];
        let (out, _) = out.as_chunks_mut::<BYTES_PER_PIXEL>();
        for (bytes, pixel) in out.iter_mut().zip(pixels) {
            *bytes = rgba(*pixel);
        }
    }

    /// Raster line `line` of `length` colour clocks has ended. Its picture
    /// line goes on for the first colour clocks of the next raster line.
    #[inline]
    pub fn line_ended(&mut self, line: u16, length: u16) {
        self.previous_line = line;
        self.previous_line_length = length;
    }

    /// The length in colour clocks of the last line that has ended.
    pub fn previous_line_length(&self) -> u16 {
        self.previous_line_length
    }

    /// The beam was set back to the start of a field by a reset: the first
    /// colour clocks of the line belong to no picture line.
    pub fn no_line_before(&mut self) {
        self.previous_line = u16::MAX;
    }

    /// The last picture line of a field of `lines` raster lines is
    /// complete: hands the picture to the host. The rows of lines the field
    /// did not have are black.
    pub fn frame_ended(&mut self, lines: u16, long_frame: bool, interlace: bool) {
        let rows = usize::from(lines.saturating_sub(self.first_line)).min(FRAME_HEIGHT);
        fill_black(&mut self.back[rows * FRAME_WIDTH * BYTES_PER_PIXEL..]);
        std::mem::swap(&mut self.front, &mut self.back);
        self.front_long = long_frame;
        self.front_interlace = interlace;
        self.picture_rows.front = self.picture_rows.back.take();
        self.frames += 1;
    }
}

// ----- A saved state -----

/// The most fields a machine has completed: more than it does in a
/// hundred million years, and far from the end of the counter.
const FRAMES_LIMIT: u64 = 1 << 62;

/// In a run of pixels of a saved state: the count field that says that the
/// length of the run follows.
const LONG_RUN: u16 = 15;

impl Video {
    /// Writes the two frame buffers into a saved state, as runs of pixels
    /// of one colour.
    ///
    /// A run is a word: the twelve bits of the colour, and in the top four
    /// bits the length of the run minus one. If those four bits are all
    /// set, a number of variable length follows, and the run is that much
    /// longer than sixteen pixels. The complete field is one sequence of
    /// runs. The field in progress is written row by row: a byte 0 if the
    /// row equals the row of the complete field, or a byte 1 and the runs
    /// of the row.
    pub(crate) fn save_state(&self, w: &mut Writer) {
        let Self {
            front,
            back,
            // The first row follows from the television standard.
            first_line: _,
            previous_line,
            previous_line_length,
            front_long,
            front_interlace,
            frames,
            picture_rows: _,
        } = self;
        w.u16(*previous_line);
        w.u16(*previous_line_length);
        w.bool(*front_long);
        w.bool(*front_interlace);
        w.u64(*frames);
        write_fields(w, front, back, Half::Upper);
    }

    /// AGA: writes the lower four bits of each component of the two frame
    /// buffers, in the form that [`save_state`](Self::save_state) has for
    /// the upper four.
    pub(crate) fn save_fine(&self, w: &mut Writer) {
        write_fields(w, &self.front, &self.back, Half::Lower);
    }

    /// Reads what [`save_fine`](Self::save_fine) wrote, after the rest.
    pub(crate) fn load_fine(&mut self, r: &mut Reader<'_>) -> Result<(), StateError> {
        read_fields(r, &mut self.front, &mut self.back, Half::Lower)
    }

    /// Reads the two frame buffers from a saved state.
    pub(crate) fn load_state(&mut self, r: &mut Reader<'_>) -> Result<(), StateError> {
        let Self {
            front,
            back,
            first_line: _,
            previous_line,
            previous_line_length,
            front_long,
            front_interlace,
            frames,
            picture_rows,
        } = self;
        *picture_rows = PictureRows::default();
        *previous_line = r.u16()?;
        *previous_line_length = r.u16()?;
        // `put` adds it to a horizontal count.
        ensure(
            (1..=0x0100).contains(previous_line_length),
            "a line has an impossible length",
        )?;
        *front_long = r.bool()?;
        *front_interlace = r.bool()?;
        *frames = r.u64()?;
        ensure(*frames < FRAMES_LIMIT, "more fields than there is time for")?;
        read_fields(r, front, back, Half::Upper)
    }
}

/// Which four bits of each component a sequence of runs holds.
#[derive(Clone, Copy)]
enum Half {
    /// The upper ones. For every chip but the AGA one the lower ones are the
    /// same, and they are set with them.
    Upper,
    /// The lower ones.
    Lower,
}

impl Half {
    /// The twelve bits of a pixel.
    fn of(self, pixel: &[u8; BYTES_PER_PIXEL]) -> u16 {
        let part = |component: u8| match self {
            Self::Upper => u16::from(component >> 4),
            Self::Lower => u16::from(component & 0xF),
        };
        part(pixel[0]) << 8 | part(pixel[1]) << 4 | part(pixel[2])
    }

    /// Puts twelve bits into pixels.
    fn put(self, pixels: &mut [[u8; BYTES_PER_PIXEL]], colour: u16) {
        let parts = [8, 4, 0].map(|at| (colour >> at & 0xF) as u8);
        match self {
            Self::Upper => {
                let [red, green, blue] = parts.map(|part| part * 17);
                pixels.fill([red, green, blue, 255]);
            }
            Self::Lower => {
                for pixel in pixels {
                    for (component, part) in pixel.iter_mut().zip(parts) {
                        *component = *component & 0xF0 | part;
                    }
                }
            }
        }
    }
}

/// Writes one half of both fields. See [`Video::save_state`].
fn write_fields(w: &mut Writer, front: &[u8], back: &[u8], half: Half) {
    write_runs(w, front, half);
    let row = FRAME_WIDTH * BYTES_PER_PIXEL;
    for (back, front) in back.chunks_exact(row).zip(front.chunks_exact(row)) {
        if back == front {
            w.u8(0);
        } else {
            w.u8(1);
            write_runs(w, back, half);
        }
    }
}

/// Reads one half of both fields.
fn read_fields(
    r: &mut Reader<'_>,
    front: &mut [u8],
    back: &mut [u8],
    half: Half,
) -> Result<(), StateError> {
    read_runs(r, front, half)?;
    let row = FRAME_WIDTH * BYTES_PER_PIXEL;
    for (back, front) in back.chunks_exact_mut(row).zip(front.chunks_exact(row)) {
        match r.u8()? {
            0 => back.copy_from_slice(front),
            1 => read_runs(r, back, half)?,
            _ => {
                return Err(StateError::Damaged(
                    "a row of the picture has no known form",
                ));
            }
        }
    }
    Ok(())
}

/// Writes pixels as runs of one colour. See [`Video::save_state`].
fn write_runs(w: &mut Writer, bytes: &[u8], half: Half) {
    let (mut pixels, _) = bytes.as_chunks::<BYTES_PER_PIXEL>();
    while let Some(first) = pixels.first() {
        let colour = half.of(first);
        let run = pixels
            .iter()
            .take_while(|pixel| half.of(pixel) == colour)
            .count();
        match u16::try_from(run - 1) {
            Ok(count) if count < LONG_RUN => w.u16(colour | count << 12),
            _ => {
                w.u16(colour | LONG_RUN << 12);
                w.variable((run - 1 - usize::from(LONG_RUN)) as u64);
            }
        }
        pixels = &pixels[run..];
    }
}

/// Reads runs of pixels until `bytes` is full. See [`Video::save_state`].
fn read_runs(r: &mut Reader<'_>, bytes: &mut [u8], half: Half) -> Result<(), StateError> {
    let (mut pixels, _) = bytes.as_chunks_mut::<BYTES_PER_PIXEL>();
    while !pixels.is_empty() {
        let word = r.u16()?;
        let mut run = usize::from(word >> 12) + 1;
        if word >> 12 == LONG_RUN {
            // Checked against what is left before it is added: no sum
            // here can overflow.
            let more = r.variable()?;
            ensure(
                more <= pixels.len() as u64,
                "a run of pixels is longer than the picture",
            )?;
            run += more as usize;
        }
        let (now, later) = pixels.split_at_mut_checked(run).ok_or(StateError::Damaged(
            "a run of pixels is longer than the picture",
        ))?;
        half.put(now, word & 0x0FFF);
        pixels = later;
    }
    Ok(())
}

fn fill_black(bytes: &mut [u8]) {
    let (pixels, _) = bytes.as_chunks_mut::<BYTES_PER_PIXEL>();
    pixels.fill(BLACK);
}

/// The four bytes of a pixel.
#[inline]
fn rgba(pixel: Pixel) -> [u8; 4] {
    if pixel.blank {
        BLACK
    } else {
        // Without the AGA chip `fine` is the same twelve bits, and each
        // component is its four bits times 17.
        let component = |at: u16| ((pixel.rgb >> at & 0xF) << 4 | pixel.fine >> at & 0xF) as u8;
        [component(8), component(4), component(0), 255]
    }
}
