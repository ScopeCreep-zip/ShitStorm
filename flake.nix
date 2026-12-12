{
  description = "Unattended broadcast station";

  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/nixos-26.11";
    # Optional runtime secret provisioning (06 "Runtime secret provisioning").
    sops-nix = {
      url = "github:Mic92/sops-nix";
      inputs.nixpkgs.follows = "nixpkgs";
    };
  };

  outputs =
    {
      self,
      nixpkgs,
      sops-nix,
    }:
    let
      inherit (nixpkgs) lib;
      # Production runs on x86_64. aarch64 serves the local production pod on
      # Apple Silicon (docs/09 "Local production pod").
      linuxSystems = [
        "x86_64-linux"
        "aarch64-linux"
      ];
      forLinux = lib.genAttrs linuxSystems;
      pkgsFor = system: nixpkgs.legacyPackages.${system};
      assetsFor =
        system:
        import ./nix/assets.nix {
          inherit lib;
          pkgs = pkgsFor system;
        };
      station = forLinux (
        system:
        import ./nix/station.nix {
          inherit lib;
          pkgs = pkgsFor system;
          assetDigests = (assetsFor system).digests;
        }
      );
      # The appliance whose closure each system's SBOM inventories.
      appliance = {
        x86_64-linux = self.nixosConfigurations.station-host;
        aarch64-linux = self.nixosConfigurations.pod;
      };
      vmTests = forLinux (
        system:
        lib.mapAttrs
          (
            _: test:
            (pkgsFor system).testers.runNixOSTest (
              import test {
                stationModule = self.nixosModules.station;
                demoProfile = ./nix/demo.nix;
                station = station.${system};
              }
            )
          )
          {
            boot = ./nix/tests/boot.nix;
            isolation = ./nix/tests/isolation.nix;
            continuity = ./nix/tests/continuity.nix;
            restore = ./nix/tests/restore.nix;
          }
      );
    in
    {
      packages = forLinux (
        system:
        {
          default = station.${system};
          station = station.${system};
          assets = (assetsFor system).bundle;
          sbom = import ./nix/sbom.nix {
            inherit lib;
            pkgs = pkgsFor system;
            station = station.${system};
            assets = (assetsFor system).bundle;
            appliance = appliance.${system}.config.system.build.toplevel;
          };
        }
        // lib.optionalAttrs (system == "x86_64-linux") {
          # A raw EFI disk image of the example host (06 "Operator experience").
          appliance-image = self.nixosConfigurations.station-host.config.system.build.images.raw-efi;
        }
      );

      apps = forLinux (system: {
        default = {
          type = "app";
          program = "${station.${system}}/bin/stationctl";
          meta.description = "Station operator CLI";
        };
      });

      # The NixOS VM tests by name, to build one on its own:
      #   nix build path:.#legacyPackages.x86_64-linux.vmTests.boot
      legacyPackages = forLinux (system: {
        vmTests = vmTests.${system};
      });

      checks = forLinux (
        system:
        let
          pkgs = pkgsFor system;
        in
        {
          inherit (self.packages.${system}) station assets sbom;
          state-access = import ./nix/checks/state-access.nix {
            inherit lib pkgs;
            inherit (self.nixosConfigurations.demo) config;
          };
        }
        # x86_64 runners have KVM and run the VM tests. Elsewhere `nix flake
        # check` evaluates them without running: emulated QEMU takes hours
        # (docs/09 "Verification status").
        // (
          if system == "x86_64-linux" then
            lib.mapAttrs' (name: test: lib.nameValuePair "vm-${name}" test) vmTests.${system}
          else
            {
              vm-tests-evaluate = pkgs.writeText "station-vm-tests" (
                lib.concatStrings (
                  lib.mapAttrsToList (
                    name: test: "${name} ${builtins.unsafeDiscardStringContext test.drvPath}\n"
                  ) vmTests.${system}
                )
              );
            }
        )
      );

      devShells = lib.genAttrs [ "aarch64-darwin" "x86_64-linux" ] (
        system:
        let
          pkgs = pkgsFor system;
        in
        {
          default = pkgs.mkShell {
            packages = with pkgs; [
              cargo
              rustc
              rustfmt
              clippy
              pkg-config
              (import ./nix/ffmpeg.nix { inherit pkgs; })
              sqlite
              # tools/verify-design.sh: the design package's Python checks.
              (python3.withPackages (
                ps: with ps; [
                  jsonschema
                  rfc3339-validator
                  pillow
                ]
              ))
            ];
          };
        }
      );

      nixosModules.station =
        { lib, pkgs, ... }:
        {
          imports = [
            ./nix/module.nix
            sops-nix.nixosModules.sops
          ];
          services.station.package = lib.mkDefault self.packages.${pkgs.stdenv.hostPlatform.system}.station;
        };
      nixosModules.default = self.nixosModules.station;

      nixosConfigurations.station-host = lib.nixosSystem {
        modules = [
          self.nixosModules.station
          ./nix/host.nix
        ];
      };

      # The production appliance policy in a container on an aarch64 Docker host,
      # publishing to a local ingest stand-in.
      nixosConfigurations.pod = lib.nixosSystem {
        modules = [
          self.nixosModules.station
          ./nix/pod.nix
        ];
      };

      # Boots with synthetic data, no credentials and no network adapter.
      nixosConfigurations.demo = lib.nixosSystem {
        modules = [
          self.nixosModules.station
          ./nix/host.nix
          ./nix/demo.nix
          (
            { lib, ... }:
            {
              networking.hostName = "station-demo";
              virtualisation.vmVariant = {
                services.getty.autologinUser = "root";
                virtualisation = {
                  memorySize = 4096;
                  cores = 2;
                  qemu.networkingOptions = lib.mkForce [ "-nic none" ];
                };
              };
            }
          )
        ];
      };
    };
}
