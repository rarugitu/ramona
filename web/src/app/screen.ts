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
// simply shown twice as high. With interlace, the last two fields are woven
// into one picture of twice the rows (`weaveFields` in `picture-area.ts`).
//
// # What is shown, and its proportions
//
// Normally the normal display window, without the border around it, moved up
// or down for a program that puts its picture elsewhere; see
// `picture-area.ts` for both standards' numbers and where they come from.
//
// # Scaling
//
// See `Scaling` in `play-settings.ts`. For "sharp" the picture is first
// enlarged by whole numbers without blending and then reduced to its final
// size with blending: pixels keep hard edges and even widths at any size.
// Drawing is plain Canvas 2D; at these sizes it costs far less than a field
// of emulation.

import { STATUS_LEN, statusField } from '../core/machine-json.ts';
import type { VideoStandard } from '../core/rom-json.ts';
import { AreaFollower, belongTogether, PIXEL_ASPECTS, shownArea, weaveFields, type Area } from './picture-area.ts';
import type { Scaling } from './play-settings.ts';

/** How much wider a high-resolution pixel is than half a row is high, on a PAL machine. */
export const PIXEL_ASPECT = PIXEL_ASPECTS.pal;

/** The most the picture is enlarged before it is reduced to its final size. */
const MAX_PRESCALE = 4;

/**
 * The share of the window's height the picture may take when it is not full
 * screen. In the smallest window the app is designed for, 1024 by 768, three
 * quarters are 576 CSS pixels: just enough for the picture's 568 rows at one
 * to one, its border included.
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
 * Fits a picture of `frameWidth` pixels by `frameHeight` rows into a space of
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
  pixelAspect: number = PIXEL_ASPECT,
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
  const aspect = (frameWidth * pixelAspect) / rows;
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
  #video: VideoStandard = 'pal';
  #border = false;
  readonly #follower = new AreaFollower();
  readonly #reserved: () => number;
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
   * no more use for. `reserved` says how much of the frame's height other
   * things need in full screen.
   */
  constructor(canvas: HTMLCanvasElement, frame: HTMLElement, recycle: (buffer: ArrayBuffer) => void, reserved: () => number = () => 0) {
    this.#reserved = reserved;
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
  setFrameSize(width: number, height: number, video: VideoStandard = 'pal'): void {
    this.#frameWidth = width;
    this.#frameHeight = height;
    this.#video = video;
    this.#follower.clear();
    this.clear();
    this.fit();
  }

  setScaling(scaling: Scaling): void {
    if (scaling === this.#scaling) return;
    this.#scaling = scaling;
    this.fit();
  }

  /** Whether the border around the normal display window is shown. */
  setBorder(border: boolean): void {
    if (border === this.#border) return;
    this.#border = border;
    this.fit();
  }

  /** The part of the frame buffer that is shown. */
  get area(): Area {
    return shownArea(this.#video, this.#border, this.#frameWidth, this.#frameHeight, this.#follower.rows);
  }

  /** A field arrived: the picture, with the status block behind it. */
  push(buffer: ArrayBuffer): void {
    if (buffer.byteLength !== this.#frameWidth * this.#frameHeight * 4 + STATUS_LEN) {
      // A field of a machine that is gone.
      this.#recycle(buffer);
      return;
    }
    const { rows, ...kind } = statusField(new DataView(buffer, buffer.byteLength - STATUS_LEN, STATUS_LEN));
    if (this.#previous !== null) this.#recycle(this.#previous.buffer);
    this.#previous = this.#current;
    this.#current = { buffer, ...kind };
    if (this.#follower.take(rows)) this.fit();
    else this.#invalidate();
  }

  /** A copy of the latest field, its border included, or `null` while the machine is off. */
  field(): { pixels: ArrayBuffer; width: number; height: number } | null {
    if (this.#current === null) return null;
    return {
      pixels: this.#current.buffer.slice(0, this.#frameWidth * this.#frameHeight * 4),
      width: this.#frameWidth,
      height: this.#frameHeight,
    };
  }

  /**
   * The picture as it is shown now, for a file (requirement PLAY-9): the
   * same part of it, at the machine's own size with every line of a field
   * twice as high, whatever the size on the screen. `null` while the machine
   * is off.
   */
  picture(): HTMLCanvasElement | null {
    if (this.#current === null) return null;
    const source = this.#source(this.#current);
    const area = this.area;
    const double = source.height / this.#frameHeight;
    const canvas = document.createElement('canvas');
    canvas.width = area.width;
    canvas.height = area.height * 2;
    const context = canvas.getContext('2d');
    if (context === null) return null;
    context.imageSmoothingEnabled = false;
    context.drawImage(source, area.x, area.y * double, area.width, area.height * double, 0, 0, canvas.width, canvas.height);
    return canvas;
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
    const spaceHeight = full ? Math.max(1, frame.clientHeight - this.#reserved()) : Math.max(160, window.innerHeight * WINDOW_SHARE);
    if (spaceWidth <= 0) return;
    const area = this.area;
    const fit = fitPicture(
      area.width,
      area.height,
      spaceWidth,
      spaceHeight,
      window.devicePixelRatio || 1,
      this.#scaling,
      PIXEL_ASPECTS[this.#video],
    );
    const canvas = this.#canvas;
    if (canvas.width !== fit.width || canvas.height !== fit.height) {
      canvas.width = fit.width;
      canvas.height = fit.height;
    }
    canvas.style.width = `${fit.cssWidth}px`;
    canvas.style.height = `${fit.cssHeight}px`;
    canvas.dataset['area'] = `${area.x},${area.y},${area.width},${area.height}`;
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
    if (previous !== null && belongTogether(current, previous)) {
      const canvas = this.#sourceCanvas('woven', height * 2);
      if (this.#woven === null || this.#woven.width !== width || this.#woven.height !== height * 2) {
        this.#woven = new ImageData(width, height * 2);
      }
      const long = new Uint8Array(current.longFrame ? current.buffer : previous.buffer, 0, bytes);
      const short = new Uint8Array(current.longFrame ? previous.buffer : current.buffer, 0, bytes);
      weaveFields(long, short, width * 4, height, this.#woven.data);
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
    const area = this.area;
    // A woven picture has two rows for each row of a field.
    const double = source.height / this.#frameHeight;
    const from = { x: area.x, y: area.y * double, width: area.width, height: area.height * double };
    const timesX = width / from.width;
    const timesY = height / from.height;
    this.#canvas.dataset['woven'] = String(double === 2);
    if (this.#scaling === 'smooth') {
      context.imageSmoothingEnabled = true;
      context.drawImage(source, from.x, from.y, from.width, from.height, 0, 0, width, height);
    } else if (Number.isInteger(timesX) && Number.isInteger(timesY)) {
      context.imageSmoothingEnabled = false;
      context.drawImage(source, from.x, from.y, from.width, from.height, 0, 0, width, height);
    } else {
      const enlarged = (this.#enlarged ??= document.createElement('canvas'));
      const wide = from.width * Math.min(MAX_PRESCALE, Math.max(1, Math.ceil(timesX)));
      const high = from.height * Math.min(MAX_PRESCALE, Math.max(1, Math.ceil(timesY)));
      if (enlarged.width !== wide || enlarged.height !== high) {
        enlarged.width = wide;
        enlarged.height = high;
      }
      const large = enlarged.getContext('2d');
      if (large !== null) {
        large.imageSmoothingEnabled = false;
        large.drawImage(source, from.x, from.y, from.width, from.height, 0, 0, wide, high);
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

export function somethingFillsTheScreen(): boolean {
  const page = document as FullScreenDocument;
  return (page.fullscreenElement ?? page.webkitFullscreenElement ?? null) !== null;
}

/** Ends full screen, if anything fills the display. */
export function leaveFullScreen(): void {
  const page = document as FullScreenDocument;
  if (!somethingFillsTheScreen()) return;
  if (typeof page.exitFullscreen === 'function') void page.exitFullscreen().catch(() => undefined);
  else page.webkitExitFullscreen?.();
}

/** Makes an element fill the display, or ends that. Call this from a click or a key press. */
export function toggleFullScreen(element: HTMLElement): void {
  const candidate = element as FullScreenElement;
  if (isFullScreen(element)) leaveFullScreen();
  else if (typeof candidate.requestFullscreen === 'function') {
    void candidate.requestFullscreen().catch(() => undefined);
  } else {
    candidate.webkitRequestFullscreen?.();
  }
}
