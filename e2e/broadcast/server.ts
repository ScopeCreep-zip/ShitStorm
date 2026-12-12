// The player page's static server: two fixed files on 127.0.0.1 at a port the
// system picks. A fixed table rather than a directory listing, so nothing
// else on this machine is ever served to the browser.

import { readFileSync } from "node:fs";
import { createServer, type Server } from "node:http";
import type { AddressInfo } from "node:net";
import path from "node:path";

const FILES: Record<string, { file: string; type: string }> = {
  "/player.html": { file: path.join(import.meta.dirname, "player.html"), type: "text/html; charset=utf-8" },
  "/hls.min.js": {
    file: path.join(import.meta.dirname, "..", "node_modules", "hls.js", "dist", "hls.min.js"),
    type: "text/javascript; charset=utf-8",
  },
};

export interface PlayerServer {
  /** The page's origin, `http://127.0.0.1:<port>`. */
  origin: string;
  close(): Promise<void>;
}

export async function startPlayerServer(): Promise<PlayerServer> {
  const bodies = Object.fromEntries(Object.entries(FILES).map(([route, f]) => [route, readFileSync(f.file)]));
  const server: Server = createServer((req, res) => {
    const route = new URL(req.url ?? "/", "http://127.0.0.1").pathname;
    const entry = FILES[route];
    if (!entry || req.method !== "GET") {
      res.writeHead(404).end();
      return;
    }
    res.writeHead(200, { "Content-Type": entry.type, "Cache-Control": "no-store" }).end(bodies[route]);
  });
  await new Promise<void>((resolve, reject) => {
    server.once("error", reject);
    server.listen(0, "127.0.0.1", resolve);
  });
  const { port } = server.address() as AddressInfo;
  return {
    origin: `http://127.0.0.1:${port}`,
    close: () => new Promise((resolve) => server.close(() => resolve())),
  };
}
