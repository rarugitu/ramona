// The picture of the emulated machine on a canvas.
//
// # What arrives
//
// One field at a time: 736 pixels by 284 rows, four bytes per pixel, with
// the machine's status block behind it (see `../emu/protocol.ts`). A pixel
// of the frame buffer is a high-resolution pixel, half a low-resolution
// one; a row is one raster line of one field.
//
// # Rows
//
// A television shows a field in every second line of its picture. Without
// interlace the machine draws the same lines in every field, so each row is
// simply shown twice as high. With interlace, a long field holds the lines
// that lie above those of the short field that follows (Amiga Hardware
// Reference Manual, chapter 3, "Interlaced and Non-Interlaced Modes"), and
// the last two fields are woven into one picture of twice the rows: the
// long field in rows 0, 2, 4…, the short one in rows 1, 3, 5….
//
// # Proportions
//
// The picture is shown 1.347 times as wide as it is high. The figure comes
// from the television standard the machine was made for, not from any
// monitor's settings: a PAL picture is 4 wide and 3 high and has 575 visible
// lines, each of which is visible for 52 microseconds. Square pixels would
// therefore take 575 × 4/3 pixels per 52 µs, which is 14.74 million a
// second. The machine makes high-resolution pixels at four times its colour
// clock of 3,546,895 Hz (HRM chapter 3 and Appendix B: a high-resolution
// pixel is 70 ns), 14.19 million a second. Each is therefore
// 14.74 / 14.19 = 1.039 times as wide as it is high, where "high" is one
// line of the whole 575-line picture, half a row of a field. 736 pixels by
// 568 half-rows give 736 × 1.039 : 568 = 1.347.
//
// # Scaling
//
// See `Scaling` in `play-settings.ts`. For "sharp" the picture is first
// enlarged by whole numbers without blending and then reduced to its final
// size with blending: pixels keep hard edges and even widths at any size.
// Drawing is plain Canvas 2D; at these sizes it costs far less than a field
// of emulation.

import { STATUS_LEN, statusField } from '../core/machine-json.ts';
import type { Scaling } from './play-settings.ts';

/** How much wider a high-resolution pixel is than half a row is high: see above. */
export const PIXEL_ASPECT = ((575 * 4) / 3 / 52e-6) / (4 * 3_546_895);

/** The most the picture is enlarged before it is reduced to its final size. */
const MAX_PRESCALE = 4;

/**
 * The share of the window's height the picture may take when it is not full
 * screen. In the smallest window the app is designed for, 1024 by 768, three
 * quarters are 576 CSS pixels: just enough for the picture's 568 rows at one
 * to one.
 */
const WINDOW_SHARE = 0.75;

interface Field {
  buffer: ArrayBuffer;
  interlace: boolean;
  longFrame: boolean;
}

/** The size of the canvas in CSS pixels and in the display's pixels. */
export interface Fit {
  cssWidth: number;
  cssHeight: number;
  width: number;
  height: number;
}

/**
 * Fits a picture of `frameWidth` by `frameHeight` rows into a space of
 * `spaceWidth` by `spaceHeight` CSS pixels on a display with `ratio`
 * pixels per CSS pixel. No browser interface is used, so this is tested
 * under Node.
 */
export function fitPicture(
  frameWidth: number,
  frameHeight: number,
  spaceWidth: number,
  spaceHeight: number,
  ratio: number,
  scaling: Scaling,
): Fit {
  const rows = frameHeight * 2;
  if (scaling === 'whole') {
    // Every pixel n display pixels wide, every row 2n high.
    const n = Math.floor(Math.min((spaceWidth * ratio) / frameWidth, (spaceHeight * ratio) / rows));
    if (n >= 1) {
      return { cssWidth: (frameWidth * n) / ratio, cssHeight: (rows * n) / ratio, width: frameWidth * n, height: rows * n };
    }
    // Too little room for even one to one: fit it like the other kinds.
  }
  const aspect = (frameWidth * PIXEL_ASPECT) / rows;
  const cssWidth = Math.max(1, Math.floor(Math.min(spaceWidth, spaceHeight * aspect)));
  const cssHeight = Math.max(1, Math.round(cssWidth / aspect));
  return { cssWidth, cssHeight, width: Math.round(cssWidth * ratio), height: Math.round(cssHeight * ratio) };
}

export class Screen {
  readonly #canvas: HTMLCanvasElement;
  readonly #frame: HTMLElement;
  readonly #context: CanvasRenderingContext2D;
  readonly #recycle: (buffer: ArrayBuffer) => void;
  #frameWidth = 736;
  #frameHeight = 284;
  #scaling: Scaling = 'sharp';
  #current: Field | null = null;
  #previous: Field | null = null;
  #dirty = false;
  #scheduled = false;
  #drawn = 0;
  /** One field, as it arrived. */
  #fieldCanvas: HTMLCanvasElement | null = null;
  /** Two fields woven into one picture. */
  #wovenCanvas: HTMLCanvasElement | null = null;
  #woven: ImageData | null = null;
  /** The picture enlarged by whole numbers. */
  #enlarged: HTMLCanvasElement | null = null;

  /**
   * `frame` is the element whose width, and in full screen whose height,
   * the picture has to fit into. `recycle` takes the buffers the screen has
   * no more use for.
   */
  constructor(canvas: HTMLCanvasElement, frame: HTMLElement, recycle: (buffer: ArrayBuffer) => void) {
    const context = canvas.getContext('2d', { alpha: false });
    if (context === null) throw new Error('This browser gives the page no canvas to draw on.');
    this.#canvas = canvas;
    this.#frame = frame;
    this.#context = context;
    this.#recycle = recycle;
    if (typeof ResizeObserver !== 'undefined') new ResizeObserver(() => this.fit()).observe(frame);
    window.addEventListener('resize', () => this.fit());
    this.fit();
  }

  /** How many pictures were drawn: for the tests. */
  get drawn(): number {
    return this.#drawn;
  }

  /** The size of the fields that will arrive. Forgets the fields of another machine. */
  setFrameSize(width: number, height: number): void {
    this.#frameWidth = width;
    this.#frameHeight = height;
    this.clear();
    this.fit();
  }

  setScaling(scaling: Scaling): void {
    if (scaling === this.#scaling) return;
    this.#scaling = scaling;
    this.fit();
  }

  /** A field arrived: the picture, with the status block behind it. */
  push(buffer: ArrayBuffer): void {
    if (buffer.byteLength !== this.#frameWidth * this.#frameHeight * 4 + STATUS_LEN) {
      // A field of a machine that is gone.
      this.#recycle(buffer);
      return;
    }
    const kind = statusField(new DataView(buffer, buffer.byteLength - STATUS_LEN, STATUS_LEN));
    if (this.#previous !== null) this.#recycle(this.#previous.buffer);
    this.#previous = this.#current;
    this.#current = { buffer, ...kind };
    this.#invalidate();
  }

  /** Forgets the fields and shows black: the machine is off. */
  clear(): void {
    // The buffers are not handed back: the worker has no use for those of a machine that is off.
    this.#current = null;
    this.#previous = null;
    this.#invalidate();
  }

  /** Works out the size of the canvas anew: the space or the scaling changed. */
  fit(): void {
    const frame = this.#frame;
    const full = isFullScreen(frame);
    const spaceWidth = frame.clientWidth;
    const spaceHeight = full ? frame.clientHeight : Math.max(160, window.innerHeight * WINDOW_SHARE);
    if (spaceWidth <= 0) return;
    const fit = fitPicture(
      this.#frameWidth,
      this.#frameHeight,
      spaceWidth,
      spaceHeight,
      window.devicePixelRatio || 1,
      this.#scaling,
    );
    const canvas = this.#canvas;
    if (canvas.width !== fit.width || canvas.height !== fit.height) {
      canvas.width = fit.width;
      canvas.height = fit.height;
    }
    canvas.style.width = `${fit.cssWidth}px`;
    canvas.style.height = `${fit.cssHeight}px`;
    this.#invalidate();
  }

  #invalidate(): void {
    this.#dirty = true;
    if (this.#scheduled) return;
    this.#scheduled = true;
    requestAnimationFrame(() => {
      this.#scheduled = false;
      if (!this.#dirty) return;
      this.#dirty = false;
      this.#draw();
    });
  }

  #sourceCanvas(which: 'field' | 'woven', height: number): HTMLCanvasElement {
    let canvas = which === 'field' ? this.#fieldCanvas : this.#wovenCanvas;
    if (canvas === null) {
      canvas = document.createElement('canvas');
      if (which === 'field') this.#fieldCanvas = canvas;
      else this.#wovenCanvas = canvas;
    }
    if (canvas.width !== this.#frameWidth || canvas.height !== height) {
      canvas.width = this.#frameWidth;
      canvas.height = height;
    }
    return canvas;
  }

  /** The picture to show, at the machine's own size. */
  #source(current: Field): HTMLCanvasElement {
    const width = this.#frameWidth;
    const height = this.#frameHeight;
    const bytes = width * height * 4;
    const previous = this.#previous;
    if (current.interlace && previous !== null && previous.interlace && previous.longFrame !== current.longFrame) {
      const canvas = this.#sourceCanvas('woven', height * 2);
      if (this.#woven === null || this.#woven.width !== width || this.#woven.height !== height * 2) {
        this.#woven = new ImageData(width, height * 2);
      }
      const long = new Uint8Array(current.longFrame ? current.buffer : previous.buffer, 0, bytes);
      const short = new Uint8Array(current.longFrame ? previous.buffer : current.buffer, 0, bytes);
      const woven = this.#woven.data;
      const row = width * 4;
      for (let y = 0; y < height; y += 1) {
        woven.set(long.subarray(y * row, (y + 1) * row), 2 * y * row);
        woven.set(short.subarray(y * row, (y + 1) * row), (2 * y + 1) * row);
      }
      canvas.getContext('2d')?.putImageData(this.#woven, 0, 0);
      return canvas;
    }
    const canvas = this.#sourceCanvas('field', height);
    // A view of the buffer, not a copy.
    const image = new ImageData(new Uint8ClampedArray(current.buffer, 0, bytes), width, height);
    canvas.getContext('2d')?.putImageData(image, 0, 0);
    return canvas;
  }

  #draw(): void {
    const context = this.#context;
    const { width, height } = this.#canvas;
    const current = this.#current;
    if (current === null) {
      context.fillStyle = '#000';
      context.fillRect(0, 0, width, height);
      return;
    }
    const source = this.#source(current);
    const timesX = width / source.width;
    const timesY = height / source.height;
    if (this.#scaling === 'smooth') {
      context.imageSmoothingEnabled = true;
      context.drawImage(source, 0, 0, width, height);
    } else if (Number.isInteger(timesX) && Number.isInteger(timesY)) {
      context.imageSmoothingEnabled = false;
      context.drawImage(source, 0, 0, width, height);
    } else {
      const enlarged = (this.#enlarged ??= document.createElement('canvas'));
      const wide = source.width * Math.min(MAX_PRESCALE, Math.max(1, Math.ceil(timesX)));
      const high = source.height * Math.min(MAX_PRESCALE, Math.max(1, Math.ceil(timesY)));
      if (enlarged.width !== wide || enlarged.height !== high) {
        enlarged.width = wide;
        enlarged.height = high;
      }
      const large = enlarged.getContext('2d');
      if (large !== null) {
        large.imageSmoothingEnabled = false;
        large.drawImage(source, 0, 0, wide, high);
        context.imageSmoothingEnabled = true;
        context.drawImage(enlarged, 0, 0, width, height);
      }
    }
    this.#drawn += 1;
    this.#canvas.dataset['drawn'] = String(this.#drawn);
  }
}

type FullScreenDocument = Document & { webkitFullscreenElement?: Element | null; webkitExitFullscreen?: () => void };
type FullScreenElement = HTMLElement & { webkitRequestFullscreen?: () => void };

export function fullScreenSupported(element: HTMLElement): boolean {
  const candidate = element as FullScreenElement;
  return typeof candidate.requestFullscreen === 'function' || typeof candidate.webkitRequestFullscreen === 'function';
}

export function isFullScreen(element: HTMLElement): boolean {
  const page = document as FullScreenDocument;
  return (page.fullscreenElement ?? page.webkitFullscreenElement ?? null) === element;
}

/** Makes an element fill the display, or ends that. Call this from a click or a key press. */
export function toggleFullScreen(element: HTMLElement): void {
  const page = document as FullScreenDocument;
  const candidate = element as FullScreenElement;
  if (isFullScreen(element)) {
    if (typeof page.exitFullscreen === 'function') void page.exitFullscreen().catch(() => undefined);
    else page.webkitExitFullscreen?.();
  } else if (typeof candidate.requestFullscreen === 'function') {
    void candidate.requestFullscreen().catch(() => undefined);
  } else {
    candidate.webkitRequestFullscreen?.();
  }
}
