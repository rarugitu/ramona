// Moving the focus with a gamepad (requirement IN-9): from one control of
// the overlay to the nearest one in the direction that was pressed. Plain
// geometry without a browser interface, tested under Node; the overlay
// measures its controls and moves the focus.
//
// A control counts in a direction when its middle lies beyond the middle of
// the one that has the focus. Of those, the nearest wins: the distance along
// the direction, plus twice how far it lies off to the side, so that a
// control in the same row or column comes before one about as near that is
// not.

/** A rectangle on the page, as `getBoundingClientRect` gives it. */
export interface Box {
  left: number;
  top: number;
  right: number;
  bottom: number;
}

export type FocusDirection = 'up' | 'down' | 'left' | 'right';

/** How much further a control may lie to the side than along the direction, for the same distance. */
const SIDEWAYS_WEIGHT = 2;

/** How far apart two ranges are, zero where they overlap. */
function gap(start: number, end: number, otherStart: number, otherEnd: number): number {
  return Math.max(0, otherStart - end, start - otherEnd);
}

/**
 * The index of the box in `boxes` that the focus moves to from `from`, or
 * `null` if there is none in that direction. A box that is `null` is left
 * out, such as the one that has the focus.
 */
export function nearestBox(from: Box, boxes: readonly (Box | null)[], direction: FocusDirection): number | null {
  const middleX = (from.left + from.right) / 2;
  const middleY = (from.top + from.bottom) / 2;
  let best: number | null = null;
  let bestDistance = Infinity;
  boxes.forEach((box, index) => {
    if (box === null) return;
    const x = (box.left + box.right) / 2;
    const y = (box.top + box.bottom) / 2;
    const vertical = direction === 'up' || direction === 'down';
    const ahead = { up: middleY - y, down: y - middleY, left: middleX - x, right: x - middleX }[direction];
    if (!(ahead > 0.5)) return;
    const along = vertical ? gap(from.top, from.bottom, box.top, box.bottom) : gap(from.left, from.right, box.left, box.right);
    const aside = vertical ? gap(from.left, from.right, box.left, box.right) : gap(from.top, from.bottom, box.top, box.bottom);
    // Among those equally far, the one whose middle is nearest.
    const distance = along + SIDEWAYS_WEIGHT * aside + 0.001 * Math.hypot(x - middleX, y - middleY);
    if (distance < bestDistance) {
      bestDistance = distance;
      best = index;
    }
  });
  return best;
}
