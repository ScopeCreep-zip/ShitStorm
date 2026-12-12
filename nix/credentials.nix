{
  config,
  lib,
  options,
  pkgs,
  ...
}:

# Runtime credentials (06 "Runtime secret provisioning"). The default is an
# administrator-provisioned protected file named by a runtime path string;
# services.station.sops.enable provisions the same paths with sops-nix.
# Either way systemd loads the file with LoadCredential, so it never enters
# the Nix store, arguments or environment.
let
  cfg = config.services.station;
  live = !cfg.dryRun;
  filePath = lib.types.strMatching "/[a-zA-Z0-9_.-]+(/[a-zA-Z0-9_.-]+)*";
  sourceId = "[a-zA-Z0-9][a-zA-Z0-9._-]*";
  runtimePath =
    path:
    !(lib.any (part: part == "." || part == "..") (lib.splitString "/" path))
    && !builtins.hasContext path
    && !lib.hasPrefix "${builtins.storeDir}/" path;
  streamKeySecret = "station/stream-key";
  brokerSecret = source: "station/broker/${source}";
  # A live transmitter without its key must fail where the operator looks
  # (unit state and journal), never fall back to dry run or skip quietly.
  requireStreamKey = pkgs.writeShellScript "station-require-stream-key" ''
    if [ ! -s "$1/stream-key" ]; then
      echo "station-transmitter: the stream-key credential is missing or empty; live transmission (services.station.dryRun = false) refuses to start" >&2
      exit 1
    fi
  '';
  sopsAvailable = options ? sops;
in
{
  options.services.station = {
    streamKeyFile = lib.mkOption {
      type = lib.types.nullOr filePath;
      default = null;
      description = "Absolute runtime credential file as a string, outside the Nix store. Read when the unit starts, not at evaluation.";
    };
    brokerCredentialFiles = lib.mkOption {
      type = lib.types.attrsOf filePath;
      default = { };
      description = "Runtime token file paths outside the Nix store, keyed by registry source ID.";
    };
    sops = {
      enable = lib.mkEnableOption ''
        sops-nix provisioning of the stream key (`${streamKeySecret}`) and the
        broker tokens (`station/broker/<source-id>`) from services.station.sops.file.
        The flake's nixosModules.station imports sops-nix'';
      file = lib.mkOption {
        type = lib.types.path;
        description = "sops-encrypted file from the private operator configuration. Only ciphertext enters the Nix store.";
      };
      ageKeyFile = lib.mkOption {
        type = filePath;
        default = "/var/lib/sops-nix/key.txt";
        description = "Root-only per-host age identity that decrypts services.station.sops.file at activation.";
      };
      brokerSources = lib.mkOption {
        type = lib.types.listOf (lib.types.strMatching sourceId);
        default = [ ];
        description = "Registry source IDs whose broker token is stored in the sops file.";
      };
    };
  };

  config = lib.mkIf cfg.enable (
    lib.mkMerge [
      {
        assertions = [
          {
            assertion = !live || cfg.streamKeyFile != null;
            message = "Live transmission requires services.station.streamKeyFile or services.station.sops.enable.";
          }
          {
            assertion = cfg.streamKeyFile == null || runtimePath cfg.streamKeyFile;
            message = "Station streamKeyFile must be a runtime path outside the Nix store.";
          }
          {
            assertion =
              lib.all (source: builtins.match sourceId source != null) (
                builtins.attrNames cfg.brokerCredentialFiles
              )
              && lib.all runtimePath (builtins.attrValues cfg.brokerCredentialFiles);
            message = "Station brokerCredentialFiles must map source IDs to runtime paths outside the Nix store.";
          }
          {
            assertion = !cfg.sops.enable || sopsAvailable;
            message = "services.station.sops.enable needs the sops-nix NixOS module; nixosModules.station imports it.";
          }
        ];

        systemd.services.station-broker.serviceConfig = lib.mkIf (cfg.brokerCredentialFiles != { }) {
          LoadCredential = lib.mapAttrsToList (source: path: "${source}:${path}") cfg.brokerCredentialFiles;
        };
        systemd.services.station-transmitter.serviceConfig = lib.mkIf (live && cfg.streamKeyFile != null) {
          LoadCredential = "stream-key:${cfg.streamKeyFile}";
          ExecStartPre = "${requireStreamKey} %d";
        };
      }
      (lib.optionalAttrs sopsAvailable (
        lib.mkIf cfg.sops.enable {
          sops.age.keyFile = cfg.sops.ageKeyFile;
          sops.secrets = {
            ${streamKeySecret} = lib.mkIf live {
              sopsFile = cfg.sops.file;
              mode = "0400";
              restartUnits = [ "station-transmitter.service" ];
            };
          }
          // lib.genAttrs (map brokerSecret cfg.sops.brokerSources) (_: {
            sopsFile = cfg.sops.file;
            mode = "0400";
            restartUnits = [ "station-broker.service" ];
          });
          services.station = {
            streamKeyFile = lib.mkIf live config.sops.secrets.${streamKeySecret}.path;
            brokerCredentialFiles = lib.genAttrs cfg.sops.brokerSources (
              source: config.sops.secrets.${brokerSecret source}.path
            );
          };
        }
      ))
    ]
  );
}
