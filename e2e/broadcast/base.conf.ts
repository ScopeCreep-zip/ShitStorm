// What every broadcast config shares. Chrome plays the pod's HLS stream in
// player.html as a viewer would; each spec reads the frames and the audio it
// gets, and checks them against what the pod says it aired (pod.ts).

import path from "node:path";
import { browser } from "@wdio/globals";
import { grab } from "./frame.ts";
import { keepFile } from "./keep.ts";
import { StationPodLauncher } from "./launcher.ts";
import { stopOcr } from "./ocr.ts";
import { asAiredTail, journalTail } from "./pod.ts";
import { shot, shotsFor } from "./shots.ts";

const CHROME = "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome";

/** Journal and ledger lines kept on a failure: about the last ten minutes of the station's units, one block of pages. */
const JOURNAL_LINES = 300;
const LEDGER_LINES = 40;

const stem = (title: string): string => title.replace(/[^\w-]+/g, "_").slice(0, 80);

/** What the viewer saw and what the station logged when `title` failed, in this run's keep folder. */
async function recordFailure(title: string): Promise<void> {
  const s = stem(title);
  const saved: string[] = [];
  const attempt = async (what: string, run: () => Promise<string> | string): Promise<void> => {
    try {
      saved.push(await run());
    } catch (err) {
      console.log(`[failure] ${what} not kept: ${err instanceof Error ? err.message.split("\n")[0] : String(err)}`);
    }
  };
  await attempt("screenshot", async () => keepFile(s, "frame.png", (await grab()).png));
  await attempt("page screenshot", async () => keepFile(s, "page.png", Buffer.from(await browser.takeScreenshot(), "base64")));
  await attempt("journal", () => keepFile(s, "journal.txt", journalTail(JOURNAL_LINES)));
  await attempt("as-aired", () => keepFile(s, "as-aired.jsonl", asAiredTail(LEDGER_LINES)));
  if (saved.length) console.log(`[failure] "${title}": evidence in ${path.dirname(saved[0])}`);
}

export const base = {
  runner: "local",
  // One viewer at a time: the specs share the one stream and this machine's
  // decoder, and the OCR worker is CPU-heavy.
  maxInstances: 1,
  services: [[StationPodLauncher, {}]],
  capabilities: [
    {
      browserName: "chrome",
      "goog:chromeOptions": {
        binary: CHROME,
        args: [
          "--headless=new",
          // Room for the 1920x1080 viewport frame.ts sets, at one device
          // pixel per CSS pixel on a Retina display too.
          "--window-size=1920,1280",
          "--force-device-scale-factor=1",
          // A viewer clicks play; an unattended run cannot, and the audio
          // analyser needs an unmuted element.
          "--autoplay-policy=no-user-gesture-required",
        ],
      },
    },
  ],
  framework: "mocha",
  // The rundown spec samples three minutes, then waits up to two for the
  // ledger to log the last page; its full-block mode sets its own timeout.
  mochaOpts: { ui: "bdd", timeout: 600_000 },
  reporters: ["spec"],
  logLevel: "warn",
  waitforTimeout: 10_000,
  connectionRetryCount: 1,
  async after() {
    await stopOcr();
  },
  beforeTest(test: { title: string; parent: string; file: string }) {
    shotsFor(test.file, test.parent, test.title);
  },
  // Every test's end state as the frame on air, on a pass as on a failure.
  async afterTest(test: { title: string }, _context: unknown, result: { passed: boolean }) {
    try {
      await shot("end");
    } catch (err) {
      console.log(`[shots] no end shot for "${test.title}": ${err instanceof Error ? err.message.split("\n")[0] : String(err)}`);
    }
    if (!result.passed) await recordFailure(test.title);
  },
  async afterHook(
    test: { title?: string; parent?: string; file?: string } | undefined,
    _context: unknown,
    result: { passed?: boolean; error?: unknown },
  ) {
    if (result.passed !== false && !result.error) return;
    const title = test?.title ?? "hook";
    shotsFor(test?.file ?? "hook", test?.parent ?? "hook", title);
    await recordFailure(title);
  },
} satisfies Partial<WebdriverIO.Config>;
