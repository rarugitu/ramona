// The small picture of a saved state (requirement SAVE-2): made from the
// machine's picture at the moment of saving, kept as a PNG file, and drawn
// on a canvas.
//
// A stored picture is drawn on a canvas and not shown through an `<img>`
// element, because the page's content security policy lets images come
// from the app's own address only: bytes out of the browser's storage have
// no address there.

import { MAX_PICTURE_SIDE, pngSize } from '../shared/png-size.ts';

/** The size of a picture: a quarter of the machine's picture each way. */
export const PICTURE_WIDTH = 184;
export const PICTURE_HEIGHT = 142;
/** The most bytes a picture may have. One that is larger even at half the size is not kept. */
export const MAX_PICTURE = 96 * 1024;

/** A canvas as a picture file, or `null` if the browser cannot make one. */
export function encodePicture(canvas: HTMLCanvasElement, type: 'image/png' | 'image/jpeg' = 'image/png', quality?: number): Promise<Uint8Array<ArrayBuffer> | null> {
  return new Promise((resolve) => {
    try {
      canvas.toBlob((blob) => {
        if (blob === null) resolve(null);
        else blob.arrayBuffer().then((buffer) => resolve(new Uint8Array(buffer)), () => resolve(null));
      }, type, quality);
    } catch {
      resolve(null);
    }
  });
}

/**
 * A small PNG file of one field of the machine's picture: `width` by
 * `height` pixels of four bytes, red, green, blue, alpha. `null` if the
 * browser cannot make one or it would be too large: a state is saved
 * without a picture then.
 */
export async function makePicture(pixels: ArrayBuffer, width: number, height: number): Promise<Uint8Array<ArrayBuffer> | null> {
  if (width <= 0 || height <= 0 || pixels.byteLength !== width * height * 4) return null;
  try {
    const source = document.createElement('canvas');
    source.width = width;
    source.height = height;
    const from = source.getContext('2d');
    if (from === null) return null;
    from.putImageData(new ImageData(new Uint8ClampedArray(pixels), width, height), 0, 0);
    for (const scale of [1, 2]) {
      const target = document.createElement('canvas');
      target.width = PICTURE_WIDTH / scale;
      target.height = PICTURE_HEIGHT / scale;
      const to = target.getContext('2d');
      if (to === null) return null;
      to.imageSmoothingEnabled = true;
      to.imageSmoothingQuality = 'high';
      to.drawImage(source, 0, 0, target.width, target.height);
      const file = await encodePicture(target);
      if (file !== null && file.length <= MAX_PICTURE) return file;
    }
    return null;
  } catch {
    return null;
  }
}

/** The largest picture file that is opened as a cover. Photographs are smaller. */
export const MAX_COVER_FILE = 32 * 1024 * 1024;
/** The box a cover is made to fit into: twice the size of a state's picture each way, for sharp displays. */
const COVER_WIDTH = PICTURE_WIDTH * 2;
const COVER_HEIGHT = PICTURE_HEIGHT * 2;

/**
 * A cover from a picture file of the user's (requirement LIB-16): drawn
 * anew in its own proportions, at most {@link MAX_PICTURE} bytes. Nothing of
 * the file itself is kept, so neither is anything that was hidden in it, such as
 * the place a photograph was taken. `null`: the browser cannot read it.
 */
export async function makeCover(file: Blob): Promise<Uint8Array<ArrayBuffer> | null> {
  if (file.size > MAX_COVER_FILE) return null;
  let bitmap: ImageBitmap;
  try {
    bitmap = await createImageBitmap(file);
  } catch {
    return null;
  }
  try {
    for (const scale of [1, 2]) {
      const fit = Math.min(1, COVER_WIDTH / scale / bitmap.width, COVER_HEIGHT / scale / bitmap.height);
      const canvas = document.createElement('canvas');
      canvas.width = Math.max(1, Math.round(bitmap.width * fit));
      canvas.height = Math.max(1, Math.round(bitmap.height * fit));
      const context = canvas.getContext('2d', { alpha: false });
      if (context === null) return null;
      context.fillStyle = '#000';
      context.fillRect(0, 0, canvas.width, canvas.height);
      context.imageSmoothingQuality = 'high';
      context.drawImage(bitmap, 0, 0, canvas.width, canvas.height);
      for (const quality of [0.9, 0.75, 0.5]) {
        const made = await encodePicture(canvas, 'image/jpeg', quality);
        if (made !== null && made.length <= MAX_PICTURE) return made;
      }
    }
    return null;
  } finally {
    bitmap.close();
  }
}

/** Draws a stored picture on a canvas. Returns whether it could be drawn. */
export async function drawPicture(canvas: HTMLCanvasElement, file: Uint8Array<ArrayBuffer>): Promise<boolean> {
  // A file that an earlier version imported may declare a picture of any size: it is not opened.
  const size = pngSize(file);
  if (size !== null && (size.width > MAX_PICTURE_SIDE || size.height > MAX_PICTURE_SIDE)) return false;
  try {
    const bitmap = await createImageBitmap(new Blob([file], { type: file[0] === 0xff ? 'image/jpeg' : 'image/png' }));
    canvas.width = bitmap.width;
    canvas.height = bitmap.height;
    canvas.getContext('2d')?.drawImage(bitmap, 0, 0);
    bitmap.close();
    return true;
  } catch {
    return false;
  }
}
