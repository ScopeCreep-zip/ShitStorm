{
  config,
  lib,
  pkgs,
  ...
}:

let
  cfg = config.services.station;
  local = cfg.localIngest;
  localPort = toString local.port;
  online = lib.filterAttrs (_: link: link.enable) {
    station-broker = {
      enable = cfg.brokerNetwork;
      host = "st-broker";
      host4 = "172.31.251.1";
      guest4 = "172.31.251.2";
      host6 = "fd42:7374:6174:10::1";
      guest6 = "fd42:7374:6174:10::2";
      port = 443;
    };
    station-transmitter = {
      enable = !cfg.dryRun;
      host = "st-tx";
      host4 = "172.31.251.5";
      guest4 = "172.31.251.6";
      host6 = "fd42:7374:6174:20::1";
      guest6 = "fd42:7374:6174:20::2";
      port = cfg.ingestPort;
      localIngest = local.enable;
    };
  };
  hasOnline = online != { };
  timesync = config.services.timesyncd.enable;
  v4 = lib.types.strMatching "([0-9]{1,3}\\.){3}[0-9]{1,3}";
  v6 = lib.types.strMatching "[0-9a-fA-F]*:[0-9a-fA-F:]+";
  addressList = lib.types.listOf (lib.types.either v4 v6);
  dstRules =
    addresses: match:
    lib.concatMapStringsSep "\n" (
      address: "ip${lib.optionalString (lib.hasInfix ":" address) "6"} daddr ${address} ${match}"
    ) addresses;
  # With localIngest, the transmitter reaches the relay on its namespace loopback.
  loopbackIngest = link: link.localIngest or false;
  # The pod's local ingest stand-in is the only private destination ever accepted.
  localAccept =
    link:
    lib.optionalString (loopbackIngest link) "ip daddr ${local.address} tcp dport ${localPort} accept";
  egress = link: ''
    ${localAccept link}
    ip daddr { 0.0.0.0/8, 10.0.0.0/8, 100.64.0.0/10, 127.0.0.0/8,
               169.254.0.0/16, 172.16.0.0/12, 192.0.0.0/24, 192.0.2.0/24,
               192.88.99.0/24, 192.168.0.0/16, 198.18.0.0/15,
               198.51.100.0/24, 203.0.113.0/24, 224.0.0.0/3 } counter drop
    ip6 daddr != 2000::/3 counter drop
    ip6 daddr { 2001::/23, 2001:db8::/32, 2002::/16, 3fff::/20 } counter drop
    ${dstRules cfg.dnsResolvers "meta l4proto { tcp, udp } th dport 53 accept"}
    tcp dport ${toString link.port} accept
    counter drop
  '';
  namespaceRules =
    link:
    pkgs.writeText "station-netns.nft" ''
      table inet station_egress {
        chain input {
          type filter hook input priority filter; policy drop;
          ct state { established, related } accept
          ${lib.optionalString (loopbackIngest link) ''iifname "lo" ip daddr 127.0.0.1 tcp dport ${localPort} accept''}
          counter drop
        }
        chain output {
          type filter hook output priority filter; policy drop;
          ${lib.optionalString (loopbackIngest link) ''
            oifname "lo" ip daddr 127.0.0.1 tcp dport ${localPort} accept
            oifname "lo" ip daddr 127.0.0.1 tcp sport ${localPort} ct state established accept
          ''}
          ${egress link}
        }
      }
    '';
  resolvConf = pkgs.writeText "station-resolv.conf" (
    lib.concatMapStrings (address: "nameserver ${address}\n") cfg.dnsResolvers
  );
  nsswitch = pkgs.writeText "station-nsswitch.conf" "hosts: files dns\n";
  netnsScript = "${pkgs.bash}/bin/bash ${../deploy/station-netns.sh}";
  mkNamespace =
    name: link:
    lib.nameValuePair "${name}-netns" {
      description = "Restricted network namespace for ${name}";
      bindsTo = [ "nftables.service" ];
      after = [
        "nftables.service"
        "network-online.target"
      ];
      wants = [ "network-online.target" ];
      partOf = [
        "station.target"
        "nftables.service"
      ];
      path = [
        pkgs.iproute2
        pkgs.nftables
        pkgs.procps
      ];
      serviceConfig = {
        Type = "oneshot";
        RemainAfterExit = true;
        ExecStart = lib.concatStringsSep " " [
          netnsScript
          "start"
          name
          link.host
          link.host4
          link.guest4
          link.host6
          link.guest6
          (toString (namespaceRules link))
        ];
        ExecStopPost = "${netnsScript} stop ${name} ${link.host}";
      };
    };
  attachNamespace =
    name: _:
    let
      unit = "${name}-netns.service";
    in
    {
      requires = [ unit ];
      after = [ unit ];
      bindsTo = [ unit ];
      partOf = [ unit ];
      serviceConfig = {
        NetworkNamespacePath = "/run/netns/${name}";
        BindReadOnlyPaths = [
          "${resolvConf}:/etc/resolv.conf"
          "${nsswitch}:/etc/nsswitch.conf"
        ];
      };
    };
  links = builtins.attrValues online;
  interfaces = lib.concatMapStringsSep ", " (link: ''"${link.host}"'') links;
  nft = lib.getExe' pkgs.nftables "nft";
  timesyncRules = pkgs.writeText "station-timesync.nft" ''
    table inet station_timesync
    delete table inet station_timesync
    table inet station_timesync {
      chain output {
        type filter hook output priority filter; policy accept;
        meta skuid ${toString config.ids.uids.systemd-timesync} jump ntp
      }
      chain ntp {
        ${dstRules cfg.ntpServers "udp dport 123 accept"}
        counter drop
      }
    }
  '';
in
{
  options.services.station = {
    dnsResolvers = lib.mkOption {
      type = addressList;
      default = [ ];
      description = "Public IPv4 and IPv6 resolver addresses for the broker and transmitter.";
    };
    ingestPort = lib.mkOption {
      type = lib.types.addCheck lib.types.port (port: port > 0 && port != 53);
      default = 443;
      description = "TCP port of the reviewed RTMPS ingest.";
    };
    localIngest = {
      enable = lib.mkEnableOption ''
        live transmission over plain RTMP to one private local ingest stand-in,
        through a relay on the transmitter namespace's loopback. Local production
        pod only: the production host asserts it off'';
      address = lib.mkOption {
        type = v4;
        description = "Private IPv4 address of the local ingest stand-in.";
      };
      port = lib.mkOption {
        type = lib.types.port;
        default = 1935;
        description = "TCP port of the local ingest stand-in, also bound by the relay on the namespace loopback.";
      };
      app = lib.mkOption {
        type = lib.types.strMatching "[a-zA-Z0-9_-]+";
        default = "live";
        description = "RTMP application name at the local ingest stand-in.";
      };
    };
    ntpServers = lib.mkOption {
      type = addressList;
      default = [ ];
      description = "Approved literal IPv4 and IPv6 addresses for systemd-timesyncd.";
    };
  };

  config = lib.mkIf cfg.enable (
    lib.mkMerge [
      (lib.mkIf hasOnline {
        assertions = [
          {
            assertion = cfg.dnsResolvers != [ ] && builtins.length cfg.dnsResolvers <= 3;
            message = "Station networking requires one to three public DNS resolver addresses.";
          }
          {
            assertion = config.networking.enableIPv6 && config.networking.nftables.enable;
            message = "Station namespaces require IPv6 and the NixOS nftables backend.";
          }
        ];

        boot.kernel.sysctl = {
          "net.ipv4.ip_forward" = 1;
          "net.ipv6.conf.all.forwarding" = 1;
        };
        networking.dhcpcd.denyInterfaces = map (link: link.host) links;
        networking.firewall = {
          filterForward = true;
          extraForwardRules = "iifname { ${interfaces} } accept";
        };
        networking.nftables = {
          enable = true;
          tables.station_netns = {
            family = "inet";
            content = ''
              chain input {
                type filter hook input priority filter - 10; policy accept;
                iifname { ${interfaces} } counter drop
              }
              chain forward {
                type filter hook forward priority filter - 10; policy accept;
                iifname { ${interfaces} } ct status dnat counter drop
                iifname { ${interfaces} } oifname { ${interfaces} } counter drop
                ${lib.concatMapStrings (link: ''
                  iifname "${link.host}" ip saddr ${link.guest4} jump ${link.host}
                  iifname "${link.host}" ip6 saddr ${link.guest6} jump ${link.host}
                '') links}
                iifname { ${interfaces} } counter drop
                oifname { ${interfaces} } ct direction reply ct state { established, related } accept
                oifname { ${interfaces} } counter drop
              }
              ${lib.concatMapStrings (link: ''
                chain ${link.host} {
                  ${egress link}
                }
              '') links}
              chain postrouting {
                type nat hook postrouting priority srcnat; policy accept;
                ${lib.concatMapStrings (link: ''
                  iifname "${link.host}" ip saddr ${link.guest4} masquerade
                  iifname "${link.host}" ip6 saddr ${link.guest6} masquerade
                '') links}
              }
            '';
          };
        };
        systemd.services = (lib.mapAttrs' mkNamespace online) // (lib.mapAttrs attachNamespace online);
      })
      (lib.mkIf local.enable {
        assertions = [
          {
            assertion = !cfg.dryRun;
            message = "services.station.localIngest requires services.station.dryRun = false.";
          }
        ];
        services.station.ingest = "local-ingest";
        systemd.services.station-local-ingest-relay = {
          description = "Relay from the transmitter namespace loopback to the local ingest stand-in";
          bindsTo = [ "station-transmitter-netns.service" ];
          after = [ "station-transmitter-netns.service" ];
          before = [ "station-transmitter.service" ];
          partOf = [
            "station.target"
            "station-transmitter-netns.service"
          ];
          serviceConfig = {
            # A new namespace's loopback starts down; the host transmitter never needs it.
            ExecStartPre = "+${lib.getExe' pkgs.iproute2 "ip"} -netns station-transmitter link set dev lo up";
            ExecStart = "${pkgs.socat}/bin/socat TCP4-LISTEN:${localPort},bind=127.0.0.1,reuseaddr,fork TCP4:${local.address}:${localPort}";
            NetworkNamespacePath = "/run/netns/station-transmitter";
            DynamicUser = true;
            Restart = "on-failure";
            RestartSec = "5s";
            NoNewPrivileges = true;
            ProtectSystem = "strict";
            ProtectHome = true;
            PrivateTmp = true;
            PrivateDevices = true;
            PrivateIPC = true;
            ProtectKernelTunables = true;
            ProtectKernelModules = true;
            ProtectKernelLogs = true;
            ProtectControlGroups = true;
            RestrictNamespaces = true;
            RestrictSUIDSGID = true;
            LockPersonality = true;
            MemoryDenyWriteExecute = true;
            SystemCallFilter = "@system-service";
            SystemCallArchitectures = "native";
            CapabilityBoundingSet = "";
            RestrictAddressFamilies = [
              "AF_UNIX"
              "AF_INET"
            ];
            UMask = "0077";
          };
        };
        systemd.services.station-transmitter = {
          wants = [ "station-local-ingest-relay.service" ];
          after = [ "station-local-ingest-relay.service" ];
        };
      })
      (lib.mkIf timesync {
        services.timesyncd.settings.Time = {
          NTP = lib.concatStringsSep " " cfg.ntpServers;
          FallbackNTP = "";
        };
        # timesyncd starts before sysinit.target, ahead of the main nftables unit.
        # Keep its early table intact across host firewall loads and reloads.
        networking.nftables.flushRuleset = false;
        systemd.services.station-timesync-egress = {
          description = "Install the host time synchronization egress firewall";
          unitConfig.DefaultDependencies = false;
          after = [
            "local-fs.target"
            "systemd-modules-load.service"
          ];
          serviceConfig = {
            Type = "oneshot";
            RemainAfterExit = true;
            ExecStart = "${nft} --file ${timesyncRules}";
            ExecStop = "${nft} delete table inet station_timesync";
          };
        };
        systemd.services.systemd-timesyncd = {
          bindsTo = [ "station-timesync-egress.service" ];
          partOf = [ "station-timesync-egress.service" ];
          after = [ "station-timesync-egress.service" ];
          restartTriggers = [ timesyncRules ];
          serviceConfig = {
            User = "systemd-timesync";
            DynamicUser = false;
          };
        };
      })
    ]
  );
}
