// Offline OCR of what is on air: tesseract.js with the English LSTM model
// from the pinned `@tesseract.js-data/eng` package (4.0.0_best_int). The
// model's bytes are checked against a pinned SHA-256 before the worker
// starts, and the worker is told to read only that local directory and
// cache nothing, so a test run never fetches a model and never runs one it
// did not pin.

import { createHash } from "node:crypto";
import { readFileSync } from "node:fs";
import path from "node:path";
import { createWorker, OEM, PSM, type Worker } from "tesseract.js";
import { crop, encodePng, type Rect, type Rgba, upscale } from "./png.ts";

const MODEL_DIR = path.join(import.meta.dirname, "..", "node_modules", "@tesseract.js-data", "eng", "4.0.0_best_int");

/** SHA-256 of `eng.traineddata.gz` in @tesseract.js-data/eng 1.0.0, 4.0.0_best_int. */
const MODEL_SHA256 = "45b4cb346724ac1774f1c36f42f182b887bcdb28ebe63e6fff90ac41f3fcff91";

export interface OcrLine {
  text: string;
  confidence: number;
  /** The line's box in the source image's pixels. */
  box: Rect;
  /** The tallest word box on the line, in source pixels: a cap-plus-descender height. */
  wordHeight: number;
}

export interface OcrResult {
  text: string;
  confidence: number;
  lines: OcrLine[];
}

let worker: Promise<Worker> | null = null;

function verifyModel(): void {
  const file = path.join(MODEL_DIR, "eng.traineddata.gz");
  const sum = createHash("sha256").update(readFileSync(file)).digest("hex");
  if (sum !== MODEL_SHA256) throw new Error(`OCR model ${file} has SHA-256 ${sum}, pinned ${MODEL_SHA256}: run pnpm install --frozen-lockfile`);
}

async function ocrWorker(): Promise<Worker> {
  worker ??= (async () => {
    verifyModel();
    const w = await createWorker("eng", OEM.LSTM_ONLY, { langPath: MODEL_DIR, gzip: true, cacheMethod: "none" });
    // One uniform block of text: every region read is a band or a panel.
    await w.setParameters({ tessedit_pageseg_mode: PSM.SINGLE_BLOCK, preserve_interword_spaces: "1" });
    return w;
  })();
  return worker;
}

/**
 * The text in `region` of `image`, enlarged `factor` times first when the
 * caller reads a downscaled frame (legibility.e2e.ts); coordinates come
 * back in the source image's pixels.
 */
export async function readText(image: Rgba, region: Rect, factor = 1): Promise<OcrResult> {
  const part = crop(image, region);
  const input = factor > 1 ? upscale(part, factor) : part;
  const w = await ocrWorker();
  const { data } = await w.recognize(encodePng(input), {}, { text: true, blocks: true });
  const lines: OcrLine[] = [];
  for (const block of data.blocks ?? []) {
    for (const para of block.paragraphs) {
      for (const line of para.lines) {
        const text = line.text.trim();
        if (!text) continue;
        const words = line.words.map((word) => (word.bbox.y1 - word.bbox.y0) / factor);
        lines.push({
          text,
          confidence: line.confidence,
          box: {
            x: region.x + line.bbox.x0 / factor,
            y: region.y + line.bbox.y0 / factor,
            w: (line.bbox.x1 - line.bbox.x0) / factor,
            h: (line.bbox.y1 - line.bbox.y0) / factor,
          },
          wordHeight: words.length ? Math.max(...words) : 0,
        });
      }
    }
  }
  return { text: data.text.replace(/\s+/g, " ").trim(), confidence: data.confidence, lines };
}

/** Stop the OCR worker (base.conf.ts `after`). */
export async function stopOcr(): Promise<void> {
  if (!worker) return;
  const w = await worker;
  worker = null;
  await w.terminate();
}

/** `s` as a comparison key: upper case, letters and digits only, single spaces. */
export function normalise(s: string): string {
  return s
    .toUpperCase()
    .replace(/[^A-Z0-9]+/g, " ")
    .trim();
}

/**
 * How alike two strings are, 0 to 1: one minus their Levenshtein distance
 * over the longer length, after `normalise`. OCR of broadcast lettering
 * misreads a glyph or two in a line (a narrow "I" as "l", a shadowed "O" as
 * "Q"); an exact match would fail the station for the reader's faults.
 */
export function similarity(a: string, b: string): number {
  const x = normalise(a);
  const y = normalise(b);
  if (!x.length && !y.length) return 1;
  const prev = Array.from({ length: y.length + 1 }, (_, j) => j);
  for (let i = 1; i <= x.length; i++) {
    let diag = prev[0];
    prev[0] = i;
    for (let j = 1; j <= y.length; j++) {
      const up = prev[j];
      prev[j] = Math.min(prev[j] + 1, prev[j - 1] + 1, diag + (x[i - 1] === y[j - 1] ? 0 : 1));
      diag = up;
    }
  }
  return 1 - prev[y.length] / Math.max(x.length, y.length);
}
