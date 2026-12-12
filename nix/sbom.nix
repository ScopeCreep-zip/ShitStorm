{
  lib,
  pkgs,
  station,
  assets,
  appliance,
}:

# Release inventory (06 "Supply chain and lifecycle"; SCVS 1.1-1.4, 2.1-2.9):
# CycloneDX documents for every workspace crate and its Cargo dependencies,
# the Nix closures of the station package and of the appliance system with
# their NAR hashes, and the asset bundle's digests. The release job signs
# this output together with the closure.
let
  closures = lib.mapAttrs (_: root: pkgs.closureInfo { rootPaths = [ root ]; }) {
    inherit station appliance;
  };
in
pkgs.stdenv.mkDerivation {
  pname = "station-sbom";
  inherit (station) version src cargoDeps;
  nativeBuildInputs = [
    pkgs.rustPlatform.cargoSetupHook
    pkgs.cargo
    pkgs.rustc
    pkgs.cargo-cyclonedx
  ];
  dontConfigure = true;
  buildPhase = ''
    runHook preBuild
    export CARGO_NET_OFFLINE=true
    cargo cyclonedx --all --format json --spec-version 1.5 --describe crate
    runHook postBuild
  '';
  installPhase = ''
    runHook preInstall
    mkdir -p "$out/cyclonedx" "$out/closure" "$out/assets"
    find . -name '*.cdx.json' -not -path './target/*' -print0 |
      while IFS= read -r -d "" bom; do
        install -m 0444 "$bom" "$out/cyclonedx/$(basename "$bom")"
      done
    if [ -z "$(ls "$out/cyclonedx")" ]; then
      echo "cargo-cyclonedx wrote no documents" >&2
      exit 1
    fi
    ${lib.concatStrings (
      lib.mapAttrsToList (name: info: ''
        install -m 0444 ${info}/store-paths "$out/closure/${name}.store-paths"
        install -m 0444 ${info}/registration "$out/closure/${name}.registration"
      '') closures
    )}
    install -m 0444 ${assets}/SHA256SUMS "$out/assets/SHA256SUMS"
    cp -R ${assets}/manifests "$out/assets/manifests"
    runHook postInstall
  '';
}
