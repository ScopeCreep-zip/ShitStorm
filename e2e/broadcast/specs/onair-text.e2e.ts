// No internal or status text on air. 04 "Runtime and data flow": never
// expose health logs on air. 02 "Publication": URLs are inert text, and the
// only address the station may show is its configured public ledger origin;
// config/station.json configures none, so no address may appear. Status
// lines meant for the operator ("No ticker items", publication or health
// state, debug output, file paths) are not programme.

import { browser, expect } from "@wdio/globals";
import { grab, measureLatency, openPlayer, placeFrame } from "../frame.ts";
import { readText } from "../ocr.ts";
import { CAPTION, CONTENT, scaled, TICKER, TITLE } from "../regions.ts";
import { shot } from "../shots.ts";

/** Seconds sampled: two to three slots, so several templates and the ticker's whole loop are read. */
const SAMPLE_S = 120;
/** Seconds between samples: the ticker crosses its band in well under this, so no item is skipped twice. */
const EVERY_S = 5;

/** What may never be on air, each with why. */
const FORBIDDEN: { name: string; pattern: RegExp }[] = [
  { name: "empty-ticker status", pattern: /no ticker items/i },
  { name: "publication state", pattern: /\bpublication\b/i },
  { name: "health state", pattern: /\bhealth\b/i },
  { name: "debug output", pattern: /\bdebug\b/i },
  { name: "file path", pattern: /(?:^|[\s"'(])(?:\/[\w.-]+){2,}/ },
  { name: "Windows path", pattern: /\b[A-Za-z]:\\[\w\\.-]+/ },
  { name: "URL", pattern: /\b(?:https?|rtmps?|ftp|file):\/\/\S+/i },
  { name: "web address", pattern: /\bwww\.[\w-]+\.\w+/i },
  { name: "domain name", pattern: /\b[\w-]+\.(?:com|org|net|gov|io|dev|app|co\.uk|eu|info)\b/i },
  { name: "internal id", pattern: /\bpub-[0-9a-f]{8,}\b/i },
  { name: "Rust or JSON error", pattern: /\b(?:panicked at|Error:|Traceback|null|undefined|NaN)\b/ },
];

const REGIONS = { title: TITLE, content: CONTENT, caption: CAPTION, ticker: TICKER };

describe("text on air", () => {
  let latency = 0;

  before(async () => {
    await openPlayer();
    latency = (await measureLatency()).seconds;
  });

  it("shows no internal status, debug text, paths or URLs", async function () {
    this.timeout((SAMPLE_S + 120) * 1000);
    const findings = new Map<string, string>();
    let samples = 0;
    const end = Date.now() + SAMPLE_S * 1000;
    while (Date.now() < end) {
      const tick = Date.now();
      const frame = await grab();
      const placed = await placeFrame(frame, latency);
      const stamp = new Date(placed.unix * 1000).toISOString().slice(11, 19);
      let file: string | null = null;
      for (const [region, rect] of Object.entries(REGIONS)) {
        const { text } = await readText(frame.image, scaled(frame.image, rect));
        for (const { name, pattern } of FORBIDDEN) {
          const m = pattern.exec(text);
          if (!m) continue;
          const key = `${region}: ${name} "${m[0]}"`;
          if (findings.has(key)) continue;
          file ??= await shot(`found-${stamp.replace(/:/g, "")}`, frame, { programmeUnix: placed.unix });
          findings.set(key, `${stamp} ${key} in "${text.slice(0, 160)}" (${file})`);
        }
      }
      if (samples % 6 === 0 && !file) await shot(`sample-${stamp.replace(/:/g, "")}`, frame, { programmeUnix: placed.unix });
      samples++;
      await browser.pause(Math.max(0, EVERY_S * 1000 - (Date.now() - tick)));
    }
    const list = [...findings.values()];
    console.log(`[onair-text] ${samples} frames read over ${SAMPLE_S} s; ${list.length ? `findings:\n  ${list.join("\n  ")}` : "nothing forbidden"}`);
    expect(list).toEqual([]);
  });
});
