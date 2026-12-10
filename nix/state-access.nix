# The state directories each station unit reads and writes, relative to the
# state directory. nix/module.nix and nix/maintenance.nix grant exactly these
# (ReadWritePaths, tmpfiles owners and ACLs); nix/checks/state-access.nix
# compares them with the state paths each crate names, the tmpfiles rules and
# the Debian units in deploy/systemd/.
#
# `crates` lists the crates linked into the unit's binary that name state
# paths. `groups` lists supplementary groups that grant a read. `mounts`
# (default: `writes`) are the ReadWritePaths: systemd makes each a separate
# bind mount, and rename(2) between two of them fails with EXDEV, so a unit
# that moves files between spool directories gets `spool` as one writable
# mount. Directory owners and ACLs still confine it to `writes`. Maintenance
# units run shell scripts from deploy/ under `user`.
{
  services = {
    station-broker = {
      crates = [ "acquisition" ];
      # The parser's verdicts release a fetch's validators (docs/08 "Acquisition notes");
      # the newsroom names the CVE records it lacks (docs/08 "CVE record lookups").
      reads = [
        "control"
        "spool/acks"
        "spool/lookups"
      ];
      writes = [
        "acquisition"
        "spool/raw"
      ];
    };
    station-parser = {
      crates = [ "parsers" ];
      reads = [ "control" ];
      writes = [
        "spool/raw"
        "spool/observations"
        "spool/rejected"
        "spool/acks"
        "spool/quarantine"
        "parsers"
      ];
      # Rejected and quarantined bodies are renamed out of spool/raw.
      mounts = [
        "spool"
        "parsers"
      ];
    };
    station-newsroom = {
      crates = [ "newsroom" ];
      # Playout's aired-items index: corrections cite what aired (docs/08).
      reads = [
        "control"
        "aired"
      ];
      writes = [
        "spool/observations"
        "spool/rejected"
        "spool/lookups"
        "newsroom"
        "publication"
        "export"
      ];
      # A rejected observation file is renamed into spool/rejected.
      mounts = [
        "spool"
        "newsroom"
        "publication"
        "export"
      ];
    };
    station-playout = {
      crates = [
        "media"
        "playout"
        "products"
        "renderer"
        "audio"
        "narration"
      ];
      reads = [
        "publication"
        "speech/cache"
        "control"
        "run/transmitter"
      ];
      groups = [ "station-playout-socket" ];
      writes = [
        "playout"
        "aired"
        "speech/requests"
      ];
    };
    station-tts = {
      crates = [ "narration" ];
      reads = [ ];
      writes = [
        "speech/requests"
        "speech/cache"
        "speech/work"
      ];
    };
    station-transmitter = {
      crates = [ "transmitter" ];
      reads = [ "control" ];
      writes = [ "run/transmitter" ];
    };
  };

  maintenance = {
    station-disk-watermark = {
      user = "station-watermark";
      reads = [ ];
      writes = [ "control" ];
    };
    station-sqlite-backup = {
      # The database owner: SQLite may create WAL sidecars when it opens the database.
      user = "station-newsroom";
      reads = [ ];
      writes = [
        "backup"
        "newsroom"
      ];
    };
  };
}
