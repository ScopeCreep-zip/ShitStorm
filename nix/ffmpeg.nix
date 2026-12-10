{ pkgs }:

# FFmpeg 9.1 "Gauss" (2026-11-20), the newest release (docs/08 C7). The locked
# nixpkgs ships 9.0.2; its generic FFmpeg expression takes the version and
# the hash of the n9.1 tag checkout.
let
  inherit (pkgs) lib;
in
(pkgs.ffmpeg.override {
  version = "9.1";
  hash = "sha256-XK9nk9wqoINbMqjTE6dWm4E5b3wmke4vsqeHshgu6UQ=";
}).overrideAttrs
  (old: {
    # nixpkgs backports the openapv 1.1 API fix to 9.0; 9.1 already has it.
    patches = lib.filter (p: !lib.hasInfix "openapv-1.1-compat" (toString p)) old.patches;
    # 9.1 removed the OpenGL output device and its configure option.
    configureFlags = lib.remove "--disable-opengl" old.configureFlags;
  })
