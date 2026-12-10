// Read and write screenshots as RGBA pixels, after Rekindle's e2e/app/png.ts.
// PNG as the W3C PNG specification (Third Edition) defines it: the signature,
// IHDR (§11.2.1), IDAT's zlib stream (§10) and the five scanline filters
// (§9.2, Paeth §9.4). Chrome writes 8-bit truecolour with or without alpha;
// greyscale and palette images are read too. Other depths and interlacing are
// refused, not guessed. Crops and box-filter downscales live here too, so
// every spec measures the same pixels it saves as evidence.

import { deflateSync, inflateSync } from "node:zlib";

export interface Rgba {
  width: number;
  height: number;
  /** Row-major, 4 bytes a pixel. */
  data: Uint8Array;
}

/** A rectangle in image pixels: left, top, width, height. */
export interface Rect {
  x: number;
  y: number;
  w: number;
  h: number;
}

const SIGNATURE = Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]);

function paeth(a: number, b: number, c: number): number {
  const p = a + b - c;
  const pa = Math.abs(p - a);
  const pb = Math.abs(p - b);
  const pc = Math.abs(p - c);
  return pa <= pb && pa <= pc ? a : pb <= pc ? b : c;
}

/** Bytes a pixel for each 8-bit colour type. */
const CHANNELS: Record<number, number> = { 0: 1, 2: 3, 3: 1, 4: 2, 6: 4 };

/** The RGBA pixels of the PNG `png`. */
export function decodePng(png: Buffer): Rgba {
  if (!png.subarray(0, 8).equals(SIGNATURE)) throw new Error("not a PNG");
  let width = 0;
  let height = 0;
  let colour = 6;
  let palette: Buffer | null = null;
  const idat: Buffer[] = [];
  for (let at = 8; at < png.length; ) {
    const length = png.readUInt32BE(at);
    const type = png.toString("latin1", at + 4, at + 8);
    const body = png.subarray(at + 8, at + 8 + length);
    if (type === "IHDR") {
      width = body.readUInt32BE(0);
      height = body.readUInt32BE(4);
      const [depth, kind, , , interlace] = body.subarray(8, 13);
      if (depth !== 8 || !(kind in CHANNELS) || interlace !== 0) {
        throw new Error(`PNG is depth ${depth}, colour type ${kind}, interlace ${interlace}: only 8-bit, not interlaced, is read`);
      }
      colour = kind;
    } else if (type === "PLTE") {
      palette = body;
    } else if (type === "IDAT") {
      idat.push(body);
    } else if (type === "IEND") {
      break;
    }
    at += 12 + length;
  }
  if (colour === 3 && !palette) throw new Error("PNG colour type 3 has no PLTE");
  const raw = inflateSync(Buffer.concat(idat));
  const bpp = CHANNELS[colour];
  const stride = width * bpp;
  const px = new Uint8Array(stride * height);
  for (let y = 0; y < height; y++) {
    const filter = raw[y * (stride + 1)];
    const line = raw.subarray(y * (stride + 1) + 1, (y + 1) * (stride + 1));
    for (let x = 0; x < stride; x++) {
      const a = x >= bpp ? px[y * stride + x - bpp] : 0;
      const b = y > 0 ? px[(y - 1) * stride + x] : 0;
      const c = x >= bpp && y > 0 ? px[(y - 1) * stride + x - bpp] : 0;
      const predictor = filter === 0 ? 0 : filter === 1 ? a : filter === 2 ? b : filter === 3 ? (a + b) >> 1 : filter === 4 ? paeth(a, b, c) : -1;
      if (predictor < 0) throw new Error(`PNG row ${y} has filter ${filter}`);
      px[y * stride + x] = (line[x] + predictor) & 0xff;
    }
  }
  if (colour === 6) return { width, height, data: px };
  const out = new Uint8Array(width * height * 4);
  for (let i = 0; i < width * height; i++) {
    let rgb: [number, number, number];
    let alpha = 255;
    if (colour === 0) rgb = [px[i], px[i], px[i]];
    else if (colour === 4) {
      rgb = [px[i * 2], px[i * 2], px[i * 2]];
      alpha = px[i * 2 + 1];
    } else if (colour === 2) rgb = [px[i * 3], px[i * 3 + 1], px[i * 3 + 2]];
    else {
      const k = px[i];
      if (!palette || k * 3 + 2 >= palette.length) throw new Error(`PNG palette index ${k} outside PLTE`);
      rgb = [palette[k * 3], palette[k * 3 + 1], palette[k * 3 + 2]];
    }
    out.set([...rgb, alpha], i * 4);
  }
  return { width, height, data: out };
}

const CRC_TABLE = Array.from({ length: 256 }, (_, n) => {
  let c = n;
  for (let k = 0; k < 8; k++) c = c & 1 ? 0xedb88320 ^ (c >>> 1) : c >>> 1;
  return c >>> 0;
});

function crc32(bytes: Buffer): number {
  let c = 0xffffffff;
  for (const byte of bytes) c = CRC_TABLE[(c ^ byte) & 0xff] ^ (c >>> 8);
  return (c ^ 0xffffffff) >>> 0;
}

function chunk(type: string, body: Buffer): Buffer {
  const head = Buffer.alloc(8);
  head.writeUInt32BE(body.length, 0);
  head.write(type, 4, "latin1");
  const crc = Buffer.alloc(4);
  crc.writeUInt32BE(crc32(Buffer.concat([head.subarray(4), body])), 0);
  return Buffer.concat([head, body, crc]);
}

/** `image` as a PNG (8-bit RGBA, filter 0 on every row). */
export function encodePng(image: Rgba): Buffer {
  const ihdr = Buffer.alloc(13);
  ihdr.writeUInt32BE(image.width, 0);
  ihdr.writeUInt32BE(image.height, 4);
  ihdr.set([8, 6, 0, 0, 0], 8);
  const stride = image.width * 4;
  const raw = Buffer.alloc((stride + 1) * image.height);
  for (let y = 0; y < image.height; y++) raw.set(image.data.subarray(y * stride, (y + 1) * stride), y * (stride + 1) + 1);
  return Buffer.concat([SIGNATURE, chunk("IHDR", ihdr), chunk("IDAT", deflateSync(raw)), chunk("IEND", Buffer.alloc(0))]);
}

/** The part of `image` inside `r`, clamped to the image. */
export function crop(image: Rgba, r: Rect): Rgba {
  const x0 = Math.max(0, Math.round(r.x));
  const y0 = Math.max(0, Math.round(r.y));
  const x1 = Math.min(image.width, Math.round(r.x + r.w));
  const y1 = Math.min(image.height, Math.round(r.y + r.h));
  const width = Math.max(0, x1 - x0);
  const height = Math.max(0, y1 - y0);
  const data = new Uint8Array(width * height * 4);
  for (let y = 0; y < height; y++) {
    const from = ((y0 + y) * image.width + x0) * 4;
    data.set(image.data.subarray(from, from + width * 4), y * width * 4);
  }
  return { width, height, data };
}

/**
 * `image` resized to `width` x `height` by averaging every source pixel each
 * output pixel covers (a box filter, with fractional edge weights): a fair
 * stand-in for a player's downscale, with no sharpening that would flatter
 * the legibility check.
 */
export function downscale(image: Rgba, width: number, height: number): Rgba {
  const data = new Uint8Array(width * height * 4);
  const sx = image.width / width;
  const sy = image.height / height;
  for (let oy = 0; oy < height; oy++) {
    const y0 = oy * sy;
    const y1 = y0 + sy;
    for (let ox = 0; ox < width; ox++) {
      const x0 = ox * sx;
      const x1 = x0 + sx;
      const sum = [0, 0, 0, 0];
      let weight = 0;
      for (let y = Math.floor(y0); y < Math.ceil(y1); y++) {
        const wy = Math.min(y + 1, y1) - Math.max(y, y0);
        for (let x = Math.floor(x0); x < Math.ceil(x1); x++) {
          const w = wy * (Math.min(x + 1, x1) - Math.max(x, x0));
          const i = (y * image.width + x) * 4;
          for (let k = 0; k < 4; k++) sum[k] += image.data[i + k] * w;
          weight += w;
        }
      }
      for (let k = 0; k < 4; k++) data[(oy * width + ox) * 4 + k] = Math.round(sum[k] / weight);
    }
  }
  return { width, height, data };
}

/** `image` scaled by an integer `factor` with nearest-neighbour sampling (OCR input only). */
export function upscale(image: Rgba, factor: number): Rgba {
  const width = image.width * factor;
  const height = image.height * factor;
  const data = new Uint8Array(width * height * 4);
  for (let y = 0; y < height; y++) {
    for (let x = 0; x < width; x++) {
      const from = (Math.floor(y / factor) * image.width + Math.floor(x / factor)) * 4;
      data.set(image.data.subarray(from, from + 4), (y * width + x) * 4);
    }
  }
  return { width, height, data };
}

/** The pixel at (`x`, `y`) as [r, g, b]. */
export function pixel(image: Rgba, x: number, y: number): [number, number, number] {
  const i = (Math.round(y) * image.width + Math.round(x)) * 4;
  return [image.data[i], image.data[i + 1], image.data[i + 2]];
}

/** The mean colour of `r` in `image`, as [r, g, b]. */
export function meanColour(image: Rgba, r: Rect): [number, number, number] {
  const part = crop(image, r);
  const sum = [0, 0, 0];
  const n = part.width * part.height;
  for (let i = 0; i < n; i++) for (let k = 0; k < 3; k++) sum[k] += part.data[i * 4 + k];
  return [sum[0] / n, sum[1] / n, sum[2] / n].map(Math.round) as [number, number, number];
}

/** The fraction of pixels whose channels differ by more than `tolerance` between same-sized `a` and `b`. */
export function changedShare(a: Rgba, b: Rgba, tolerance: number): number {
  if (a.width !== b.width || a.height !== b.height) throw new Error("changedShare: images differ in size");
  let changed = 0;
  const n = a.width * a.height;
  for (let i = 0; i < n; i++) {
    for (let k = 0; k < 3; k++) {
      if (Math.abs(a.data[i * 4 + k] - b.data[i * 4 + k]) > tolerance) {
        changed++;
        break;
      }
    }
  }
  return changed / n;
}
