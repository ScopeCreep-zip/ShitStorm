// Where things are on air, in the 1920x1080 programme frame. 04 "Template
// packs" proposes the chrome (title band y54-150, content y174-884, ticker
// y920-1026, content x96-1824, title-safe 96 px by 54 px); docs/08 "Frame"
// records the station's decision to stop the renderer panel at y808 so the
// caption band (y816-912) has its own rows. The clock and bug split the
// title band as docs/08 draws it: the bug at the left, the slanted clock
// field at the right.

import type { Rect, Rgba } from "./png.ts";

export const FRAME_W = 1920;
export const FRAME_H = 1080;

const box = (x0: number, y0: number, x1: number, y1: number): Rect => ({ x: x0, y: y0, w: x1 - x0, h: y1 - y0 });

export const SAFE = box(96, 54, 1824, 1026);
export const TITLE_BAND = box(96, 54, 1824, 150);
/** The bug's raised square: from the left edge of title-safe to just past its bevel. */
export const BUG = box(96, 46, 336, 162);
/** The page title, between the bug and the slant into the clock field. */
export const TITLE = box(340, 54, 1400, 150);
/** The two-line clock (time, then weekday and date), right-aligned at x1824. */
export const CLOCK = box(1480, 54, 1824, 150);
export const CONTENT = box(96, 174, 1824, 884);
export const PANEL = box(96, 174, 1824, 808);
export const CAPTION = box(96, 816, 1824, 912);
export const TICKER = box(96, 920, 1824, 1026);

/** `r`, given in programme pixels, in the pixels of `image` (a screenshot of the video at any size). */
export function scaled(image: Rgba, r: Rect): Rect {
  const sx = image.width / FRAME_W;
  const sy = image.height / FRAME_H;
  return { x: r.x * sx, y: r.y * sy, w: r.w * sx, h: r.h * sy };
}
