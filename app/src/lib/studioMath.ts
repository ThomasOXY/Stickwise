// Viewport math of the Set Mix studio: which stretch of the set (seconds)
// the arrangement shows, and how it pans, zooms and follows the play head.
// Plain TypeScript for `node --test` (npm test).

export interface View {
  /** Set seconds at the left edge. */
  start: number;
  pxPerSec: number;
}

export interface Seg {
  track: number;
  setStart: number;
  setEnd: number;
  trackStart: number;
  ratio: number;
}

export const toX = (v: View, secs: number) => (secs - v.start) * v.pxPerSec;
export const toSecs = (v: View, x: number) => v.start + x / v.pxPerSec;

/** Keep the view inside the set: zoom from the whole set to `maxPxPerSec`, no scrolling past either end. */
export function clampView(v: View, width: number, total: number, maxPxPerSec: number): View {
  const minPx = width / Math.max(1, total);
  const pxPerSec = Math.min(Math.max(minPx, maxPxPerSec), Math.max(minPx, v.pxPerSec));
  const span = width / pxPerSec;
  const start = Math.min(Math.max(0, total - span), Math.max(0, v.start));
  return { start, pxPerSec };
}

/** Zoom by `factor` keeping the moment under `x` where it is. */
export function zoomAt(v: View, x: number, factor: number, width: number, total: number, maxPxPerSec: number): View {
  const at = toSecs(v, x);
  const pxPerSec = v.pxPerSec * factor;
  return clampView({ start: at - x / pxPerSec, pxPerSec }, width, total, maxPxPerSec);
}

/** The whole set in view. */
export function fit(width: number, total: number): View {
  return { start: 0, pxPerSec: width / Math.max(1, total) };
}

/** While playing: move only when the head leaves the middle (20–80 %), then put it at 25 %. */
export function follow(v: View, head: number, width: number): View {
  const x = toX(v, head);
  if (x >= width * 0.2 && x <= width * 0.8) return v;
  return { ...v, start: head - (width * 0.25) / v.pxPerSec };
}

/**
 * `follow`, kept inside the set — and the very same view object when it
 * would not move (head near an end that cannot scroll further, or the
 * whole set in view), so 30 position updates a second do not re-render
 * the arrangement.
 */
export function followIn(v: View, head: number, width: number, total: number, maxPxPerSec: number): View {
  const next = follow(v, head, width);
  if (next === v) return v;
  const c = clampView(next, width, total, maxPxPerSec);
  return Math.abs(c.start - v.start) < 1e-6 && Math.abs(c.pxPerSec - v.pxPerSec) < 1e-9 ? v : c;
}

/** Track position (seconds) of a segment at set time `secs`. */
export const trackTime = (s: Seg, secs: number) => s.trackStart + (secs - s.setStart) * s.ratio;

/** Deck row of a track: tracks alternate between A (0) and B (1). */
export const rowOf = (track: number) => track % 2;

/**
 * Where the play head is drawn at `now` (ms): the player reports its
 * position about 30 times a second, so between reports the head moves on
 * by the time passed — at most 80 ms past the last report, so a late one
 * (or a loop jumping back) does not let it run away.
 */
export function playhead(heard: number, heardAt: number, now: number): number {
  return heard + Math.min(0.08, Math.max(0, (now - heardAt) / 1000));
}
