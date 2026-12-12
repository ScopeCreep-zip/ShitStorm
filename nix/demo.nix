{
  config,
  lib,
  pkgs,
  ...
}:

# The demo profile (06 "Operator experience"): synthetic data, no
# credentials, no internet. A oneshot spools the parser fixtures into the raw
# spool as the broker would, every 30 minutes, so the parser, newsroom and
# playout air data products from them. The on-air name says it is a demo.
# The VM tests import this profile for their synthetic data.
let
  cfg = config.services.station;
  state = cfg.stateDir;
  fixtures = lib.fileset.toSource {
    root = ../crates/parsers/tests/fixtures;
    fileset = ../crates/parsers/tests/fixtures;
  };
in
{
  services.station = {
    enable = true;
    name = lib.mkDefault "Synthetic Demo";
    dryRun = lib.mkDefault true;
    brokerNetwork = lib.mkDefault false;
  };
  services.timesyncd.enable = false;

  systemd.services.station-synthetic-feed = {
    description = "Spool synthetic demo fixtures";
    wantedBy = [ "station.target" ];
    partOf = [ "station.target" ];
    before = [ "station-parser.service" ];
    after = [ "systemd-tmpfiles-setup.service" ];
    unitConfig.RequiresMountsFor = state;
    path = [ pkgs.coreutils ];
    serviceConfig = {
      Type = "oneshot";
      User = "station-broker";
      Group = "station";
      ExecStart = "${pkgs.bash}/bin/bash ${./demo-feed.sh} ${state} ${fixtures}";
      PrivateNetwork = true;
      IPAddressDeny = "any";
      RestrictAddressFamilies = "none";
      PrivateDevices = true;
      PrivateTmp = true;
      NoNewPrivileges = true;
      ProtectSystem = "strict";
      ProtectHome = true;
      CapabilityBoundingSet = "";
      SystemCallFilter = "@system-service";
      ReadWritePaths = [ "${state}/spool/raw" ];
      UMask = "0077";
      Slice = "station-bulk.slice";
    };
  };
  systemd.timers.station-synthetic-feed = {
    wantedBy = [ "timers.target" ];
    timerConfig = {
      OnUnitActiveSec = "30min";
      AccuracySec = "1min";
    };
  };
}
