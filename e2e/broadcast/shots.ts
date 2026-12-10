// Every broadcast test is validated by a screenshot of the state it asserts
// (owner rule copied from Rekindle's e2e/app/shots.ts: a green assertion
// alone is no validation). After each test, passed or failed, the frame on
// air is saved (base.conf.ts afterTest); a spec asserting a particular frame
// saves that frame with `shot(name, frame)`. Shots go to
// e2e/broadcast/out/shots/<spec>/<test>/<name>.png, and each folder's
// index.json names every shot's test, UTC time, product and commit.
// e2e/broadcast/out is git-ignored.

import { execSync } from "node:child_process";
import { createHash } from "node:crypto";
import { existsSync, mkdirSync, readFileSync, writeFileSync } from "node:fs";
import path from "node:path";
import { type Frame, grab } from "./frame.ts";
import { encodePng, type Rgba } from "./png.ts";

const SHOTS = path.join(import.meta.dirname, "out", "shots");

/** The checked-out commit the pod was built from, once per run. */
const SHA = (() => {
  try {
    return execSync("git rev-parse --short HEAD", { cwd: import.meta.dirname, encoding: "utf8" }).trim();
  } catch (err) {
    console.log(`[shots] no commit recorded: ${err instanceof Error ? err.message.split("\n")[0] : String(err)}`);
    return "unknown";
  }
})();

/**
 * The test the next shots belong to (set by base.conf.ts beforeTest), on
 * globalThis: the config and the specs load this module as separate
 * instances (Rekindle found a module variable set from the config was never
 * seen by a spec).
 */
interface Current {
  spec: string;
  test: string;
}
const KEY = "__stationShotsCurrent";
const holder = globalThis as unknown as Record<string, Current | undefined>;
const current = (): Current => holder[KEY] ?? { spec: "spec", test: "test" };

const slug = (s: string): string => s.replace(/[^\w-]+/g, "_").replace(/^_+|_+$/g, "").slice(0, 80) || "_";

/** Name the test the following shots belong to: its spec file and its full title. */
export function shotsFor(file: string, parent: string, title: string): void {
  const full = parent ? `${parent} ${title}` : title;
  const tag = createHash("sha256").update(full).digest("hex").slice(0, 6);
  holder[KEY] = { spec: slug(path.basename(file).replace(/\.e2e\.ts$/, "")), test: `${slug(title).slice(0, 72)}-${tag}` };
}

export interface ShotEntry {
  file: string;
  test: string;
  /** This machine's UTC time at the screenshot. */
  utc: string;
  /** The product the as-aired ledger says was on air, when the spec knows it; null when not known. */
  product: string | null;
  /** The programme time read off the on-air clock, when the spec placed the frame. */
  programme_utc: string | null;
  commit: string;
}

function index(dir: string, entry: ShotEntry): void {
  const file = path.join(dir, "index.json");
  const entries: ShotEntry[] = existsSync(file) ? (JSON.parse(readFileSync(file, "utf8")) as ShotEntry[]) : [];
  entries.push(entry);
  writeFileSync(file, `${JSON.stringify(entries, null, 2)}\n`);
}

function testDir(): string {
  const now = current();
  const dir = path.join(SHOTS, now.spec, now.test);
  mkdirSync(dir, { recursive: true });
  return dir;
}

/** Save `frame` (or a fresh one) as `<name>.png` in the test's folder, and index it. Returns the file's path. */
export async function shot(name: string, frame?: Pick<Frame, "png" | "wallMs">, meta: { product?: string | null; programmeUnix?: number | null } = {}): Promise<string> {
  const f = frame ?? (await grab());
  const dir = testDir();
  const file = `${slug(name)}.png`;
  writeFileSync(path.join(dir, file), f.png);
  index(dir, {
    file,
    test: current().test,
    utc: new Date(f.wallMs).toISOString(),
    product: meta.product ?? null,
    programme_utc: meta.programmeUnix == null ? null : new Date(meta.programmeUnix * 1000).toISOString(),
    commit: SHA,
  });
  return path.join(dir, file);
}

/** An image the test computed (a crop, a downscale), saved as `<name>.png` in the test's folder. */
export function saveImage(name: string, image: Rgba, product: string | null = null): string {
  const dir = testDir();
  const file = `${slug(name)}.png`;
  writeFileSync(path.join(dir, file), encodePng(image));
  index(dir, { file, test: current().test, utc: new Date().toISOString(), product, programme_utc: null, commit: SHA });
  return path.join(dir, file);
}
