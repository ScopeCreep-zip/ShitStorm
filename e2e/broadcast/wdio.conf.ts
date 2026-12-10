// The broadcast suite: real Google Chrome plays the local production pod's
// stream (docs/09 "Local production pod") and the specs check what is on
// air against what the station says it aired.
//
//   pnpm --dir e2e test:broadcast                          pod.sh up, then every spec
//   STATION_E2E_NO_UP=1 pnpm --dir e2e test:broadcast      against the pod already running
//   STATION_E2E_FULL_BLOCK=1 ...                           rundown over one whole 10-minute block
//   pnpm --dir e2e exec wdio run broadcast/wdio.conf.ts --spec broadcast/specs/stream.e2e.ts

import { base } from "./base.conf.ts";

export const config: WebdriverIO.Config = {
  ...base,
  specs: ["./specs/*.e2e.ts"],
};
