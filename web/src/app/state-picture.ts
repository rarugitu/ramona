// The small picture of a saved state (requirement SAVE-2): made from the
// machine's picture at the moment of saving, kept as a PNG file, and drawn
// on a canvas.
//
// A stored picture is drawn on a canvas and not shown through an `<img>`
// element, because the page's content security policy lets images come
// from the app's own address only: bytes out of the browser's storage have
// no address there.

/** The size of a picture: a quarter of the machine's picture each way. */
export const PICTURE_WIDTH = 184;
export const PICTURE_HEIGHT = 142;
/** The most bytes a picture may have. One that is larger even at half the size is not kept. */
export const MAX_PICTURE = 96 * 1024;

function encode(canvas: HTMLCanvasElement): Promise<Uint8Array<ArrayBuffer> | null> {
  return new Promise((resolve) => {
    try {
      canvas.toBlob((blob) => {
        if (blob === null) resolve(null);
        else blob.arrayBuffer().then((buffer) => resolve(new Uint8Array(buffer)), () => resolve(null));
      }, 'image/png');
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
      const file = await encode(target);
      if (file !== null && file.length <= MAX_PICTURE) return file;
    }
    return null;
  } catch {
    return null;
  }
}

/** Draws a stored picture on a canvas. Returns whether it could be drawn. */
export async function drawPicture(canvas: HTMLCanvasElement, file: Uint8Array<ArrayBuffer>): Promise<boolean> {
  try {
    const bitmap = await createImageBitmap(new Blob([file], { type: 'image/png' }));
    canvas.width = bitmap.width;
    canvas.height = bitmap.height;
    canvas.getContext('2d')?.drawImage(bitmap, 0, 0);
    bitmap.close();
    return true;
  } catch {
    return false;
  }
}
