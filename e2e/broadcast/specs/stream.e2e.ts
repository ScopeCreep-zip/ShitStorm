// The stream plays as a viewer gets it: full-HD video that keeps moving,
// audio that is there and not silent, few dropped frames, and a measured
// glass-to-glass latency (04 "Transmission profile": 1920x1080 30 fps,
// AAC-LC stereo 48 kHz).

import { browser, expect } from "@wdio/globals";
import { fullSize, grab, measureLatency, openPlayer, placeFrame, playerState } from "../frame.ts";
import { shot } from "../shots.ts";

/** Seconds the playback is watched for stalls (the task's acceptance window). */
const WATCH_S = 30;
/**
 * The longest the picture may freeze. The station's own deadline-miss bound
 * is a one-second repeat of the last frame (04 "Runtime and data flow"), so
 * a freeze longer than that at the viewer is a fault somewhere in the chain.
 */
const MAX_STALL_S = 1;
/** What player.html's `__watch` reports (it samples currentTime every 50 ms, a twentieth of the stall bound). */
interface Watch {
  longestStallMs: number;
  longestAt: number | null;
  waits: number;
  advanced: number;
  buffered: number;
}
/**
 * Most dropped frames allowed, as a share of decoded ones. The ticker moves
 * every frame, so drops show as judder; one in a hundred is about one jump
 * every three seconds, the most a viewer would not read as a broken stream.
 */
const MAX_DROPPED_SHARE = 0.01;
/**
 * Fewest frames decoded in the window, as a share of 30 fps: the decoder
 * must keep up with the frame rate, with a tenth allowed for the sampling
 * window's own edges and a segment boundary.
 */
const MIN_DECODED_SHARE = 0.9;
/** Seconds of audio measured. */
const AUDIO_S = 10;
/**
 * Lowest acceptable RMS over the audio window, about -50 dBFS. The
 * programme is mixed to -18 LUFS for streaming (04), which puts music and
 * speech near -20 dBFS RMS; AAC-coded digital silence is far below -80 dBFS.
 * -50 dBFS is unambiguous either way.
 */
const MIN_RMS = 0.00316;
/**
 * The most latency accepted. The transmitter's encoded queue is bounded at
 * 2 s (04 "Runtime and data flow"), RTMP adds well under a second, and
 * low-latency HLS holds back about three 2 s segments at worst; past 15 s
 * the chain is buffering, which 04 forbids ("instead of growing latency").
 */
const MAX_LATENCY_S = 15;

describe("the stream", () => {
  before(async () => {
    // The watch and audio windows run inside one script call each.
    await browser.setTimeout({ script: (WATCH_S + 30) * 1000 });
    await openPlayer();
  });

  it("is 1920x1080 video, shot at full size", async () => {
    const frame = await grab();
    await shot("full-frame", frame);
    expect({ video: [frame.player.videoWidth, frame.player.videoHeight], shot: [frame.image.width, frame.image.height] }).toEqual({
      video: [1920, 1080],
      shot: [1920, 1080],
    });
    expect(fullSize(frame)).toBe(true);
  });

  it(`keeps playing for ${WATCH_S} s with no stall over ${MAX_STALL_S} s and few dropped frames`, async () => {
    const before = await playerState();
    await shot("watch-start");
    const watch = (await browser.execute(
      (ms: number) => (window as unknown as { __watch: (ms: number) => Promise<unknown> }).__watch(ms),
      WATCH_S * 1000,
    )) as Watch;
    const after = await playerState();
    await shot("watch-end");
    const decoded = (after.quality?.total ?? 0) - (before.quality?.total ?? 0);
    const dropped = (after.quality?.dropped ?? 0) - (before.quality?.dropped ?? 0);
    const longest = watch.longestStallMs / 1000;
    console.log(
      `[stream] ${WATCH_S} s watched: currentTime +${watch.advanced.toFixed(2)} s, longest stall ${longest.toFixed(2)} s` +
        `${watch.longestAt ? ` at ${new Date(watch.longestAt).toISOString()}` : ""}, waiting events ${watch.waits}, ` +
        `buffer ahead ${watch.buffered.toFixed(2)} s, decoded ${decoded}, dropped ${dropped}, hls errors ${JSON.stringify(after.errors.map((e) => e.details))}`,
    );
    expect(before.quality).not.toBeNull();
    expect(longest).toBeLessThanOrEqual(MAX_STALL_S);
    expect(watch.advanced).toBeGreaterThan(WATCH_S - 2 * MAX_STALL_S);
    expect(decoded).toBeGreaterThanOrEqual(Math.floor(30 * WATCH_S * MIN_DECODED_SHARE));
    expect(dropped / Math.max(1, decoded)).toBeLessThanOrEqual(MAX_DROPPED_SHARE);
    expect(after.errors.filter((e) => e.fatal)).toEqual([]);
    // A rejoin means the stream went away under the viewer.
    expect(after.reloads.slice(before.reloads.length)).toEqual([]);
  });

  it(`has an audio track that is not silent over ${AUDIO_S} s`, async () => {
    const tracks = (await browser.execute(() => {
      const p = (window as unknown as { __player: { hls: { audioTracks: { name: string }[] } | null } }).__player;
      return p.hls ? p.hls.audioTracks.map((t) => t.name) : [];
    })) as string[];
    const values = (await browser.execute(
      (ms: number) => (window as unknown as { __audioCollect: (ms: number) => Promise<number[]> }).__audioCollect(ms),
      AUDIO_S * 1000,
    )) as number[];
    await shot("audio-measured");
    const rms = Math.sqrt(values.reduce((a, v) => a + v * v, 0) / Math.max(1, values.length));
    const dbfs = 20 * Math.log10(Math.max(rms, 1e-12));
    console.log(`[stream] audio tracks ${JSON.stringify(tracks)}; ${values.length} readings over ${AUDIO_S} s, RMS ${rms.toFixed(5)} (${dbfs.toFixed(1)} dBFS)`);
    expect(tracks.length).toBeGreaterThanOrEqual(1);
    // One reading per 50 ms timer tick; half of them is plenty to call it measured.
    expect(values.length).toBeGreaterThan((AUDIO_S * 1000) / 50 / 2);
    expect(rms).toBeGreaterThan(MIN_RMS);
  });

  it("reports a measured glass-to-glass latency", async () => {
    const { seconds, readings } = await measureLatency(7);
    const frame = await grab();
    const placed = await placeFrame(frame, seconds);
    await shot("latency-clock", frame, { programmeUnix: placed.unix });
    // The HLS PROGRAM-DATE-TIME is stamped by mediamtx when it receives a
    // segment, so it splits the chain: station to ingest, ingest to viewer.
    const pdt = frame.player.playingDateMs;
    const split =
      pdt === null
        ? "no PROGRAM-DATE-TIME"
        : `station to ingest ${(pdt / 1000 - (placed.unix + 0.5)).toFixed(2)} s, ingest to viewer ${((frame.wallMs - pdt) / 1000).toFixed(2)} s`;
    console.log(`[stream] latency ${seconds.toFixed(2)} s (median of ${readings.map((r) => r.toFixed(2)).join(", ")}); ${split}`);
    expect(seconds).toBeGreaterThan(0);
    expect(seconds).toBeLessThan(MAX_LATENCY_S);
  });
});
