// Which part of the machine's frame buffer is shown, and in which
// proportions (requirement PLAY-3), and how the two fields of an interlaced
// picture become one (PLAY-7). Arithmetic only, tested under Node.
//
// # The frame buffer
//
// 736 pixels by 284 rows, whatever the television standard. A pixel is a
// high-resolution pixel, a row one raster line of one field. Where things
// lie in it is documented in `crates/ramona-core/src/machine/video.rs`:
//
// - Column 0 is the low-resolution position $69 of the display window
//   registers, and there are two columns to a position. The normal display
//   window goes from $81 to $1C1 (Amiga Hardware Reference Manual, chapter
//   3, on the display window): it begins at column 2 × ($81 - $69) = 48 and
//   is 640 columns wide.
// - Row 0 is the first line after vertical blanking: $1D for PAL, $15 for
//   NTSC. The normal window begins at line $2C: that is row 15 for PAL and
//   row 23 for NTSC. It has 256 lines in PAL and 200 in NTSC.
// - A field of 313 (PAL) or 263 (NTSC) lines fills 284 or 242 rows.
//
// `the_normal_window_is_where_the_shell_crops_the_picture` in
// `crates/ramona-wasm/src/session.rs` checks these numbers on the core's own
// picture, for both standards.
//
// # What is shown
//
// Normally the normal display window, 640 by 256 (PAL) or 640 by 200
// (NTSC): what lies around it is the border, which the edges of a monitor
// hide more or less of. A setting shows all of it. Programs that draw into
// the border on purpose need that setting to be seen whole.
//
// # Proportions
//
// They come from the television standards the machines were made for, not
// from any monitor's settings. A picture is 4 wide and 3 high.
//
// PAL: 575 visible lines of 52 microseconds each. Square pixels would take
// 575 × 4/3 pixels per 52 µs, 14.74 million a second. The machine makes
// high-resolution pixels at four times its colour clock of 3,546,895 Hz
// (HRM chapter 3 and Appendix B: such a pixel is 70 ns), 14.19 million a
// second. Each is therefore 14.74 / 14.19 = 1.039 times as wide as it is
// high, where "high" is one line of the whole picture, half a row of a field.
//
// NTSC: 483 visible lines (525 less two field blankings of 21) of 52.66
// microseconds (63.56 less a line blanking of 10.9; ITU-R BT.470, system M).
// Square pixels: 12.23 million a second. The colour clock is 3,579,545 Hz,
// so a high-resolution pixel is 12.23 / 14.32 = 0.854 times as wide as high.
//
// The normal window is so 1.299 times as wide as high in PAL and 1.367
// times in NTSC; with its border the PAL picture is 1.347.

import type { VideoStandard } from '../core/rom-json.ts';

/** How much wider a high-resolution pixel is than half a row is high. */
export const PIXEL_ASPECTS: Readonly<Record<VideoStandard, number>> = {
  pal: ((575 * 4) / 3 / 52e-6) / (4 * 3_546_895),
  ntsc: ((483 * 4) / 3 / 52.66e-6) / (4 * 3_579_545),
};

/** A rectangle of the frame buffer: columns and rows of one field. */
export interface Area {
  x: number;
  y: number;
  width: number;
  height: number;
}

const NORMAL_WINDOW: Readonly<Record<VideoStandard, Area>> = {
  pal: { x: 48, y: 15, width: 640, height: 256 },
  ntsc: { x: 48, y: 23, width: 640, height: 200 },
};

/** The rows a long field fills. */
const FILLED_ROWS: Readonly<Record<VideoStandard, number>> = { pal: 284, ntsc: 242 };

/** The part of a frame buffer of this size that is shown. */
export function shownArea(video: VideoStandard, border: boolean, frameWidth: number, frameHeight: number): Area {
  const normal = NORMAL_WINDOW[video];
  // A frame buffer that the normal window does not fit into is shown whole.
  const fits = normal.x + normal.width <= frameWidth && normal.y + normal.height <= frameHeight;
  if (!border && fits) return normal;
  return { x: 0, y: 0, width: frameWidth, height: fits ? Math.min(FILLED_ROWS[video], frameHeight) : frameHeight };
}

/**
 * Weaves two fields into one picture of twice the rows: the long field in
 * rows 0, 2, 4…, the short one in rows 1, 3, 5… (HRM chapter 3, "Interlaced
 * and Non-Interlaced Modes": the lines of a long field lie above those of
 * the short field that follows).
 */
export function weaveFields(long: Uint8Array, short: Uint8Array, rowBytes: number, rows: number, woven: Uint8ClampedArray): void {
  for (let y = 0; y < rows; y += 1) {
    woven.set(long.subarray(y * rowBytes, (y + 1) * rowBytes), 2 * y * rowBytes);
    woven.set(short.subarray(y * rowBytes, (y + 1) * rowBytes), (2 * y + 1) * rowBytes);
  }
}

/** Whether two fields that followed each other are the two halves of one interlaced picture. */
export function belongTogether(current: { interlace: boolean; longFrame: boolean }, previous: { interlace: boolean; longFrame: boolean } | null): boolean {
  return previous !== null && current.interlace && previous.interlace && previous.longFrame !== current.longFrame;
}
