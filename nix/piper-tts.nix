{ pkgs }:

# Piper 1.9.0 (2026-12-03), the newest release (docs/08 C7); the locked nixpkgs
# ships 1.8.0. 1.9.0 renames the Python package from `piper` to `piper_tts`
# and adds the `piper-tts` command, which station-tts runs
# (production/narration/tts-engine.json). The nixpkgs recipe is kept; only
# its paths follow the rename.
let
  inherit (pkgs) lib;
  renamed = lib.replaceStrings [ "/piper/" ] [ "/piper_tts/" ];
in
pkgs.piper-tts.overridePythonAttrs (old: rec {
  version = "1.9.0";
  src = pkgs.fetchFromGitHub {
    owner = "OHF-Voice";
    repo = "piper1-gpl";
    tag = "v${version}";
    hash = "sha256-mR5MZ0O2bYRiva6Ay3jAQoXo1BqV21nG+uPFsyz0SNg=";
  };
  patches = [ ];
  postPatch = (old.postPatch or "") + ''
    cp ${./piper-tts/CMakeLists.txt} CMakeLists.txt
  '';
  postBuild = renamed old.postBuild;
  postInstall = renamed old.postInstall;
  # The training tests import librosa, whose numba JIT cache needs a writable
  # directory; the build sandbox's store paths are read-only.
  preCheck = (old.preCheck or "") + ''
    export NUMBA_CACHE_DIR=$(mktemp -d)
  '';
  # Piper 1.9.0 patches the Kyrgyz phoneme table of the espeak-ng it builds
  # itself (espeak-ng#2727); the system espeak-ng used here does not carry
  # that fix. The station's voice is en_US.
  disabledTests = old.disabledTests ++ [ "test_kyrgyz_ipa_placeholders_patched" ];
  pythonImportsCheck = [
    "piper_tts"
    "piper_tts.tashkeel"
    "piper_tts.hebrew"
    "piper_tts.train"
    "piper_tts.train.vits"
  ];
  meta = old.meta // {
    changelog = "https://github.com/OHF-Voice/piper1-gpl/releases/tag/v${version}";
    mainProgram = "piper-tts";
  };
})
