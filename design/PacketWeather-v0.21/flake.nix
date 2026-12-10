{
  description = "PacketWeather engineering bootstrap — not a production appliance";
  inputs.nixpkgs.url = "github:NixOS/nixpkgs/3fa8acbc070dd90e4fca0ddf94ed5d7a891c889b";
  outputs = { self, nixpkgs }: let
    system = "x86_64-linux";
    pkgs = import nixpkgs { inherit system; };
  in {
    devShells.${system}.default = pkgs.mkShell {
      packages = with pkgs; [ rustc cargo pkg-config clang python3 python3Packages.jsonschema sqlite ffmpeg libva-utils intel-media-driver gst_all_1.gstreamer gst_all_1.gst-plugins-base gst_all_1.gst-plugins-good gst_all_1.gst-plugins-bad gst_all_1.gst-libav ];
      GST_PLUGIN_SYSTEM_PATH_1_0 = pkgs.lib.makeSearchPath "lib/gstreamer-1.0" (with pkgs.gst_all_1; [ gstreamer gst-plugins-base gst-plugins-good gst-plugins-bad gst-libav ]);
    };
    checks.${system}.contracts = pkgs.runCommand "packetweather-contract-checks" { nativeBuildInputs = [ pkgs.python3 pkgs.python3Packages.jsonschema ]; } ''
      cp -r ${self} source
      chmod -R u+w source
      cd source
      python verify-design.py
      python tools/check-contracts.py
      touch $out
    '';
  };
}
