// The persistent chrome (04 "Composition": station bug and clock at z60,
// the LDL ticker at z70; docs/08 "Frame"): an orange-to-brown title band
// with the station bug and a running UTC clock, a ticker that keeps moving,
// the 05 palette, and nothing drawn outside the 5% title-safe inset.

import { browser, expect } from "@wdio/globals";
import { type Frame, grab, measureLatency, openPlayer, placeFrame } from "../frame.ts";
import { normalise, readText } from "../ocr.ts";
import { hex, hsl, MAX_PALETTE_DISTANCE, nearest, type PaletteName } from "../palette.ts";
import { changedShare, crop, meanColour, pixel, type Rect } from "../png.ts";
import { stationName } from "../pod.ts";
import { BUG, CLOCK, FRAME_H, FRAME_W, SAFE, scaled, TICKER } from "../regions.ts";
import { saveImage, shot } from "../shots.ts";

/**
 * The heading field's hard bands, top to bottom, sampled in the left margin
 * where the band runs on behind nothing (docs/08: "orange-to-brown heading
 * field in hard bands (y38-166)").
 */
const BAND_ROWS = [42, 70, 100, 130, 160];
/** Orange to brown: hues between red-orange (15°) and amber (40°), clearly saturated. */
const BAND_HUE: [number, number] = [15, 40];
const BAND_MIN_SATURATION = 0.5;

/** Flat parts of the chrome and the 05 entry each must be nearest. Rects stay clear of text and glyphs. */
const SWATCHES: { part: string; rect: Rect; entry: PaletteName }[] = [
  { part: "top strip", rect: { x: 0, y: 6, w: 1920, h: 24 }, entry: "deep blue" },
  { part: "bottom strip", rect: { x: 0, y: 1036, w: 1920, h: 36 }, entry: "deep blue" },
  { part: "clock field below the date", rect: { x: 1600, y: 150, w: 220, h: 10 }, entry: "deep blue" },
  { part: "heading band top", rect: { x: 0, y: 40, w: 90, h: 6 }, entry: "warning orange" },
  { part: "panel's top band", rect: { x: 400, y: 186, w: 1000, h: 6 }, entry: "mid blue" },
  { part: "ticker band above its text", rect: { x: 96, y: 926, w: 1728, h: 8 }, entry: "mid blue" },
  { part: "bug's gold rule", rect: { x: 110, y: 148, w: 210, h: 3 }, entry: "gold" },
];

/**
 * Seconds between the two ticker shots. The ticker scrolls continuously
 * (independent timeline, 04 "Composition"), so one second moves its text by
 * many glyph widths.
 */
const TICKER_GAP_S = 1;
/** Least share of the ticker band's pixels that must change in that second: a few glyphs' worth. */
const MIN_TICKER_CHANGE = 0.02;
/** A channel difference above this counts as a changed pixel: well over the frame-to-frame noise of a static H.264 area. */
const PIXEL_NOISE = 24;

/**
 * A step between horizontal neighbours bigger than this is an edge. Text
 * and borders step by 100 or more; the heading's hard bands step by about
 * 15 between rows and not at all along one.
 */
const EDGE_STEP = 48;
/**
 * Most edges allowed in one row of a margin. The only shape boundary the
 * frame puts in a margin row is the slant into the clock field (one
 * crossing), which 4:2:0 chroma subsampling can smear over two pixel pairs.
 * Text or a box in the margin makes four or more.
 */
const MAX_MARGIN_EDGES = 2;
/** Pixels of chroma bleed allowed past the title-safe line at the left and right before the margin starts (4:2:0 halves chroma resolution). */
const BLEED = 2;

const WEEKDAYS = ["SUN", "MON", "TUE", "WED", "THU", "FRI", "SAT"];
const MONTHS = ["JAN", "FEB", "MAR", "APR", "MAY", "JUN", "JUL", "AUG", "SEP", "OCT", "NOV", "DEC"];

/** Every edge in `frame`'s row `y` between `x0` and `x1`, as x positions. */
function rowEdges(frame: Frame, y: number, x0: number, x1: number): number[] {
  const out: number[] = [];
  for (let x = x0; x < x1 - 1; x++) {
    const a = pixel(frame.image, x, y);
    const b = pixel(frame.image, x + 1, y);
    if (Math.max(Math.abs(a[0] - b[0]), Math.abs(a[1] - b[1]), Math.abs(a[2] - b[2])) > EDGE_STEP) out.push(x);
  }
  return out;
}

let latency = 0;

describe("the persistent chrome", () => {
  before(async () => {
    await openPlayer();
    latency = (await measureLatency()).seconds;
  });

  it("has an orange-to-brown title band and a running UTC clock", async () => {
    const frame = await grab();
    const placed = await placeFrame(frame, latency);
    await shot("title-band", frame, { programmeUnix: placed.unix });
    const bands = BAND_ROWS.map((y) => ({ y, rgb: pixel(frame.image, 40, y) }));
    const off = bands.filter(({ rgb }) => {
      const { h, s } = hsl(rgb);
      return h < BAND_HUE[0] || h > BAND_HUE[1] || s < BAND_MIN_SATURATION;
    });
    expect(off.map(({ y, rgb }) => `y${y} ${hex(rgb)}`)).toEqual([]);
    // Orange at the top, brown at the bottom: each band no lighter than the one above.
    const lightness = bands.map(({ rgb }) => hsl(rgb).l);
    expect(lightness.every((l, i) => i === 0 || l <= lightness[i - 1] + 0.01)).toBe(true);

    // The clock reads the programme time, to the second, with today's date.
    const clock = (await readText(frame.image, scaled(frame.image, CLOCK))).text;
    const shown = new Date(placed.unix * 1000);
    const dateLine = `${WEEKDAYS[shown.getUTCDay()]} ${shown.getUTCDate()} ${MONTHS[shown.getUTCMonth()]}`;
    console.log(`[chrome] clock "${clock}", placed by ${placed.from}, expected date "${dateLine}"`);
    expect(placed.from).toBe("clock");
    // OCR runs the narrow clock lettering together ("THU10 DEC"), so spaces are not compared.
    const squash = (t: string): string => normalise(t).replace(/ /g, "");
    expect(squash(clock)).toContain(squash(dateLine));

    // And it runs: two seconds later it reads two seconds later.
    await browser.pause(2_000);
    const later = await grab();
    const placedLater = await placeFrame(later, latency);
    await shot("clock-later", later, { programmeUnix: placedLater.unix });
    expect(placedLater.from).toBe("clock");
    expect(placedLater.unix - placed.unix).toBeGreaterThanOrEqual(1);
    expect(placedLater.unix - placed.unix).toBeLessThanOrEqual(4);
  });

  it("shows the station bug with the configured station name", async () => {
    const frame = await grab();
    await shot("bug", frame);
    saveImage("bug-crop", crop(frame.image, scaled(frame.image, BUG)));
    const text = (await readText(frame.image, scaled(frame.image, BUG))).text;
    console.log(`[chrome] bug reads "${text}"`);
    expect(normalise(text).replace(/ /g, "")).toBe(normalise(stationName()).replace(/ /g, ""));
  });

  it("has a ticker band that keeps moving", async () => {
    const first = await grab();
    await shot("ticker-1", first);
    await browser.pause(TICKER_GAP_S * 1000);
    const second = await grab();
    await shot("ticker-2", second);
    const band = scaled(first.image, TICKER);
    const a = crop(first.image, band);
    const b = crop(second.image, band);
    saveImage("ticker-1-crop", a);
    saveImage("ticker-2-crop", b);
    const text = (await readText(first.image, band)).text;
    const changed = changedShare(a, b, PIXEL_NOISE);
    console.log(`[chrome] ticker reads "${text}"; ${(changed * 100).toFixed(1)}% of its pixels changed in ${TICKER_GAP_S} s`);
    expect(normalise(text).length).toBeGreaterThan(0);
    expect(changed).toBeGreaterThan(MIN_TICKER_CHANGE);
  });

  it("matches the 05 palette in its flat parts", async () => {
    const frame = await grab();
    await shot("palette", frame);
    const report = SWATCHES.map(({ part, rect, entry }) => {
      const rgb = meanColour(frame.image, scaled(frame.image, rect));
      const near = nearest(rgb);
      return { part, colour: hex(rgb), want: entry, nearest: near.name, distance: Math.round(near.distance) };
    });
    console.log(`[chrome] palette: ${report.map((r) => `${r.part} ${r.colour} ~ ${r.nearest} (${r.distance})`).join("; ")}`);
    const wrong = report.filter((r) => r.nearest !== r.want || r.distance > MAX_PALETTE_DISTANCE);
    expect(wrong).toEqual([]);
  });

  it("draws nothing outside the title-safe area", async () => {
    // Over a page change too: sampled across ten seconds.
    const findings: string[] = [];
    for (let i = 0; i < 3; i++) {
      const frame = await grab();
      await shot(`margins-${i}`, frame);
      expect([frame.image.width, frame.image.height]).toEqual([FRAME_W, FRAME_H]);
      const margins: [string, number, number, number, number][] = [
        ["top", 0, SAFE.y, 0, FRAME_W],
        ["bottom", SAFE.y + SAFE.h, FRAME_H, 0, FRAME_W],
        ["left", 0, FRAME_H, 0, SAFE.x - BLEED],
        ["right", 0, FRAME_H, SAFE.x + SAFE.w + BLEED, FRAME_W],
      ];
      for (const [name, y0, y1, x0, x1] of margins) {
        for (let y = y0; y < y1; y++) {
          const edges = rowEdges(frame, y, x0, x1);
          if (edges.length > MAX_MARGIN_EDGES) findings.push(`${name} margin row y${y}: ${edges.length} edges at x ${edges.slice(0, 8).join(",")}`);
        }
        const text = (await readText(frame.image, { x: x0, y: y0, w: x1 - x0, h: y1 - y0 })).text;
        if (/[A-Za-z0-9]{2,}/.test(text)) findings.push(`${name} margin text "${text}"`);
      }
      await browser.pause(4_000);
    }
    const unique = [...new Set(findings)];
    console.log(`[chrome] title-safe findings: ${unique.length ? unique.slice(0, 12).join(" | ") : "none"}`);
    expect(unique).toEqual([]);
  });
});
