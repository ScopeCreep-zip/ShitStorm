// Burned-in captions (04 "Audio and captions": captions derive from approved
// narration; docs/08: the caption band at y816-912 shows the part of the
// cue's caption under the current sample). Whenever the band shows text, it
// must be whole sentences of the captions the as-aired ledger logged for
// that page, never a sentence cut in the middle, drawn at the 30 px minimum
// (docs/08 "Type") and inside its band, clear of the ticker.

import { browser, expect } from "@wdio/globals";
import { grab, measureLatency, openPlayer, placeFrame } from "../frame.ts";
import { type OcrLine, readText, similarity } from "../ocr.ts";
import { nearest } from "../palette.ts";
import { crop, decodePng, meanColour, pixel, type Rgba } from "../png.ts";
import { type AiredPage, ledgerCovering, pageAt } from "../pod.ts";
import { CAPTION, scaled } from "../regions.ts";
import { shot } from "../shots.ts";

/** Seconds sampled: about five pages of narration, each split into one to three caption parts. */
const SAMPLE_S = 150;
/** Seconds between samples: shorter than the shortest caption part seen on the pod (about 4 s). */
const EVERY_S = 2;
/**
 * Share of the band's inner pixels that must be near-black for the band to
 * count as showing a caption: the caption box is black behind the text
 * (docs/08); with no caption the heading field's brown shows through.
 */
const MIN_BOX_SHARE = 0.6;
/** A channel at or below this is near-black (the decoded box sits at about 0-16). */
const BLACK = 40;
/** docs/08 "Type": no glyph on air is drawn below 30 px (04's metadata minimum). */
const MIN_GLYPH_PX = 30;
/**
 * Least similarity between the band's text and the nearest run of whole
 * logged sentences. The caption face reads at about 95% OCR confidence, so
 * a whole sentence scores above 0.9; a fragment that drops the first words
 * of a sentence (the defect this guards) scores well under 0.85.
 */
const MIN_CAPTION_SIMILARITY = 0.85;
/** docs/08: with no speech caption the band carries the music credit, `Music: "title" by artist (licence)`. */
const MUSIC_CREDIT = /^Music: ["“].+["”] by .+ \(.+\)$/;
/** The first row of the ticker band (04: y920-1026). */
const TICKER_TOP = 920;

interface Sample {
  png: Buffer;
  wallMs: number;
  unix: number;
  text: string;
  lines: OcrLine[];
  boxBottom: number;
}

const hhmmss = (unix: number): string => new Date(unix * 1000).toISOString().slice(11, 19);

function boxShare(image: Rgba): number {
  const inner = crop(image, scaled(image, { x: CAPTION.x + 8, y: CAPTION.y + 8, w: CAPTION.w - 16, h: CAPTION.h - 16 }));
  let black = 0;
  for (let i = 0; i < inner.width * inner.height; i++) {
    if (inner.data[i * 4] <= BLACK && inner.data[i * 4 + 1] <= BLACK && inner.data[i * 4 + 2] <= BLACK) black++;
  }
  return black / (inner.width * inner.height);
}

/**
 * The last row of the caption box, scanning down a column left of any
 * centred text: the box is black inside a light border, and ends where the
 * frame's own colour resumes.
 */
function boxBottom(image: Rgba): number {
  const x = 104;
  let y = Math.round(CAPTION.y + CAPTION.h / 2);
  for (; y < image.height - 1; y++) {
    const [r, g, b] = pixel(image, x, y + 1);
    const dark = r <= BLACK && g <= BLACK && b <= BLACK;
    const border = Math.min(r, g, b) >= 180;
    if (!dark && !border) break;
  }
  return y;
}

/** The logged captions of `pages` as sentences, in order. */
function sentences(pages: AiredPage[]): string[] {
  return pages
    .flatMap((p) => p.captions.join(" ").split(/(?<=[.!?]["”)]?)\s+(?=["“(]?[A-Z0-9])/))
    .map((s) => s.trim())
    .filter(Boolean);
}

/** The best similarity of `text` to any run of consecutive whole sentences. */
function bestRun(text: string, all: string[]): { score: number; run: string } {
  let best = { score: 0, run: "" };
  for (let i = 0; i < all.length; i++) {
    for (let j = i; j < Math.min(all.length, i + 3); j++) {
      const run = all.slice(i, j + 1).join(" ");
      const score = similarity(text, run);
      if (score > best.score) best = { score, run };
    }
  }
  return best;
}

describe("the captions", () => {
  let latency = 0;

  before(async () => {
    await openPlayer();
    latency = (await measureLatency()).seconds;
  });

  it("show whole logged sentences, at least 30 px tall, clear of the ticker", async function () {
    this.timeout((SAMPLE_S + 300) * 1000);
    const samples: Sample[] = [];
    let empty = 0;
    let off = 0;
    const end = Date.now() + SAMPLE_S * 1000;
    while (Date.now() < end) {
      const tick = Date.now();
      const frame = await grab();
      if (boxShare(frame.image) >= MIN_BOX_SHARE) {
        const placed = await placeFrame(frame, latency);
        // A frozen or rejoining picture is not the live caption.
        if (placed.from === "off") {
          off++;
          await browser.pause(EVERY_S * 1000);
          continue;
        }
        const read = await readText(frame.image, scaled(frame.image, CAPTION));
        if (read.text) samples.push({ png: frame.png, wallMs: frame.wallMs, unix: placed.unix, text: read.text, lines: read.lines, boxBottom: boxBottom(frame.image) });
      } else {
        empty++;
      }
      await browser.pause(Math.max(0, EVERY_S * 1000 - (Date.now() - tick)));
    }
    console.log(`[captions] ${samples.length} frames with a caption, ${empty} without, ${off} off the clock, over ${SAMPLE_S} s`);
    expect(samples.length).toBeGreaterThan(0);
    const ledger = await ledgerCovering(samples[samples.length - 1].unix + 1);

    const findings: string[] = [];
    const shown = new Set<string>();
    for (const s of samples) {
      const page = pageAt(ledger, s.unix);
      const key = `${page?.product_id}-${s.text}`;
      const firstShowing = !shown.has(key);
      shown.add(key);
      const file = firstShowing
        ? await shot(`caption-${hhmmss(s.unix).replace(/:/g, "")}-${page?.product_id ?? "unlogged"}`, s, { product: page?.product_id ?? null, programmeUnix: s.unix })
        : null;
      if (!firstShowing) continue;
      const where = `${hhmmss(s.unix)} ${page?.product_id ?? "unlogged"} "${s.text}" (${file})`;
      // A line's box spans ascender to descender only when it holds both
      // (cap or ascender letters and g, j, p, q or y); that span is close to
      // the type size, so only such lines are measured.
      const measurable = s.lines.filter((l) => /[gjpqy]/.test(l.text) && /[A-Zbdfhklt]/.test(l.text));
      const tallest = Math.max(0, ...measurable.map((l) => l.box.h));
      if (measurable.length && tallest < MIN_GLYPH_PX) findings.push(`${where}: glyphs ${tallest.toFixed(0)} px tall, under ${MIN_GLYPH_PX}`);
      const outside = s.lines.filter((l) => l.box.y < CAPTION.y || l.box.y + l.box.h > CAPTION.y + CAPTION.h);
      if (outside.length) findings.push(`${where}: text outside the caption band at y ${outside.map((l) => `${Math.round(l.box.y)}-${Math.round(l.box.y + l.box.h)}`).join(", ")}`);
      if (s.boxBottom >= TICKER_TOP) findings.push(`${where}: the caption box runs to y${s.boxBottom}, into the ticker (y${TICKER_TOP})`);
      if (s.text.startsWith("Music:")) {
        if (!MUSIC_CREDIT.test(s.text)) findings.push(`${where}: a music credit not in the form Music: "title" by artist (licence)`);
        continue;
      }
      if (!page) {
        findings.push(`${where}: no ledger page covers this second`);
        continue;
      }
      if (!/^["“(]?[A-Z0-9]/.test(s.text)) findings.push(`${where}: starts mid-sentence`);
      if (!/[.!?]["”)]?$/.test(s.text)) findings.push(`${where}: ends mid-sentence`);
      const near = [page, pageAt(ledger, s.unix - 1), pageAt(ledger, s.unix + 1)].filter((p, i, all): p is AiredPage => p !== undefined && all.indexOf(p) === i);
      const best = bestRun(s.text, sentences(near));
      if (best.score < MIN_CAPTION_SIMILARITY) findings.push(`${where}: not whole logged sentences (nearest "${best.run}", similarity ${best.score.toFixed(2)})`);
    }
    // The ticker's own colour shows on its top rows while captions are up.
    const last = decodePng(samples[samples.length - 1].png);
    const tickerTop = nearest(meanColour(last, scaled(last, { x: 96, y: TICKER_TOP + 4, w: 1728, h: 8 })));
    if (tickerTop.name !== "mid blue") findings.push(`the ticker's top rows read as ${tickerTop.name} while a caption is up`);
    if (findings.length) console.log(`[captions] findings:\n  ${findings.join("\n  ")}`);
    expect(findings).toEqual([]);
  });
});
