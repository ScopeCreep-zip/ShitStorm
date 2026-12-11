{ ... }:

# The local production pod: the appliance policy and station module in a
# privileged Docker container on an Apple Silicon Mac, publishing to a local
# RTMP stand-in for the ingest. Differences from host.nix and what does not
# work in a container are listed in docs/09 "Local production pod".
{
  imports = [ ./appliance.nix ];

  nixpkgs.hostPlatform = "aarch64-linux";
  boot.isContainer = true;
  networking.hostName = "station-pod";

  # Docker configures eth0 on the pod's internal network before init starts.
  networking.useDHCP = false;
  # Docker bind-mounts /etc/resolv.conf, /etc/hosts and /etc/hostname.
  networking.resolvconf.enable = false;
  # The container cannot set the clock; it follows the Docker VM's.
  services.timesyncd.enable = false;

  services.station = {
    dryRun = false;
    streamKeyFile = "/run/secrets/station/stream-key";
    # The pod fetches live data: every source with a parser, a confirmed
    # endpoint (or a per-record lookup) and no key. The broker namespace's
    # policy (public HTTPS and the resolvers only) is the host's;
    # tools/pod.sh gives the pod an egress network for it. docs/09 "Local production pod" lists the set.
    brokerNetwork = true;
    liveSources = [
      "kev"
      "epss"
      "cve"
      "nvd"
      "osv"
      "github_advisories"
      "cisa"
      "cert_eu"
      "ncsc"
      "cert_cc"
      "cert_pl"
      "jpcert"
      "msrc"
      "ubuntu"
      "siemens"
      "sans"
      "cloudflare_status"
      "github_status"
      "atlassian_status"
      "gcp"
      "azure"
      "okta"
      "stripe"
      "fastly"
      "npm"
      "anthropic_status"
      "siemens_cloud"
      "aws"
      "ioda"
      "ioda_asn"
      "bleeping"
      "krebs"
      "record"
      "cyberscoop"
      "securityweek"
      "darkreading"
      "thn"
      "ars"
      "wired"
      "register"
      "schneier"
      "troyhunt"
      "bbc"
      "npr"
      "guardian"
      "nyt"
      "ap"
      "gdelt_gkg"
    ];
    dnsResolvers = [ "9.9.9.9" ];
    localIngest = {
      enable = true;
      address = "10.233.0.10";
    };
  };

}
