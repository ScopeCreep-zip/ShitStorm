// The WebdriverIO launcher service that puts the station on air before any
// worker starts, after Rekindle's e2e/app/launcher.ts. A launcher service is
// WebdriverIO's extension point for this (webdriver.io/docs/customservices):
// `onPrepare` runs once in the launcher before workers fork, and the
// environment it sets is inherited by every worker.
//
// 1. Unless STATION_E2E_NO_UP=1, `tools/pod.sh up` builds and boots the
//    production pod and its local ingest (docs/09 "Local production pod").
// 2. It waits until the ingest serves the programme as HLS with real media
//    segments, not only gap markers.
// 3. It serves the player page and the vendored hls.js on 127.0.0.1.
//
// Nothing is torn down afterwards: the pod is a long-lived local deployment
// (state on its volumes), and `tools/pod.sh down` is the owner's call.

import { execFileSync } from "node:child_process";
import { rmSync } from "node:fs";
import path from "node:path";
import type { Services } from "@wdio/types";
import { SevereServiceError } from "webdriverio";
import { keepDir, OUT, pruneKept } from "./keep.ts";
import { podRunning, REPO } from "./pod.ts";
import { type PlayerServer, startPlayerServer } from "./server.ts";

/** The stream as tools/pod.sh publishes it (`hls_url` there). */
export const HLS_URL = "http://127.0.0.1:8888/live/pod-local-preview/index.m3u8";

/**
 * How long the stream may take to appear: the pod's units start the playout
 * and transmitter within a minute of boot, and mediamtx needs a few 2 s
 * segments before its playlist has media. Three minutes covers a cold boot
 * with the first TTS synthesis competing for CPU.
 */
const STREAM_WAIT_MS = 180_000;

/** A playlist body with at least one real media segment (mediamtx lists `gap.mp4` until it has one). */
async function mediaPlaylistReady(): Promise<boolean> {
  // mediamtx answers the first request with a redirect that sets a session
  // cookie; `?cookieCheck=1` is where that redirect lands, and it serves the
  // multivariant playlist directly.
  const main = await fetch(`${HLS_URL}?cookieCheck=1`);
  if (!main.ok) return false;
  const body = await main.text();
  const variant = body.split("\n").find((line) => line.trim() && !line.startsWith("#"));
  if (!variant) return false;
  const media = await fetch(new URL(variant.trim(), HLS_URL));
  if (!media.ok) return false;
  return /^[^#\s].*_seg\d+\.mp4/m.test(await media.text());
}

async function waitForStream(): Promise<void> {
  const deadline = Date.now() + STREAM_WAIT_MS;
  let last = "";
  while (Date.now() < deadline) {
    try {
      if (await mediaPlaylistReady()) return;
      last = "playlist has no media segment yet";
    } catch (err) {
      last = err instanceof Error ? err.message : String(err);
    }
    await new Promise((r) => setTimeout(r, 2_000));
  }
  throw new SevereServiceError(`the pod's HLS stream ${HLS_URL} did not appear within ${STREAM_WAIT_MS / 1000} s (${last})`);
}

export class StationPodLauncher implements Services.ServiceInstance {
  #server: PlayerServer | null = null;

  async onPrepare(): Promise<void> {
    // Shots describe this run only (their index.json would otherwise mix
    // runs); failure evidence from earlier runs stays in out/keep.
    rmSync(path.join(OUT, "shots"), { recursive: true, force: true });
    pruneKept();
    console.log(`[launcher] evidence for this run goes to ${keepDir()}`);
    if (process.env.STATION_E2E_NO_UP === "1") {
      if (!podRunning()) throw new SevereServiceError("STATION_E2E_NO_UP=1 but station-pod and station-pod-ingest are not both running");
    } else {
      try {
        execFileSync(path.join(REPO, "tools", "pod.sh"), ["up"], { stdio: "inherit", cwd: REPO });
      } catch (err) {
        // Only a SevereServiceError stops the run (@wdio/cli runServiceHook
        // logs any other error and carries on, against whatever is on air).
        throw new SevereServiceError(`tools/pod.sh up failed, so nothing is run: ${err instanceof Error ? err.message : String(err)}`);
      }
    }
    await waitForStream();
    this.#server = await startPlayerServer();
    process.env.STATION_E2E_PLAYER = this.#server.origin;
    process.env.STATION_E2E_HLS = HLS_URL;
    console.log(`[launcher] player at ${this.#server.origin}/player.html, stream ${HLS_URL}`);
  }

  async onComplete(): Promise<void> {
    await this.#server?.close();
    this.#server = null;
  }
}
