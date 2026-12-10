{
  config,
  lib,
  ...
}:

# Resource budgets and the overload shedding order (07 "Hardware acceptance
# and resource ownership"; 06 "Hardware and deployment profile"). Playout and
# the transmitter run in station-air.slice, everything that can wait in
# station-bulk.slice. Under CPU or I/O contention the weights favour the air
# slice; under memory pressure the bulk units are throttled at MemoryHigh
# before any unit reaches MemoryMax, the air slice's MemoryLow keeps its pages
# from being reclaimed for bulk work, and the OOM killer picks TTS, then the
# broker and parser, then the newsroom, before playout or the transmitter.
let
  cfg = config.services.station;
  profile = builtins.fromJSON (builtins.readFile ../config/runtime-profile.json);
  parserMemory = profile.acquisition.parser_memory_mib_initial;
  # The parser cap and the station-wide memory target come from the runtime
  # profile; the other figures are initial allocations to be measured on the
  # target host (docs/09 "Check dry-run health").
  defaults = {
    station-broker = {
      slice = "bulk";
      cpuWeight = 50;
      ioWeight = 50;
      memoryMax = "512M";
      memoryHigh = "384M";
      tasksMax = 64;
      oomScoreAdjust = 800;
    };
    station-parser = {
      slice = "bulk";
      cpuWeight = 50;
      ioWeight = 50;
      memoryMax = "${toString parserMemory}M";
      memoryHigh = "${toString (parserMemory * 3 / 4)}M";
      tasksMax = 32;
      oomScoreAdjust = 800;
    };
    station-newsroom = {
      slice = "bulk";
      cpuWeight = 100;
      ioWeight = 100;
      memoryMax = "1G";
      memoryHigh = "768M";
      tasksMax = 64;
      oomScoreAdjust = 500;
    };
    station-tts = {
      slice = "bulk";
      cpuWeight = 25;
      ioWeight = 25;
      memoryMax = "1G";
      memoryHigh = "768M";
      tasksMax = 32;
      oomScoreAdjust = 900;
    };
    station-playout = {
      slice = "air";
      cpuWeight = 400;
      ioWeight = 400;
      memoryMax = "4G";
      memoryHigh = "3584M";
      tasksMax = 128;
      oomScoreAdjust = -800;
    };
    station-transmitter = {
      slice = "air";
      cpuWeight = 300;
      ioWeight = 300;
      memoryMax = "512M";
      memoryHigh = "448M";
      tasksMax = 64;
      oomScoreAdjust = -900;
    };
  };
  size = lib.types.strMatching "[0-9]+[KMG]";
  unitBudget =
    name: defaultBudget:
    lib.mkOption {
      description = "Resource budget of ${name}.";
      default = { };
      type = lib.types.submodule {
        options = {
          cpuWeight = lib.mkOption {
            type = lib.types.ints.between 1 10000;
            default = defaultBudget.cpuWeight;
            description = "CPUWeight= within its slice.";
          };
          ioWeight = lib.mkOption {
            type = lib.types.ints.between 1 10000;
            default = defaultBudget.ioWeight;
            description = "IOWeight= within its slice.";
          };
          memoryHigh = lib.mkOption {
            type = size;
            default = defaultBudget.memoryHigh;
            description = "MemoryHigh=: reclaim and throttle above this, before MemoryMax.";
          };
          memoryMax = lib.mkOption {
            type = size;
            default = defaultBudget.memoryMax;
            description = "MemoryMax=: the hard limit.";
          };
          tasksMax = lib.mkOption {
            type = lib.types.ints.positive;
            default = defaultBudget.tasksMax;
            description = "TasksMax=.";
          };
        };
      };
    };
  toBytes =
    value:
    let
      parts = builtins.match "([0-9]+)([KMG])" value;
      unit = builtins.elemAt parts 1;
    in
    lib.toInt (builtins.elemAt parts 0)
    * {
      K = 1024;
      M = 1024 * 1024;
      G = 1024 * 1024 * 1024;
    }
    .${unit};
  airUnits = lib.filterAttrs (_: budget: budget.slice == "air") defaults;
  bulkUnits = lib.filterAttrs (_: budget: budget.slice == "bulk") defaults;
  sumMax =
    units:
    lib.foldl' (sum: name: sum + toBytes cfg.resources.${name}.memoryMax) 0 (builtins.attrNames units);
  mib = bytes: "${toString (bytes / (1024 * 1024))}M";
in
{
  options.services.station.resources = lib.mapAttrs unitBudget defaults;

  config = lib.mkIf cfg.enable {
    assertions = lib.mapAttrsToList (name: budget: {
      assertion = toBytes budget.memoryHigh < toBytes budget.memoryMax;
      message = "services.station.resources.${name}: memoryHigh must be below memoryMax so the unit is throttled before it is killed.";
    }) cfg.resources;

    systemd.slices = {
      station = {
        description = "Broadcast station";
        sliceConfig.MemoryHigh = "${toString profile.budgets.system_memory_target_gb}G";
      };
      station-air = {
        description = "Station continuity: playout and transmitter";
        sliceConfig = {
          CPUWeight = 1000;
          IOWeight = 1000;
          MemoryLow = mib (sumMax airUnits);
        };
      };
      station-bulk = {
        description = "Station work that yields to continuity: acquisition, parsing, newsroom, speech";
        sliceConfig = {
          CPUWeight = 100;
          IOWeight = 100;
          MemoryMax = mib (sumMax bulkUnits);
        };
      };
    };

    systemd.services = lib.mapAttrs (name: budget: {
      serviceConfig = {
        Slice = "station-${budget.slice}.slice";
        CPUWeight = cfg.resources.${name}.cpuWeight;
        IOWeight = cfg.resources.${name}.ioWeight;
        MemoryHigh = cfg.resources.${name}.memoryHigh;
        MemoryMax = cfg.resources.${name}.memoryMax;
        TasksMax = cfg.resources.${name}.tasksMax;
        OOMScoreAdjust = budget.oomScoreAdjust;
      };
    }) defaults;
  };
}
