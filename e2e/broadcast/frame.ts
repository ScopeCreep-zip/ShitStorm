// What the viewer sees now: a screenshot of the player's <video> element,
// with the player's state at that moment, and the programme time read off
// the station's own on-air clock. The clock is the only link between a
// frame and the as-aired ledger that needs no assumption about latency:
// the station draws UTC to the second on every frame (04 "static clock from
// UTC wall clock"; config/station.json sets timezone UTC).

import { browser } from "@wdio/globals";
import { readText } from "./ocr.ts";
import { decodePng, type Rgba } from "./png.ts";
import { CLOCK, FRAME_H, FRAME_W, scaled } from "./regions.ts";

export interface PlayerState {
  currentTime: number;
  videoWidth: number;
  videoHeight: number;
  paused: boolean;
  readyState: number;
  /** hls.js `playingDate`: the HLS PROGRAM-DATE-TIME of the frame shown, ms since the epoch. */
  playingDateMs: number | null;
  fatal: string | null;
  errors: { type: string; details: string; fatal: boolean; at: number }[];
  /** Each time player.html rejoined the stream after it went still or failed. */
  reloads: { at: number; reason: string }[];
  quality: { total: number; dropped: number } | null;
}

export interface Frame {
  png: Buffer;
  image: Rgba;
  /** This machine's clock when the screenshot was taken, ms since the epoch. */
  wallMs: number;
  player: PlayerState;
}

export async function playerState(): Promise<PlayerState> {
  return (await browser.execute(() => {
    const v = document.getElementById("programme") as HTMLVideoElement;
    const p = (window as unknown as {
      __player: { hls: { playingDate: Date | null } | null; fatal: string | null; errors: PlayerState["errors"]; reloads: PlayerState["reloads"] };
    }).__player;
    const q = v.getVideoPlaybackQuality ? v.getVideoPlaybackQuality() : null;
    return {
      currentTime: v.currentTime,
      videoWidth: v.videoWidth,
      videoHeight: v.videoHeight,
      paused: v.paused,
      readyState: v.readyState,
      playingDateMs: p.hls?.playingDate ? p.hls.playingDate.getTime() : null,
      fatal: p.fatal,
      errors: p.errors,
      reloads: p.reloads,
      quality: q ? { total: q.totalVideoFrames, dropped: q.droppedVideoFrames } : null,
    };
  })) as PlayerState;
}

/** Load the player on the pod's HLS stream and wait until it is drawing frames. */
export async function openPlayer(): Promise<void> {
  const origin = process.env.STATION_E2E_PLAYER;
  const hls = process.env.STATION_E2E_HLS;
  if (!origin || !hls) throw new Error("STATION_E2E_PLAYER and STATION_E2E_HLS are unset: the launcher service did not run");
  // The viewport is exactly the programme raster at one device pixel per
  // CSS pixel, so the video element's screenshot is 1920x1080 (headless
  // Chrome's --window-size includes its own frame, leaving less viewport).
  await browser.setViewport({ width: FRAME_W, height: FRAME_H, devicePixelRatio: 1 });
  await browser.url(`${origin}/player.html?src=${encodeURIComponent(hls)}`);
  // hls.js joins a low-latency stream within a couple of segments (2 s each);
  // 30 s also covers mediamtx muxing its first segments after a restart.
  let last: PlayerState | null = null;
  await browser.waitUntil(
    async () => {
      last = await playerState();
      return last.readyState >= 3 && last.currentTime > 0 && !last.paused;
    },
    { timeout: 30_000, interval: 500, timeoutMsg: "the player never started drawing the stream" },
  ).catch((err: unknown) => {
    throw new Error(`${err instanceof Error ? err.message : String(err)}; player state ${JSON.stringify(last)}`);
  });
}

/** The video element's frame as the viewer sees it now. */
export async function grab(): Promise<Frame> {
  const video = await browser.$("#programme");
  const wallMs = Date.now();
  const b64 = await browser.takeElementScreenshot(await video.elementId);
  const player = await playerState();
  const png = Buffer.from(b64, "base64");
  return { png, image: decodePng(png), wallMs, player };
}

/** Whether `frame` is the full programme at 1:1: the stream is 1920x1080 and so is the shot. */
export function fullSize(frame: Frame): boolean {
  return frame.player.videoWidth === FRAME_W && frame.player.videoHeight === FRAME_H && frame.image.width === FRAME_W && frame.image.height === FRAME_H;
}

/**
 * The programme second `frame` shows, read off the on-air clock
 * ("HH:MM:SS UTC"), as Unix seconds; null when the clock cannot be read.
 * The date is the one nearest this machine's clock, since the on-air date
 * line carries no year.
 */
export async function programmeSecond(frame: Frame): Promise<number | null> {
  const { text } = await readText(frame.image, scaled(frame.image, CLOCK));
  const m = /(\d{2})[:.](\d{2})[:.](\d{2})\s*UTC/.exec(text);
  if (!m) return null;
  const [h, min, s] = [Number(m[1]), Number(m[2]), Number(m[3])];
  if (h > 23 || min > 59 || s > 59) return null;
  const day = Math.floor(frame.wallMs / 86_400_000) * 86_400;
  const candidates = [day - 86_400, day, day + 86_400].map((d) => d + h * 3600 + min * 60 + s);
  return candidates.reduce((best, c) => (Math.abs(c - frame.wallMs / 1000) < Math.abs(best - frame.wallMs / 1000) ? c : best));
}

/**
 * Glass-to-glass latency in seconds: this machine's clock at the shot minus
 * the programme time on screen, the median over `samples` frames. The
 * on-air clock shows whole seconds, so each reading is late by up to a
 * second; half a second is added back as the expected truncation.
 */
export async function measureLatency(samples = 5): Promise<{ seconds: number; readings: number[] }> {
  const readings: number[] = [];
  for (let i = 0; i < samples * 3 && readings.length < samples; i++) {
    const frame = await grab();
    const t = await programmeSecond(frame);
    if (t !== null) readings.push(frame.wallMs / 1000 - (t + 0.5));
    await browser.pause(700);
  }
  if (readings.length === 0) throw new Error("the on-air clock could not be read on any frame");
  const sorted = [...readings].sort((a, b) => a - b);
  return { seconds: sorted[Math.floor(sorted.length / 2)], readings };
}

/**
 * The programme second of `frame`. `clock`: the on-air clock reads and
 * agrees with `latency` to within `CLOCK_AGREE_S`. `latency`: the clock
 * could not be read, so this machine's clock minus the latency is used.
 * `off`: the clock reads but disagrees, so the picture is not the live
 * programme (frozen, or rejoining after the stream went away); the reading
 * is returned, and callers must not judge that frame's content as live.
 */
export async function placeFrame(frame: Frame, latency: number): Promise<{ unix: number; from: "clock" | "latency" | "off" }> {
  const estimate = frame.wallMs / 1000 - latency;
  const read = await programmeSecond(frame);
  // Two seconds: one for the clock's whole-second truncation, one for the
  // spread of latency readings seen on the pod (stream.e2e.ts reports it).
  const CLOCK_AGREE_S = 2;
  if (read === null) return { unix: Math.floor(estimate), from: "latency" };
  return { unix: read, from: Math.abs(read + 0.5 - estimate) <= CLOCK_AGREE_S ? "clock" : "off" };
}
