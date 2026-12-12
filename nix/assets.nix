{ lib, pkgs }:

# The release data (config, production, intelligence, assets) as one bundle
# with its manifests and a digest of every file. The renderer manifests, the
# music catalog and the TTS engine pin SHA-256 digests; a missing or altered
# file fails the build. The voice and music files are untracked release
# assets that the `path:` flake reference copies in.
let
  root = ../.;
  readJson = path: builtins.fromJSON (builtins.readFile path);
  tts = readJson ../production/narration/tts-engine.json;
  music = readJson ../production/music/catalog.json;
  manifests = [
    "assets/manifest.json"
    "assets/fonts/manifest.json"
    "assets/maps/manifest.json"
  ];
  pinned = [
    {
      path = tts.model_path;
      sha256 = tts.model_sha256;
    }
  ]
  ++ map (track: {
    inherit (track) sha256;
    path = "production/music/${track.local_path}";
  }) (lib.filter (track: track.local_path or null != null) music.tracks)
  ++ map (record: { inherit (record) sha256 path; }) (
    lib.concatMap (manifest: readJson (root + "/${manifest}")) manifests
  );
in
rec {
  digests = pkgs.writeText "station-asset-digests" (
    lib.concatMapStrings (asset: "${asset.sha256}  ${asset.path}\n") pinned
  );

  bundle = pkgs.runCommand "station-assets" { } ''
    data="$out/share/station"
    mkdir -p "$data" "$out/manifests"
    cp -R ${
      lib.fileset.toSource {
        inherit root;
        fileset = lib.fileset.unions [
          ../config
          ../production
          ../intelligence
          ../assets
        ];
      }
    }/. "$data/"
    chmod -R u+w "$data"
    cd "$data"
    sha256sum --check --strict --quiet ${digests}
    cp ${digests} "$out/manifests/pinned.sha256"
    ${lib.concatMapStrings (manifest: ''
      install -D -m 0444 ${lib.escapeShellArg manifest} "$out/manifests/${manifest}"
    '') manifests}
    install -m 0444 production/music/catalog.json production/narration/tts-engine.json \
      production/asset-inventory.csv "$out/manifests/"
    find . -type f -print0 | LC_ALL=C sort -z | xargs -0 sha256sum > "$out/SHA256SUMS"
    chmod -R a-w "$data"
  '';
}
