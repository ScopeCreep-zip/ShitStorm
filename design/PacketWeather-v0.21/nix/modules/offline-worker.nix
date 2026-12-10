# Restricted offline unit constructor; only use for a reviewed executable.
# Not a network broker, GPU or transmitter profile.
{ config, lib, ... }: {
  options.services.packetweather.offlineWorkers = lib.mkOption {
    default = {};
    type = lib.types.attrsOf (lib.types.submodule ({name,...}: {
      options = {
        command = lib.mkOption { type = lib.types.str; };
        memoryMax = lib.mkOption { type = lib.types.str; default = "512M"; };
      };
    }));
  };
  config = let cfg = config.services.packetweather.offlineWorkers; in {
    systemd.services = lib.mapAttrs' (name: worker: lib.nameValuePair ("packetweather-" + name) {
      wantedBy = [ "multi-user.target" ];
      serviceConfig = {
        ExecStart = worker.command; DynamicUser = true; StateDirectory = "packetweather-" + name;
        RuntimeDirectory = "packetweather-" + name; UMask = "0077";
        NoNewPrivileges = true; ProtectSystem = "strict"; ProtectHome = true;
        PrivateTmp = true; PrivateNetwork = true; PrivateDevices = true;
        RestrictAddressFamilies = [ "AF_UNIX" ]; CapabilityBoundingSet = ""; AmbientCapabilities = "";
        ProtectKernelTunables = true; ProtectKernelModules = true; ProtectControlGroups = true;
        ProtectKernelLogs = true; RestrictSUIDSGID = true; LockPersonality = true;
        InaccessiblePaths = [ "-/nix/var/nix/daemon-socket" "-/run/dbus" "-/run/systemd/private" ];
        MemoryMax = worker.memoryMax; TasksMax = 32; Restart = "on-failure"; RestartSec = 5;
      };
    }) cfg;
  };
}
