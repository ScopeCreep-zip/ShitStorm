// 04 "Readability" gate: the programme must read at 1080, 720, 480 and 360
// lines, as a phone or a small player shows it. Each captured frame is
// downscaled as a player would scale it, and the title and the panel body
// are read again; each must still read as the full-size frame does.

import { browser, expect } from "@wdio/globals";
import { grab, openPlayer } from "../frame.ts";
import { readText, similarity } from "../ocr.ts";
import { downscale, type Rect, type Rgba } from "../png.ts";
import { PANEL, scaled, TITLE } from "../regions.ts";
import { saveImage, shot } from "../shots.ts";

/** The player sizes 04 names below 1080p. */
const SIZES: [number, number][] = [
  [1280, 720],
  [854, 480],
  [640, 360],
];
/** Frames read, twenty seconds apart: different pages, so more than one template is judged. */
const FRAMES = 3;
const GAP_S = 20;
/**
 * Least similarity to the full-size reading. As for titles in the rundown,
 * one or two misread glyphs a line still reads; a scaled frame that loses
 * whole words falls under it.
 */
const MIN_SIMILARITY = 0.8;

/**
 * The OCR reads a region best with letters 30 px or more tall; a region of a
 * downscaled frame is enlarged back to roughly 1080-line size first, by the
 * whole factor nearest the scale, with no smoothing that would invent detail.
 */
function readScaled(image: Rgba, region: Rect): Promise<string> {
  const factor = Math.max(1, Math.round(1080 / image.height));
  return readText(image, scaled(image, region), factor).then((r) => r.text);
}

describe("legibility at lower resolutions", () => {
  before(async () => {
    await openPlayer();
  });

  it("reads the title and body at 720p, 480p and 360p", async function () {
    this.timeout((FRAMES * GAP_S + 240) * 1000);
    const findings: string[] = [];
    for (let n = 0; n < FRAMES; n++) {
      const frame = await grab();
      const file = await shot(`frame-${n}`, frame);
      const reference = { title: await readScaled(frame.image, TITLE), body: await readScaled(frame.image, PANEL) };
      for (const [w, h] of SIZES) {
        const small = downscale(frame.image, w, h);
        saveImage(`frame-${n}-${h}p`, small);
        for (const [part, region] of [
          ["title", TITLE],
          ["body", PANEL],
        ] as const) {
          const text = await readScaled(small, region);
          const score = similarity(reference[part], text);
          console.log(`[legibility] frame ${n} ${h}p ${part}: ${score.toFixed(2)} "${text.slice(0, 80)}"`);
          if (score < MIN_SIMILARITY) findings.push(`frame ${n} at ${h}p: ${part} reads "${text.slice(0, 120)}", full size "${reference[part].slice(0, 120)}" (${score.toFixed(2)}; ${file})`);
        }
      }
      if (n < FRAMES - 1) await browser.pause(GAP_S * 1000);
    }
    expect(findings).toEqual([]);
  });
});
