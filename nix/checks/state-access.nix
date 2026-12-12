{
  lib,
  pkgs,
  config,
}:

# Evaluation-time check that the units can write what the binaries write.
# It compares nix/state-access.nix with
#  - the state paths each crate names in shipped code (string literals such
#    as "spool/acks" and `state.join("parsers")`), which must lie inside or
#    above a directory granted to every unit linking that crate;
#  - the evaluated units' ReadWritePaths and ReadOnlyPaths;
#  - the evaluated tmpfiles rules: every grant has a matching owner or ACL,
#    and no owner or ACL grants a station identity more than the table;
#  - the Debian units in deploy/systemd/.
let
  table = import ../state-access.nix;
  state = config.services.station.stateDir;
  units = table.services // table.maintenance;
  userOf = name: unit: unit.user or name;
  users = lib.unique (lib.mapAttrsToList userOf units);
  grantsOf =
    field: user:
    lib.unique (
      lib.concatLists (
        lib.mapAttrsToList (name: unit: lib.optionals (userOf name unit == user) unit.${field}) units
      )
    );
  writesOf = grantsOf "writes";
  readsOf = grantsOf "reads";
  groupsOf = user: (table.services.${user} or { }).groups or [ ];

  # Crate scan.
  stateDirs = "spool|acquisition|parsers|newsroom|publication|export|playout|aired|speech|control|run|backup";
  literal = "\"((${stateDirs})/[^\"]*)\"";
  joined = "state(_dir)?\\.join\\(\"(${stateDirs})\"\\)";
  captures = regex: text: lib.filter lib.isList (builtins.split regex text);
  shippedCode =
    text:
    lib.concatStringsSep "\n" (
      lib.filter (line: !(lib.hasPrefix "//" (lib.trim line))) (
        lib.splitString "\n" (lib.head (lib.splitString "#[cfg(test)]" text))
      )
    );
  rustSources =
    crate:
    lib.filter (
      file:
      let
        path = toString file;
      in
      lib.hasSuffix ".rs" path && !(lib.hasInfix "/tests/" path) && baseNameOf path != "tests.rs"
    ) (lib.filesystem.listFilesRecursive (../../crates + "/${crate}/src"));
  namedBy =
    crate:
    lib.unique (
      lib.concatMap (
        file:
        let
          code = shippedCode (builtins.readFile file);
        in
        map lib.head (captures literal code) ++ map lib.last (captures joined code)
      ) (rustSources crate)
    );
  covers =
    granted: path:
    lib.any (dir: path == dir || lib.hasPrefix "${dir}/" path || lib.hasPrefix "${path}/" dir) granted;
  crates = lib.unique (lib.concatLists (lib.mapAttrsToList (_: unit: unit.crates or [ ]) units));
  crateProblems = lib.concatMap (
    crate:
    let
      linking = lib.filterAttrs (_: unit: lib.elem crate (unit.crates or [ ])) units;
      granted = lib.concatLists (lib.mapAttrsToList (_: unit: unit.reads ++ unit.writes) linking);
    in
    map (
      path:
      "crates/${crate} names state path `${path}`, which ${lib.concatStringsSep ", " (builtins.attrNames linking)} is not granted in nix/state-access.nix"
    ) (lib.filter (path: !(covers granted path)) (namedBy crate))
  ) crates;

  # Evaluated units.
  mountsOf = unit: unit.mounts or unit.writes;
  atState = paths: map (path: "${state}/${path}") paths;
  unitProblems = lib.concatLists (
    lib.mapAttrsToList (
      name: unit:
      let
        effective = config.systemd.services.${name}.serviceConfig;
        readOnly = effective.ReadOnlyPaths or [ ];
      in
      lib.optional (
        (effective.ReadWritePaths or [ ]) != atState (mountsOf unit)
      ) "${name}: ReadWritePaths differs from nix/state-access.nix"
      ++ map (path: "${name}: writes ${path} outside its writable mounts") (
        lib.filter (
          path: !(lib.any (mount: path == mount || lib.hasPrefix "${mount}/" path) (mountsOf unit))
        ) unit.writes
      )
      ++ map (mount: "${name}: writable mount ${mount} holds none of its writes") (
        lib.filter (mount: !(lib.any (path: path == mount || lib.hasPrefix "${mount}/" path) unit.writes)) (
          mountsOf unit
        )
      )
      ++ map (path: "${name}: ReadOnlyPaths lacks ${path}") (
        lib.filter (path: !(lib.elem path readOnly)) (atState unit.reads)
      )
      ++ lib.optional (
        (effective.User or "root") != userOf name unit
      ) "${name}: runs as ${effective.User or "root"}, not ${userOf name unit}"
    ) units
  );

  # Evaluated tmpfiles rules.
  fields = line: lib.filter (field: field != "") (lib.splitString " " line);
  relative = path: lib.removePrefix "${state}/" path;
  rules = lib.filter (
    rule: builtins.length rule >= 2 && lib.hasPrefix "${state}/" (builtins.elemAt rule 1)
  ) (map fields config.systemd.tmpfiles.rules);
  owners = map (rule: {
    path = relative (builtins.elemAt rule 1);
    mode = builtins.elemAt rule 2;
    user = builtins.elemAt rule 3;
    group = builtins.elemAt rule 4;
  }) (lib.filter (rule: lib.head rule == "d") rules);
  acls =
    lib.concatMap
      (
        rule:
        map (
          entry:
          let
            parts = lib.splitString ":" entry;
          in
          {
            path = relative (builtins.elemAt rule 1);
            user = builtins.elemAt parts 1;
            perms = builtins.elemAt parts 2;
          }
        ) (lib.filter (entry: lib.hasPrefix "u:" entry) (lib.splitString "," (lib.last rule)))
      )
      (
        lib.filter (
          rule:
          lib.elem (lib.head rule) [
            "a"
            "a+"
          ]
        ) rules
      );
  groupSearch =
    owner: user:
    lib.elem owner.group (groupsOf user) && builtins.match "[0-9]?[0-7][1357][0-7]" owner.mode != null;
  writable =
    user: path:
    lib.any (owner: owner.path == path && owner.user == user) owners
    || lib.any (acl: acl.path == path && acl.user == user && acl.perms == "rwx") acls;
  readable =
    user: path:
    writable user path
    || lib.any (acl: acl.path == path && acl.user == user) acls
    || lib.any (owner: owner.path == path && groupSearch owner user) owners;
  tmpfilesProblems = lib.concatMap (
    user:
    map (path: "tmpfiles: ${user} cannot write ${path}") (
      lib.filter (path: !(writable user path)) (writesOf user)
    )
    ++ map (path: "tmpfiles: ${user} cannot read ${path}") (
      lib.filter (path: !(readable user path)) (readsOf user)
    )
    ++ map (owner: "tmpfiles: ${user} owns ${owner.path} without a write grant") (
      lib.filter (owner: owner.user == user && !(lib.elem owner.path (writesOf user))) owners
    )
    ++ map (acl: "tmpfiles: ACL gives ${user} ${acl.perms} on ${acl.path} beyond its grants") (
      lib.filter (
        acl:
        acl.user == user
        && !(lib.elem acl.path (writesOf user))
        && (acl.perms == "rwx" || !(lib.elem acl.path (readsOf user)))
      ) acls
    )
  ) users;

  # Debian units.
  debianPaths =
    name: key:
    let
      lines = lib.splitString "\n" (builtins.readFile (../../deploy/systemd + "/${name}.service"));
      line = lib.findFirst (line: lib.hasPrefix "${key}=" line) "${key}=" lines;
    in
    lib.filter (path: path != "") (lib.splitString " " (lib.removePrefix "${key}=" line));
  debianProblems = lib.concatLists (
    lib.mapAttrsToList (
      name: unit:
      let
        expect = paths: map (path: "/var/lib/station/${path}") paths;
      in
      lib.optional (
        debianPaths name "ReadWritePaths" != expect (mountsOf unit)
      ) "deploy/systemd/${name}.service: ReadWritePaths differs from nix/state-access.nix"
      ++ lib.optional (
        debianPaths name "ReadOnlyPaths" != expect unit.reads
      ) "deploy/systemd/${name}.service: ReadOnlyPaths differs from nix/state-access.nix"
    ) table.services
  );

  problems = crateProblems ++ unitProblems ++ tmpfilesProblems ++ debianProblems;
in
pkgs.runCommand "station-state-access" { } (
  if problems == [ ] then
    "touch $out"
  else
    ''
      cat >&2 <<'EOF'
      ${lib.concatStringsSep "\n" problems}
      EOF
      exit 1
    ''
)
