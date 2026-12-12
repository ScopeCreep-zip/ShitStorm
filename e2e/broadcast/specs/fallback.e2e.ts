// With every source disabled (the shipped strict configuration the pod
// runs), the station must say so source by source. 04 "Semantic
// presentation": unknown -> source status; 07: all sources fail -> clearly
// labelled stale/unknown scenes and evergreen programming. A source-status
// page names each source its product depends on, with a status, and labels
// the scene unknown or stale. The briefing (Security on the 8s) follows its
// 5/20/25/25/15 s sub-flavor from frame 14400 and does not air the same page
// twice (04: "do not loop invented news").

import { browser, expect } from "@wdio/globals";
import { type Frame, grab, measureLatency, openPlayer, placeFrame } from "../frame.ts";
import { normalise, readText, similarity } from "../ocr.ts";
import { type AiredPage, flavors, ledgerCovering, pageAt, registrySources } from "../pod.ts";
import { PANEL, scaled, TITLE } from "../regions.ts";
import { shot } from "../shots.ts";

/** Seconds between samples inside a slot: under the 6 s reading minimum (04), so every page of a paginated table is read. */
const EVERY_S = 3;
/** Seconds after a slot starts before sampling: past the transition into it. */
const SETTLE_S = 2;
/** Words a status column may hold for a source (02 "Evidence": unknown stays unknown; 07 stale). */
const STATUS_WORDS = /\b(UNKNOWN|DISABLED|STALE|OFFLINE|FAILED|FAILING|NOT CONFIGURED|NOT ENABLED|PAUSED|ERROR|OK|HEALTHY|DEGRADED|NEVER)\b/;
/** The labels 07 asks a missing-data scene to carry. */
const UNKNOWN_LABEL = /\b(UNKNOWN|STALE|NO CURRENT DATA)\b/;
/**
 * Least similarity at which two briefing parts count as the same page: the
 * same title and a body read the same up to OCR noise (one or two glyphs a
 * line, as the rundown's title check allows).
 */
const SAME_PAGE = 0.9;

/**
 * The sources each source-status product depends on. products.json names
 * no source ids, only each product's input and views; the registry gives
 * every source a role. This is the harness's reading of the two:
 * conditions carries the `source.health` view, so every source; radar's
 * outage views come from service, connectivity, routing and telemetry
 * sources; the vulnerability board's "KEV, CVE, vendor, EPSS" input comes
 * from the vulnerability and advisory sources.
 */
const PRODUCT_ROLES: Record<string, string[] | "all"> = {
  conditions: "all",
  radar: ["service impact", "connectivity impact", "routing context", "aggregate telemetry"],
  vulnerabilities: [
    "exploitation evidence",
    "probability",
    "vulnerability identity",
    "severity enrichment",
    "affected packages",
    "dependency enrichment",
    "advisory discovery",
  ],
};

function expectedSources(product: string): string[] {
  const roles = PRODUCT_ROLES[product];
  return [...new Set(registrySources().filter((s) => roles === "all" || roles.includes(s.role)).map((s) => s.name))];
}

/** Whether `text` names `source` as whole words ("AP" is not named by "MAP"). */
function names(text: string, source: string): boolean {
  return ` ${normalise(text)} `.includes(` ${normalise(source)} `);
}

interface Read {
  frame: Pick<Frame, "png" | "wallMs">;
  unix: number;
  title: string;
  body: string;
}

const hhmmss = (unix: number): string => new Date(unix * 1000).toISOString().slice(11, 19);

describe("all sources disabled", () => {
  let latency = 0;
  const clock = flavors();

  before(async () => {
    await openPlayer();
    latency = (await measureLatency()).seconds;
  });

  /** Wait until programme second `offset` of the next block whose `offset` is still ahead, then return that block's start. */
  async function waitForOffset(offset: number): Promise<number> {
    const now = Date.now() / 1000 - latency;
    let start = Math.floor(now / clock.block_seconds) * clock.block_seconds;
    if (start + offset < now) start += clock.block_seconds;
    const wait = start + offset - now;
    console.log(`[fallback] waiting ${Math.round(wait)} s for ${hhmmss(start + offset)}`);
    await browser.pause(wait * 1000);
    return start;
  }

  /**
   * Read the title and panel every `EVERY_S` until programme second `until`.
   * A frame off the clock (frozen, or the player rejoining) is not the live
   * programme, so it is counted and not read.
   */
  async function readUntil(until: number): Promise<Read[]> {
    const out: Read[] = [];
    let off = 0;
    for (;;) {
      const tick = Date.now();
      const frame = await grab();
      const placed = await placeFrame(frame, latency);
      if (placed.from === "off") {
        off++;
        if (Date.now() / 1000 - latency >= until) {
          console.log(`[fallback] ${off} frames off the clock (player reloads: ${JSON.stringify(frame.player.reloads)})`);
          return out;
        }
        await browser.pause(EVERY_S * 1000);
        continue;
      }
      if (placed.unix >= until) {
        if (off) console.log(`[fallback] ${off} frames off the clock (player reloads: ${JSON.stringify(frame.player.reloads)})`);
        return out;
      }
      const title = (await readText(frame.image, scaled(frame.image, TITLE))).text;
      const body = (await readText(frame.image, scaled(frame.image, PANEL))).text;
      out.push({ frame: { png: frame.png, wallMs: frame.wallMs }, unix: placed.unix, title, body });
      await browser.pause(Math.max(0, EVERY_S * 1000 - (Date.now() - tick)));
    }
  }

  it("names each expected source with a status on its source-status page", async function () {
    this.timeout(900_000);
    // The next of the source-status slots, each watched to its end.
    const slots = clock.slots.filter((s) => s.product_id in PRODUCT_ROLES);
    const now = Date.now() / 1000 - latency;
    const offsetNow = now % clock.block_seconds;
    const next = slots.find((s) => s.start_second + SETTLE_S > offsetNow) ?? slots[0];
    const start = await waitForOffset(next.start_second + SETTLE_S);
    const reads = await readUntil(start + next.start_second + next.duration_seconds);
    const ledger = await ledgerCovering(start + next.start_second + next.duration_seconds - 1);

    const expected = expectedSources(next.product_id);
    const seen = reads.map((r) => r.body).join(" ");
    const named = expected.filter((name) => names(seen, name));
    const missing = expected.filter((name) => !named.includes(name));
    const findings: string[] = [];
    const pages = new Set<string>();
    for (const r of reads) {
      const page = pageAt(ledger, r.unix);
      const key = page ? `${page.slot_index}-${page.page_index}` : `none-${r.unix}`;
      if (pages.has(key)) continue;
      pages.add(key);
      const file = await shot(`${next.product_id}-${hhmmss(r.unix).replace(/:/g, "")}-p${page?.page_index ?? "x"}`, r.frame, {
        product: page?.product_id ?? null,
        programmeUnix: r.unix,
      });
      if (page && page.scene_fallback !== "source-status") findings.push(`${hhmmss(r.unix)}: ledger logged scene_fallback ${page.scene_fallback} for ${page.product_id} (${file})`);
      if (!UNKNOWN_LABEL.test(normalise(r.body))) findings.push(`${hhmmss(r.unix)}: no unknown/stale label on the page (${file})`);
      const rows = expected.filter((name) => names(r.body, name));
      if (rows.length === 0) findings.push(`${hhmmss(r.unix)}: the page names none of the ${expected.length} expected sources; it reads "${r.body.slice(0, 200)}" (${file})`);
      else if (!STATUS_WORDS.test(normalise(r.body))) findings.push(`${hhmmss(r.unix)}: sources named without any status (${file})`);
    }
    if (missing.length) findings.push(`${next.product_id}: ${missing.length} of ${expected.length} expected sources never named: ${missing.join(", ")}`);
    console.log(`[fallback] ${next.product_id}: ${reads.length} reads, ${pages.size} pages, named ${named.length}/${expected.length}${findings.length ? `; findings:\n  ${findings.join("\n  ")}` : ""}`);
    expect(findings).toEqual([]);
  });

  it("airs the briefing on its 5/20/25/25/15 s sub-flavor without repeating a page", async function () {
    this.timeout(900_000);
    const slot = clock.slots.find((s) => s.product_id === "briefing");
    if (!slot) throw new Error("flavors.json has no briefing slot");
    const start = await waitForOffset(slot.start_second);
    const reads = await readUntil(start + slot.start_second + slot.duration_seconds);
    const ledger = await ledgerCovering(start + slot.start_second + slot.duration_seconds - 1);
    const blockIndex = start / clock.block_seconds;
    const parts = ledger.filter((p) => p.block_index === blockIndex && p.product_id === "briefing").sort((a, b) => a.start_frame - b.start_frame);

    const findings: string[] = [];
    const durations = parts.map((p) => (p.end_frame - p.start_frame) / clock.fps);
    if (JSON.stringify(durations) !== JSON.stringify(clock.briefing_parts_seconds)) {
      findings.push(`briefing parts last ${JSON.stringify(durations)} s, flavors.json says ${JSON.stringify(clock.briefing_parts_seconds)}`);
    }
    if (parts[0]?.start_frame !== slot.start_second * clock.fps) findings.push(`briefing starts at frame ${parts[0]?.start_frame}, 04 says ${slot.start_second * clock.fps}`);

    // One reading per part: the middle sample, clear of both transitions.
    const byPart = new Map<number, { page: AiredPage; read: Read; file: string }>();
    for (const page of parts) {
      const inside = reads.filter((r) => r.unix > page.start_unix && r.unix < page.end_unix - 1);
      const read = inside[Math.floor(inside.length / 2)];
      if (!read) {
        findings.push(`briefing part ${page.page_index} "${page.title}" was not sampled`);
        continue;
      }
      const file = await shot(`briefing-part${page.page_index}-${normalise(page.title).replace(/ /g, "_")}`, read.frame, { product: page.product_id, programmeUnix: read.unix });
      byPart.set(page.page_index, { page, read, file });
    }
    const all = [...byPart.values()];
    for (let i = 0; i < all.length; i++) {
      for (let j = i + 1; j < all.length; j++) {
        const a = all[i];
        const b = all[j];
        const title = similarity(a.read.title, b.read.title);
        const body = similarity(a.read.body, b.read.body);
        if (title >= SAME_PAGE && body >= SAME_PAGE) {
          findings.push(`briefing parts ${a.page.page_index} and ${b.page.page_index} air the same page "${a.read.title}" (body similarity ${body.toFixed(2)}): ${a.file} and ${b.file}`);
        }
      }
    }
    console.log(
      `[fallback] briefing ${hhmmss(start + slot.start_second)}: ${parts.map((p) => `${p.page_index} "${p.title}" ${(p.end_frame - p.start_frame) / clock.fps}s`).join("; ")}${findings.length ? `; findings:\n  ${findings.join("\n  ")}` : ""}`,
    );
    expect(findings).toEqual([]);
  });
});
