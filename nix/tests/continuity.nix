{
  stationModule,
  demoProfile,
  station,
  ...
}:

# Network policy, provider loss and emergency stop against a synthetic
# provider and a local mock ingest (06 "Verification and release gates").
#
# `internet` holds a public-range address (45.33.0.10) serving the synthetic
# feed over HTTPS and plain HTTP, and the private mock RTMP ingest on the test
# VLAN. The station enables one registry source pointing at the feed and
# transmits live to the mock ingest through the local-ingest relay. The
# broker trusts only its bundled webpki roots, so it reaches the feed, sends
# its SNI and fails closed on the synthetic certificate: the provider is lost
# from the station's point of view, and the programme continues from the
# synthetic spool.
let
  feedAddress = "45.33.0.10";
  stationFeedAddress = "45.33.0.1";
  ingestAddress = "192.168.1.1";
  feedHost = "feed.station.test";
  streamKey = "continuity-key";
in
{
  name = "station-continuity";

  nodes.internet =
    { pkgs, ... }:
    let
      certificate =
        pkgs.runCommand "synthetic-feed-certificate" { nativeBuildInputs = [ pkgs.openssl ]; }
          ''
            mkdir -p "$out"
            openssl req -x509 -newkey rsa:2048 -nodes -days 3650 -subj "/CN=${feedHost}" \
              -addext "subjectAltName=DNS:${feedHost}" -keyout "$out/key.pem" -out "$out/cert.pem"
          '';
      feed = pkgs.writeText "synthetic-feed.py" ''
        import socket
        import ssl
        import threading

        context = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
        context.load_cert_chain("${certificate}/cert.pem", "${certificate}/key.pem")
        context.sni_callback = lambda sock, name, ctx: print(f"sni {name}", flush=True)

        def serve(port, tls):
            server = socket.create_server(("0.0.0.0", port))
            while True:
                conn, peer = server.accept()
                print(f"connect {port} from {peer[0]}", flush=True)
                try:
                    if tls:
                        conn = context.wrap_socket(conn, server_side=True)
                    conn.sendall(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\n{}")
                except (OSError, ssl.SSLError) as error:
                    print(f"handshake failed on {port}: {error}", flush=True)
                finally:
                    conn.close()

        threading.Thread(target=serve, args=(80, False), daemon=True).start()
        serve(443, True)
      '';
    in
    {
      virtualisation.vlans = [ 1 ];
      networking.interfaces.eth1.ipv4.addresses = [
        {
          address = feedAddress;
          prefixLength = 24;
        }
      ];
      networking.firewall.enable = false;
      # Counts every byte that reaches the mock ingest.
      networking.nftables = {
        enable = true;
        tables.ingest = {
          family = "inet";
          content = ''
            counter media { }
            chain input {
              type filter hook input priority filter; policy accept;
              tcp dport 1935 counter name "media"
            }
          '';
        };
      };
      services.mediamtx = {
        enable = true;
        settings = {
          rtmp = true;
          rtmpAddress = ":1935";
          api = true;
          apiAddress = "127.0.0.1:9997";
          paths.all_others = { };
        };
      };
      systemd.services.synthetic-feed = {
        wantedBy = [ "multi-user.target" ];
        serviceConfig.ExecStart = "${pkgs.python3}/bin/python3 ${feed}";
      };
      environment.systemPackages = [
        pkgs.ffmpeg
        pkgs.jq
        pkgs.nftables
      ];
    };

  nodes.station =
    { lib, pkgs, ... }:
    let
      # The release data with one source enabled and pointed at the feed.
      fed = pkgs.runCommand "station-synthetic-source" { nativeBuildInputs = [ pkgs.jq ]; } ''
        mkdir -p "$out/share/station/intelligence"
        ln -s ${station}/bin "$out/bin"
        for entry in ${station}/share/station/*; do
          [ "$(basename "$entry")" = intelligence ] || ln -s "$entry" "$out/share/station/"
        done
        for entry in ${station}/share/station/intelligence/*; do
          [ "$(basename "$entry")" = source-registry.json ] || ln -s "$entry" "$out/share/station/intelligence/"
        done
        jq '(.sources[] | select(.id == "cisa")) |= (.live_enabled = true | .url = "https://${feedHost}/all.xml" | .allowed_origin = "https://${feedHost}")' \
          ${station}/share/station/intelligence/source-registry.json \
          > "$out/share/station/intelligence/source-registry.json"
      '';
      probe = pkgs.writeText "station-connect.py" ''
        import socket
        import sys

        host, port, expect = sys.argv[1], int(sys.argv[2]), sys.argv[3]
        try:
            socket.create_connection((host, port), timeout=5).close()
        except OSError as error:
            if expect == "open":
                raise SystemExit(f"{host}:{port} unreachable: {error}")
        else:
            if expect == "closed":
                raise SystemExit(f"{host}:{port} is reachable")
      '';
    in
    {
      imports = [
        stationModule
        demoProfile
      ];
      virtualisation = {
        vlans = [ 1 ];
        cores = 2;
        memorySize = 3072;
      };
      networking.interfaces.eth1.ipv4.addresses = [
        {
          address = stationFeedAddress;
          prefixLength = 24;
        }
      ];
      networking.hosts.${feedAddress} = [ feedHost ];
      services.station = {
        package = fed;
        brokerNetwork = true;
        dnsResolvers = [ feedAddress ];
        dryRun = false;
        enableTts = true;
        streamKeyFile = "/run/station-test-stream-key";
        localIngest = {
          enable = true;
          address = ingestAddress;
        };
      };
      systemd.tmpfiles.rules = [ "f /run/station-test-stream-key 0600 root root - ${streamKey}" ];
      environment.systemPackages = [
        pkgs.jq
        pkgs.python3
        pkgs.util-linux
      ];
      environment.etc."station-test/connect.py".source = probe;
    };

  testScript = ''
    import json

    state = "/var/lib/station"

    def connect(where, host, port, expect):
        station.succeed(f"{where} python3 /etc/station-test/connect.py {host} {port} {expect}")

    def media_bytes():
        out = internet.succeed("nft --json list counter inet ingest media")
        return next(item["counter"]["bytes"] for item in json.loads(out)["nftables"] if "counter" in item)

    def in_unit(unit):
        pid = station.succeed(f"systemctl show --value -p MainPID {unit}").strip()
        return f"nsenter --target {pid} --net"

    # One machine at a time: booting both at once is needlessly slow without KVM.
    internet.start()
    internet.wait_for_unit("synthetic-feed.service")
    internet.wait_for_unit("mediamtx.service")
    station.start()
    internet.succeed("ip -4 addr show eth1 | grep -q 'inet ${ingestAddress}/'")
    station.wait_for_unit("multi-user.target")
    for unit in ["broker", "parser", "newsroom", "playout", "tts", "transmitter"]:
        station.wait_for_unit(f"station-{unit}.service")

    with subtest("the transmitter publishes 1080p30 to the mock ingest"):
        internet.wait_until_succeeds(
            "ffprobe -v error -select_streams v:0 -show_entries stream=width,height,r_frame_rate "
            "-of csv=p=0 rtmp://127.0.0.1/live/${streamKey} | grep -qx '1920,1080,30/1'",
            timeout=3600,
        )

    with subtest("only the broker reaches the provider, and only on policy"):
        broker = "ip netns exec station-broker"
        connect(broker, "${feedAddress}", 443, "open")
        connect(broker, "${feedAddress}", 80, "closed")
        connect(broker, "${ingestAddress}", 443, "closed")
        connect(broker, "${ingestAddress}", 1935, "closed")
        transmitter = "ip netns exec station-transmitter"
        connect(transmitter, "127.0.0.1", 1935, "open")
        connect(transmitter, "${feedAddress}", 80, "closed")
        connect(transmitter, "${ingestAddress}", 443, "closed")
        for unit in ["station-parser", "station-newsroom", "station-playout", "station-tts"]:
            where = in_unit(f"{unit}.service")
            connect(where, "${feedAddress}", 443, "closed")
            connect(where, "${ingestAddress}", 1935, "closed")

    with subtest("the broker fetches the enabled source and fails closed on its certificate"):
        internet.wait_until_succeeds("journalctl -u synthetic-feed.service | grep -q 'sni ${feedHost}'", timeout=900)
        station.wait_until_succeeds(
            f"jq -e '.. | objects | select(has(\"consecutive_failures\") and .consecutive_failures >= 1)' {state}/acquisition/cursors.json",
            timeout=900,
        )
        station.succeed(f"test -z \"$(ls -A {state}/spool/raw/cisa 2>/dev/null)\"")

    with subtest("the programme continues without the provider"):
        internet.succeed("systemctl stop synthetic-feed.service")
        station.wait_for_file(f"{state}/publication/current.json", timeout=1800)
        station.succeed("systemctl is-active station-broker.service")
        station.wait_until_succeeds(
            f"jq -e '.lifecycle == \"live\" and .state == \"live\"' {state}/playout/health.json",
            timeout=1800,
        )
        station.succeed(f"stationctl status --state {state} | grep -q '^sources'")

    with subtest("emergency stop ends outbound media"):
        before = media_bytes()
        station.sleep(10)
        assert media_bytes() > before, "no media was reaching the ingest"
        station.succeed(f"stationctl stop --state {state}")
        station.wait_until_succeeds("! systemctl is-active station-transmitter.service", timeout=120)
        station.sleep(5)
        stopped = media_bytes()
        station.sleep(20)
        assert media_bytes() - stopped < 4096, "media still reached the ingest after the stop"
        station.succeed("systemctl restart station-transmitter.service")
        station.succeed("! systemctl is-active station-transmitter.service")
  '';
}
