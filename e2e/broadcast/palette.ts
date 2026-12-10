// The provisional palette of 05 "Visual acceptance", and the distance a
// decoded colour may sit from its entry. docs/08 "Frame" records that the
// station's colours are original values chosen against the reference
// frames, so the check is that each part's colour is nearest its palette
// entry, and near it, not that it equals it.

export const PALETTE = {
  "deep blue": [0x10, 0x25, 0x4b],
  "mid blue": [0x28, 0x5b, 0x96],
  "pale blue": [0xd6, 0xe6, 0xf5],
  "warm cream": [0xff, 0xf0, 0xc8],
  gold: [0xe9, 0xba, 0x52],
  "neutral gray": [0xa8, 0xb4, 0xc4],
  "alert red": [0xb8, 0x32, 0x42],
  "warning orange": [0xf0, 0xa3, 0x49],
} as const satisfies Record<string, readonly [number, number, number]>;

export type PaletteName = keyof typeof PALETTE;

/**
 * Furthest a part may sit from its palette entry, as Euclidean RGB distance.
 * H.264 4:2:0 in limited range and the decoder's conversion back to RGB move
 * a flat colour by up to about ten code values; 05 calls the palette a
 * provisional starting point, and the station's chosen values (docs/08) sit
 * up to about 40 from it; 48 admits both and still rejects a part drawn in
 * another hue. The nearest-entry check separates the two closest entries
 * (gold and warning orange, 26 apart), which a distance alone could not.
 */
export const MAX_PALETTE_DISTANCE = 48;

export function distance(a: readonly number[], b: readonly number[]): number {
  return Math.hypot(a[0] - b[0], a[1] - b[1], a[2] - b[2]);
}

/** The palette entry nearest `rgb`, and how far it is. */
export function nearest(rgb: readonly number[]): { name: PaletteName; distance: number } {
  let best: { name: PaletteName; distance: number } | null = null;
  for (const [name, entry] of Object.entries(PALETTE) as [PaletteName, readonly number[]][]) {
    const d = distance(rgb, entry);
    if (!best || d < best.distance) best = { name, distance: d };
  }
  if (!best) throw new Error("the palette is empty");
  return best;
}

export const hex = (rgb: readonly number[]): string => `#${rgb.map((v) => Math.round(v).toString(16).padStart(2, "0")).join("").toUpperCase()}`;

/** Hue in degrees, saturation and lightness (0 to 1) of `rgb`. */
export function hsl(rgb: readonly number[]): { h: number; s: number; l: number } {
  const [r, g, b] = rgb.map((v) => v / 255);
  const max = Math.max(r, g, b);
  const min = Math.min(r, g, b);
  const l = (max + min) / 2;
  if (max === min) return { h: 0, s: 0, l };
  const d = max - min;
  const s = l > 0.5 ? d / (2 - max - min) : d / (max + min);
  const h = max === r ? ((g - b) / d + (g < b ? 6 : 0)) * 60 : max === g ? ((b - r) / d + 2) * 60 : ((r - g) / d + 4) * 60;
  return { h, s, l };
}
