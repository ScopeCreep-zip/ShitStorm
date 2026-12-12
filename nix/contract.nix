{
  config,
  lib,
  pkgs,
  ...
}:

# The station-specific part of the module contract (06 "Module contract"):
# on-air identity, schedule, the fixed production profile, the reviewed
# transmission endpoint and the management interface. The binaries read
# identity and schedule from their --config directory, so a setting here
# becomes a copy of the release data with that file replaced.
let
  cfg = config.services.station;
  local = cfg.localIngest;
  live = !cfg.dryRun;
  readJson = path: builtins.fromJSON (builtins.readFile path);
  profile = readJson ../production/transmission-profile.json;
  catalog = readJson ../config/transmission.json;
  registry = readJson ../intelligence/source-registry.json;
  # The broker fetches a source only if its adapter is resolved and its
  # endpoint confirmed (crates/acquisition `blocked_reason`), or, for a
  # source whose own URL needs parameters, through its per-record lookup
  # (NVD, OSV). The station never runs on an account token (docs/08
  # "Keyless sources").
  fetchable =
    source:
    source.method == "GET"
    && source.adapter != "unresolved"
    && (
      lib.elem source.endpoint_status [
        "verified"
        "documented"
      ]
      || source ? lookup
    )
    && source.auth != "token";
  unfetchable = lib.filter (
    id: !(lib.any (source: source.id == id && fetchable source) registry.sources)
  ) cfg.liveSources;
  schedule = readJson (if cfg.schedule == null then ../production/flavors.json else cfg.schedule);
  packaged = "${cfg.package}/share/station";
  localIngestUrl = "rtmp://127.0.0.1:${toString local.port}/${local.app}";
  ingests =
    catalog.ingests
    ++ lib.optional local.enable {
      id = "local-ingest";
      url = localIngestUrl;
    };
  selected = lib.findFirst (ingest: ingest.id == cfg.ingest) null ingests;
  # scheme, host, optional port, application path
  parsedUrl =
    if selected == null then null else builtins.match "([a-z]+)://([^/:]+)(:([0-9]+))?/.*" selected.url;
  identityEdits =
    lib.optional (cfg.name != null) ".name = $name"
    ++ lib.optional (cfg.timezone != null) ".timezone = $timezone";
  overlaid = identityEdits != [ ] || cfg.schedule != null || local.enable || cfg.liveSources != [ ];
  overlay = pkgs.runCommand "station-data" { nativeBuildInputs = [ pkgs.jq ]; } ''
    mkdir -p "$out/config" "$out/production" "$out/intelligence"
    for entry in ${packaged}/*; do
      case "$(basename "$entry")" in
        config|production|intelligence) ;;
        *) ln -s "$entry" "$out/" ;;
      esac
    done
    for dir in config production intelligence; do
      for entry in ${packaged}/$dir/*; do
        ln -s "$entry" "$out/$dir/"
      done
    done
    ${lib.optionalString (identityEdits != [ ]) ''
      rm "$out/config/station.json"
      jq --arg name ${lib.escapeShellArg (toString cfg.name)} \
        --arg timezone ${lib.escapeShellArg (toString cfg.timezone)} \
        ${lib.escapeShellArg (lib.concatStringsSep " | " identityEdits)} \
        ${packaged}/config/station.json > "$out/config/station.json"
    ''}
    ${lib.optionalString (cfg.schedule != null) ''
      rm "$out/production/flavors.json"
      cp ${cfg.schedule} "$out/production/flavors.json"
    ''}
    ${lib.optionalString (cfg.liveSources != [ ]) ''
      rm "$out/intelligence/source-registry.json"
      jq --argjson ids ${lib.escapeShellArg (builtins.toJSON cfg.liveSources)} \
        '.sources |= map(if (.id | IN($ids[])) then .live_enabled = true else . end)' \
        ${packaged}/intelligence/source-registry.json > "$out/intelligence/source-registry.json"
    ''}
    ${lib.optionalString local.enable ''
      # The transmitter selects ingests only from its catalog and sends
      # plain RTMP only to loopback: the pod adds the namespace-loopback relay.
      rm "$out/config/transmission.json"
      jq --arg url ${lib.escapeShellArg localIngestUrl} \
        '.ingests += [{id: "local-ingest", url: $url}]' \
        ${packaged}/config/transmission.json > "$out/config/transmission.json"
    ''}
    ${cfg.package}/bin/stationctl check --root "$out"
    ${lib.optionalString (cfg.timezone != null) ''
      # The renderer resolves the zone against its compiled-in database and
      # refuses an unknown one; render a frame so that refusal fails the build.
      ${cfg.package}/bin/station-render --config "$out" frame --block 0 --frame 0 --out "$TMPDIR/zone-check.png"
    ''}
  '';
in
{
  options.services.station = {
    name = lib.mkOption {
      type = lib.types.nullOr (lib.types.strMatching ".*[^[:space:]].*");
      default = null;
      example = "PacketWeather";
      description = "On-air station name written to config/station.json. Null keeps the packaged name.";
    };
    timezone = lib.mkOption {
      type = lib.types.nullOr (lib.types.strMatching "[A-Za-z][A-Za-z0-9_+-]*(/[A-Za-z0-9_+-]+)*");
      default = null;
      example = "Europe/Berlin";
      description = "IANA zone for the on-air clock, written to config/station.json. Null keeps the packaged zone (UTC). The build renders a frame with it, so a zone the renderer does not know fails the build.";
    };
    schedule = lib.mkOption {
      type = lib.types.nullOr lib.types.path;
      default = null;
      description = "Replacement production/flavors.json (the programme clock). The build runs `stationctl check` against it.";
    };
    productionProfile = lib.mkOption {
      type = lib.types.attrsOf lib.types.int;
      readOnly = true;
      default = {
        width = 1920;
        height = 1080;
        fps = 30;
      };
      description = "The fixed 1920x1080/30 production profile. Evaluation fails if production/transmission-profile.json or the schedule disagree; changing it needs review (07 \"Hardware acceptance\").";
    };
    ingest = lib.mkOption {
      type = lib.types.nullOr (lib.types.strMatching "[a-zA-Z0-9][a-zA-Z0-9._-]*");
      default = null;
      description = "Reviewed ingest ID from config/transmission.json. Evaluation checks it against the catalog and the transport in production/transmission-profile.json.";
    };
    managementInterface = lib.mkOption {
      type = lib.types.nullOr (lib.types.strMatching "[a-zA-Z0-9._-]+");
      default = null;
      description = "The only network interface on which the firewall admits SSH. Required when services.openssh.enable is set.";
    };
    liveSources = lib.mkOption {
      type = lib.types.listOf (lib.types.strMatching "[a-z0-9_]+");
      default = [ ];
      example = [
        "kev"
        "cisa"
      ];
      description = "Registry source IDs to fetch live, in a copy of intelligence/source-registry.json with live_enabled set for exactly these. Local production pod only: the release registry ships every source disabled and nix/host.nix asserts this empty. Each must have a parser and a confirmed endpoint (or a per-record lookup) and need no token.";
    };
    data = lib.mkOption {
      type = lib.types.str;
      internal = true;
      readOnly = true;
      description = "The --config directory every station unit runs with.";
    };
  };

  config = lib.mkIf cfg.enable {
    services.station.data = if overlaid then "${overlay}" else packaged;
    # The release data the units run with, at a fixed path for stationctl.
    environment.etc."station/data".source = cfg.data;

    assertions = [
      {
        assertion =
          profile.width == cfg.productionProfile.width
          && profile.height == cfg.productionProfile.height
          && profile.fps_num == cfg.productionProfile.fps * profile.fps_den
          && schedule.fps == cfg.productionProfile.fps;
        message = "production/transmission-profile.json and the schedule must keep the reviewed ${toString cfg.productionProfile.width}x${toString cfg.productionProfile.height}/${toString cfg.productionProfile.fps} production profile.";
      }
      {
        assertion = unfetchable == [ ];
        message = "services.station.liveSources: ${lib.concatStringsSep ", " unfetchable} cannot be fetched (unknown ID, no adapter, unconfirmed endpoint or a required token).";
      }
      {
        assertion = cfg.liveSources == [ ] || cfg.brokerNetwork;
        message = "services.station.liveSources requires services.station.brokerNetwork.";
      }
      {
        assertion = !live || (selected != null && parsedUrl != null);
        message = "Live transmission requires services.station.ingest to name an entry of config/transmission.json (${
          lib.concatMapStringsSep ", " (ingest: ingest.id) ingests
        }).";
      }
      {
        assertion =
          !live
          || local.enable
          || (
            parsedUrl != null
            && builtins.elemAt parsedUrl 0 == profile.transport
            &&
              lib.toInt (if builtins.elemAt parsedUrl 3 == null then "443" else builtins.elemAt parsedUrl 3)
              == cfg.ingestPort
          );
        message = "The selected ingest must use the reviewed ${profile.transport} transport on services.station.ingestPort (${toString cfg.ingestPort}).";
      }
      {
        assertion = !config.services.openssh.enable || cfg.managementInterface != null;
        message = "SSH requires services.station.managementInterface: management ingress is opt-in on one listed interface.";
      }
      {
        assertion = lib.all (
          port: !(lib.elem port config.networking.firewall.allowedTCPPorts)
        ) config.services.openssh.ports;
        message = "Do not open SSH on every interface; services.station.managementInterface admits it on one.";
      }
    ];

    networking.firewall.interfaces = lib.mkIf (
      config.services.openssh.enable && cfg.managementInterface != null
    ) { ${cfg.managementInterface}.allowedTCPPorts = config.services.openssh.ports; };
  };
}
