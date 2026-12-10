// One evidence folder per run (e2e/broadcast/out/keep/<run start>/), after
// Rekindle's e2e/app/keep.ts, so a later run never overwrites a failure's
// screenshot, journal and as-aired tail. The launcher names it in
// `onPrepare`, before any worker forks; each worker inherits the name through
// its environment.

import { existsSync, mkdirSync, readdirSync, rmSync, statSync, writeFileSync } from "node:fs";
import path from "node:path";

const RUN_ENV = "STATION_E2E_RUN";
export const OUT = path.join(import.meta.dirname, "out");

/** How many earlier runs' evidence is kept: enough to compare a failure with the runs before it. */
const KEEP_RUNS = 5;

export function keepDir(): string {
  process.env[RUN_ENV] ??= new Date().toISOString().replace(/[:.]/g, "-");
  return path.join(OUT, "keep", process.env[RUN_ENV]);
}

/** A run folder's name: its start as `toISOString()` with `:` and `.` made `-`, so names sort by time. */
const RUN_NAME = /^\d{4}-\d{2}-\d{2}T\d{2}-\d{2}-\d{2}-\d{3}Z$/;

/** Before a run, all but the newest `KEEP_RUNS` run folders go; anything not named as a run stays. */
export function pruneKept(): void {
  const dir = path.join(OUT, "keep");
  if (!existsSync(dir)) return;
  const runs = readdirSync(dir)
    .filter((name) => RUN_NAME.test(name) && statSync(path.join(dir, name)).isDirectory())
    .sort();
  for (const name of runs.slice(0, Math.max(0, runs.length - KEEP_RUNS))) rmSync(path.join(dir, name), { recursive: true, force: true });
}

/** Write `body` as `name` in this run's folder for the test `stem`, and return its path. */
export function keepFile(stem: string, name: string, body: string | Buffer): string {
  const dir = path.join(keepDir(), stem);
  mkdirSync(dir, { recursive: true });
  const file = path.join(dir, name);
  writeFileSync(file, body);
  return file;
}
