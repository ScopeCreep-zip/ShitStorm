{
  config,
  lib,
  pkgs,
  ...
}:

{
  imports = [ ./appliance.nix ];

  options.services.station.enableIntelGuC = lib.mkEnableOption ''
    i915 HuC firmware loading (i915.enable_guc=2) for tested hardware
  '';

  config = {
    nixpkgs.hostPlatform = "x86_64-linux";

    assertions = [
      {
        assertion = !config.services.station.localIngest.enable;
        message = "The production host must not enable services.station.localIngest (local production pod only).";
      }
      {
        assertion = config.services.station.liveSources == [ ];
        message = "The production host keeps the release registry: services.station.liveSources is for the local production pod only.";
      }
    ];

    # The release signing key (docs/09 "Sign a release"), made by
    # tools/make-release-key.sh; its secret half is NIX_SIGNING_KEY in the
    # repository's `release` environment.
    services.station.releasePublicKeys = [
      "station-release-1:MUImVLi6KxUnkm2PJ8LeeaOoUt3P7gXWTZckC4rln4g="
    ];

    # Example UEFI layout. Replace both devices and filesystem types with the
    # actual host's generated hardware configuration before building to install.
    fileSystems."/" = lib.mkDefault {
      device = "REPLACE_WITH_ROOT_FILESYSTEM";
      fsType = "ext4";
    };
    fileSystems."/boot" = lib.mkDefault {
      device = "REPLACE_WITH_EFI_SYSTEM_PARTITION";
      fsType = "vfat";
    };
    boot.loader.systemd-boot.enable = true;
    boot.tmp.useTmpfs = true;

    boot.blacklistedKernelModules = [
      "iwlwifi"
      "btusb"
    ];

    hardware.cpu.intel.updateMicrocode = true;
    hardware.graphics = {
      enable = true;
      extraPackages = [ pkgs.intel-media-driver ];
    };
    boot.kernelParams = lib.optional config.services.station.enableIntelGuC "i915.enable_guc=2";
    environment.systemPackages = [ pkgs.libva-utils ];
  };
}
