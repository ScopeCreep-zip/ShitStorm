// Ground truth from the running pod: what the station says it aired
// (playout/as-aired.jsonl, one `AiredPage` per page that left the air,
// crates/contracts/src/scene.rs), the publication it aired from, and its
// journal. Read with `docker exec`, through the NixOS system profile's tools:
// the pod has no busybox, and its PATH under `docker exec` is not the login
// one.

import { execFileSync } from "node:child_process";
import { readFileSync } from "node:fs";
import path from "node:path";

export const POD = "station-pod";
export const INGEST = "station-pod-ingest";
const SW = "/run/current-system/sw/bin";
const STATE = "/var/lib/station";
export const REPO = path.resolve(import.meta.dirname, "..", "..");

/** One page as the playout logged it on leaving the air. */
export interface AiredPage {
  block_index: number;
  product_id: string;
  slot_index: number;
  page_index: number;
  title: string;
  start_frame: number;
  end_frame: number;
  start_unix: number;
  end_unix: number;
  variant: string;
  scene_fallback: string | null;
  publication_id: string;
  publication_revision: number;
  captions: string[];
}

export interface FlavorSlot {
  product_id: string;
  start_second: number;
  duration_seconds: number;
  fallback: string;
}

export interface Flavors {
  fps: number;
  block_seconds: number;
  block_start_minutes: number[];
  slots: FlavorSlot[];
  /** The products the feature slot rotates through (04: "feature router selects a concrete existing product"). */
  /** A station addition is an object naming its mode and docs/08 decision (the history mode airs as `trends`). */
  feature_rotation: (string | { mode: string; station_addition: string })[];
  briefing_parts_seconds: number[];
}

function inPod(args: string[], timeoutMs = 20_000): string {
  return execFileSync("docker", ["exec", POD, ...args], { encoding: "utf8", timeout: timeoutMs, maxBuffer: 64 * 1024 * 1024 });
}

/** Every page in the as-aired ledger, oldest first. */
export function asAired(): AiredPage[] {
  return inPod([`${SW}/cat`, `${STATE}/playout/as-aired.jsonl`])
    .split("\n")
    .filter((line) => line.trim())
    .map((line) => JSON.parse(line) as AiredPage);
}

/** The last `lines` lines of the as-aired ledger, raw (failure evidence). */
export function asAiredTail(lines: number): string {
  return inPod([`${SW}/tail`, "-n", String(lines), `${STATE}/playout/as-aired.jsonl`]);
}

/** The publication on air, parsed. */
export function currentPublication(): Record<string, unknown> {
  return JSON.parse(inPod([`${SW}/cat`, `${STATE}/publication/current.json`])) as Record<string, unknown>;
}

/** The station units' journal, last `lines` lines (failure evidence). */
export function journalTail(lines: number): string {
  return inPod([`${SW}/journalctl`, "--no-pager", "--lines", String(lines), "--unit", "station-*"]);
}

/** Whether the pod and its ingest are both running (a Docker that does not answer is an error, not a no). */
export function podRunning(): boolean {
  const names = execFileSync("docker", ["ps", "--format", "{{.Names}}"], { encoding: "utf8", timeout: 10_000 }).split("\n");
  return names.includes(POD) && names.includes(INGEST);
}

/** The authoritative clock (04 "Programming clock and flavors"). */
export function flavors(): Flavors {
  return JSON.parse(readFileSync(path.join(REPO, "production", "flavors.json"), "utf8")) as Flavors;
}

/** The station's on-air name (config/station.json), drawn in the bug. */
export function stationName(): string {
  return (JSON.parse(readFileSync(path.join(REPO, "config", "station.json"), "utf8")) as { name: string }).name;
}

/** Every source in the registry, by on-air display name and role. */
export function registrySources(): { name: string; role: string }[] {
  const registry = JSON.parse(readFileSync(path.join(REPO, "intelligence", "source-registry.json"), "utf8")) as {
    sources: { id: string; role: string; attribution?: { display_name?: string } }[];
  };
  return registry.sources.map((s) => ({ name: s.attribution?.display_name ?? s.id, role: s.role }));
}

/** The page the ledger says was on air at programme second `unix`, if it has been logged yet. */
export function pageAt(ledger: AiredPage[], unix: number): AiredPage | undefined {
  return ledger.find((p) => p.start_unix <= unix && unix < p.end_unix);
}

/**
 * Wait until the ledger holds a page that ended after programme second
 * `unix`: a page is logged only once it leaves the air, so the truth about
 * the last shot arrives up to one page later (the longest slot, 90 s).
 */
export async function ledgerCovering(unix: number, timeoutMs = 120_000): Promise<AiredPage[]> {
  const deadline = Date.now() + timeoutMs;
  for (;;) {
    const ledger = asAired();
    if (ledger.some((p) => p.end_unix > unix)) return ledger;
    if (Date.now() > deadline) throw new Error(`the as-aired ledger has no page ending after ${new Date(unix * 1000).toISOString()} within ${timeoutMs / 1000} s`);
    await new Promise((r) => setTimeout(r, 2_000));
  }
}
