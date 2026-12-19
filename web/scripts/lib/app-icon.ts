// Draws the app's icon as PNG pictures, from the one drawing there is:
// `src/site/icon.svg`, made for this project. Browsers show an SVG icon in a
// tab, but the places an installed app is shown in (the Dock, the launcher,
// the home screen) want pictures of fixed sizes (requirement OFF-6).
//
// This is no general SVG renderer: it knows the three shapes the drawing
// uses, a rectangle with round corners, circles, and one stroked curve, and
// stops the build at anything else. Edges are smoothed by the distance of
// each pixel's centre from the outline.
//
// The PNG format: W3C, "Portable Network Graphics (PNG) Specification".

import { crc32, deflateSync } from 'node:zlib';

type Point = readonly [x: number, y: number];

interface Shape {
  colour: readonly [number, number, number];
  /** The distance of a point from the shape's outline, negative inside it, in units of the drawing. */
  distance(x: number, y: number): number;
}

interface Drawing {
  size: number;
  shapes: Shape[];
}

function attributes(tag: string): Record<string, string> {
  return Object.fromEntries([...tag.matchAll(/([\w-]+)="([^"]*)"/g)].map((match) => [match[1] as string, match[2] as string]));
}

function number(values: Record<string, string>, name: string): number {
  const value = Number(values[name]);
  if (values[name] === undefined || !Number.isFinite(value)) throw new Error(`The icon has a shape without "${name}".`);
  return value;
}

function colour(text: string | undefined): [number, number, number] {
  const match = /^#([0-9a-f]{2})([0-9a-f]{2})([0-9a-f]{2})$/.exec(text ?? '');
  if (match === null) throw new Error(`The icon has a colour this build cannot read: ${text ?? 'none'}`);
  return [1, 2, 3].map((index) => Number.parseInt(match[index] as string, 16)) as [number, number, number];
}

/** A path of the commands M, c and s as a row of points: each curve becomes 24 straight pieces. */
function pointsOf(path: string): Point[] {
  const points: Point[] = [];
  let at: Point = [0, 0];
  let lastControl: Point = at;
  for (const [, command, rest] of path.matchAll(/([A-Za-z])([^A-Za-z]*)/g)) {
    const values = [...(rest as string).matchAll(/-?\d*\.?\d+/g)].map((match) => Number(match[0]));
    if (command === 'M' && values.length === 2) {
      at = [values[0] as number, values[1] as number];
      lastControl = at;
      points.push(at);
      continue;
    }
    if ((command !== 'c' || values.length !== 6) && (command !== 's' || values.length !== 4)) {
      throw new Error(`The icon has a path this build cannot draw: ${path}`);
    }
    const from = at;
    const relative = (index: number): Point => [from[0] + (values[index] as number), from[1] + (values[index + 1] as number)];
    // `s` goes on smoothly: its first control point mirrors the last one.
    const first: Point = command === 'c' ? relative(0) : [2 * from[0] - lastControl[0], 2 * from[1] - lastControl[1]];
    const second = relative(command === 'c' ? 2 : 0);
    const end = relative(command === 'c' ? 4 : 2);
    for (let step = 1; step <= 24; step += 1) {
      const t = step / 24;
      const u = 1 - t;
      const along = (axis: 0 | 1): number => u * u * u * from[axis] + 3 * u * u * t * first[axis] + 3 * u * t * t * second[axis] + t * t * t * end[axis];
      points.push([along(0), along(1)]);
    }
    lastControl = second;
    at = end;
  }
  return points;
}

function distanceToSegment(x: number, y: number, a: Point, b: Point): number {
  const dx = b[0] - a[0];
  const dy = b[1] - a[1];
  const length = dx * dx + dy * dy;
  const t = length === 0 ? 0 : Math.max(0, Math.min(1, ((x - a[0]) * dx + (y - a[1]) * dy) / length));
  return Math.hypot(x - a[0] - t * dx, y - a[1] - t * dy);
}

function readDrawing(svg: string, squareCorners: boolean): Drawing {
  const box = /viewBox="0 0 (\d+) (\d+)"/.exec(svg);
  if (box === null || box[1] !== box[2]) throw new Error('The icon is not a square drawing.');
  const shapes = [...svg.matchAll(/<(\w+)\b([^>]*)\/>/g)].map(([tag, name]): Shape => {
    const values = attributes(tag);
    if (name === 'rect') {
      const width = number(values, 'width');
      const height = number(values, 'height');
      const radius = squareCorners ? 0 : number(values, 'rx');
      return {
        colour: colour(values['fill']),
        distance: (x, y) => {
          const outX = Math.abs(x - width / 2) - width / 2 + radius;
          const outY = Math.abs(y - height / 2) - height / 2 + radius;
          return Math.hypot(Math.max(outX, 0), Math.max(outY, 0)) + Math.min(Math.max(outX, outY), 0) - radius;
        },
      };
    }
    if (name === 'circle') {
      const [cx, cy, r] = [number(values, 'cx'), number(values, 'cy'), number(values, 'r')];
      return { colour: colour(values['fill']), distance: (x, y) => Math.hypot(x - cx, y - cy) - r };
    }
    if (name === 'path' && values['fill'] === 'none' && values['stroke-linecap'] === 'round') {
      const points = pointsOf(values['d'] ?? '');
      const half = number(values, 'stroke-width') / 2;
      return {
        colour: colour(values['stroke']),
        distance: (x, y) => {
          let nearest = Number.POSITIVE_INFINITY;
          for (let index = 1; index < points.length; index += 1) {
            nearest = Math.min(nearest, distanceToSegment(x, y, points[index - 1] as Point, points[index] as Point));
          }
          return nearest - half;
        },
      };
    }
    throw new Error(`The icon has a shape this build cannot draw: <${name ?? ''}>`);
  });
  if (shapes.length === 0) throw new Error('The icon has no shapes.');
  return { size: Number(box[1]), shapes };
}

function chunk(type: string, data: Uint8Array): Buffer {
  const body = Buffer.concat([Buffer.from(type, 'latin1'), data]);
  const result = Buffer.alloc(body.length + 8);
  result.writeUInt32BE(data.length, 0);
  body.copy(result, 4);
  result.writeUInt32BE(crc32(body), body.length + 4);
  return result;
}

/**
 * The icon as a PNG picture, `size` pixels wide and high. `fullSquare` fills
 * the corners too, for places that cut their own outline out of the icon.
 */
export function iconPng(svg: string, size: number, fullSquare: boolean): Uint8Array {
  const drawing = readDrawing(svg, fullSquare);
  const unit = drawing.size / size;
  // Each row starts with its filter: 0, none.
  const raw = Buffer.alloc(size * (size * 4 + 1));
  let at = 0;
  for (let row = 0; row < size; row += 1) {
    at += 1;
    for (let column = 0; column < size; column += 1) {
      const pixel = [0, 0, 0];
      let alpha = 0;
      for (const shape of drawing.shapes) {
        const cover = Math.max(0, Math.min(1, 0.5 - shape.distance((column + 0.5) * unit, (row + 0.5) * unit) / unit));
        if (cover === 0) continue;
        const next = cover + alpha * (1 - cover);
        shape.colour.forEach((value, channel) => {
          pixel[channel] = (value * cover + (pixel[channel] as number) * alpha * (1 - cover)) / next;
        });
        alpha = next;
      }
      for (const value of pixel) raw[at++] = Math.round(value);
      raw[at++] = Math.round(alpha * 255);
    }
  }
  const header = Buffer.alloc(13);
  header.writeUInt32BE(size, 0);
  header.writeUInt32BE(size, 4);
  // Eight bits a channel, colour with transparency.
  header.set([8, 6, 0, 0, 0], 8);
  return new Uint8Array(
    Buffer.concat([
      Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]),
      chunk('IHDR', header),
      chunk('IDAT', deflateSync(raw, { level: 9 })),
      chunk('IEND', new Uint8Array()),
    ]),
  );
}
