{ stationModule, ... }:

# Per-unit effective access (06 "Runtime authority"): every probe runs as an
# ExecStartPost of the unit it checks, so it has that unit's identity and
# sandbox; a failed probe fails the unit and the test.
{
  name = "station-isolation";

  nodes.machine =
    { lib, pkgs, ... }:
    let
      state = "/var/lib/station";
      units = [
        "station-broker"
        "station-parser"
        "station-newsroom"
        "station-playout"
        "station-tts"
        "station-transmitter"
      ];
      offlineUnits = [
        "station-parser"
        "station-newsroom"
        "station-playout"
        "station-tts"
      ];
      tcpProbe = pkgs.writeText "station-isolation-tcp.py" ''
        import select
        import socket
        import sys

        listen = sys.argv[1] == "listen"
        online = sys.argv[1] == "online"
        endpoints = [(socket.AF_INET, "127.0.0.1"), (socket.AF_INET6, "::1")]
        if listen:
            listeners = []
            for family, address in endpoints:
                sock = socket.socket(family, socket.SOCK_STREAM)
                sock.bind((address, 8765))
                sock.listen()
                listeners.append(sock)
            while True:
                for sock in select.select(listeners, [], [])[0]:
                    sock.accept()[0].close()

        for family, address in endpoints:
            try:
                with socket.socket(family, socket.SOCK_STREAM) as sock:
                    sock.settimeout(2)
                    sock.connect((address, 8765))
            except OSError:
                if online:
                    raise
            else:
                if not online:
                    raise RuntimeError(f"TCP is reachable on {address}")
      '';
      deniedProbe = pkgs.writeText "station-isolation-denied.py" ''
        import os
        import socket
        import sys
        from pathlib import Path

        unit = sys.argv[1]
        state = Path("${state}")
        credentials = Path("/run/credentials")
        own = os.environ.get("CREDENTIALS_DIRECTORY")

        def unreadable(path):
            try:
                path.read_bytes()
            except (PermissionError, FileNotFoundError, NotADirectoryError):
                return
            raise RuntimeError(f"{unit} can read {path}")

        def unlistable(path):
            try:
                os.listdir(path)
            except (PermissionError, FileNotFoundError):
                return
            raise RuntimeError(f"{unit} can list {path}")

        def unconnectable(path):
            with socket.socket(socket.AF_UNIX, socket.SOCK_STREAM) as sock:
                try:
                    sock.connect(str(path))
                except OSError:
                    return
            raise RuntimeError(f"{unit} can connect to {path}")

        # No Nix daemon, no systemd manager, no other unit's credentials.
        unconnectable("/nix/var/nix/daemon-socket/socket")
        unconnectable("/run/systemd/private")
        for other, name in [
            ("station-transmitter", "stream-key"),
            ("station-broker", "kev"),
        ]:
            if other != unit:
                unreadable(credentials / f"{other}.service" / name)
                unlistable(credentials / f"{other}.service")
        unreadable(Path("/run/station-test-key"))
        unreadable(Path("/run/station-test-token"))
        if own is not None:
            expected = {"station-transmitter": {"stream-key"}, "station-broker": {"kev"}}[unit]
            assert set(os.listdir(own)) == expected, os.listdir(own)
        # Only playout reaches the transmitter socket.
        if unit not in ("station-playout", "station-transmitter"):
            unconnectable(state / "run/transmitter/transmit.sock")
            unlistable(state / "run/transmitter")
        # Backups and other units' private state stay out of reach.
        unlistable(state / "backup")
        if unit != "station-newsroom":
            unreadable(state / "newsroom/newsroom.sqlite")
            unlistable(state / "newsroom")
        if unit not in ("station-broker",):
            unlistable(state / "acquisition")
      '';
      python = lib.getExe pkgs.python3;
    in
    {
      # The appliance policy, including root-only Nix daemon access.
      imports = [
        stationModule
        ../appliance.nix
      ];
      services.station = {
        dryRun = true;
        brokerCredentialFiles.kev = "/run/station-test-token";
      };
      virtualisation = {
        cores = 2;
        memorySize = 3072;
      };
      systemd.targets.station.wantedBy = lib.mkForce [ ];
      systemd.tmpfiles.rules = [
        "f /run/station-test-key 0600 root root - synthetic"
        "f /run/station-test-token 0600 root root - synthetic-token"
      ];
      systemd.services = lib.mkMerge [
        (lib.genAttrs offlineUnits (_: {
          serviceConfig.ExecStartPost = [ "${python} ${tcpProbe} offline" ];
        }))
        (lib.genAttrs units (unit: {
          serviceConfig.ExecStartPost = [ "${python} ${deniedProbe} ${unit}" ];
        }))
        {
          # The dry-run transmitter loads a credential only for this test.
          station-transmitter.serviceConfig.LoadCredential = "stream-key:/run/station-test-key";
          station-newsroom.after = [ "station-transmitter.service" ];
          isolation-listener = {
            serviceConfig.ExecStart = "${python} ${tcpProbe} listen";
          };
        }
      ];
      environment.systemPackages = [ pkgs.python3 ];
      environment.etc."isolation-tcp.py".source = tcpProbe;
    };

  testScript = ''
    start_all()
    machine.wait_for_unit("multi-user.target")
    machine.succeed("systemctl start isolation-listener.service")
    machine.wait_until_succeeds("python3 /etc/isolation-tcp.py online")
    machine.succeed("systemctl start station.target")

    units = ["broker", "parser", "newsroom", "playout", "tts", "transmitter"]
    for role in units:
        unit = f"station-{role}.service"
        machine.wait_for_unit(unit)
        pid = machine.succeed(f"systemctl show --value -p MainPID {unit}").strip()
        machine.succeed(f'set -e; ns=$(readlink /proc/{pid}/ns/net); test "$ns" != "$(readlink /proc/1/ns/net)"')
        assert machine.succeed(f"systemctl show --value -p User {unit}").strip() == f"station-{role}"
        assert machine.succeed(f"ps -o user= -p {pid}").strip() == f"station-{role}"

    with subtest("the Nix daemon refuses station identities"):
        query = "nix-store --store daemon --query --hash $(readlink -f /run/current-system)"
        machine.succeed(query)
        for role in units:
            machine.fail(f"runuser -u station-{role} -- {query}")

    with subtest("station-disk-watermark runs unprivileged"):
        machine.succeed("systemctl start station-disk-watermark.service")
        assert machine.succeed("systemctl show --value -p User station-disk-watermark.service").strip() == "station-watermark"
  '';
}
