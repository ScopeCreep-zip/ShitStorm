{
  config,
  lib,
  pkgs,
  ...
}:

let
  cfg = config.services.station;
  access = (import ./state-access.nix).services;
  inherit (cfg) data;
  state = cfg.stateDir;
  atState = paths: map (path: "${state}/${path}") paths;
  socket = "${state}/run/transmitter/transmit.sock";
  socketGroup = "station-playout-socket";
  playoutUid = 47180;
  transmitterUid = 47181;
  transmitterHealth = "${state}/run/transmitter/transmitter-health.json";
  live = !cfg.dryRun;
  local = cfg.localIngest;
  gpu = cfg.encoder != "x264";
  filePath = lib.types.strMatching "/[a-zA-Z0-9_.-]+(/[a-zA-Z0-9_.-]+)*";
  cleanPath = path: !(lib.any (part: part == "." || part == "..") (lib.splitString "/" path));
  runtimePath =
    path:
    cleanPath path
    && !builtins.hasContext path
    && path != builtins.storeDir
    && !lib.hasPrefix "${builtins.storeDir}/" path;
  readJson = path: builtins.fromJSON (builtins.readFile path);
  ttsSpec = readJson ../production/narration/tts-engine.json;
  assetPaths =
    lib.concatMap
      (record: [
        record.path
        (record.license_path or null)
      ])
      (
        lib.concatMap readJson [
          ../assets/manifest.json
          ../assets/fonts/manifest.json
          ../assets/maps/manifest.json
        ]
      )
    ++ map (track: track.local_path or null) (readJson ../production/music/catalog.json).tracks
    ++ [ (ttsSpec.model_path or null) ];
  localAsset =
    path:
    path == null
    || (cleanPath path && builtins.match "[a-zA-Z0-9_.-]+(/[a-zA-Z0-9_.-]+)*" path != null);
  ffmpeg = lib.getExe (import ./ffmpeg.nix { inherit pkgs; });
  ttsEngine = lib.getExe cfg.ttsEngine;

  # What each unit reads and writes comes from nix/state-access.nix; resource
  # budgets come from nix/resources.nix.
  services = {
    station-broker = {
      title = "Station acquisition broker";
      subcommands = [ "run" ];
      network = cfg.brokerNetwork;
    };
    station-parser = {
      title = "Station observation parser";
      subcommands = [ "run" ];
      after = [ "station-broker.service" ];
    };
    station-newsroom = {
      title = "Station newsroom";
      subcommands = [ "run" ];
      after = [ "station-parser.service" ];
    };
    station-playout = {
      title = "Station playout and encoding";
      args = [
        "--source"
        "station"
        "--ffmpeg"
        ffmpeg
        "--encoder"
        cfg.encoder
        "--socket"
        socket
      ]
      ++ lib.optionals gpu [
        "--vaapi-device"
        cfg.renderDevice
      ];
      after = [
        "station-newsroom.service"
        "station-transmitter.service"
      ];
    };
    station-tts = {
      title = "Station offline speech synthesis";
      args = [
        "--engine"
        ttsEngine
      ];
      after = [ "station-playout.service" ];
    };
    station-transmitter = {
      title = "Station transmitter";
      args = [
        "--socket"
        socket
        "--socket-mode"
        "660"
        "--peer-uid"
        (toString playoutUid)
        "--health-file"
        transmitterHealth
      ]
      ++ (
        if live then
          [
            "--ingest"
            (if cfg.ingest == null then "" else cfg.ingest)
          ]
        else
          [ "--dry-run" ]
      )
      ++ lib.optionals local.enable [ "--allow-insecure-local" ];
      network = live;
    };
  };

  command =
    name: svc:
    "${cfg.package}/bin/${name} "
    + lib.escapeShellArgs (
      (svc.subcommands or [ ])
      ++ [
        "--config"
        data
        "--state"
        state
      ]
      ++ (svc.args or [ ])
    );

  mkService =
    name: svc:
    let
      online = svc.network or false;
      playout = name == "station-playout";
      playoutGpu = playout && gpu;
    in
    {
      description = svc.title;
      partOf = [ "station.target" ];
      after = [
        "systemd-tmpfiles-setup.service"
      ]
      ++ (svc.after or [ ]);
      unitConfig = {
        RequiresMountsFor = state;
        StartLimitIntervalSec = "120s";
        StartLimitBurst = 5;
      }
      // lib.optionalAttrs (name == "station-transmitter") {
        ConditionPathExists = "!${state}/control/stop";
      };
      serviceConfig = {
        Type = "exec";
        User = name;
        Group = "station";
        ExecStart = command name svc;
        Restart = "on-failure";
        RestartSec = "5s";
        NoNewPrivileges = true;
        ProtectSystem = "strict";
        PrivateNetwork = true;
        ProtectHome = true;
        PrivateTmp = true;
        PrivateDevices = !playoutGpu;
        PrivateIPC = true;
        ProtectKernelTunables = true;
        ProtectKernelModules = true;
        ProtectKernelLogs = true;
        ProtectControlGroups = true;
        RestrictNamespaces = true;
        RestrictSUIDSGID = true;
        LockPersonality = true;
        # The VA-API driver JIT needs writable-to-executable memory transitions.
        MemoryDenyWriteExecute = !playout;
        SystemCallFilter = "@system-service";
        SystemCallArchitectures = "native";
        CapabilityBoundingSet = "";
        UMask = "0077";
        LimitCORE = 0;
        InaccessiblePaths = [
          "-/nix/var/nix/daemon-socket"
          "-/run/dbus"
          "-/run/nscd"
          "-/run/user"
          "-/run/sshd"
          "${state}/backup"
        ]
        ++ (
          if online then
            [
              # resolv.conf may point into /run/systemd/resolve on the host.
              "-/run/systemd/private"
              "-/run/systemd/userdb"
              "-/run/systemd/resolve/io.systemd.Resolve"
            ]
          else
            [ "-/run/systemd" ]
        );
        ReadOnlyPaths = [
          data
          state
        ]
        ++ atState access.${name}.reads;
        ReadWritePaths = atState (access.${name}.mounts or access.${name}.writes);
        RestrictAddressFamilies = [
          "AF_UNIX"
        ]
        ++ lib.optionals online [
          "AF_INET"
          "AF_INET6"
        ];
      }
      // lib.optionalAttrs playout {
        SystemCallErrorNumber = "ENOSYS";
      }
      // lib.optionalAttrs (!online) {
        IPAddressDeny = "any";
      }
      // lib.optionalAttrs playoutGpu {
        SupplementaryGroups = "render";
        DevicePolicy = "closed";
        DeviceAllow = "${cfg.renderDevice} rw";
      };
    };

  # 06 "Runtime authority" and "Module contract": every station process unit
  # keeps its isolation, and runs only the station package with the approved
  # engines.
  isolationAssertions =
    name: svc:
    let
      effective = config.systemd.services.${name}.serviceConfig;
      online = svc.network or false;
      namespace = if online then "/run/netns/${name}" else null;
      families = [
        "AF_UNIX"
      ]
      ++ lib.optionals online [
        "AF_INET"
        "AF_INET6"
      ];
      require = assertion: what: {
        inherit assertion;
        message = "${name} requires ${what}.";
      };
    in
    [
      (require (
        (effective.PrivateNetwork or false) == true && (effective.NetworkNamespacePath or null) == namespace
      ) "PrivateNetwork and its configured network namespace")
      (require ((effective.ProtectSystem or null) == "strict") "ProtectSystem=strict")
      (require ((effective.ProtectHome or false) == true) "ProtectHome")
      (require ((effective.NoNewPrivileges or false) == true) "NoNewPrivileges")
      (require ((effective.User or "root") == name) "User=${name} (never root)")
      (require ((effective.CapabilityBoundingSet or null) == "") "an empty CapabilityBoundingSet")
      (require ((effective.UMask or null) == "0077") "UMask=0077")
      (require (
        (effective.RestrictAddressFamilies or null) == families
      ) "RestrictAddressFamilies=${toString families}")
      (require (
        online || (effective.IPAddressDeny or null) == "any"
      ) "IPAddressDeny=any while it has no network")
      (require (
        toString (effective.ExecStart or "") == command name svc
      ) "ExecStart to run ${cfg.package}/bin/${name} with the module's arguments, and nothing else")
    ];
in
{
  imports = [
    ./contract.nix
    ./credentials.nix
    ./network.nix
    ./maintenance.nix
    ./resources.nix
  ];

  options.services.station = {
    enable = lib.mkEnableOption "the broadcast station";
    package = lib.mkOption {
      type = lib.types.package;
      description = "Station binaries and assets. The flake module provides a default.";
    };
    stateDir = lib.mkOption {
      type = filePath;
      default = "/var/lib/station";
      description = "Absolute directory for mutable station state.";
    };
    encoder = lib.mkOption {
      type = lib.types.enum [
        "x264"
        "vaapi"
        "auto"
      ];
      default = "x264";
      description = "Playout encoder. VA-API and auto grant playout access to the configured DRM render node.";
    };
    renderDevice = lib.mkOption {
      type = lib.types.strMatching "/dev/dri/renderD[0-9]+";
      default = "/dev/dri/renderD128";
      description = "DRM render node used by FFmpeg and allowed by the playout device policy.";
    };
    dryRun = lib.mkOption {
      type = lib.types.bool;
      default = true;
      description = "Run the transmitter offline without loading a stream key.";
    };
    brokerNetwork = lib.mkEnableOption "broker networking for sources enabled in the packaged registry";
    enableTts = lib.mkEnableOption "starting the approved offline TTS worker with the station";
    ttsEngine = lib.mkOption {
      type = lib.types.package;
      default = import ./piper-tts.nix { inherit pkgs; };
      defaultText = lib.literalMD "Piper 1.9.0 from `nix/piper-tts.nix`";
      description = "The speech engine package. station-tts runs it with the voice model pinned in production/narration/tts-engine.json.";
    };
  };

  config = lib.mkIf cfg.enable {
    assertions = [
      {
        assertion = runtimePath state && builtins.stringLength socket <= 107;
        message = "Station stateDir must be a runtime directory short enough for the Unix socket path.";
      }
      {
        assertion = lib.isDerivation cfg.package && lib.all localAsset assetPaths;
        message = "Station assets must come from the station package and use local, package-relative paths.";
      }
      {
        assertion = baseNameOf ttsEngine == ttsSpec.program;
        message = "services.station.ttsEngine must provide the reviewed engine program `${ttsSpec.program}` named in production/narration/tts-engine.json.";
      }
      {
        assertion = config.networking.firewall.enable;
        message = "The station requires networking.firewall.enable.";
      }
      {
        assertion = !config.services.openssh.openFirewall;
        message = "The station requires services.openssh.openFirewall = false.";
      }
    ]
    ++ lib.concatLists (lib.mapAttrsToList isolationAssertions services);

    environment.systemPackages = [ cfg.package ];
    services.openssh.openFirewall = lib.mkDefault false;

    users.groups = {
      station = { };
      ${socketGroup} = {
        members = [ "station-playout" ];
      };
    }
    // lib.optionalAttrs gpu { render = { }; };
    users.users = lib.mapAttrs (
      name: _:
      {
        isSystemUser = true;
        group = "station";
      }
      // lib.optionalAttrs (name == "station-playout") { uid = playoutUid; }
      // lib.optionalAttrs (name == "station-transmitter") { uid = transmitterUid; }
    ) services;

    systemd.tmpfiles.rules = lib.filter (line: line != "" && !lib.hasPrefix "#" line) (
      lib.splitString "\n" (
        lib.replaceStrings [ "/var/lib/station" ] [ state ] (
          builtins.readFile ../deploy/station-tmpfiles.conf
        )
      )
    );

    systemd.targets.station = {
      description = "Broadcast station";
      wantedBy = [ "multi-user.target" ];
      wants = [
        "station-broker.service"
        "station-parser.service"
        "station-newsroom.service"
        "station-playout.service"
        "station-transmitter.service"
      ]
      ++ lib.optional cfg.enableTts "station-tts.service";
    };
    systemd.services = lib.mapAttrs mkService services;
    systemd.settings.Manager.RuntimeWatchdogSec = lib.mkDefault "30s";
    services.journald.settings.Journal = {
      SystemMaxUse = lib.mkDefault "512M";
      RuntimeMaxUse = lib.mkDefault "128M";
    };
    services.timesyncd.enable = lib.mkDefault true;
  };
}
