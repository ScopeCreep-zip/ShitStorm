{
  config,
  lib,
  pkgs,
  ...
}:

let
  cfg = config.services.station;
  access = (import ./state-access.nix).maintenance;
  state = cfg.stateDir;
  recipients = pkgs.writeText "station-backup-recipients" (
    lib.concatMapStrings (recipient: "${recipient}\n") cfg.backup.ageRecipients
  );
  maintenanceService = name: script: args: {
    after = [ "systemd-tmpfiles-setup.service" ];
    unitConfig.RequiresMountsFor = state;
    serviceConfig = {
      Type = "oneshot";
      User = access.${name}.user;
      Group = "station";
      ExecStart = "${pkgs.bash}/bin/bash ${script} ${lib.escapeShellArgs ([ state ] ++ args)}";
      PrivateNetwork = true;
      IPAddressDeny = "any";
      RestrictAddressFamilies = "none";
      PrivateDevices = true;
      PrivateTmp = true;
      PrivateIPC = true;
      NoNewPrivileges = true;
      ProtectSystem = "strict";
      ProtectHome = true;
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
      InaccessiblePaths = [
        "-/nix/var/nix/daemon-socket"
        "-/run/systemd"
        "-/run/dbus"
        "-/run/user"
      ];
      ReadWritePaths = map (path: "${state}/${path}") access.${name}.writes;
      UMask = "0077";
      Slice = "station-bulk.slice";
    };
  };
in
{
  options.services.station = {
    backup.ageRecipients = lib.mkOption {
      # Classic X25519 or post-quantum hybrid (age-keygen's default) recipients.
      type = lib.types.listOf (lib.types.strMatching "age1(pq1)?[02-9ac-hj-np-z]+");
      default = [ ];
      example = [ "age1ql3z7hjy54pw3hyww5ayyfg7zqgvc7w3j2elw8zmrj2kg5sfn9aqmcac8p" ];
      description = ''
        age recipients that encrypt each newsroom backup. The matching
        identities stay off the appliance. With an empty list the backups are
        plaintext and must not leave the appliance unencrypted.
      '';
    };
    retention.backupCopies = lib.mkOption {
      type = lib.types.ints.positive;
      default = 7;
      description = "Number of newest successful newsroom backups kept under the state directory.";
    };
    retention.journal = lib.mkOption {
      type = lib.types.strMatching "[0-9]+(day|week|month)";
      default = "14day";
      description = "journald MaxRetentionSec for the station host.";
    };
  };

  config = lib.mkIf cfg.enable {
    users.users.${access.station-disk-watermark.user} = {
      isSystemUser = true;
      group = "station";
    };
    # Appends to the operator-flag ACL in deploy/station-tmpfiles.conf.
    systemd.tmpfiles.rules = [
      "a+ ${state}/control - - - - u:${access.station-disk-watermark.user}:rwx"
    ];
    services.journald.settings.Journal.MaxRetentionSec = lib.mkDefault cfg.retention.journal;

    systemd.services = {
      station-disk-watermark =
        lib.recursiveUpdate
          (maintenanceService "station-disk-watermark" ../deploy/station-disk-watermark.sh [ ])
          {
            description = "Pause publication at the state volume high-water mark";
            path = [
              pkgs.coreutils
              pkgs.gawk
            ];
          };
      station-sqlite-backup =
        lib.recursiveUpdate
          (maintenanceService "station-sqlite-backup" ../deploy/station-sqlite-backup.sh (
            [ (toString cfg.retention.backupCopies) ]
            ++ lib.optional (cfg.backup.ageRecipients != [ ]) "${recipients}"
          ))
          {
            description = "Back up the newsroom SQLite database";
            after = [
              "systemd-tmpfiles-setup.service"
              "station-newsroom.service"
            ];
            unitConfig.ConditionPathExists = "${state}/newsroom/newsroom.sqlite";
            path = [
              pkgs.coreutils
              pkgs.sqlite
              pkgs.age
            ];
          };
    };

    systemd.timers = {
      station-disk-watermark = {
        wantedBy = [ "timers.target" ];
        timerConfig = {
          OnBootSec = "1min";
          OnUnitActiveSec = "1min";
          AccuracySec = "10s";
        };
      };
      station-sqlite-backup = {
        wantedBy = [ "timers.target" ];
        timerConfig = {
          OnCalendar = "daily";
          Persistent = true;
        };
      };
    };
  };
}
