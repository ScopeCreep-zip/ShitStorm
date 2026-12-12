{
  stationModule,
  demoProfile,
  ...
}:

# Offline boot (06 "Verification and release gates"): a machine with no
# network adapter boots the demo profile to live playout, the synthetic data
# reaches the air, malformed input is quarantined without a crash loop, and
# systemd restarts a killed playout process back to live.
{
  name = "station-boot";

  nodes.machine =
    { lib, pkgs, ... }:
    let
      # A receipt and body exactly as the broker spools them, with a body
      # the source's parser rejects.
      garbage = pkgs.writeText "station-stage-garbage.py" ''
        import hashlib
        import json
        import os
        import sys
        import time

        state, source, adapter, n = sys.argv[1:5]
        directory = os.path.join(state, "spool/raw", source)
        os.makedirs(directory, exist_ok=True)
        body = os.urandom(512) + b"<rss><channel><item>" * 64
        digest = hashlib.sha256(body).hexdigest()
        receipt_id = f"{source}-{time.strftime('%Y%m%dT%H%M%SZ', time.gmtime())}-{digest[:16]}"
        for suffix, data in [
            (".body", body),
            (".receipt.json", json.dumps({
                "receipt_version": 1, "source_id": source, "adapter": adapter,
                "role": "advisory discovery", "receipt_id": receipt_id,
                "url": f"https://synthetic.invalid/garbage-{n}",
                "retrieved_at": time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime()),
                "http_status": 200, "content_type": None, "sha256": digest,
                "bytes": len(body),
            }).encode()),
        ]:
            path = os.path.join(directory, receipt_id + suffix)
            with open(path + ".tmp", "wb") as out:
                out.write(data)
            os.rename(path + ".tmp", path)
        print(receipt_id)
      '';
    in
    {
      imports = [
        stationModule
        demoProfile
      ];
      services.station.enableTts = true;
      virtualisation = {
        cores = 2;
        memorySize = 3072;
        vlans = [ ];
        qemu.networkingOptions = lib.mkForce [ "-nic none" ];
      };
      environment.systemPackages = [
        pkgs.jq
        pkgs.python3
      ];
      environment.etc."station-test/stage-garbage.py".source = garbage;
    };

  testScript =
    { nodes, ... }:
    ''
      import json

      state = "/var/lib/station"

      def health(path):
          return json.loads(machine.succeed(f"cat {state}/{path}"))

      def main_pid(unit):
          return machine.succeed(f"systemctl show --value -p MainPID {unit}").strip()

      machine.start()
      machine.wait_for_unit("multi-user.target")

      with subtest("no network beyond loopback"):
          machine.fail("ip -o link show | grep -v ' lo:'")

      with subtest("offline boot reaches live playout"):
          machine.wait_until_succeeds(
              f"jq -e '.lifecycle == \"live\" and .state == \"live\"' {state}/playout/health.json",
              timeout=3600,
          )
          before = health("playout/health.json")["stats"]["frames_sent"]
          frames = health("run/transmitter/transmitter-health.json")["video_frames"]
          machine.sleep(30)
          assert health("playout/health.json")["stats"]["frames_sent"] > before, "playout stopped sending"
          transmitter = health("run/transmitter/transmitter-health.json")
          assert transmitter["state"] == "dry-run", transmitter
          assert transmitter["playout_connected"], transmitter
          assert transmitter["video_frames"] > frames, "the transmitter received no video"

      with subtest("synthetic data reaches the air"):
          machine.wait_for_file(f"{state}/publication/current.json", timeout=1800)
          # The parser could record its verdicts and state (state-access).
          machine.succeed(f"test -n \"$(ls -A {state}/spool/acks/kev)\"")
          machine.wait_until_succeeds(
              f"jq -e 'select(.publication_id != null)' {state}/playout/as-aired.jsonl | grep -q .",
              timeout=1800,
          )
          machine.succeed(f"stationctl status --state {state} --root ${nodes.machine.services.station.data}")

      with subtest("malformed input is quarantined without a crash loop"):
          for n in range(3):
              receipt = machine.succeed(
                  f"runuser -u station-broker -- python3 /etc/station-test/stage-garbage.py {state} cert_eu syndication {n}"
              ).strip()
              machine.wait_until_succeeds(f"! test -e {state}/spool/raw/cert_eu/{receipt}.receipt.json", timeout=600)
          machine.wait_until_succeeds(f"jq -e 'has(\"cert_eu\")' {state}/parsers/quarantine.json", timeout=600)
          # Files that arrive while the source is quarantined follow it.
          receipt = machine.succeed(
              f"runuser -u station-broker -- python3 /etc/station-test/stage-garbage.py {state} cert_eu syndication 3"
          ).strip()
          machine.wait_until_succeeds(f"test -e {state}/spool/quarantine/cert_eu/{receipt}.receipt.json", timeout=600)
          machine.succeed("systemctl is-active station-parser.service")
          restarts = machine.succeed("systemctl show --value -p NRestarts station-parser.service").strip()
          assert restarts == "0", f"parser restarted {restarts} times"
          machine.succeed(f"stationctl status --state {state} | grep -q 'QUARANTINED cert_eu'")

      with subtest("a killed playout process is restarted to live"):
          old = main_pid("station-playout.service")
          machine.succeed(f"kill -9 {old}")
          machine.wait_until_succeeds(
              f"pid=$(systemctl show --value -p MainPID station-playout.service); [ \"$pid\" != 0 ] && [ \"$pid\" != {old} ]",
              timeout=120,
          )
          new = main_pid("station-playout.service")
          machine.wait_until_succeeds(
              f"jq -e '.pid == {new} and .lifecycle == \"live\" and .state == \"live\"' {state}/playout/health.json",
              timeout=1800,
          )
    '';
}
