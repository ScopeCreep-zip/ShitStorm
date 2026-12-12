// What is on air follows the clock: every five seconds, the title on screen
// is the title of the page the as-aired ledger says was on air at that
// programme second, and the ledger's pages sit where production/flavors.json
// puts their slots (04 "Programming clock and flavors": Station ID at :00
// for 8 s, Security on the 8s at :08, ...). One screenshot per page aired is
// kept. By default three minutes are sampled; STATION_E2E_FULL_BLOCK=1
// samples one whole 10-minute block from its start.

import { browser, expect } from "@wdio/globals";
import { grab, measureLatency, openPlayer, placeFrame } from "../frame.ts";
import { readText, similarity } from "../ocr.ts";
import { type AiredPage, type Flavors, flavors, ledgerCovering, pageAt } from "../pod.ts";
import { scaled, TITLE } from "../regions.ts";
import { shot } from "../shots.ts";

const FULL_BLOCK = process.env.STATION_E2E_FULL_BLOCK === "1";
/** Seconds between samples: shorter than the shortest page (8 s Station ID; 04's 6 s reading minimum), so every page is seen. */
const EVERY_S = 5;
/** Seconds sampled by default: three slots of the clock, enough to cross at least two slot boundaries. */
const SAMPLE_S = 180;
/**
 * Seconds either side of a page boundary in which a frame may show either
 * page: the on-air clock truncates to the second, and a dissolve between
 * pages lasts under a second (04: transitions are within slot durations).
 */
const TRANSITION_S = 1;
/**
 * Least title similarity accepted as the same title. Titles are drawn at
 * 72 px in a display face OCR reads well; 0.8 allows one or two misread
 * glyphs in a short title and still tells "Current conditions" from
 * "Vulnerability board".
 */
const MIN_TITLE_SIMILARITY = 0.8;

interface Sample {
  png: Buffer;
  wallMs: number;
  unix: number;
  from: "clock" | "latency" | "off";
  title: string;
}

const hhmmss = (unix: number): string => new Date(unix * 1000).toISOString().slice(11, 19);

/** The flavor slot at second `offset` of a block. */
function slotAt(clock: Flavors, offset: number): { index: number; slot: Flavors["slots"][number] } | undefined {
  const index = clock.slots.findIndex((s) => s.start_second <= offset && offset < s.start_second + s.duration_seconds);
  return index < 0 ? undefined : { index, slot: clock.slots[index] };
}

/** Where `page` breaks the clock in production/flavors.json, if it does. */
function clockFaults(clock: Flavors, page: AiredPage, ledger: AiredPage[]): string[] {
  const out: string[] = [];
  const name = `${page.product_id} block ${page.block_index} slot ${page.slot_index} page ${page.page_index}`;
  const blockStart = page.block_index * clock.block_seconds;
  if (!clock.block_start_minutes.includes(Math.floor(blockStart / 60) % 60)) out.push(`${name}: block starts at minute ${Math.floor(blockStart / 60) % 60}`);
  const slot = clock.slots[page.slot_index];
  if (!slot) return [...out, `${name}: slot ${page.slot_index} is not in flavors.json`];
  const rotates = slot.product_id === "feature";
  if (page.product_id !== slot.product_id && !(rotates && (clock.feature_rotation.includes(page.product_id) || page.product_id === "feature"))) {
    out.push(`${name}: flavors.json airs ${slot.product_id} in slot ${page.slot_index}`);
  }
  const lo = slot.start_second * clock.fps;
  const hi = (slot.start_second + slot.duration_seconds) * clock.fps;
  if (page.start_frame < lo || page.end_frame > hi) out.push(`${name}: frames ${page.start_frame}-${page.end_frame} leave the slot's ${lo}-${hi}`);
  if (Math.abs(page.start_unix - (blockStart + page.start_frame / clock.fps)) > 1) {
    out.push(`${name}: starts at ${hhmmss(page.start_unix)}, frame ${page.start_frame} is ${hhmmss(blockStart + page.start_frame / clock.fps)}`);
  }
  const siblings = ledger.filter((p) => p.block_index === page.block_index && p.slot_index === page.slot_index);
  if (page.page_index === 0 && page.start_frame !== lo) out.push(`${name}: the slot's first page starts at frame ${page.start_frame}, flavors.json says ${lo}`);
  if (page.page_index === Math.max(...siblings.map((p) => p.page_index)) && page.end_frame !== hi && siblings.length > 0) {
    // The slot's last page may still be on air when the ledger is read; only a logged, later page proves the slot ended early.
    if (ledger.some((p) => p.block_index > page.block_index || (p.block_index === page.block_index && p.slot_index > page.slot_index))) {
      out.push(`${name}: the slot's last page ends at frame ${page.end_frame}, flavors.json says ${hi}`);
    }
  }
  return out;
}

describe("the rundown", () => {
  let latency = 0;

  before(async () => {
    await openPlayer();
    latency = (await measureLatency()).seconds;
  });

  it("airs the page the ledger logged, on the flavors.json clock", async function () {
    const clock = flavors();
    const span = FULL_BLOCK ? clock.block_seconds : SAMPLE_S;
    // Ledger wait (two minutes) and OCR on top of the sampling itself.
    this.timeout((span + 300) * 1000);
    if (FULL_BLOCK) {
      // Start at the next block boundary, so the whole clock is seen once.
      const programmeNow = Date.now() / 1000 - latency;
      const wait = clock.block_seconds - (programmeNow % clock.block_seconds);
      console.log(`[rundown] full block: waiting ${Math.round(wait)} s for the next block to start`);
      await browser.pause(wait * 1000);
    }
    const samples: Sample[] = [];
    const end = Date.now() + span * 1000;
    while (Date.now() < end) {
      const tick = Date.now();
      const frame = await grab();
      const placed = await placeFrame(frame, latency);
      const title = (await readText(frame.image, scaled(frame.image, TITLE))).text;
      samples.push({ png: frame.png, wallMs: frame.wallMs, unix: placed.unix, from: placed.from, title });
      await browser.pause(Math.max(0, EVERY_S * 1000 - (Date.now() - tick)));
    }
    const ledger = await ledgerCovering(samples[samples.length - 1].unix + 1);

    const findings: string[] = [];
    const seen = new Set<string>();
    for (const s of samples) {
      const page = pageAt(ledger, s.unix);
      const key = page ? `${page.block_index}-${page.slot_index}-${page.page_index}` : `none-${s.unix}`;
      const first = !seen.has(key);
      seen.add(key);
      const name = page ? `${first ? "page" : "sample"}-${hhmmss(s.unix).replace(/:/g, "")}-${page.product_id}-p${page.page_index}` : `sample-${hhmmss(s.unix).replace(/:/g, "")}-unlogged`;
      await shot(name, s, { product: page?.product_id ?? null, programmeUnix: s.unix });
      if (s.from === "off") {
        findings.push(`${hhmmss(Math.floor(s.wallMs / 1000 - latency))}: the picture shows ${hhmmss(s.unix)}, not the live programme (frozen or rejoining)`);
        continue;
      }
      if (!page) {
        findings.push(`${hhmmss(s.unix)}: no ledger page covers this second (title on screen "${s.title}")`);
        continue;
      }
      const near = [page, pageAt(ledger, s.unix - TRANSITION_S), pageAt(ledger, s.unix + TRANSITION_S)].filter((p): p is AiredPage => p !== undefined);
      const best = Math.max(...near.map((p) => similarity(s.title, p.title)));
      if (best < MIN_TITLE_SIMILARITY) {
        findings.push(`${hhmmss(s.unix)} (${s.from}): screen title "${s.title}", ledger "${page.title}" (${page.product_id} p${page.page_index}), similarity ${best.toFixed(2)}`);
      }
      const offset = s.unix - page.block_index * clock.block_seconds;
      const slot = slotAt(clock, offset);
      if (!slot || slot.index !== page.slot_index) {
        findings.push(`${hhmmss(s.unix)}: block second ${offset} is slot ${slot?.index ?? "none"} in flavors.json, the ledger logged slot ${page.slot_index} (${page.product_id})`);
      }
    }
    const aired = ledger.filter((p) => p.end_unix > samples[0].unix && p.start_unix <= samples[samples.length - 1].unix);
    for (const page of aired) findings.push(...clockFaults(clock, page, ledger));

    console.log(
      `[rundown] ${samples.length} samples ${hhmmss(samples[0].unix)}-${hhmmss(samples[samples.length - 1].unix)} (${samples.filter((s) => s.from === "latency").length} placed by latency, ${samples.filter((s) => s.from === "off").length} off the clock), ${aired.length} pages aired: ` +
        aired.map((p) => `${hhmmss(p.start_unix)} ${p.product_id}/${p.page_index} "${p.title}"`).join("; "),
    );
    if (findings.length) console.log(`[rundown] findings:\n  ${findings.join("\n  ")}`);
    expect(findings).toEqual([]);
  });
});
