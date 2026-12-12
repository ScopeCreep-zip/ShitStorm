{
  lib,
  pkgs,
  assetDigests,
}:

let
  binaries = [
    "station-broker"
    "station-parser"
    "station-newsroom"
    "station-playout"
    "station-tts"
    "station-transmitter"
    "station-render"
    "stationctl"
  ];
in
pkgs.rustPlatform.buildRustPackage {
  pname = "station";
  version = "1.0.0";
  src = lib.fileset.toSource {
    root = ../.;
    fileset = lib.fileset.unions [
      ../Cargo.toml
      ../Cargo.lock
      ../crates
      ../xtask
      ../config
      ../production
      ../intelligence
      ../assets
      # The conformance tests check the code against the spec's own fixtures.
      ../design
    ];
  };
  cargoLock.lockFile = ../Cargo.lock;
  # nixpkgs' rustc is newer than the toolchain pinned in rust-toolchain.toml,
  # which CI lints with. A std deprecation newer than that toolchain names a
  # replacement it may not have yet, so it must not fail the appliance build;
  # `warnings = "deny"` would turn a plain warning into an error.
  env.RUSTFLAGS = "--allow deprecated";
  cargoBuildFlags = [
    "--workspace"
    "--exclude"
    "xtask"
    "--bins"
  ];
  cargoTestFlags = [ "--workspace" ];
  # Several transmitter and playout tests encode 1080p30 against the wall
  # clock; running them in parallel starves each other on a shared builder.
  dontUseCargoParallelTests = true;
  nativeBuildInputs = [ pkgs.pkg-config ];
  # The encode-chain tests run station-playout against the FFmpeg the module
  # uses; the supervision tests find encoder children with pgrep.
  nativeCheckInputs = [
    (import ./ffmpeg.nix { inherit pkgs; })
    pkgs.procps
  ];
  # A supervision test expects false(1) in /usr/bin or /bin, which the build
  # sandbox lacks. Point it at coreutils in the build copy only.
  postPatch = ''
    substituteInPlace crates/media/tests/supervision.rs \
      --replace-fail '["/usr/bin/false", "/bin/false"]' '["${pkgs.coreutils}/bin/false"]'
    # The fake TTS engine runs with a cleared environment; the build sandbox
    # has only /bin/sh, so its PATH must name coreutils.
    substituteInPlace crates/narration/tests/support/mod.rs \
      --replace-fail '"PATH": "/usr/bin:/bin"' '"PATH": "${pkgs.coreutils}/bin"'
  '';
  # nixpkgs' cargo hook links rustls' aws-lc-sys against the system aws-lc.
  buildInputs = [
    pkgs.aws-lc
    pkgs.sqlite
  ];

  postInstall = ''
    sha256sum --check --strict --quiet ${assetDigests}
    for binary in ${lib.escapeShellArgs binaries}; do
      if [ ! -x "$out/bin/$binary" ]; then
        echo "Missing workspace binary: $binary" >&2
        exit 1
      fi
    done
    mkdir -p "$out/share/station"
    cp -R config production intelligence assets "$out/share/station/"
    chmod -R a-w "$out/share/station"
  '';
}
