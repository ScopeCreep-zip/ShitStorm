{
  config,
  lib,
  pkgs,
  ...
}:

# Appliance policy shared by the production host and the local production pod.
# Hardware, boot and disk settings live in host.nix.
{
  options.services.station.releasePublicKeys = lib.mkOption {
    type = lib.types.listOf (lib.types.strMatching "[a-zA-Z0-9._-]+:[a-zA-Z0-9+/]+=*");
    default = [ ];
    description = ''
      Public keys of the release signing identity (docs/09 "Sign a release"),
      pinned out of band. The host trusts them besides cache.nixos.org.
    '';
  };

  config = {
    system.stateVersion = "26.11";

    services.station = {
      enable = true;
      # 05 makes offline narration part of the programme, not an option.
      enableTts = true;
    };
    # 06 "Release pipeline" step 4: signatures required, no trust bypass, and
    # only root may talk to the Nix daemon at all. Flakes stay disabled on the
    # appliance, so no flake can supply Nix configuration.
    nix.settings = {
      require-sigs = true;
      trusted-public-keys = lib.mkForce (
        [ "cache.nixos.org-1:6NCHdD59X431o0gWypbMrAURkbJ16ZPMQFGspcDShjY=" ]
        ++ config.services.station.releasePublicKeys
      );
      trusted-users = lib.mkForce [ "root" ];
      allowed-users = lib.mkForce [ "root" ];
    };
    services.xserver.enable = false;
    networking = {
      firewall = {
        enable = true;
        allowedTCPPorts = [ ];
        allowedUDPPorts = [ ];
      };
      wireless.enable = false;
      networkmanager.enable = false;
    };
    hardware.bluetooth.enable = false;

    services.openssh = {
      # Opt in together with services.station.managementInterface.
      enable = false;
      openFirewall = false;
      settings = {
        AuthenticationMethods = "publickey";
        PasswordAuthentication = false;
        KbdInteractiveAuthentication = false;
        PermitRootLogin = "no";
      };
    };

    system.autoUpgrade.enable = false;
    environment.systemPackages = [ (import ./ffmpeg.nix { inherit pkgs; }) ];
  };
}
